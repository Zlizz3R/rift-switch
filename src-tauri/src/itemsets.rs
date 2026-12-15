//! Item sets for every account: League keeps the item sets per account (on Riot's side) – a set
//! made on one account is missing on all others. Rift Switch keeps a shared list of sets, taken
//! from the account League is signed in with, and puts it onto every account when it signs in –
//! and right away onto the account League is open on whenever the list changes or the page is
//! opened ("every account gets them" on; a click otherwise): a set with the same id is replaced,
//! the account's own sets stay.
//!
//! Nothing is lost on the way: an account's own sets before the first write are kept (its
//! "original") and come back with one click. A set taken out of the shared list goes off the
//! accounts that got it from Rift Switch – never off the account it was made on.
//!
//! Only the signed-in account can be read or written (`/lol-item-sets/v1/item-sets/{summonerId}/sets`,
//! GET and PUT of the whole list), never during a game. Everything lives in `item-sets.json`.
//!
//! The stats item set (builds.rs: the official counts in buying order, else the boots and finished
//! items of the stored games): ONE set ("RS_STATS"), overwritten with every champion, so the list
//! never fills up – sets of older versions (one per champion, "RS_STATS_<id>") go when it is put. By
//! a click, or by itself in champion select once the own champion is picked (an option, off at
//! first). It only goes onto the signed-in account, never into the shared list.

use super::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// No more shared sets than this.
const MAX_SETS: usize = 60;

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub(crate) struct Store {
    /// the shared sets, the client's own objects (uid "LOL_…")
    sets: Vec<Value>,
    /// where each one was taken from and when: uid → (account, ms)
    from: HashMap<String, (String, i64)>,
    /// every account gets them when it signs in
    all: bool,
    /// accounts that keep their own sets only
    off: HashSet<String>,
    /// the uids Rift Switch put onto each account – only those are ever taken off again
    put: HashMap<String, Vec<String>>,
    /// uids taken out of the shared list: off the accounts that got them from here
    gone: Vec<String>,
    /// each account's own sets before Rift Switch wrote the first time
    original: HashMap<String, Value>,
    /// in champion select: the item set from the stored games for the own champion, by itself
    #[serde(rename = "statsAuto")]
    stats_auto: bool,
}

fn uid(v: &Value) -> &str {
    v["uid"].as_str().unwrap_or("")
}

/// The account's list with the shared sets on it: the same uid replaced, new ones added at the end,
/// the ones taken out of the shared list gone (only where Rift Switch put them). Returns the new
/// list, whether it differs, and the uids Rift Switch has put there from now on.
pub(crate) fn merge(
    own: &[Value],
    shared: &[Value],
    gone: &[String],
    put_before: &[String],
) -> (Vec<Value>, bool, Vec<String>) {
    let was_put = |u: &str| put_before.iter().any(|p| p == u);
    let mut out: Vec<Value> = own
        .iter()
        .filter(|s| !(gone.iter().any(|g| g == uid(s)) && was_put(uid(s))))
        .cloned()
        .collect();
    let mut put: Vec<String> = put_before
        .iter()
        .filter(|u| !gone.contains(u))
        .cloned()
        .collect();
    for s in shared.iter().filter(|s| !uid(s).is_empty()) {
        let u = uid(s).to_string();
        // a set the account had of its own (it was made here) stays its own
        let own_one = own.iter().any(|o| uid(o) == u) && !was_put(&u);
        match out.iter_mut().find(|o| uid(o) == u) {
            Some(o) => *o = s.clone(),
            None => out.push(s.clone()),
        }
        if !own_one && !put.contains(&u) {
            put.push(u);
        }
    }
    let changed = out.as_slice() != own;
    (out, changed, put)
}

impl Store {
    /// Takes these sets into the shared list (the same uid replaced); returns how many.
    fn take(&mut self, from: &str, list: &[Value], now: i64) -> usize {
        let mut n = 0;
        for s in list.iter().filter(|s| !uid(s).is_empty()) {
            let u = uid(s).to_string();
            if let Some(o) = self.sets.iter_mut().find(|o| uid(o) == u) {
                *o = s.clone();
            } else if self.sets.len() < MAX_SETS {
                self.sets.push(s.clone());
            } else {
                continue;
            }
            self.gone.retain(|g| g != &u);
            self.from.insert(u, (from.to_string(), now));
            n += 1;
        }
        n
    }
    fn drop_set(&mut self, u: &str) -> bool {
        let had = self.sets.len();
        self.sets.retain(|s| uid(s) != u);
        self.from.remove(u);
        if self.sets.len() == had {
            return false;
        }
        if !self.gone.iter().any(|g| g == u) {
            self.gone.push(u.to_string());
        }
        true
    }
    fn gets(&self, id: &str) -> bool {
        self.all && !self.off.contains(id)
    }
}

static STORE: Mutex<Option<Store>> = Mutex::new(None);

fn file() -> PathBuf {
    data().join("item-sets.json")
}
fn with_store<R>(f: impl FnOnce(&mut Store) -> R) -> R {
    let mut g = STORE.lock().unwrap_or_else(|e| e.into_inner());
    let s = g.get_or_insert_with(|| {
        store::read_kept(&file())
            .unwrap_or_else(|e| {
                log_error("item-sets", &e);
                None
            })
            .unwrap_or_default()
    });
    f(s)
}
fn persist() {
    let text = with_store(|s| serde_json::to_vec(s).unwrap_or_default());
    if let Err(e) = store::write_atomic(&file(), &text) {
        log_error("item-sets", &e.to_string());
    }
}

// ---------- League ----------

/// The account League is signed in with (puuid, summonerId), if its sets can be read and written now.
async fn ready_account() -> Result<(String, String), &'static str> {
    if game_on() {
        return Err("inGame");
    }
    let Some(me) = riot::get("/lol-summoner/v1/current-summoner").await else {
        return Err("noClient");
    };
    let id = me["puuid"].as_str().unwrap_or("").to_string();
    let sid = me["summonerId"].as_u64().unwrap_or(0);
    if id.is_empty() || sid == 0 {
        return Err("noClient");
    }
    Ok((id, sid.to_string()))
}
fn path(sid: &str) -> String {
    format!("/lol-item-sets/v1/item-sets/{sid}/sets")
}
/// The whole answer ({accountId, itemSets, timestamp}) – written back as a whole.
async fn read_now(sid: &str) -> Option<Value> {
    riot::get(&path(sid))
        .await
        .filter(|v| v["itemSets"].is_array())
}
async fn write_now(sid: &str, mut whole: Value, list: Vec<Value>) -> bool {
    whole["itemSets"] = Value::Array(list);
    whole["timestamp"] = json!(now_ms());
    riot::lcu_json(&path(sid), "PUT", &whole).await.is_some()
}
fn list_of(whole: &Value) -> Vec<Value> {
    whole["itemSets"].as_array().cloned().unwrap_or_default()
}

/// Puts the shared sets onto the signed-in account (its original kept the first time). None:
/// nothing to change; Some(ok) otherwise.
async fn put_on(id: &str, sid: &str) -> Option<bool> {
    let whole = read_now(sid).await?;
    let own = list_of(&whole);
    let (list, changed, put, first) = with_store(|st| {
        let first = !st.original.contains_key(id);
        let before = st.put.get(id).cloned().unwrap_or_default();
        let (l, c, p) = merge(&own, &st.sets, &st.gone, &before);
        (l, c, p, first)
    });
    if !changed {
        return None;
    }
    if first {
        with_store(|st| {
            st.original
                .insert(id.to_string(), Value::Array(own.clone()))
        });
    }
    let ok = write_now(sid, whole, list).await;
    if ok {
        with_store(|st| st.put.insert(id.to_string(), put));
    }
    persist();
    Some(ok)
}

/// The shared sets onto the account League is open on, when it gets them ("every account gets
/// them" on, this one not left out) – no click on "Put on now". None: not now or nothing to change.
async fn auto_put() -> Option<bool> {
    let (id, sid) = ready_account().await.ok()?;
    if !with_store(|st| st.gets(&id)) {
        return None;
    }
    put_on(&id, &sid).await
}

/// An account just signed in: the shared sets go on when every account gets them (and this one
/// isn't left out). Waits up to three minutes for League.
pub(crate) async fn on_sign_in(id: String) {
    let put = with_store(|st| st.gets(&id) && (!st.sets.is_empty() || !st.gone.is_empty()));
    if !put && !collect_on() {
        return;
    }
    let mut sid = None;
    for _ in 0..90 {
        if with(|c| c.live.puuid.as_deref() != Some(id.as_str())) {
            return;
        }
        match ready_account().await {
            Ok((me, s)) if me == id => {
                sid = Some(s);
                break;
            }
            Ok(_) | Err("inGame") => return,
            Err(_) => sleep(2000).await,
        }
    }
    let Some(sid) = sid else {
        return;
    };
    // first the account's own new sets into the pool, then the pool onto it
    if collect_on() && collect(&id, &sid).await > 0 {
        emit("toast", json!({ "key": "is.collected" }));
        emit("is-changed", Value::Null);
    }
    if !put {
        return;
    }
    match put_on(&id, &sid).await {
        Some(true) => emit("toast", json!({ "key": "is.appliedLogin" })),
        Some(false) => emit("toast", json!({ "key": "is.failed", "err": true })),
        None => return,
    }
    emit("is-changed", Value::Null);
}

// ---------- item sets from the stored games ----------

/// The uid of the stats set: one set for every champion and map, the next champion overwrites it
const STATS_UID: &str = "RS_STATS";
/// Rift Switch's stats set, also the ones older versions made per champion ("RS_STATS_<id>")
/// Every set an account has that the pool hasn't seen goes into it at sign-in (setting "isCollect").
fn collect_on() -> bool {
    with(|c| c.st.set_bool("isCollect"))
}

/// The account's sets the pool doesn't have yet into it – not the stats sets, not the ones taken out
/// of the pool before (they stay out). How many.
async fn collect(id: &str, sid: &str) -> usize {
    let Some(whole) = read_now(sid).await else {
        return 0;
    };
    let new: Vec<Value> = with_store(|st| {
        let known: HashSet<&str> = st.sets.iter().map(uid).collect();
        list_of(&whole)
            .into_iter()
            .filter(|x| {
                !is_stats(uid(x)) && !known.contains(uid(x)) && !st.gone.iter().any(|g| g == uid(x))
            })
            .collect()
    });
    if new.is_empty() {
        return 0;
    }
    let n = with_store(|st| st.take(id, &new, now_ms()));
    persist();
    n
}

fn is_stats(u: &str) -> bool {
    u == STATS_UID || u.starts_with("RS_STATS_")
}

/// A champion's item set from its builds (builds.rs `of`): the boots (up to 4) and the finished items
/// (up to 8) of at least MIN_GAMES games, the best win rate first (pulled towards 50 % while there
/// are few games). None when there is nothing to put in.
pub(crate) fn stats_set(champ: i64, title: &str, b: &Value, de: bool, aram: bool) -> Option<Value> {
    // with Riot's official counts (builds.rs: the stats job) the set follows the buying order
    if let Some(blocks) = order_blocks(b, de) {
        return Some(stats_json(champ, title, aram, blocks));
    }
    let min = b["min"].as_u64().unwrap_or(u64::from(builds::MIN_GAMES)) as u32;
    let best = |k: &str, n: usize| -> Vec<Value> {
        let mut l: Vec<(i64, u32, u32)> = b[k]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| Some((x[0].as_i64()?, x[1].as_u64()? as u32, x[2].as_u64()? as u32)))
            .filter(|x| x.1 >= min)
            .collect();
        l.sort_by(|a, b| {
            builds::rate(b.1, b.2)
                .total_cmp(&builds::rate(a.1, a.2))
                .then(b.1.cmp(&a.1))
        });
        l.into_iter()
            .take(n)
            .map(|(id, _, _)| json!({ "id": id.to_string(), "count": 1 }))
            .collect()
    };
    let (boots, items) = (best("boots", 4), best("items", 8));
    if boots.is_empty() && items.is_empty() {
        return None;
    }
    let (tb, ti) = if de {
        (
            "Stiefel (Endinventar, nach Winrate)",
            "Fertige Items (Endinventar, nach Winrate)",
        )
    } else {
        (
            "Boots (end of game, by win rate)",
            "Finished items (end of game, by win rate)",
        )
    };
    let mut blocks = vec![];
    if !boots.is_empty() {
        blocks.push(json!({ "type": tb, "items": boots }));
    }
    if !items.is_empty() {
        blocks.push(json!({ "type": ti, "items": items }));
    }
    Some(stats_json(champ, title, aram, blocks))
}

/// Up to eight choices a block
const CHOICES: usize = 8;

/// The games and wins of every item of a stats set, block by block – from the counts it was made of:
/// a starting item's of every start it is in, the boots', the n-th item's, the finished items'.
pub(crate) fn numbers(set: &Value, b: &Value) -> crate::shopnums::Nums {
    let nw = |x: &Value| {
        (
            x[1].as_u64().unwrap_or(0) as u32,
            x[2].as_u64().unwrap_or(0) as u32,
        )
    };
    let find = |l: &Value, id: i64| {
        l.as_array()
            .into_iter()
            .flatten()
            .find(|x| x[0].as_i64() == Some(id))
            .map_or((0, 0), nw)
    };
    let mut out = vec![];
    for blk in set["blocks"].as_array().into_iter().flatten() {
        let name = blk["type"].as_str().unwrap_or("");
        let nth = name
            .chars()
            .filter(char::is_ascii_digit)
            .collect::<String>()
            .parse::<usize>()
            .ok();
        let mut row = vec![];
        for it in blk["items"].as_array().into_iter().flatten() {
            let id = it["id"].as_str().and_then(|s| s.parse().ok()).unwrap_or(0);
            let (n, w) = if name.starts_with("Start") {
                b["start"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|s| {
                        s[0].as_array()
                            .is_some_and(|l| l.iter().any(|x| x.as_i64() == Some(id)))
                    })
                    .map(nw)
                    .fold((0, 0), |a, x| (a.0 + x.0, a.1 + x.1))
            } else if name.starts_with("Stiefel") || name.starts_with("Boots") {
                find(&b["boots"], id)
            } else if name.starts_with("Fertige") || name.starts_with("Finished") {
                find(&b["items"], id)
            } else if let Some(k) = nth {
                find(&b["order"][k.saturating_sub(1)], id)
            } else {
                (0, 0)
            };
            row.push((id, n, w));
        }
        out.push(row);
    }
    out
}

/// The blocks in buying order from the official counts: the starting items (every item of the
/// starts played, two potions = count 2), the first item, the first boots, the second item and on to
/// the fifth (sixth for marksmen) – each block most played first. None without an item order.
fn order_blocks(b: &Value, de: bool) -> Option<Vec<Value>> {
    let order = b["order"].as_array().filter(|o| !o.is_empty())?;
    let one = |id: i64| json!({ "id": id.to_string(), "count": 1 });
    let pick = |l: &Value| -> Vec<Value> {
        l.as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| x[0].as_i64())
            .take(CHOICES)
            .map(one)
            .collect()
    };
    let mut blocks = vec![];
    let mut start: Vec<Value> = vec![];
    for s in b["start"].as_array().into_iter().flatten() {
        let mut here: Vec<(String, i64)> = vec![];
        for id in s[0]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_i64)
        {
            let id = id.to_string();
            match here.iter_mut().find(|x| x.0 == id) {
                Some(x) => x.1 += 1,
                None => here.push((id, 1)),
            }
        }
        for (id, n) in here {
            if let Some(x) = start.iter_mut().find(|x| x["id"] == id.as_str()) {
                x["count"] = json!(x["count"].as_i64().unwrap_or(1).max(n));
            } else if start.len() < CHOICES {
                start.push(json!({ "id": id, "count": n }));
            }
        }
    }
    if !start.is_empty() {
        blocks.push(
            json!({ "type": if de { "Startitems" } else { "Starting items" }, "items": start }),
        );
    }
    let boots = pick(&b["boots"]);
    for (i, l) in order.iter().enumerate() {
        let items = pick(l);
        if !items.is_empty() {
            let n = i + 1;
            let name = if de {
                format!("{n}. Item")
            } else {
                format!("Item {n}")
            };
            blocks.push(json!({ "type": name, "items": items }));
        }
        if i == 0 && !boots.is_empty() {
            blocks.push(
                json!({ "type": if de { "Stiefel" } else { "Boots" }, "items": boots.clone() }),
            );
        }
    }
    Some(blocks)
}

fn stats_json(champ: i64, title: &str, aram: bool, blocks: Vec<Value>) -> Value {
    json!({ "uid": STATS_UID, "title": title, "associatedChampions": [champ], "associatedMaps": [if aram { 12 } else { 11 }],
        "blocks": blocks, "map": "any", "mode": "any", "preferredItemSlots": [], "sortrank": 0, "startedFrom": "blank", "type": "custom" })
}

/// The set of a champion on a position onto the signed-in account: it replaces the stats set there
/// (any champion's), everything else stays. Err: why not.
async fn put_stats(champ: i64, role: &str) -> Result<(), &'static str> {
    let (_, sid) = ready_account().await?;
    let name = champ_name(champ).await;
    let de = with(|c| c.st.lang() == "de");
    let aram = role == "aram";
    let title: String = format!("Rift Switch{}: {name}", if aram { " ARAM" } else { "" })
        .chars()
        .take(30)
        .collect();
    let b = builds::of(data(), champ, role);
    let Some(set) = stats_set(champ, &title, &b, de, aram) else {
        return Err("noData");
    };
    // the shop's numbers (shopnums.rs) are this set's
    crate::shopnums::remember(numbers(&set, &b));
    let whole = read_now(&sid).await.ok_or("readFailed")?;
    let list = with_stats(list_of(&whole), set);
    if write_now(&sid, whole, list).await {
        Ok(())
    } else {
        Err("writeFailed")
    }
}

/// Puts summoner spells on in champ select: `pair` on the keys (Flash keeps its key; `exact`: the
/// first on D, the second on F), or None: the current two swapped. {ok} or {ok: false, why: "noChampSelect" | "failed"}.
async fn set_spells(pair: Option<[i64; 2]>, exact: bool) -> Value {
    let fail = |w: &str| json!({ "ok": false, "why": w });
    let Some(s) = riot::get("/lol-champ-select/v1/session").await else {
        return fail("noChampSelect");
    };
    let cell = s["localPlayerCellId"].as_i64();
    let Some(me) = s["myTeam"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|p| p["cellId"].as_i64() == cell)
    else {
        return fail("noChampSelect");
    };
    let cur = [
        me["spell1Id"].as_i64().unwrap_or(0),
        me["spell2Id"].as_i64().unwrap_or(0),
    ];
    let [d, f] = match pair {
        Some(p) if exact => p,
        Some(p) => builds::spell_slots(p, cur),
        None => [cur[1], cur[0]],
    };
    let r = riot::lcu_json(
        "/lol-champ-select/v1/session/my-selection",
        "PATCH",
        &json!({ "spell1Id": d, "spell2Id": f }),
    )
    .await;
    if r.is_some() {
        json!({ "ok": true })
    } else {
        fail("failed")
    }
}

/// The list with `set` in place of the stats set(s) there: where the first one was, else at the end.
fn with_stats(list: Vec<Value>, set: Value) -> Vec<Value> {
    let at = list.iter().position(|s| is_stats(uid(s)));
    let mut out: Vec<Value> = list.into_iter().filter(|s| !is_stats(uid(s))).collect();
    out.insert(at.unwrap_or(out.len()).min(out.len()), set);
    out
}

/// Stats sets made by themselves in champ select (the option in Live and in Settings → In game)?
/// The switch is a setting ("statsAuto"); older versions kept it with the sets – moved over once.
pub(crate) fn stats_auto() -> bool {
    if with_store(|st| std::mem::take(&mut st.stats_auto)) {
        with(|c| c.st.settings.insert("statsAuto".into(), json!(true)));
        persist();
        crate::save();
    }
    with(|c| c.st.set_bool("statsAuto"))
}
/// The switch set (Live's box or Settings): the old place forgotten, the window told.
pub(crate) fn set_stats_auto(on: bool) {
    with_store(|st| st.stats_auto = false);
    persist();
    with(|c| c.st.settings.insert("statsAuto".into(), json!(on)));
    crate::save();
    crate::push();
}

/// A champion's name from the game assets (its id when unknown).
async fn champ_name(champ: i64) -> String {
    live::champions(data())
        .await
        .as_array()
        .into_iter()
        .flatten()
        .find(|c| c["id"].as_i64() == Some(champ))
        .and_then(|c| c["name"].as_str().map(String::from))
        .unwrap_or_else(|| champ.to_string())
}

/// Riot's position in champion select -> the position of the builds ("" in blind pick).
fn cs_role(p: &str) -> &'static str {
    match p {
        "top" => "top",
        "jungle" => "jungle",
        "middle" => "mid",
        "bottom" => "bot",
        "utility" => "support",
        _ => "",
    }
}

/// Champion select began: with an option on (Settings → In game: item set, rune page, summoner
/// spells), the own champion's builds go on as soon as it is picked (and again for another pick) –
/// asked every 3 seconds while champion select lasts, 10 minutes at most.
pub(crate) async fn champ_select_watch() {
    let on = |k: &str| with(|c| c.st.set_bool(k));
    if !stats_auto() && !on("runesAuto") && !on("spellsAuto") {
        return;
    }
    // one watch at a time (a switch turned on in champion select starts one too)
    static RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if RUNNING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    struct Done;
    impl Drop for Done {
        fn drop(&mut self) {
            RUNNING.store(false, std::sync::atomic::Ordering::SeqCst);
        }
    }
    let _done = Done;
    let mut done = 0i64;
    for _ in 0..200 {
        if with(|c| c.live.phase.as_deref() != Some("ChampSelect")) {
            return;
        }
        if let Some(s) = riot::get("/lol-champ-select/v1/session").await {
            let cell = s["localPlayerCellId"].as_i64();
            let me = s["myTeam"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|p| p["cellId"].as_i64() == cell);
            if let Some(me) = me {
                let champ = me["championId"].as_i64().unwrap_or(0);
                if champ > 0 && champ != done {
                    // Summoner's Rift by position, ARAM its own; Arena and other modes: none
                    let (mode, no_runes) = crate::live::game_kind().await;
                    let role = match mode.as_deref() {
                        Some("aram") => "aram".to_string(),
                        Some("sr") | None => {
                            match cs_role(me["assignedPosition"].as_str().unwrap_or("")) {
                                "" => {
                                    builds::main_role(data(), champ).unwrap_or_else(|| "top".into())
                                }
                                r => r.to_string(),
                            }
                        }
                        Some(_) => return,
                    };
                    done = champ;
                    if stats_auto() && put_stats(champ, &role).await.is_ok() {
                        emit("toast", json!({ "key": "is.statsPut" }));
                    }
                    let b = builds::of(data(), champ, &role);
                    // ARAM: Mayhem has no rune pages
                    if on("runesAuto") && !no_runes {
                        if let Some((ps, rp, sub)) = builds::best_page(&b) {
                            let name = format!(
                                "{} {}",
                                champ_name(champ).await,
                                builds::role_label(&role)
                            );
                            let r = builds::import_page(name.trim(), ps, &rp, sub).await;
                            if r["ok"] == true {
                                // a page overwritten for it: which one
                                let t = match r["replaced"].as_str() {
                                    Some(n) => {
                                        json!({ "key": "bd.autoReplaced", "vars": { "name": n } })
                                    }
                                    None => json!({ "key": "bd.autoRunes" }),
                                };
                                emit("toast", t);
                            } else if r["why"] == "full" {
                                emit("toast", json!({ "key": "bd.autoFull", "err": true }));
                            }
                        }
                    }
                    if on("spellsAuto") {
                        if let Some(pair) = builds::best_spells(&b) {
                            let cur = [
                                me["spell1Id"].as_i64().unwrap_or(0),
                                me["spell2Id"].as_i64().unwrap_or(0),
                            ];
                            let [d, f] = builds::spell_slots(pair, cur);
                            if [d, f] != cur
                                && riot::lcu_json(
                                    "/lol-champ-select/v1/session/my-selection",
                                    "PATCH",
                                    &json!({ "spell1Id": d, "spell2Id": f }),
                                )
                                .await
                                .is_some()
                            {
                                emit("toast", json!({ "key": "bd.autoSpells" }));
                            }
                        }
                    }
                }
            }
        }
        sleep(3000).await;
    }
}

// ---------- what the window asks ----------

/// One shared set for the page: title, champions, maps, where it came from, whether the signed-in
/// account has it.
fn set_json(st: &Store, s: &Value, mine: &HashSet<String>) -> Value {
    let u = uid(s);
    let (from, at) = st.from.get(u).cloned().unwrap_or_default();
    json!({ "uid": u, "title": s["title"], "champs": s["associatedChampions"], "maps": s["associatedMaps"],
            "blocks": s["blocks"].as_array().map_or(0, Vec::len), "from": from, "at": at, "here": mine.contains(u) })
}

/// call('is', action, …): the Tools page's item sets.
pub(crate) async fn command(action: &str, args: &[Value]) -> Value {
    let s = |i: usize| {
        args.get(i)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let fail = |why: &str| json!({ "ok": false, "why": why });
    match action {
        // the shared sets, which of them the signed-in account has, its own sets not shared yet
        "get" => {
            // "every account gets them": what's missing goes on right away, no click needed
            if auto_put().await == Some(true) {
                emit("toast", json!({ "key": "is.appliedLogin" }));
            }
            let me = ready_account().await;
            let own = match &me {
                Ok((_, sid)) => read_now(sid).await.map(|w| list_of(&w)),
                Err(_) => None,
            };
            let mine: HashSet<String> = own.iter().flatten().map(|x| uid(x).to_string()).collect();
            let auto = stats_auto();
            with_store(|st| {
                let shared: HashSet<&str> = st.sets.iter().map(uid).collect();
                let extra: Vec<Value> = own
                    .iter()
                    .flatten()
                    // (its own set from the stored games stays with the account)
                    .filter(|x| !shared.contains(uid(x)) && !is_stats(uid(x)))
                    .map(|x| json!({ "uid": uid(x), "title": x["title"], "champs": x["associatedChampions"] }))
                    .collect();
                let id = me.as_ref().ok().map(|(id, _)| id.clone());
                json!({
                    "me": id, "why": me.as_ref().err(),
                    "sets": st.sets.iter().map(|x| set_json(st, x, &mine)).collect::<Vec<_>>(),
                    "own": own.as_ref().map(|_| extra),
                    "all": st.all, "off": st.off.iter().collect::<Vec<_>>(),
                    "original": id.as_ref().is_some_and(|i| st.original.contains_key(i)),
                    "statsAuto": auto,
                    "originals": st.original.keys().collect::<Vec<_>>(),
                })
            })
        }
        // the signed-in account's sets into the shared list: all of them, or the one uid given
        "take" => {
            let (id, sid) = match ready_account().await {
                Ok(x) => x,
                Err(w) => return fail(w),
            };
            let Some(whole) = read_now(&sid).await else {
                return fail("readFailed");
            };
            let one = s(0);
            let list: Vec<Value> = list_of(&whole)
                .into_iter()
                .filter(|x| (one.is_empty() || uid(x) == one) && !is_stats(uid(x)))
                .collect();
            let n = with_store(|st| st.take(&id, &list, now_ms()));
            persist();
            emit("is-changed", Value::Null);
            json!({ "ok": true, "n": n })
        }
        // out of the shared list (and off the accounts that got it from here, at their next sign-in)
        "drop" => {
            if with_store(|st| st.drop_set(&s(0))) {
                persist();
                // off the open account right away (where Rift Switch put it)
                auto_put().await;
            }
            json!({ "ok": true })
        }
        // the shared sets onto the signed-in account now
        "apply" => {
            let (id, sid) = match ready_account().await {
                Ok(x) => x,
                Err(w) => return fail(w),
            };
            match put_on(&id, &sid).await {
                Some(false) => fail("writeFailed"),
                Some(true) => json!({ "ok": true }),
                None => json!({ "ok": true, "same": true }),
            }
        }
        // the signed-in account's own sets back (as they were before the first write)
        "restore" => {
            let (id, sid) = match ready_account().await {
                Ok(x) => x,
                Err(w) => return fail(w),
            };
            let Some(orig) = with_store(|st| st.original.get(&id).cloned()) else {
                return fail("noOriginal");
            };
            let Some(whole) = read_now(&sid).await else {
                return fail("readFailed");
            };
            let list = orig.as_array().cloned().unwrap_or_default();
            if !write_now(&sid, whole, list).await {
                return fail("writeFailed");
            }
            // it keeps its own sets now: left out from here on
            with_store(|st| {
                st.put.remove(&id);
                st.off.insert(id.clone());
            });
            persist();
            json!({ "ok": true })
        }
        // the item set from the stored games of a champion on a position, onto the signed-in account
        "statsSet" => {
            match put_stats(args.first().and_then(Value::as_i64).unwrap_or(0), &s(1)).await {
                Ok(()) => json!({ "ok": true }),
                Err(w) => fail(w),
            }
        }
        // summoner spells in champ select: a pair from Builds (args [a, b] – a spell the player has
        // keeps its key; a third arg true: as given, the first on D), or no args: the two keys swapped
        "spells" => {
            let pair = match (
                args.first().and_then(Value::as_i64),
                args.get(1).and_then(Value::as_i64),
            ) {
                (Some(a), Some(b)) if a > 0 && b > 0 => Some([a, b]),
                _ => None,
            };
            set_spells(pair, args.get(2).and_then(Value::as_bool) == Some(true)).await
        }
        // that set by itself in champion select (on / off)
        "statsAuto" => {
            let on = args.first().and_then(Value::as_bool).unwrap_or(false);
            set_stats_auto(on);
            json!({ "ok": true })
        }
        // every account gets them at sign-in (on / off)
        "all" => {
            let on = args.first().and_then(Value::as_bool).unwrap_or(false);
            with_store(|st| st.all = on);
            persist();
            if on {
                auto_put().await;
            }
            json!({ "ok": true })
        }
        // one account left out (true) or not (false)
        "off" => {
            let id = s(0);
            let on = args.get(1).and_then(Value::as_bool).unwrap_or(false);
            if !id.is_empty() {
                with_store(|st| {
                    if on {
                        st.off.insert(id);
                    } else {
                        st.off.remove(&id);
                    }
                });
                persist();
                if !on {
                    auto_put().await;
                }
            }
            json!({ "ok": true })
        }
        _ => Value::Null,
    }
}

/// An account that is removed takes its original and its choice with it.
pub(crate) fn forget(id: &str) {
    let had = with_store(|st| {
        st.original.remove(id).is_some() | st.put.remove(id).is_some() | st.off.remove(id)
    });
    if had {
        persist();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(u: &str, title: &str) -> Value {
        json!({ "uid": u, "title": title, "associatedChampions": [1], "blocks": [] })
    }

    #[test]
    fn a_set_from_the_stored_games_best_win_rate_first_small_samples_left_out() {
        let b = json!({ "min": 5, "boots": [[3047, 40, 22], [3111, 10, 7], [3006, 3, 3]],
            "items": [[3078, 30, 15], [3053, 20, 14], [6333, 4, 4]] });
        let s = stats_set(122, "Rift Switch: Darius", &b, false, false).unwrap();
        // the shop's numbers: block by block, item by item, from the counts the set was made of
        let n = numbers(&s, &b);
        assert_eq!(n.len(), s["blocks"].as_array().unwrap().len());
        for (blk, row) in s["blocks"].as_array().unwrap().iter().zip(&n) {
            let ids: Vec<i64> = blk["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| i["id"].as_str().unwrap().parse().unwrap())
                .collect();
            assert_eq!(ids, row.iter().map(|x| x.0).collect::<Vec<_>>());
            assert!(row.iter().all(|x| x.1 >= x.2), "{row:?}");
        }
        assert!(n.iter().flatten().any(|x| x.1 > 0));
        assert_eq!(s["uid"], "RS_STATS");
        // the next champion overwrites it – also the per-champion sets of older versions; the rest stays
        let list = vec![
            set("mine", "Mine"),
            set("RS_STATS_122", "Old 1"),
            set("RS_STATS_ARAM_7", "Old 2"),
            set("RS_STATS", "Garen"),
        ];
        let out = with_stats(list, set("RS_STATS", "Ahri"));
        let titles: Vec<&str> = out.iter().map(|s| s["title"].as_str().unwrap()).collect();
        assert_eq!(titles, ["Mine", "Ahri"]);
        assert_eq!(
            with_stats(vec![set("mine", "Mine")], set("RS_STATS", "Ahri")).len(),
            2
        );
        assert_eq!(s["associatedChampions"], json!([122]));
        let ids = |i: usize| {
            s["blocks"][i]["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x["id"].as_str().unwrap().to_string())
                .collect::<Vec<_>>()
        };
        // 7/10 beats 22/40; 3 games: out
        assert_eq!(ids(0), ["3111", "3047"]);
        assert_eq!(ids(1), ["3053", "3078"]);
        assert!(s["blocks"][0]["type"]
            .as_str()
            .unwrap()
            .starts_with("Boots"));
        assert!(stats_set(
            1,
            "x",
            &json!({ "min": 5, "boots": [[3047, 2, 2]], "items": [] }),
            true,
            false
        )
        .is_none());
        // Riot's official counts: starting items (every start played, two potions = count 2), item 1,
        // boots, item 2, … – most played first, up to eight a block
        let many: Vec<Value> = (0..10).map(|i| json!([4000 + i, 50 - i, 25])).collect();
        let r = json!({ "min": 5, "boots": [[3047, 30, 16], [3111, 20, 9]], "items": [[3078, 40, 22]],
            "start": [[[1055, 2003, 2003], 300, 160], [[1054, 2003], 90, 40], [[1055, 2003], 20, 9]],
            "order": [[[6631, 90, 50], [3078, 40, 20]], many, [[3748, 30, 15]]] });
        let s = stats_set(122, "x", &r, true, false).unwrap();
        let types: Vec<&str> = s["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| b["type"].as_str().unwrap())
            .collect();
        assert_eq!(
            types,
            ["Startitems", "1. Item", "Stiefel", "2. Item", "3. Item"]
        );
        assert_eq!(
            s["blocks"][0]["items"],
            json!([{ "id": "1055", "count": 1 }, { "id": "2003", "count": 2 }, { "id": "1054", "count": 1 }])
        );
        assert_eq!(s["blocks"][1]["items"][1]["id"], "3078");
        assert_eq!(s["blocks"][2]["items"][1]["id"], "3111");
        assert_eq!(s["blocks"][3]["items"].as_array().unwrap().len(), 8);
        assert_eq!(cs_role("utility"), "support");
        assert_eq!(cs_role(""), "");
    }

    #[test]
    fn shared_sets_go_on_and_the_own_ones_stay() {
        let own = vec![set("a", "Mine"), set("b", "Old Garen")];
        let shared = vec![set("b", "Garen"), set("c", "Jax")];
        let (list, changed, put) = merge(&own, &shared, &[], &[]);
        assert!(changed);
        let titles: Vec<&str> = list.iter().map(|s| s["title"].as_str().unwrap()).collect();
        assert_eq!(titles, ["Mine", "Garen", "Jax"]);
        // "b" was this account's own: never counted as put there
        assert_eq!(put, ["c"]);
        // once more: nothing to do
        let (_, changed, _) = merge(&list, &shared, &[], &put);
        assert!(!changed);
    }

    #[test]
    fn a_set_taken_out_goes_off_where_it_was_put_only() {
        let shared: Vec<Value> = vec![];
        let gone = vec!["c".to_string(), "b".to_string()];
        let own = vec![set("b", "Garen"), set("c", "Jax")];
        let (list, changed, put) = merge(&own, &shared, &gone, &["c".to_string()]);
        assert!(changed);
        assert_eq!(list, vec![set("b", "Garen")]);
        assert!(put.is_empty());
    }

    #[test]
    fn the_list_takes_replaces_and_drops() {
        let mut st = Store::default();
        assert_eq!(
            st.take(
                "p1",
                &[set("a", "A"), set("b", "B"), json!({ "title": "no id" })],
                5
            ),
            2
        );
        assert_eq!(st.take("p2", &[set("a", "A2")], 6), 1);
        assert_eq!(st.sets.len(), 2);
        assert_eq!(st.sets[0]["title"], "A2");
        assert_eq!(st.from["a"], ("p2".to_string(), 6));
        assert!(st.drop_set("b"));
        assert!(!st.drop_set("b"));
        assert_eq!(st.gone, ["b"]);
        // taken again: no longer gone
        st.take("p1", &[set("b", "B")], 7);
        assert!(st.gone.is_empty());
        st.all = true;
        st.off.insert("p2".into());
        assert!(st.gets("p1") && !st.gets("p2"));
    }
}
