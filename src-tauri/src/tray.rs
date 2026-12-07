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
    match b.build() {
        Ok(w) => {
            if shot {
                let _ = w.show();
                run_shot(w);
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
pub(crate) fn to_tray() {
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
pub(crate) fn on_lcu_event(ev: events::Event) {
    match ev.uri.as_str() {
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
