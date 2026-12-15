//! Ranks on the loading screen (setting "loadRanks"): beside each player's name on their loading
//! screen card, Solo/Duo on the left and Flex on the right. The ranks come from the client (the
//! players of the running game, live.rs); where the names stand is read off the screen with
//! Windows' text recognition – so no card size, count or layout is assumed – once a second while
//! the loading screen is up (the game's clock not yet running). Nothing is sent to the game.
use super::*;
use crate::screen::{edits, grab_rect, norm, read_words, titles, Title};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

static RUNNING: AtomicBool = AtomicBool::new(false);
static READY: AtomicBool = AtomicBool::new(false);
/// All ten players' ranks are there (or the loading screen is over).
static ALL_THERE: AtomicBool = AtomicBool::new(true);
/// When this loading screen's ranks were first asked for.
static STARTED: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

/// The ranks first: while the loading screen's ranks are still coming, the scout (the players' games
/// for Live's cards) waits – the client answers one thing at a time, and the cards can be read in the
/// game's first minutes, the loading screen only while it is up (user 2026-12-11). At most 90 s.
pub(crate) fn ranks_first() -> bool {
    RUNNING.load(SeqCst) && !ALL_THERE.load(SeqCst) && now_ms() - STARTED.load(SeqCst) < 90_000
}
const LABEL: &str = "loadranks";
/// How long the scout waits for a player the client gives no answer for, in ms.
const PATIENT: i64 = 15_000;

fn wanted() -> bool {
    with(|c| c.st.set_bool("loadRanks"))
}

pub(crate) fn on_phase(p: &str) {
    if crate::watcher::IN_GAME.contains(&p) && wanted() && !RUNNING.swap(true, SeqCst) {
        tauri::async_runtime::spawn(run());
    }
}

/// A rank short: "GOLD" "II" → "G2"; Master and up with their LP ("M 120"); None unranked.
pub fn short(r: &Value) -> Option<String> {
    let tier = r["tier"].as_str()?;
    let t = match tier {
        "IRON" => "I",
        "BRONZE" => "B",
        "SILVER" => "S",
        "GOLD" => "G",
        "PLATINUM" => "P",
        "EMERALD" => "E",
        "DIAMOND" => "D",
        "MASTER" => "M",
        "GRANDMASTER" => "GM",
        "CHALLENGER" => "C",
        _ => return None,
    };
    if matches!(tier, "MASTER" | "GRANDMASTER" | "CHALLENGER") {
        let lp = r["lp"].as_i64().unwrap_or(0);
        return Some(format!("{t} {lp}"));
    }
    let d = match r["division"].as_str().unwrap_or("") {
        "I" => "1",
        "II" => "2",
        "III" => "3",
        "IV" => "4",
        _ => "",
    };
    Some(format!("{t}{d}"))
}

/// The players to place: (normalised Riot name, Solo/Duo, Flex, their tiers for the colour).
pub fn players_of(game: &Value) -> Vec<(String, Value)> {
    let mut out = vec![];
    for (side, team) in ["teamOne", "teamTwo"].into_iter().enumerate() {
        for p in game[team].as_array().into_iter().flatten() {
            let name = norm(p["gameName"].as_str().unwrap_or(""));
            if p["hidden"] == true || name.len() < 2 {
                continue;
            }
            // the tier, the division and the LP: the page writes the rank out in the app's language
            let rank = |q: &str| {
                json!({ "text": short(&p[q]), "tier": p[q]["tier"].as_str().unwrap_or("").to_lowercase(),
                "div": p[q]["division"].as_str().unwrap_or(""), "lp": p[q]["lp"].as_i64() })
            };
            out.push((
                name,
                json!({ "solo": rank("solo"), "flex": rank("flex"), "known": p["ranksKnown"] == true,
                "champ": p["championId"], "team": side, "who": norm(p["gameName"].as_str().unwrap_or("")) }),
            ));
        }
    }
    out
}

/// All ten players there, each with the client's answer about their ranks (unranked is an answer). A
/// player the game hides has none to wait for; one the client gave no answer for is waited for until
/// `patient` is over (streamer mode looks the same as a busy client).
fn complete(game: &Value, patient: bool) -> bool {
    let all: Vec<&Value> = ["teamOne", "teamTwo"]
        .into_iter()
        .flat_map(|t| game[t].as_array().into_iter().flatten())
        .collect();
    all.len() >= 10
        && all.iter().all(|p| match p["hidden"] == true {
            true => !patient || p["unanswered"] != true,
            false => p["ranksKnown"] == true,
        })
}

/// The same player in two looks (their name never leaves this file).
fn same_player(a: &Value, b: &Value) -> bool {
    a["team"] == b["team"] && a["champ"] == b["champ"] && a["who"] == b["who"]
}

/// The cards stand still: one found before and not read this time stays where it was, with the ranks
/// known now – unless another player's name was read there since. One read again keeps its spot too (the
/// looks differ by a pixel), but for a name read more completely than before.
fn keep_found(
    old: Vec<(Title, Value)>,
    mut now: Vec<(Title, Value)>,
    players: &[(String, Value)],
) -> Vec<(Title, Value)> {
    for (t, r) in old {
        if let Some((n, _)) = now.iter_mut().find(|x| same_player(&x.1, &r)) {
            let near = (n.cx - t.cx).abs() < 2.0 * t.h && (n.top - t.top).abs() < 0.5 * t.h;
            if near && n.w < 1.05 * t.w {
                *n = t;
            }
            continue;
        }
        let there = now.iter().any(|(n, _)| {
            (n.cx - t.cx).abs() < 3.0 * t.h.max(n.h) && (n.top - t.top).abs() < 2.0 * t.h.max(n.h)
        });
        if there {
            continue;
        }
        if let Some((_, r)) = players.iter().find(|p| same_player(&p.1, &r)) {
            now.push((t, r.clone()));
        }
    }
    now
}

/// Each player's name among the lines read: the closest one (a letter or two off is fine), each
/// line used once. Gives (title, the player's ranks).
pub fn place<'a>(read: &'a [Title], players: &[(String, Value)]) -> Vec<(&'a Title, Value)> {
    let mut used = vec![false; read.len()];
    let mut out = vec![];
    for (name, ranks) in players {
        let best = read
            .iter()
            .enumerate()
            .filter(|(i, _)| !used[*i])
            .map(|(i, t)| (i, edits(&look_alike(&norm(&t.text)), &look_alike(name))))
            // (a champion's line with the player's very name: the name is the lower one)
            .min_by_key(|&(i, d)| (d, -(read[i].top as i64)));
        if let Some((i, d)) = best {
            if d <= (name.chars().count() / 5).max(1) {
                used[i] = true;
                out.push((&read[i], ranks.clone()));
            }
        }
    }
    out
}

/// Is the champion named in a line on a card ("Pulsefire Pantheon", "Swain")? A letter off is fine
/// in names of five and more.
fn names_champ(text: &str, champ: &[String]) -> bool {
    let words: Vec<String> = text.split_whitespace().map(norm).collect();
    champ.iter().filter(|c| c.chars().count() > 1).any(|c| {
        let off = usize::from(c.chars().count() >= 5);
        (0..words.len()).any(|i| {
            (i + 1..=words.len().min(i + 4))
                .any(|j| edits(&look_alike(&words[i..j].concat()), &look_alike(c)) <= off)
        })
    })
}

fn middle(mut v: Vec<f64>) -> Option<f64> {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied()
}

/// `place`, and the cards whose name the text recognition can't read (Japanese, Korean … names: it
/// reads one language, user 2026-12-12 "Swain and Rammus had no ranks"): by the champion's line
/// on the card, which stands as far above the name as on the others; and the last card of a team's
/// row by the place left free in it. `champs`: the champions' names (norm) by id; `w`: the width
/// of the picture, whose middle is the rows' middle.
pub fn place_all(
    read: &[Title],
    players: &[(String, Value)],
    champs: &HashMap<i64, Vec<String>>,
    w: f64,
) -> Vec<(Title, Value)> {
    let copy = |t: &Title| Title {
        cx: t.cx,
        top: t.top,
        h: t.h,
        w: t.w,
        text: t.text.clone(),
    };
    let mut out: Vec<(Title, Value)> = place(read, players)
        .into_iter()
        .map(|(t, r)| (copy(t), r))
        .collect();
    let (Some(h), Some(half)) = (
        middle(out.iter().map(|x| x.0.h).collect()),
        middle(out.iter().map(|x| x.0.w).collect()),
    ) else {
        return out;
    };
    let none = vec![];
    let names = |r: &Value| {
        champs
            .get(&r["champ"].as_i64().unwrap_or(0))
            .unwrap_or(&none)
    };
    let same = same_player;
    // how far above the names the champions stand
    let up = middle(
        out.iter()
            .filter_map(|(t, r)| {
                read.iter()
                    .filter(|l| (l.cx - t.cx).abs() < 3.0 * h && l.top < t.top - h)
                    .filter(|l| t.top - l.top < 12.0 * h && names_champ(&l.text, names(r)))
                    .map(|l| t.top - l.top)
                    .min_by(f64::total_cmp)
            })
            .collect(),
    );
    let row = |out: &[(Title, Value)], team: &Value| {
        middle(
            out.iter()
                .filter(|x| x.1["team"] == *team)
                .map(|x| x.0.top)
                .collect(),
        )
    };
    for (_, r) in players {
        if out.iter().any(|x| same(&x.1, r)) {
            continue;
        }
        let Some(up) = up else { break };
        let own = row(&out, &r["team"]);
        let other = row(&out, &json!(1 - r["team"].as_i64().unwrap_or(0)));
        let found = read.iter().find(|l| {
            let top = l.top + up;
            let at = |y: f64| (top - y).abs() < 1.5 * h;
            names_champ(&l.text, names(r))
                && own.map_or(!other.is_some_and(at), at)
                && !out
                    .iter()
                    .any(|x| at(x.0.top) && (x.0.cx - l.cx).abs() < 3.0 * h)
        });
        if let Some(l) = found {
            let t = Title {
                cx: l.cx,
                top: own.unwrap_or(l.top + up),
                h,
                w: half,
                text: String::new(),
            };
            out.push((t, r.clone()));
        }
    }
    for team in [json!(0), json!(1)] {
        let all: Vec<&Value> = players
            .iter()
            .map(|p| &p.1)
            .filter(|r| r["team"] == team)
            .collect();
        let left: Vec<&&Value> = all
            .iter()
            .filter(|r| !out.iter().any(|x| same(&x.1, r)))
            .collect();
        if all.len() != 5 || left.len() != 1 {
            continue;
        }
        let (Some(top), r) = (row(&out, &team), (*left[0]).clone()) else {
            continue;
        };
        let there: Vec<&Title> = out
            .iter()
            .filter(|x| x.1["team"] == team)
            .map(|x| &x.0)
            .collect();
        if there.iter().any(|t| (t.top - top).abs() > 2.0 * h) {
            continue;
        }
        if let Some(cx) = free_place(there.iter().map(|t| t.cx).collect(), w / 2.0) {
            let t = Title {
                cx,
                top,
                h,
                w: half,
                text: String::new(),
            };
            out.push((t, r));
        }
    }
    out
}

/// The free one of five evenly spaced places, four of them taken: the gap between two, else the end
/// that puts the row's middle nearer to `mid`.
fn free_place(mut xs: Vec<f64>, mid: f64) -> Option<f64> {
    xs.sort_by(f64::total_cmp);
    if xs.len() != 4 {
        return None;
    }
    let gaps: Vec<f64> = xs.windows(2).map(|p| p[1] - p[0]).collect();
    let step = gaps.iter().copied().fold(f64::MAX, f64::min);
    let wide: Vec<usize> = (0..3).filter(|&i| gaps[i] > 1.5 * step).collect();
    match wide[..] {
        [] => {
            let step = (xs[3] - xs[0]) / 3.0;
            let (l, r) = (xs[0] - step, xs[3] + step);
            let off = |x: f64| ((xs.iter().sum::<f64>() + x) / 5.0 - mid).abs();
            Some(if off(l) < off(r) { l } else { r })
        }
        [i] if gaps[i] < 2.5 * step => Some((xs[i] + xs[i + 1]) / 2.0),
        _ => None,
    }
}

/// Letters the text recognition mixes up, made one: I, l, i and 1 – and o and 0 (recorded
/// 2026-12-10: "IlloTito" read as "1110Tit0", three letters off, so the card got no rank); a
/// letter's accent is often not read (FrêeSpîrit).
pub fn look_alike(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '1' | 'i' | 'l' | '|' | '!' => 'l',
            '0' | 'ò'..='ö' => 'o',
            'ì'..='ï' => 'l',
            'à'..='å' => 'a',
            'è'..='ë' => 'e',
            'ù'..='ü' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// The parts of the game's picture to read at this look (left, top, width, height). Read whole, the
/// text recognition sometimes leaves out a complete row of cards, the same one every time (17 reads of
/// one loading screen without one enemy, user 2026-12-14); the two bands the rows' lower ends stand in
/// read well, and in a quarter of the time. So the bands first, at two heights in turn, and every third
/// look the whole picture, should the cards stand elsewhere: what one look found stays (`keep_found`).
fn parts_of(w: i32, h: i32, look: u32) -> Vec<(i32, i32, i32, i32)> {
    if look % 3 == 2 {
        return vec![(0, 0, w, h)];
    }
    // the cards stand in the middle of a wide screen, as on a 16:9 one
    let wide = (h * 16 / 9).min(w);
    let x = (w - wide) / 2;
    let from = h * [33, 36][look as usize % 3] / 100;
    vec![
        (x, from, wide, h / 2 - from),
        (x, from + h / 2, wide, h / 2 - from),
    ]
}

/// The lines in those parts, at their places in the whole picture. `grab`: a part's pixels.
fn lines_in(
    parts: &[(i32, i32, i32, i32)],
    grab: impl Fn(i32, i32, i32, i32) -> Option<Vec<u8>>,
) -> Vec<Title> {
    parts
        .iter()
        .flat_map(|&(x, y, w, h)| {
            let words = grab(x, y, w, h).and_then(|px| read_words(px, w, h));
            titles(&words.unwrap_or_default())
                .into_iter()
                .map(move |t| Title {
                    cx: t.cx + f64::from(x),
                    top: t.top + f64::from(y),
                    ..t
                })
        })
        .collect()
}

async fn run() {
    let mut win: Option<WebviewWindow> = None;
    let mut tries = overlay::Tries::default();
    let mut players: Vec<(String, Value)> = vec![];
    let mut champs: HashMap<i64, Vec<String>> = HashMap::new();
    // the players asked again every 1.5 s until all ten are there with their ranks: the
    // client answers slowly while the loading screen is up (the first answer had a few, user
    // 2026-12-11)
    let mut asked = 0i64;
    let mut shown = String::new();
    // reads in a row that gave the same labels: three with every player placed, and the screen is read
    // no more; with one missing it is read on, less often (it stopped there with cards left empty,
    // user 2026-12-14)
    let mut same = 0;
    let mut all_known = false;
    let mut found: Vec<(Title, Value)> = vec![];
    let mut found_in = (0, 0, 0, 0);
    let mut first_players = 0i64;
    let mut last_read = 0i64;
    // looks in a row without one name
    let mut empty = 0;
    // for the log: reads, lines in the last one, when every label was up, cards and hidden ones
    let (mut reads, mut lines_read, mut full_at, mut cards) = (0u32, 0, 0i64, (0, 0));
    let started = now_ms();
    STARTED.store(started, SeqCst);
    ALL_THERE.store(false, SeqCst);
    // the loading screen lasts a minute or two; the game's clock running ends it
    while game_on() && wanted() && now_ms() - started < 600_000 {
        sleep(500).await;
        // the game's own GameStart event: the loading screen is gone (its clock already runs before)
        if riot::live_game_started().await {
            break;
        }
        if (players.is_empty() || !all_known) && now_ms() - asked > 1500 {
            asked = now_ms();
            if let Some(g) = crate::live::in_game().await {
                let now = players_of(&g);
                if first_players == 0 && !now.is_empty() {
                    first_players = now_ms();
                }
                all_known = complete(&g, true);
                if complete(&g, now_ms() - first_players < PATIENT) {
                    ALL_THERE.store(true, SeqCst);
                }
                let of = |t: &str| g[t].as_array().map_or(0, Vec::len);
                let n = of("teamOne") + of("teamTwo");
                cards = (n, n - now.len().min(n));
                if now.len() >= players.len() && now != players {
                    players = now;
                    same = 0;
                }
            }
        }
        if players.is_empty() {
            continue;
        }
        if win.is_none() && tries.next() {
            win = open();
        }
        let Some(rect) = overlay::game_rect().filter(|_| overlay::game_shown()) else {
            hide(&win, &mut shown);
            continue;
        };
        let all_placed = found.len() >= players.len();
        if same >= 3 && !shown.is_empty() && (all_placed || now_ms() - last_read < 2000) {
            if let Some(wv) = win.as_ref() {
                overlay::keep_on_top(wv);
            }
            continue;
        }
        // a window over the game: the labels stay, nothing is read through it
        if !overlay::game_uncovered() {
            continue;
        }
        let (left, top, w, h) = rect;
        let parts = parts_of(w, h, reads);
        let lines = tauri::async_runtime::spawn_blocking(move || {
            crate::perf::timed("loading screen", || {
                lines_in(&parts, |x, y, pw, ph| grab_rect(left + x, top + y, pw, ph))
            })
        })
        .await
        .unwrap_or_default();
        last_read = now_ms();
        reads += 1;
        lines_read = lines.len();
        if champs.is_empty() {
            champs = champ_names(&crate::live::champions(data()).await);
        }
        let now = place_all(&lines, &players, &champs, f64::from(w));
        // no name at all: not the loading screen right now
        if now.is_empty() {
            empty += 1;
            if empty >= 3 {
                hide(&win, &mut shown);
            }
            continue;
        }
        empty = 0;
        if found_in != rect {
            found.clear();
            found_in = rect;
        }
        found = keep_found(std::mem::take(&mut found), now, &players);
        // (always in the players' order: a label read again is not a new one)
        found.sort_by_key(|x| players.iter().position(|p| same_player(&p.1, &x.1)));
        let ranked = players.iter().all(|p| p.1["known"] == true);
        if full_at == 0 && found.len() >= players.len() && ranked && ALL_THERE.load(SeqCst) {
            full_at = now_ms();
        }
        let labels: Vec<Value> = found
            .iter()
            .map(|(t, r)| {
                let half = t.w / 2.0;
                json!({ "x": t.cx / f64::from(w), "y": (t.top + t.h / 2.0) / f64::from(h),
                    "half": half / f64::from(w), "h": t.h / f64::from(h), "solo": r["solo"], "flex": r["flex"],
                    "known": r["known"] })
            })
            .collect();
        let key = format!("{rect:?}{labels:?}");
        let Some(wv) = win.as_ref().filter(|_| READY.load(SeqCst)) else {
            continue;
        };
        same = if key == shown { same + 1 } else { 0 };
        if key != shown {
            let _ = wv.set_position(tauri::PhysicalPosition::new(left, top));
            let _ = wv.set_size(tauri::PhysicalSize::new(w as u32, h as u32));
            let _ = app().emit_to(
                LABEL,
                "loadranks",
                json!({ "show": true, "labels": labels, "lang": with(|c| c.st.lang()) }),
            );
            overlay::show_quietly(wv, true);
            shown = key;
        }
        overlay::keep_on_top(wv);
    }
    if let Some(w) = app().get_webview_window(LABEL) {
        let _ = w.close();
    }
    ALL_THERE.store(true, SeqCst);
    // counts only, no names: was it the client's answer or the reading that left a card empty?
    let by_name = found.iter().filter(|x| !x.0.text.is_empty()).count();
    if cards.0 > 0 {
        scout_log(&format!(
        "loading screen ranks: {} cards, {} of them without a name · ranks for {} · labels {} ({by_name} by name, {} by champion or place) · {} · {reads} reads, {lines_read} lines in the last",
        cards.0,
        cards.1,
        players.iter().filter(|p| p.1["known"] == true).count(),
        found.len(),
        found.len() - by_name,
        match full_at {
            0 => format!("not all in {:.0} s", (now_ms() - started) as f64 / 1000.0),
            at => format!("all after {:.1} s", (at - started) as f64 / 1000.0),
        },
    ));
    }
    // done for this game: only its end makes room for the next (ended at once, it was started anew with
    // every look at the game's phase)
    while game_on() {
        sleep(3000).await;
    }
    RUNNING.store(false, SeqCst);
}

/// The champions' names by id, as `names_champ` looks for them.
fn champ_names(list: &Value) -> HashMap<i64, Vec<String>> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            let names = ["name", "alias"].map(|k| norm(c[k].as_str().unwrap_or("")));
            Some((c["id"].as_i64()?, names.to_vec()))
        })
        .collect()
}

/// Off the screen (another window in front, or no name read any more).
fn hide(win: &Option<WebviewWindow>, shown: &mut String) {
    if let Some(w) = win.as_ref().filter(|_| !shown.is_empty()) {
        let _ = w.hide();
        shown.clear();
    }
}

fn open() -> Option<WebviewWindow> {
    let w = overlay::overlay_window(
        LABEL,
        "loadranks.html",
        "Rift Switch loading screen ranks",
        (200.0, 40.0),
        &READY,
        false,
    )?;
    // the labels stand by the names that are read: they must not read themselves
    screen::hide_from_capture(&w);
    Some(w)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_are_short() {
        assert_eq!(
            short(&json!({ "tier": "GOLD", "division": "II" })).as_deref(),
            Some("G2")
        );
        assert_eq!(
            short(&json!({ "tier": "EMERALD", "division": "IV" })).as_deref(),
            Some("E4")
        );
        assert_eq!(
            short(&json!({ "tier": "MASTER", "division": "I", "lp": 120 })).as_deref(),
            Some("M 120")
        );
        assert_eq!(short(&Value::Null), None);
    }

    #[test]
    fn names_find_their_card() {
        let game = json!({
            "teamOne": [{ "gameName": "Zlizz3R", "solo": { "tier": "PLATINUM", "division": "III" }, "flex": null },
                        { "hidden": true, "championId": 1 }],
            "teamTwo": [{ "gameName": "Broccoli Fan", "solo": null, "flex": { "tier": "GOLD", "division": "I" } }]
        });
        let players = players_of(&game);
        assert_eq!(players.len(), 2);
        let t = |cx: f64, text: &str| Title {
            cx,
            top: 650.0,
            h: 20.0,
            w: 100.0,
            text: text.into(),
        };
        // read a little wrong, among other text on the cards
        let read = vec![
            t(2550.0, "Graves"),
            t(2553.0, "Zlizz3R"),
            t(900.0, "Broccoli Fan"),
            t(910.0, "Broccoli Baron"),
        ];
        let placed = place(&read, &players);
        assert_eq!(placed.len(), 2);
        assert_eq!(placed[0].0.cx, 2553.0);
        assert_eq!(placed[0].1["solo"]["text"], "P3");
        assert_eq!(placed[1].0.text, "Broccoli Fan");
        assert_eq!(placed[1].1["flex"]["text"], "G1");
        // I, l and 1, o and 0 look alike to the text recognition
        let game = json!({ "teamOne": [{ "gameName": "IlloTito", "solo": { "tier": "GOLD", "division": "IV" } }] });
        let read = vec![t(1686.0, "Cosmic Paladin Sion"), t(1686.0, "1110Tit0")];
        let placed = place(&read, &players_of(&game));
        assert_eq!(placed.len(), 1);
        assert_eq!(placed[0].0.text, "1110Tit0");
        assert_eq!(look_alike("frêespîrit"), look_alike("freespirit"));
    }

    /// The user's loading screen of 2026-12-12 as Windows read it (5120 × 1440): two names in
    /// Japanese – Swain's card by the champion's line, Rammus', whose line wasn't read either, by
    /// the free place
    #[test]
    fn names_that_cant_be_read_go_by_the_champion_or_the_free_place() {
        let t = |cx: f64, top: f64, text: &str| Title {
            cx,
            top,
            h: 17.0,
            w: 110.0,
            text: text.into(),
        };
        let read = [
            t(1764.0, 549.0, "Illaoi"),
            t(1764.0, 655.0, "Qvitiaren"),
            t(2158.0, 549.0, "Dssonance of Pentakill Viego"),
            t(2157.0, 655.0, "Jerome"),
            t(2553.0, 550.0, "Pulsefire Pantheon"),
            t(2553.0, 655.0, "Kise"),
            t(2949.0, 549.0, "Victorious Draven"),
            t(2949.0, 654.0, "Oliver Pochcr"),
            t(3343.0, 549.0, "Swain"),
            t(2560.0, 738.0, "Use smart pings like Swain"),
            t(1764.0, 1249.0, "Masked Justice Yone"),
            t(1764.0, 1353.0, "GurkenBread"),
            t(2158.0, 1249.0, "Headhunter Rengar"),
            t(2158.0, 1353.0, "Emanxu"),
            t(2553.0, 1249.0, "Sea Dog Yasuo"),
            t(2553.0, 1353.0, "cxx"),
            t(2949.0, 1249.0, "Star Guardian Kai'Sa"),
            t(2949.0, 1353.0, "Karsa"),
        ];
        let p = |name: &str, champ: i64| json!({ "gameName": name, "championId": champ });
        let game = json!({
            "teamOne": [p("Qvitlaren", 420), p("Jerome", 234), p("Kise", 80), p("Oliver Pocher", 119), p("到達不可能な", 50)],
            "teamTwo": [p("GurkenBread", 777), p("Emanxu", 107), p("cxx", 157), p("Kai'Sa", 145), p("と一づ", 33)],
        });
        let champs = champ_names(&json!([
            { "id": 420, "name": "Illaoi", "alias": "Illaoi" }, { "id": 234, "name": "Viego", "alias": "Viego" },
            { "id": 80, "name": "Pantheon", "alias": "Pantheon" }, { "id": 119, "name": "Draven", "alias": "Draven" },
            { "id": 50, "name": "Swain", "alias": "Swain" }, { "id": 777, "name": "Yone", "alias": "Yone" },
            { "id": 107, "name": "Rengar", "alias": "Rengar" }, { "id": 157, "name": "Yasuo", "alias": "Yasuo" },
            { "id": 145, "name": "Kai'Sa", "alias": "Kaisa" }, { "id": 33, "name": "Rammus", "alias": "Rammus" },
        ]));
        let at = |out: &[(Title, Value)], champ: i64| {
            let x = out.iter().find(|x| x.1["champ"] == champ).unwrap();
            (x.0.cx, x.0.top)
        };
        let players = players_of(&game);
        let out = place_all(&read, &players, &champs, 5120.0);
        assert_eq!(out.len(), 10);
        assert_eq!(at(&out, 50), (3343.0, 655.0));
        let (x, y) = at(&out, 33);
        assert!((x - 3344.0).abs() < 10.0 && y == 1353.0, "{x} {y}");
        // the name under the champion of the same name
        assert_eq!(at(&out, 145), (2949.0, 1353.0));
        // nothing read: nothing placed
        assert!(place_all(&[], &players, &champs, 5120.0).is_empty());
        // the free place at the left end, and in a gap
        assert_eq!(
            free_place(vec![200.0, 300.0, 400.0, 500.0], 300.0),
            Some(100.0)
        );
        assert_eq!(
            free_place(vec![100.0, 200.0, 400.0, 500.0], 300.0),
            Some(300.0)
        );
    }

    #[test]
    fn asked_again_until_all_ranks_came() {
        let p = |name: &str, known: bool| json!({ "gameName": name, "solo": null, "flex": null, "ranksKnown": known });
        let ten: Vec<Value> = (0..10).map(|i| p(&format!("Player{i}"), true)).collect();
        let teams = |p: &[Value]| json!({ "teamOne": p[..5], "teamTwo": p[5..] });
        assert!(complete(&teams(&ten), true));
        // one lookup failed (the client busy): asked again
        let mut some = ten.clone();
        some[3] = p("Player3", false);
        assert!(!complete(&teams(&some), true));
        assert!(!complete(&teams(&some), false));
        // a player not there yet
        assert!(!complete(&teams(&ten[..9]), false));
        // one the game hides has no ranks to wait for
        some[3] = json!({ "hidden": true, "championId": 1 });
        assert!(complete(&teams(&some), true));
        // no answer for one: waited for a while only
        some[3]["unanswered"] = json!(true);
        assert!(!complete(&teams(&some), true));
        assert!(complete(&teams(&some), false));
    }

    /// The bands lie in the picture, around both rows of names (0.455 and 0.94 of the height)
    #[test]
    fn the_bands_hold_both_rows() {
        for (w, h) in [(5120, 1440), (1920, 1080), (1920, 1200), (1280, 1024)] {
            for look in 0..6 {
                let parts = parts_of(w, h, look);
                assert!(parts
                    .iter()
                    .all(|p| p.0 >= 0 && p.0 + p.2 <= w && p.1 + p.3 <= h));
                for y in [0.38, 0.465, 0.865, 0.95] {
                    let y = (y * f64::from(h)) as i32;
                    assert!(
                        parts.iter().any(|p| p.1 < y && y < p.1 + p.3),
                        "{w}x{h} {look}"
                    );
                }
            }
        }
        assert_eq!(parts_of(5120, 1440, 2), vec![(0, 0, 5120, 1440)]);
    }

    /// A loading screen (raw BGRA) as the looks read it: RS_OCR_FILE, RS_OCR_W, RS_OCR_H
    #[test]
    #[ignore]
    fn read_a_loading_screen() {
        let num = |k: &str| std::env::var(k).unwrap().parse::<i32>().unwrap();
        let (w, h) = (num("RS_OCR_W"), num("RS_OCR_H"));
        let all = std::fs::read(std::env::var_os("RS_OCR_FILE").unwrap()).unwrap();
        for look in 0..3 {
            let at = std::time::Instant::now();
            let lines = lines_in(&parts_of(w, h, look), |x, y, pw, ph| {
                let rows = (y..y + ph).map(|r| ((r * w + x) * 4) as usize);
                Some(
                    rows.flat_map(|s| all[s..s + (pw * 4) as usize].to_vec())
                        .collect(),
                )
            });
            println!("look {look}: {} lines in {:?}", lines.len(), at.elapsed());
            for t in lines {
                println!("  {:?} cx={:.0} top={:.0}", t.text, t.cx, t.top);
            }
        }
    }

    #[test]
    fn a_label_found_once_stays() {
        let t = |cx: f64, text: &str| Title {
            cx,
            top: 650.0,
            h: 20.0,
            w: 100.0,
            text: text.into(),
        };
        let game = |known: bool| {
            json!({ "teamOne": [
                { "gameName": "Anna", "championId": 1, "ranksKnown": known, "solo": { "tier": "GOLD", "division": "I" } },
                { "gameName": "Berta", "championId": 2, "ranksKnown": true }], "teamTwo": [] })
        };
        let (before, after) = (players_of(&game(false)), players_of(&game(true)));
        let old = vec![
            (t(100.0, "Anna"), before[0].1.clone()),
            (t(400.0, "Berta"), before[1].1.clone()),
        ];
        // only one is read this time: the other stays, with what is known now
        let now = vec![(t(401.0, "Berta"), after[1].1.clone())];
        let out = keep_found(old, now, &after);
        assert_eq!(out.len(), 2);
        assert_eq!((out[0].0.cx, out[1].0.cx), (400.0, 100.0));
        assert_eq!(out[1].1["known"], json!(true));
        // read more completely than before: its spot is that of the whole name
        let long = Title {
            cx: 390.0,
            w: 130.0,
            ..t(0.0, "Berta B")
        };
        let old = vec![(t(400.0, "Berta"), after[1].1.clone())];
        let out = keep_found(old, vec![(long, after[1].1.clone())], &after);
        assert_eq!((out.len(), out[0].0.cx), (1, 390.0));
        // another player's name read on that spot: the old guess goes
        let old = vec![(t(400.0, ""), after[0].1.clone())];
        let now = vec![(t(401.0, "Berta"), after[1].1.clone())];
        assert_eq!(keep_found(old, now, &after).len(), 1);
    }
}
