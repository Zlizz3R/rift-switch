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
    for team in ["teamOne", "teamTwo"] {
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
                json!({ "solo": rank("solo"), "flex": rank("flex"), "known": p["ranksKnown"] == true }),
            ));
        }
    }
    out
}

/// All ten players there, each with the client's answer about their ranks (unranked is an answer).
fn complete(players: &[(String, Value)]) -> bool {
    players.len() >= 10 && players.iter().all(|(_, r)| r["known"] == true)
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
            .min_by_key(|x| x.1);
        if let Some((i, d)) = best {
            if d <= (name.chars().count() / 5).max(1) {
                used[i] = true;
                out.push((&read[i], ranks.clone()));
            }
        }
    }
    out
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

async fn run() {
    let mut win: Option<WebviewWindow> = None;
    let mut players: Vec<(String, Value)> = vec![];
    // the players asked again every 1.5 s until all ten are there with their ranks: the
    // client answers slowly while the loading screen is up (the first answer had a few, user
    // 2026-12-11)
    let mut asked = 0i64;
    let mut shown = String::new();
    // reads in a row that gave the same labels: three, and the screen is read no more
    let mut same = 0;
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
        if (players.is_empty() || !complete(&players)) && now_ms() - asked > 1500 {
            asked = now_ms();
            if let Some(g) = crate::live::in_game().await {
                let now = players_of(&g);
                if now.len() >= players.len() && now != players {
                    players = now;
                    same = 0;
                }
            }
        }
        if complete(&players) {
            ALL_THERE.store(true, SeqCst);
        }
        if players.is_empty() {
            continue;
        }
        if win.is_none() {
            win = open();
        }
        let Some(rect) = overlay::game_rect().filter(|_| overlay::game_shown()) else {
            hide(&win, &mut shown);
            continue;
        };
        if same >= 3 && !shown.is_empty() {
            if let Some(wv) = win.as_ref() {
                overlay::keep_on_top(wv);
            }
            continue;
        }
        let (left, top, w, h) = rect;
        let read = tauri::async_runtime::spawn_blocking(move || {
            grab_rect(left, top, w, h).and_then(|px| read_words(px, w, h))
        })
        .await
        .ok()
        .flatten()
        .unwrap_or_default();
        let lines = titles(&read);
        let labels: Vec<Value> = place(&lines, &players)
            .into_iter()
            .map(|(t, r)| {
                let half = t.w / 2.0;
                json!({ "x": t.cx / f64::from(w), "y": (t.top + t.h / 2.0) / f64::from(h),
                    "half": half / f64::from(w), "h": t.h / f64::from(h), "solo": r["solo"], "flex": r["flex"] })
            })
            .collect();
        if labels.is_empty() {
            hide(&win, &mut shown);
            continue;
        }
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
    RUNNING.store(false, SeqCst);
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

    #[test]
    fn asked_again_until_all_ranks_came() {
        let p = |name: &str, known: bool| json!({ "gameName": name, "solo": null, "flex": null, "ranksKnown": known });
        let ten: Vec<Value> = (0..10).map(|i| p(&format!("Player{i}"), true)).collect();
        assert!(complete(&players_of(
            &json!({ "teamOne": ten[..5], "teamTwo": ten[5..] })
        )));
        // one lookup failed (the client busy): asked again
        let mut some = ten.clone();
        some[3] = p("Player3", false);
        assert!(!complete(&players_of(
            &json!({ "teamOne": some[..5], "teamTwo": some[5..] })
        )));
        // a player not there yet
        assert!(!complete(&players_of(
            &json!({ "teamOne": ten[..5], "teamTwo": ten[5..9] })
        )));
    }
}
