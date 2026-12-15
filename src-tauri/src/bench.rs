//! Benchmarks in game (setting "bench"): CS and gold per minute, KDA and kill participation, each next
//! to what setting "benchVs" picks (user 2026-12-15): "foe" the lane opponent's (the enemy on the same
//! position) – in modes without lanes (ARAM) the enemy team's average (user 2026-12-12) –, "avg" the
//! median or "top" the top quarter of the stored games of the same mode on the same champion and
//! position (the own games and every player's the app read). Without enemies (the Practice Tool) or
//! with too few stored games the other kind stands in. Which ones show: benchCs, benchGold, benchKda,
//! benchKp (the gear on the strip). Shown in the timers' window, in a strip above the minimap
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
/// Which share of the games lies under a target: 0.75 = the top quarter, 0.5 = the median.
const TOP: f64 = 0.75;
const MEDIAN: f64 = 0.5;
/// Games of the last this many days.
const DAYS: i64 = 120;
/// What the benchmarks stand next to (setting "benchVs"); the first is the default.
pub const VS: [&str; 3] = ["foe", "avg", "top"];

/// One player's pace in a stored game: [cs, gold, kda, kp] – per minute; KDA as it is; kill
/// participation in % of `team_kills` (0 while the team had none, NaN when the team isn't known).
pub fn pace(p: &Value, minutes: f64, min: f64, team_kills: f64) -> Option<[f64; 4]> {
    if minutes < min {
        return None;
    }
    let n = |k: &str| p[k].as_f64().unwrap_or(0.0);
    let kp = if team_kills.is_nan() {
        f64::NAN
    } else if team_kills > 0.0 {
        ((n("k") + n("a")) / team_kills * 100.0).min(100.0)
    } else {
        0.0
    };
    Some([
        n("cs") / minutes,
        n("gold") / minutes,
        (n("k") + n("a")) / n("d").max(1.0),
        kp,
    ])
}

/// The value under which `share` of the list lies, unknown values (NaN) left out; None when none is known.
fn quantile(v: &[f64], share: f64) -> Option<f64> {
    let mut v: Vec<f64> = v.iter().copied().filter(|x| !x.is_nan()).collect();
    if v.is_empty() {
        return None;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let i = ((v.len() - 1) as f64 * share).round() as usize;
    Some(v[i.min(v.len() - 1)])
}

/// The targets from the paces: { n, top: { cs, gold, kda, kp }, avg: { … } } – the top quarter and the
/// median of each number (Null when there are too few games).
pub fn targets_of(rows: &[[f64; 4]]) -> Value {
    if rows.len() < MIN_GAMES {
        return Value::Null;
    }
    let at = |share: f64| {
        let col = |i: usize| quantile(&rows.iter().map(|r| r[i]).collect::<Vec<_>>(), share);
        json!({ "cs": col(0), "gold": col(1), "kda": col(2), "kp": col(3) })
    };
    json!({ "n": rows.len(), "top": at(TOP), "avg": at(MEDIAN) })
}

/// The paces of a champion in the stored games of a mode: (on the position, on any position).
fn read(data: &Path, champ: i64, pos: &str, mode: &str) -> (Vec<[f64; 4]>, Vec<[f64; 4]>) {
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
            let players = g["players"].as_array().map_or(&[][..], Vec::as_slice);
            for p in players {
                if p["champ"].as_i64() != Some(champ) {
                    continue;
                }
                // (a game known only from a player's match list has that player alone: no team)
                let team: Vec<&Value> = players.iter().filter(|o| o["team"] == p["team"]).collect();
                let team_kills = if team.len() < 2 {
                    f64::NAN
                } else {
                    team.iter().filter_map(|o| o["k"].as_f64()).sum()
                };
                if let Some(r) = pace(p, minutes, min, team_kills) {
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
pub(crate) fn worth(p: &Value, prices: &HashMap<i64, i64>) -> f64 {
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

/// A player's position; modes without lanes say "" or "NONE".
fn position(p: &Value) -> Option<&str> {
    p["position"]
        .as_str()
        .filter(|p| ["TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY"].contains(p))
}

/// The lane opponent: the enemy with the own position ("TOP" … "UTILITY"); none without positions.
pub fn opponent<'a>(all: &'a Value, me: &Value) -> Option<&'a Value> {
    let pos = position(me)?;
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

/// The enemy team's average, in a mode without lanes (not in Arena: many teams): the mean of each
/// number, the KDA from everyone's kills, deaths and assists together (one without a death would
/// lift a mean of KDAs far up). None without enemies.
fn enemy_average(
    all: &Value,
    me: &Value,
    prices: &HashMap<i64, i64>,
    minutes: f64,
) -> Option<Value> {
    if position(me).is_some() || all["gameData"]["gameMode"] == "CHERRY" {
        return None;
    }
    let foes: Vec<&Value> = all["allPlayers"]
        .as_array()?
        .iter()
        .filter(|p| p["team"] != me["team"])
        .collect();
    if foes.is_empty() {
        return None;
    }
    let each: Vec<Value> = foes
        .iter()
        .map(|p| numbers(all, p, worth(p, prices), minutes))
        .collect();
    let mean = |k: &str| each.iter().filter_map(|v| v[k].as_f64()).sum::<f64>() / each.len() as f64;
    let sum = |k: &str| -> f64 {
        foes.iter()
            .filter_map(|p| p["scores"][k].as_f64())
            .sum::<f64>()
    };
    Some(json!({
        "cs": mean("cs"),
        "gold": mean("gold"),
        "kda": (sum("kills") + sum("assists")) / sum("deaths").max(1.0),
        "lvl": mean("lvl"),
        "kp": mean("kp"),
    }))
}

/// The own numbers now from "allgamedata": { cs, gold, kda, lvl, kp, vs, avg } (per minute; KDA as it
/// is; "vs": the lane opponent's, or – "avg" – the enemy team's average; Null without enemies). Gold:
/// the pocket plus the items – next to enemies the items alone on both sides (the game doesn't tell an
/// enemy's pocket). None in the first two minutes (minions come at 1:05 – a pace says nothing yet).
/// `stored`: next to the stored games' target, not the enemies (no "vs"; the gold with the pocket, as
/// the stored games' gold earned).
pub fn live(all: &Value, prices: &HashMap<i64, i64>, stored: bool) -> Option<Value> {
    let minutes = all["gameData"]["gameTime"].as_f64()? / 60.0;
    let p = me_in(all)?;
    // a minute a value swings too much: the column is there from the start, with a note until 2:00
    if minutes < 2.0 {
        return Some(json!({ "wait": true }));
    }
    let foe = (!stored)
        .then(|| opponent(all, p).map(|f| numbers(all, f, worth(f, prices), minutes)))
        .flatten();
    let avg = match foe {
        Some(_) => None,
        None if stored => None,
        None => enemy_average(all, p, prices, minutes),
    };
    let pocket = if foe.is_some() || avg.is_some() {
        0.0
    } else {
        all["activePlayer"]["currentGold"].as_f64().unwrap_or(0.0)
    };
    let mut out = numbers(all, p, pocket + worth(p, prices), minutes);
    out["avg"] = json!(avg.is_some());
    out["vs"] = foe.or(avg).unwrap_or(Value::Null);
    Some(out)
}

/// The benchmarks to show: the own numbers with "t", what they stand next to, and "cmp", what that is
/// ("foe": the lane opponent or the enemy team's average, "avg"/"top": the stored games' median or top
/// quarter). `vs` is the setting; `targets` the stored games' (targets_of). Next to the enemies when the
/// stored games are too few, next to the stored games' top quarter when there are no enemies.
pub fn pick(all: &Value, prices: &HashMap<i64, i64>, vs: &str, targets: &Value) -> Option<Value> {
    let stored = |which: &str| -> Option<Value> {
        let t = targets.get(which).filter(|t| t.is_object())?;
        let mut b = live(all, prices, true)?;
        if b.get("wait").is_none() {
            b["t"] = t.clone();
            b["n"] = targets["n"].clone();
        }
        b["cmp"] = json!(which);
        Some(b)
    };
    if vs == "avg" || vs == "top" {
        if let Some(b) = stored(vs) {
            return Some(b);
        }
    }
    let mut b = live(all, prices, false)?;
    if b.get("wait").is_some() {
        b["cmp"] = json!("foe");
        return Some(b);
    }
    if b["vs"].is_null() {
        // no enemies: the stored games (the top quarter unless the median was picked)
        return stored(if vs == "avg" { "avg" } else { "top" }).or(Some(b));
    }
    b["t"] = b["vs"].clone();
    b["cmp"] = json!("foe");
    Some(b)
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
    fn targets_are_the_top_quarter_and_the_median() {
        // 20-minute games: cs 100..=139 → 5.0..6.95 a minute; 6 of the team's 12 kills: 50 %
        let rows: Vec<[f64; 4]> = (0..40)
            .map(|i| {
                pace(
                    &json!({ "cs": 100 + i, "gold": 8000, "k": 2, "d": 0, "a": 4 }),
                    20.0,
                    MIN_MINUTES,
                    if i < 10 { f64::NAN } else { 12.0 },
                )
                .unwrap()
            })
            .collect();
        let t = targets_of(&rows);
        assert_eq!(t["n"], 40);
        // the 75 % mark of 40 values: index 29 → cs 129 / 20; the median: index 20 (19.5 rounded)
        assert!((t["top"]["cs"].as_f64().unwrap() - 6.45).abs() < 1e-9);
        assert!((t["avg"]["cs"].as_f64().unwrap() - 6.0).abs() < 1e-9);
        assert_eq!(t["top"]["gold"], json!(400.0));
        // no deaths count as one
        assert_eq!(t["top"]["kda"], json!(6.0));
        // games without the team leave the kill participation out
        assert_eq!(t["avg"]["kp"], json!(50.0));
        // too few games or too short ones: nothing
        assert!(targets_of(&rows[..10]).is_null());
        assert!(pace(&json!({ "cs": 100 }), 14.0, MIN_MINUTES, 0.0).is_none());
    }

    /// The setting picks what the benchmarks stand next to; the other kind stands in when it can't be
    #[test]
    fn next_to_the_opponent_or_the_stored_games() {
        let all = json!({
            "activePlayer": { "riotId": "Me#EUW", "currentGold": 300.0 },
            "allPlayers": [
                { "riotId": "Me#EUW", "team": "ORDER", "position": "TOP", "level": 9,
                  "scores": { "creepScore": 80, "kills": 1, "deaths": 1, "assists": 0 },
                  "items": [{ "itemID": 1001, "price": 300, "count": 1 }] },
                { "riotId": "Top#EUW", "team": "CHAOS", "position": "TOP", "level": 8,
                  "scores": { "creepScore": 60 }, "items": [] }
            ],
            "gameData": { "gameTime": 600.0, "gameMode": "CLASSIC" }
        });
        let prices: HashMap<i64, i64> = [(1001, 300)].into();
        let t = json!({ "n": 30, "top": { "cs": 7.5, "gold": 420.0, "kda": 3.0, "kp": 60.0 },
                        "avg": { "cs": 6.0, "gold": 380.0, "kda": 2.0, "kp": 50.0 } });
        let foe = pick(&all, &prices, "foe", &t).unwrap();
        assert_eq!(foe["cmp"], "foe");
        assert_eq!(foe["t"]["cs"], json!(6.0));
        // the opponent's gold is items alone, so the own is too
        assert_eq!(foe["gold"], json!(30.0));
        let avg = pick(&all, &prices, "avg", &t).unwrap();
        assert_eq!(avg["cmp"], "avg");
        assert_eq!(avg["t"]["cs"], json!(6.0));
        assert!(avg["vs"].is_null());
        // next to the stored gold earned: the pocket counts
        assert_eq!(avg["gold"], json!(60.0));
        assert_eq!(
            pick(&all, &prices, "top", &t).unwrap()["t"]["cs"],
            json!(7.5)
        );
        // too few stored games: the opponent stands in
        let few = pick(&all, &prices, "top", &Value::Null).unwrap();
        assert_eq!(few["cmp"], "foe");
        // no enemies (the Practice Tool): the stored games, the top quarter unless the median is picked
        let mut alone = all.clone();
        alone["allPlayers"].as_array_mut().unwrap().truncate(1);
        assert_eq!(pick(&alone, &prices, "foe", &t).unwrap()["cmp"], "top");
        assert_eq!(pick(&alone, &prices, "avg", &t).unwrap()["cmp"], "avg");
        let none = pick(&alone, &prices, "foe", &Value::Null).unwrap();
        assert!(none.get("t").is_none() || none["t"].is_null());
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
        let l = live(&all, &prices, false).unwrap();
        assert_eq!(l["cs"], json!(7.0));
        assert_eq!(l["gold"], json!(150.0));
        assert_eq!(l["kda"], json!(5.0));
        assert!(l["vs"].is_null());
        // the first two minutes: only the note
        let mut early = all.clone();
        early["gameData"]["gameTime"] = json!(100.0);
        assert_eq!(live(&early, &prices, false), Some(json!({ "wait": true })));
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
        let l = live(&all, &prices, false).unwrap();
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
    fn without_lanes_next_to_the_enemy_teams_average() {
        let pl = |id: &str, team: &str, cs: i64, (k, d, a): (i64, i64, i64), item: i64| {
            json!({ "riotId": id, "team": team, "position": "NONE", "level": 10,
                    "scores": { "creepScore": cs, "kills": k, "deaths": d, "assists": a },
                    "items": [{ "itemID": item, "price": 0, "count": 1 }] })
        };
        let mut all = json!({
            "activePlayer": { "riotId": "Me#EUW", "currentGold": 900.0 },
            "allPlayers": [
                pl("Me#EUW", "CHAOS", 40, (6, 3, 6), 1),
                pl("Mate#EUW", "CHAOS", 90, (9, 0, 9), 2),
                pl("A#EUW", "ORDER", 20, (4, 2, 2), 1),
                pl("B#EUW", "ORDER", 60, (0, 8, 4), 2)
            ],
            "gameData": { "gameTime": 600.0, "gameMode": "ARAM" }
        });
        let prices: HashMap<i64, i64> = [(1, 1000), (2, 3000)].into();
        let l = live(&all, &prices, false).unwrap();
        // the two enemies, not the mate; the pocket left out
        assert_eq!(l["avg"], json!(true));
        assert_eq!(l["gold"], json!(100.0));
        assert_eq!(l["vs"]["cs"], json!(4.0));
        assert_eq!(l["vs"]["gold"], json!(200.0));
        // 4 kills and 6 assists on 10 deaths; 6 and 4 of the team's 4 kills: 100 % each
        assert_eq!(l["vs"]["kda"], json!(1.0));
        assert_eq!(l["vs"]["kp"], json!(100.0));
        // Arena has many teams, the Practice Tool alone no enemy: no average (the stored games' target)
        all["gameData"]["gameMode"] = json!("CHERRY");
        assert!(live(&all, &prices, false).unwrap()["vs"].is_null());
        all["gameData"]["gameMode"] = json!("PRACTICETOOL");
        all["allPlayers"].as_array_mut().unwrap().truncate(1);
        let l = live(&all, &prices, false).unwrap();
        assert!(l["vs"].is_null() && l["avg"] == json!(false));
        assert_eq!(l["gold"], json!(190.0));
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
