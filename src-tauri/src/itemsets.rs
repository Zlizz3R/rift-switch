//! Item sets for every account: League keeps the item sets per account (on Riot's side) – a set
//! made on one account is missing on all others. Rift Switch keeps a shared list of sets, taken
//! from the account League is signed in with, and puts it onto every account when it signs in
//! (or by a click): a set with the same id is replaced, the account's own sets stay.
//!
//! Nothing is lost on the way: an account's own sets before the first write are kept (its
//! "original") and come back with one click. A set taken out of the shared list goes off the
//! accounts that got it from Rift Switch – never off the account it was made on.
//!
//! Only the signed-in account can be read or written (`/lol-item-sets/v1/item-sets/{summonerId}/sets`,
//! GET and PUT of the whole list), never during a game. Everything lives in `item-sets.json`.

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
        std::fs::read(file())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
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

/// An account just signed in: the shared sets go on when every account gets them (and this one
/// isn't left out). Waits up to a minute for League.
pub(crate) async fn on_sign_in(id: String) {
    if !with_store(|st| st.gets(&id) && (!st.sets.is_empty() || !st.gone.is_empty())) {
        return;
    }
    let mut sid = None;
    for _ in 0..30 {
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
    match put_on(&id, &sid).await {
        Some(true) => emit("toast", json!({ "key": "is.appliedLogin" })),
        Some(false) => emit("toast", json!({ "key": "is.failed", "err": true })),
        None => return,
    }
    emit("is-changed", Value::Null);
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
            let me = ready_account().await;
            let own = match &me {
                Ok((_, sid)) => read_now(sid).await.map(|w| list_of(&w)),
                Err(_) => None,
            };
            let mine: HashSet<String> = own.iter().flatten().map(|x| uid(x).to_string()).collect();
            with_store(|st| {
                let shared: HashSet<&str> = st.sets.iter().map(uid).collect();
                let extra: Vec<Value> = own
                    .iter()
                    .flatten()
                    .filter(|x| !shared.contains(uid(x)))
                    .map(|x| json!({ "uid": uid(x), "title": x["title"], "champs": x["associatedChampions"] }))
                    .collect();
                let id = me.as_ref().ok().map(|(id, _)| id.clone());
                json!({
                    "me": id, "why": me.as_ref().err(),
                    "sets": st.sets.iter().map(|x| set_json(st, x, &mine)).collect::<Vec<_>>(),
                    "own": own.as_ref().map(|_| extra),
                    "all": st.all, "off": st.off.iter().collect::<Vec<_>>(),
                    "original": id.as_ref().is_some_and(|i| st.original.contains_key(i)),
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
                .filter(|x| one.is_empty() || uid(x) == one)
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
        // every account gets them at sign-in (on / off)
        "all" => {
            let on = args.first().and_then(Value::as_bool).unwrap_or(false);
            with_store(|st| st.all = on);
            persist();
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
