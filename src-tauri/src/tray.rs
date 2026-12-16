//! The window, the tray and the jump list, League's events, auto-accept and polling.

use super::*;

// ---------- window ----------

pub(crate) fn apply_scale() {
    let z = with(|c| {
        c.st.settings
            .get("uiScale")
            .and_then(Value::as_str)
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(100.0)
    });
    if let Some(w) = window() {
        let _ = w.set_zoom(z / 100.0);
    }
}
pub(crate) fn apply_autostart() {
    if test_mode() {
        return; // test copies never touch Windows settings
    }
    let on = with(|c| c.st.set_bool("autostart"));
    if let Ok(exe) = std::env::current_exe() {
        winsys::set_autostart(on, &exe);
    }
}

/// The window only exists while it's on screen: in the tray it is closed completely, which
/// ends the whole WebView (its processes and memory). Opening it again rebuilds it.
pub(crate) fn show_window() {
    if let Some(w) = window() {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    with(|c| {
        if c.st.lock.is_some() {
            c.locked = true;
        }
        c.last_pushed = 0;
    });
    riot::set_tray(false);
    create_window();
}
/// WebView2 switches: flat tiles need no GPU process, no extensions, no Edge background traffic
/// (measured: one process less, about half the CPU) (RS_WV_ARGS replaces them in test copies).
pub(crate) fn browser_args() -> String {
    let def = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion --disable-gpu --disable-gpu-compositing --in-process-gpu --disable-extensions --disable-component-update --disable-background-networking";
    if test_mode() {
        std::env::var("RS_WV_ARGS").unwrap_or_else(|_| def.into())
    } else {
        def.into()
    }
}
/// When the main window lost the focus (ms since 1970; 0: it has it) and whether its WebView was
/// told to keep little memory.
static BLURRED_AT: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
static LOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// A minute without the focus (mostly behind a game): the window's WebView keeps little memory.
const LOW_AFTER_MS: i64 = 60_000;

/// The main window got or lost the focus. A minute without it, WebView2 is asked to keep little
/// memory (MemoryUsageTargetLevel "Low": it lets go of caches, decoded pictures and drawn tiles).
/// Measured on a copy of the maintainer's data after every page (2026-12-16): the WebView's processes
/// in RAM (working set) 665 → 79 MB, their private memory 283 → 271 MB; with the focus back, as usual.
pub(crate) fn focus_changed(focused: bool) {
    use std::sync::atomic::Ordering::SeqCst;
    if focused {
        BLURRED_AT.store(0, SeqCst);
        if LOW.swap(false, SeqCst) {
            low_memory(false);
        }
        return;
    }
    let at = now_ms();
    BLURRED_AT.store(at, SeqCst);
    let after = if test_mode() {
        std::env::var("RS_LOW_AFTER")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(LOW_AFTER_MS)
    } else {
        LOW_AFTER_MS
    };
    tauri::async_runtime::spawn(async move {
        sleep(after.max(0) as u64).await;
        // still without the focus since then
        if BLURRED_AT.load(SeqCst) == at && !LOW.swap(true, SeqCst) {
            low_memory(true);
        }
    });
}

/// The main window's WebView2 asked to keep little memory, or as usual again.
fn low_memory(low: bool) {
    let Some(w) = app().get_webview_window("main") else {
        return;
    };
    let _ = w.with_webview(move |pw| {
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        };
        use windows_core::Interface;
        let level = if low {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
        } else {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
        };
        // SAFETY: COM calls on the live WebView's own controller, on its thread (with_webview);
        // an older WebView2 without the interface is left as it is
        unsafe {
            if let Ok(wv) = pw.controller().CoreWebView2() {
                if let Ok(wv) = wv.cast::<ICoreWebView2_19>() {
                    let _ = wv.SetMemoryUsageTargetLevel(level);
                }
            }
        }
    });
}

pub(crate) fn create_window() {
    let shot = shot_mode();
    let width = std::env::var("RS_W")
        .ok()
        .and_then(|w| w.parse().ok())
        .unwrap_or(1040.0);
    let mut b = WebviewWindowBuilder::new(app(), "main", WebviewUrl::App("index.html".into()))
        .title(tr("app.name", &[]))
        .inner_size(width, 640.0)
        .min_inner_size(720.0, 460.0)
        .decorations(false)
        .background_color(tauri::window::Color(11, 14, 20, 255))
        .disable_drag_drop_handler() // tiles are dragged inside the page
        .additional_browser_args(&browser_args())
        .visible(!shot)
        .focused(!shot);
    if test_mode() {
        b = b.data_directory(data().join("webview"));
    }
    if shot {
        b = b.position(-4000.0, 0.0);
    }
    // where it was last (screen, size, maximized): built hidden, put there, then shown
    let geo = if shot { None } else { saved_geo() };
    if geo.is_some() {
        b = b.visible(false);
    }
    match b.build() {
        Ok(w) => {
            if shot {
                let _ = w.show();
                run_shot(w);
            } else if let Some(g) = geo {
                let _ = w.set_size(tauri::PhysicalSize::new(g.w, g.h));
                let _ = w.set_position(tauri::PhysicalPosition::new(g.x, g.y));
                if g.max {
                    let _ = w.maximize();
                }
                let _ = w.show();
                let _ = w.set_focus();
            }
        }
        Err(e) => log_error("window", &e.to_string()),
    }
    apply_scale();
    tauri::async_runtime::spawn(async {
        sleep(50).await;
        KICK.notify_one();
    });
}
// ---------- where the window was ----------

/// The window's place on the desktop in physical pixels (outer position, inner size) and whether it
/// was maximized – kept in window.json, so it opens again where it was, on the same screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Geo {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub max: bool,
}

fn geo_file() -> std::path::PathBuf {
    data().join("window.json")
}

pub(crate) fn geo_from(v: &Value) -> Option<Geo> {
    let i = |k: &str| v[k].as_i64().and_then(|x| i32::try_from(x).ok());
    let u = |k: &str| {
        v[k].as_u64()
            .and_then(|x| u32::try_from(x).ok())
            .filter(|x| *x >= 200)
    };
    Some(Geo {
        x: i("x")?,
        y: i("y")?,
        w: u("w")?,
        h: u("h")?,
        max: v["max"].as_bool().unwrap_or(false),
    })
}

/// The kept place, when a screen still shows its top part (a screen unplugged since: none – the
/// window opens as usual).
fn saved_geo() -> Option<Geo> {
    let text = std::fs::read_to_string(geo_file()).ok()?;
    let g = geo_from(&serde_json::from_str(&text).ok()?)?;
    let screens: Vec<(i32, i32, u32, u32)> = app()
        .available_monitors()
        .ok()?
        .iter()
        .map(|m| {
            (
                m.position().x,
                m.position().y,
                m.size().width,
                m.size().height,
            )
        })
        .collect();
    on_a_screen(&g, &screens).then_some(g)
}

/// A point of the title bar (120 px in, 16 down) lies on one of the screens.
pub(crate) fn on_a_screen(g: &Geo, screens: &[(i32, i32, u32, u32)]) -> bool {
    let (px, py) = (g.x + 120.min(g.w as i32 / 2), g.y + 16);
    screens.iter().any(|&(x, y, w, h)| {
        px >= x
            && py >= y
            && i64::from(px) < i64::from(x) + i64::from(w)
            && i64::from(py) < i64::from(y) + i64::from(h)
    })
}

static GEO_PENDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The window moved or changed size: kept half a second later (a drag sends many of these).
pub(crate) fn geo_changed() {
    if GEO_PENDING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    tauri::async_runtime::spawn(async {
        sleep(500).await;
        GEO_PENDING.store(false, std::sync::atomic::Ordering::SeqCst);
        keep_geo();
    });
}

/// Keeps where the window is now. Minimized: nothing; maximized: the size it had before stays,
/// with "max".
pub(crate) fn keep_geo() {
    if shot_mode() {
        return;
    }
    let Some(w) = window() else { return };
    if w.is_minimized().unwrap_or(false) || !w.is_visible().unwrap_or(false) {
        return;
    }
    let max = w.is_maximized().unwrap_or(false);
    let old = std::fs::read_to_string(geo_file())
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| geo_from(&v));
    let g = if max {
        match old {
            // still on that screen: the size from before stays
            Some(o) if same_screen(&w, &o) => Geo { max: true, ..o },
            // maximized from the start or on another screen now: a normal size on this screen
            _ => {
                let Ok(Some(m)) = w.current_monitor() else {
                    return;
                };
                let (p, s, f) = (m.position(), m.size(), m.scale_factor());
                let (gw, gh) = ((1040.0 * f) as u32, (640.0 * f) as u32);
                Geo {
                    x: p.x + (s.width.saturating_sub(gw) / 2) as i32,
                    y: p.y + (s.height.saturating_sub(gh) / 2) as i32,
                    w: gw.min(s.width),
                    h: gh.min(s.height),
                    max: true,
                }
            }
        }
    } else {
        let (Ok(p), Ok(s)) = (w.outer_position(), w.inner_size()) else {
            return;
        };
        Geo {
            x: p.x,
            y: p.y,
            w: s.width,
            h: s.height,
            max: false,
        }
    };
    if old == Some(g) {
        return;
    }
    let text = json!({ "x": g.x, "y": g.y, "w": g.w, "h": g.h, "max": g.max }).to_string();
    if let Err(e) = store::write_atomic(&geo_file(), text.as_bytes()) {
        log_error("window", &e.to_string());
    }
}

/// The kept place lies on the screen the window is on now.
fn same_screen(w: &WebviewWindow, g: &Geo) -> bool {
    match w.current_monitor() {
        Ok(Some(m)) => on_a_screen(
            g,
            &[(
                m.position().x,
                m.position().y,
                m.size().width,
                m.size().height,
            )],
        ),
        _ => true,
    }
}

pub(crate) fn to_tray() {
    keep_geo();
    // closed from inside its own call: a moment later
    tauri::async_runtime::spawn(async {
        sleep(30).await;
        if let Some(w) = window() {
            let _ = w.destroy();
        }
        // what only the window needs goes with it
        live_memory_free();
        riot::set_tray(true);
        with(|c| c.last_pushed = 0);
    });
}
pub(crate) fn quit() {
    keep_geo();
    clear_copied(None);
    with(|c| c.quitting = true);
    app().exit(0);
}
pub(crate) fn switch_from_outside(argv: &[String]) {
    let id = with(|c| {
        if c.locked {
            None
        } else {
            menu::switch_arg(argv, &c.st)
        }
    });
    switch_in_window(id);
}
/// Opens the window and lets it ask "switch to …?" (the window shows its usual confirmation).
pub(crate) fn switch_in_window(id: Option<String>) {
    let existed = window().is_some();
    show_window();
    if let Some(id) = id {
        if existed {
            emit("tray-switch", json!(id));
        } else {
            with(|c| c.after_load_switch = Some(id));
        }
    }
}

/// Test helper: RS_SHOT=<file> runs RS_JS (';;'-separated steps), then writes <file>.ready with
/// the window handle (a script takes the picture) and quits.
pub(crate) fn run_shot(w: WebviewWindow) {
    tauri::async_runtime::spawn(async move {
        sleep(5000).await;
        for js in std::env::var("RS_JS")
            .unwrap_or_default()
            .split(";;")
            .filter(|s| !s.trim().is_empty())
        {
            let _ = w.eval(js);
            sleep(1500).await;
        }
        let hwnd = w.hwnd().map(|h| h.0 as isize).unwrap_or(0);
        let f = std::env::var("RS_SHOT").unwrap_or_default();
        let _ = std::fs::write(format!("{f}.ready"), hwnd.to_string());
        sleep(6000).await;
        quit();
    });
}

// ---------- tray + jump list ----------

pub(crate) fn update_tray() {
    let (items, accept, streamer, tip, jump) = with(|c| {
        let items = menu::account_items(&c.st, c.locked);
        let lang = c.st.lang();
        let name = menu::tr(&lang, "app.name", &[]);
        let tip = match c.st.active.as_deref().and_then(|a| c.st.account(a)) {
            Some(a) => format!("{name} – {}", menu::display_name(a, &c.st)),
            None => name,
        };
        let (accept, streamer) = (c.st.set_bool("autoAccept"), c.st.set_bool("streamer"));
        let key = format!("{items:?}{accept}{streamer}{tip}{lang}");
        let changed = key != c.tray_key;
        c.tray_key = key;
        let jump = menu::jump_tasks(&c.st, c.locked);
        let jk = format!("{jump:?}");
        let jump_changed = jk != c.jump_key;
        c.jump_key = jk;
        (
            changed.then_some(items),
            accept,
            streamer,
            tip,
            jump_changed.then_some(jump),
        )
    });
    if let Some(items) = items {
        if let Err(e) = build_tray_menu(items, accept, streamer, &tip) {
            log_error("tray", &e.to_string());
        }
    }
    if let Some(jump) = jump {
        if !test_mode() {
            if let Ok(exe) = std::env::current_exe() {
                std::thread::spawn(move || winsys::set_jump_list(&exe, &jump));
            }
        }
    }
}

pub(crate) fn build_tray_menu(
    items: Vec<menu::Item>,
    accept: bool,
    streamer: bool,
    tip: &str,
) -> tauri::Result<()> {
    let app = app();
    let mut parts: Vec<Box<dyn IsMenuItem<Wry>>> = vec![];
    for it in items {
        match it {
            menu::Item::Account {
                puuid,
                label,
                checked,
            } => parts.push(Box::new(CheckMenuItem::with_id(
                app,
                format!("acc:{puuid}"),
                label,
                true,
                checked,
                None::<&str>,
            )?)),
            menu::Item::Header(l) | menu::Item::Locked(l) => {
                parts.push(Box::new(MenuItem::new(app, l, false, None::<&str>)?))
            }
            menu::Item::Separator => parts.push(Box::new(PredefinedMenuItem::separator(app)?)),
        }
    }
    parts.push(Box::new(CheckMenuItem::with_id(
        app,
        "accept",
        tr("tray.accept", &[]),
        true,
        accept,
        None::<&str>,
    )?));
    parts.push(Box::new(CheckMenuItem::with_id(
        app,
        "streamer",
        tr("tray.streamer", &[]),
        true,
        streamer,
        None::<&str>,
    )?));
    parts.push(Box::new(PredefinedMenuItem::separator(app)?));
    parts.push(Box::new(MenuItem::with_id(
        app,
        "support",
        tr("tray.support", &[]),
        true,
        None::<&str>,
    )?));
    parts.push(Box::new(PredefinedMenuItem::separator(app)?));
    parts.push(Box::new(MenuItem::with_id(
        app,
        "open",
        tr("tray.open", &[]),
        true,
        None::<&str>,
    )?));
    parts.push(Box::new(MenuItem::with_id(
        app,
        "quit",
        tr("tray.quit", &[]),
        true,
        None::<&str>,
    )?));
    let refs: Vec<&dyn IsMenuItem<Wry>> = parts.iter().map(|b| b.as_ref()).collect();
    let m = Menu::with_items(app, &refs)?;
    // a copy of the handle: set_menu waits for the main thread, which may itself want TRAY (menu click)
    let tray = TRAY.lock().unwrap().clone();
    if let Some(t) = tray {
        t.set_menu(Some(m))?;
        t.set_tooltip(Some(tip))?;
    }
    if let Some(w) = window() {
        let _ = w.set_title(&tr("app.name", &[]));
    }
    Ok(())
}

pub(crate) fn on_menu(id: &str) {
    if let Some(p) = id.strip_prefix("acc:") {
        // the radio tick would flip by itself: the menu is rebuilt from the real state
        with(|c| c.tray_key.clear());
        update_tray();
        let p = p.to_string();
        let ok = with(|c| !c.locked && c.st.has(&p));
        switch_in_window(ok.then_some(p));
        return;
    }
    match id {
        "accept" | "streamer" => {
            let k = if id == "accept" {
                "autoAccept"
            } else {
                "streamer"
            };
            with(|c| {
                let v = !c.st.set_bool(k);
                c.st.settings.insert(k.into(), json!(v));
                c.tray_key.clear();
            });
            save();
        }
        "support" => {
            open_path(SUPPORT_URL);
        }
        "open" => show_window(),
        "quit" => quit(),
        _ => {}
    }
}

pub(crate) fn create_tray(app: &AppHandle) -> tauri::Result<()> {
    let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png"))?;
    let tray = TrayIconBuilder::with_id("main")
        .icon(icon)
        .tooltip(tr("app.name", &[]))
        .show_menu_on_left_click(false)
        .on_menu_event(|_app, ev| on_menu(ev.id().as_ref()))
        .on_tray_icon_event(|_t, ev| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = ev
            {
                show_window();
            }
        })
        .build(app)?;
    *TRAY.lock().unwrap() = Some(tray);
    Ok(())
}

// ---------- League events, auto-accept, polling ----------

/// "Match found": a Windows notification (setting, off by default), once per ready check.
pub(crate) fn match_found() {
    use std::sync::atomic::{AtomicI64, Ordering};
    static LAST: AtomicI64 = AtomicI64::new(0);
    let (on, accept) = with(|c| (c.st.set_bool("matchNotify"), c.st.set_bool("autoAccept")));
    let now = now_ms();
    if !on || now - LAST.load(Ordering::SeqCst) < 15_000 {
        return;
    }
    LAST.store(now, Ordering::SeqCst);
    let body = tr(
        if accept {
            "tray.matchAuto"
        } else {
            "tray.matchAccept"
        },
        &[],
    );
    let _ = winsys::toast(APP_ID, &tr("tray.matchFound", &[]), &body);
}

pub(crate) async fn try_accept() {
    if !with(|c| c.st.set_bool("autoAccept") && !std::mem::replace(&mut c.accepting, true)) {
        return;
    }
    if riot::accept_ready_check().await && win_shown() {
        emit("toast", json!("tray.accepted"));
    }
    with(|c| c.accepting = false);
}
pub(crate) fn soon_tick(ms: u64) {
    {
        let mut s = SOON.lock().unwrap();
        if *s {
            return;
        }
        *s = true;
    }
    tauri::async_runtime::spawn(async move {
        sleep(ms).await;
        *SOON.lock().unwrap() = false;
        KICK.notify_one();
    });
}
/// The own champion in a champion select session (picked, else hovered), 0 without one.
pub fn cs_champion(s: &Value) -> i64 {
    let me = &s["localPlayerCellId"];
    s["myTeam"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|c| !me.is_null() && c["cellId"] == *me)
        .map(|c| {
            c["championId"]
                .as_i64()
                .filter(|x| *x > 0)
                .or(c["championPickIntent"].as_i64())
                .unwrap_or(0)
        })
        .unwrap_or(0)
}
/// What the Live page shows of a champion select session: the champions of both teams (picked or
/// hovered), the bench, the trades and the phase – another one of these, and Live reads again.
pub fn cs_key(s: &Value) -> String {
    let cells = |team: &str| -> Vec<String> {
        s[team]
            .as_array()
            .into_iter()
            .flatten()
            .map(|c| format!("{}/{}", c["championId"], c["championPickIntent"]))
            .collect()
    };
    let bench: Vec<String> = s["benchChampions"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|b| b["championId"].to_string())
        .collect();
    let trades: Vec<String> = s["trades"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| format!("{}{}", t["cellId"], t["state"]))
        .collect();
    format!(
        "{}|{}|{}|{}|{}|{}",
        cs_champion(s),
        cells("myTeam").join(","),
        cells("theirTeam").join(","),
        bench.join(","),
        trades.join(","),
        s["timer"]["phase"]
    )
}
/// What Live's ARAM strip shows, straight from League's event: the own champion, the team's
/// champions and the bench with its waits. The page draws it at once; its full read (players,
/// ranks, rates – a second or more) follows (the strip came far too late, user 2026-12-16).
fn cs_quick(s: &Value) -> Value {
    let bench = crate::aram_bench::bench_of(s);
    let team: Vec<i64> = s["myTeam"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| {
            c["championId"]
                .as_i64()
                .filter(|x| *x > 0)
                .or(c["championPickIntent"].as_i64())
                .unwrap_or(0)
        })
        .collect();
    json!({ "champ": cs_champion(s), "game": s["gameId"], "team": team,
        "wait": crate::aram_bench::waits(&bench), "bench": bench })
}
pub(crate) fn on_lcu_event(ev: events::Event) {
    match ev.uri.as_str() {
        // champion select: another champion on either team, on the bench or a trade – Live asks
        // again at once (the page shows it and starts loading its build); before, only the own
        // champion did, the rest waited for the next look (ARAM picks of others came late, user
        // 2026-12-11)
        "/lol-champ-select/v1/session" => {
            // the bench's waits (aram_bench.rs) follow every change
            crate::aram_bench::seen(&ev.data);
            static LAST: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
            let key = cs_key(&ev.data);
            let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
            if *last != key {
                *last = key;
                emit("cs-champ", cs_quick(&ev.data));
                // the builds' automatic imports: also when the phase came by the poll before its
                // event (the item set then never came unless Live was open, user 2026-12-15); one
                // watch at a time, it ends by itself outside champion select
                tauri::async_runtime::spawn(itemsets::champ_select_watch());
            }
        }
        "/lol-gameflow/v1/gameflow-phase" => {
            if let Some(p) = ev.data.as_str() {
                // a game just ended: the settings changed in it are kept (gamecfg.rs)
                let ended = with(|c| {
                    c.live.phase.as_deref() != Some(p) && after_game(c.live.phase.as_deref(), p)
                });
                if ended {
                    tauri::async_runtime::spawn(gamecfg::after_game());
                }
                let changed = with(|c| {
                    if c.live.phase.as_deref() == Some(p) {
                        return false;
                    }
                    let was = c.live.phase.clone();
                    c.live.phase = Some(p.to_string());
                    // a game just ended: the own match list at once, so the game is stored before
                    // the next one (Live's "do I know them?" needs it)
                    if after_game(was.as_deref(), p) {
                        c.last_profile_at = 0;
                    }
                    true
                });
                if changed {
                    if matches!(p, "EndOfGame" | "Lobby" | "None") {
                        // the client lists a game only once its stats are in: read once more later
                        tauri::async_runtime::spawn(async {
                            sleep(25_000).await;
                            with(|c| c.last_profile_at = 0);
                            KICK.notify_one();
                        });
                    }
                    push();
                    // champion select: the own champion's item set from the stored games (an option)
                    if p == "ChampSelect" {
                        tauri::async_runtime::spawn(builds::refresh_remote(data().to_path_buf()));
                        tauri::async_runtime::spawn(itemsets::champ_select_watch());
                    }
                    // in the game: the Tab overlay (an option)
                    overlay::on_phase(p);
                    if p == "ReadyCheck" {
                        match_found();
                        tauri::async_runtime::spawn(try_accept());
                    }
                    // Live's loading: a new phase (the loading screen …) is taken up at once
                    LOOK_KICK.notify_one();
                }
            }
            soon_tick(300);
        }
        // the end screen's LP of the game just played: noted for the signed-in account at once
        "/lol-ranked/v1/current-lp-change-notification" => {
            let now = now_ms();
            let noted = with(|c| {
                let id = c.live.puuid.clone().unwrap_or_default();
                c.st.account_mut(&id)
                    .is_some_and(|a| accounts::note_lp(a, std::slice::from_ref(&ev.data), now))
            });
            if noted {
                save();
            }
        }
        "/lol-matchmaking/v1/ready-check" => {
            if ev.data["state"] == "InProgress" && ev.data["playerResponse"] == "None" {
                tauri::async_runtime::spawn(try_accept());
            }
        }
        "/lol-end-of-game/v1/eog-stats-block" => {
            with(|c| c.last_profile_at = 0); // a game just ended: fresh ranks, history and LP right away
                                             // Live shows the game from these numbers at once (long before the match history has it)
            tauri::async_runtime::spawn(live::eog_event(ev.data.clone(), data().to_path_buf()));
            soon_tick(3000);
        }
        _ => soon_tick(800),
    }
}

/// Polling pace: every 4 s while the window is open or something waits on League; 15 s in the
/// tray (60 s once the client's events are connected – they wake it up when something happens).
pub(crate) async fn tick_loop() {
    loop {
        tick().await;
        let (waiting, queue) = with(|c| {
            // a switch that never led to a login is forgotten after 3 minutes
            if c.expecting.is_some() && now_ms() - c.expecting_since > 180_000 {
                c.expecting = None;
            }
            let login_waits = !c.login.is_null() && c.login["stage"] != "failed";
            let wait =
                c.pending_add || login_waits || c.expecting.is_some() || !c.live.waits.is_empty();
            let queue = c.st.set_bool("autoAccept")
                && matches!(
                    c.live.phase.as_deref(),
                    Some("Lobby" | "Matchmaking" | "ReadyCheck")
                );
            (wait, queue)
        });
        let ev = events::connected();
        let ms = ops::poll_ms(waiting, queue, win_shown(), ev);
        tokio::select! {
            _ = sleep(ms) => {}
            _ = KICK.notified() => {}
        }
    }
}
/// A queue pop only lasts ~10 s: without events, check every second while queueing.
pub(crate) async fn accept_loop() {
    loop {
        sleep(1000).await;
        let phase = with(|c| c.live.phase.clone());
        if events::connected() && phase.as_deref() != Some("ReadyCheck") {
            continue;
        }
        if matches!(phase.as_deref(), Some("Matchmaking" | "ReadyCheck")) {
            try_accept().await;
        }
    }
}

#[cfg(test)]
mod geo_tests {
    use super::*;

    #[test]
    fn the_window_opens_where_it_was_while_that_screen_is_there() {
        let g =
            geo_from(&json!({ "x": 2600, "y": 100, "w": 1200, "h": 800, "max": true })).unwrap();
        assert_eq!(
            g,
            Geo {
                x: 2600,
                y: 100,
                w: 1200,
                h: 800,
                max: true
            }
        );
        // too small or broken: not used
        assert!(geo_from(&json!({ "x": 0, "y": 0, "w": 50, "h": 800 })).is_none());
        assert!(geo_from(&json!({ "x": "a" })).is_none());
        // a second screen right of the first: there; that screen unplugged: not
        let two = [(0, 0, 2560, 1440), (2560, 0, 1920, 1080)];
        assert!(on_a_screen(&g, &two));
        assert!(!on_a_screen(&g, &two[..1]));
        // a screen left of the main one (negative x)
        let left = Geo {
            x: -1900,
            y: 50,
            w: 1000,
            h: 700,
            max: false,
        };
        assert!(on_a_screen(
            &left,
            &[(-1920, 0, 1920, 1080), (0, 0, 2560, 1440)]
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_pick_in_champion_select_is_told() {
        let s = |mate: i64, enemy: i64, bench: i64| {
            json!({ "localPlayerCellId": 0,
            "myTeam": [{ "cellId": 0, "championId": 22 }, { "cellId": 1, "championId": mate }],
            "theirTeam": [{ "cellId": 5, "championId": enemy }],
            "benchChampions": [{ "championId": bench }], "timer": { "phase": "BAN_PICK" } })
        };
        let k = cs_key(&s(0, 0, 0));
        assert_eq!(cs_key(&s(0, 0, 0)), k);
        // a teammate's pick, an enemy's, another champion on the bench: each another key
        assert_ne!(cs_key(&s(86, 0, 0)), k);
        assert_ne!(cs_key(&s(0, 86, 0)), k);
        assert_ne!(cs_key(&s(0, 0, 86)), k);
    }

    #[test]
    fn the_own_champion_of_a_champ_select() {
        let s = |id: i64, intent: i64| {
            json!({ "localPlayerCellId": 2, "myTeam": [
                { "cellId": 1, "championId": 99, "championPickIntent": 0 },
                { "cellId": 2, "championId": id, "championPickIntent": intent } ] })
        };
        assert_eq!(cs_champion(&s(103, 0)), 103);
        // hovered, not locked
        assert_eq!(cs_champion(&s(0, 222)), 222);
        assert_eq!(cs_champion(&s(0, 0)), 0);
        assert_eq!(cs_champion(&json!(null)), 0);
    }
}
