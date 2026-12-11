//! Logging in: auto-login, auto "Play" and the account actions (switch, add, remove …).

use super::*;

// ---------- auto-login ----------

pub(crate) const AUTOFILL_ERR: [&str; 6] = [
    "noform",
    "nowindow",
    "nofocus",
    "lostfocus",
    "badinput",
    "error",
];

/// Waits for the Riot Client; if it shows the login screen, types the login.
/// settle_ms: how long the client must stay signed out before typing.
/// since: the client was restarted then – only type into a window started after it.
pub(crate) async fn auto_login(
    u: String,
    p: String,
    name: String,
    settle_ms: i64,
    since: Option<i64>,
) {
    let token = with(|c| {
        c.login_token += 1;
        c.login_token
    });
    let alive = || with(|c| c.login_token == token);
    set_login(json!({ "name": name, "stage": "wait" }));
    let t0 = now_ms();
    let (mut signed_out_since, mut typed_at): (Option<i64>, Option<i64>) = (None, None);
    let (mut tries, mut shown) = (0u32, false);
    while alive() && now_ms() - t0 < 120_000 {
        let st = riot::rc_login_state().await;
        if !alive() {
            return;
        }
        if st.subject.is_some() {
            set_login(Value::Null);
            return;
        }
        // the Riot Client hasn't come up after 20 s (started to the tray, slow first start): open it
        if !st.up && !shown && now_ms() - t0 > 20_000 {
            shown = true;
            riot::show_riot_client();
        }
        if st.up {
            sw_step("signin", "");
            let since_out = *signed_out_since.get_or_insert(now_ms());
            if typed_at.is_none() && now_ms() - since_out >= settle_ms {
                set_login(json!({ "name": name, "stage": "typing" }));
                sw_step("signin", "typing");
                let r = riot::autofill(&u, &p, since).await;
                if !alive() {
                    return;
                }
                // window not there / not in front / form not drawn yet (first start, still loading):
                // bring the Riot Client up and try again – up to three times before giving up
                if matches!(r.as_str(), "nowindow" | "nofocus" | "noform") && tries < 3 {
                    tries += 1;
                    riot::show_riot_client();
                    set_login(json!({ "name": name, "stage": "wait" }));
                    sw_step("signin", "");
                    sleep(3000).await;
                    continue;
                }
                if r != "ok" && r != "ok-nopersist" {
                    let k = if AUTOFILL_ERR.contains(&r.as_str()) {
                        r.as_str()
                    } else {
                        "error"
                    };
                    return set_login(
                        json!({ "name": name, "stage": "failed", "msgKey": format!("af.{k}") }),
                    );
                }
                if r == "ok-nopersist" {
                    log_error("autofill", "\"Stay signed in\" could not be ticked");
                    emit("toast", json!("login.noPersist"));
                }
                typed_at = Some(now_ms());
                set_login(json!({ "name": name, "stage": "verify" }));
                sw_step("signin", "verify");
            }
            if let Some(t) = typed_at {
                if with(|c| c.login["stage"] == "verify") && now_ms() - t > 10_000 {
                    set_login(json!({ "name": name, "stage": "check" }));
                }
            }
        }
        sleep(1200).await;
    }
    if alive() {
        set_login(json!({ "name": name, "stage": "failed", "msgKey": "m.timeout" }));
    }
}

// ---------- auto "Play" ----------
// After a switch the Riot Client sometimes stops on its home screen (always after a typed
// login). Once it is signed in and League hasn't started, press Play for the user.

pub(crate) fn pl_of(a: Option<&Obj>) -> &'static str {
    if a.is_some_and(|a| str_of(a, "region") == "PBE") {
        "pbe"
    } else {
        "live"
    }
}
pub(crate) async fn auto_play(pl: &'static str) {
    auto_play_kept(pl, None).await;
}
/// kept: the account whose sign-in was left in place for this start (`ops::keep_sign_in`). Should the
/// client come up as another one after all, the normal login follows.
pub(crate) async fn auto_play_kept(pl: &'static str, kept: Option<String>) {
    let token = with(|c| {
        c.play_line = pl;
        c.play_token += 1;
        c.play_token
    });
    let alive = || with(|c| c.play_token == token);
    let t0 = now_ms();
    let (mut signed_in_since, mut presses, mut checked): (Option<i64>, u32, bool) =
        (None, 0, false);
    let mut reopened = false;
    // an update in the Riot Client extends the wait (up to 30 minutes)
    let mut deadline = t0 + 180_000;
    while alive() && now_ms() < deadline {
        let st = riot::rc_login_state().await;
        if st.up && st.subject.is_none() {
            sw_step("signin", "");
        }
        if let Some(subject) = st.subject {
            if ops::kept_wrong(kept.as_deref(), &subject) {
                log_error(
                    "login",
                    "the sign-in left in place was another account's – logging in the normal way",
                );
                return switch_after_all(kept.unwrap_or_default());
            }
            signed_in_since.get_or_insert(now_ms());
            sw_step("play", "");
            // once per login: which platform is this account on? (PBE1 = PBE account)
            if !checked {
                let rc = riot::rc_account().await;
                if !alive() {
                    return;
                }
                if let Some(rc) = rc.filter(|r| !r.region.is_empty()) {
                    checked = true;
                    let changed = with(|c| {
                        let id = if c.st.has(&subject) {
                            Some(subject.clone())
                        } else {
                            c.expecting.clone()
                        };
                        match id.and_then(|id| c.st.account_mut(&id)) {
                            Some(a) if str_of(a, "region") != rc.region => {
                                a.insert("region".into(), json!(rc.region));
                                true
                            }
                            _ => false,
                        }
                    });
                    if changed {
                        save();
                    }
                    if rc.region == "PBE" && with(|c| c.play_line) != "pbe" {
                        // close live League if the client started it, start PBE instead
                        with(|c| c.play_line = "pbe");
                        if riot::league_running() && riot::patchline() != "pbe" {
                            riot::close_league_only().await;
                        }
                        if riot::dismiss_pbe_dialog().await != "closed" {
                            sleep(800).await;
                        }
                        // PBE waiting for an update: the loop below waits and presses Play after it
                        if riot::patch_state("pbe").await.is_none_or(|p| p.ready) {
                            riot::press_play("pbe").await;
                        }
                        tauri::async_runtime::spawn(async {
                            sleep(2500).await;
                            riot::dismiss_pbe_dialog().await;
                        });
                        presses += 1;
                        signed_in_since = Some(now_ms());
                    }
                }
            }
            if riot::league_running() {
                // a League left over from another account (the Riot Client was signed in anew
                // while it ran): close just League, the Play below starts it for this account
                if !reopened {
                    let lol = riot::current_account()
                        .await
                        .map(|a| str_of(&a, "puuid").to_string());
                    let busy = riot::gameflow_phase()
                        .await
                        .is_some_and(|p| RISKY_PHASES.contains(&p.as_str()));
                    if !busy && lol.as_deref().is_some_and(|l| l != subject) {
                        reopened = true;
                        log_error(
                            "play",
                            "League ran for another account than the Riot Client – restarted",
                        );
                        riot::close_league_only().await;
                        presses = 0;
                        continue;
                    }
                }
                sw_done();
                return;
            }
            if !with(|c| c.st.set_bool("autoPlay")) {
                if checked {
                    sw_clear();
                    return;
                }
            } else if let Some(ps) = match riot::patch_state(with(|c| c.play_line)).await {
                Some(ps) if !ps.ready => Some(ps),
                // older Riot Clients: any running download counts as "updating"
                None if riot::updating().await => Some(riot::PatchState {
                    ready: false,
                    pct: None,
                }),
                _ => None,
            } {
                // League is updating (or waits for an update): Play only works afterwards – no
                // pressing meanwhile, the steps say so (with the progress)
                sw_step("play", "update");
                with(|c| c.sw["pct"] = json!(ps.pct.map(|p| p.round())));
                push();
                deadline = deadline.max((now_ms() + 120_000).min(t0 + 1_800_000));
                signed_in_since = Some(now_ms());
            } else if presses == 0 || now_ms() - signed_in_since.unwrap_or(0) > 12_000 {
                // give the client a moment to start League by itself; then press again
                if presses >= 3 {
                    sw_clear();
                    return;
                }
                sw_step("play", "");
                // right after a login the client often answers "not ready" for a few seconds:
                // only a press it accepted counts (a refused one is tried again within a second)
                if riot::press_play(with(|c| c.play_line)).await {
                    presses += 1;
                    signed_in_since = Some(now_ms());
                    sw_step("launch", "");
                }
            }
        } else {
            signed_in_since = None;
        }
        sleep(if presses > 0 { 1500 } else { 700 }).await;
    }
}

// ---------- actions ----------

pub(crate) async fn save_active_before_leaving() -> bool {
    with(|c| c.gen += 1);
    // leave lobby / queue first, otherwise the new account often still "sits" in the old lobby
    if riot::leave_lobby().await {
        sleep(1200).await;
    }
    // also with the Riot Client closed: the files say whose sign-in they are
    let signed_in = riot::rc_login_state().await.subject;
    save_sign_in_here(riot::sign_in_here(), signed_in.as_deref());
    if !riot::close_clients().await {
        return false;
    }
    // the client may write its newest tokens on exit: keep that copy too
    save_sign_in_here(riot::sign_in_here(), signed_in.as_deref());
    true
}

pub(crate) fn err_key(k: &str) -> Value {
    json!({ "ok": false, "errorKey": k })
}

pub(crate) async fn with_busy<F: std::future::Future<Output = Value>>(f: F) -> Value {
    if with(|c| std::mem::replace(&mut c.busy, true)) {
        return err_key("m.busy");
    }
    push();
    let r = f.await;
    with(|c| c.busy = false);
    push();
    r
}

/// Is the Riot Client's own sign-in already this account's? (Asks the files, so also while it is closed.)
pub(crate) fn signed_in_here(id: &str) -> bool {
    if is_placeholder(id) {
        return false; // a saved login: nobody knows yet whose it is
    }
    let active = with(|c| c.st.active.clone());
    riot::sign_in_here()
        .is_some_and(|s| ops::keep_sign_in(id, s.remembered, s.owner.as_deref(), active.as_deref()))
}
/// The sign-in that was left in place turned out to be another account's: swap it after all.
pub(crate) fn switch_after_all(id: String) {
    tauri::async_runtime::spawn(async move {
        let r = with_busy(switch_to(id, false)).await;
        if let Some(k) = r["errorKey"].as_str() {
            emit("toast", json!({ "key": k, "err": true }));
        }
    });
}
pub(crate) type Answer = std::pin::Pin<Box<dyn std::future::Future<Output = Value> + Send>>;
/// may_keep: leave the Riot Client's sign-in alone if it is this account's already.
/// (Boxed: it can start itself again through auto_play_kept and switch_after_all.)
pub(crate) fn switch_to(id: String, may_keep: bool) -> Answer {
    Box::pin(do_switch(id, may_keep))
}
pub(crate) async fn do_switch(id: String, may_keep: bool) -> Value {
    if !is_id(&id) {
        return json!({ "ok": false });
    }
    let acc = with(|c| c.st.account(&id).cloned());
    let session = read_secret(&session_file(&id));
    let cred = load_cred(&id);
    let kept = may_keep && signed_in_here(&id);
    if !kept && session.is_none() && cred.is_none() {
        return err_key(
            if acc.as_ref().is_some_and(|a| truthy(a.get("credBroken"))) {
                "m.credBroken"
            } else {
                "m.noSession"
            },
        );
    }
    with(|c| {
        c.login_token += 1;
        c.login = Value::Null;
    });
    let name = |cred: &(String, String)| {
        acc.as_ref()
            .map_or(cred.0.clone(), |a| str_of(a, "gameName").to_string())
    };
    let pl = pl_of(acc.as_ref());

    // a copy the Riot Client signs in with by itself (older copies don't name their account)
    let good_copy = session.as_deref().is_some_and(|s| {
        riot::session_persisted(s) && riot::session_owner(s).as_deref() == Some(id.as_str())
    });

    // a full restart is only needed when another account is signed in
    let rc = riot::rc_login_state().await;
    if rc.subject.as_deref() == Some(id.as_str()) && riot::league_running() {
        let lol = riot::current_account().await;
        if lol.is_some_and(|a| str_of(&a, "puuid") == id) {
            // everything is open as this account already: nothing to close, nothing to start
            with(|c| c.st.active = Some(id.clone()));
            save();
            return json!({ "ok": true, "fast": "open" });
        }
        // League of another account (or one that doesn't answer): close just League, not the sign-in
        if !riot::gameflow_phase()
            .await
            .is_some_and(|p| RISKY_PHASES.contains(&p.as_str()))
        {
            riot::close_league_only().await;
        }
    }
    if rc.up && !riot::league_running() {
        if rc.subject.as_deref() == Some(id.as_str()) {
            // already signed in as this account, League just isn't open: only press Play
            sw_start(&id, &["play", "launch"]);
            with(|c| {
                c.gen += 1;
                c.st.active = Some(id.clone());
            });
            save();
            let rca = riot::rc_account().await;
            let line = if rca.is_some_and(|r| r.region == "PBE") || pl == "pbe" {
                "pbe"
            } else {
                "live"
            };
            // the client may still be busy for a moment: try again until it takes the press
            tauri::async_runtime::spawn(async move {
                for _ in 0..20 {
                    if riot::league_running() {
                        return sw_done();
                    }
                    if riot::press_play(line).await {
                        sw_step("launch", "");
                        // League's window shows up a few seconds later
                        for _ in 0..60 {
                            if riot::league_running() {
                                return sw_done();
                            }
                            sleep(1000).await;
                        }
                        return sw_clear();
                    }
                    sleep(700).await;
                }
                sw_clear();
            });
            return json!({ "ok": true, "fast": "play" });
        }
        // signed out with a good copy at hand: swap it in below – a typed login may ask for a code.
        // Unless this very login was just tried: then the copy didn't help, the password is typed
        let tried = with(|c| c.expecting.as_deref() == Some(id.as_str()));
        if rc.subject.is_none() && (kept || tried || !good_copy) {
            if let Some(cr) = &cred {
                // login screen already open and we have the password: type it straight in
                sw_start(&id, &["signin", "play", "launch"]);
                with(|c| {
                    c.gen += 1;
                    c.st.active = Some(id.clone());
                    c.expecting = Some(id.clone());
                    c.expecting_since = now_ms();
                    c.live = Live::default();
                });
                save();
                tauri::async_runtime::spawn(auto_login(
                    cr.0.clone(),
                    cr.1.clone(),
                    name(cr),
                    // the client may just be starting and about to sign in by itself
                    ops::settle_ms(kept, false),
                    None,
                ));
                tauri::async_runtime::spawn(auto_play_kept(pl, kept.then(|| id.clone())));
                return json!({ "ok": true, "fast": "login" });
            }
        }
    }
    // nothing to start League with: say so before anything is closed
    if !riot::riot_client_found() {
        return err_key("m.noRiotClient");
    }
    let mut steps = vec!["close", "client", "signin", "play", "launch"];
    if kept && riot::running_riot_processes().is_empty() {
        steps.remove(0);
    }
    sw_start(&id, &steps);
    if !save_active_before_leaving().await {
        sw_clear();
        return err_key("m.closeFailed");
    }
    // looked at again: closing the client may have changed its files
    let kept = kept && signed_in_here(&id);
    let restored = match &session {
        // already the right sign-in, and newer than any copy: hands off
        _ if kept => true,
        Some(s) => riot::restore_session(s),
        None if cred.is_some() => {
            riot::clear_session();
            true
        }
        None => false,
    };
    // the sign-in couldn't be put back: with a password it is typed instead, else say so
    if !restored && cred.is_none() {
        sw_clear();
        return err_key("m.restoreFailed");
    }
    let copy_in = !kept && restored && session.is_some();
    with(|c| {
        c.st.active = Some(id.clone());
        c.expecting = Some(id.clone());
        c.expecting_since = now_ms();
        c.live = Live::default();
    });
    save();
    let started = now_ms();
    if !riot::launch_league(pl) {
        sw_clear();
        return err_key("m.noRiotClient");
    }
    sw_step("client", "");
    if let Some(cr) = &cred {
        tauri::async_runtime::spawn(auto_login(
            cr.0.clone(),
            cr.1.clone(),
            name(cr),
            ops::settle_ms(kept || (copy_in && good_copy), copy_in),
            Some(started),
        ));
    }
    tauri::async_runtime::spawn(auto_play_kept(pl, kept.then(|| id.clone())));
    if kept {
        json!({ "ok": true, "fast": "kept" })
    } else {
        json!({ "ok": true })
    }
}

pub(crate) async fn do_add_new(c_in: Value) -> Value {
    let cred = valid_cred(&c_in);
    with(|c| {
        c.login_token += 1;
        c.login = Value::Null;
    });
    if !save_active_before_leaving().await {
        return err_key("m.closeFailed");
    }
    riot::clear_session();
    let keep = c_in.get("save") != Some(&json!(false)); // "save" unticked: type it once, keep nothing
    with(|c| {
        c.st.active = None;
        c.live = Live::default();
        c.pending_add = true;
        c.pending_cred = if keep { cred.clone() } else { None };
    });
    save();
    let started = now_ms();
    if !riot::launch_league("live") {
        with(|c| c.pending_add = false);
        return err_key("m.noRiotClient");
    }
    if let Some((u, p)) = cred {
        tauri::async_runtime::spawn(auto_login(u.clone(), p, u, 1500, Some(started)));
    }
    tauri::async_runtime::spawn(auto_play("live"));
    json!({ "ok": true })
}

/// Save a login for later – nothing is closed or logged in now.
/// Save an account for later – nothing is closed or logged in now. With a login (+ optional Riot ID
/// or profile link), or only a Riot ID / profile link: then the tile shows ranks, and switching to it
/// works once you have logged in to it by hand (the app keeps that sign-in).
pub(crate) async fn do_add_saved(c_in: Value) -> Value {
    with(|c| c.gen += 1);
    let cred = valid_cred(&c_in);
    let half = !c_in["u"].as_str().unwrap_or("").trim().is_empty()
        || !c_in["p"].as_str().unwrap_or("").is_empty();
    let rid = c_in["riotId"].as_str().unwrap_or("").trim().to_string();
    if cred.is_none() && (half || rid.is_empty()) {
        return err_key("m.fill");
    }
    let (mut gn, mut tl) = (String::new(), String::new());
    if !rid.is_empty() {
        let Some((g, t)) = accounts::parse_profile_link(&rid).or_else(|| parse_riot_id(&rid))
        else {
            return err_key("m.riotIdFormat");
        };
        gn = g;
        tl = t;
    }
    // already a tile with that Riot ID?
    let existing = with(|c| {
        c.st.accounts
            .iter()
            .find(|a| {
                str_of(a, "gameName").eq_ignore_ascii_case(&gn)
                    && str_of(a, "tagLine").eq_ignore_ascii_case(&tl)
                    && !gn.is_empty()
            })
            .map(|a| str_of(a, "puuid").to_string())
    });
    if let (Some(id), None) = (&existing, &cred) {
        return json!({ "ok": true, "existed": true, "puuid": id });
    }
    let hit = if gn.is_empty() {
        None
    } else {
        riot::lookup_riot_id(&gn, &tl).await
    };
    let id = match &hit {
        _ if existing.is_some() && hit.is_none() => existing.clone().unwrap(),
        Some(h) => {
            let id = str_of(h, "puuid").to_string();
            upsert(h.clone());
            with(|c| {
                if c.live.puuid.as_deref() == Some(id.as_str()) {
                    c.st.active = Some(id.clone());
                }
            });
            id
        }
        None => {
            let id = format!("new-{}", uuid4());
            let name = if gn.is_empty() {
                mask_login(&cred.as_ref().map(|c| c.0.clone()).unwrap_or_default())
            } else {
                gn.clone()
            };
            upsert(obj(
                json!({ "puuid": id, "placeholder": true, "gameName": name, "tagLine": tl }),
            ));
            id
        }
    };
    let saved = cred.as_ref().is_none_or(|(u, p)| store_cred(&id, u, p));
    save();
    if !saved {
        return err_key("m.credSaveFailed");
    }
    json!({ "ok": true, "found": hit.is_some(), "riotId": !gn.is_empty(), "noLogin": cred.is_none(), "puuid": id })
}

pub(crate) fn uuid4() -> String {
    use rand::RngCore;
    let mut b = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut b);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

pub(crate) async fn do_set_cred(id: String, c_in: Value) -> Value {
    let Some(a) = with(|c| c.st.account(&id).cloned()) else {
        return err_key("m.userMissing");
    };
    let u = c_in["u"].as_str().unwrap_or("").trim().to_string();
    if u.is_empty() {
        return err_key("m.userMissing");
    }
    let mut p = c_in["p"].as_str().unwrap_or("").to_string();
    if p.is_empty() {
        if let Some(old) = load_cred(&id) {
            p = old.1;
        }
    }
    if p.is_empty() {
        return err_key("m.passMissing");
    }
    // Riot ID for a saved account that had none yet
    let rid = if truthy(a.get("placeholder")) && !truthy(a.get("tagLine")) {
        c_in["riotId"].as_str().unwrap_or("").trim().to_string()
    } else {
        String::new()
    };
    let m = if rid.is_empty() {
        None
    } else {
        parse_riot_id(&rid)
    };
    if !rid.is_empty() && m.is_none() {
        return err_key("m.riotIdFormat");
    }
    if !store_cred(&id, &u, &p) {
        return err_key("m.credSaveFailed");
    }
    let mut found = false;
    if let Some((gn, tl)) = m {
        with(|c| c.gen += 1);
        match riot::lookup_riot_id(&gn, &tl).await {
            Some(hit) if with(|c| c.st.has(&id)) => {
                let hid = str_of(&hit, "puuid").to_string();
                with(|c| resolve_placeholder(c, &id, &hid));
                mark_quick(&hid);
                upsert(hit);
                found = true;
            }
            _ => with(|c| {
                if let Some(a) = c.st.account_mut(&id) {
                    a.insert("gameName".into(), json!(gn));
                    a.insert("tagLine".into(), json!(tl));
                }
            }),
        }
    }
    save();
    json!({ "ok": true, "found": found })
}

pub(crate) async fn do_tool(what: String) -> Value {
    let rc = riot::rc_dir();
    match what.as_str() {
        // closing tools keep the newest sign-in of the current account first (like a switch)
        "closeAll" => json!({ "ok": save_active_before_leaving().await }),
        // a Vanguard error in League (VAN 193 …) fixed without restarting the PC: Vanguard's service
        // restarted, then League anew – the Riot Client stays signed in (tried 2026-12-11: a game
        // that hung on its way out went with the service, the next League connected)
        "fixVanguard" => {
            log_error(
                "vanguard",
                "fixing a Vanguard error: its service restarted, League anew",
            );
            let pl = riot::patchline();
            let fixed = riot::restart_vanguard().await;
            riot::quit_league().await;
            riot::set_vanguard_bad(false);
            push();
            // Play in the Riot Client (it may need a moment); not up: started with League
            let mut started = false;
            for _ in 0..5 {
                if riot::press_play(pl).await {
                    started = true;
                    break;
                }
                sleep(1000).await;
            }
            if !started {
                started = riot::launch_league(pl);
            }
            json!({ "ok": fixed && started })
        }
        "restart" => {
            // a Vanguard error in League now (VAN 193 and the like): its service is restarted too
            let vanguard = riot::vanguard_error().await;
            if !save_active_before_leaving().await {
                return json!({ "ok": false });
            }
            if vanguard {
                log_error(
                    "restart",
                    "League showed a Vanguard error – Vanguard's service restarted",
                );
                riot::restart_vanguard().await;
            }
            let pl = with(|c| {
                pl_of(
                    c.st.active
                        .clone()
                        .and_then(|a| c.st.account(&a).cloned())
                        .as_ref(),
                )
            });
            if !riot::launch_league(pl) {
                return json!({ "ok": false });
            }
            tauri::async_runtime::spawn(auto_play(pl));
            json!({ "ok": true })
        }
        "clearCache" => {
            // only the Riot Client's web cache and logs – never its Data folder (the sign-in)
            if !save_active_before_leaving().await {
                return json!({ "ok": false });
            }
            for d in ["HttpCache", "Logs"] {
                let _ = std::fs::remove_dir_all(rc.join(d));
            }
            json!({ "ok": true })
        }
        "openLogs" => {
            let logs = rc.join("Logs");
            json!({ "ok": logs.exists() && open_path(&logs.to_string_lossy()) })
        }
        "openData" => json!({ "ok": open_path(&data().to_string_lossy()) }),
        // League's window only, built anew from the client's state: the cure for a lobby out of
        // step (the others search, you don't; no accept button) or a stuck champ select ("Something
        // went wrong") – lobby, queue and champ select go on. Not in a running game.
        "reloadUx" => {
            if game_on() {
                return json!({ "ok": false, "why": "inGame" });
            }
            let ok = riot::lcu_json("/riotclient/kill-and-restart-ux", "POST", &json!({}))
                .await
                .is_some();
            json!({ "ok": ok })
        }
        _ => json!({ "ok": false }),
    }
}

pub(crate) fn open_path(target: &str) -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let w: Vec<u16> = target.encode_utf16().chain(Some(0)).collect();
    let op: Vec<u16> = "open".encode_utf16().chain(Some(0)).collect();
    let r = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(op.as_ptr()),
            PCWSTR(w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    r.0 as isize > 32
}
pub(crate) const SUPPORT_URL: &str = "https://buymeacoffee.com/zlizz3r";
