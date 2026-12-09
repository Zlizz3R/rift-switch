//! Benchmarks in game (setting "bench"): CS and gold per minute, KDA and level, each next to the lane
//! opponent's (the enemy on the same position) – without one (ARAM, the Practice Tool) next to a
//! target: the top quarter of the stored games of the same mode on the same champion and position
//! (the own games and every player's the app read). Which ones show: benchCs, benchGold, benchKda,
//! benchLvl (the gear on the strip). Shown in the timers' window, in a strip above the minimap
//! (timers.rs asks the game; this module turns its answer into the numbers).
//!
//! The game's Live Client Data API has no gold earned: it is the gold in the pocket plus what the
//! items bought are worth – their whole price from League's item list, as the Tab overlay counts
//! (potions drunk and items sold are missing – close enough for a pace).
use super::*;
use std::collections::HashMap;
use std::sync::Mutex;

/// Games shorter than this (minutes) say little about a pace (surrenders at 15, remakes) …
const MIN_MINUTES: f64 = 15.0;
/// … on Summoner's Rift; ARAM and Mayhem games are short anyway.
const MIN_MINUTES_SHORT: f64 = 8.0;
/// A target needs at least this many games of the champion (on the position, else on any).
const MIN_GAMES: usize = 20;
/// Which share of the games lies under the target: 0.75 = the top quarter.
const TOP: f64 = 0.75;
/// Games of the last this many days.
const DAYS: i64 = 120;

/// One player's pace in a stored game: [cs, gold, kda] per minute (KDA as it is).
pub fn pace(p: &Value, minutes: f64, min: f64) -> Option<[f64; 3]> {
    if minutes < min {
        return None;
    }
    let n = |k: &str| p[k].as_f64().unwrap_or(0.0);
    Some([
        n("cs") / minutes,
        n("gold") / minutes,
        (n("k") + n("a")) / n("d").max(1.0),
    ])
}

/// The value under which `share` of the list lies (the list gets sorted).
fn quantile(v: &mut [f64], share: f64) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let i = ((v.len() - 1) as f64 * share).round() as usize;
    v[i.min(v.len() - 1)]
}

/// The targets from the paces: { n, cs, gold, kda } (Null when there are too few).
pub fn targets_of(rows: &[[f64; 3]]) -> Value {
    if rows.len() < MIN_GAMES {
        return Value::Null;
    }
    let col = |i: usize| quantile(&mut rows.iter().map(|r| r[i]).collect::<Vec<_>>(), TOP);
    json!({ "n": rows.len(), "cs": col(0), "gold": col(1), "kda": col(2) })
}

/// The paces of a champion in the stored games of a mode: (on the position, on any position).
fn read(data: &Path, champ: i64, pos: &str, mode: &str) -> (Vec<[f64; 3]>, Vec<[f64; 3]>) {
    use std::io::BufRead;
    let since = now_ms() - DAYS * 86_400_000;
    let (mut on_pos, mut any) = (vec![], vec![]);
    let mut seen = std::collections::HashSet::new();
    // the champion's key with its number, followed by another key or the end of its object
    let (tag, tag_last) = (
        format!("\"champ\":{champ},"),
        format!("\"champ\":{champ}}}"),
    );
    let mode_tag = format!("\"mode\":\"{mode}\"");
    let min = if mode == "CLASSIC" {
        MIN_MINUTES
    } else {
        MIN_MINUTES_SHORT
    };
    for dir in ["matches", "matches-others"] {
        let Ok(f) = std::fs::File::open(data.join(dir).join("games.jsonl")) else {
            continue;
        };
        for line in std::io::BufReader::new(f).lines().map_while(Result::ok) {
            // most lines are other modes or champions: parsed only when they can matter
            if !line.contains(&mode_tag) || !(line.contains(&tag) || line.contains(&tag_last)) {
                continue;
            }
            let Ok(g) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            // custom games (queue 0) are no measure
            if g["remake"] == true
                || g["q"] == 0
                || g["t"].as_i64().unwrap_or(0) < since
                || !seen.insert(g["id"].to_string())
            {
                continue;
            }
            let minutes = g["dur"].as_f64().unwrap_or(0.0) / 60.0;
            for p in g["players"].as_array().into_iter().flatten() {
                if p["champ"].as_i64() != Some(champ) {
                    continue;
                }
                if let Some(r) = pace(p, minutes, min) {
                    if !pos.is_empty() && p["pos"].as_str() == Some(pos) {
                        on_pos.push(r);
                    }
                    any.push(r);
                }
            }
        }
    }
    (on_pos, any)
}

/// targets read per (champion, position, mode), with when: read again after half an hour (games
/// played since then count)
type Targets = HashMap<(i64, String, String), (i64, Value)>;
static CACHE: Mutex<Option<Targets>> = Mutex::new(None);

/// The targets for a champion on a position ("top" … "support", "" = any): the position's games
/// when there are enough, else all of the champion's; games of the same mode only (ARAM gold is
/// no measure on the Rift). Read once per champion, position and mode every half hour.
pub async fn targets(champ: i64, pos: &str, mode: &str) -> Value {
    let key = (champ, pos.to_string(), mode.to_string());
    if let Some((at, v)) = CACHE.lock().unwrap().as_ref().and_then(|m| m.get(&key)) {
        if now_ms() - at < 1_800_000 {
            return v.clone();
        }
    }
    let dir = data().to_path_buf();
    let (p, m) = (pos.to_string(), mode.to_string());
    let v = tauri::async_runtime::spawn_blocking(move || {
        let (on_pos, any) = read(&dir, champ, &p, &m);
        match targets_of(&on_pos) {
            Value::Null => targets_of(&any),
            t => t,
        }
    })
    .await
    .unwrap_or(Value::Null);
    CACHE
        .lock()
        .unwrap()
        .get_or_insert_with(HashMap::new)
        .insert(key, (now_ms(), v.clone()));
    v
}

/// The own player in the game's "allgamedata" answer.
pub fn me_in(all: &Value) -> Option<&Value> {
    let a = &all["activePlayer"];
    let name = riot::player_id(a)?;
    all["allPlayers"]
        .as_array()?
        .iter()
        .find(|p| riot::player_id(p) == Some(name))
}

/// What a player's items are worth: the whole price from League's item list, the game's own
/// "price" only when the list doesn't know the item.
fn worth(p: &Value, prices: &HashMap<i64, i64>) -> f64 {
    p["items"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|i| {
            let whole = i["itemID"]
                .as_i64()
                .and_then(|id| prices.get(&id).copied())
                .map(|p| p as f64);
            whole.unwrap_or_else(|| i["price"].as_f64().unwrap_or(0.0))
                * i["count"].as_f64().unwrap_or(1.0)
        })
        .sum()
}

/// The lane opponent: the enemy with the own position ("TOP" … "UTILITY"); none without positions.
pub fn opponent<'a>(all: &'a Value, me: &Value) -> Option<&'a Value> {
    let pos = me["position"].as_str().filter(|p| !p.is_empty())?;
    all["allPlayers"]
        .as_array()?
        .iter()
        .find(|p| p["team"] != me["team"] && p["position"].as_str() == Some(pos))
}

/// A player's numbers: CS and gold a minute, KDA, level, kill participation (% of the team's kills
/// with a kill or assist; 0 while the team has none).
fn numbers(all: &Value, p: &Value, gold: f64, minutes: f64) -> Value {
    let s = &p["scores"];
    let n = |k: &str| s[k].as_f64().unwrap_or(0.0);
    let team_kills: f64 = all["allPlayers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|o| o["team"] == p["team"])
        .map(|o| o["scores"]["kills"].as_f64().unwrap_or(0.0))
        .sum();
    let kp = if team_kills > 0.0 {
        ((n("kills") + n("assists")) / team_kills * 100.0).min(100.0)
    } else {
        0.0
    };
    json!({
        "cs": n("creepScore") / minutes,
        "gold": gold / minutes,
        "kda": (n("kills") + n("assists")) / n("deaths").max(1.0),
        "lvl": p["level"].as_f64().unwrap_or(0.0),
        "kp": kp,
    })
}

/// The own numbers now from "allgamedata": { cs, gold, kda, lvl, vs } (per minute; KDA as it is;
/// "vs": the lane opponent's, Null without one). Gold: the pocket plus the items – next to an
/// opponent the items alone on both sides (the game doesn't tell an enemy's pocket). None in the
/// first two minutes (minions come at 1:05 – a pace says nothing yet).
pub fn live(all: &Value, prices: &HashMap<i64, i64>) -> Option<Value> {
    let minutes = all["gameData"]["gameTime"].as_f64()? / 60.0;
    if minutes < 2.0 {
        return None;
    }
    let p = me_in(all)?;
    let foe = opponent(all, p);
    let pocket = if foe.is_some() {
        0.0
    } else {
        all["activePlayer"]["currentGold"].as_f64().unwrap_or(0.0)
    };
    let mut out = numbers(all, p, pocket + worth(p, prices), minutes);
    out["vs"] = foe.map_or(Value::Null, |f| numbers(all, f, worth(f, prices), minutes));
    Some(out)
}

/// How long an objective alert stays on the strip (seconds of game time).
const ALERT_FOR: f64 = 8.0;

/// The last big objective taken within `ALERT_FOR` before `now` (Blitz's "objective alerts"):
/// { "text", "ours" } – dragon (elder), baron, herald, voidgrubs, an inhibitor – or Null. Whose:
/// the killer's team from "allgamedata"'s players (an inhibitor: the other side than its own).
pub fn alert(all: &Value, now: f64, de: bool) -> Value {
    let Some(me) = me_in(all) else {
        return Value::Null;
    };
    let team_of = |name: &str| {
        all["allPlayers"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|p| {
                ["riotIdGameName", "summonerName", "riotId"]
                    .iter()
                    .any(|k| p[*k].as_str().is_some_and(|n| !n.is_empty() && n == name))
            })
            .map(|p| p["team"].clone())
    };
    let word = |en: &'static str, g: &'static str| if de { g } else { en };
    let mut last = Value::Null;
    for e in all["events"]["Events"].as_array().into_iter().flatten() {
        let t = e["EventTime"].as_f64().unwrap_or(0.0);
        if t > now || now - t > ALERT_FOR {
            continue;
        }
        let killer = || team_of(e["KillerName"].as_str().unwrap_or(""));
        let (what, team) = match e["EventName"].as_str().unwrap_or("") {
            "DragonKill" if e["DragonType"] == "Elder" => ("Elder", killer()),
            "DragonKill" => (word("Dragon", "Drache"), killer()),
            "BaronKill" => ("Baron", killer()),
            "HeraldKill" => (word("Herald", "Herold"), killer()),
            "HordeKill" => (word("Voidgrubs", "Grubs"), killer()),
            "InhibKilled" => {
                let n = e["InhibKilled"].as_str().unwrap_or("");
                // the side that lost it, so the other took it
                let lost = if n.contains("TChaos") || n.contains("_T2_") {
                    "CHAOS"
                } else {
                    "ORDER"
                };
                let took = if lost == "CHAOS" { "ORDER" } else { "CHAOS" };
                ("Inhibitor", Some(json!(took)))
            }
            _ => continue,
        };
        if let Some(team) = team {
            last = json!({ "text": what, "ours": team == me["team"] });
        }
    }
    last
}

/// No trinket in its slot (the slot 6) after the first 90 seconds: Blitz's trinket reminder.
pub fn no_trinket(all: &Value) -> bool {
    let Some(me) = me_in(all) else { return false };
    all["gameData"]["gameTime"].as_f64().unwrap_or(0.0) > 90.0
        && !me["items"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|i| i["slot"].as_i64() == Some(6))
}

/// The own champion's id and position ("top" … "support", "" when none) from "allgamedata".
pub async fn champ_and_pos(all: &Value) -> Option<(i64, String, String)> {
    let p = me_in(all)?;
    let raw = p["rawChampionName"].as_str().unwrap_or("");
    let alias = raw.rsplit('_').next().unwrap_or("").to_lowercase();
    let champ =
        live::champions(data()).await.as_array()?.iter().find(|c| {
            c["alias"].as_str().map(str::to_lowercase).as_deref() == Some(alias.as_str())
        })?["id"]
            .as_i64()?;
    let mode = all["gameData"]["gameMode"].as_str().unwrap_or("");
    let pos = crate::skillhint::role_of(mode, p["position"].as_str().unwrap_or(""));
    Some((champ, pos.to_string(), mode.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_are_the_top_quarter() {
        // 20-minute games: cs 100..=139 → 5.0..6.95 a minute
        let rows: Vec<[f64; 3]> = (0..40)
            .map(|i| {
                pace(
                    &json!({ "cs": 100 + i, "gold": 8000, "k": 2, "d": 0, "a": 4 }),
                    20.0,
                    MIN_MINUTES,
                )
                .unwrap()
            })
            .collect();
        let t = targets_of(&rows);
        assert_eq!(t["n"], 40);
        // the 75 % mark of 40 values: index 29 → cs 129 / 20
        assert!((t["cs"].as_f64().unwrap() - 6.45).abs() < 1e-9);
        assert_eq!(t["gold"], json!(400.0));
        // no deaths count as one
        assert_eq!(t["kda"], json!(6.0));
        // too few games or too short ones: nothing
        assert!(targets_of(&rows[..10]).is_null());
        assert!(pace(&json!({ "cs": 100 }), 14.0, MIN_MINUTES).is_none());
    }

    #[test]
    fn the_live_pace_counts_items_as_gold() {
        let all = json!({
            "activePlayer": { "riotId": "Me#EUW", "currentGold": 300.0 },
            "allPlayers": [
                { "riotId": "Other#EUW", "scores": { "creepScore": 999 } },
                { "riotId": "Me#EUW", "rawChampionName": "game_character_displayname_Garen", "position": "TOP",
                  "scores": { "creepScore": 70, "kills": 2, "deaths": 1, "assists": 3 },
                  "items": [{ "itemID": 3006, "price": 300, "count": 1 }, { "itemID": 2003, "price": 50, "count": 2 }] }
            ],
            "gameData": { "gameTime": 600.0, "gameMode": "CLASSIC" }
        });
        // boots at their whole price from the list (the game may say less); potions by the game's
        let prices: HashMap<i64, i64> = [(3006, 1100)].into();
        let l = live(&all, &prices).unwrap();
        assert_eq!(l["cs"], json!(7.0));
        assert_eq!(l["gold"], json!(150.0));
        assert_eq!(l["kda"], json!(5.0));
        assert!(l["vs"].is_null());
        // the first two minutes: nothing yet
        let mut early = all.clone();
        early["gameData"]["gameTime"] = json!(100.0);
        assert!(live(&early, &prices).is_none());
    }
    #[test]
    fn next_to_the_lane_opponent_items_on_both_sides() {
        let all = json!({
            "activePlayer": { "riotId": "Me#EUW", "currentGold": 300.0 },
            "allPlayers": [
                { "riotId": "Me#EUW", "team": "ORDER", "position": "TOP", "level": 9,
                  "scores": { "creepScore": 80, "kills": 1, "deaths": 1, "assists": 0 },
                  "items": [{ "itemID": 3006, "price": 300, "count": 1 }] },
                { "riotId": "Mate#EUW", "team": "ORDER", "position": "MIDDLE", "level": 7 },
                { "riotId": "Mid#EUW", "team": "CHAOS", "position": "MIDDLE", "level": 11 },
                { "riotId": "Top#EUW", "team": "CHAOS", "position": "TOP", "level": 8,
                  "scores": { "creepScore": 60, "kills": 1, "deaths": 2, "assists": 1 },
                  "items": [{ "itemID": 1001, "price": 300, "count": 1 }] }
            ],
            "gameData": { "gameTime": 600.0 }
        });
        let prices: HashMap<i64, i64> = [(3006, 1100), (1001, 300)].into();
        let l = live(&all, &prices).unwrap();
        // the pocket left out next to an opponent
        assert_eq!(l["gold"], json!(110.0));
        assert_eq!(l["lvl"], json!(9.0));
        assert_eq!(l["vs"]["cs"], json!(6.0));
        assert_eq!(l["vs"]["gold"], json!(30.0));
        assert_eq!(l["vs"]["kda"], json!(1.0));
        assert_eq!(l["vs"]["lvl"], json!(8.0));
        // kill participation: 1 of the team's 1 kill (Mate has none) – 100 %; red: 2 of 1 + 0 → capped
        assert_eq!(l["kp"], json!(100.0));
        assert_eq!(l["vs"]["kp"], json!(100.0));
    }

    #[test]
    fn objectives_taken_show_a_moment_and_a_trinket_is_missed() {
        let mut all = json!({
            "activePlayer": { "riotId": "Me#EUW" },
            "allPlayers": [
                { "riotId": "Me#EUW", "riotIdGameName": "Me", "team": "ORDER", "items": [] },
                { "riotId": "Foe#EUW", "riotIdGameName": "Foe", "team": "CHAOS" }
            ],
            "events": { "Events": [
                { "EventName": "DragonKill", "EventTime": 300.0, "DragonType": "Fire", "KillerName": "Foe" },
                { "EventName": "InhibKilled", "EventTime": 900.0, "InhibKilled": "Inhib_TChaos_L1_P1_1", "KillerName": "Me" }
            ] },
            "gameData": { "gameTime": 305.0 }
        });
        assert_eq!(
            alert(&all, 305.0, true),
            json!({ "text": "Drache", "ours": false })
        );
        assert!(alert(&all, 320.0, true).is_null());
        assert_eq!(
            alert(&all, 901.0, false),
            json!({ "text": "Inhibitor", "ours": true })
        );
        assert!(no_trinket(&all));
        all["allPlayers"][0]["items"] = json!([{ "itemID": 3340, "slot": 6 }]);
        assert!(!no_trinket(&all));
    }

    /// Real data, read only: RS_REAL_DATA=<data folder> cargo test bench_real -- --ignored --nocapture
    #[test]
    #[ignore]
    fn bench_real() {
        let Some(dir) = std::env::var_os("RS_REAL_DATA") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        for (c, pos) in [
            (86, "top"),
            (222, "bot"),
            (64, "jungle"),
            (103, "mid"),
            (412, "support"),
        ] {
            let (on_pos, any) = read(&dir, c, pos, "CLASSIC");
            println!(
                "{c} {pos}: {} on position, {} any -> {}",
                on_pos.len(),
                any.len(),
                targets_of(&on_pos)
            );
        }
    }
}
