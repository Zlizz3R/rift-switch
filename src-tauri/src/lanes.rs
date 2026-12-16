//! The lane table: how often each champion is played on each position, counted per month from every
//! stored game – the own match history and the other players' games (Live and the player pages, full
//! games and the short ones from match lists). Each player of a game counts once, however often the
//! game is stored. The champ select helper guesses the enemies' positions from it (Riot hides them in
//! ranked). Built in the background, kept as `lanes.json` (a few KB); nothing leaves the PC.
//! The same run counts the lane matchups of every game with all ten players (who met whom on which
//! position, and who won) – the champ select helper's win rates, from the own PC instead of a
//! website (Riot's policies: no data from sources outside Riot's services).
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

/// top, jungle, mid, bot, support – the order of every count
pub const POSITIONS: [&str; 5] = ["top", "jungle", "mid", "bot", "support"];
/// Months counted (positions change with the patches); older games are left out.
pub const MONTHS: i64 = 6;
/// A table older than this is built again when it is asked for.
pub const STALE_MS: i64 = 6 * 3600 * 1000;
/// The support items (stats.js SUPPORT_ITEMS): whoever has one is the support.
const SUPPORT_ITEMS: [i64; 20] = [
    3850, 3851, 3853, 3854, 3855, 3857, 3858, 3859, 3860, 3862, 3863, 3864, 3865, 3866, 3867, 3869,
    3870, 3871, 3876, 3877,
];
const DAY_MS: i64 = 86_400_000;

#[derive(Deserialize)]
struct Player {
    #[serde(default)]
    puuid: String,
    #[serde(default)]
    champ: i64,
    #[serde(default)]
    pos: String,
    #[serde(default)]
    spells: Vec<i64>,
    #[serde(default)]
    items: Vec<i64>,
    #[serde(default)]
    team: i64,
    #[serde(default)]
    win: bool,
    /// the runes for builds.rs
    #[serde(flatten)]
    runes: crate::builds::Runes,
}
#[derive(Deserialize)]
struct Game {
    #[serde(default)]
    id: Value,
    #[serde(default)]
    t: i64,
    #[serde(default)]
    mode: String,
    #[serde(default)]
    remake: bool,
    #[serde(default)]
    q: i64,
    #[serde(default)]
    patch: String,
    #[serde(default)]
    players: Vec<Player>,
}

/// Tier-3 boots: the mid lane quest's reward (stats.js MID_QUEST_BOOTS) – their owner was mid.
const MID_QUEST_BOOTS: [i64; 8] = [3168, 3170, 3171, 3172, 3173, 3174, 3175, 3176];
/// Queues with positions picked before the game (stats.js ORDERED_QUEUES): the client lists each
/// team in the order top, jungle, mid, bot, support.
const ORDERED_QUEUES: [i64; 6] = [400, 420, 440, 490, 700, 710];

/// A player's position (0..5): Smite = jungle, a support item = support, tier-3 boots = mid, then
/// the place in the team's list in a draft queue (`slot`), else the client's own guess – it matched
/// only one team in five (the timeline's old lane guess).
fn role(p: &Player, slot: Option<usize>) -> Option<usize> {
    if p.spells.contains(&11) {
        return Some(1);
    }
    if p.items.iter().any(|i| SUPPORT_ITEMS.contains(i)) {
        return Some(4);
    }
    if p.items.iter().any(|i| MID_QUEST_BOOTS.contains(i)) {
        return Some(2);
    }
    slot.or_else(|| POSITIONS.iter().position(|r| *r == p.pos))
}

/// Each player's place in the team's list (0..5) – only for a full game of a draft queue.
fn slots(g: &Game) -> Vec<Option<usize>> {
    let ordered = ORDERED_QUEUES.contains(&g.q) && g.players.len() == 10;
    let mut seen: HashMap<i64, usize> = HashMap::new();
    g.players
        .iter()
        .map(|p| {
            let n = seen.entry(p.team).or_insert(0);
            *n += 1;
            (ordered && *n <= 5).then_some(*n - 1)
        })
        .collect()
}

/// "2026-11" of a time in ms (UTC; the civil date from the days since 1970).
pub fn month(ms: i64) -> String {
    let z = ms.div_euclid(DAY_MS) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}")
}

/// Counts every Summoner's Rift game of the last MONTHS months in the stores (each `games.jsonl`):
/// { "v": 1, "at": now, "n": samples, "months": { "2026-11": { "103": [top, jungle, mid, bot, support] } } }
#[cfg(test)]
pub fn build(dirs: &[PathBuf], now: i64) -> Value {
    build_all(dirs, now, HashMap::new()).0
}

/// The lane table and, in the same read of the stores, the builds (builds.rs; `kinds`: the items'
/// kinds, empty = no items counted).
pub fn build_all(dirs: &[PathBuf], now: i64, kinds: HashMap<i64, char>) -> (Value, Value) {
    let mut acc = crate::builds::Acc::new(now, kinds);
    let from = now - MONTHS * 31 * DAY_MS;
    let mut seen: HashSet<u64> = HashSet::new();
    let mut months: BTreeMap<String, HashMap<i64, [u32; 5]>> = BTreeMap::new();
    let mut n = 0u64;
    // matchups: position → "a-b" (a < b) → [games, wins of a]; each game once
    let mut mu: [BTreeMap<String, [u32; 2]>; 5] = Default::default();
    let mut mu_seen: HashSet<String> = HashSet::new();
    let mut mu_n = 0u64;
    for dir in dirs {
        let Ok(f) = std::fs::File::open(dir.join("games.jsonl")) else {
            continue;
        };
        for line in BufReader::new(f).lines().map_while(Result::ok) {
            if line.trim().is_empty() {
                continue;
            }
            let Ok(g) = serde_json::from_str::<Game>(&line) else {
                continue;
            };
            // ARAM: only the builds (their own column, no lanes); Arena and the rest: left out (Riot's
            // policy allows no win rates of Arena items)
            let aram = g.mode == "ARAM";
            if (g.mode != "CLASSIC" && !aram) || g.remake || g.t < from || g.t > now + DAY_MS {
                continue;
            }
            let id = match &g.id {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            if aram {
                for p in &g.players {
                    if p.champ <= 0 || p.puuid.is_empty() {
                        continue;
                    }
                    let mut h = DefaultHasher::new();
                    (&id, &p.puuid).hash(&mut h);
                    if seen.insert(h.finish())
                        && acc.add(
                            g.t,
                            p.champ,
                            crate::builds::ARAM,
                            &g.patch,
                            p.win,
                            &p.runes,
                            &p.items,
                        )
                    {
                        acc.spells(p.champ, crate::builds::ARAM, &p.spells, p.win);
                    }
                }
                continue;
            }
            let key = month(g.t);
            let slot = slots(&g);
            if g.players.len() == 10 && !mu_seen.contains(&id) {
                // the lane opponents: per position one player of each team, both known
                let mut at: [[Option<&Player>; 2]; 5] = Default::default();
                let mut clash = [false; 5];
                for (p, &sl) in g.players.iter().zip(&slot) {
                    let (Some(r), side) = (role(p, sl), usize::from(p.team == 200)) else {
                        continue;
                    };
                    if at[r][side].is_some() {
                        clash[r] = true;
                    }
                    at[r][side] = Some(p);
                }
                let mut any = false;
                for r in 0..5 {
                    let (Some(a), Some(b)) = (at[r][0], at[r][1]) else {
                        continue;
                    };
                    if clash[r]
                        || a.champ <= 0
                        || b.champ <= 0
                        || a.champ == b.champ
                        || a.win == b.win
                    {
                        continue;
                    }
                    let (lo, hi) = if a.champ < b.champ { (a, b) } else { (b, a) };
                    let e = mu[r]
                        .entry(format!("{}-{}", lo.champ, hi.champ))
                        .or_insert([0; 2]);
                    e[0] += 1;
                    e[1] += u32::from(lo.win);
                    mu_n += 1;
                    any = true;
                }
                if any {
                    mu_seen.insert(id.clone());
                }
            }
            for (p, &sl) in g.players.iter().zip(&slot) {
                if p.champ <= 0 || p.puuid.is_empty() {
                    continue;
                }
                let Some(r) = role(p, sl) else { continue };
                // one game, one player: counted once (a game can be stored more than once)
                let mut h = DefaultHasher::new();
                (&id, &p.puuid).hash(&mut h);
                if !seen.insert(h.finish()) {
                    continue;
                }
                months
                    .entry(key.clone())
                    .or_default()
                    .entry(p.champ)
                    .or_insert([0; 5])[r] += 1;
                n += 1;
                if acc.add(g.t, p.champ, r, &g.patch, p.win, &p.runes, &p.items) {
                    acc.spells(p.champ, r, &p.spells, p.win);
                }
            }
        }
    }
    let months: Map<String, Value> = months
        .into_iter()
        .map(|(m, champs)| {
            let o: Map<String, Value> = champs
                .into_iter()
                .map(|(c, v)| (c.to_string(), json!(v)))
                .collect();
            (m, Value::Object(o))
        })
        .collect();
    let mu: Map<String, Value> = POSITIONS
        .iter()
        .zip(mu)
        .map(|(r, m)| {
            (
                r.to_string(),
                Value::Object(m.into_iter().map(|(k, v)| (k, json!(v))).collect()),
            )
        })
        .collect();
    (
        json!({ "v": 1, "at": now, "n": n, "months": months, "muN": mu_n, "mu": mu }),
        acc.finish(now),
    )
}

/// The stored table, or null.
pub fn read(data: &Path) -> Value {
    std::fs::read_to_string(data.join("lanes.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null)
}
/// When the stored table was built (0 = none).
pub fn built_at(data: &Path) -> i64 {
    read(data)["at"].as_i64().unwrap_or(0)
}

/// How often each champion was played on each position in the table: this and last month count
/// fully, older months half (positions move with the patches) – the window's `laneDbCounts`.
pub fn counts(tbl: &Value, now: i64) -> HashMap<i64, [f64; 5]> {
    let ym = |s: &str| -> Option<i64> {
        let (y, m) = s.split_once('-')?;
        Some(y.parse::<i64>().ok()? * 12 + m.parse::<i64>().ok()? - 1)
    };
    let cur = ym(&month(now)).unwrap_or(0);
    let mut out: HashMap<i64, [f64; 5]> = HashMap::new();
    for (m, list) in tbl["months"].as_object().into_iter().flatten() {
        let Some(at) = ym(m) else { continue };
        let w = if cur - at <= 1 { 1.0 } else { 0.5 };
        for (c, arr) in list.as_object().into_iter().flatten() {
            let Ok(c) = c.parse::<i64>() else { continue };
            let e = out.entry(c).or_default();
            for (i, n) in arr.as_array().into_iter().flatten().take(5).enumerate() {
                e[i] += n.as_f64().unwrap_or(0.0) * w;
            }
        }
    }
    out
}

/// The enemies on their likely positions (indices into POSITIONS): the arrangement that fits best
/// how often each champion is played where (all of them tried) – the window's `guessLanes`. `known`:
/// positions already sure (Riot shows them in some modes).
pub fn guess(
    champs: &[i64],
    counts: &HashMap<i64, [f64; 5]>,
    known: &HashMap<i64, usize>,
) -> Vec<(i64, usize)> {
    let list: Vec<i64> = champs.iter().copied().filter(|c| *c > 0).take(5).collect();
    let prob = |c: i64, r: usize| -> f64 {
        if let Some(&k) = known.get(&c) {
            return if k == r { 1.0 } else { 1e-6 };
        }
        let m = counts.get(&c).copied().unwrap_or_default();
        let n: f64 = m.iter().sum();
        m[r] + 0.2 / (n + 1.0) / 5.0 + 1e-9 / (n + 1.0)
    };
    let lp: Vec<[f64; 5]> = list
        .iter()
        .map(|&c| std::array::from_fn(|r| prob(c, r).ln()))
        .collect();
    fn walk(
        lp: &[[f64; 5]],
        i: usize,
        used: u8,
        perm: &mut Vec<usize>,
        s: f64,
        best: &mut (f64, Vec<usize>),
    ) {
        if i == lp.len() {
            if s > best.0 {
                *best = (s, perm.clone());
            }
            return;
        }
        for r in 0..5 {
            if used & (1 << r) == 0 {
                perm.push(r);
                walk(lp, i + 1, used | (1 << r), perm, s + lp[i][r], best);
                perm.pop();
            }
        }
    }
    let mut best = (f64::NEG_INFINITY, vec![]);
    walk(&lp, 0, 0, &mut vec![], 0.0, &mut best);
    list.into_iter().zip(best.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_enemies_are_put_on_their_likely_positions() {
        // 1: a top laner mostly, 2: mid, 3: support or bot, 4: bot; older months count half
        let tbl = json!({ "months": {
            "2026-12": { "1": [9, 0, 1, 0, 0], "2": [1, 0, 8, 0, 0], "3": [0, 0, 0, 3, 4], "4": [0, 0, 0, 6, 0] },
            "2026-08": { "3": [0, 0, 0, 0, 2] }
        } });
        let now = 1_797_366_237_099; // 2026-12
        let c = counts(&tbl, now);
        assert_eq!(c[&3], [0.0, 0.0, 0.0, 3.0, 5.0]);
        let g = guess(&[1, 2, 3, 4, 0], &c, &HashMap::new());
        assert_eq!(g, vec![(1, 0), (2, 2), (3, 4), (4, 3)]);
        // a position Riot shows wins over the table
        let g = guess(&[1, 2], &c, &HashMap::from([(1, 2)]));
        assert_eq!(g, vec![(1, 2), (2, 0)]);
    }

    #[test]
    fn months_of_times() {
        assert_eq!(month(0), "1970-01");
        // 26.11.2026 12:00 UTC
        assert_eq!(month(1_795_694_400_000), "2026-11");
        // 1.3.2024 (after a leap day)
        assert_eq!(month(1_709_251_200_000), "2024-03");
        assert_eq!(month(1_709_251_200_000 - 1), "2024-02");
    }

    #[test]
    fn draft_order_and_mid_quest_boots_beat_the_timeline_guess() {
        // Solo/Duo: the client's guess put the top player in the jungle and the mid player on top
        let p = |team: i64, pos: &str, spells: Vec<i64>, items: Vec<i64>| json!({ "puuid": "x", "champ": 1, "team": team, "pos": pos, "spells": spells, "items": items });
        let mut ps = vec![
            p(100, "jungle", vec![4, 12], vec![]),
            p(100, "jungle", vec![4, 11], vec![]),
            p(100, "top", vec![4, 12], vec![3175]),
            p(100, "bot", vec![4, 21], vec![]),
            p(100, "support", vec![4, 14], vec![3870]),
        ];
        // red: the jungler (Smite) listed in the mid slot – a swap; the hard signals still win
        ps.extend([
            p(200, "jungle", vec![4, 12], vec![]),
            p(200, "mid", vec![4, 14], vec![3170]),
            p(200, "jungle", vec![4, 11], vec![]),
            p(200, "bot", vec![4, 21], vec![]),
            p(200, "support", vec![4, 3], vec![3877]),
        ]);
        let g: Game =
            serde_json::from_value(json!({ "q": 420, "mode": "CLASSIC", "players": ps })).unwrap();
        let sl = slots(&g);
        let got: Vec<_> = g
            .players
            .iter()
            .zip(&sl)
            .map(|(p, &s)| role(p, s))
            .collect();
        assert_eq!(got, [0, 1, 2, 3, 4, 0, 2, 1, 3, 4].map(Some));
        // a blind queue: no order – the client's guess is all there is
        let g: Game = serde_json::from_value(json!({ "q": 430, "mode": "CLASSIC", "players": [p(100, "jungle", vec![4, 12], vec![])] })).unwrap();
        assert_eq!(role(&g.players[0], slots(&g)[0]), Some(1));
    }

    #[test]
    fn every_player_once_by_position_and_month() {
        let dir = std::env::temp_dir().join(format!("rs-lanes-{}", std::process::id()));
        let own = dir.join("matches");
        let others = dir.join("matches-others");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::create_dir_all(&others).unwrap();
        let now = 1_795_694_400_000i64;
        let p = |puuid: &str, champ: i64, pos: &str, spells: Vec<i64>, items: Vec<i64>| json!({ "puuid": puuid, "champ": champ, "pos": pos, "spells": spells, "items": items });
        let full = json!({ "id": "1", "t": now - DAY_MS, "mode": "CLASSIC", "remake": false, "players": [
            p("a", 103, "mid", vec![4, 14], vec![]),
            p("b", 64, "top", vec![11, 4], vec![]),        // Smite: the jungle, whatever the client said
            p("c", 412, "bot", vec![4, 3], vec![3877]),    // a support item: the support
            p("d", 222, "bot", vec![4, 7], vec![]),
            p("e", 86, "", vec![4, 12], vec![]),            // no position known: not counted
        ] });
        // a game with all ten: Ahri (103, blue, won) against Zed (238) on mid; two tops on red: no top matchup
        let mut ten: Vec<Value> = ["top", "jungle", "mid", "bot", "support"].iter().enumerate()
            .map(|(i, r)| json!({ "puuid": format!("t{i}"), "champ": 300 + i, "pos": r, "team": 100, "win": true })).collect();
        ten.extend(["top", "jungle", "mid", "bot", "top"].iter().enumerate()
            .map(|(i, r)| json!({ "puuid": format!("u{i}"), "champ": 400 + i, "pos": r, "team": 200, "win": false })));
        ten[2]["champ"] = json!(103);
        ten[7]["champ"] = json!(238);
        let ten = json!({ "id": "9", "t": now - DAY_MS, "mode": "CLASSIC", "players": ten });
        // the same game in the others' store (Live) and a lite one of player a: counted once
        let lite = json!({ "id": "1", "t": now - DAY_MS, "mode": "CLASSIC", "lite": true, "players": [p("a", 103, "mid", vec![4, 14], vec![])] });
        // an ARAM game, a remake and a game too old: left out
        let aram = json!({ "id": "2", "t": now - DAY_MS, "mode": "ARAM", "players": [p("x", 103, "mid", vec![], vec![])] });
        let remake = json!({ "id": "3", "t": now - DAY_MS, "mode": "CLASSIC", "remake": true, "players": [p("y", 103, "mid", vec![], vec![])] });
        let old = json!({ "id": "4", "t": now - 300 * DAY_MS, "mode": "CLASSIC", "players": [p("z", 103, "mid", vec![], vec![])] });
        let lines = |v: &[&Value]| {
            v.iter()
                .map(|g| g.to_string())
                .collect::<Vec<_>>()
                .join("\n")
        };
        std::fs::write(own.join("games.jsonl"), lines(&[&full, &remake, &ten])).unwrap();
        std::fs::write(
            others.join("games.jsonl"),
            lines(&[&lite, &full, &aram, &old, &ten]) + "\nnot json\n",
        )
        .unwrap();
        let (t, b) = build_all(&[own.clone(), others.clone()], now, HashMap::new());
        // the ARAM game: not in the lane table, in the builds' own ARAM column
        assert_eq!(b["champs"]["103"]["aram"]["n"], 1);
        assert_eq!(t, build(&[own, others], now));
        assert_eq!(t["n"], 4 + 10);
        // matchups: mid, jungle, bot once each (the game is stored twice); the double top and the
        // support without an opponent left out
        assert_eq!(t["muN"], 3);
        assert_eq!(t["mu"]["mid"]["103-238"], json!([1, 1]));
        assert_eq!(t["mu"]["jungle"]["301-401"], json!([1, 1]));
        assert!(t["mu"]["top"].as_object().unwrap().is_empty());
        assert!(t["mu"]["support"].as_object().unwrap().is_empty());
        let m = &t["months"]["2026-11"];
        assert_eq!(m["103"], json!([0, 0, 2, 0, 0]));
        assert_eq!(m["64"], json!([0, 1, 0, 0, 0]));
        assert_eq!(m["412"], json!([0, 0, 0, 0, 1]));
        assert_eq!(m["222"], json!([0, 0, 0, 1, 0]));
        assert!(m.get("86").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod timing {
    /// How long the full read of a data folder takes (RS_TIME_DATA=<data folder>; only reads).
    #[test]
    #[ignore]
    fn time_a_full_read() {
        let Some(d) = std::env::var_os("RS_TIME_DATA") else {
            return;
        };
        let d = std::path::PathBuf::from(d);
        let kinds = crate::builds::kinds(&d);
        let t = std::time::Instant::now();
        let (a, _) = super::build_all(
            &[d.join("matches"), d.join("matches-others")],
            crate::now_ms(),
            kinds,
        );
        println!("build_all {:?} ({} samples)", t.elapsed(), a["n"]);
    }
}
