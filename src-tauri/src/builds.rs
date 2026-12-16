//! Builds per champion and position from the stored games – the own ones and the other players'
//! (Live, the player pages), the last DAYS days, Summoner's Rift: the rune pages and the items, each
//! with its number of games and wins. Counted in the lane table's run over the stores (lanes.rs, one
//! read of each file), kept as `builds.json`; nothing leaves the PC.
//!
//! Champion by champion, not matchup by matchup: the stores are too small for that yet (a crawler
//! would change it – not before Riot answered).
//!
//! What the client's games carry and what not (checked 07.12.2026 on 300 stored games):
//! - the rune page without the stat shards: primary style, the six runes, the secondary style –
//!   whole pages only in games stored since then (and the own games, from the raw archive); the
//!   keystone and the secondary style in every game;
//! - no item purchases in the timelines: the items are the inventory at the end of the game – boots
//!   and finished items, never a starter, "first" or "second" item.
//!
//! First choice since 07.12.2026: the counts from Riot's official API (match-v5 with timelines –
//! start, item order, skill order, whole pages with shards), made every hour by the job
//! `.github/workflows/stats.yml` (tools/stats/collect.js) and put on the release "stats-data".
//! Downloaded as `riot-builds.json`; a champion with too few games there falls back to the own
//! stored games.
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

/// Days counted back from now.
pub const DAYS: i64 = 90;
/// Fewer games than this: no recommendation, only shown faded (the window and the item sets
/// take it from the table, never a number of their own).
pub const MIN_GAMES: u32 = 5;
const DAY_MS: i64 = 86_400_000;
/// The columns of the table: the five positions of Summoner's Rift, then ARAM (no lanes there).
pub const KEYS: [&str; 6] = ["top", "jungle", "mid", "bot", "support", "aram"];
pub const ARAM: usize = 5;
const TOP_KS: usize = 12;
const TOP_PAGES: usize = 12;
const TOP_BOOTS: usize = 8;
const TOP_ITEMS: usize = 24;
const TOP_SPELLS: usize = 8;

/// A player as builds.rs needs him (the rest of the stored game is not read).
#[derive(Deserialize, Default)]
pub struct Runes {
    #[serde(default)]
    pub keystone: i64,
    #[serde(default)]
    pub sub: i64,
    /// primary style and the six runes (stored since 07.12.2026)
    #[serde(default)]
    pub ps: i64,
    #[serde(default)]
    pub rp: Vec<i64>,
}

#[derive(Default)]
struct Cell {
    n: u32,
    w: u32,
    patches: BTreeMap<String, u32>,
    ks: HashMap<(i64, i64), [u32; 2]>,
    pages: HashMap<(i64, [i64; 6], i64), [u32; 2]>,
    boots: HashMap<i64, [u32; 2]>,
    items: HashMap<i64, [u32; 2]>,
    /// the two summoner spells, the smaller id first
    spells: HashMap<(i64, i64), [u32; 2]>,
}

fn bump<K: std::hash::Hash + Eq>(m: &mut HashMap<K, [u32; 2]>, k: K, win: bool) {
    let e = m.entry(k).or_insert([0; 2]);
    e[0] += 1;
    e[1] += u32::from(win);
}
/// The most played first (then the higher win count, then the key – the same order every run).
fn top<K: Ord + Clone>(m: HashMap<K, [u32; 2]>, n: usize) -> Vec<(K, [u32; 2])> {
    let mut v: Vec<(K, [u32; 2])> = m.into_iter().collect();
    v.sort_by(|a, b| {
        b.1[0]
            .cmp(&a.1[0])
            .then(b.1[1].cmp(&a.1[1]))
            .then(a.0.cmp(&b.0))
    });
    v.truncate(n);
    v
}

/// The counts while the stores are read.
pub struct Acc {
    from: i64,
    /// item id -> 'b' boots, 'l' finished item (live.rs item_kind); empty: no items counted
    kinds: HashMap<i64, char>,
    cells: HashMap<(i64, usize), Cell>,
    n: u64,
}

impl Acc {
    pub fn new(now: i64, kinds: HashMap<i64, char>) -> Self {
        Acc {
            from: now - DAYS * DAY_MS,
            kinds,
            cells: HashMap::new(),
            n: 0,
        }
    }
    /// One player of one game (each counted once – lanes.rs makes sure), on position `r` (0..5).
    /// False when the game is left out (too old, no champion).
    #[allow(clippy::too_many_arguments)]
    pub fn add(
        &mut self,
        t: i64,
        champ: i64,
        r: usize,
        patch: &str,
        win: bool,
        runes: &Runes,
        items: &[i64],
    ) -> bool {
        if t < self.from || champ <= 0 || r >= KEYS.len() {
            return false;
        }
        let c = self.cells.entry((champ, r)).or_default();
        c.n += 1;
        c.w += u32::from(win);
        if !patch.is_empty() {
            *c.patches.entry(patch.to_string()).or_insert(0) += 1;
        }
        if runes.keystone > 0 && runes.sub > 0 {
            bump(&mut c.ks, (runes.keystone, runes.sub), win);
        }
        if runes.ps > 0 && runes.sub > 0 && runes.rp.len() == 6 && runes.rp.iter().all(|x| *x > 0) {
            let mut rp = [0i64; 6];
            rp.copy_from_slice(&runes.rp);
            bump(&mut c.pages, (runes.ps, rp, runes.sub), win);
        }
        let mut seen: Vec<i64> = vec![];
        for &i in items {
            if i <= 0 || seen.contains(&i) {
                continue;
            }
            seen.push(i);
            match self.kinds.get(&i) {
                Some('b') => bump(&mut c.boots, i, win),
                Some('l') => bump(&mut c.items, i, win),
                _ => {}
            }
        }
        self.n += 1;
        true
    }
    /// The summoner spells of the player just added (`add` said true).
    pub fn spells(&mut self, champ: i64, r: usize, spells: &[i64], win: bool) {
        if let ([a, b], Some(c)) = (spells, self.cells.get_mut(&(champ, r))) {
            if *a > 0 && *b > 0 {
                bump(&mut c.spells, (*a.min(b), *a.max(b)), win);
            }
        }
    }
    /// { "v": 1, "at", "days", "n", "items": whether items were counted, "champs": { "103": { "mid": {
    ///   "n", "w", "patches": { "16.23": n }, "ks": [[keystone, sub, n, w]],
    ///   "pages": [[primary style, [six runes], sub, n, w]], "boots": [[id, n, w]], "items": [[id, n, w]],
    ///   "spells": [[[spell, spell], n, w]] } } } }
    pub fn finish(self, now: i64) -> Value {
        let mut champs: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
        for ((champ, r), c) in self.cells {
            let ks: Vec<Value> = top(c.ks, TOP_KS)
                .into_iter()
                .map(|((k, s), v)| json!([k, s, v[0], v[1]]))
                .collect();
            let pages: Vec<Value> = top(c.pages, TOP_PAGES)
                .into_iter()
                .map(|((ps, rp, sub), v)| json!([ps, rp, sub, v[0], v[1]]))
                .collect();
            let list = |m, n| -> Vec<Value> {
                top(m, n)
                    .into_iter()
                    .map(|(i, v)| json!([i, v[0], v[1]]))
                    .collect()
            };
            let spells: Vec<Value> = top(c.spells, TOP_SPELLS)
                .into_iter()
                .map(|((a, b), v)| json!([[a, b], v[0], v[1]]))
                .collect();
            let cell = json!({ "n": c.n, "w": c.w, "patches": c.patches, "ks": ks, "pages": pages,
                "boots": list(c.boots, TOP_BOOTS), "items": list(c.items, TOP_ITEMS), "spells": spells });
            champs
                .entry(champ.to_string())
                .or_default()
                .insert(KEYS[r].to_string(), cell);
        }
        json!({ "v": 1, "at": now, "days": DAYS, "min": MIN_GAMES, "n": self.n, "items": !self.kinds.is_empty(), "champs": champs })
    }
}

/// The item kinds from the cached game assets (live.rs: items as [icon, name, kind]).
pub fn kinds(data: &Path) -> HashMap<i64, char> {
    let Ok(t) = std::fs::read_to_string(data.join("assets.json")) else {
        return HashMap::new();
    };
    let Ok(v) = serde_json::from_str::<Value>(&t) else {
        return HashMap::new();
    };
    v["items"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(id, x)| {
            let k = x.get(2)?.as_str()?.chars().next()?;
            Some((id.parse().ok()?, k))
        })
        .collect()
}

// ---------- the counts from Riot's official API (the stats job) ----------

const REMOTE_URL: &str = "https://github.com/Zlizz3R/rift-switch/releases/download/stats-data/";
pub const REMOTE_FILE: &str = "riot-builds.json";
/// The spans the official counts come in (setting "buildsSpan", picked in Live › Builds, user
/// 2026-12-11): 90 days, 30 days, the newest patch – whole patches, like the stats job keeps them.
pub const SPANS: [&str; 3] = ["90", "30", "patch"];
/// A span's file here and on the stats job's release.
fn span_files(span: &str) -> (&'static str, &'static str) {
    match span {
        "30" => ("riot-builds-30d.json", "builds-30d.json.gz"),
        "patch" => ("riot-builds-patch.json", "builds-patch.json.gz"),
        _ => (REMOTE_FILE, "builds.json.gz"),
    }
}
/// The span picked (none without the app's core: the tests).
fn span() -> String {
    if crate::CORE.get().is_none() {
        return "90".into();
    }
    crate::with(|c| {
        c.st.settings
            .get("buildsSpan")
            .and_then(Value::as_str)
            .unwrap_or("90")
            .to_string()
    })
}
/// Fewer games of a champion on a position there: the own stored games instead – when they are more.
const REMOTE_MIN: u64 = 20;
/// Downloaded again after an hour (the job runs every hour), tried at most every 30 minutes.
const REMOTE_AGE_MS: i64 = 3600 * 1000;
static REMOTE_TRIED: std::sync::Mutex<Vec<(String, i64)>> = std::sync::Mutex::new(Vec::new());
type Cached = Option<(
    std::path::PathBuf,
    std::time::SystemTime,
    std::sync::Arc<Remote>,
)>;
static REMOTE: std::sync::Mutex<Cached> = std::sync::Mutex::new(None);

/// The official counts as kept: each champion's positions with their games and wins, and where in the
/// file the rest stands – read and parsed when asked. The whole file parsed took 515 MB for its 13 MB
/// (mostly the matchups, measured 2026-12-11); its text alone is 35 MB by now, held from the first champ
/// select until the app ends.
pub struct Remote {
    at: Value,
    champs: HashMap<String, Vec<RemoteCell>>,
    /// the file and its time when it was read (none in tests)
    file: Option<(std::path::PathBuf, std::time::SystemTime)>,
}
struct RemoteCell {
    role: String,
    n: u64,
    w: u64,
    /// its JSON text in the file: from byte, how many
    from: u64,
    len: usize,
}
#[derive(serde::Deserialize)]
struct RemoteFile<'a> {
    #[serde(default)]
    v: Value,
    #[serde(default)]
    source: Value,
    #[serde(default)]
    at: Value,
    #[serde(borrow)]
    champs: Option<HashMap<&'a str, HashMap<&'a str, &'a serde_json::value::RawValue>>>,
}
#[derive(serde::Deserialize)]
struct Counts {
    #[serde(default)]
    n: u64,
    #[serde(default)]
    w: u64,
}
impl Remote {
    /// A file from the stats job (counts only, the format the app knows); None for anything else.
    pub fn parse(text: &str) -> Option<Remote> {
        let f: RemoteFile = serde_json::from_str(text).ok()?;
        if f.v != 1 || f.source != "riot-api" {
            return None;
        }
        let champs = f
            .champs?
            .into_iter()
            .map(|(id, roles)| {
                let cells = roles
                    .into_iter()
                    .map(|(role, raw)| {
                        let raw = raw.get();
                        let c =
                            serde_json::from_str::<Counts>(raw).unwrap_or(Counts { n: 0, w: 0 });
                        RemoteCell {
                            role: role.to_string(),
                            n: c.n,
                            w: c.w,
                            // (a part of `text`: the places tell where)
                            from: (raw.as_ptr() as usize - text.as_ptr() as usize) as u64,
                            len: raw.len(),
                        }
                    })
                    .collect();
                (id.to_string(), cells)
            })
            .collect();
        Some(Remote {
            at: f.at,
            champs,
            file: None,
        })
    }
    /// A position's counts out of the file; Null when it was replaced meanwhile (the next question
    /// reads the new one).
    fn value(&self, c: &RemoteCell) -> Value {
        use std::io::{Read, Seek, SeekFrom};
        let read = || -> Option<Value> {
            let (path, time) = self.file.as_ref()?;
            let mut f = std::fs::File::open(path).ok()?;
            if f.metadata().ok()?.modified().ok()? != *time {
                return None;
            }
            f.seek(SeekFrom::Start(c.from)).ok()?;
            let mut part = vec![0; c.len];
            f.read_exact(&mut part).ok()?;
            serde_json::from_slice(&part).ok()
        };
        read().unwrap_or(Value::Null)
    }
    /// A champion's position (Null when the counts have none).
    fn cell(&self, champ: i64, role: &str) -> Value {
        self.champs
            .get(&champ.to_string())
            .and_then(|c| c.iter().find(|c| c.role == role))
            .map_or(Value::Null, |c| self.value(c))
    }
    /// The champion's most played position on Summoner's Rift.
    fn busiest(&self, champ: i64) -> Option<&RemoteCell> {
        self.champs
            .get(&champ.to_string())?
            .iter()
            .filter(|c| KEYS[..5].contains(&c.role.as_str()))
            .max_by_key(|c| c.n)
    }
}

/// The downloaded file of the span picked, read once per change of the file; the 90 days' while the
/// picked one isn't there yet (its download runs, or the stats job doesn't make it yet). One kept in
/// memory at a time.
fn remote(data: &Path) -> Option<std::sync::Arc<Remote>> {
    let picked = data.join(span_files(&span()).0);
    let f = if picked.exists() {
        picked
    } else {
        data.join(REMOTE_FILE)
    };
    let t = std::fs::metadata(&f).and_then(|m| m.modified()).ok()?;
    let mut c = REMOTE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((p, at, v)) = c.as_ref() {
        if *p == f && *at == t {
            return Some(v.clone());
        }
    }
    let mut v = Remote::parse(&std::fs::read_to_string(&f).ok()?)?;
    v.file = Some((f.clone(), t));
    let v = std::sync::Arc::new(v);
    *c = Some((f, t, v.clone()));
    Some(v)
}

/// The official counts of each of these champions on a position against `vs` there – Live's champ
/// select helper adds them to the stored games' lane table (it had only those: 38 games of a matchup
/// where the Matchup tab showed 100, user 2026-12-16). { champ: [n, w] }, only the ones with a game.
pub fn matchups(data: &Path, role: &str, vs: i64, champs: &[i64]) -> Value {
    let Some(r) = remote(data) else {
        return json!({});
    };
    let mut out = Map::new();
    for &c in champs.iter().filter(|c| **c > 0 && **c != vs) {
        let m = &r.cell(c, role)["mu"][vs.to_string()];
        let n = m["n"].as_u64().unwrap_or(0);
        if n > 0 {
            out.insert(c.to_string(), json!([n, m["w"].as_u64().unwrap_or(0)]));
        }
    }
    Value::Object(out)
}

/// Every champion's games and wins on one position of the official counts – { "rates": {champ:
/// [n, w]}, "at" } – for Live's win rates in ARAM ("aram") and ARAM: Mayhem ("mayhem").
pub fn rates(data: &Path, role: &str) -> Value {
    let Some(r) = remote(data) else {
        return json!({ "rates": {} });
    };
    rates_of(&r, role)
}
fn rates_of(r: &Remote, role: &str) -> Value {
    let mut out = Map::new();
    for (id, cells) in &r.champs {
        if let Some(c) = cells.iter().find(|c| c.role == role && c.n > 0) {
            out.insert(id.clone(), json!([c.n, c.w]));
        }
    }
    json!({ "rates": out, "at": r.at.clone() })
}

/// Fetches the stats job's file when the one here is older than an hour (in the background; until
/// then the old one or the own games answer).
pub async fn refresh_remote(data: std::path::PathBuf) {
    let (file, name) = span_files(&span());
    let f = data.join(file);
    let fresh = std::fs::metadata(&f)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|e| (e.as_millis() as i64) < REMOTE_AGE_MS);
    {
        let mut tried = REMOTE_TRIED.lock().unwrap_or_else(|e| e.into_inner());
        let now = crate::now_ms();
        let last = tried.iter().find(|(n, _)| n == name).map_or(0, |x| x.1);
        if fresh || now - last < 30 * 60 * 1000 {
            return;
        }
        tried.retain(|(n, _)| n != name);
        tried.push((name.to_string(), now));
    }
    let Ok(r) = crate::riot::web_client()
        .get(format!("{REMOTE_URL}{name}"))
        .timeout(std::time::Duration::from_secs(60))
        .send()
        .await
        .and_then(|r| r.error_for_status())
    else {
        return; // not there yet (the job hasn't run) or offline
    };
    let Ok(bytes) = r.bytes().await else { return };
    let mut text = String::new();
    use std::io::Read;
    // at most 256 MB unpacked (16.5 MB on 2026-12-12; tools/stats/collect.js warns from 100 MB on)
    if flate2::read::GzDecoder::new(&bytes[..])
        .take(256 << 20)
        .read_to_string(&mut text)
        .is_err()
    {
        return;
    }
    if Remote::parse(&text).is_some() {
        match crate::store::write_atomic(&f, text.as_bytes()) {
            // Live › Builds asks again (a span just picked shows its own counts)
            Ok(()) => crate::emit("builds-fresh", json!(name)),
            Err(e) => crate::log_error("builds", &e.to_string()),
        }
    } else {
        crate::log_error("builds", "the stats file was not understood");
    }
}

/// The build styles the stats job tells apart (tools/stats/agg.js `itemStyles`).
pub const STYLES: [&str; 6] = ["ap", "ad", "leth", "bruiser", "tank", "hybrid"];

/// The style picked for a champion in Live › Builds (setting "buildStyle"), if any.
fn picked_style(champ: i64) -> Option<String> {
    // none without the app's core (the tests)
    crate::CORE.get()?;
    crate::with(|c| {
        c.st.settings
            .get("buildStyle")
            .and_then(|m| m[champ.to_string()].as_str().map(String::from))
    })
}

/// A cell with build styles (the official counts): the picked one's counts in place of the whole
/// position's – "style" names it, "styles" lists them all with their games ([style, n, w], most first).
pub fn with_style(mut cell: Value, pick: Option<&str>) -> Value {
    let Some(all) = cell["styles"].as_object().cloned() else {
        return cell;
    };
    let mut list: Vec<(String, u64, u64)> = all
        .iter()
        .map(|(k, c)| {
            (
                k.clone(),
                c["n"].as_u64().unwrap_or(0),
                c["w"].as_u64().unwrap_or(0),
            )
        })
        .collect();
    list.sort_by_key(|x| std::cmp::Reverse(x.1));
    // the whole position's games and wins, for the "All" tab
    cell["all"] = json!([cell["n"].clone(), cell["w"].clone()]);
    if let Some((s, c)) = pick.and_then(|p| all.get(p).map(|c| (p, c))) {
        for k in [
            "n", "w", "ks", "pages", "boots", "items", "start", "order", "skills", "seq", "spells",
            "rk",
        ] {
            if !c[k].is_null() {
                cell[k] = c[k].clone();
            }
        }
        cell["style"] = json!(s);
    }
    cell["styles"] = json!(list
        .iter()
        .map(|(k, n, w)| json!([k, n, w]))
        .collect::<Vec<_>>());
    cell
}

/// The matchup against `vs` (the enemy on the own position) beside the position's values, for Live ›
/// Builds' Matchup tab: "matchup" { rk, spells, items, boots, start, order } (of the picked build style
/// when one is picked), "muN" / "muW" its games and wins, "muStyles" { style: games } (the tabs with
/// none are greyed out), "vs", "overall" [n, w]. Without a game of it no "matchup" and "muN": 0 (the
/// window then shows the overall values with a note).
pub fn with_matchup(mut cell: Value, mu: &Value, vs: i64, pick: Option<&str>) -> Value {
    let m = &mu[vs.to_string()];
    cell["vs"] = json!(vs);
    cell["overall"] = json!([cell["n"].clone(), cell["w"].clone()]);
    let mut styles = Map::new();
    styles.insert("".into(), json!(m["n"].as_u64().unwrap_or(0)));
    for s in STYLES {
        styles.insert(s.into(), json!(m["st"][s]["n"].as_u64().unwrap_or(0)));
    }
    cell["muStyles"] = Value::Object(styles);
    let src = match pick {
        Some(p) if cell["style"] == p => &m["st"][p],
        _ => m,
    };
    let n = src["n"].as_u64().unwrap_or(0);
    cell["muN"] = json!(n);
    cell["muW"] = json!(src["w"].as_u64().unwrap_or(0));
    if n > 0 {
        let mut m = Map::new();
        for k in ["rk", "spells", "items", "boots", "start", "order"] {
            m.insert(k.into(), src[k].clone());
        }
        cell["matchup"] = Value::Object(m);
    }
    cell
}

/// One champion on one position: the official API's counts when there are enough (or more than the
/// own games), else the stored games' table (with its "at", "days" and whether items were counted).
/// "source": "riot" | "local". Whatever there is shows, also from a few games.
pub fn of(data: &Path, champ: i64, role: &str) -> Value {
    of_vs(data, champ, role, None)
}

/// `of`, and with `vs` the matchup against that enemy (`with_matchup`; the stored games have none).
/// No position ("": the Practice Tool, blind pick – nobody is given one) is the champion's most
/// played one, not the player's own lane (Jinx showed Top there, user 2026-12-16). "role" says which.
pub fn of_vs(data: &Path, champ: i64, role: &str, vs: Option<i64>) -> Value {
    let role = if role.is_empty() {
        main_role(data, champ).unwrap_or_else(|| "top".into())
    } else {
        role.to_string()
    };
    let mut out = of_vs_at(data, champ, &role, vs);
    if out.is_object() {
        out["role"] = json!(role);
    }
    out
}

fn of_vs_at(data: &Path, champ: i64, role: &str, vs: Option<i64>) -> Value {
    let r = remote(data);
    let local = local_of(data, champ, role);
    let own = local["n"].as_u64().unwrap_or(0);
    let mut out = local;
    // this position as the official counts have it (parsed here: they are kept as text)
    let here = r.as_ref().map_or(Value::Null, |r| r.cell(champ, role));
    if let Some(r) = &r {
        let n = here["n"].as_u64().unwrap_or(0);
        if n >= REMOTE_MIN || n > own {
            let mut c = here.clone();
            // the matchups are many: never sent whole
            let mu = c
                .as_object_mut()
                .and_then(|o| o.remove("mu"))
                .unwrap_or(Value::Null);
            let pick = picked_style(champ);
            out = with_style(c, pick.as_deref());
            if let Some(vs) = vs.filter(|v| *v > 0) {
                out = with_matchup(out, &mu, vs, pick.as_deref());
            }
            out["source"] = json!("riot");
            out["at"] = r.at.clone();
            out["hasItems"] = json!(true);
            out["min"] = json!(MIN_GAMES);
        }
    }
    if let Some(vs) = vs.filter(|v| *v > 0) {
        if out.is_object() && out["vs"].is_null() {
            out["vs"] = json!(vs);
            out["muN"] = json!(0);
            out["overall"] = json!([out["n"].clone(), out["w"].clone()]);
        }
    }
    // the skill orders (only the official games have them) and the summoner spells always show: from
    // the official counts even with few games – this position, else the champion's most played one on
    // Summoner's Rift (ARAM takes no spells from there: Smite or Teleport don't fit it)
    if let (Some(r), true) = (&r, out.is_object()) {
        let busiest = r.busiest(champ).map(|c| r.value(c));
        for k in ["skills", "seq", "spells"] {
            let has = |c: &Value| {
                c[k].as_array().is_some_and(|a| !a.is_empty())
                    || c[k].as_str().is_some_and(|x| !x.is_empty())
            };
            if has(&out[k]) {
                continue;
            }
            let elsewhere = if k == "spells" && role == "aram" {
                None
            } else {
                busiest.as_ref()
            };
            if let Some(c) = [Some(&here), elsewhere]
                .into_iter()
                .flatten()
                .find(|c| has(c))
            {
                out[k] = c[k].clone();
            }
        }
    }
    // the trinket is bought by everyone on leaving the base: a start with and one without it is the
    // same start
    if let Some(s) = out.get_mut("start") {
        *s = without_trinkets(s);
    }
    if let Some(s) = out.get_mut("matchup").and_then(|m| m.get_mut("start")) {
        *s = without_trinkets(s);
    }
    out
}

/// Stealth Ward, Farsight Alteration, Oracle Lens.
const TRINKETS: [i64; 3] = [3340, 3363, 3364];

/// The starts [[ids], n, w] with the trinkets left out, the same ones then summed up, most played
/// first.
fn without_trinkets(list: &Value) -> Value {
    let mut out: Vec<(Vec<i64>, u64, u64)> = vec![];
    for s in list.as_array().into_iter().flatten() {
        let mut ids: Vec<i64> = s[0]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_i64)
            .filter(|id| !TRINKETS.contains(id))
            .collect();
        if ids.is_empty() {
            continue;
        }
        ids.sort_unstable();
        let (n, w) = (s[1].as_u64().unwrap_or(0), s[2].as_u64().unwrap_or(0));
        match out.iter_mut().find(|x| x.0 == ids) {
            Some(x) => {
                x.1 += n;
                x.2 += w;
            }
            None => out.push((ids, n, w)),
        }
    }
    out.sort_by_key(|x| std::cmp::Reverse(x.1));
    json!(out
        .into_iter()
        .map(|(i, n, w)| json!([i, n, w]))
        .collect::<Vec<_>>())
}

fn local_of(data: &Path, champ: i64, role: &str) -> Value {
    let Ok(t) = std::fs::read_to_string(data.join("builds.json")) else {
        return Value::Null;
    };
    let Ok(v) = serde_json::from_str::<Value>(&t) else {
        return Value::Null;
    };
    let cell = &v["champs"][champ.to_string()][role];
    let mut out = if cell.is_null() {
        json!({ "n": 0 })
    } else {
        cell.clone()
    };
    for k in ["at", "days"] {
        out[k] = v[k].clone();
    }
    // (the table's "items" says whether items were counted; the cell's "items" is the list)
    out["hasItems"] = v["items"].clone();
    out["min"] = json!(MIN_GAMES);
    out["source"] = json!("local");
    out
}

/// The win rate pulled towards 50 % while there are few games (5 games count like 5 more at 50 %) –
/// the order of the item set's blocks, like the window's.
pub fn rate(n: u32, w: u32) -> f64 {
    (f64::from(w) + 2.5) / (f64::from(n) + 5.0)
}

/// The rune page to import by itself (Settings → In game): the most played whole page of the builds
/// (`of`) – (primary style, six or nine runes, secondary style).
pub fn best_page(b: &Value) -> Option<(i64, Vec<i64>, i64)> {
    let p = b["pages"].as_array()?.first()?;
    let rp: Vec<i64> = p[1].as_array()?.iter().filter_map(Value::as_i64).collect();
    let (ps, sub) = (p[0].as_i64()?, p[2].as_i64()?);
    (ps > 0 && sub > 0 && (rp.len() == 6 || rp.len() == 9)).then_some((ps, rp, sub))
}

/// The summoner spells to set by themselves: like the window's first choice – among the pairs
/// played in at least 5 % of the games, the best win rate (pulled towards 50 % while there are few).
pub fn best_spells(b: &Value) -> Option<[i64; 2]> {
    let n = b["n"].as_f64().unwrap_or(0.0);
    let floor = (n * 0.05).max(1.0);
    b["spells"]
        .as_array()?
        .iter()
        .filter_map(|s| {
            let ids = s[0].as_array()?;
            let (a, c) = (ids.first()?.as_i64()?, ids.get(1)?.as_i64()?);
            let (g, w) = (s[1].as_f64()?, s[2].as_f64().unwrap_or(0.0));
            (g >= floor && a > 0 && c > 0).then_some(([a, c], (w + 2.5) / (g + 5.0), g))
        })
        .max_by(|x, y| x.1.total_cmp(&y.1).then(x.2.total_cmp(&y.2)))
        .map(|x| x.0)
}

/// The pair on the keys D and F: a spell the player has already keeps its key (Flash stays where it
/// was), the other one takes the other key.
pub fn spell_slots(pair: [i64; 2], cur: [i64; 2]) -> [i64; 2] {
    let [a, b] = pair;
    if cur[0] == b || cur[1] == a {
        [b, a]
    } else {
        [a, b]
    }
}

/// The position's name in a rune page's name ("Darius Top", "Jinx ADC", "Lux ARAM").
pub fn role_label(role: &str) -> &'static str {
    match role {
        "top" => "Top",
        "jungle" => "Jungle",
        "mid" => "Mid",
        "bot" => "ADC",
        "support" => "Support",
        "aram" => "ARAM",
        _ => "",
    }
}

/// The position a champion is played on most in the table (blind pick: Riot names none).
pub fn main_role(data: &Path, champ: i64) -> Option<String> {
    // (this cloned the whole parsed file each time: half a gigabyte for a moment)
    if let Some(c) = remote(data).and_then(|r| r.busiest(champ).map(|c| c.role.clone())) {
        return Some(c);
    }
    let v: Value =
        serde_json::from_str(&std::fs::read_to_string(data.join("builds.json")).ok()?).ok()?;
    v["champs"][champ.to_string()]
        .as_object()?
        .iter()
        .filter(|(r, _)| r.as_str() != "aram")
        .max_by_key(|(_, c)| c["n"].as_u64().unwrap_or(0))
        .map(|(r, _)| r.clone())
}

// ---------- a rune page into League ----------

/// The stat shards when the client's own page has none to keep: adaptive force twice, health.
const SHARDS: [i64; 3] = [5008, 5008, 5011];
/// Rift Switch's own pages start with this (one of them is reused, never another page touched while
/// there is room).
pub const PAGE_PREFIX: &str = "RS: ";

/// The page League gets: the six runes, then the stat shards of the page selected now (the stored
/// games have none) – the defaults when it has none.
pub fn page_body(name: &str, ps: i64, rp: &[i64], sub: i64, current: &Value) -> Value {
    let cur: Vec<i64> = current["selectedPerkIds"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_i64)
        .collect();
    // shards picked in the window (nine ids) win, else the ones of the page selected now
    let picked = rp.len() == 9 && rp[6..].iter().all(|x| (5000..6000).contains(x));
    let shards: Vec<i64> = if picked {
        rp[6..].to_vec()
    } else if cur.len() == 9 && cur[6..].iter().all(|x| (5000..6000).contains(x)) {
        cur[6..].to_vec()
    } else {
        SHARDS.to_vec()
    };
    let mut ids: Vec<i64> = rp[..6.min(rp.len())].to_vec();
    ids.extend(shards);
    // (a name that already has the prefix doesn't get it twice)
    let bare = name.strip_prefix(PAGE_PREFIX).unwrap_or(name);
    let name: String = format!("{PAGE_PREFIX}{bare}").chars().take(25).collect();
    json!({ "name": name, "primaryStyleId": ps, "subStyleId": sub, "selectedPerkIds": ids, "current": true })
}

/// The page that gives way when League has no room for another: the one selected now, when it may be
/// changed (Riot's presets may not), else the one left alone the longest. From then on it is Rift
/// Switch's own page, so no second one ever goes.
fn gives_way<'a>(pages: &'a Value, current: &Value) -> Option<&'a Value> {
    let mut may: Vec<&Value> = pages
        .as_array()?
        .iter()
        .filter(|p| p["isEditable"] == true && p["id"].is_i64())
        .collect();
    may.sort_by_key(|p| {
        (
            p["id"] != current["id"],
            p["lastModified"].as_i64().unwrap_or(0),
        )
    });
    may.first().copied()
}

/// Puts a rune page into League: Rift Switch's own page is reused, else a new one. With no room left
/// (a new account has two or three pages) another page is overwritten and named in the answer – also
/// when it goes by itself in champ select (user, 2026-12-12). Not during a game. {ok, why?, replaced?}
pub async fn import_page(name: &str, ps: i64, rp: &[i64], sub: i64) -> Value {
    let fail = |why: &str| json!({ "ok": false, "why": why });
    if !(rp.len() == 6 || rp.len() == 9) || rp.iter().any(|x| *x <= 0) || ps <= 0 || sub <= 0 {
        return fail("incomplete");
    }
    if crate::game_on() {
        return fail("inGame");
    }
    let Some(pages) = crate::riot::get("/lol-perks/v1/pages")
        .await
        .filter(Value::is_array)
    else {
        return fail("noClient");
    };
    let current = crate::riot::get("/lol-perks/v1/currentpage")
        .await
        .unwrap_or(Value::Null);
    let body = page_body(name, ps, rp, sub, &current);
    let put = |id: i64| {
        let mut b = body.clone();
        b["id"] = json!(id);
        async move {
            crate::riot::lcu_json(&format!("/lol-perks/v1/pages/{id}"), "PUT", &b)
                .await
                .is_some()
                && crate::riot::lcu_json("/lol-perks/v1/currentpage", "PUT", &json!(id))
                    .await
                    .is_some()
        }
    };
    let own = pages.as_array().into_iter().flatten().find(|p| {
        p["isEditable"] == true
            && p["name"]
                .as_str()
                .is_some_and(|n| n.starts_with(PAGE_PREFIX))
    });
    if let Some(id) = own.and_then(|p| p["id"].as_i64()) {
        return json!({ "ok": put(id).await });
    }
    match crate::riot::lcu_json_try("/lol-perks/v1/pages", "POST", &body).await {
        Ok(_) => return json!({ "ok": true }),
        // no answer (a busy client) says nothing about room: no page of the player's goes for that
        Err(false) => return json!({ "ok": false }),
        Err(true) => {}
    }
    // refused although there is room: something else is wrong
    let inv = crate::riot::get("/lol-perks/v1/inventory").await;
    if inv.is_some_and(|i| i["canAddCustomPage"] == true) {
        return json!({ "ok": false });
    }
    match gives_way(&pages, &current) {
        Some(p) => match p["id"].as_i64() {
            Some(id) => json!({ "ok": put(id).await, "replaced": p["name"] }),
            None => fail("full"),
        },
        None => fail("full"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_room_the_selected_page_gives_way() {
        let page = |id: i64, edit: bool, at: i64| json!({ "id": id, "name": format!("P{id}"), "isEditable": edit, "lastModified": at });
        let pages = json!([page(1, true, 300), page(2, true, 100), page(50, false, 0)]);
        let name = |cur: Value| gives_way(&pages, &cur).map(|p| p["name"].clone());
        assert_eq!(name(json!({ "id": 1 })), Some(json!("P1")));
        // one of Riot's presets is selected, or nothing known: the one left alone the longest
        assert_eq!(name(json!({ "id": 50 })), Some(json!("P2")));
        assert_eq!(name(Value::Null), Some(json!("P2")));
        // only presets: none
        assert!(gives_way(&json!([page(50, false, 0)]), &json!({ "id": 50 })).is_none());
    }

    #[test]
    fn a_picked_build_style_takes_the_cell() {
        let cell = json!({ "n": 50, "w": 25, "items": [[1, 50, 25]], "seq": "QWE", "styles": {
            "ap": { "n": 20, "w": 12, "items": [[3089, 20, 12]], "seq": "" },
            "bruiser": { "n": 30, "w": 13, "items": [[3071, 30, 13]] } } });
        // nothing picked: the whole position, the styles listed most played first
        let all = with_style(cell.clone(), None);
        assert_eq!(all["n"], 50);
        assert_eq!(all["styles"], json!([["bruiser", 30, 13], ["ap", 20, 12]]));
        assert!(all["style"].is_null());
        let ap = with_style(cell.clone(), Some("ap"));
        assert_eq!(
            (ap["n"].clone(), ap["style"].clone()),
            (json!(20), json!("ap"))
        );
        assert_eq!(ap["items"], json!([[3089, 20, 12]]));
        // a style gone from the counts: the whole position
        assert_eq!(with_style(cell, Some("tank"))["n"], 50);
        // no styles: as it was
        assert_eq!(with_style(json!({ "n": 3 }), Some("ap")), json!({ "n": 3 }));
    }

    #[test]
    fn a_start_with_the_trinket_is_the_same_start() {
        let l = json!([
            [[1054, 2003, 3340], 65, 32],
            [[1054, 2003], 56, 28],
            [[1056, 2003, 3340], 38, 25],
            [[3340], 4, 2]
        ]);
        assert_eq!(
            without_trinkets(&l),
            json!([[[1054, 2003], 121, 60], [[1056, 2003], 38, 25]])
        );
    }

    #[test]
    fn every_champions_win_rate_in_a_mode() {
        let r = Remote::parse(&json!({ "v": 1, "source": "riot-api", "at": 5, "champs": { "33": { "aram": { "n": 69, "w": 38 }, "top": { "n": 9, "w": 4 } },
            "86": { "top": { "n": 3, "w": 1 } }, "1": { "aram": { "n": 0, "w": 0 } } } }).to_string()).unwrap();
        assert_eq!(
            rates_of(&r, "aram"),
            json!({ "rates": { "33": [69, 38] }, "at": 5 })
        );
        assert_eq!(rates_of(&r, "mayhem")["rates"], json!({}));
    }

    #[test]
    fn the_page_and_spells_put_on_by_themselves() {
        let b = json!({ "n": 40, "pages": [[8000, [8010, 9111, 9104, 8299, 8473, 8242, 5008, 5008, 5011], 8400, 30, 16]],
            "spells": [[[4, 14], 30, 15], [[4, 12], 8, 6], [[3, 4], 1, 1]] });
        let (ps, rp, sub) = best_page(&b).unwrap();
        assert_eq!((ps, rp.len(), sub), (8000, 9, 8400));
        // Teleport wins on its rate; the pair with one game is under 5 %
        assert_eq!(best_spells(&b), Some([4, 12]));
        assert_eq!(best_page(&json!({ "pages": [] })), None);
        assert_eq!(best_spells(&json!({ "n": 0 })), None);
        // Flash stays on F when it was there
        assert_eq!(spell_slots([4, 12], [14, 4]), [12, 4]);
        assert_eq!(spell_slots([4, 12], [4, 14]), [4, 12]);
        assert_eq!(spell_slots([4, 12], [6, 7]), [4, 12]);
    }

    #[test]
    fn the_page_keeps_the_shards_of_the_page_selected_now() {
        let rp = [8010, 9111, 9104, 8299, 8473, 8242];
        let cur = json!({ "selectedPerkIds": [1, 2, 3, 4, 5, 6, 5005, 5010, 5013] });
        let b = page_body("Darius Conqueror long name", 8000, &rp, 8400, &cur);
        assert_eq!(
            b["selectedPerkIds"],
            json!([8010, 9111, 9104, 8299, 8473, 8242, 5005, 5010, 5013])
        );
        assert_eq!(b["name"], "RS: Darius Conqueror long");
        // a name with the prefix already: not "RS: RS: …"
        assert_eq!(
            page_body("RS: Darius Top", 8000, &rp, 8400, &cur)["name"],
            "RS: Darius Top"
        );
        assert_eq!(
            (b["primaryStyleId"].clone(), b["subStyleId"].clone()),
            (json!(8000), json!(8400))
        );
        // none to keep: the defaults
        let b = page_body("x", 8000, &rp, 8400, &Value::Null);
        assert_eq!(
            b["selectedPerkIds"].as_array().unwrap()[6..],
            [json!(5008), json!(5008), json!(5011)]
        );
        // shards picked in the window win over the page's
        let nine = [8010, 9111, 9104, 8299, 8473, 8242, 5007, 5001, 5001];
        let b = page_body("x", 8000, &nine, 8400, &cur);
        assert_eq!(
            b["selectedPerkIds"].as_array().unwrap()[6..],
            [json!(5007), json!(5001), json!(5001)]
        );
        assert!(rate(0, 0) == 0.5 && rate(10, 10) > rate(2, 2));
    }

    #[test]
    fn pages_keystones_boots_and_finished_items_per_champion_and_position() {
        let now = 1_800_000_000_000;
        let kinds: HashMap<i64, char> = [(3047, 'b'), (3111, 'b'), (3078, 'l'), (3053, 'l')].into();
        let mut a = Acc::new(now, kinds);
        let page = |ps, k| Runes {
            keystone: k,
            sub: 8400,
            ps,
            rp: vec![k, 8009, 9104, 8299, 8473, 8242],
        };
        // Darius top: two Conqueror games (one won), one Grasp game (won), one without a whole page
        a.add(
            now - 1000,
            122,
            0,
            "16.23",
            true,
            &page(8000, 8010),
            &[3047, 3078, 3078, 2003],
        );
        a.add(
            now - 2000,
            122,
            0,
            "16.23",
            false,
            &page(8000, 8010),
            &[3111, 3053],
        );
        a.add(
            now - 3000,
            122,
            0,
            "16.22",
            true,
            &page(8400, 8437),
            &[3047],
        );
        a.add(
            now - 4000,
            122,
            0,
            "16.22",
            false,
            &Runes {
                keystone: 8010,
                sub: 8400,
                ..Default::default()
            },
            &[],
        );
        // too old, and another position
        a.add(
            now - (DAYS + 1) * DAY_MS,
            122,
            0,
            "16.10",
            true,
            &page(8000, 8010),
            &[3047],
        );
        a.add(now - 1000, 122, 2, "16.23", true, &page(8000, 8010), &[]);
        // summoner spells: either order is the same pair; a game left out counts none
        a.spells(122, 2, &[14, 4], true);
        assert!(!a.add(
            now - (DAYS + 1) * DAY_MS,
            9,
            2,
            "",
            true,
            &page(8000, 8010),
            &[]
        ));
        a.spells(9, 2, &[4, 14], true);
        // ARAM: a column of its own, never the main position
        a.add(
            now - 1000,
            122,
            ARAM,
            "16.23",
            true,
            &page(8000, 8010),
            &[3047],
        );
        a.add(
            now - 1500,
            122,
            ARAM,
            "16.23",
            true,
            &page(8000, 8010),
            &[3047],
        );
        let v = a.finish(now);
        assert_eq!(v["champs"]["122"]["aram"]["n"], 2);
        assert_eq!(v["champs"]["122"]["aram"]["boots"], json!([[3047, 2, 2]]));
        let top = &v["champs"]["122"]["top"];
        assert_eq!((top["n"].clone(), top["w"].clone()), (json!(4), json!(2)));
        assert_eq!(top["patches"], json!({ "16.22": 2, "16.23": 2 }));
        // keystone + secondary style in every game; whole pages only where stored
        assert_eq!(top["ks"], json!([[8010, 8400, 3, 1], [8437, 8400, 1, 1]]));
        assert_eq!(
            top["pages"][0],
            json!([8000, [8010, 8009, 9104, 8299, 8473, 8242], 8400, 2, 1])
        );
        assert_eq!(top["pages"].as_array().unwrap().len(), 2);
        // the inventory at the end: boots and finished items apart, each item once per game
        assert_eq!(top["boots"], json!([[3047, 2, 2], [3111, 1, 0]]));
        assert_eq!(top["items"], json!([[3078, 1, 1], [3053, 1, 0]]));
        assert_eq!(v["champs"]["122"]["mid"]["n"], 1);
        assert_eq!(
            v["champs"]["122"]["mid"]["spells"],
            json!([[[4, 14], 1, 1]])
        );
        assert!(v["champs"]["9"].is_null());
        assert_eq!(v["n"], 7);
        assert_eq!(v["items"], true);
        // no item kinds (no cached assets yet): no items, the runes still
        let mut b = Acc::new(now, HashMap::new());
        b.add(now, 1, 0, "", true, &page(8000, 8010), &[3047]);
        let v = b.finish(now);
        assert_eq!(v["items"], false);
        // read back for one champion: the item list stays the list, the table's flag is "hasItems"
        let dir = std::env::temp_dir().join(format!("rs-builds-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut c = Acc::new(now, [(3078, 'l')].into());
        c.add(now, 122, 0, "16.23", true, &page(8000, 8010), &[3078]);
        std::fs::write(dir.join("builds.json"), c.finish(now).to_string()).unwrap();
        let o = of(&dir, 122, "top");
        assert_eq!(o["items"], json!([[3078, 1, 1]]));
        assert_eq!(o["hasItems"], true);
        assert_eq!(o["source"], "local");
        // the official API's file: used where it has enough games, the own games elsewhere
        let remote = json!({ "v": 1, "source": "riot-api", "at": 5, "patches": ["16.23"], "champs": {
            "122": { "top": { "n": 400, "w": 210, "start": [[[1055, 2003], 300, 160]] } },
            "86": { "top": { "n": 3, "w": 2 }, "mid": { "n": 9, "w": 5, "skills": [["QWEQ", 9, 5]], "seq": "QWEQQRQ", "spells": [[[4, 12], 9, 5]] } } } });
        std::fs::write(dir.join(REMOTE_FILE), remote.to_string()).unwrap();
        let o = of(&dir, 122, "top");
        assert_eq!(
            (o["source"].clone(), o["n"].clone()),
            (json!("riot"), json!(400))
        );
        assert_eq!(o["start"][0][0], json!([1055, 2003]));
        // few official games but more than the own (none): those
        assert_eq!(of(&dir, 86, "top")["source"], "riot");
        // the own games where they are more – the skill order from the champion's busiest position
        let mut c = Acc::new(now, [(3078, 'l')].into());
        for _ in 0..5 {
            c.add(now, 86, 0, "16.23", true, &page(8000, 8010), &[3078]);
        }
        std::fs::write(dir.join("builds.json"), c.finish(now).to_string()).unwrap();
        let o = of(&dir, 86, "top");
        assert_eq!(o["source"], "local");
        assert_eq!(o["skills"], json!([["QWEQ", 9, 5]]));
        assert_eq!(o["spells"], json!([[[4, 12], 9, 5]]));
        // ARAM: the skill order from there too, but no Rift spells (Teleport, Smite)
        let o = of(&dir, 86, "aram");
        assert_eq!(o["skills"], json!([["QWEQ", 9, 5]]));
        // the order 1-18 the same way
        assert_eq!(o["seq"], "QWEQQRQ");
        assert!(o["spells"].is_null());
        assert!(Remote::parse(&json!({ "v": 1, "champs": {} }).to_string()).is_none());
        assert!(Remote::parse(&json!({ "v": 1, "source": "riot-api" }).to_string()).is_none());
        assert!(Remote::parse("not json").is_none());
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(v["champs"]["1"]["top"]["boots"], json!([]));
        assert_eq!(v["champs"]["1"]["top"]["patches"], json!({}));
    }

    #[test]
    fn the_matchup_comes_beside_the_overall_values() {
        let cell = json!({ "n": 300, "w": 150, "rk": [[8437, 8400, 200, 100, {}]], "spells": [[[4, 12], 300, 150]],
            "items": [[3071, 100, 50]], "pages": [[8400, [8437], 8200, 50, 25]], "ks": [[8437, 8200, 200, 100]],
            "styles": { "ap": { "n": 60, "w": 30, "rk": [[8010, 8000, 60, 30, {}]] }, "tank": { "n": 100, "w": 50 } } });
        let mu = json!({ "122": { "n": 12, "w": 7, "rk": [[8010, 8000, 12, 7, {}]], "spells": [[[4, 14], 12, 7]],
            "items": [], "boots": [], "start": [], "order": [], "st": { "tank": { "n": 5, "w": 3, "rk": [], "spells": [] } } } });
        let out = with_matchup(with_style(cell.clone(), None), &mu, 122, None);
        assert_eq!(out["muN"], json!(12));
        assert_eq!(out["overall"], json!([300, 150]));
        assert_eq!(out["matchup"]["rk"][0][0], json!(8010));
        assert_eq!(out["matchup"]["spells"][0][0], json!([4, 14]));
        // the overall values stay beside it
        assert_eq!(out["rk"][0][0], json!(8437));
        // the styles: games in this matchup each (none for AP: greyed out)
        assert_eq!(out["muStyles"]["ap"], json!(0));
        assert_eq!(out["muStyles"]["tank"], json!(5));
        assert_eq!(out["muStyles"][""], json!(12));
        // a picked style: its matchup games
        let t = with_matchup(
            with_style(cell.clone(), Some("tank")),
            &mu,
            122,
            Some("tank"),
        );
        assert_eq!(t["muN"], json!(5));
        // no game against this enemy: the position's values stay, muN 0
        let none = with_matchup(with_style(cell, None), &mu, 24, None);
        assert_eq!(none["muN"], json!(0));
        assert!(none["matchup"].is_null());
    }
}

#[cfg(test)]
mod memory_probe {
    /// What the official counts cost in memory once parsed (RS_DATA=<data folder>): the process's
    /// private bytes before and after
    #[test]
    #[ignore]
    fn riot_builds_in_memory() {
        let Some(d) = std::env::var_os("RS_DATA") else {
            return;
        };
        let private = || {
            let o = std::process::Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-Command",
                    &format!(
                        "(Get-Process -Id {}).PrivateMemorySize64",
                        std::process::id()
                    ),
                ])
                .output()
                .unwrap();
            String::from_utf8_lossy(&o.stdout)
                .trim()
                .parse::<f64>()
                .unwrap()
                / 1048576.0
        };
        let before = private();
        let t = std::fs::read_to_string(std::path::Path::new(&d).join(super::REMOTE_FILE)).unwrap();
        let read = private();
        let v: serde_json::Value = serde_json::from_str(&t).unwrap();
        let parsed = private();
        drop(v);
        let r = super::Remote::parse(&t).unwrap();
        drop(t);
        let kept = private();
        println!("before {before:.0} MB, text {read:.0}, parsed whole {parsed:.0}, the index kept {kept:.0} ({} champs)", r.champs.len());
    }
}
