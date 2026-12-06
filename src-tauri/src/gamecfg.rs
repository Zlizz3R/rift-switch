//! Game settings for every account: League keeps mouse speed, minimap, interface, sound and
//! hotkeys per account (on Riot's side) – a fresh account starts with the defaults. Rift Switch
//! saves them as **profiles** and writes a profile onto an account: by a click, or by itself when
//! the account signs in (one profile for all, and per account "like all" / "off" / another one).
//!
//! Nothing is lost on the way: before Rift Switch writes anything onto an account, that account's
//! settings are kept as a **backup**. The first one of every account ("Original", also taken the
//! first time an account is seen with League open) is never thrown away – for accounts that are
//! shared: their own settings always come back with one click.
//!
//! Only the account League is signed in with can be read or written (the League Client API:
//! `/lol-game-settings/v1/game-settings`, `…/input-settings`, then `…/save`), never during a game.
//! Everything lives in `game-settings.json` in the data folder.

use super::*;
use serde::{Deserialize, Serialize};

/// The parts a profile can carry – each a choice of its own when it is written onto an account.
pub(crate) const PARTS: [&str; 4] = ["interface", "gameplay", "sound", "hotkeys"];
/// League's sections of the game settings per part; a section League adds later goes with "gameplay".
const INTERFACE: [&str; 4] = ["HUD", "FloatingText", "LossOfControl", "Performance"];
const SOUND: [&str; 2] = ["Volume", "Voice"];
/// Backups per account besides the original
const KEEP: usize = 8;

fn part_of(section: &str) -> &'static str {
    if INTERFACE.contains(&section) {
        "interface"
    } else if SOUND.contains(&section) {
        "sound"
    } else {
        "gameplay"
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Snap {
    #[serde(default)]
    pub(crate) game: Value,
    #[serde(default)]
    pub(crate) input: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Profile {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) at: i64,
    /// the account it was saved from
    #[serde(default)]
    pub(crate) from: String,
    pub(crate) parts: Vec<String>,
    #[serde(flatten)]
    pub(crate) snap: Snap,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Backup {
    pub(crate) at: i64,
    /// "original" (the first, kept for good), "before" (a profile was written), "restore" (before
    /// a backup was put back), "manual"
    pub(crate) why: String,
    /// the profile or backup that came after it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) name: Option<String>,
    #[serde(flatten)]
    pub(crate) snap: Snap,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Store {
    #[serde(default)]
    pub(crate) profiles: Vec<Profile>,
    #[serde(default)]
    pub(crate) backups: HashMap<String, Vec<Backup>>,
    /// the profile every account gets at sign-in (None: off)
    #[serde(default, rename = "autoAll")]
    pub(crate) auto_all: Option<String>,
    /// per account: "none" (keeps its own – shared accounts) or a profile id; missing: like all
    #[serde(default)]
    pub(crate) auto: HashMap<String, String>,
}

// ---------- pure logic ----------

/// Only the parts asked for: (game settings by section, hotkeys or None).
pub(crate) fn pick(s: &Snap, parts: &[String]) -> (Value, Option<Value>) {
    let has = |p: &str| parts.iter().any(|x| x == p);
    let mut game = serde_json::Map::new();
    if let Some(o) = s.game.as_object() {
        for (k, v) in o {
            if has(part_of(k)) {
                game.insert(k.clone(), v.clone());
            }
        }
    }
    let input = (has("hotkeys") && s.input.is_object()).then(|| s.input.clone());
    (Value::Object(game), input)
}

/// How many single settings of these parts differ (a setting only one side has counts too).
pub(crate) fn differences(a: &Snap, b: &Snap, parts: &[String]) -> usize {
    fn leaves(v: &Value, at: String, out: &mut Vec<(String, Value)>) {
        match v.as_object() {
            Some(o) => {
                for (k, x) in o {
                    leaves(x, format!("{at}/{k}"), out);
                }
            }
            None => out.push((at, v.clone())),
        }
    }
    let flat = |s: &Snap| {
        let (g, i) = pick(s, parts);
        let mut out = vec![];
        leaves(&g, "g".into(), &mut out);
        if let Some(i) = i {
            leaves(&i, "i".into(), &mut out);
        }
        out.into_iter().collect::<HashMap<_, _>>()
    };
    let (fa, fb) = (flat(a), flat(b));
    let mut n = fa.iter().filter(|(k, v)| fb.get(*k) != Some(v)).count();
    n += fb.keys().filter(|k| !fa.contains_key(*k)).count();
    n
}

pub(crate) fn clean_parts(v: &Value) -> Vec<String> {
    let list: Vec<String> = v
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|p| PARTS.contains(p))
        .map(String::from)
        .collect();
    PARTS
        .iter()
        .filter(|p| list.iter().any(|x| x == *p))
        .map(|p| p.to_string())
        .collect()
}

impl Store {
    pub(crate) fn profile(&self, id: &str) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.id == id)
    }
    /// The profile this account gets at sign-in, if any.
    pub(crate) fn auto_for(&self, puuid: &str) -> Option<&Profile> {
        match self.auto.get(puuid).map(String::as_str) {
            Some("none") => None,
            Some(id) => self.profile(id),
            None => self.auto_all.as_deref().and_then(|id| self.profile(id)),
        }
    }
    /// The profile at sign-in. "all": every account gets it (each one's own choice is reset), ""
    /// or an unknown id = nothing. One account: "none" or a profile id; the same as every account
    /// gets is not kept apart (it changes with it).
    pub(crate) fn set_auto(&mut self, who: &str, v: &str) {
        let known = self.profile(v).is_some();
        if who == "all" {
            self.auto_all = known.then(|| v.to_string());
            self.auto.clear();
            return;
        }
        if !(v == "none" || known) {
            return;
        }
        if self.auto_all.as_deref().unwrap_or("none") == v {
            self.auto.remove(who);
        } else {
            self.auto.insert(who.to_string(), v.to_string());
        }
    }
    /// Keeps the account's settings as they are now. The first backup of an account is its original
    /// and stays; the same settings as the newest backup are not kept twice. false: nothing new.
    pub(crate) fn add_backup(
        &mut self,
        puuid: &str,
        snap: &Snap,
        why: &str,
        name: Option<String>,
        now: i64,
    ) -> bool {
        let list = self.backups.entry(puuid.to_string()).or_default();
        if list
            .iter()
            .max_by_key(|b| b.at)
            .is_some_and(|b| b.snap == *snap)
        {
            return false;
        }
        let why = if list.is_empty() { "original" } else { why };
        list.push(Backup {
            at: now,
            why: why.into(),
            name,
            snap: snap.clone(),
        });
        list.sort_by_key(|b| b.at);
        while list.iter().filter(|b| b.why != "original").count() > KEEP {
            if let Some(i) = list.iter().position(|b| b.why != "original") {
                list.remove(i);
            }
        }
        true
    }
    /// A profile that is deleted is no account's profile at sign-in any more.
    pub(crate) fn remove_profile(&mut self, id: &str) -> bool {
        let n = self.profiles.len();
        self.profiles.retain(|p| p.id != id);
        if self.auto_all.as_deref() == Some(id) {
            self.auto_all = None;
        }
        self.auto.retain(|_, v| v != id);
        self.profiles.len() != n
    }
}

// ---------- the file ----------

static STORE: Mutex<Option<Store>> = Mutex::new(None);

fn file() -> PathBuf {
    data().join("game-settings.json")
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
        log_error("game-settings", &e.to_string());
    }
}

// ---------- League ----------

const GAME: &str = "/lol-game-settings/v1/game-settings";
const INPUT: &str = "/lol-game-settings/v1/input-settings";

/// The account League is signed in with, if its settings can be read and written now (League open,
/// settings loaded, no game running).
async fn ready_account() -> Result<String, &'static str> {
    if game_on() {
        return Err("inGame");
    }
    let Some(me) = riot::get("/lol-summoner/v1/current-summoner").await else {
        return Err("noClient");
    };
    let id = me["puuid"].as_str().unwrap_or("").to_string();
    if id.is_empty() {
        return Err("noClient");
    }
    if riot::get("/lol-game-settings/v1/ready").await != Some(json!(true)) {
        return Err("notReady");
    }
    Ok(id)
}
async fn read_now() -> Option<Snap> {
    let game = riot::get(GAME).await.filter(Value::is_object)?;
    let input = riot::get(INPUT).await.filter(Value::is_object)?;
    Some(Snap { game, input })
}
/// Writes these parts onto the signed-in account, then has League keep them.
async fn write_now(s: &Snap, parts: &[String]) -> bool {
    let (mut game, input) = pick(s, parts);
    // "Hide player names" belongs to the streamer mode in the game while that is on
    if with(|c| c.st.set_bool("streamerGame")) {
        if let Some(h) = game.get_mut("HUD").and_then(Value::as_object_mut) {
            h.insert("HidePlayerNames".into(), json!(true));
        }
    }
    let mut ok = true;
    if game.as_object().is_some_and(|o| !o.is_empty()) {
        ok &= riot::lcu_json(GAME, "PATCH", &game).await.is_some();
    }
    if let Some(i) = input {
        ok &= riot::lcu_json(INPUT, "PATCH", &i).await.is_some();
    }
    ok && riot::lcu_json("/lol-game-settings/v1/save", "POST", &json!({}))
        .await
        .is_some()
}

/// Keeps the account's settings, then writes `snap` (these parts) onto it.
async fn put(id: &str, snap: &Snap, parts: &[String], why: &str, name: &str) -> bool {
    let Some(now_snap) = read_now().await else {
        return false;
    };
    if with_store(|s| s.add_backup(id, &now_snap, why, Some(name.to_string()), now_ms())) {
        persist();
    }
    write_now(snap, parts).await
}

/// An account just signed in: its original is kept the first time, and its profile (if it has one)
/// goes on – only when something differs. Waits up to a minute for League's settings.
pub(crate) async fn on_sign_in(id: String) {
    for _ in 0..30 {
        if with(|c| c.live.puuid.as_deref() != Some(id.as_str())) {
            return;
        }
        match ready_account().await {
            Ok(me) if me == id => break,
            Ok(_) | Err("inGame") => return,
            Err(_) => sleep(2000).await,
        }
    }
    if ready_account().await.ok().as_deref() != Some(id.as_str()) {
        return;
    }
    let Some(now) = read_now().await else {
        return;
    };
    let (first, profile) = with_store(|s| {
        let first = !s.backups.get(&id).is_some_and(|l| !l.is_empty());
        if first {
            s.add_backup(&id, &now, "original", None, now_ms());
        }
        (first, s.auto_for(&id).cloned())
    });
    if first {
        persist();
    }
    let Some(p) = profile else {
        return;
    };
    if differences(&p.snap, &now, &p.parts) == 0 {
        return;
    }
    if put(&id, &p.snap, &p.parts, "before", &p.name).await {
        emit(
            "toast",
            json!({ "key": "gs.appliedLogin", "vars": { "name": p.name } }),
        );
    } else {
        emit("toast", json!({ "key": "gs.failed", "err": true }));
    }
    push_gs();
}

fn push_gs() {
    emit("gs-changed", Value::Null);
}

// ---------- what the window asks ----------

fn profile_json(p: &Profile, now: Option<&Snap>) -> Value {
    json!({ "id": p.id, "name": p.name, "at": p.at, "from": p.from, "parts": p.parts,
            "diff": now.map(|n| differences(&p.snap, n, &p.parts)) })
}

/// call('gs', action, …): the Tools page's game settings.
pub(crate) async fn command(action: &str, args: &[Value]) -> Value {
    let a = |i: usize| args.get(i).cloned().unwrap_or(Value::Null);
    let s = |i: usize| {
        args.get(i)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let fail = |why: &str| json!({ "ok": false, "why": why });
    match action {
        // everything for the page: profiles (with the differences to the account signed in now),
        // the profile at sign-in, every account's backups (without their settings)
        "get" => {
            let me = ready_account().await;
            let now = match &me {
                Ok(_) => read_now().await,
                Err(_) => None,
            };
            with_store(|st| {
                let backups: serde_json::Map<String, Value> = st
                    .backups
                    .iter()
                    .map(|(id, l)| {
                        let list: Vec<Value> = l
                            .iter()
                            .rev()
                            .map(|b| json!({ "at": b.at, "why": b.why, "name": b.name }))
                            .collect();
                        (id.clone(), Value::Array(list))
                    })
                    .collect();
                json!({
                    "me": me.as_ref().ok(), "why": me.err(),
                    "profiles": st.profiles.iter().map(|p| profile_json(p, now.as_ref())).collect::<Vec<_>>(),
                    "autoAll": st.auto_all, "auto": st.auto, "backups": backups,
                })
            })
        }
        // the signed-in account's settings as a new profile
        "save" => {
            let id = match ready_account().await {
                Ok(id) => id,
                Err(w) => return fail(w),
            };
            let Some(snap) = read_now().await else {
                return fail("readFailed");
            };
            let name: String = s(0).trim().chars().take(40).collect();
            let parts = match clean_parts(&a(1)) {
                p if p.is_empty() => PARTS.iter().map(|p| p.to_string()).collect(),
                p => p,
            };
            let pid = format!("p{}", now_ms());
            with_store(|st| {
                let name = if name.is_empty() {
                    format!("#{}", st.profiles.len() + 1)
                } else {
                    name
                };
                st.profiles.push(Profile {
                    id: pid.clone(),
                    name,
                    at: now_ms(),
                    from: id.clone(),
                    parts,
                    snap: snap.clone(),
                });
                // the account it came from: its settings are its original too
                st.add_backup(&id, &snap, "manual", None, now_ms());
            });
            persist();
            json!({ "ok": true, "id": pid })
        }
        // a profile takes the signed-in account's settings as they are now
        "update" => {
            let id = match ready_account().await {
                Ok(id) => id,
                Err(w) => return fail(w),
            };
            let Some(snap) = read_now().await else {
                return fail("readFailed");
            };
            let pid = s(0);
            let ok = with_store(|st| match st.profiles.iter_mut().find(|p| p.id == pid) {
                Some(p) => {
                    p.snap = snap;
                    p.at = now_ms();
                    p.from = id;
                    true
                }
                None => false,
            });
            persist();
            json!({ "ok": ok })
        }
        "rename" => {
            let (pid, name): (String, String) = (s(0), s(1).trim().chars().take(40).collect());
            let ok = !name.is_empty()
                && with_store(|st| match st.profiles.iter_mut().find(|p| p.id == pid) {
                    Some(p) => {
                        p.name = name;
                        true
                    }
                    None => false,
                });
            if ok {
                persist();
            }
            json!({ "ok": ok })
        }
        "parts" => {
            let (pid, parts) = (s(0), clean_parts(&a(1)));
            if parts.is_empty() {
                return fail("noParts");
            }
            let ok = with_store(|st| match st.profiles.iter_mut().find(|p| p.id == pid) {
                Some(p) => {
                    p.parts = parts;
                    true
                }
                None => false,
            });
            persist();
            json!({ "ok": ok })
        }
        "delete" => {
            let ok = with_store(|st| st.remove_profile(&s(0)));
            persist();
            json!({ "ok": ok })
        }
        // a profile onto the signed-in account now (its settings are kept first)
        "apply" => {
            let id = match ready_account().await {
                Ok(id) => id,
                Err(w) => return fail(w),
            };
            let Some(p) = with_store(|st| st.profile(&s(0)).cloned()) else {
                return fail("gone");
            };
            let ok = put(&id, &p.snap, &p.parts, "before", &p.name).await;
            json!({ "ok": ok })
        }
        // a backup of the signed-in account back onto it (what it is now is kept first – undo)
        "restore" => {
            let id = match ready_account().await {
                Ok(id) => id,
                Err(w) => return fail(w),
            };
            let at = a(0).as_i64().unwrap_or(0);
            let Some(b) = with_store(|st| {
                st.backups
                    .get(&id)
                    .and_then(|l| l.iter().find(|b| b.at == at).cloned())
            }) else {
                return fail("gone");
            };
            let all: Vec<String> = PARTS.iter().map(|p| p.to_string()).collect();
            let label = if b.why == "original" {
                "original".to_string()
            } else {
                b.at.to_string()
            };
            let ok = put(&id, &b.snap, &all, "restore", &label).await;
            json!({ "ok": ok })
        }
        "backup" => {
            let id = match ready_account().await {
                Ok(id) => id,
                Err(w) => return fail(w),
            };
            let Some(snap) = read_now().await else {
                return fail("readFailed");
            };
            let added = with_store(|st| st.add_backup(&id, &snap, "manual", None, now_ms()));
            persist();
            json!({ "ok": true, "same": !added })
        }
        // a backup goes (never the original)
        "drop-backup" => {
            let (id, at) = (s(0), a(1).as_i64().unwrap_or(0));
            let ok = with_store(|st| match st.backups.get_mut(&id) {
                Some(l) => {
                    let n = l.len();
                    l.retain(|b| b.at != at || b.why == "original");
                    l.len() != n
                }
                None => false,
            });
            persist();
            json!({ "ok": ok })
        }
        // the profile at sign-in: "all" sets every account, or one account ("none" or a profile id)
        "auto" => {
            let (who, v) = (s(0), s(1));
            if who == "all" || is_id(&who) {
                with_store(|st| st.set_auto(&who, &v));
            }
            persist();
            json!({ "ok": true })
        }
        _ => Value::Null,
    }
}

/// An account that is removed takes its backups and its choice with it.
pub(crate) fn forget(id: &str) {
    let had = with_store(|st| st.backups.remove(id).is_some() | st.auto.remove(id).is_some());
    if had {
        persist();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(speed: i64, minimap: f64, q: &str) -> Snap {
        Snap {
            game: json!({ "General": { "GameMouseSpeed": speed }, "HUD": { "MinimapScale": minimap },
                          "Volume": { "MasterVolume": 0.5 } }),
            input: json!({ "GameEvents": { "evtCastSpell1": q } }),
        }
    }
    fn all() -> Vec<String> {
        PARTS.iter().map(|p| p.to_string()).collect()
    }

    #[test]
    fn parts_pick_their_sections() {
        let s = snap(16, 3.0, "[q]");
        let (g, i) = pick(&s, &["gameplay".into()]);
        assert_eq!(g, json!({ "General": { "GameMouseSpeed": 16 } }));
        assert_eq!(i, None);
        let (g, i) = pick(&s, &["interface".into(), "hotkeys".into()]);
        assert_eq!(g, json!({ "HUD": { "MinimapScale": 3.0 } }));
        assert_eq!(i, Some(json!({ "GameEvents": { "evtCastSpell1": "[q]" } })));
        assert_eq!(
            clean_parts(&json!(["hotkeys", "x", "interface"])),
            vec!["interface", "hotkeys"]
        );
    }

    #[test]
    fn differences_count_single_settings() {
        let (a, b) = (snap(16, 3.0, "[q]"), snap(10, 3.0, "[1]"));
        assert_eq!(differences(&a, &a, &all()), 0);
        assert_eq!(differences(&a, &b, &all()), 2);
        assert_eq!(differences(&a, &b, &["interface".into()]), 0);
        assert_eq!(differences(&a, &b, &["hotkeys".into()]), 1);
        let mut c = a.clone();
        c.game["HUD"]["NewThing"] = json!(true);
        assert_eq!(
            differences(&a, &c, &all()),
            1,
            "a setting only one side has"
        );
    }

    #[test]
    fn the_original_stays_and_backups_are_capped() {
        let mut st = Store::default();
        assert!(st.add_backup("a", &snap(1, 1.0, "q"), "before", None, 1));
        assert!(
            !st.add_backup("a", &snap(1, 1.0, "q"), "before", None, 2),
            "same as the newest"
        );
        for i in 2..20 {
            st.add_backup("a", &snap(i, 1.0, "q"), "before", Some("Main".into()), i);
        }
        let l = &st.backups["a"];
        assert_eq!(l[0].why, "original");
        assert_eq!(l[0].snap, snap(1, 1.0, "q"));
        assert_eq!(l.len(), 1 + KEEP);
        assert_eq!(l.last().unwrap().at, 19);
    }

    #[test]
    fn the_profile_at_sign_in() {
        let p = |id: &str| Profile {
            id: id.into(),
            name: id.into(),
            at: 0,
            from: String::new(),
            parts: all(),
            snap: Snap::default(),
        };
        let mut st = Store {
            profiles: vec![p("main"), p("aram")],
            auto_all: Some("main".into()),
            ..Default::default()
        };
        st.auto.insert("shared".into(), "none".into());
        st.auto.insert("fun".into(), "aram".into());
        assert_eq!(st.auto_for("new").map(|p| p.id.as_str()), Some("main"));
        assert_eq!(st.auto_for("shared"), None);
        assert_eq!(st.auto_for("fun").map(|p| p.id.as_str()), Some("aram"));
        st.remove_profile("aram");
        assert_eq!(
            st.auto_for("fun").map(|p| p.id.as_str()),
            Some("main"),
            "like all again"
        );
        st.remove_profile("main");
        assert_eq!(st.auto_for("new"), None);
    }

    #[test]
    fn every_account_follows_the_choice_for_all() {
        let p = |id: &str| Profile {
            id: id.into(),
            name: id.into(),
            at: 0,
            from: String::new(),
            parts: all(),
            snap: Snap::default(),
        };
        let mut st = Store {
            profiles: vec![p("main"), p("aram")],
            ..Default::default()
        };
        st.set_auto("all", "main");
        st.set_auto("shared", "none");
        st.set_auto("fun", "aram");
        st.set_auto("same", "main");
        assert!(
            !st.auto.contains_key("same"),
            "the same as all is not kept apart"
        );
        assert_eq!(st.auto_for("shared"), None);
        // changing the choice for all changes every account, also those set on their own
        st.set_auto("all", "");
        assert!(st.auto.is_empty());
        for a in ["shared", "fun", "same", "new"] {
            assert_eq!(st.auto_for(a), None, "{a}");
        }
        st.set_auto("all", "aram");
        assert_eq!(st.auto_for("shared").map(|p| p.id.as_str()), Some("aram"));
        // off while all get one: kept apart; an unknown profile changes nothing
        st.set_auto("shared", "none");
        st.set_auto("fun", "gone");
        assert_eq!(st.auto_for("shared"), None);
        assert_eq!(st.auto_for("fun").map(|p| p.id.as_str()), Some("aram"));
    }

    #[test]
    fn file_format() {
        let mut st = Store::default();
        st.add_backup("a", &snap(1, 1.0, "q"), "manual", None, 5);
        let back: Store = serde_json::from_slice(&serde_json::to_vec(&st).unwrap()).unwrap();
        assert_eq!(back, st);
        let old: Store = serde_json::from_str("{}").unwrap();
        assert_eq!(old, Store::default());
    }
}
