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
/// "…_S12_SummonerTeleportUpgrade_…"): its id in the game data, 0 when unknown.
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
    KEYS.iter()
        .find(|(k, _)| key.contains(k))
        .map_or(0, |x| x.1)
}

/// Cooldowns by spell id: the game data's (live.rs game_assets), else these.
async fn cooldowns() -> HashMap<i64, f64> {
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
    if let Some(dir) = crate::DATA.get() {
        let a = live::game_assets(dir).await;
        for (id, v) in a["spells"].as_object().into_iter().flatten() {
            if let (Ok(id), Some(cd)) = (id.parse::<i64>(), v[2].as_f64()) {
                if cd > 0.0 {
                    m.insert(id, cd);
                }
            }
        }
    }
    m
}

/// One enemy out of the game's player list.
fn foe_of(p: &Value, cds: &HashMap<i64, f64>) -> Foe {
    let spells = ["summonerSpellOne", "summonerSpellTwo"]
        .iter()
        .map(|k| {
            let s = &p["summonerSpells"][k];
            let id = spell_id(s["rawDisplayName"].as_str().unwrap_or(""));
            Spell {
                id,
                name: s["displayName"].as_str().unwrap_or("").to_string(),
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
    let cds = cooldowns().await;
    let mut foes: Vec<Foe> = list
        .iter()
        .filter(|p| p["team"].as_str().is_some_and(|t| t != mine))
        .map(|p| foe_of(p, &cds))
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
    while crate::watcher::game_on() {
        sleep(LOOK_MS).await;
        if !pings_on() || !overlay::game_shown() {
            continue;
        }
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
        if names.is_empty() {
            continue;
        }
        let Some(r) = overlay::game_rect() else {
            continue;
        };
        let lines = read_chat(r).await;
        let now = now_ms();
        seen.retain(|_, at| now - *at < 30_000);
        for line in lines {
            let key = norm(&line);
            if key.len() < 4 || seen.insert(key, now).is_some() {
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
    }
    *GAME.lock().unwrap() = None;
    RUNNING.store(false, SeqCst);
}

/// The chat's lines as read off the screen.
async fn read_chat((left, top, w, h): (i32, i32, i32, i32)) -> Vec<String> {
    let u = overlay::board_unit(w, h);
    let bw = ((CHAT_W * u).round() as i32).min(w);
    let y0 = (f64::from(h) * CHAT_Y.0).round() as i32;
    let bh = (f64::from(h) * CHAT_Y.1).round() as i32 - y0;
    let words = tauri::async_runtime::spawn_blocking(move || {
        grab_rect(left, top + y0, bw, bh).and_then(|px| read_words(px, bw, bh))
    })
    .await
    .ok()
    .flatten()
    .unwrap_or_default();
    lines_of(&words)
}

/// Words to lines (the reader's own lines).
fn lines_of(words: &[Word]) -> Vec<String> {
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
    lines.into_iter().map(|x| x.1).collect()
}

/// A chat line pinging an enemy's spell ("01:18 Qvitlaren (Illaoi): Nami Flash"): which enemy, which
/// of the two spells and the game time in front of it (when there is one). The line has to end
/// with the champion and the spell (a few letters misread are fine); a time behind it is skipped.
pub fn ping_of(line: &str, foes: &[(String, Vec<String>)]) -> Option<(usize, usize, Option<f64>)> {
    let text = norm(line);
    let text = text.trim_end_matches(|c: char| c.is_ascii_digit());
    let tail: Vec<char> = text.chars().collect();
    let mut best: Option<(usize, usize, usize)> = None;
    for (i, (champ, spells)) in foes.iter().enumerate() {
        for (j, spell) in spells.iter().enumerate() {
            let want = norm(&format!("{champ}{spell}"));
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

/// "01:18 …" in front of a line: the game second (None without one).
fn written_time(line: &str) -> Option<f64> {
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
    }

    #[test]
    fn ionian_boots_shorten_the_cooldown() {
        let p = json!({ "championName": "Nami", "rawChampionName": "game_character_displayname_Nami",
            "items": [{ "itemID": 3158 }],
            "summonerSpells": { "summonerSpellOne": { "displayName": "Flash", "rawDisplayName": "GeneratedTip_SummonerSpell_SummonerFlash_DisplayName" },
                "summonerSpellTwo": { "displayName": "Heal", "rawDisplayName": "GeneratedTip_SummonerSpell_SummonerHeal_DisplayName" } } });
        let cds: HashMap<i64, f64> = [(4, 300.0), (7, 240.0)].into_iter().collect();
        let f = foe_of(&p, &cds);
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
