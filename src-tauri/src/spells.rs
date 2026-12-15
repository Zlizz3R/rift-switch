//! The summoner spells in a running game (Live): when each one is back. The own team's are read off
//! the scoreboard while Tab is held (tabspells.rs, `on_tab`). An enemy's, or one not seen there: its
//! cooldown starts with a click on it in the app, or with the first ping of it in the team chat
//! ("Nami Flash", setting "spellPings"). The chat is read off the screen with Windows' own text
//! recognition: the game's lower left part, about once a second while the game is in front. The game
//! tells no one an enemy's cooldowns – only what the player clicks or the team pings counts. Live copies
//! the running ones as a line for the team chat ("Nami Flash 14:32, …", `share`); such a line in the chat
//! sets those times, from whoever pasted it (`shared_of`).
//! The cooldown is the game data's, less with Ionian Boots (10 summoner spell haste; Cosmic Insight
//! can't be seen). Nothing is sent to the game.
use super::*;
use crate::screen::{edits, grab_rect, norm, read_words, Word};
use crate::tabspells::Dial;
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
/// alone about 4 % of a core all game. A ping that stands there is read twice, not on every look
/// (`Pings`, 2026-12-14).
const READ_EVERY: u32 = 5;
/// Ionian Boots of Lucidity: 10 summoner spell haste
const IONIAN: i64 = 3158;
/// The top lane quest's reward for a top without Teleport: one more summoner spell, an Unleashed
/// Teleport every 390 s (the wiki, read 2026-12-14: 420 until patch 26.19; item 1220 in the stored
/// games). In the top lane alone the quest is done at 14:25 at the latest.
const TOP_TELEPORT: i64 = 1220;
const TOP_TELEPORT_CD: f64 = 390.0;
const TOP_QUEST_DONE: f64 = 865.0;
const TELEPORT: i64 = 12;
const SMITE: i64 = 11;

#[derive(Clone, Debug, Default, PartialEq)]
struct Spell {
    id: i64,
    /// the name the game shows (its language – the chat's)
    name: String,
    /// the cooldown without haste
    base: f64,
    /// game second it is back
    ready_at: Option<f64>,
    /// what Tab showed of this cooldown
    tab: Seen,
}

/// A spell's cooldown as read off the scoreboard (tabspells.rs).
#[derive(Clone, Debug, Default, PartialEq)]
struct Seen {
    /// the first read of the running cooldown: (game second, share that is over)
    first: Option<(f64, f64)>,
    /// a read that doesn't fit what is known, waiting for a second one that says the same:
    /// (game second, share; None: up)
    odd: Option<(f64, Option<f64>)>,
}

/// Two shares of a cooldown closer than this are the same (the hand is read to about 2 %).
const SAME: f64 = 0.05;

impl Spell {
    /// Tab shows the spell with `part` of its cooldown over (None: it is up) at `now`; `total`: how long
    /// the cooldown should be. Two reads far enough apart tell how long it really is (Cosmic Insight
    /// can't be seen otherwise).
    fn on_tab(&mut self, now: f64, part: Option<f64>, total: f64) {
        if total <= 0.0 {
            return;
        }
        let left = self.ready_at.map_or(0.0, |r| r - now).max(0.0);
        let fits = match part {
            Some(p) => left > 0.0 && (left / total - (1.0 - p)).abs() < 0.2,
            None => left < 3.0,
        };
        if !fits && left > 0.0 {
            let again = self.tab.odd.is_some_and(|(t, p)| match (p, part) {
                (None, None) => true,
                (Some(a), Some(b)) => {
                    (a + (now - t) / total - b).abs() < SAME + (now - t) / total * 0.2
                }
                _ => false,
            });
            if !again {
                self.tab.odd = Some((now, part));
                return;
            }
            self.tab = Seen::default();
        }
        self.tab.odd = None;
        let Some(p) = part else {
            self.ready_at = None;
            self.tab.first = None;
            return;
        };
        let mut long = total;
        match self.tab.first {
            Some((t, q)) if p + SAME >= q && left > 0.0 => {
                let real = (now - t) / (p - q).max(0.01);
                if p - q >= 0.25 && (0.6 * total..1.1 * total).contains(&real) {
                    long = real;
                }
            }
            _ => self.tab.first = Some((now, p)),
        }
        self.ready_at = Some(now + (1.0 - p) * long);
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Foe {
    /// the player (the game's list has the same one all game, Neeko's champion changes in it)
    who: String,
    /// the champion's name the game shows, and its alias ("MonkeyKing") for the icon
    champ: String,
    alias: String,
    haste: f64,
    spells: Vec<Spell>,
}

#[derive(Default)]
struct Game {
    foes: Vec<Foe>,
    /// the own team, the player too (Live's cards show their spells; the chat isn't read for them)
    mates: Vec<Foe>,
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
                tab: Seen::default(),
            }
        })
        .collect();
    let boots = p["items"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|i| i["itemID"].as_i64() == Some(IONIAN));
    Foe {
        who: riot::player_id(p).unwrap_or("").to_string(),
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

/// The top laner has the quest's Teleport: the game's item list says so, or it is late enough.
fn top_teleport(p: &Value, mode: &str, now: f64) -> bool {
    let item = p["items"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|i| i["itemID"].as_i64() == Some(TOP_TELEPORT));
    item || mode == "CLASSIC" && p["position"] == "TOP" && now >= TOP_QUEST_DONE
}

/// The enemies read anew, with what is known of them: the started cooldowns, the quest's Teleport,
/// and the champion each one began as – Neeko in another's shape (a champion, a minion) is listed as
/// that one (user 2026-12-13).
fn keep_known(foes: &mut [Foe], old: &[Foe]) {
    for f in foes {
        let Some(o) = old.iter().find(|o| {
            if f.who.is_empty() {
                o.alias == f.alias
            } else {
                o.who == f.who
            }
        }) else {
            continue;
        };
        if o.alias != f.alias {
            (f.champ, f.alias) = (o.champ.clone(), o.alias.clone());
            f.spells = o.spells.clone();
            continue;
        }
        for s in &mut f.spells {
            if let Some(x) = o.spells.iter().find(|x| x.id == s.id) {
                (s.ready_at, s.tab) = (x.ready_at, x.tab.clone());
            }
        }
        if let Some(t) = o.spells.get(2).filter(|_| f.spells.len() == 2) {
            f.spells.push(t.clone());
        }
    }
}

/// When a ping was made: the time in front of its line; now without one, or with one that can't be (in
/// the future: misread). None: an old line, seen again when the chat is opened – it started the
/// cooldown anew (review 2026-12-12).
fn pinged_at(written: Option<f64>, now: f64) -> Option<f64> {
    match written {
        Some(w) if w < now - 60.0 => None,
        Some(w) if w <= now + 2.0 => Some(w),
        _ => Some(now),
    }
}

/// A ping this close to the end of a running cooldown (seconds) starts it anew: the timer was off, or
/// the spell was used again right away (user 2026-12-15). Earlier pings change nothing – the team pings
/// a spell several times while it is down.
const REPING: f64 = 30.0;

/// When a pinged spell is back, if the ping changes it: the first ping starts the cooldown, so does one
/// in its last `REPING` seconds (at most its last third, for short ones).
fn after_ping(ready_at: Option<f64>, at: f64, cd: f64) -> Option<f64> {
    match ready_at {
        Some(r) if at < r - REPING.min(cd / 3.0) => None,
        _ => Some(at + cd),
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
    // without an answer the last one stays: taken for blue side, the teams swapped and every cooldown
    // was gone (review 2026-12-12)
    let me = riot::live_client("/liveclientdata/activeplayername").await?;
    let me = me.as_str()?;
    let mine = list
        .iter()
        .find(|p| riot::player_id(p) == Some(me))
        .and_then(|p| p["team"].as_str())?
        .to_string();
    let (cds, names) = cooldowns().await;
    let (ours, theirs): (Vec<&Value>, Vec<&Value>) = list
        .iter()
        .filter(|p| p["team"].is_string())
        .partition(|p| p["team"] == mine.as_str());
    let of = |l: &[&Value]| -> Vec<Foe> { l.iter().map(|p| foe_of(p, &cds, &names)).collect() };
    let (mut foes, mut mates) = (of(&theirs), of(&ours));
    let mut g = GAME.lock().ok()?;
    let g = g.get_or_insert_with(Game::default);
    if now + 5.0 >= g.now {
        keep_known(&mut foes, &g.foes);
        keep_known(&mut mates, &g.mates);
    }
    let mode = stats["gameMode"].as_str().unwrap_or("");
    let all = foes.iter_mut().zip(&theirs);
    for (f, p) in all.chain(mates.iter_mut().zip(&ours)) {
        if f.spells.iter().all(|s| s.id != TELEPORT) && top_teleport(p, mode, now) {
            // (its name in the game's language, as the chat's pings say it)
            let name = names
                .iter()
                .find(|(_, id)| **id == TELEPORT)
                .map_or("Teleport", |x| x.0.as_str());
            f.spells.push(Spell {
                id: TELEPORT,
                name: name.to_string(),
                base: TOP_TELEPORT_CD,
                ready_at: None,
                tab: Seen::default(),
            });
        }
    }
    g.foes = foes;
    g.mates = mates;
    g.blue = mine == "ORDER";
    g.now = now;
    g.read_at = now_ms();
    Some(())
}

/// What Live shows: { t, pings, foes: [{ who, champ, alias, haste, spells: [{ id, name, cd, left }] }],
/// mates: the own team the same way } (who: the Riot ID; left: seconds until back, null when up).
fn state_json() -> Value {
    let g = GAME.lock().unwrap();
    let Some(g) = g.as_ref() else {
        return json!({ "foes": [], "mates": [], "pings": pings_on() });
    };
    let t = g.clock();
    let of = |l: &[Foe]| -> Vec<Value> {
        l.iter()
            .map(|f| {
                json!({ "who": f.who, "champ": f.champ, "alias": f.alias, "haste": f.haste,
                "spells": f.spells.iter().map(|s| json!({ "id": s.id, "name": s.name,
                    "cd": cooldown(s.base, f.haste).round(),
                    "left": s.ready_at.filter(|r| *r > t).map(|r| (r - t).ceil()) })).collect::<Vec<_>>() })
            })
            .collect()
    };
    json!({ "t": t, "foes": of(&g.foes), "mates": of(&g.mates), "pings": pings_on() })
}

pub async fn state() -> Value {
    if refresh().await.is_none() && !crate::watcher::game_on() {
        *GAME.lock().unwrap() = None;
    }
    let mut v = state_json();
    // the own skills that are full: Live takes them out of the order
    if let Some(me) = riot::live_client("/liveclientdata/activeplayer").await {
        v["maxed"] = json!(crate::skillhint::maxed(&me));
    }
    v
}

/// A click on a player's spell: its cooldown starts now (on) or is taken away. `foe`: the place in
/// `foes`, from 100 on the one in `mates`.
pub async fn used(foe: usize, spell: usize, on: bool) -> Value {
    let _ = refresh().await;
    {
        let mut g = GAME.lock().unwrap();
        if let Some(g) = g.as_mut() {
            let t = g.clock();
            let one = match foe.checked_sub(100) {
                Some(i) => g.mates.get_mut(i),
                None => g.foes.get_mut(foe),
            };
            if let Some(f) = one {
                let haste = f.haste;
                if let Some(s) = f.spells.get_mut(spell) {
                    s.ready_at = on.then(|| t + cooldown(s.base, haste));
                    s.tab = Seen::default();
                }
            }
        }
    }
    state_json()
}

/// What the scoreboard shows of the own team's spells (tabspells.rs): player by player, the two spells
/// in the game's order. Smite isn't taken: its clock is a charge's.
pub(crate) async fn on_tab(read: Vec<(String, [Dial; 2])>) {
    let known = GAME
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|g| now_ms() - g.read_at < 5000);
    let at = now_ms();
    if !known && refresh().await.is_none() {
        return;
    }
    let mut g = GAME.lock().unwrap();
    let Some(g) = g.as_mut() else { return };
    // (the moment of the picture, not after the game's answers)
    let t = g.clock() - (now_ms() - at) as f64 / 1000.0;
    for (who, dials) in read {
        let Some(f) = g.mates.iter_mut().find(|f| f.who == who) else {
            continue;
        };
        let haste = f.haste;
        for (s, d) in f.spells.iter_mut().zip(dials) {
            let part = match d {
                Dial::Up => None,
                Dial::Down(p) => Some(p),
                Dial::Unclear => continue,
            };
            if s.id != SMITE {
                s.on_tab(t, part, cooldown(s.base, haste));
            }
        }
    }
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
    let mut pings_seen = Pings::default();
    while crate::watcher::game_on() {
        sleep(LOOK_MS).await;
        // a recording (relic_eye.rs, setting relicRec) takes the chat's new lines – read on every look
        let recording = crate::relic_eye::chat_wanted();
        let pings = pings_on();
        // the relics' timers take the relics' pings (relics.rs): every 5th look is enough – the line
        // says when it was written
        let relic_pings = crate::relics::chat_wanted();
        if !(pings || recording || relic_pings) || !overlay::game_uncovered() {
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
        let (words, pic) = read_chat(
            r,
            recording || looks.is_multiple_of(READ_EVERY),
            recording,
            &mut pings_seen,
        )
        .await;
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
            // timers a teammate shared (or the player pasted): taken as they are
            let shared = shared_of(&line, &names);
            if !shared.is_empty() {
                let mut g = GAME.lock().unwrap();
                let Some(g) = g.as_mut() else { continue };
                let t = g.clock();
                for (foe, spell, back) in shared {
                    let Some(f) = g.foes.get_mut(foe) else {
                        continue;
                    };
                    let haste = f.haste;
                    if let Some(s) = f.spells.get_mut(spell) {
                        if shared_fits(back, t, cooldown(s.base, haste)) {
                            s.ready_at = Some(back);
                        }
                    }
                }
                continue;
            }
            let Some((foe, spell, written)) = ping_of(&line, &names) else {
                continue;
            };
            let mut g = GAME.lock().unwrap();
            let Some(g) = g.as_mut() else { continue };
            let t = g.clock();
            let Some(at) = pinged_at(written, t) else {
                continue;
            };
            let Some(f) = g.foes.get_mut(foe) else {
                continue;
            };
            let haste = f.haste;
            let Some(s) = f.spells.get_mut(spell) else {
                continue;
            };
            if let Some(back) = after_ping(s.ready_at, at, cooldown(s.base, haste)) {
                s.ready_at = Some(back);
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
    last: &mut Pings,
) -> (Vec<Word>, Option<(Vec<u8>, usize)>) {
    let u = overlay::board_unit(w, h);
    let bw = ((CHAT_W * u).round() as i32).min(w);
    let y0 = (f64::from(h) * CHAT_Y.0).round() as i32;
    let bh = (f64::from(h) * CHAT_Y.1).round() as i32 - y0;
    let mut seen = std::mem::take(last);
    let (seen, read) = tauri::async_runtime::spawn_blocking(move || {
        let band = (h / 68).max(12) as usize;
        let look = crate::perf::timed("chat look", || {
            let px = grab_rect(left, top + y0, bw, bh)?;
            let ping = seen.new_in(ping_rows(&px, bw as usize, band));
            Some((px, always || ping))
        });
        let Some((px, true)) = look else {
            return (seen, None);
        };
        let kept = keep.then(|| (px.clone(), bw as usize));
        let words = crate::perf::timed("chat text", || read_words(px, bw, bh));
        (seen, words.map(|w| (w, kept)))
    })
    .await
    .unwrap_or_default();
    *last = seen;
    read.unwrap_or_default()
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
/// the enemy's name and the gold of the spell, at least 10 pixels each – or much red alone (60+: the
/// "Kog'Maw used Flash" pings off the scoreboard look all red, 2026-12-11). Measured on a 1920×1080
/// chat over snow and presents: every ping line 22+ of both, the ground none of the red.
#[cfg(test)]
fn ping_colours(px: &[u8], w: usize, band: usize) -> bool {
    ping_rows(px, w, band).iter().any(|&b| pinged(b))
}

/// Red and gold pixels of one band as a ping has them.
fn pinged((r, g): (u32, u32)) -> bool {
    r >= 60 || (r >= 10 && g >= 10)
}

/// The pings' colours as last read: a line that stands there for a while is the same to the reader.
#[derive(Default)]
struct Pings {
    bands: Vec<(u32, u32)>,
    reads: u32,
}
impl Pings {
    /// Whether there are pings worth reading: other ones than at the last reads (a new line moves the
    /// others up), or these were read only once (a relic's ping counts once read alike twice).
    fn new_in(&mut self, bands: Vec<(u32, u32)>) -> bool {
        // what isn't a ping is the ground and moves: no matter
        let now: Vec<(u32, u32)> = bands
            .into_iter()
            .map(|b| if pinged(b) { b } else { (0, 0) })
            .collect();
        let all: u32 = now.iter().map(|b| b.0 + b.1).sum();
        if all == 0 {
            *self = Self::default();
            return false;
        }
        let off: u32 = now
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let was = self.bands.get(i).copied().unwrap_or_default();
                b.0.abs_diff(was.0) + b.1.abs_diff(was.1)
            })
            .sum();
        if off * 8 > all {
            *self = Self {
                bands: now,
                reads: 0,
            };
        }
        self.reads += 1;
        self.reads <= 2
    }
}

/// The red and the gold pixels in each band of `band` rows (they overlap by half).
pub(crate) fn ping_rows(px: &[u8], w: usize, band: usize) -> Vec<(u32, u32)> {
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
    (0..rows)
        .step_by(step)
        .map(|y0| {
            let y1 = (y0 + band).min(rows);
            (red[y0..y1].iter().sum(), gold[y0..y1].iter().sum())
        })
        .collect()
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

/// How a ping of an enemy's spell reads in the chat: "Nami Flash" (`game_ping_[summoner]_enemy`, in
/// every language the champion and the spell, maybe a dash or a dot between) and, pinged off the
/// scoreboard, "Nami used Flash" (`game_ping_[summoner]_enemyalternative`, its words per language;
/// read from CommunityDragon's copy of the game's string tables, 2026-12-11). {c} the champion, {s}
/// the spell. All languages at once: the reader may read in another language than the game's, and
/// a line has to end with the champion's name and the spell anyway. Before 2026-12-11 only the first
/// was known: the second form's pings went unseen.
const PING_FORMS: [&str; 23] = [
    "{c} {s}",
    "{c} used {s}",
    "تم استخدام {s} من قبل {c}",
    "{c} použil(a) {s}",
    "{c} hat {s} benutzt",
    "{c} χρησιμοποίησε {s}",
    "{c} ha usado {s}.",
    "{c} usó {s}",
    "{c} a utilisé {s}",
    "{c} a következőt használta: {s}",
    "{c} menggunakan {s}",
    "{c} ha utilizzato {s}",
    "{c}が{s}を使用",
    "{c} 님이 {s} 사용",
    "{c} używa: {s}",
    "{c} usou {s}",
    "{c} a folosit {s}",
    "{c} использует {s}",
    "{c} ใช้ {s}",
    "{c}, {s} kullandı.",
    "{c} đã sử dụng {s}",
    "{c}使用了{s}",
    "{c}已使用{s}",
];

/// A chat line pinging an enemy's spell ("01:18 Qvitlaren (Illaoi): Nami Flash", "… Nami used
/// Flash"): which enemy, which of the two spells and the game time in front of it (when there is
/// one). The line has to end with one of the `PING_FORMS` (a few letters misread are fine); a time
/// behind it is skipped.
pub fn ping_of(line: &str, foes: &[(String, Vec<String>)]) -> Option<(usize, usize, Option<f64>)> {
    let text = norm(line);
    let text = text.trim_end_matches(|c: char| c.is_ascii_digit());
    let tail: Vec<char> = text.chars().map(alike).collect();
    let mut best: Option<(usize, usize, usize)> = None;
    for (i, (champ, spells)) in foes.iter().enumerate() {
        for (j, spell) in spells.iter().enumerate() {
            if norm(&format!("{champ}{spell}")).chars().count() < 4 {
                continue;
            }
            for form in PING_FORMS {
                let want: String = norm(&form.replace("{c}", champ).replace("{s}", spell))
                    .chars()
                    .map(alike)
                    .collect();
                let n = want.chars().count();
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
    }
    let (i, j, _) = best?;
    Some((i, j, written_time(line)))
}

/// "14:32" (or "14.32", as the reader may see it): the game second.
fn clock_of(token: &str) -> Option<f64> {
    let (m, s) = token.split_once([':', '.'])?;
    let num = |x: &str| {
        (!x.is_empty() && x.len() <= 2 && x.chars().all(|c| c.is_ascii_digit()))
            .then(|| x.parse::<u32>().ok())
            .flatten()
    };
    let (m, s) = (num(m)?, num(s)?);
    (s < 60 && token.len() >= 4).then(|| f64::from(m * 60 + s))
}

/// Timers shared in the chat (Live's "Copy for chat", user 2026-12-15): "Nami Flash 14:32, Lee Sin
/// Flash 15:10" – each enemy's spell with the game time it is back, the parts parted by commas. Which
/// enemy, which spell, back when; empty when no part ends with a time (a ping: `ping_of`).
pub fn shared_of(line: &str, foes: &[(String, Vec<String>)]) -> Vec<(usize, usize, f64)> {
    line.split(',')
        .filter_map(|part| {
            let part = part.trim().trim_end_matches(['.', ' ']);
            let (head, last) = part.rsplit_once(char::is_whitespace)?;
            let back = clock_of(last.trim())?;
            let (i, j, _) = ping_of(head, foes)?;
            Some((i, j, back))
        })
        .collect()
}

/// A shared time is taken when it lies ahead and within the spell's cooldown (an old line pasted again,
/// or a misread, is no news).
fn shared_fits(back: f64, now: f64, cd: f64) -> bool {
    back > now + 2.0 && back <= now + cd + 5.0
}

/// The enemies' spells that are down, as `shared_of` reads them: "Nami Flash 14:32, Lee Sin Flash 15:10".
fn share_line(g: &Game) -> String {
    let t = g.clock();
    g.foes
        .iter()
        .flat_map(|f| {
            f.spells.iter().filter_map(move |s| {
                let r = s.ready_at.filter(|r| *r > t)?.ceil() as i64;
                Some(format!("{} {} {}:{:02}", f.champ, s.name, r / 60, r % 60))
            })
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Live's "Copy for chat": the line to paste into the team chat ("" when no enemy spell is down).
pub async fn share() -> Value {
    let _ = refresh().await;
    let g = GAME.lock().unwrap();
    json!({ "text": g.as_ref().map(share_line).unwrap_or_default() })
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

    /// A line shared for the chat is read back: each enemy's spell with the time it is back
    #[test]
    fn shared_timers_are_read_back() {
        let f = vec![
            (
                "Nami".to_string(),
                vec!["Heal".to_string(), "Flash".to_string()],
            ),
            (
                "Lee Sin".to_string(),
                vec!["Smite".to_string(), "Flash".to_string()],
            ),
        ];
        // as pasted by a teammate, with the chat's head; the reader's "." for ":" and an I for an l
        assert_eq!(
            shared_of(
                "12:03 Mate (Jinx): Nami Flash 14:32, Lee Sin FIash 15.10",
                &f
            ),
            vec![(0, 1, 872.0), (1, 1, 910.0)]
        );
        // a ping is no shared line
        assert!(shared_of("12:03 Mate (Jinx): Nami Flash", &f).is_empty());
        assert!(shared_of("12:03 Mate (Jinx): gg 14:32", &f).is_empty());
        // only times ahead and within the cooldown
        assert!(shared_fits(872.0, 723.0, 300.0));
        assert!(!shared_fits(872.0, 900.0, 300.0));
        assert!(!shared_fits(1300.0, 723.0, 300.0));
        // what the app copies
        let g = Game {
            foes: vec![Foe {
                champ: "Lee Sin".into(),
                spells: vec![
                    Spell {
                        name: "Smite".into(),
                        ..Spell::default()
                    },
                    Spell {
                        name: "Flash".into(),
                        ready_at: Some(909.4),
                        ..Spell::default()
                    },
                ],
                ..Foe::default()
            }],
            now: 723.0,
            read_at: now_ms(),
            ..Game::default()
        };
        assert_eq!(share_line(&g), "Lee Sin Flash 15:10");
        assert_eq!(shared_of(&share_line(&g), &f), vec![(1, 1, 910.0)]);
    }

    /// The first ping starts a cooldown, more while it runs don't – but one in its last 30 s does
    #[test]
    fn a_ping_near_the_end_starts_the_cooldown_anew() {
        assert_eq!(after_ping(None, 100.0, 300.0), Some(400.0));
        // the team pings it again soon after: nothing changes
        assert_eq!(after_ping(Some(400.0), 105.0, 300.0), None);
        assert_eq!(after_ping(Some(400.0), 369.0, 300.0), None);
        // in the last 30 s: full cooldown from this ping
        assert_eq!(after_ping(Some(400.0), 371.0, 300.0), Some(671.0));
        // up already
        assert_eq!(after_ping(Some(400.0), 420.0, 300.0), Some(720.0));
        // a short cooldown: only its last third
        assert_eq!(after_ping(Some(60.0), 35.0, 45.0), None);
        assert_eq!(after_ping(Some(60.0), 46.0, 45.0), Some(91.0));
    }

    #[test]
    fn a_ping_that_stands_there_is_read_twice() {
        let mut p = Pings::default();
        let none = || vec![(0, 0); 6];
        let mut one = none();
        one[3] = (40, 30);
        assert!(!p.new_in(none()));
        assert!(p.new_in(one.clone()));
        // its letters' edges change with the ground behind them
        one[3] = (42, 28);
        assert!(p.new_in(one.clone()));
        assert!(!p.new_in(one.clone()));
        // a single red pixel elsewhere is no ping
        one[0] = (5, 0);
        assert!(!p.new_in(one.clone()));
        // a new line under it: both
        one[2] = (40, 30);
        assert!(p.new_in(one.clone()) && p.new_in(one.clone()) && !p.new_in(one));
        // gone and there again: new
        assert!(!p.new_in(none()));
        let mut again = none();
        again[3] = (42, 28);
        assert!(p.new_in(again));
    }

    fn foes() -> Vec<(String, Vec<String>)> {
        vec![
            ("Illaoi".into(), vec!["Flash".into(), "Teleport".into()]),
            ("Nami".into(), vec!["Heal".into(), "Flash".into()]),
        ]
    }

    #[test]
    fn an_old_line_starts_nothing() {
        // the chat opened again shows lines from minutes ago
        assert_eq!(pinged_at(Some(500.0), 700.0), None);
        assert_eq!(pinged_at(Some(690.0), 700.0), Some(690.0));
        // no time, or one still to come (misread): now
        assert_eq!(pinged_at(None, 700.0), Some(700.0));
        assert_eq!(pinged_at(Some(900.0), 700.0), Some(700.0));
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

    /// Pinged off the scoreboard: "X used Flash", in other languages their words (chat 2026-12-11)
    #[test]
    fn pings_with_used_in_them() {
        let f = vec![
            ("Kog'Maw".into(), vec!["Heal".into(), "Flash".into()]),
            ("Lee Sin".into(), vec!["Ignite".into(), "Smite".into()]),
        ];
        assert_eq!(
            ping_of("04:12 MehrZweckEier (Brand): Kog'Maw used Flash", &f),
            Some((0, 1, Some(252.0)))
        );
        assert_eq!(
            ping_of("01:10 MID PLAYER (Qiyana): Lee Sin used lgnite", &f),
            Some((1, 0, Some(70.0)))
        );
        assert_eq!(
            ping_of("04:12 MehrZweckEier (Brand): Kog'Maw hat Flash benutzt", &f),
            Some((0, 1, Some(252.0)))
        );
        assert_eq!(
            ping_of("04:12 A (Brand): Kog'Maw a utilisé Flash", &f).map(|p| p.1),
            Some(1)
        );
        assert_eq!(
            ping_of("04:12 A (Brand): Kog'Maw, Flash kullandı.", &f).map(|p| p.1),
            Some(1)
        );
        // the plain form still, and "used" with no spell behind it is none
        assert_eq!(ping_of("Kog'Maw Flash", &f).map(|p| p.1), Some(1));
        assert_eq!(
            ping_of("04:12 MehrZweckEier (Brand): Kog'Maw used", &f),
            None
        );
        assert_eq!(
            ping_of("04:21 MehrZweckEier (Brand): is on the way", &f),
            None
        );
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
        // a whole line in red ("Kog'Maw used Flash"), a short red name alone not
        let all_red = picture(200, 60, &[(20, 30, red), (40, 30, red)]);
        assert!(ping_colours(&all_red, 200, 16));
        assert!(!ping_colours(&picture(200, 60, &[(20, 30, red)]), 200, 16));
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
    fn neeko_stays_neeko_and_keeps_her_cooldowns() {
        let p = |who: &str, champ: &str| {
            json!({ "riotId": who, "championName": champ, "rawChampionName": format!("game_character_displayname_{champ}"),
                "summonerSpells": { "summonerSpellOne": { "displayName": "Flash", "rawDisplayName": "GeneratedTip_SummonerSpell_SummonerFlash_DisplayName" },
                    "summonerSpellTwo": { "displayName": "Ignite", "rawDisplayName": "GeneratedTip_SummonerSpell_SummonerDot_DisplayName" } } })
        };
        let none = HashMap::new();
        let foe = |who: &str, champ: &str| foe_of(&p(who, champ), &none, &HashMap::new());
        let mut old = vec![foe("a#1", "Neeko"), foe("b#1", "Ahri")];
        old[0].spells[0].ready_at = Some(500.0);
        // as another champion of the game, and as a minion
        for shape in ["Ahri", "SRU_ChaosMinionSiege"] {
            let mut now = vec![foe("a#1", shape), foe("b#1", "Ahri")];
            keep_known(&mut now, &old);
            assert_eq!(now, old);
        }
        // the same champion: the cooldown and the quest's Teleport stay
        let quest = Spell {
            id: TELEPORT,
            name: "Teleport".into(),
            base: TOP_TELEPORT_CD,
            ready_at: Some(900.0),
            tab: Seen::default(),
        };
        old[1].spells.push(quest);
        let mut now = vec![foe("a#1", "Neeko"), foe("b#1", "Ahri")];
        keep_known(&mut now, &old);
        assert_eq!(now, old);
    }

    #[test]
    fn a_mates_cooldown_off_the_scoreboard() {
        let mut s = Spell {
            id: 4,
            base: 300.0,
            ..Spell::default()
        };
        // a third of it over: back in 200 s
        s.on_tab(1000.0, Some(1.0 / 3.0), 300.0);
        assert_eq!(s.ready_at.unwrap().round(), 1200.0);
        // one read far off what is known changes nothing
        s.on_tab(1002.0, Some(0.9), 300.0);
        assert_eq!(s.ready_at.unwrap().round(), 1200.0);
        // it runs faster than it should (Cosmic Insight): 254 s in all
        s.on_tab(1100.0, Some(1.0 / 3.0 + 100.0 / 254.0), 300.0);
        assert!((s.ready_at.unwrap() - 1169.3).abs() < 1.0, "{s:?}");
        // up already: believed the second time
        s.on_tab(1120.0, None, 300.0);
        assert!(s.ready_at.is_some());
        s.on_tab(1122.0, None, 300.0);
        assert_eq!(s.ready_at, None);
        // used again
        s.on_tab(1300.0, Some(0.1), 300.0);
        assert_eq!(s.ready_at.unwrap().round(), 1570.0);
    }

    #[test]
    fn the_top_quest_gives_a_teleport() {
        let p = |pos: &str, item: i64| json!({ "position": pos, "items": [{ "itemID": item }] });
        assert!(top_teleport(&p("TOP", TOP_TELEPORT), "CLASSIC", 600.0));
        assert!(!top_teleport(&p("TOP", 0), "CLASSIC", 600.0));
        assert!(top_teleport(&p("TOP", 0), "CLASSIC", 900.0));
        assert!(!top_teleport(&p("MIDDLE", 0), "CLASSIC", 900.0));
        assert!(!top_teleport(&p("TOP", 0), "SWIFTPLAY", 900.0));
    }

    #[test]
    fn a_written_time() {
        assert_eq!(written_time("01:18 Qvitlaren"), Some(78.0));
        assert_eq!(written_time("12:05 x"), Some(725.0));
        assert_eq!(written_time("01 Qvitlaren"), None);
        assert_eq!(written_time("Qvitlaren 01:18"), None);
    }
}
