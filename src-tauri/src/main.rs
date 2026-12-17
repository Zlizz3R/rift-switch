//! Rift Switch – background part. Keeps the tiles fresh while League runs, switches accounts,
//! and serves the window. In the tray there is no window (no WebView) at all: only this small
//! native process, which asks League a few questions every 15–60 seconds.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accounts;
mod alert;
mod aram_bench;
mod art;
mod augcards;
mod augtiers;
mod backup;
mod banner;
mod bench;
mod buffs;
mod builds;
mod cannons;
mod clip;
mod commands;
mod events;
mod gamecfg;
mod itemsets;
mod lanes;
mod live;
mod loadranks;
mod login;
mod matches;
mod menu;
mod ops;
mod overlay;
mod parties;
mod perf;
mod pnotes;
mod regions;
mod relic_eye;
mod relic_net;
mod relics;
mod riot;
mod scout;
mod screen;
mod secrets;
mod sessions;
mod settings;
mod shopnums;
mod skillhint;
mod spells;
mod store;
mod stream;
mod tabspells;
mod timers;
mod tray;
mod ults;
mod updater;
mod watcher;
mod waves;
mod winsys;

// the parts of the background part split off main.rs: everything in them is used here as if it
// stood here
use accounts::{
    is_id, is_placeholder, mask_login, num_of, parse_riot_id, str_of, truthy, upsert_into,
    valid_cred, Obj, RANK_QUEUES,
};
use backup::*;
use commands::*;
use login::*;
use riot::now_ms;
use scout::*;
use serde_json::{json, Value};
use sessions::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Duration;
use store::State;
use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Wry};
use tray::*;
use watcher::*;

// ---------- shared state ----------

#[derive(Clone, Default, PartialEq)]
struct Live {
    puuid: Option<String>,
    phase: Option<String>,
    client_up: bool,
    /// waiting times the client gave for queueing right now: [{ code, until }]
    waits: Vec<Value>,
    /// the account the Riot Client is signed in to – normally the same as League's
    rc: Option<String>,
}

struct Core {
    st: State,
    mh: matches::Matches,
    live: Live,
    pending_add: bool,
    pending_cred: Option<(String, String)>, // login typed in the "add" form, kept until League says whose it is
    login: Value,                           // auto-login progress shown in the overlay
    sw: Value, // steps of the login in progress { id, n, steps, step, detail }
    login_token: u64,
    busy: bool,
    expecting: Option<String>, // account we just switched to
    locked: bool,
    crypto_broken: bool,
    save_error: Option<String>,
    /// hashes of the last written accounts.json and the last state sent (no full copies kept)
    last_saved: u64,
    last_pushed: u64,
    last_rank_sweep: i64,
    /// when the other own accounts' match lists were read last (every 30 minutes: the client sends
    /// all 200 games each time, and they can't have played here meanwhile)
    history_at: HashMap<String, i64>,
    last_profile_at: i64,
    gen: u64, // bumped by switch/add: results of a tick that started before are thrown away
    ticking: bool,
    play_token: u64,
    play_line: &'static str,
    fetching_ranks: bool,
    unlock_fails: u32,
    import_file: Option<PathBuf>,
    accepting: bool,
    quitting: bool,
    tray_key: String,
    jump_key: String,
    after_load_switch: Option<String>,
    failed_games: HashMap<String, u8>,
    expecting_since: i64,
    /// accounts.json couldn't be read at start: never write it (that would empty the real file)
    read_only: bool,
    /// signed in without "Stay signed in": nothing to save until the next login
    no_persist: Option<String>,
    /// logins sealed with the app password: their key, only while unlocked
    login_key: Option<secrets::Key>,
    /// "Load" running: { step, n, done, total, since } – every Load button shows the same progress
    loading: Value,
}

impl Core {
    fn new(st: State, mh: matches::Matches, read_only: bool) -> Core {
        let st_locked = st.lock.is_some();
        Core {
            st,
            mh,
            live: Live::default(),
            pending_add: false,
            pending_cred: None,
            login: Value::Null,
            sw: Value::Null,
            login_token: 0,
            busy: false,
            expecting: None,
            locked: st_locked,
            crypto_broken: false,
            save_error: None,
            last_saved: 0,
            last_pushed: 0,
            last_rank_sweep: 0,
            history_at: HashMap::new(),
            last_profile_at: 0,
            gen: 0,
            ticking: false,
            play_token: 0,
            play_line: "live",
            fetching_ranks: false,
            unlock_fails: 0,
            import_file: None,
            accepting: false,
            quitting: false,
            tray_key: String::new(),
            jump_key: String::new(),
            after_load_switch: None,
            failed_games: HashMap::new(),
            loading: Value::Null,
            expecting_since: 0,
            read_only,
            no_persist: None,
            login_key: None,
        }
    }
}

static CORE: OnceLock<Mutex<Core>> = OnceLock::new();
static APP: OnceLock<AppHandle> = OnceLock::new();
static DATA: OnceLock<PathBuf> = OnceLock::new();
static TRAY: Mutex<Option<TrayIcon>> = Mutex::new(None);
static KICK: tokio::sync::Notify = tokio::sync::Notify::const_new();
static SOON: Mutex<bool> = Mutex::new(false);
static EVENTS: OnceLock<tokio::sync::mpsc::UnboundedSender<events::Event>> = OnceLock::new();
static UNLOCKING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
const APP_ID: &str = "com.zlizz3r.riftswitch";

fn core() -> MutexGuard<'static, Core> {
    CORE.get()
        .expect("core")
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}
fn with<R>(f: impl FnOnce(&mut Core) -> R) -> R {
    f(&mut core())
}
fn app() -> &'static AppHandle {
    APP.get().expect("app")
}
fn data() -> &'static Path {
    DATA.get().expect("data")
}
fn test_mode() -> bool {
    std::env::var_os("RS_DATA").is_some()
}
/// The app run from a project's own build folder (cargo's target\release or target\debug): the
/// developer's PC. The recording for teaching the detection exists only there – its switch too
/// (user 2026-12-11: "only for me"); an installed copy never shows nor records it.
fn dev_build() -> bool {
    static DEV: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *DEV.get_or_init(|| std::env::current_exe().is_ok_and(|e| dev_path(&e)))
}
fn dev_path(exe: &Path) -> bool {
    let parts: Vec<String> = exe
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
        .collect();
    parts
        .windows(2)
        .any(|w| w[0] == "target" && (w[1] == "release" || w[1] == "debug"))
}
fn shot_mode() -> bool {
    std::env::var_os("RS_SHOT").is_some()
}
fn tr(key: &str, vars: &[(&str, &str)]) -> String {
    let lang = with(|c| c.st.lang());
    menu::tr(&lang, key, vars)
}
async fn sleep(ms: u64) {
    tokio::time::sleep(Duration::from_millis(ms)).await
}
fn obj(v: Value) -> Obj {
    v.as_object().cloned().unwrap_or_default()
}

fn log_error(place: &str, e: &str) {
    use std::io::Write;
    let file = data().join("error.log");
    trim_log(&file, 1_000_000);
    let line = format!("{} {place}: {e}\n", now_ms());
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&file)
    {
        let _ = f.write_all(line.as_bytes());
    }
}
/// Live's loading, round by round (scout.log, at most 400 KB): when a game's players came, how long
/// their match lists, game details and timelines took, what the client refused, when all was done.
/// No names – game ids and counts only. Read it after a game to tune the pace.
fn scout_log(line: &str) {
    use std::io::Write;
    let file = data().join("scout.log");
    trim_log(&file, 400_000);
    let start = scout(|s| s.started_at);
    let rel = if start > 0 {
        format!(" +{:.1}s", (now_ms() - start) as f64 / 1000.0)
    } else {
        String::new()
    };
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&file)
    {
        let _ = writeln!(f, "{}{rel} {line}", now_ms());
    }
}
/// A log over `max` bytes keeps only its newer half (whole lines).
fn trim_log(file: &Path, max: u64) {
    if std::fs::metadata(file).map_or(0, |m| m.len()) <= max {
        return;
    }
    let Ok(b) = std::fs::read(file) else { return };
    let from = b.len() - (max / 2) as usize;
    let start = b[from..]
        .iter()
        .position(|c| *c == b'\n')
        .map_or(from, |i| from + i + 1);
    let _ = store::write_atomic(file, &b[start..]);
}

// ---------- window + state push ----------

fn window() -> Option<WebviewWindow> {
    app().get_webview_window("main")
}
fn win_shown() -> bool {
    window().is_some_and(|w| w.is_visible().unwrap_or(false))
}
/// To the main window only: `emit` on a window goes to every window, and the overlays need none of
/// the accounts' state (review 16.12.2026; `overlay_may` keeps account data out of them too).
fn emit(ev: &str, payload: Value) {
    if window().is_some() {
        let _ = app().emit_to("main", ev, payload);
    }
}

fn snapshot(c: &Core) -> Value {
    let version = env!("CARGO_PKG_VERSION");
    if c.locked {
        let s = &c.st.settings;
        return json!({ "locked": true, "hasLock": true, "accounts": [], "categories": [], "active": null,
            "settings": { "lang": s.get("lang"), "theme": s.get("theme"), "uiScale": s.get("uiScale"), "tile": null },
            "live": { "clientUp": false }, "version": version, "update": updater::get() });
    }
    // LP history can be long: the profile window asks for it when it opens
    let accounts: Vec<Value> =
        c.st.accounts
            .iter()
            .map(|a| {
                let mut a = a.clone();
                let n = a
                    .remove("history")
                    .and_then(|h| h.as_array().map(Vec::len))
                    .unwrap_or(0);
                // the collection page asks for owned champions / skins / shards itself
                if let Some(at) = a.remove("coll").and_then(|c| c.get("at").cloned()) {
                    a.insert("collAt".into(), at);
                }
                // the same for every champion's mastery (the mastery page asks for it)
                if let Some(at) = a.remove("mast").and_then(|m| m.get("at").cloned()) {
                    a.insert("mastAt".into(), at);
                }
                a.insert("historyLen".into(), json!(n));
                // the LP per game (the match history asks for it): only how many
                let lp = a
                    .remove("lpGames")
                    .and_then(|m| m.as_object().map(|m| m.len()))
                    .unwrap_or(0);
                a.insert("lpLen".into(), json!(lp));
                Value::Object(a)
            })
            .collect();
    let mut o = c.st.to_json();
    let m = o.as_object_mut().unwrap();
    m.remove("lock");
    m.insert("accounts".into(), Value::Array(accounts));
    m.insert("hasLock".into(), json!(c.st.lock.is_some()));
    m.insert("sealLogins".into(), json!(sealed_on(c)));
    m.insert("live".into(), json!({ "puuid": c.live.puuid, "phase": c.live.phase, "clientUp": c.live.client_up, "waits": c.live.waits, "rc": c.live.rc, "vanguard": riot::vanguard_bad() }));
    m.insert("pendingAdd".into(), json!(c.pending_add));
    m.insert("busy".into(), json!(c.busy));
    m.insert("login".into(), c.login.clone());
    m.insert("switching".into(), c.sw.clone());
    m.insert("loading".into(), c.loading.clone());
    m.insert("saveError".into(), json!(c.save_error));
    m.insert("cryptoBroken".into(), json!(c.crypto_broken));
    m.insert("version".into(), json!(version));
    m.insert("devBuild".into(), json!(dev_build()));
    m.insert("regions".into(), regions::to_json());
    m.insert("update".into(), updater::get());
    o
}

/// A 64-bit fingerprint of a text: "did it change?" without keeping the text
fn text_hash(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}
/// Sends the state to the window – only when it's open and something changed.
fn push() {
    if !win_shown() && !shot_mode() {
        return;
    }
    let s = with(|c| {
        let s = snapshot(c);
        let key = text_hash(&s.to_string());
        if key == c.last_pushed {
            return None;
        }
        c.last_pushed = key;
        Some(s)
    });
    if let Some(s) = s {
        emit("state", s);
    }
}
fn set_login(l: Value) {
    with(|c| {
        // a failed typed login ends the steps screen (the failure box takes over)
        if l["stage"] == "failed" {
            c.sw = Value::Null;
        }
        c.login = l
    });
    push();
}

// ---------- the steps screen of a login ----------
// close (save the sign-in, close League) -> client (Riot Client starts) -> signin -> play -> launch
fn sw_start(id: &str, steps: &[&str]) {
    with(|c| {
        let n = c.sw["n"].as_u64().unwrap_or(0) + 1;
        c.sw = json!({ "id": id, "n": n, "steps": steps, "step": steps[0], "detail": "" });
    });
    push();
}
/// Moves on to `step` (never back); detail = a finer word for the step ("typing", "verify").
fn sw_step(step: &str, detail: &str) {
    let changed = with(|c| {
        let Some(steps) = c.sw["steps"].as_array() else {
            return false;
        };
        let pos = |s: &str| steps.iter().position(|x| x == s);
        let (Some(new), Some(cur)) = (pos(step), c.sw["step"].as_str().and_then(pos)) else {
            return false;
        };
        if new < cur || (new == cur && c.sw["detail"] == detail) {
            return false;
        }
        c.sw["step"] = json!(step);
        c.sw["detail"] = json!(detail);
        true
    });
    if changed {
        push();
    }
}
/// League is up: show everything ticked for a moment, then close the screen.
fn sw_done() {
    let n = with(|c| {
        if c.sw.is_null() {
            return None;
        }
        c.sw["step"] = json!("done");
        c.sw["n"].as_u64()
    });
    let Some(n) = n else { return };
    push();
    tauri::async_runtime::spawn(async move {
        sleep(1800).await;
        if with(|c| {
            let same = c.sw["n"].as_u64() == Some(n) && c.sw["step"] == "done";
            if same {
                c.sw = Value::Null;
            }
            same
        }) {
            push();
        }
    });
}
fn sw_clear() {
    if with(|c| std::mem::replace(&mut c.sw, Value::Null) != Value::Null) {
        push();
    }
}

/// One save at a time, in order: whoever holds it reads the state and writes it, so a later save
/// always writes newer data. The disk (fsync, a rename a virus scanner holds up) is waited for
/// outside the app's state – every other request goes on meanwhile.
static SAVING: Mutex<()> = Mutex::new(());

/// Writes accounts.json only when something really changed, and refreshes the tray then.
fn save() {
    let changed = {
        let _one = SAVING.lock().unwrap_or_else(|e| e.into_inner());
        let job = with(|c| {
            if c.read_only {
                c.save_error = Some("accounts.json unreadable".into());
                return None;
            }
            let text = c.st.to_json().to_string();
            let key = text_hash(&text);
            if key == c.last_saved {
                c.save_error = None;
                return None;
            }
            Some((text, key))
        });
        match job {
            None => false,
            Some((text, key)) => {
                let r = store::write_atomic(&data().join("accounts.json"), text.as_bytes());
                let (ok, log) = with(|c| match r {
                    Ok(()) => {
                        c.last_saved = key;
                        c.save_error = None;
                        (true, None)
                    }
                    Err(e) => {
                        let msg = e.kind().to_string();
                        let new = c.save_error.as_deref() != Some(msg.as_str());
                        c.save_error = Some(msg);
                        (false, new.then(|| e.to_string()))
                    }
                });
                if let Some(l) = log {
                    log_error("save", &l);
                }
                ok
            }
        }
    };
    if changed {
        update_tray();
    }
    push();
}

// ---------- the one command the window calls ----------

const LOCK_FREE: [&str; 3] = ["get-state", "unlock", "win"];

/// What the overlays' pages may call (bench.js: its box, and the switches of its menu) – nothing else,
/// but that also while the app is locked: no account data goes out, and the benchmarks couldn't be
/// moved or changed then (review 2026-12-12).
fn overlay_may(ch: &str, args: &[Value]) -> bool {
    match ch {
        // the viewer's window (watch.html): the room's id and which game this PC plays, nothing of the accounts
        "bench-box" | "alert-box" | "stream-me" => true,
        "set-setting" => matches!(
            args.first().and_then(Value::as_str),
            Some(
                "benchLayout"
                    | "benchCs"
                    | "benchGold"
                    | "benchKda"
                    | "benchKp"
                    | "benchAlerts"
                    | "benchTrinket"
                    | "benchFancy"
                    | "benchVs"
                    | "objTimers"
                    | "cannons"
                    | "buffBanner"
            )
        ),
        _ => false,
    }
}

#[tauri::command]
async fn call(window: tauri::Window, ch: String, args: Vec<Value>) -> Value {
    if window.label() != "main" {
        return if overlay_may(&ch, &args) {
            dispatch(&ch, args).await
        } else {
            Value::Null
        };
    }
    // while locked the window gets no account data and every action except unlocking is refused
    if with(|c| c.locked) && !LOCK_FREE.contains(&ch.as_str()) {
        return Value::Null;
    }
    dispatch(&ch, args).await
}

// ---------- start ----------

fn main() {
    let data_dir = std::env::var_os("RS_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("rift-switch")
        });
    let _ = std::fs::create_dir_all(&data_dir);
    let _ = DATA.set(data_dir.clone());
    // panic = "abort" ends the app at once: the hook writes where and why to error.log first, so a
    // crash shows up in the diagnostics file instead of vanishing
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_default();
        let at = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        let thread = std::thread::current();
        log_error(
            "panic",
            &ops::panic_line(thread.name().unwrap_or("?"), &at, &msg),
        );
        // a password copied within the last 30 s must not stay behind (COPIED is never held long)
        if let Ok(mut c) = COPIED.try_lock() {
            if let Some(seq) = c.take() {
                winsys::clear_clipboard_if(seq);
            }
        }
        default_hook(info);
    }));

    // the servers of the League installs, before the accounts' regions are read
    regions::load_installed(&riot::league_dir_list());
    let (st, read_only) = match store::read_state(&data_dir.join("accounts.json")) {
        store::Loaded::Ok(st) => (st, false),
        store::Loaded::Damaged(st, e) => {
            log_error("load", &e);
            (st, false)
        }
        store::Loaded::Unreadable(e) => {
            log_error("load", &e);
            (store::normalize(Value::Null), true)
        }
    };
    if !test_mode() {
        winsys::set_app_id(APP_ID);
    }
    // test helper: RS_TOAST shows the "match found" notification once (is it really shown?)
    if test_mode() && std::env::var_os("RS_TOAST").is_some() {
        let r = winsys::toast(APP_ID, "Match found!", "Rift Switch – notification test");
        let _ = std::fs::write(
            data_dir.join("toast-test.txt"),
            r.join().unwrap_or_default(),
        );
    }
    updater::set_dir(data_dir.join("updates"));
    let _ = CORE.set(Mutex::new(Core::new(
        st,
        matches::Matches::load(&data_dir),
        read_only,
    )));

    let mut builder = tauri::Builder::default();
    if !test_mode() {
        // only one copy may work on the data folder; a second start hands over its arguments
        builder = builder.plugin(tauri_plugin_single_instance::init(|_app, argv, _cwd| {
            switch_from_outside(&argv)
        }));
    }
    let app = builder
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![call])
        .setup(|app| {
            let _ = APP.set(app.handle().clone());
            if let Ok(res) = app.path().resource_dir() {
                riot::set_scripts_dir(res.join("scripts"));
            }
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            let _ = EVENTS.set(tx);
            tauri::async_runtime::spawn(async move {
                while let Some(ev) = rx.recv().await {
                    on_lcu_event(ev);
                }
            });
            let argv: Vec<String> = std::env::args().collect();
            // started with Windows and "stay in the tray" on (or an old --hidden entry): no window
            // at all until the tray icon is clicked
            let quiet = argv.iter().any(|a| a == "--hidden")
                || (argv.iter().any(|a| a == "--autostart")
                    && with(|c| c.st.set_bool("startMinimized")));
            if shot_mode() || !quiet {
                create_window();
            }
            if !shot_mode() {
                if let Err(e) = create_tray(app.handle()) {
                    log_error("tray", &e.to_string());
                }
            }
            apply_autostart();
            migrate_secrets();
            clean_debug_pictures();
            check_crypto();
            recover_orphans();
            check_creds();
            check_sessions();
            save();
            update_tray();
            // test copies: RS_TRAY_AFTER=<s> sends the window to the tray after that time
            if let Some(secs) = std::env::var("RS_TRAY_AFTER")
                .ok()
                .filter(|_| test_mode())
                .and_then(|v| v.parse::<u64>().ok())
            {
                tauri::async_runtime::spawn(async move {
                    sleep(secs * 1000).await;
                    to_tray();
                });
            }
            tauri::async_runtime::spawn(tick_loop());
            tauri::async_runtime::spawn(scout_loop());
            tauri::async_runtime::spawn(winsys::memory_loop());
            tauri::async_runtime::spawn(auto_load_loop());
            // counterstats.net is no longer read (Riot's policies): its old cache goes
            let _ = std::fs::remove_file(data().join("counters.json"));
            tauri::async_runtime::spawn(async {
                sleep(90_000).await;
                if now_ms() - lanes::built_at(data()) > lanes::STALE_MS {
                    lanes_rebuild();
                }
            });
            // once: the role quest's item for the games stored before it was kept – read from the
            // raw archive on a thread of its own (no lock while reading), then filled in
            tauri::async_runtime::spawn(async {
                sleep(60_000).await;
                rq_backfill();
            });
            tauri::async_runtime::spawn(accept_loop());
            updater::init(push, || with(|c| c.st.set_bool("updateCheck")));
            if with(|c| menu::switch_arg(&argv, &c.st)).is_some() {
                switch_from_outside(&argv);
            }
            Ok(())
        })
        .on_window_event(|w, ev| {
            // Alt+F4 / closing from the taskbar ends the app; the tray button destroys the window instead
            if let tauri::WindowEvent::CloseRequested { .. } = ev {
                if w.label() == "main" {
                    quit();
                }
            }
            // a minute without the focus: the window keeps little memory (behind a game)
            if let tauri::WindowEvent::Focused(f) = ev {
                if w.label() == "main" {
                    crate::tray::focus_changed(*f);
                }
            }
            // where the window is: kept for the next time it opens
            if matches!(
                ev,
                tauri::WindowEvent::Moved(_) | tauri::WindowEvent::Resized(_)
            ) && w.label() == "main"
            {
                crate::tray::geo_changed();
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building Rift Switch");

    app.run(|_app, ev| {
        if let tauri::RunEvent::ExitRequested { api, code, .. } = ev {
            // the last window closed because it went to the tray: keep running there
            if code.is_none() && !with(|c| c.quitting) && !shot_mode() {
                api.prevent_exit();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    //! The background part's own state handling, without a window: the encrypted login files,
    //! what the window gets to see, and a saved login turning into its real account.
    //! (One test: the app has one shared state.)
    use super::*;

    /// The overlays' pages: their own switches, nothing else (also while the app is locked)
    #[test]
    fn overlays_may_call_little() {
        assert!(overlay_may("bench-box", &[]) && overlay_may("alert-box", &[]));
        for k in ["benchLayout", "benchFancy", "objTimers", "cannons"] {
            assert!(overlay_may("set-setting", &[json!(k), json!(true)]), "{k}");
        }
        assert!(!overlay_may(
            "set-setting",
            &[json!("autostart"), json!(true)]
        ));
        for ch in ["get-state", "switch", "remove", "unlock"] {
            assert!(!overlay_may(ch, &[]), "{ch}");
        }
    }

    #[test]
    fn only_a_build_of_the_project_is_the_developers() {
        assert!(dev_path(Path::new(
            r"C:\Users\x\Projekte\Rift-Switch\src-tauri\target\release\rift-switch.exe"
        )));
        assert!(dev_path(Path::new(
            r"D:\code\rs\src-tauri\Target\Debug\rift-switch.exe"
        )));
        assert!(!dev_path(Path::new(
            r"C:\Users\x\AppData\Local\Rift Switch\rift-switch.exe"
        )));
        assert!(!dev_path(Path::new(
            r"C:\Program Files\Rift Switch\rift-switch.exe"
        )));
    }

    #[test]
    fn a_game_ending_reads_the_history() {
        assert!(super::after_game(Some("InProgress"), "EndOfGame"));
        assert!(super::after_game(Some("EndOfGame"), "Lobby"));
        assert!(super::after_game(Some("WaitingForStats"), "None"));
        assert!(!super::after_game(Some("Lobby"), "Matchmaking"));
        assert!(!super::after_game(None, "EndOfGame"));
        assert!(!super::after_game(Some("ChampSelect"), "Lobby"));
    }

    const P1: &str = "11111111-1111-1111-1111-111111111111";
    const P2: &str = "22222222-2222-2222-2222-222222222222";

    #[test]
    fn logins_snapshot_and_placeholders() {
        let dir = std::env::temp_dir().join(format!("rs-main-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let _ = DATA.set(dir.clone());
        let st = store::normalize(json!({
            "accounts": [{ "puuid": P1, "gameName": "A", "history": [{ "t": 1 }, { "t": 2 }] },
                         { "puuid": format!("new-{P2}"), "placeholder": true, "gameName": "x•••", "note": "duo" }] }));
        let _ = CORE.set(Mutex::new(Core::new(
            st,
            matches::Matches::load(&dir),
            false,
        )));

        // a login file: plain DPAPI, then readable
        assert!(store_cred(P1, "user", "Müller€"));
        assert!(matches!(cred_state(P1), Cred::Ok(ref u, ref p) if u == "user" && p == "Müller€"));
        assert!(matches!(cred_state(P2), Cred::Missing));
        std::fs::write(cred_file(P2), b"garbage").unwrap();
        assert!(matches!(cred_state(P2), Cred::Broken));
        let _ = std::fs::remove_file(cred_file(P2));

        // the sign-in in the Riot Client's folder is saved for the account it belongs to – also while
        // the client is closed and whatever account was used last
        let yaml = |sub: &str| {
            use base64::{engine::general_purpose as b64, Engine};
            let id = b64::URL_SAFE_NO_PAD.encode(json!({ "sub": sub }).to_string());
            let y = format!("psl:\n  authorization:\n    riot-client:\n      id_token: \"h.{id}.s\"\n      refresh_token: \"r\"\n");
            json!({ "v": 1, "files": { "RiotGamesPrivateSettings.yaml": b64::STANDARD.encode(y) } })
                .to_string()
        };
        let here = |sub: &str| {
            let json = yaml(sub);
            Some(riot::SignIn {
                remembered: riot::session_persisted(&json),
                owner: riot::session_owner(&json),
                json,
            })
        };
        with(|c| c.st.active = Some(P2.into()));
        assert!(save_sign_in_here(here(P1), None));
        assert_eq!(read_secret(&session_file(P1)), Some(yaml(P1)));
        // Quick-Switch: the tile says so; a copy without "Stay signed in" or of another account doesn't count
        assert_eq!(
            with(|c| c.st.account(P1).unwrap()["quick"].clone()),
            json!("ready")
        );
        assert!(with(|c| c.st.account(P1).unwrap()["quickAt"].as_i64()).is_some_and(|t| t > 0));
        assert_eq!(quick_state(P2), ("none", None));
        write_secret(&session_file(P2), &yaml(P1));
        assert_eq!(quick_state(P2).0, "none");
        // signed in without "Stay signed in": no refresh token
        let unremembered = {
            use base64::{engine::general_purpose as b64, Engine};
            let y = "psl:
  authorization:
    riot-client:
      refresh_token: null
";
            json!({ "v": 1, "files": { "RiotGamesPrivateSettings.yaml": b64::STANDARD.encode(y) } })
                .to_string()
        };
        write_secret(&session_file(P2), &unremembered);
        assert_eq!(quick_state(P2).0, "none");
        std::fs::write(session_file(P2), b"not encrypted").unwrap();
        assert_eq!(quick_state(P2).0, "broken");
        let _ = std::fs::remove_file(session_file(P2));
        // an account the app doesn't know, or nothing there: no file
        assert!(!save_sign_in_here(here(P2), None));
        assert!(!session_file(P2).exists());
        assert!(!save_sign_in_here(None, Some(P1)));
        with(|c| c.st.active = None);
        let _ = std::fs::remove_file(session_file(P1));

        // sealed with the app password: unreadable without the key ("locked"), readable with it
        let ks = secrets::new_key_salt();
        let key = secrets::login_key("1234", &ks).unwrap();
        with(|c| {
            c.st.lock = Some(json!({ "salt": "", "hash": "", "ksalt": ks, "sealLogins": true }));
            c.login_key = Some(key);
        });
        let logins = all_creds();
        assert!(rewrite_creds(&logins));
        assert!(secrets::is_sealed(
            &secrets::decrypt_local(&dir, &std::fs::read(cred_file(P1)).unwrap()).unwrap()
        ));
        with(|c| c.login_key = None);
        assert!(matches!(cred_state(P1), Cred::Locked));
        check_creds();
        assert_eq!(
            with(|c| c.st.account(P1).unwrap()["credBroken"].clone()),
            json!(false),
            "locked is not broken"
        );
        assert!(!write_cred_file(P1, "{}"), "no writing without the key");
        with(|c| c.login_key = Some(key));
        assert_eq!(load_cred(P1), Some(("user".into(), "Müller€".into())));
        // unsealed again
        with(|c| c.st.lock = Some(json!({ "salt": "", "hash": "" })));
        assert!(rewrite_creds(&all_creds()));
        with(|c| c.login_key = None);
        assert_eq!(load_cred(P1), Some(("user".into(), "Müller€".into())));
        // all or nothing: re-sealing that can't happen (no key) leaves the old file as it was
        let before = std::fs::read(cred_file(P1)).unwrap();
        with(|c| c.st.lock = Some(json!({ "salt": "", "hash": "", "sealLogins": true })));
        assert!(!rewrite_creds(&[(
            P1.to_string(),
            "user".into(),
            "Müller€".into()
        )]));
        assert_eq!(std::fs::read(cred_file(P1)).unwrap(), before);
        assert!(!cred_file(P1).with_extension("bin.new").exists());
        with(|c| c.st.lock = Some(json!({ "salt": "", "hash": "" })));

        // what the window gets: no LP history list (only its length), no lock hash
        let snap = with(|c| snapshot(c));
        assert_eq!(snap["accounts"][0]["historyLen"], 2);
        assert!(snap["accounts"][0].get("history").is_none());
        assert!(snap.get("lock").is_none());
        assert_eq!(snap["hasLock"], true);
        // locked: nothing about the accounts
        with(|c| c.locked = true);
        let snap = with(|c| snapshot(c));
        assert_eq!(snap["accounts"], json!([]));
        assert_eq!(snap["locked"], true);
        with(|c| c.locked = false);

        // a saved login turns out to be an account: tile, login and note move over
        let old = format!("new-{P2}");
        assert!(store_cred(&old, "u2", "p2"));
        with(|c| {
            c.st.active = Some(old.clone());
            resolve_placeholder(c, &old, P2);
        });
        let (acc, active) = with(|c| (c.st.account(P2).cloned(), c.st.active.clone()));
        let acc = acc.expect("moved to its real id");
        assert!(acc.get("placeholder").is_none());
        assert_eq!(active.as_deref(), Some(P2));
        assert_eq!(load_cred(P2), Some(("u2".into(), "p2".into())));
        assert!(!cred_file(&old).exists());
        // ... and into an account that is already a tile: the tile stays, gets the login and the note
        let old2 = format!(
            "new-{}",
            "3".repeat(36)
                .chars()
                .enumerate()
                .map(|(i, c)| if [8, 13, 18, 23].contains(&i) { '-' } else { c })
                .collect::<String>()
        );
        with(|c| {
            c.st.accounts.push(
                json!({ "puuid": old2, "placeholder": true, "note": "main", "hasCred": true })
                    .as_object()
                    .unwrap()
                    .clone(),
            )
        });
        with(|c| {
            c.st.account_mut(P1)
                .unwrap()
                .insert("hasCred".into(), json!(false))
        });
        let _ = std::fs::remove_file(cred_file(P1));
        assert!(store_cred(&old2, "u3", "p3"));
        with(|c| {
            c.st.account_mut(P1)
                .unwrap()
                .insert("hasCred".into(), json!(false))
        });
        with(|c| resolve_placeholder(c, &old2, P1));
        assert_eq!(with(|c| c.st.accounts.len()), 2, "no second tile");
        assert_eq!(with(|c| c.st.account(P1).unwrap()["note"].clone()), "main");
        assert_eq!(load_cred(P1), Some(("u3".into(), "p3".into())));

        // the canary file
        check_crypto();
        assert!(!with(|c| c.crypto_broken));
        // only the canary damaged, the logins still readable: written again, nothing reported
        std::fs::write(dir.join("keycheck.bin"), b"not dpapi").unwrap();
        check_crypto();
        assert!(
            !with(|c| c.crypto_broken),
            "a damaged canary alone is no broken key"
        );
        assert_eq!(
            read_secret(&dir.join("keycheck.bin")).as_deref(),
            Some("rift-switch")
        );
        // nothing readable any more: reported – and still at the next start
        for d in ["sessions", "creds"] {
            for e in std::fs::read_dir(dir.join(d))
                .into_iter()
                .flatten()
                .flatten()
            {
                std::fs::write(e.path(), b"other key").unwrap();
            }
        }
        std::fs::write(dir.join("keycheck.bin"), b"not dpapi").unwrap();
        check_crypto();
        assert!(
            with(|c| c.crypto_broken),
            "a key this start can't read is reported"
        );
        check_crypto();
        assert!(with(|c| c.crypto_broken), "and stays reported");
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn file_names_only_from_real_ids() {
        for bad in ["../../evil", "a\\b", "C:\\x", "", "new-..\\..\\x"] {
            assert_eq!(safe_id(bad), "invalid", "{bad}");
        }
        assert_eq!(safe_id(P1), P1);
    }
}
