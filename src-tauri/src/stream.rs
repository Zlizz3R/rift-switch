//! Streaming the game to up to three friends, straight from this PC (Tools › Stream).
//!
//! The work is in the crate `rs-stream` (`src-tauri/stream`): capture of the game window only, the GPU's encoder
//! (AV1, else H.264 at most 3840 wide), a room code on the PeerJS server, WebRTC to the viewers, and a bit rate that
//! follows their connections. This module starts and ends it, finds the game between games, tells the room which
//! game this PC plays (so an opponent in it sees nothing), and opens the viewer's window (`watch.html`).
//!
//! The game's sound goes with it (setting `streamSound`, on the Stream page, switchable while streaming): only
//! League's own process, so Discord, music and the microphone stay out (`rs_stream::sound`).
//!
//! Off until "Start stream": no server connection, no open port, no encoder. Nothing is logged about rooms or
//! viewers – no codes, no addresses.

use super::*;
use rs_stream::cap::{self, End, Opts, Pipeline, Sink, Target};
use rs_stream::net::{self, GameTag, HostCfg, Note};
use rs_stream::Shared;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

/// The most, in Mbit/s: the whole ultra-wide picture in AV1, H.264's smaller one (the rate follows the line).
const AV1_MBPS: u32 = 20;
const H264_MBPS: u32 = 16;

struct Running {
    host: net::Host,
    shared: Arc<Shared>,
    codec: &'static str,
    since: i64,
    state: Arc<Mutex<Side>>,
}

/// What the capture thread and the room say, for the window.
#[derive(Default)]
struct Side {
    open: bool,
    failed: bool,
    size: Option<(u32, u32)>,
    capture_error: bool,
    /// The game's sound can't be taken (Windows older than 10 2004, or no sound device).
    sound_error: bool,
}

static RUN: Mutex<Option<Running>> = Mutex::new(None);

fn run_lock() -> std::sync::MutexGuard<'static, Option<Running>> {
    RUN.lock().unwrap_or_else(|e| e.into_inner())
}

/// "stream-start": opens a room and starts looking for the game. { ok, why? } and the state.
pub async fn start() -> Value {
    if run_lock().is_some() {
        return state();
    }
    // which encoder: AV1 if the GPU has one, else H.264
    let av1 = tokio::task::spawn_blocking(|| {
        cap::init().ok()?;
        if cap::encoders(true).is_ok_and(|v| !v.is_empty()) {
            Some(true)
        } else if cap::encoders(false).is_ok_and(|v| !v.is_empty()) {
            Some(false)
        } else {
            None
        }
    })
    .await
    .ok()
    .flatten();
    let Some(av1) = av1 else {
        return json!({ "ok": false, "why": "encoder" });
    };
    let mbps = if av1 { AV1_MBPS } else { H264_MBPS };
    let shared = Arc::new(Shared::default());
    shared
        .sound
        .store(with(|c| c.st.set_bool("streamSound")), Ordering::Relaxed);
    let side = Arc::new(Mutex::new(Side::default()));
    let note = {
        let side = side.clone();
        Box::new(move |n: Note| {
            let mut s = side.lock().unwrap_or_else(|e| e.into_inner());
            match n {
                Note::Open => {
                    s.open = true;
                    s.failed = false;
                }
                Note::Failed(e) => {
                    s.failed = true;
                    log_error("stream", &e);
                }
                Note::Rates(_) => return,
                _ => {}
            }
            drop(s);
            emit("stream-changed", Value::Null);
        })
    };
    let cfg = HostCfg {
        av1,
        mbps,
        bwe: false,
        need_status: true,
    };
    let sh = shared.clone();
    let host = match tokio::task::spawn_blocking(move || net::Host::start(cfg, sh, note)).await {
        Ok(Ok(h)) => h,
        Ok(Err(e)) => {
            log_error("stream", &format!("room: {e}"));
            return json!({ "ok": false, "why": "net" });
        }
        Err(_) => return json!({ "ok": false, "why": "net" }),
    };
    {
        let (shared, side, tx) = (shared.clone(), side.clone(), host.tx.clone());
        std::thread::spawn(move || capture(av1, mbps, shared, side, tx));
    }
    {
        let (shared, side, tx) = (shared.clone(), side.clone(), host.tx.clone());
        std::thread::spawn(move || sound(shared, side, tx));
    }
    {
        let shared = shared.clone();
        tauri::async_runtime::spawn(async move { follow_game(shared).await });
    }
    *run_lock() = Some(Running {
        host,
        shared,
        codec: if av1 { "AV1" } else { "H.264" },
        since: now_ms(),
        state: side,
    });
    state()
}

/// "stream-stop": the viewers are told, the room closes, the encoder stops.
pub async fn stop() -> Value {
    let r = run_lock().take();
    if let Some(r) = r {
        r.shared.stop.store(true, Ordering::Relaxed);
        let _ = tokio::task::spawn_blocking(move || r.host.finish()).await;
    }
    state()
}

/// "stream-kick": sends a viewer away (it can come back with the code; a new stream gives a new code).
pub fn kick(id: u32) -> Value {
    if let Some(r) = run_lock().as_ref() {
        r.host.kick(id);
    }
    Value::Null
}

/// The setting `streamSound` changed: a running stream follows at once.
pub fn set_sound(on: bool) {
    if let Some(r) = run_lock().as_ref() {
        r.shared.sound.store(on, Ordering::Relaxed);
    }
    emit("stream-changed", Value::Null);
}

/// "stream-state": what the Tools card shows.
pub fn state() -> Value {
    let g = run_lock();
    let Some(r) = g.as_ref() else {
        return json!({ "on": false });
    };
    let s = r.state.lock().unwrap_or_else(|e| e.into_inner());
    let viewers: Vec<Value> = r
        .shared
        .list
        .lock()
        .map(|l| {
            l.iter()
                .map(|v| {
                    json!({ "id": v.id, "live": v.live, "hidden": v.hidden,
                        "secs": v.since.map(|t| t.elapsed().as_secs()), "rtt": v.rtt_ms,
                        "loss": v.loss.map(|x| (x * 1000.0).round() / 10.0) })
                })
                .collect()
        })
        .unwrap_or_default();
    json!({
        "on": true,
        "ok": true,
        "code": net::show_code(&r.host.code),
        "open": s.open,
        "failed": s.failed,
        "direct": r.host.reflexive,
        "live": r.shared.live.load(Ordering::Relaxed),
        "captureError": s.capture_error,
        "soundError": s.sound_error,
        "codec": r.codec,
        "size": s.size.map(|(w, h)| format!("{w}×{h}")),
        "mbps": (r.shared.bitrate.load(Ordering::Relaxed) as f64 / 1e5).round() / 10.0,
        "since": r.since,
        "viewers": viewers,
    })
}

/// Sends the encoded frames to the room.
struct ToRoom(std::sync::mpsc::Sender<net::Cmd>);

impl Sink for ToRoom {
    fn frame(&mut self, data: Vec<u8>, key: bool, _ts: i64) {
        let _ = self.0.send(net::Cmd::Frame(net::Frame {
            data: data.into(),
            key,
        }));
    }
}

/// The capture thread: waits for the game window, streams it until it closes, waits for the next game.
fn capture(
    av1: bool,
    mbps: u32,
    shared: Arc<Shared>,
    side: Arc<Mutex<Side>>,
    tx: std::sync::mpsc::Sender<net::Cmd>,
) {
    if cap::init().is_err() {
        return;
    }
    let opts = Opts {
        av1,
        mbps,
        ..Opts::default()
    };
    let set = |f: &dyn Fn(&mut Side)| {
        f(&mut side.lock().unwrap_or_else(|e| e.into_inner()));
        emit("stream-changed", Value::Null);
    };
    let mut sink = ToRoom(tx);
    let mut fails = 0u32;
    while !shared.stop.load(Ordering::Relaxed) {
        let Some(h) = cap::game_window() else {
            std::thread::sleep(Duration::from_millis(1000));
            continue;
        };
        // start at the rate the viewers' connections allow
        let mut o = opts.clone();
        let now = shared.bitrate.load(Ordering::Relaxed);
        if now > 0 {
            o.mbps = now.div_ceil(1_000_000).min(mbps);
        }
        let mut p = match Pipeline::new(Target::Window(h), &o) {
            Ok(p) => p,
            Err(e) => {
                fails += 1;
                if fails == 1 {
                    log_error("stream capture", &e.to_string());
                }
                set(&|s| s.capture_error = true);
                std::thread::sleep(Duration::from_millis(3000));
                continue;
            }
        };
        let size = p.info.out;
        set(&|s| {
            s.size = Some(size);
            s.capture_error = false;
        });
        shared.live.store(true, Ordering::Relaxed);
        shared.want_key.store(true, Ordering::Relaxed);
        let end = p.run(&mut sink, &shared);
        shared.live.store(false, Ordering::Relaxed);
        drop(p);
        match end {
            Ok(End::Resized) => fails = 0,
            Ok(_) => {
                fails = 0;
                set(&|s| s.size = None);
            }
            Err(e) => {
                fails += 1;
                if fails == 1 {
                    log_error("stream capture", &e.to_string());
                }
                std::thread::sleep(Duration::from_millis(1000));
            }
        }
    }
}

/// The sound thread: while the sound is on and the game window open, League's own sound to the room.
fn sound(shared: Arc<Shared>, side: Arc<Mutex<Side>>, tx: std::sync::mpsc::Sender<net::Cmd>) {
    use rs_stream::sound as snd;
    use std::cell::Cell;
    use std::time::Instant;
    if cap::init().is_err() {
        return;
    }
    let stop = || shared.stop.load(Ordering::Relaxed);
    let on = || shared.sound.load(Ordering::Relaxed);
    let mut fails = 0u32;
    while !stop() {
        let game = on()
            .then(cap::game_window)
            .flatten()
            .and_then(|h| Some((h, snd::window_pid(h)?)));
        let Some((h, pid)) = game else {
            std::thread::sleep(Duration::from_millis(500));
            continue;
        };
        // the window is looked for once a second (a new game is a new process)
        let seen = Cell::new(Instant::now());
        let go = || {
            if stop() || !on() {
                return false;
            }
            if seen.get().elapsed() >= Duration::from_secs(1) {
                seen.set(Instant::now());
                return cap::game_window() == Some(h);
            }
            true
        };
        let mut send = |data: Vec<u8>, at: Instant| {
            let _ = tx.send(net::Cmd::Audio(data.into(), at));
        };
        match snd::run(pid, &go, &mut send) {
            Ok(()) => {
                if std::mem::take(&mut fails) > 0 {
                    side.lock().unwrap_or_else(|e| e.into_inner()).sound_error = false;
                    emit("stream-changed", Value::Null);
                }
            }
            Err(e) => {
                fails += 1;
                if fails == 1 {
                    log_error("stream sound", &e.to_string());
                    side.lock().unwrap_or_else(|e| e.into_inner()).sound_error = true;
                    emit("stream-changed", Value::Null);
                }
                // a Windows without process loopback won't get one: try now and then, not all the time
                std::thread::sleep(Duration::from_secs(if fails < 3 { 3 } else { 30 }));
            }
        }
    }
}

/// While streaming: which game this PC plays and on which team, every 5 s.
async fn follow_game(shared: Arc<Shared>) {
    while !shared.stop.load(Ordering::Relaxed) {
        let tag = own_game().await;
        if let Ok(mut g) = shared.game.lock() {
            *g = tag;
        }
        sleep(5000).await;
    }
}

/// This PC's game (League's gameflow session), if it is in one.
async fn own_game() -> Option<GameTag> {
    let s = riot::lcu("/lol-gameflow/v1/session", 2000, "GET").await?;
    let me = riot::get("/lol-summoner/v1/current-summoner").await;
    tag_of(
        &s,
        me.as_ref().and_then(|m| m["puuid"].as_str()).unwrap_or(""),
    )
}

/// The game and own team in a gameflow session: from champion select to the end of the game.
fn tag_of(s: &Value, puuid: &str) -> Option<GameTag> {
    let phase = s["phase"].as_str().unwrap_or("");
    if !matches!(
        phase,
        "ChampSelect" | "GameStart" | "InProgress" | "Reconnect" | "WaitingForStats"
    ) {
        return None;
    }
    let gd = &s["gameData"];
    let id = gd["gameId"].as_u64().filter(|x| *x > 0)?;
    let on = |k: &str| {
        !puuid.is_empty()
            && gd[k]
                .as_array()
                .is_some_and(|t| t.iter().any(|p| p["puuid"].as_str() == Some(puuid)))
    };
    let team = if on("teamOne") {
        100
    } else if on("teamTwo") {
        200
    } else {
        0
    };
    Some(GameTag { id, team })
}

/// "stream-me" from the viewer's window: the room's id on the server, and which game this PC plays (a hash with
/// the code), so the host can hide its picture from an opponent. Also the language for the window's texts.
pub async fn me(code: &str) -> Value {
    let code = net::normalise(code);
    if code.len() != net::CODE_LEN {
        return json!({ "ok": false });
    }
    let tag = own_game().await;
    json!({
        "ok": true,
        "code": code,
        "peer": net::peer_id(&code),
        "g": tag.map(|t| net::game_hash(&code, t.id)).unwrap_or_default(),
        "t": tag.map(|t| t.team).unwrap_or(0),
        "lang": with(|c| c.st.lang()),
    })
}

/// WebView2 switches for the viewer's window: unlike the others it decodes video, so it keeps the GPU – and
/// therefore needs a data folder of its own (WebView2 refuses other switches on a shared one). It plays the game's
/// sound without a click first.
const WATCH_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --disable-extensions --disable-component-update --disable-background-networking --autoplay-policy=no-user-gesture-required";

static WATCH_FAILED: AtomicBool = AtomicBool::new(false);

/// "watch": opens the viewer's window for a code (or gives the open one the new code).
pub fn open_watch(code: &str) -> Value {
    let code = net::normalise(code);
    if code.len() != net::CODE_LEN {
        return json!({ "ok": false, "why": "code" });
    }
    if let Some(w) = app().get_webview_window("watch") {
        let _ = w.eval(format!("location.hash = '{code}'"));
        let _ = w.unminimize();
        let _ = w.set_focus();
        return json!({ "ok": true });
    }
    let dir = if test_mode() {
        Some(data().join("webview-watch"))
    } else {
        app()
            .path()
            .app_local_data_dir()
            .ok()
            .map(|d| d.join("EBWebView-watch"))
    };
    let mut b = WebviewWindowBuilder::new(
        app(),
        "watch",
        WebviewUrl::App(format!("watch.html#{code}").into()),
    )
    .title(tr("app.name", &[]))
    .inner_size(1280.0, 420.0)
    .min_inner_size(480.0, 200.0)
    .background_color(tauri::window::Color(0, 0, 0, 255))
    .additional_browser_args(WATCH_ARGS);
    if let Some(d) = dir {
        b = b.data_directory(d);
    }
    match b.build() {
        Ok(_) => json!({ "ok": true }),
        Err(e) => {
            if !WATCH_FAILED.swap(true, Ordering::Relaxed) {
                log_error("watch window", &e.to_string());
            }
            json!({ "ok": false, "why": "window" })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_game_and_team() {
        let s = |phase: &str| {
            json!({ "phase": phase, "gameData": { "gameId": 77,
                "teamOne": [{ "puuid": "me" }, { "puuid": "a" }], "teamTwo": [{ "puuid": "b" }] } })
        };
        assert_eq!(
            tag_of(&s("InProgress"), "me"),
            Some(GameTag { id: 77, team: 100 })
        );
        assert_eq!(
            tag_of(&s("InProgress"), "b"),
            Some(GameTag { id: 77, team: 200 })
        );
        // champion select: the game is known, the teams may not be yet
        assert_eq!(
            tag_of(&s("ChampSelect"), "x"),
            Some(GameTag { id: 77, team: 0 })
        );
        assert_eq!(
            tag_of(&s("ChampSelect"), ""),
            Some(GameTag { id: 77, team: 0 })
        );
        // lobby, end of game: not in a game
        assert_eq!(tag_of(&s("Lobby"), "me"), None);
        assert_eq!(tag_of(&s("EndOfGame"), "me"), None);
        assert_eq!(
            tag_of(
                &json!({ "phase": "InProgress", "gameData": { "gameId": 0 } }),
                "me"
            ),
            None
        );
    }
}
