//! The enemies' summoner spells in a running game (Live › Live+): when each one is back. A spell's
//! cooldown starts with a click on it in the app, or with the first ping of it in the team chat
//! ("Nami Flash", setting "spellPings"). The chat is read off the screen with Windows' own text
//! recognition: the game's lower left part, about once a second while the game is in front. The game
//! tells no one an enemy's cooldowns – only what the player clicks or the team pings counts.
//! The cooldown is the game data's, less with Ionian Boots (10 summoner spell haste; Cosmic Insight
//! can't be seen). Nothing is sent to the game.
use super::*;
use crate::screen::{edits, grab_rect, norm, read_words, Word};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Mutex;

static RUNNING: AtomicBool = AtomicBool::new(false);
static GAME: Mutex<Option<Game>> = Mutex::new(None);
/// The chat's part of the game picture: from the left edge this many heights wide
/// (`overlay::board_unit`), between these shares of the height. League's chat sits bottom left
/// (seen 2026-12-11 at 1920×1080: x 0–670, y 454–908); moved far from there it isn't read.
const CHAT_W: f64 = 0.75;
const CHAT_Y: (f64, f64) = (0.28, 0.90);
/// A look at the chat every so many milliseconds
const LOOK_MS: u64 = 1200;
/// The reader (about 45–90 ms of a core) runs only when the chat shows a ping's colours, and on every
/// so many looks regardless (a typed "Nami Flash", other colours) – before 2026-12-11 it ran on every look:
/// alone about 4 % of a core all game.
const READ_EVERY: u32 = 5;
/// Ionian Boots of Lucidity: 10 summoner spell haste
const IONIAN: i64 = 3158;

#[derive(Clone, Debug, Default, PartialEq)]
struct Spell {
    id: i64,
    /// the name the game shows (its language – the chat's)
    name: String,
    /// the cooldown without haste
    base: f64,
    /// game second it is back
    ready_at: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Foe {
    /// the champion's name the game shows, and its alias ("MonkeyKing") for the icon
    champ: String,
    alias: String,
    haste: f64,
    spells: Vec<Spell>,
}

#[derive(Default)]
struct Game {
    foes: Vec<Foe>,
    /// the player's team is blue (ORDER) – which relic the chat's "Allied" and "Enemy" mean
    blue: bool,
    /// the game clock, and when it was read (ms)
    now: f64,
    read_at: i64,
}

impl Game {
    fn clock(&self) -> f64 {
        self.now + (now_ms() - self.read_at) as f64 / 1000.0
    }
}

fn pings_on() -> bool {
    with(|c| c.st.set_bool("spellPings"))
}

/// The spell in the game's raw name ("GeneratedTip_SummonerSpell_SummonerFlash_DisplayName",
/// "…_S12_SummonerTeleportUpgrade_…"): its id in the game data, 0 when unknown. A raw name without
/// the "Summoner…" part is searched whole (Neeko's Flash came as text in Mayhem, user 2026-12-11).
pub fn spell_id(raw: &str) -> i64 {
    const KEYS: [(&str, i64); 12] = [
        ("Flash", 4),
        ("Heal", 7),
        ("Dot", 14),
        ("Barrier", 21),
        ("Exhaust", 3),
        ("Boost", 1),
        ("Haste", 6),
        ("Teleport", 12),
        ("Smite", 11),
        ("Mana", 13),
        ("Snowball", 32),
        ("PoroThrow", 31),
    ];
    let key = raw
        .split('_')
        .find(|p| p.starts_with("Summoner") && *p != "SummonerSpell")
        .unwrap_or("");
    let found = |s: &str| KEYS.iter().find(|(k, _)| s.contains(k)).map(|x| x.1);
    found(key)
        .or_else(|| {
            raw.split('_')
                .filter(|p| !matches!(*p, "GeneratedTip" | "SummonerSpell" | "DisplayName"))
                .find_map(found)
        })
        .unwrap_or(0)
}

/// The spell by its shown name ("Flash", "Blitz"): the game data's names (the client's language), then
/// the English ones; 0 when none fits.
fn spell_by_name(name: &str, names: &HashMap<String, i64>) -> i64 {
    const EN: [(&str, i64); 11] = [
        ("flash", 4),
        ("heal", 7),
        ("ignite", 14),
        ("barrier", 21),
        ("exhaust", 3),
        ("cleanse", 1),
        ("ghost", 6),
        ("teleport", 12),
        ("smite", 11),
        ("clarity", 13),
        ("mark", 32),
    ];
    let n = name.trim().to_lowercase();
    if n.is_empty() {
        return 0;
    }
    names
        .get(&n)
        .copied()
        .or_else(|| EN.iter().find(|(k, _)| *k == n).map(|x| x.1))
        .unwrap_or(0)
}

/// Cooldowns by spell id: the game data's (live.rs game_assets), else these; and the game data's
/// spell names (lower case) to their ids.
async fn cooldowns() -> (HashMap<i64, f64>, HashMap<String, i64>) {
    let mut m: HashMap<i64, f64> = [
        (4, 300.0),
        (7, 240.0),
        (14, 180.0),
        (21, 180.0),
        (3, 240.0),
        (1, 240.0),
        (6, 240.0),
        (12, 300.0),
        (13, 240.0),
        (32, 80.0),
        (31, 20.0),
    ]
    .into_iter()
    .collect();
    let mut names = HashMap::new();
    if let Some(dir) = crate::DATA.get() {
        let a = live::game_assets(dir).await;
        for (id, v) in a["spells"].as_object().into_iter().flatten() {
            let Ok(id) = id.parse::<i64>() else { continue };
            if let Some(cd) = v[2].as_f64().filter(|cd| *cd > 0.0) {
                m.insert(id, cd);
            }
            if let Some(n) = v[1].as_str().filter(|n| !n.is_empty()) {
                names.entry(n.to_lowercase()).or_insert(id);
            }
        }
    }
    (m, names)
}

/// One enemy out of the game's player list.
fn foe_of(p: &Value, cds: &HashMap<i64, f64>, names: &HashMap<String, i64>) -> Foe {
    let spells = ["summonerSpellOne", "summonerSpellTwo"]
        .iter()
        .map(|k| {
            let s = &p["summonerSpells"][k];
            let name = s["displayName"].as_str().unwrap_or("");
            let raw = s["rawDisplayName"].as_str().unwrap_or("");
            let mut id = spell_id(raw);
            if id == 0 {
                id = spell_by_name(name, names);
                // once per name: the list is read every few seconds
                static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());
                if let Ok(mut seen) = SEEN.lock() {
                    if !seen.iter().any(|s| s == raw) {
                        seen.push(raw.to_string());
                        crate::log_error("spells", &format!("raw spell name {raw:?} → {id}"));
                    }
                }
            }
            Spell {
                id,
                name: name.to_string(),
                base: cds.get(&id).copied().unwrap_or(0.0),
                ready_at: None,
            }
        })
        .collect();
    let boots = p["items"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|i| i["itemID"].as_i64() == Some(IONIAN));
    Foe {
        champ: p["championName"].as_str().unwrap_or("").to_string(),
        alias: p["rawChampionName"]
            .as_str()
            .unwrap_or("")
            .trim_start_matches("game_character_displayname_")
            .to_string(),
        haste: if boots { 10.0 } else { 0.0 },
        spells,
    }
}

/// The cooldown with the haste: base × 100 / (100 + haste).
fn cooldown(base: f64, haste: f64) -> f64 {
    base * 100.0 / (100.0 + haste)
}

/// The enemies and the clock from the game; the started cooldowns are kept (a new game, or other
/// enemies: they start over).
async fn refresh() -> Option<()> {
    let stats = riot::live_client("/liveclientdata/gamestats").await?;
    let now = stats["gameTime"].as_f64()?;
    crate::screen::follow_locale().await;
    let list = riot::live_client("/liveclientdata/playerlist").await?;
    let list = list.as_array()?;
    let me = riot::live_client("/liveclientdata/activeplayername").await;
    let me = me.as_ref().and_then(Value::as_str).unwrap_or("");
    let mine = list
        .iter()
        .find(|p| riot::player_id(p) == Some(me))
        .and_then(|p| p["team"].as_str())
        .unwrap_or("ORDER")
        .to_string();
    let (cds, names) = cooldowns().await;
    let mut foes: Vec<Foe> = list
        .iter()
        .filter(|p| p["team"].as_str().is_some_and(|t| t != mine))
        .map(|p| foe_of(p, &cds, &names))
        .collect();
    let mut g = GAME.lock().ok()?;
    let g = g.get_or_insert_with(Game::default);
    if now + 5.0 >= g.now {
        for f in &mut foes {
            if let Some(old) = g.foes.iter().find(|o| o.alias == f.alias) {
                for s in &mut f.spells {
                    s.ready_at = old
                        .spells
                        .iter()
                        .find(|o| o.id == s.id)
                        .and_then(|o| o.ready_at);
                }
            }
        }
    }
    g.foes = foes;
    g.blue = mine == "ORDER";
    g.now = now;
    g.read_at = now_ms();
    Some(())
}

/// What Live+ shows: { t, pings, foes: [{ champ, alias, haste, spells: [{ id, name, cd, left }] }] }
/// (left: seconds until back, null when up).
fn state_json() -> Value {
    let g = GAME.lock().unwrap();
    let Some(g) = g.as_ref() else {
        return json!({ "foes": [], "pings": pings_on() });
    };
    let t = g.clock();
    let foes: Vec<Value> = g
        .foes
        .iter()
        .map(|f| {
            json!({ "champ": f.champ, "alias": f.alias, "haste": f.haste,
            "spells": f.spells.iter().map(|s| json!({ "id": s.id, "name": s.name,
                "cd": cooldown(s.base, f.haste).round(),
                "left": s.ready_at.filter(|r| *r > t).map(|r| (r - t).ceil()) })).collect::<Vec<_>>() })
        })
        .collect();
    json!({ "t": t, "foes": foes, "pings": pings_on() })
}

pub async fn state() -> Value {
    if refresh().await.is_none() && !crate::watcher::game_on() {
        *GAME.lock().unwrap() = None;
    }
    state_json()
}

/// A click on an enemy's spell: its cooldown starts now (on) or is taken away.
pub async fn used(foe: usize, spell: usize, on: bool) -> Value {
    let _ = refresh().await;
    {
        let mut g = GAME.lock().unwrap();
        if let Some(g) = g.as_mut() {
            let t = g.clock();
            if let Some(f) = g.foes.get_mut(foe) {
                let haste = f.haste;
                if let Some(s) = f.spells.get_mut(spell) {
                    s.ready_at = on.then(|| t + cooldown(s.base, haste));
                }
            }
        }
    }
    state_json()
}

pub(crate) fn on_phase(p: &str) {
    if crate::watcher::IN_GAME.contains(&p) && !RUNNING.swap(true, SeqCst) {
        tauri::async_runtime::spawn(run());
    }
}

/// The chat read while the game runs: the first ping of an enemy's spell starts its cooldown.
async fn run() {
    // lines already counted (the chat shows a line for a while): text → when last seen (ms)
    let mut seen: HashMap<String, i64> = HashMap::new();
    let mut refreshed = 0i64;
    let mut looks = 0u32;
    // the last picture of new lines given to a recording (ms)
    let mut pic_at = 0i64;
    while crate::watcher::game_on() {
        sleep(LOOK_MS).await;
        // a recording (relic_eye.rs, setting relicRec) takes the chat's new lines – read on every look
        let recording = crate::relic_eye::chat_wanted();
        let pings = pings_on();
        // the relics' timers take the relics' pings (relics.rs): every 5th look is enough – the line
        // says when it was written
        let relic_pings = crate::relics::chat_wanted();
        if !(pings || recording || relic_pings) || !overlay::game_shown() {
            continue;
        }
        looks = looks.wrapping_add(1);
        if now_ms() - refreshed > 5000 {
            refreshed = now_ms();
            if refresh().await.is_none() {
                continue;
            }
        }
        let names: Vec<(String, Vec<String>)> = {
            let g = GAME.lock().unwrap();
            g.as_ref()
                .map(|g| {
                    g.foes
                        .iter()
                        .map(|f| {
                            (
                                f.champ.clone(),
                                f.spells.iter().map(|s| s.name.clone()).collect(),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        if names.is_empty() && !recording && !relic_pings {
            continue;
        }
        let Some(r) = overlay::game_rect() else {
            continue;
        };
        let (words, pic) =
            read_chat(r, recording || looks.is_multiple_of(READ_EVERY), recording).await;
        let now = now_ms();
        seen.retain(|_, at| now - *at < 30_000);
        let (clock, blue) = GAME
            .lock()
            .unwrap()
            .as_ref()
            .map_or((None, true), |g| (Some(g.clock()), g.blue));
        let mut fresh: Vec<usize> = vec![];
        for (n, line) in lines_of(&words) {
            // a relic's ping counts once read alike twice: every read goes there
            if let (true, Some(t)) = (relic_pings, clock) {
                crate::relics::chat_line(t, &line, blue);
            }
            let key = norm(&line);
            if key.len() < 4 || seen.insert(key, now).is_some() {
                continue;
            }
            fresh.push(n);
            if let (true, Some(t)) = (recording, clock) {
                crate::relic_eye::chat_line(t, &line);
            }
            if !pings {
                continue;
            }
            let Some((foe, spell, written)) = ping_of(&line, &names) else {
                continue;
            };
            let mut g = GAME.lock().unwrap();
            let Some(g) = g.as_mut() else { continue };
            let t = g.clock();
            // the time in front of the line when there is one (and it fits), else now
            let at = written
                .filter(|w| *w <= t + 2.0 && *w >= t - 60.0)
                .unwrap_or(t);
            let f = &mut g.foes[foe];
            let haste = f.haste;
            let s = &mut f.spells[spell];
            // only the first ping counts: while the spell is down, more pings change nothing
            if s.ready_at.is_none_or(|r| at >= r) {
                s.ready_at = Some(at + cooldown(s.base, haste));
            }
        }
        // the new lines as seen, at most every 2 s: their colours for what a relic's ping looks like
        if let (Some((px, w)), Some(t)) = (pic, clock) {
            if !fresh.is_empty() && now - pic_at >= 2000 {
                if let Some((cut, cw, ch)) = rows_of(&px, w, &words, &fresh) {
                    pic_at = now;
                    crate::relic_eye::chat_picture(t, cw, ch, &cut);
                }
            }
        }
    }
    *GAME.lock().unwrap() = None;
    RUNNING.store(false, SeqCst);
}

/// The chat's words as read off the screen – read only when `always` or when a ping's colours are
/// there – and with `keep` its picture (BGRA and its width).
async fn read_chat(
    (left, top, w, h): (i32, i32, i32, i32),
    always: bool,
    keep: bool,
) -> (Vec<Word>, Option<(Vec<u8>, usize)>) {
    let u = overlay::board_unit(w, h);
    let bw = ((CHAT_W * u).round() as i32).min(w);
    let y0 = (f64::from(h) * CHAT_Y.0).round() as i32;
    let bh = (f64::from(h) * CHAT_Y.1).round() as i32 - y0;
    tauri::async_runtime::spawn_blocking(move || {
        let px = grab_rect(left, top + y0, bw, bh)?;
        let band = (h / 68).max(12) as usize;
        if !always && !ping_colours(&px, bw as usize, band) {
            return None;
        }
        let kept = keep.then(|| (px.clone(), bw as usize));
        Some((read_words(px, bw, bh)?, kept))
    })
    .await
    .ok()
    .flatten()
    .unwrap_or_default()
}

/// The rows of the picture (BGRA, `w` wide) that hold the reader's lines `lines`, from the left edge
/// to the end of the widest, a few pixels around: (pixels, width, height).
fn rows_of(
    px: &[u8],
    w: usize,
    words: &[Word],
    lines: &[usize],
) -> Option<(Vec<u8>, usize, usize)> {
    let rows = px.len() / (w * 4).max(1);
    let mut b: Option<(f64, f64, f64)> = None;
    for x in words.iter().filter(|x| lines.contains(&x.line)) {
        let (t, d, r) = b.unwrap_or((f64::MAX, 0.0, 0.0));
        b = Some((t.min(x.y), d.max(x.y + x.h), r.max(x.x + x.w)));
    }
    let (t, d, r) = b?;
    let y0 = (t as usize).saturating_sub(4).min(rows);
    let y1 = ((d as usize) + 4).min(rows);
    let cw = ((r as usize) + 6).min(w);
    if y1 <= y0 || cw == 0 {
        return None;
    }
    let mut out = Vec::with_capacity(cw * (y1 - y0) * 4);
    for y in y0..y1 {
        out.extend_from_slice(&px[y * w * 4..(y * w + cw) * 4]);
    }
    Some((out, cw, y1 - y0))
}

/// A ping's colours somewhere in the picture (BGRA, `w` wide): in one band of `band` rows the red of
/// the enemy's name and the gold of the spell, at least 10 pixels each. Measured on a 1920×1080 chat
/// over snow and presents: every ping line 22+ of both, the ground none of the red.
fn ping_colours(px: &[u8], w: usize, band: usize) -> bool {
    let rows = px.len() / (w * 4).max(1);
    let mut red = vec![0u32; rows];
    let mut gold = vec![0u32; rows];
    for (y, row) in px.chunks_exact(w * 4).enumerate() {
        for p in row.as_chunks::<4>().0 {
            let (b, g, r) = (i32::from(p[0]), i32::from(p[1]), i32::from(p[2]));
            if r >= 170 && g <= 110 && b <= 120 && r - g.max(b) >= 80 {
                red[y] += 1;
            } else if r >= 180 && (140..=195).contains(&g) && b <= 130 && r - b >= 75 && r - g >= 10
            {
                gold[y] += 1;
            }
        }
    }
    let step = (band / 2).max(1);
    (0..rows).step_by(step).any(|y0| {
        let y1 = (y0 + band).min(rows);
        red[y0..y1].iter().sum::<u32>() >= 10 && gold[y0..y1].iter().sum::<u32>() >= 10
    })
}

/// Words to lines (the reader's own lines, with their numbers).
fn lines_of(words: &[Word]) -> Vec<(usize, String)> {
    let mut lines: Vec<(usize, String)> = vec![];
    for w in words {
        match lines.last_mut() {
            Some((l, s)) if *l == w.line => {
                s.push(' ');
                s.push_str(&w.text);
            }
            _ => lines.push((w.line, w.text.clone())),
        }
    }
    lines
}

/// A chat line pinging an enemy's spell ("01:18 Qvitlaren (Illaoi): Nami Flash"): which enemy, which
/// of the two spells and the game time in front of it (when there is one). The line has to end
/// with the champion and the spell (a few letters misread are fine); a time behind it is skipped.
pub fn ping_of(line: &str, foes: &[(String, Vec<String>)]) -> Option<(usize, usize, Option<f64>)> {
    let text = norm(line);
    let text = text.trim_end_matches(|c: char| c.is_ascii_digit());
    let tail: Vec<char> = text.chars().map(alike).collect();
    let mut best: Option<(usize, usize, usize)> = None;
    for (i, (champ, spells)) in foes.iter().enumerate() {
        for (j, spell) in spells.iter().enumerate() {
            let want: String = norm(&format!("{champ}{spell}"))
                .chars()
                .map(alike)
                .collect();
            let n = want.chars().count();
            if n < 4 {
                continue;
            }
            let allowed = (n / 6).max(1);
            // the end of the line, one letter more or less (a letter lost or one read twice)
            for len in [n, n + 1, n.saturating_sub(1)] {
                if len == 0 || len > tail.len() {
                    continue;
                }
                let end: String = tail[tail.len() - len..].iter().collect();
                let e = edits(&end, &want);
                if e <= allowed && best.is_none_or(|b| e < b.2) {
                    best = Some((i, j, e));
                }
            }
        }
    }
    let (i, j, _) = best?;
    Some((i, j, written_time(line)))
}

/// Letters the reader mixes up in the chat's small font count as one: I, l and 1 ("Ignite" read
/// as "lgnlte" is two edits where one is allowed – Garen Ignite pings went unseen 2026-12-11), 0 and o.
/// Letters with marks count as theirs without ("ä" as "a", "ř" as "r", "ồ" as "o"): the reader may
/// leave a mark off, and a game in German or Czech pings with them.
pub(crate) fn alike(c: char) -> char {
    match c {
        'l' | '1' | '|' => 'i',
        '0' => 'o',
        c if c.is_ascii() => c,
        c => plain_letter(c),
    }
}

/// A Latin letter without its marks (Windows takes them apart: "ä" = "a" + "̈"); others as they are.
fn plain_letter(c: char) -> char {
    use std::sync::OnceLock;
    static PLAIN: OnceLock<HashMap<char, char>> = OnceLock::new();
    let m = PLAIN.get_or_init(|| {
        use windows::Win32::Globalization::{NormalizationD, NormalizeString};
        let mut m: HashMap<char, char> = (0xC0u32..0x250)
            .chain(0x1E00..0x1F00)
            .filter_map(char::from_u32)
            .filter_map(|c| {
                let mut src = [0u16; 2];
                let src = c.encode_utf16(&mut src);
                let mut out = [0u16; 8];
                // SAFETY: both buffers are slices of the given length
                let n = unsafe { NormalizeString(NormalizationD, src, Some(&mut out)) };
                let b = char::from_u32(u32::from(out[0]))
                    .filter(|b| n > 0 && b.is_ascii_alphabetic())?;
                Some((c, b.to_ascii_lowercase()))
            })
            .collect();
        // letters Windows keeps whole
        for (a, b) in [
            ('ł', 'l'),
            ('đ', 'd'),
            ('ı', 'i'),
            ('ø', 'o'),
            ('ß', 's'),
            ('æ', 'a'),
            ('œ', 'o'),
        ] {
            m.insert(a, b);
        }
        m
    });
    m.get(&c).copied().unwrap_or(c)
}

/// "01:18 …" in front of a line: the game second (None without one).
pub(crate) fn written_time(line: &str) -> Option<f64> {
    let head: String = line.chars().take_while(|c| !c.is_alphabetic()).collect();
    let d: Vec<u32> = head.chars().filter_map(|c| c.to_digit(10)).collect();
    if !(3..=4).contains(&d.len()) || !head.contains(':') {
        return None;
    }
    let (m, s) = if d.len() == 3 {
        (d[0], d[1] * 10 + d[2])
    } else {
        (d[0] * 10 + d[1], d[2] * 10 + d[3])
    };
    (s < 60).then(|| f64::from(m * 60 + s))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn foes() -> Vec<(String, Vec<String>)> {
        vec![
            ("Illaoi".into(), vec!["Flash".into(), "Teleport".into()]),
            ("Nami".into(), vec!["Heal".into(), "Flash".into()]),
        ]
    }

    /// A German game: the game's names (with their marks) against a line the reader left them off
    #[test]
    fn pings_in_a_german_game() {
        let f = vec![(
            "Nami".to_string(),
            vec!["Entzünden".to_string(), "Blitz".to_string()],
        )];
        assert_eq!(
            ping_of("01:17 Qvitlaren (Illaoi): Nami – Entzunden", &f),
            Some((0, 0, Some(77.0)))
        );
        assert_eq!(
            ping_of("01:17 Qvitlaren (Illaoi): Nami – Blitz", &f),
            Some((0, 1, Some(77.0)))
        );
        assert_eq!(alike('Ř'), 'r');
        assert_eq!(alike('ồ'), 'o');
        assert_eq!(alike('ł'), 'l');
        assert_eq!(alike('ж'), 'ж');
    }

    /// The lines as Windows read them off a 1920×1080 chat (2026-12-11), misreadings included.
    #[test]
    fn pings_are_found_in_what_the_reader_made_of_the_chat() {
        let f = foes();
        assert_eq!(
            ping_of("01:17 Qvitlaren (Illaoi): Nami Heal", &f),
            Some((1, 0, Some(77.0)))
        );
        assert_eq!(
            ping_of("01 : 18 QvitlarénÅlllaoi): Nami Flash", &f),
            Some((1, 1, Some(78.0)))
        );
        assert_eq!(
            ping_of("01:17 Qvit\\pren (Illaoi).: Nami Heal", &f),
            Some((1, 0, Some(77.0)))
        );
        // no time in front (timestamps off) and one letter misread
        assert_eq!(
            ping_of("Qvitlaren (Illaoi): Nami F1ash", &f),
            Some((1, 1, None))
        );
        // the sender is no enemy's ping; a cut line is none
        assert_eq!(ping_of("01 : 17 Qvitlaren (Ill Heal", &f), None);
        assert_eq!(ping_of("Type /help for a list of commands", &f), None);
        assert_eq!(ping_of("01:18 Qvitlaren (Nami): gg", &f), None);
    }

    /// I, l and 1 mixed up (and O and 0) are no edit: "Garen Ignite" read as "Garen lgnlte"
    #[test]
    fn letters_the_reader_mixes_up() {
        let f = vec![("Garen".into(), vec!["Flash".into(), "Ignite".into()])];
        for line in [
            "12:05 Someone (Ahri): Garen Ignite",
            "12:05 Someone (Ahri): Garen lgnlte",
            "12:05 Someone (Ahri): Garen 1gnite",
            "Garen Ign|te",
        ] {
            assert_eq!(ping_of(line, &f).map(|p| p.1), Some(1), "{line}");
        }
        assert_eq!(ping_of("12:05 Someone (Ahri): Garen lgnore", &f), None);
    }

    /// A picture (BGRA) of snow-like ground with blocks of the ping's red and gold in it.
    fn picture(w: usize, h: usize, blocks: &[(usize, usize, [u8; 3])]) -> Vec<u8> {
        let mut px = [235u8, 230, 225, 255].repeat(w * h);
        for &(x0, y0, [r, g, b]) in blocks {
            for y in y0..y0 + 8 {
                for x in x0..x0 + 6 {
                    let i = (y * w + x) * 4;
                    px[i..i + 4].copy_from_slice(&[b, g, r, 255]);
                }
            }
        }
        px
    }

    #[test]
    fn the_reader_runs_only_where_a_pings_colours_are() {
        let (red, gold) = ([212, 60, 71], [205, 170, 95]);
        // name and spell on one line
        let both = picture(200, 60, &[(20, 30, red), (60, 30, gold)]);
        assert!(ping_colours(&both, 200, 16));
        // only gold (the "/help" line) or red and gold far apart: no ping
        let gold_only = picture(200, 60, &[(20, 30, gold), (60, 30, gold)]);
        assert!(!ping_colours(&gold_only, 200, 16));
        let apart = picture(200, 60, &[(20, 2, red), (60, 50, gold)]);
        assert!(!ping_colours(&apart, 200, 16));
        assert!(!ping_colours(&picture(200, 60, &[]), 200, 16));
    }

    /// On a real chat picture (RS_CHAT_PIC=<bgra file>,<width>): read or not
    #[test]
    #[ignore]
    fn ping_colours_on_a_picture() {
        let Ok(v) = std::env::var("RS_CHAT_PIC") else {
            return;
        };
        let (file, w) = v.split_once(',').unwrap();
        let px = std::fs::read(file).unwrap();
        let w: usize = w.parse().unwrap();
        let t = std::time::Instant::now();
        let hit = ping_colours(&px, w, 16);
        println!("ping colours: {hit} ({:?})", t.elapsed());
    }

    /// The new lines' rows out of the chat's picture: from the left edge to the widest word's end
    #[test]
    fn the_rows_of_new_lines() {
        let w = 100;
        let px: Vec<u8> = (0..w * 50)
            .flat_map(|i| [(i / w) as u8, 0, 0, 255])
            .collect();
        let word = |x: f64, y: f64, line| Word {
            x,
            y,
            w: 20.0,
            h: 10.0,
            text: "x".into(),
            line,
        };
        let words = [word(5.0, 10.0, 0), word(30.0, 30.0, 1), word(60.0, 31.0, 1)];
        let (cut, cw, ch) = rows_of(&px, w, &words, &[1]).unwrap();
        assert_eq!((cw, ch), (86, 19)); // x to 80 + 6, rows 26 to 44
        assert_eq!(cut[0], 26);
        assert_eq!(cut.len(), cw * ch * 4);
        assert_eq!(rows_of(&px, w, &words, &[7]), None);
    }

    #[test]
    fn spells_by_their_raw_names() {
        assert_eq!(
            spell_id("GeneratedTip_SummonerSpell_SummonerFlash_DisplayName"),
            4
        );
        assert_eq!(
            spell_id("GeneratedTip_SummonerSpell_S12_SummonerTeleportUpgrade_DisplayName"),
            12
        );
        assert_eq!(
            spell_id("GeneratedTip_SummonerSpell_SummonerDot_DisplayName"),
            14
        );
        assert_eq!(
            spell_id("GeneratedTip_SummonerSpell_SummonerHaste_DisplayName"),
            6
        );
        assert_eq!(spell_id(""), 0);
        // without the "Summoner…" part: the whole raw name
        assert_eq!(spell_id("GeneratedTip_Spell_NeekoFlash_DisplayName"), 4);
        assert_eq!(spell_id("GeneratedTip_SummonerSpell_DisplayName"), 0);
        // by the shown name: the game data's, then English
        let names: HashMap<String, i64> = [("blitz".to_string(), 4)].into_iter().collect();
        assert_eq!(spell_by_name("Blitz", &names), 4);
        assert_eq!(spell_by_name("Mark", &names), 32);
        assert_eq!(spell_by_name("", &names), 0);
        assert_eq!(spell_by_name("Hexflash", &names), 0);
    }

    #[test]
    fn ionian_boots_shorten_the_cooldown() {
        let p = json!({ "championName": "Nami", "rawChampionName": "game_character_displayname_Nami",
            "items": [{ "itemID": 3158 }],
            "summonerSpells": { "summonerSpellOne": { "displayName": "Flash", "rawDisplayName": "GeneratedTip_SummonerSpell_SummonerFlash_DisplayName" },
                "summonerSpellTwo": { "displayName": "Heal", "rawDisplayName": "GeneratedTip_SummonerSpell_SummonerHeal_DisplayName" } } });
        let cds: HashMap<i64, f64> = [(4, 300.0), (7, 240.0)].into_iter().collect();
        let f = foe_of(&p, &cds, &HashMap::new());
        assert_eq!(f.alias, "Nami");
        assert_eq!(f.haste, 10.0);
        assert_eq!(f.spells[0].name, "Flash");
        assert!((cooldown(f.spells[0].base, f.haste) - 272.73).abs() < 0.01);
    }

    #[test]
    fn a_written_time() {
        assert_eq!(written_time("01:18 Qvitlaren"), Some(78.0));
        assert_eq!(written_time("12:05 x"), Some(725.0));
        assert_eq!(written_time("01 Qvitlaren"), None);
        assert_eq!(written_time("Qvitlaren 01:18"), None);
    }
}
