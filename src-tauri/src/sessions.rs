//! Saved logins and Riot Client sign-ins: the encrypted files in sessions/ and creds/, reading,
//! writing and re-sealing them.

use super::*;

// ---------- encrypted files ----------

/// sessions/<id>.bin – an id that isn't one can't point anywhere else (no "..", no folders)
/// autofill.ps1 saves a picture of the Riot Client window when it can't find the login form
/// (for an issue report). They may show a Riot ID: gone after 3 days.
pub(crate) fn clean_debug_pictures() {
    let dir = std::env::temp_dir().join("rift-switch-debug");
    // the login script's log is appended at every login, so it never gets 3 days old: kept small
    trim_log(&dir.join("autofill.log"), 256_000);
    let Ok(list) = std::fs::read_dir(&dir) else {
        return;
    };
    for e in list.flatten() {
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age.as_secs() > 3 * 86_400);
        if old {
            let _ = std::fs::remove_file(e.path());
        }
    }
}
pub(crate) fn session_file(id: &str) -> PathBuf {
    data().join("sessions").join(format!("{}.bin", safe_id(id)))
}
pub(crate) fn cred_file(id: &str) -> PathBuf {
    data().join("creds").join(format!("{}.bin", safe_id(id)))
}
/// An account's mastery history: one JSON line per reading that changed something.
pub(crate) fn mastery_file(id: &str) -> PathBuf {
    data()
        .join("mastery")
        .join(format!("{}.jsonl", safe_id(id)))
}
pub(crate) fn append_mastery(id: &str, line: &Value) {
    use std::io::Write;
    let f = mastery_file(id);
    if let Some(dir) = f.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let r = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&f)
        .and_then(|mut file| writeln!(file, "{line}"));
    if let Err(e) = r {
        log_error("mastery", &format!("history not written: {e}"));
    }
}
/// The mastery history of one account (oldest first); broken lines are skipped.
pub(crate) fn read_mastery(id: &str) -> Vec<Value> {
    std::fs::read_to_string(mastery_file(id))
        .map(|t| {
            t.lines()
                .filter_map(|l| serde_json::from_str::<Value>(l).ok())
                .filter(Value::is_object)
                .collect()
        })
        .unwrap_or_default()
}
pub(crate) fn safe_id(id: &str) -> &str {
    if is_id(id) {
        id
    } else {
        "invalid"
    }
}
pub(crate) fn write_secret(file: &Path, text: &str) -> bool {
    let Some(b) = secrets::encrypt_local(text.as_bytes()) else {
        return false;
    };
    store::write_atomic(file, &b).is_ok()
}
/// Files of the old Electron version ("v10", key in its "Local State" file) are re-encrypted
/// with DPAPI once, so deleting that leftover file can never lose a login.
pub(crate) fn migrate_secrets() {
    let mut files = vec![data().join("keycheck.bin")];
    for dir in ["creds", "sessions"] {
        files.extend(
            std::fs::read_dir(data().join(dir))
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path()),
        );
    }
    for f in files {
        let Ok(b) = std::fs::read(&f) else { continue };
        if !secrets::is_legacy(&b) {
            continue;
        }
        match secrets::decrypt_local(data(), &b).and_then(|p| secrets::encrypt_local(&p)) {
            Some(n) => {
                if let Err(e) = store::write_atomic(&f, &n) {
                    log_error("migrate", &format!("{}: {e}", f.display()));
                }
            }
            None => log_error("migrate", &format!("cannot re-encrypt {}", f.display())),
        }
    }
}
pub(crate) fn read_secret(file: &Path) -> Option<String> {
    let b = std::fs::read(file).ok()?;
    String::from_utf8(secrets::decrypt_local(data(), &b)?).ok()
}

/// Canary: if it can't be decrypted on a later start, all saved logins/sessions are unreadable.
/// The canary: a file encrypted at the first start. Unreadable means Windows' key changed (another
/// user, a reset profile) – unless a saved sign-in or login is still readable, then only the canary
/// was damaged and is written again. A real break stays reported at every start until a sign-in
/// or login is saved again with the current key.
pub(crate) fn check_crypto() {
    let f = data().join("keycheck.bin");
    if !f.exists() {
        write_secret(&f, "rift-switch");
        with(|c| c.crypto_broken = false);
        return;
    }
    let mut broken = read_secret(&f).as_deref() != Some("rift-switch");
    if broken {
        let saved: Vec<PathBuf> = ["sessions", "creds"]
            .iter()
            .flat_map(|d| {
                std::fs::read_dir(data().join(d))
                    .into_iter()
                    .flatten()
                    .flatten()
            })
            .map(|e| e.path())
            .collect();
        if saved.is_empty() || saved.iter().any(|p| read_secret(p).is_some()) {
            broken = false;
            write_secret(&f, "rift-switch");
        } else {
            log_error(
                "crypto",
                "saved data was encrypted with a key this start cannot read",
            );
        }
    }
    with(|c| c.crypto_broken = broken);
}

/// Saves the Riot Client's session for this account – only a usable one: it must hold a
/// remembered login, and it must be this very account's (the files say so, else the client).
pub(crate) async fn store_session(id: &str) -> bool {
    let Some(here) = riot::sign_in_here() else {
        return false;
    };
    if !here.remembered {
        with(|c| c.no_persist = Some(id.to_string()));
        return false;
    }
    let owner = match here.owner {
        Some(o) => Some(o),
        None => riot::rc_login_state().await.subject,
    };
    let ok = owner.as_deref() == Some(id) && write_secret(&session_file(id), &here.json);
    if ok {
        mark_quick(id);
    }
    ok
}
/// Quick-Switch: can the saved sign-in of this account sign in by itself (no password typed)?
/// "ready": a "Stay signed in" copy that is this account's (or doesn't say whose), "none": no copy,
/// or one without "Stay signed in", or another account's; "broken": it can't be decrypted.
/// at: when the copy was last renewed (the app renews it every time the account is left).
/// Only the state is kept – never anything of the file's content.
pub(crate) fn quick_state(id: &str) -> (&'static str, Option<i64>) {
    let f = session_file(id);
    let at = std::fs::metadata(&f)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64);
    if at.is_none() {
        return ("none", None);
    }
    let Some(json) = read_secret(&f) else {
        return ("broken", at);
    };
    let mine = riot::session_owner(&json).is_none_or(|o| o == id);
    if riot::session_persisted(&json) && mine {
        ("ready", at)
    } else {
        ("none", at)
    }
}
/// Puts the Quick-Switch state on the account's tile.
pub(crate) fn mark_quick(id: &str) {
    if !is_id(id) {
        return;
    }
    let (state, at) = quick_state(id);
    with(|c| {
        if let Some(a) = c.st.account_mut(id) {
            a.insert("quick".into(), json!(state));
            a.insert("quickAt".into(), json!(at));
        }
    });
}
/// All accounts (at start and when the app is unlocked).
pub(crate) fn check_sessions() {
    let ids: Vec<String> = with(|c| {
        c.st.accounts
            .iter()
            .map(|a| str_of(a, "puuid").to_string())
            .collect()
    });
    for id in ids {
        mark_quick(&id);
    }
}
/// Before the Data folder is replaced or the clients are closed: the sign-in in it is saved for the
/// account it belongs to. The Riot Client renews it all the time – an older copy may not work any more.
pub(crate) fn save_sign_in_here(here: Option<riot::SignIn>, signed_in: Option<&str>) -> bool {
    let Some(here) = here else { return false };
    let Some(id) = ops::sign_in_of(here.remembered, here.owner.as_deref(), signed_in)
        .filter(|id| with(|c| c.st.has(id)))
    else {
        return false;
    };
    let ok = write_secret(&session_file(id), &here.json);
    if ok {
        mark_quick(id);
    } else {
        log_error("session", "the current sign-in could not be saved");
    }
    ok
}
pub(crate) fn sealed_on(c: &Core) -> bool {
    c.st.lock.as_ref().is_some_and(|l| l["sealLogins"] == true)
}
/// A login file's bytes: Windows DPAPI, and inside it (if turned on) sealed with the app password.
pub(crate) fn cred_bytes(text: &str) -> Option<Vec<u8>> {
    let (on, key) = with(|c| (sealed_on(c), c.login_key));
    let inner = match (on, key) {
        (false, _) => text.as_bytes().to_vec(),
        (true, Some(k)) => secrets::seal_bytes(&k, text.as_bytes()),
        (true, None) => return None, // can't happen while unlocked
    };
    secrets::encrypt_local(&inner)
}
pub(crate) fn write_cred_file(id: &str, text: &str) -> bool {
    cred_bytes(text).is_some_and(|b| store::write_atomic(&cred_file(id), &b).is_ok())
}
pub(crate) enum Cred {
    Missing,
    /// sealed with the app password and the app is locked
    Locked,
    Broken,
    Ok(String, String),
}
pub(crate) fn cred_state(id: &str) -> Cred {
    let Ok(b) = std::fs::read(cred_file(id)) else {
        return Cred::Missing;
    };
    let Some(inner) = secrets::decrypt_local(data(), &b) else {
        return Cred::Broken;
    };
    let plain = if secrets::is_sealed(&inner) {
        match with(|c| c.login_key) {
            Some(k) => match secrets::open_bytes(&k, &inner) {
                Some(p) => p,
                None => return Cred::Broken,
            },
            None => return Cred::Locked,
        }
    } else {
        inner
    };
    let Ok(v) = serde_json::from_slice::<Value>(&plain) else {
        return Cred::Broken;
    };
    match (v["u"].as_str(), v["p"].as_str()) {
        (Some(u), Some(p)) => Cred::Ok(u.into(), p.into()),
        _ => Cred::Broken,
    }
}
/// Every login file again, with the current setting and key (turning the seal on/off, new password).
/// All or nothing: first every file is encrypted and written next to the old one (".new"); only when
/// all of them made it are they swapped in. A failure leaves every old file as it was.
pub(crate) fn rewrite_creds(logins: &[(String, String, String)]) -> bool {
    let fresh = |id: &str| cred_file(id).with_extension("bin.new");
    let mut written: Vec<&str> = vec![];
    let mut ok = true;
    for (id, u, p) in logins {
        let done = cred_bytes(&json!({ "u": u, "p": p }).to_string())
            .is_some_and(|b| store::write_atomic(&fresh(id), &b).is_ok());
        if !done {
            ok = false;
            break;
        }
        written.push(id.as_str());
    }
    if !ok {
        for id in written {
            let _ = std::fs::remove_file(fresh(id));
        }
        log_error(
            "cred",
            "re-encrypting the logins failed – nothing was changed",
        );
        return false;
    }
    for id in written {
        if std::fs::rename(fresh(id), cred_file(id)).is_err() {
            log_error("cred", "a re-encrypted login could not replace the old one");
            ok = false;
        }
    }
    ok
}
pub(crate) fn all_creds() -> Vec<(String, String, String)> {
    let ids: Vec<String> = with(|c| {
        c.st.accounts
            .iter()
            .map(|a| str_of(a, "puuid").to_string())
            .collect()
    });
    ids.into_iter()
        .filter_map(|id| match cred_state(&id) {
            Cred::Ok(u, p) => Some((id, u, p)),
            _ => None,
        })
        .collect()
}

/// false: the file couldn't be written (encryption or disk) – the account keeps its old state
#[must_use]
pub(crate) fn store_cred(id: &str, u: &str, p: &str) -> bool {
    if !is_id(id) || !write_cred_file(id, &json!({ "u": u, "p": p }).to_string()) {
        log_error("cred", "a login could not be saved");
        return false;
    }
    with(|c| {
        if let Some(a) = c.st.account_mut(id) {
            a.insert("hasCred".into(), json!(true));
            a.insert("credBroken".into(), json!(false));
        }
    });
    true
}
pub(crate) fn load_cred(id: &str) -> Option<(String, String)> {
    match cred_state(id) {
        Cred::Ok(u, p) => Some((u, p)),
        _ => None,
    }
}
pub(crate) fn check_creds() {
    let ids: Vec<String> = with(|c| {
        c.st.accounts
            .iter()
            .map(|a| str_of(a, "puuid").to_string())
            .collect()
    });
    for id in ids {
        let state = cred_state(&id);
        let has = !matches!(state, Cred::Missing);
        let broken = matches!(state, Cred::Broken);
        if broken {
            log_error("cred", &format!("cannot decrypt login for {id}"));
        }
        with(|c| {
            if let Some(a) = c.st.account_mut(&id) {
                a.insert("hasCred".into(), json!(has));
                a.insert("credBroken".into(), json!(broken));
            }
        });
    }
}
/// Tiles whose list entry got lost are rebuilt from the encrypted files that still exist.
pub(crate) fn recover_orphans() {
    let mut ids = std::collections::BTreeSet::new();
    for dir in ["creds", "sessions"] {
        for e in std::fs::read_dir(data().join(dir))
            .into_iter()
            .flatten()
            .flatten()
        {
            if let Some(id) = e.file_name().to_string_lossy().strip_suffix(".bin") {
                if is_id(id) {
                    ids.insert(id.to_string());
                }
            }
        }
    }
    let mut changed = false;
    for id in ids {
        if with(|c| c.st.has(&id)) {
            continue;
        }
        let mut acc = obj(
            json!({ "puuid": id, "note": "", "addedAt": now_ms(), "gameName": "…", "tagLine": "", "needsInfo": true }),
        );
        if is_placeholder(&id) {
            let name =
                load_cred(&id).map_or("Gespeicherter Login".to_string(), |c| mask_login(&c.0)); // the window translates this marker
            acc.insert("placeholder".into(), json!(true));
            acc.insert("gameName".into(), json!(name));
            acc.remove("needsInfo");
        }
        with(|c| c.st.accounts.push(acc));
        changed = true;
    }
    if changed {
        save();
    }
}

pub(crate) fn move_file(from: &Path, to: &Path) {
    if from.exists() {
        let _ = std::fs::create_dir_all(to.parent().unwrap());
        let _ = std::fs::rename(from, to);
    }
}
/// Placeholder old_id turned out to be new_id.
pub(crate) fn resolve_placeholder(c: &mut Core, old_id: &str, new_id: &str) {
    let Some(oi) =
        c.st.accounts
            .iter()
            .position(|a| str_of(a, "puuid") == old_id)
    else {
        return;
    };
    if let Some(ri) =
        c.st.accounts
            .iter()
            .position(|a| str_of(a, "puuid") == new_id)
    {
        // already saved: keep the real tile, take over the login if it had none
        let old = c.st.accounts[oi].clone();
        let real = &mut c.st.accounts[ri];
        if !truthy(real.get("hasCred")) && truthy(old.get("hasCred")) {
            move_file(&cred_file(old_id), &cred_file(new_id));
            real.insert("hasCred".into(), json!(true));
        } else {
            let _ = std::fs::remove_file(cred_file(old_id));
        }
        if !truthy(real.get("note")) && truthy(old.get("note")) {
            real.insert("note".into(), old["note"].clone());
        }
        c.st.accounts.remove(oi);
    } else {
        move_file(&cred_file(old_id), &cred_file(new_id));
        move_file(&session_file(old_id), &session_file(new_id));
        let a = &mut c.st.accounts[oi];
        a.insert("puuid".into(), json!(new_id));
        a.remove("placeholder");
    }
    if c.st.active.as_deref() == Some(old_id) {
        c.st.active = Some(new_id.into());
    }
    if c.expecting.as_deref() == Some(old_id) {
        c.expecting = Some(new_id.into());
    }
}
pub(crate) fn upsert(acc: Obj) {
    let renamed = with(|c| {
        let r =
            c.st.account(str_of(&acc, "puuid"))
                .and_then(|p| accounts::rename_of(p, &acc));
        upsert_into(&mut c.st.accounts, acc, now_ms());
        r
    });
    // a Riot ID changed outside the app: the tile follows it, the window says so once
    if let Some((old, new)) = renamed {
        emit(
            "toast",
            json!({ "key": "acc.renamed", "vars": { "old": old, "new": new } }),
        );
    }
}
