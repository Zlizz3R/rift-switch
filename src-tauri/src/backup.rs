//! Export and import of the accounts (logins sealed with a password of their own), diagnostics.

use super::*;

// ---------- export / import ----------

pub(crate) async fn pick_file(save: bool) -> Option<PathBuf> {
    pick_file_as(save, "rift-switch-backup.json", "JSON", "json").await
}
pub(crate) async fn pick_file_as(save: bool, name: &str, kind: &str, ext: &str) -> Option<PathBuf> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut d = app().dialog().file().add_filter(kind, &[ext]);
    if let Some(w) = window() {
        d = d.set_parent(&w);
    }
    if save {
        d.set_file_name(name).save_file(move |p| {
            let _ = tx.send(p);
        });
    } else {
        d.pick_file(move |p| {
            let _ = tx.send(p);
        });
    }
    rx.await.ok().flatten().and_then(|p| p.into_path().ok())
}

/// A text file for a bug report: versions, what was found where, the state of League and the
/// Riot Client, counts (no names) and the end of the error log – personal bits replaced.
pub(crate) async fn do_diagnostics() -> Value {
    let Some(file) = pick_file_as(true, "rift-switch-diagnostics.txt", "Text", "txt").await else {
        return json!({ "ok": false });
    };
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    let (st, ver) = (riot::rc_login_state().await, env!("CARGO_PKG_VERSION"));
    let mut out = format!(
        "Rift Switch {ver}\nWindows: {} {}\nTime: {}\nData folder: {}\n\n## Installs\n",
        std::env::var("OS").unwrap_or_default(),
        std::env::var("PROCESSOR_ARCHITECTURE").unwrap_or_default(),
        now_ms(),
        data().display()
    );
    for (what, path, ok) in riot::install_report() {
        out += &format!(
            "{what}: {path} ({})\n",
            if ok { "found" } else { "MISSING" }
        );
    }
    let (n, creds, saved, regions, live, settings) = with(|c| {
        let mut regions: std::collections::BTreeMap<String, usize> = Default::default();
        for a in &c.st.accounts {
            *regions.entry(str_of(a, "region").to_string()).or_default() += 1;
        }
        (
            c.st.accounts.len(),
            c.st.accounts
                .iter()
                .filter(|a| truthy(a.get("hasCred")))
                .count(),
            c.st.accounts
                .iter()
                .filter(|a| truthy(a.get("placeholder")))
                .count(),
            regions,
            json!({ "clientUp": c.live.client_up, "phase": c.live.phase, "busy": c.busy, "switching": !c.sw.is_null() }),
            Value::Object(c.st.settings.clone()),
        )
    });
    out += &format!(
        "\n## Now\nRiot Client: {}\nLeague: {live}\n\n## Accounts\n{n} accounts, {creds} with a saved login, {saved} not logged in yet\nServers: {regions:?}\n\n## Settings\n{settings}\n\n## error.log (last 200 lines)\n",
        if !st.up { "not running" } else if st.subject.is_some() { "signed in" } else { "login screen" }
    );
    let log = std::fs::read_to_string(data().join("error.log")).unwrap_or_default();
    let lines: Vec<&str> = log.lines().collect();
    for l in &lines[lines.len().saturating_sub(200)..] {
        out += &ops::redact(l, &home);
        out.push('\n');
    }
    let scout = std::fs::read_to_string(data().join("scout.log")).unwrap_or_default();
    let lines: Vec<&str> = scout.lines().collect();
    if !lines.is_empty() {
        out += "\n## scout.log (Live's loading, last 120 lines)\n";
        for l in &lines[lines.len().saturating_sub(120)..] {
            out += &ops::redact(l, &home);
            out.push('\n');
        }
    }
    let out = ops::redact(&out, &home);
    // the names of the saved accounts too (a Riot ID with spaces would otherwise keep its first words)
    let names: Vec<String> = with(|c| {
        c.st.accounts
            .iter()
            .map(|a| str_of(a, "gameName").to_string())
            .filter(|n| n.chars().count() >= 3)
            .collect()
    });
    let out = names
        .iter()
        .fold(out, |o, n| o.replace(n.as_str(), "<name>"));
    match std::fs::write(&file, out) {
        Ok(()) => json!({ "ok": true }),
        Err(e) => json!({ "ok": false, "error": e.kind().to_string() }),
    }
}

/// "Is it really you?" before saved passwords leave their safe: Windows Hello (PIN, fingerprint,
/// face) – or, given `app_pass` (where Hello isn't set up), the app password.
/// Some(true) = confirmed, Some(false) = not, None = no Windows Hello on this PC.
pub(crate) async fn confirm_owner(app_pass: Option<&str>, why: &str) -> Option<bool> {
    if let Some(p) = app_pass {
        let lock = with(|c| c.st.lock.clone());
        let p = p.to_string();
        return Some(
            lock.is_some()
                && tokio::task::spawn_blocking(move || {
                    secrets::lock_matches(lock.as_ref(), Some(&p))
                })
                .await
                .unwrap_or(false),
        );
    }
    let hwnd = window()
        .and_then(|w| w.hwnd().ok())
        .map(|h| h.0 as isize)
        .unwrap_or(0);
    let msg = tr(why, &[]);
    match tokio::task::spawn_blocking(move || secrets::windows_confirm(hwnd, &msg)).await {
        Ok(Ok(v)) => Some(v),
        Ok(Err(_)) => None,
        Err(_) => Some(false),
    }
}
/// what: "user" | "pass". → { ok } or { ok: false, noHello / denied / noLogin / failed }
pub(crate) async fn copy_login(id: &str, what: &str, app_pass: Option<&str>) -> Value {
    if !is_id(id) {
        return json!({ "ok": false, "noLogin": true });
    }
    let Some((u, p)) = load_cred(id) else {
        return json!({ "ok": false, "noLogin": true });
    };
    let text = if what == "pass" {
        match confirm_owner(app_pass, "reveal.copy").await {
            Some(true) => p,
            Some(false) => return json!({ "ok": false, "denied": true }),
            None => return json!({ "ok": false, "noHello": true }),
        }
    } else {
        u
    };
    let Some(seq) = tokio::task::spawn_blocking(move || winsys::copy_private(&text))
        .await
        .ok()
        .flatten()
    else {
        return json!({ "ok": false, "failed": true });
    };
    *COPIED.lock().unwrap_or_else(|e| e.into_inner()) = Some(seq);
    tauri::async_runtime::spawn(async move {
        sleep(30_000).await;
        let _ = tokio::task::spawn_blocking(move || clear_copied(Some(seq))).await;
    });
    json!({ "ok": true })
}
/// What copy_login put on the clipboard (its sequence number) until it is cleared – also when the
/// app quits (an update, the tray menu) or panics within the 30 s.
pub(crate) static COPIED: Mutex<Option<u32>> = Mutex::new(None);
/// Clears the clipboard if it still holds the copied login: `only` that copy, or any pending one.
pub(crate) fn clear_copied(only: Option<u32>) {
    let mut c = COPIED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(seq) = *c {
        if only.is_none_or(|o| o == seq) {
            winsys::clear_clipboard_if(seq);
            *c = None;
        }
    }
}

/// Streamer mode in the game (setting "streamerGame"): League's own option "Hide player names"
/// (the client keeps it per account) – checked once per signed-in account; switching the setting
/// sets it at once for the account signed in now (on or off), never during a game.
pub(crate) static STREAMER_SEEN: Mutex<Option<String>> = Mutex::new(None);
pub(crate) async fn streamer_game(id: &str, now: bool) {
    let on = with(|c| c.st.set_bool("streamerGame"));
    if (!on && !now) || game_on() {
        return;
    }
    let key = format!("{id}|{on}");
    if !now
        && STREAMER_SEEN
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_deref()
            == Some(&key)
    {
        return;
    }
    let Some(has) = riot::hide_names().await else {
        return;
    };
    if has == on || riot::set_hide_names(on).await {
        *STREAMER_SEEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(key);
    }
}

/// What the others see of you (setting "streamerMe": "off" | "name" | "all" – League's "Hide my
/// name" / "Hide my everything", kept by Riot per account): put on each account at sign-in, and at
/// once when the setting changes; "off" only takes it off when chosen, never during a game.
pub(crate) static STREAMER_ME_SEEN: Mutex<Option<String>> = Mutex::new(None);
pub(crate) async fn streamer_me(id: &str, now: bool) {
    let want = with(|c| {
        c.st.settings
            .get("streamerMe")
            .and_then(Value::as_str)
            .unwrap_or("off")
            .to_string()
    });
    if (want == "off" && !now) || game_on() {
        return;
    }
    let key = format!("{id}|{want}");
    if !now
        && STREAMER_ME_SEEN
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_deref()
            == Some(&key)
    {
        return;
    }
    let Some(has) = riot::anonymity().await else {
        return;
    };
    if has == want || riot::set_anonymity(&want).await {
        *STREAMER_ME_SEEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(key);
    }
}

/// "Appear offline" is gone (Riot's policies allow no way into League's chat). Whoever had it on
/// is set online once – the first time League is up after the update – and the setting goes.
pub(crate) async fn undo_offline() {
    if !with(|c| c.st.set_bool("appearOffline")) {
        return;
    }
    if riot::chat_online().await {
        with(|c| c.st.settings.remove("appearOffline"));
        save();
    }
}

/// Load by itself (setting "autoLoad", on): an account just signed in – once the client has
/// settled, the same as pressing Load, once per account in 30 minutes. It waits for a quiet moment
/// (not in a game, nothing else loading) up to 10 minutes and gives up when another account signs in.
pub(crate) static AUTO_LOADED: Mutex<Option<HashMap<String, i64>>> = Mutex::new(None);
// the sign-in is noticed inside tick(), and a Load runs tick() itself: a loop of its own takes the
// account (no task spawned from tick that waits on tick)
pub(crate) static AUTO_PENDING: Mutex<Option<String>> = Mutex::new(None);
pub(crate) static AUTO_KICK: tokio::sync::Notify = tokio::sync::Notify::const_new();
pub(crate) fn auto_load_ask(id: &str) {
    *AUTO_PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(id.to_string());
    AUTO_KICK.notify_one();
}
pub(crate) async fn auto_load_loop() {
    loop {
        AUTO_KICK.notified().await;
        let id = AUTO_PENDING
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        if let Some(id) = id {
            auto_load(id).await;
        }
    }
}
pub(crate) async fn auto_load(id: String) {
    if riot::offline_test() || !with(|c| c.st.set_bool("autoLoad")) {
        return;
    }
    {
        let mut m = AUTO_LOADED.lock().unwrap_or_else(|e| e.into_inner());
        let m = m.get_or_insert_with(HashMap::new);
        if m.get(&id).is_some_and(|t| now_ms() - t < 1_800_000) {
            return;
        }
        m.insert(id.clone(), now_ms());
    }
    sleep(45_000).await;
    for _ in 0..40 {
        if with(|c| c.live.puuid.as_deref() != Some(id.as_str())) {
            return;
        }
        // not while queueing or in champion select either: Live goes first
        let quiet = with(|c| {
            !c.live
                .phase
                .as_deref()
                .is_some_and(|p| ["Matchmaking", "ReadyCheck", "ChampSelect"].contains(&p))
        });
        match if quiet { load_start() } else { Some("inGame") } {
            None => {
                push();
                load_all().await;
                return;
            }
            Some("closed") => return,
            Some(_) => sleep(15_000).await,
        }
    }
}
/// Starts a Load (the progress every Load button shows) – or why not: closed, inGame, busy, running.
pub(crate) fn load_start() -> Option<&'static str> {
    with(|c| {
        if !c.live.client_up || c.live.puuid.is_none() {
            return Some("closed");
        }
        if c.live
            .phase
            .as_deref()
            .is_some_and(|p| IN_GAME.contains(&p))
        {
            return Some("inGame");
        }
        if c.busy {
            return Some("busy");
        }
        if c.loading.is_object() {
            return Some("running");
        }
        c.loading = json!({ "step": "coll", "n": 1, "of": LOAD_STEPS.len(), "done": 0, "total": 0, "since": now_ms() });
        None
    })
}

/// pass: the export password (logins go along, encrypted with it) or null (no logins).
/// With logins, Windows Hello (or the app password, `app_pass`) confirms it first – like showing one.
pub(crate) async fn do_export(pass: Value, app_pass: Value) -> Value {
    if pass.as_str().is_some_and(|p| p.chars().count() >= 8) {
        match confirm_owner(app_pass.as_str(), "reveal.export").await {
            Some(true) => {}
            Some(false) => return json!({ "ok": false, "denied": true }),
            None => return json!({ "ok": false, "noHello": true }),
        }
    }
    let Some(file) = pick_file(true).await else {
        return json!({ "ok": false });
    };
    let secrets = match pass.as_str() {
        Some(p) if p.chars().count() >= 8 => {
            let accs: Vec<Obj> = with(|c| c.st.accounts.clone());
            let mut logins = vec![];
            for a in accs {
                if !(truthy(a.get("hasCred")) || truthy(a.get("placeholder"))) {
                    continue;
                }
                let id = str_of(&a, "puuid");
                if let Some((u, pw)) = load_cred(id) {
                    let mut l = json!({ "puuid": id, "u": u, "p": pw });
                    if truthy(a.get("placeholder")) {
                        l["placeholder"] = json!(true);
                        l["gameName"] = a.get("gameName").cloned().unwrap_or(json!(""));
                        l["tagLine"] = json!(str_of(&a, "tagLine"));
                    }
                    logins.push(l);
                }
            }
            let p = p.to_string();
            Some(
                tokio::task::spawn_blocking(move || {
                    secrets::seal(&json!({ "logins": logins }), &p)
                })
                .await
                .unwrap_or(Value::Null),
            )
        }
        _ => None,
    };
    let f = with(|c| store::build_export(&c.st, secrets, now_ms()));
    let n = f["accounts"].as_array().map_or(0, Vec::len);
    let mut buf = vec![];
    let mut ser = serde_json::Serializer::with_formatter(
        &mut buf,
        serde_json::ser::PrettyFormatter::with_indent(b" "),
    );
    let _ = serde::Serialize::serialize(&f, &mut ser);
    match std::fs::write(&file, buf) {
        Ok(()) => json!({ "ok": true, "n": n }),
        Err(e) => json!({ "ok": false, "error": e.kind().to_string() }),
    }
}
pub(crate) fn read_import(f: &Path) -> Option<Value> {
    let t = std::fs::read_to_string(f).ok()?;
    store::check_file(serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()?)
}
/// pass: null = pick a file; a string = the password for the file picked before; "skip" = without logins
pub(crate) async fn do_import(pass: Value) -> Value {
    if pass.is_null() {
        let Some(f) = pick_file(false).await else {
            return json!({ "ok": false });
        };
        with(|c| c.import_file = Some(f));
    }
    let Some(d) = with(|c| c.import_file.clone()).and_then(|f| read_import(&f)) else {
        return json!({ "ok": false, "error": "format" });
    };
    let has_secrets = d.get("secrets").is_some_and(|s| !s.is_null());
    if has_secrets && pass.is_null() {
        return json!({ "needPass": true, "logins": "" });
    }
    let mut logins = vec![];
    if has_secrets && pass.as_str() != Some("skip") {
        let (bx, p) = (
            d["secrets"].clone(),
            pass.as_str().unwrap_or("").to_string(),
        );
        let Some(s) = tokio::task::spawn_blocking(move || secrets::open(&bx, &p))
            .await
            .ok()
            .flatten()
        else {
            return json!({ "ok": false, "error": "pass" });
        };
        logins = s["logins"].as_array().cloned().unwrap_or_default();
    }
    let cat = tr("cat.new", &[]);
    let (added, updated, restore) = with(|c| {
        c.import_file = None;
        c.gen += 1;
        let (a, u) = store::apply_import(&mut c.st, &d, &cat, now_ms());
        let r = store::logins_to_restore(&mut c.st, &logins, now_ms());
        (a, u, r)
    });
    apply_scale();
    let stored = restore
        .iter()
        .filter(|(id, u, p)| store_cred(id, u, p))
        .count();
    save();
    json!({ "ok": true, "added": added, "updated": updated, "logins": stored })
}
