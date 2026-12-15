//! ARAM: Mayhem augment tiers (S–D) for a champion, from the stored Mayhem games (the own ones and
//! every player's the app read), ranked by how often a game with the augment was won. Riot's policy
//! says products cannot DISPLAY win rates for augments: no number is ever shown or sent to the
//! window, only the letter (the user's decision 2026-12-08, as Blitz does).
//!
//! Within each rarity (silver, gold, prismatic: offered at their own stages) the augments are ranked
//! by the champion's win rate with them, pulled towards its class's win rate with the augment while
//! the champion has few games with it (marksmen, mages, tanks …: CommunityDragon's first role), that
//! one towards all players' while the class has few, and that one towards 50 % while the augment is
//! rare; the top 10 % are S, then A (to 30 %), B (to 60 %), C (to 85 %), D. (Without the class a
//! champion's ~80 stored games hardly moved its tiers from everyone's: they looked the same for
//! every champion, user 2026-12-11.)
use super::*;
use std::collections::HashMap;
use std::sync::Mutex;

/// Games of the last 30 days; 90 when there are fewer than this many.
const MIN_GAMES: u64 = 300;
/// How many of the champion's own games with an augment count as much as all players' win rate
/// with it (the pull), and how many games of an augment count as much as an even 50 %.
const PULL: f64 = 25.0;
const PRIOR: f64 = 40.0;
/// How many games of the champion's class with an augment count as much as all players' win rate.
const PULL_CLASS: f64 = 40.0;
/// An augment taken fewer times than this in the whole window is left out (gone from the mode).
const MIN_SEEN: u64 = 5;
/// Read again after this long.
const STALE_MS: i64 = 30 * 60 * 1000;

/// augment → (games taken, games won)
pub type Picks = HashMap<i64, (u64, u64)>;

/// The tallies of the window: all players' picks, every champion's games and picks.
#[derive(Default, Clone)]
pub struct Tally {
    pub games: u64,
    pub players: u64,
    pub days: u32,
    /// augment → (games taken, games won)
    pub picks: HashMap<i64, (u64, u64)>,
    /// champion → (games, augment → (games taken, games won))
    pub champs: HashMap<i64, (u64, Picks)>,
}

static CACHE: Mutex<Option<(i64, Tally)>> = Mutex::new(None);

/// One stored game line into the tallies (Mayhem only, every player with augments).
pub fn add_game(t: &mut Tally, g: &Value) {
    if g["mode"] != "KIWI" || g["remake"] == true {
        return;
    }
    let mut any = false;
    for p in g["players"].as_array().into_iter().flatten() {
        let augs: Vec<i64> = p["aug"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_i64)
            .filter(|a| *a > 0)
            .collect();
        let Some(champ) = p["champ"].as_i64().filter(|_| !augs.is_empty()) else {
            continue;
        };
        any = true;
        t.players += 1;
        let won = u64::from(p["win"] == true);
        let c = t.champs.entry(champ).or_default();
        c.0 += 1;
        for a in augs {
            let g = t.picks.entry(a).or_default();
            g.0 += 1;
            g.1 += won;
            let m = c.1.entry(a).or_default();
            m.0 += 1;
            m.1 += won;
        }
    }
    if any {
        t.games += 1;
    }
}

fn read_window(data: &Path, days: u32) -> Tally {
    use std::io::BufRead;
    let since = now_ms() - i64::from(days) * 86_400_000;
    let mut t = Tally {
        days,
        ..Tally::default()
    };
    // the same game can be in both files (an own game also read on a player page): once
    let mut seen = std::collections::HashSet::new();
    for dir in ["matches", "matches-others"] {
        let Ok(f) = std::fs::File::open(data.join(dir).join("games.jsonl")) else {
            continue;
        };
        for line in std::io::BufReader::new(f).lines().map_while(Result::ok) {
            // most lines are other modes: looked at only when they say Mayhem
            if !line.contains("\"KIWI\"") {
                continue;
            }
            let Ok(g) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if g["t"].as_i64().unwrap_or(0) < since {
                continue;
            }
            if !seen.insert(g["id"].to_string()) {
                continue;
            }
            add_game(&mut t, &g);
        }
    }
    t
}

fn tally(data: &Path) -> Tally {
    if let Some((at, t)) = CACHE.lock().unwrap().as_ref() {
        if now_ms() - at < STALE_MS {
            return t.clone();
        }
    }
    let mut t = read_window(data, 30);
    if t.games < MIN_GAMES {
        t = read_window(data, 90);
    }
    *CACHE.lock().unwrap() = Some((now_ms(), t.clone()));
    t
}

/// S–D by rank: the top 10 % S, to 30 % A, to 60 % B, to 85 % C, the rest D.
pub fn tier_at(rank: usize, of: usize) -> &'static str {
    let q = rank as f64 / of.max(1) as f64;
    if q < 0.10 {
        "S"
    } else if q < 0.30 {
        "A"
    } else if q < 0.60 {
        "B"
    } else if q < 0.85 {
        "C"
    } else {
        "D"
    }
}

/// The tiers of a champion: { rarity: [[augment id, tier], …] (best first) } – rarity from the
/// game's augment list ({ id: [icon, name, rarity] }); augments it doesn't know are left out.
/// `class_of`: each champion's class (none known: straight to all players' win rate).
pub fn tiers_of(t: &Tally, champ: i64, known: &Value, class_of: &HashMap<i64, String>) -> Value {
    let (_, own) = t.champs.get(&champ).cloned().unwrap_or_default();
    // the other champions of its class, their picks added up
    let mut kin: Picks = HashMap::new();
    if let Some(class) = class_of.get(&champ) {
        for (c, (_, picks)) in &t.champs {
            if *c != champ && class_of.get(c) == Some(class) {
                for (a, (n, w)) in picks {
                    let k = kin.entry(*a).or_default();
                    k.0 += n;
                    k.1 += w;
                }
            }
        }
    }
    let mut by_rarity: HashMap<String, Vec<(i64, f64)>> = HashMap::new();
    for (&a, &(n, won)) in &t.picks {
        if n < MIN_SEEN {
            continue;
        }
        // the three rarities only (no event choices), and no nameless placeholders
        let k = &known[a.to_string()];
        let Some(rarity) = k[2]
            .as_str()
            .filter(|r| ["silver", "gold", "prismatic"].contains(r))
        else {
            continue;
        };
        if k[1].as_str().is_none_or(|n| n.trim().is_empty()) {
            continue;
        }
        let global = (won as f64 + PRIOR * 0.5) / (n as f64 + PRIOR);
        let (kn, kw) = kin.get(&a).copied().unwrap_or_default();
        let class = (kw as f64 + PULL_CLASS * global) / (kn as f64 + PULL_CLASS);
        let (mn, mw) = own.get(&a).copied().unwrap_or_default();
        let score = (mw as f64 + PULL * class) / (mn as f64 + PULL);
        by_rarity
            .entry(rarity.to_string())
            .or_default()
            .push((a, score));
    }
    let mut out = serde_json::Map::new();
    for (r, mut list) in by_rarity {
        list.sort_by(|x, y| {
            y.1.partial_cmp(&x.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(x.0.cmp(&y.0))
        });
        let len = list.len();
        let rows: Vec<Value> = list
            .iter()
            .enumerate()
            .map(|(i, (a, _))| json!([a, tier_at(i, len)]))
            .collect();
        out.insert(r, Value::Array(rows));
    }
    Value::Object(out)
}

/// What the Live page shows for a champion in Mayhem: { games, champGames, days, tiers }.
pub async fn of(data: &Path, champ: i64) -> Value {
    let dir = data.to_path_buf();
    let t = tauri::async_runtime::spawn_blocking(move || tally(&dir))
        .await
        .unwrap_or_default();
    let known = crate::live::game_assets(data).await["augments"].clone();
    let classes = classes(&crate::live::champions(data).await);
    json!({
        "games": t.games,
        "champGames": t.champs.get(&champ).map_or(0, |c| c.0),
        "days": t.days,
        "tiers": tiers_of(&t, champ, &known, &classes),
    })
}

/// Each champion's class from the champion list (CommunityDragon's roles: the first one).
pub fn classes(list: &Value) -> HashMap<i64, String> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| Some((c["id"].as_i64()?, c["roles"][0].as_str()?.to_string())))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiers_follow_how_often_an_augment_wins() {
        let mut t = Tally::default();
        // 40 Mayhem games: champion 1 wins every game with 10, half with 11; champion 2 wins with 20
        // three in four, with 21 never
        for i in 0..40 {
            add_game(
                &mut t,
                &json!({ "mode": "KIWI", "players": [
                    { "champ": 1, "win": true, "aug": [10] },
                    { "champ": 1, "win": i % 2 == 0, "aug": [11] },
                    { "champ": 2, "win": i % 4 != 0, "aug": [20] },
                    { "champ": 2, "win": false, "aug": [21] },
                    { "champ": 3, "aug": [] }
                ] }),
            );
        }
        // other modes and remakes don't count
        add_game(
            &mut t,
            &json!({ "mode": "CLASSIC", "players": [{ "champ": 1, "aug": [99] }] }),
        );
        add_game(
            &mut t,
            &json!({ "mode": "KIWI", "remake": true, "players": [{ "champ": 1, "aug": [99] }] }),
        );
        assert_eq!((t.games, t.players), (40, 160));
        assert_eq!(t.picks[&10], (40, 40));
        let known = json!({ "10": ["", "A", "gold"], "11": ["", "B", "gold"], "20": ["", "C", "gold"],
            "21": ["", "D", "silver"] });
        let ids = |v: &Value, r: &str| -> Vec<i64> {
            v[r].as_array()
                .unwrap()
                .iter()
                .map(|x| x[0].as_i64().unwrap())
                .collect()
        };
        // all players: 10 (always won) before 20 (3 in 4) before 11 (half)
        let none = HashMap::new();
        assert_eq!(
            ids(&tiers_of(&t, 77, &known, &none), "gold"),
            vec![10, 20, 11]
        );
        let one = tiers_of(&t, 1, &known, &none);
        assert_eq!(one["gold"][0], json!([10, "S"]));
        // 21 is known as silver: a list of its own
        assert_eq!(one["silver"][0][0], 21);
        // only letters go out, never a number
        assert!(one.to_string().chars().filter(|c| *c == '.').count() == 0);
        assert_eq!(tier_at(0, 10), "S");
        assert_eq!(tier_at(9, 10), "D");
    }

    #[test]
    fn a_champion_with_few_games_goes_by_its_class() {
        let mut t = Tally::default();
        // mages (1, 2) win with 30 and lose with 31, marksmen (3, 4) the other way round
        for i in 0..30 {
            add_game(
                &mut t,
                &json!({ "mode": "KIWI", "players": [
                    { "champ": 1, "win": i % 5 != 0, "aug": [30] }, { "champ": 2, "win": i % 5 == 0, "aug": [31] },
                    { "champ": 3, "win": i % 5 == 0, "aug": [30] }, { "champ": 4, "win": i % 5 != 0, "aug": [31] }
                ] }),
            );
        }
        let known = json!({ "30": ["", "Arcane", "gold"], "31": ["", "Crit", "gold"] });
        let classes = classes(
            &json!([{ "id": 1, "roles": ["mage"] }, { "id": 2, "roles": ["mage", "support"] },
            { "id": 3, "roles": ["marksman"] }, { "id": 4, "roles": ["marksman"] },
            { "id": 5, "roles": ["mage"] }, { "id": 6, "roles": ["marksman"] }]),
        );
        // 5 and 6 never played: each its class's best first (everyone's are even)
        assert_eq!(tiers_of(&t, 5, &known, &classes)["gold"][0][0], 30);
        assert_eq!(tiers_of(&t, 6, &known, &classes)["gold"][0][0], 31);
    }
    /// Real data, read only: RS_REAL_DATA=<data folder> cargo test real_data -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_data() {
        let Some(dir) = std::env::var_os("RS_REAL_DATA") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        let t = tally(&dir);
        let assets: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("assets.json")).unwrap())
                .unwrap();
        // RS_CHAMP=<id> for another champion, RS_AUG_FIND=<name>,<name> to print those augments' tiers
        let champ = std::env::var("RS_CHAMP")
            .ok()
            .and_then(|c| c.parse().ok())
            .unwrap_or(86);
        let list: Value = serde_json::from_str(
            &std::fs::read_to_string(dir.join("champions.json")).unwrap_or_default(),
        )
        .unwrap_or_default();
        let tiers = tiers_of(&t, champ, &assets["augments"], &classes(&list["list"]));
        let find = std::env::var("RS_AUG_FIND")
            .unwrap_or_default()
            .to_lowercase();
        for r in ["prismatic", "gold", "silver"] {
            let row = tiers[r].as_array().cloned().unwrap_or_default();
            for x in &row {
                let name = assets["augments"][x[0].to_string()][1]
                    .as_str()
                    .unwrap_or("?");
                if !find.is_empty() && find.split(',').any(|f| f == name.to_lowercase()) {
                    println!("{name}: {} ({r})", x[1]);
                }
            }
            let s: Vec<String> = row
                .iter()
                .filter(|x| x[1] == "S")
                .map(|x| {
                    assets["augments"][x[0].to_string()][1]
                        .as_str()
                        .unwrap_or("?")
                        .to_string()
                })
                .collect();
            println!("{r}: {} augments, S = {:?}", row.len(), s);
        }
        println!(
            "games {} days {} garen {}",
            t.games,
            t.days,
            t.champs.get(&86).map_or(0, |c| c.0)
        );
        assert!(t.games > 0);
    }
}
