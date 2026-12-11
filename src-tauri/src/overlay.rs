//! The Tab overlay (setting "tabOverlay"): while Tab is held in the game, a see-through strip down the
//! middle of League's scoreboard (between the two teams) shows the gold difference of every row (lane
//! pair) and, in its header, of the teams. League
//! hands out no gold of the enemies, so it is the value of the items each player has – the items the
//! scoreboard shows anyway (Blitz counts the same way). Only the game's own Live Client Data API
//! (port 2999) is read; nothing is sent to the game. The window lets clicks through, never takes the
//! focus and is there only while a game runs (the window may only cover a game in borderless or
//! windowed mode – League's full screen hides it).
//!
//! Where the scoreboard is: measured on screenshots (5120×1440, HUD scale 0 and 100 – the scoreboard
//! doesn't follow the HUD scale). It is centred and grows with the game window's height (with the
//! width only on screens narrower than 16:10 – 1920×1200 goes by its height, measured 2026-12-11), so the
//! strip follows the game window's client area.
use super::*;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering::SeqCst};

static RUNNING: AtomicBool = AtomicBool::new(false);
/// The window's page has loaded (events sent before are lost).
static READY: AtomicBool = AtomicBool::new(false);
const LABEL: &str = "overlay";
const W: f64 = 120.0;
const H: f64 = 250.0;
/// The scoreboard in units of the game's height (`board_unit`), from the top: the strip is centred on
/// the line between the teams, spans the header (the teams' total) and the five rows;
/// overlay.html places the numbers on the rows inside it.
const STRIP_W: f64 = 0.24;
/// The line between the teams is a little left of the window's centre (measured on a screenshot,
/// moved a little right after a real game: 0.0012 heights).
const LINE_DX: f64 = -0.0012;
const STRIP_TOP: f64 = 0.18;
const STRIP_H: f64 = 0.48;
const POSITIONS: [&str; 5] = ["TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY"];

fn wanted() -> bool {
    with(|c| c.st.set_bool("tabOverlay"))
}

/// A new game phase: the overlay comes with the game (and goes after it).
pub(crate) fn on_phase(p: &str) {
    // the skill hint comes with the game the same way
    crate::skillhint::on_phase(p);
    crate::timers::on_phase(p);
    crate::augcards::on_phase(p);
    crate::spells::on_phase(p);
    crate::loadranks::on_phase(p);
    if crate::watcher::IN_GAME.contains(&p) && wanted() && !RUNNING.swap(true, SeqCst) {
        tauri::async_runtime::spawn(run());
    }
}

// ---------- Tab: seen by a keyboard hook, the window moved by it ----------
//
// The strip is drawn all the time (with the latest numbers) on a window lying off the screen; Tab
// down moves that window onto the scoreboard, Tab up moves it off again – straight from the hook, no
// page to draw first, no wait for a timer. While Tab is up nothing lies over the game.

/// The overlay window's handle, where it goes on Tab (x, y), and whether it is on the screen now.
static WIN: AtomicIsize = AtomicIsize::new(0);
static SPOT_X: AtomicI32 = AtomicI32::new(0);
static SPOT_Y: AtomicI32 = AtomicI32::new(0);
static SPOT_OK: AtomicBool = AtomicBool::new(false);
static ON_SCREEN: AtomicBool = AtomicBool::new(false);
/// Tab as the hook saw it last; the hook's thread (to end it) and whether the hook is in place.
static TAB: AtomicBool = AtomicBool::new(false);
static HOOK_OK: AtomicBool = AtomicBool::new(false);
/// Off the screen: far left and up (no screen reaches there).
const AWAY: i32 = -20000;

/// Moves the window onto the scoreboard (`on`, only while the game is in front and the spot is known)
/// or off the screen. Asynchronous: the hook never waits for the window's thread.
fn put(on: bool) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOPMOST, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOSIZE,
    };
    let h = WIN.load(SeqCst);
    let on = on && SPOT_OK.load(SeqCst) && front_is_game();
    if h == 0 || ON_SCREEN.swap(on, SeqCst) == on {
        return;
    }
    let (x, y) = if on {
        (SPOT_X.load(SeqCst), SPOT_Y.load(SeqCst))
    } else {
        (AWAY, AWAY)
    };
    // SAFETY: the handle of the live overlay window; SetWindowPos copies its arguments
    unsafe {
        let _ = SetWindowPos(
            HWND(h as _),
            HWND_TOPMOST,
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        );
    }
}

/// The low-level keyboard hook: Tab down / up moves the window. Every key goes on to the game
/// unchanged; nothing is held up (the call returns at once).
unsafe extern "system" fn key_proc(
    code: i32,
    w: windows::Win32::Foundation::WPARAM,
    l: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_TAB;
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, KBDLLHOOKSTRUCT, WM_KEYDOWN, WM_SYSKEYDOWN,
    };
    if code >= 0 {
        // SAFETY: for WH_KEYBOARD_LL, lParam points to a KBDLLHOOKSTRUCT for this call
        let k = unsafe { &*(l.0 as *const KBDLLHOOKSTRUCT) };
        if k.vkCode == u32::from(VK_TAB.0) {
            let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            // held keys repeat "down": only the change counts
            if TAB.swap(down, SeqCst) != down {
                put(down);
            }
        }
    }
    // SAFETY: passing the call on, as the hook chain requires
    unsafe { CallNextHookEx(None, code, w, l) }
}

/// The hook's own thread (a hook needs a thread that waits for messages). Ends on WM_QUIT. Sends
/// its thread id once the hook is set (0 when it can't be): the caller keeps it, so a game ending
/// early can never leave a hook behind.
fn hook_thread(id: std::sync::mpsc::Sender<u32>) {
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetMessageW, SetWindowsHookExW, UnhookWindowsHookEx, MSG, WH_KEYBOARD_LL,
    };
    // SAFETY: the hook procedure lives as long as the program; the message loop is this thread's
    unsafe {
        let Ok(h) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(key_proc), None, 0) else {
            log_error(
                "overlay",
                "the keyboard hook could not be set; Tab is looked at instead",
            );
            let _ = id.send(0);
            return;
        };
        HOOK_OK.store(true, SeqCst);
        let _ = id.send(GetCurrentThreadId());
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
        let _ = UnhookWindowsHookEx(h);
        HOOK_OK.store(false, SeqCst);
    }
}

fn end_hook(t: u32) {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};
    if t != 0 {
        // SAFETY: a plain message to the hook's thread
        unsafe {
            let _ = PostThreadMessageW(t, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}

async fn run() {
    let prices = std::sync::Arc::new(item_prices().await);
    // a window that can't be made is tried again a few times, 5 s apart – never in a loop
    let (mut tries, mut tried_at) = (1u32, now_ms());
    let mut win = open();
    let (mut fetched, mut data, mut sent) = (0i64, Value::Null, false);
    let (mut placed, mut placed_at): (Option<(i32, i32, u32, u32)>, i64) = (None, 0);
    SPOT_OK.store(false, SeqCst);
    ON_SCREEN.store(false, SeqCst);
    TAB.store(false, SeqCst);
    let (id_tx, id_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || hook_thread(id_tx));
    let hook_id = id_rx
        .recv_timeout(std::time::Duration::from_secs(2))
        .unwrap_or(0);
    // the numbers are read by a task of their own: the loop never waits for the game's answer
    let (tx, rx) = std::sync::mpsc::channel::<Option<Value>>();
    let mut asking = false;
    // ahead of Tab: the numbers are read every 3 s while the game is in front (every second while
    // shown) and drawn at once, the spot is worked out every second. Without the hook, Tab is looked
    // at every 15 ms here instead (with it, the loop runs every 100 ms).
    while game_on() && wanted() {
        if win.is_none() && tries < 4 && now_ms() - tried_at > 5000 {
            tries += 1;
            tried_at = now_ms();
            win = open();
        }
        let front = front_is_game();
        let hook = HOOK_OK.load(SeqCst);
        if !hook {
            put(front && tab_down());
        } else if !front && ON_SCREEN.load(SeqCst) {
            // another window came to the front with Tab still down
            put(false);
        }
        // the strip goes where the scoreboard is (again when the game window moved or changed size)
        if front && now_ms() - placed_at > 1000 {
            placed_at = now_ms();
            if let (Some(w), Some(r)) = (&win, game_rect()) {
                let spot = board_spot(r);
                if placed != Some(spot) {
                    let _ = w.set_size(tauri::PhysicalSize::new(spot.2, spot.3));
                    SPOT_X.store(spot.0, SeqCst);
                    SPOT_Y.store(spot.1, SeqCst);
                    SPOT_OK.store(true, SeqCst);
                    if ON_SCREEN.load(SeqCst) {
                        let _ = w.set_position(tauri::PhysicalPosition::new(spot.0, spot.1));
                    }
                    placed = Some(spot);
                }
            }
        }
        // the game is asked only while it is in front (its answers cost it time too)
        let shown = ON_SCREEN.load(SeqCst);
        if !asking && front && now_ms() - fetched > if shown { 1000 } else { 3000 } {
            fetched = now_ms();
            asking = true;
            let (tx, prices) = (tx.clone(), prices.clone());
            tauri::async_runtime::spawn(async move {
                let _ = tx.send(read_game(&prices).await);
            });
        }
        if let Ok(got) = rx.try_recv() {
            asking = false;
            if let Some(d) = got {
                if d != data {
                    data = d;
                    sent = false;
                }
            }
        }
        // drawn now, off the screen: on Tab it only has to be moved
        if !sent && !data.is_null() && READY.load(SeqCst) {
            let _ = app().emit_to(LABEL, "overlay", json!({ "show": true, "d": data }));
            sent = true;
        }
        sleep(if hook { 100 } else { 15 }).await;
    }
    end_hook(hook_id);
    WIN.store(0, SeqCst);
    if let Some(w) = app().get_webview_window(LABEL) {
        let _ = w.close();
    }
    RUNNING.store(false, SeqCst);
}

/// The window: see-through, clicks go through, no focus; off the screen until Tab moves it onto the
/// scoreboard's middle (`board_spot`).
fn open() -> Option<WebviewWindow> {
    // shown from the start, off the screen: Tab only moves it (see `put`)
    let w = overlay_window(
        LABEL,
        "overlay.html",
        "Rift Switch overlay",
        (W, H),
        &READY,
        true,
    )?;
    if let Ok(h) = w.hwnd() {
        WIN.store(h.0 as isize, SeqCst);
    }
    let _ = w.set_position(tauri::PhysicalPosition::new(AWAY, AWAY));
    Some(w)
}

/// Where overlay windows wait while nothing shows (physical pixels, off every screen).
const OFF: i32 = -10000;

/// An overlay window over the game: no frame, transparent, always on top, not in the taskbar, never
/// focused, clicks go through. Made off the screen, shown or not; `ready` turns true once its page has
/// loaded (what is sent before is lost). The same WebView2 start options as the main window: WebView2
/// refuses a second view with other ones ("the group or resource is not in the correct state").
pub(crate) fn overlay_window(
    label: &str,
    page: &str,
    title: &str,
    (w, h): (f64, f64),
    ready: &'static AtomicBool,
    visible: bool,
) -> Option<WebviewWindow> {
    if let Some(win) = app().get_webview_window(label) {
        return Some(win);
    }
    ready.store(false, SeqCst);
    let mut b = WebviewWindowBuilder::new(app(), label, WebviewUrl::App(page.into()))
        .title(title)
        .additional_browser_args(&crate::tray::browser_args())
        .inner_size(w, h)
        .position(f64::from(OFF), f64::from(OFF))
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .visible(visible)
        .on_page_load(move |_, p| {
            if p.event() == tauri::webview::PageLoadEvent::Finished {
                ready.store(true, SeqCst);
            }
        });
    if test_mode() {
        b = b.data_directory(data().join("webview"));
    }
    let win = b
        .build()
        .map_err(|e| log_error(label, &e.to_string()))
        .ok()?;
    let _ = win.set_ignore_cursor_events(true);
    // Windows puts a new window on the screen whatever position it was given
    let _ = win.set_position(tauri::PhysicalPosition::new(OFF, OFF));
    Some(win)
}

/// The client area of the window in front on the screen in physical pixels: (left, top, width,
/// height) – only used while that is the game (`front_is_game`).
pub(crate) fn game_rect() -> Option<(i32, i32, i32, i32)> {
    use windows::Win32::Foundation::{POINT, RECT};
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, GetForegroundWindow};
    // SAFETY: plain Win32 calls with stack values
    unsafe {
        let hwnd = game_window().unwrap_or_else(|| GetForegroundWindow());
        let mut r = RECT::default();
        GetClientRect(hwnd, &mut r).ok()?;
        let mut p = POINT { x: 0, y: 0 };
        if !ClientToScreen(hwnd, &mut p).as_bool() {
            return None;
        }
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        (w > 200 && h > 200).then_some((p.x, p.y, w, h))
    }
}

/// League's interface unit: the height (16:10 too: 1920×1200 measured 2026-12-11 on the minimap at
/// three sizes, the Tab strip and the scoreboard), less only on screens narrower than 16:10.
pub(crate) fn board_unit(w: i32, h: i32) -> f64 {
    f64::from(h).min(f64::from(w) * 10.0 / 16.0)
}

/// The strip down the scoreboard's middle for a game client area: (x, y, width, height), physical
/// pixels.
pub fn board_spot((left, top, w, h): (i32, i32, i32, i32)) -> (i32, i32, u32, u32) {
    let u = board_unit(w, h);
    let cx = f64::from(left) + f64::from(w) / 2.0;
    (
        (cx + (LINE_DX - STRIP_W / 2.0) * u).round() as i32,
        (f64::from(top) + STRIP_TOP * u).round() as i32,
        (STRIP_W * u).round().max(1.0) as u32,
        (STRIP_H * u).round().max(1.0) as u32,
    )
}

/// Tab held down (only asked while the game is the window in front).
pub(crate) fn tab_down() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_TAB};
    // SAFETY: plain Win32 call without pointers kept
    unsafe { GetAsyncKeyState(i32::from(VK_TAB.0)) as u16 & 0x8000 != 0 }
}

/// Shows a window without taking the focus from the game (Tauri's show() may activate it), or
/// hides it.
pub(crate) fn show_quietly(w: &WebviewWindow, on: bool) {
    use windows::Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{ShowWindow, SW_HIDE, SW_SHOWNOACTIVATE},
    };
    if let Ok(h) = w.hwnd() {
        // SAFETY: the window handle of a live Tauri window
        unsafe {
            let _ = ShowWindow(HWND(h.0 as _), if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
    }
}

/// The left mouse button is held (wherever the mouse is).
pub(crate) fn left_button_down() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
    // SAFETY: plain Win32 call without pointers kept
    unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) as u16 & 0x8000 != 0 }
}

/// Where the mouse is now (physical pixels) – for the overlays' hover: the game keeps the mouse, so
/// their pages see no mouse at all.
pub(crate) fn cursor() -> Option<(i32, i32)> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let mut p = POINT::default();
    // SAFETY: plain Win32 call
    unsafe { GetCursorPos(&mut p) }.ok()?;
    Some((p.x, p.y))
}

/// The last left click not taken yet: where the mouse was when the button went down (physical
/// pixels). A thread of its own looks every 15 ms – the overlays' loops look only every 250 ms, and a
/// quick click fell between two looks (the alert's × never closed, 2026-12-09).
pub(crate) fn take_click() -> Option<(i32, i32)> {
    watch_input();
    let v = CLICK.swap(i64::MIN, SeqCst);
    (v != i64::MIN).then(|| unpack(v))
}

/// Clicks and level-up keys (Ctrl+Q/W/E/R) since the caller's last look (`seen`: its counts then):
/// where the last of those clicks was, and whether such a key went down. Any number of callers –
/// `take_click` has one.
pub(crate) fn input_since(seen: &mut (u64, u64)) -> (Option<(i32, i32)>, bool) {
    watch_input();
    let (c, k) = (CLICK_N.load(SeqCst), LEVEL_KEY_N.load(SeqCst));
    let click = (c != seen.0).then(|| unpack(CLICK_AT.load(SeqCst)));
    let key = k != seen.1;
    *seen = (c, k);
    (click, key)
}

// x << 32 | y; CLICK is i64::MIN when taken
static CLICK: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(i64::MIN);
static CLICK_AT: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
static CLICK_N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static LEVEL_KEY_N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn unpack(v: i64) -> (i32, i32) {
    ((v >> 32) as i32, v as u32 as i32)
}

/// The thread that looks at the mouse button and the level-up keys: every 15 ms in a game, every
/// half second else (no overlay then – before 2026-12-11 every 15 ms for good once a game had begun).
fn watch_input() {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        use windows::Win32::Foundation::POINT;
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL};
        use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
        let held = |vk: i32| {
            // SAFETY: plain Win32 call without pointers kept
            unsafe { GetAsyncKeyState(vk) as u16 & 0x8000 != 0 }
        };
        let (mut was, mut keys_was) = (false, false);
        // in a game or not: asked about once a second (it takes the app's state for a moment)
        let (mut fast, mut asked) = (false, std::time::Instant::now());
        loop {
            if asked.elapsed().as_millis() >= 1000 || !fast {
                fast = crate::watcher::game_on();
                asked = std::time::Instant::now();
            }
            let down = left_button_down();
            if down && !was {
                let mut p = POINT::default();
                // SAFETY: plain Win32 call
                if unsafe { GetCursorPos(&mut p) }.is_ok() {
                    let v = (i64::from(p.x) << 32) | i64::from(p.y as u32);
                    CLICK.store(v, SeqCst);
                    CLICK_AT.store(v, SeqCst);
                    CLICK_N.fetch_add(1, SeqCst);
                }
            }
            was = down;
            // Ctrl with Q, W, E or R: League's keys for a skill point
            let keys = held(i32::from(VK_CONTROL.0)) && b"QWER".iter().any(|&k| held(i32::from(k)));
            if keys && !keys_was {
                LEVEL_KEY_N.fetch_add(1, SeqCst);
            }
            keys_was = keys;
            let ms = if fast { 15 } else { 500 };
            std::thread::sleep(std::time::Duration::from_millis(ms));
        }
    });
}

/// Keeps a shown overlay right over the game without moving or activating it. The game in front:
/// always on top (the game, borderless, can come over an always-on-top window when it takes the front
/// back – seen with the minimap timers). Another window in front: just above the game in the order of
/// windows, so that window covers the overlay as it covers the game, and what of the game can be seen
/// keeps its overlay (like Blitz's). Call it often: a click elsewhere changes the order at once.
pub(crate) fn keep_on_top(w: &WebviewWindow) {
    use windows::Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{
            SetWindowPos, HWND_NOTOPMOST, HWND_TOPMOST, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE,
            SWP_NOMOVE, SWP_NOSIZE,
        },
    };
    let Ok(h) = w.hwnd() else { return };
    let after = if front_is_game() {
        HWND_TOPMOST
    } else {
        // directly under the first other window above the game (a topmost window there leaves the
        // overlay topmost; none: the top of the windows that aren't topmost)
        window_above_game().unwrap_or(HWND_NOTOPMOST)
    };
    // SAFETY: the window handle of a live Tauri window
    unsafe {
        let _ = SetWindowPos(
            HWND(h.0 as _),
            after,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        );
    }
}

/// The nearest window above the game in the order of windows that isn't Rift Switch's own and isn't
/// always on top. None: the game is the top window that isn't always on top.
fn window_above_game() -> Option<windows::Win32::Foundation::HWND> {
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindow, GetWindowLongW, GetWindowThreadProcessId, IsWindowVisible, GWL_EXSTYLE,
        GW_HWNDPREV, WS_EX_TOPMOST,
    };
    let game = game_window()?;
    // SAFETY: plain Win32 calls on window handles
    unsafe {
        let me = GetCurrentProcessId();
        let mut h = GetWindow(game, GW_HWNDPREV).ok();
        // (a few hundred windows at most; the walk stops at the top)
        for _ in 0..2000 {
            let w = h?;
            let mut pid = 0u32;
            GetWindowThreadProcessId(w, Some(&mut pid));
            let topmost = (GetWindowLongW(w, GWL_EXSTYLE) as u32) & WS_EX_TOPMOST.0 != 0;
            if pid != me && !topmost && IsWindowVisible(w).as_bool() {
                return Some(w);
            }
            h = GetWindow(w, GW_HWNDPREV).ok();
        }
        None
    }
}

/// The window in front is the game's. Asked often (several loops, 100 ms apart), so the answer is
/// kept for the window it was found for and looked up again only when another window comes to front.
pub(crate) fn front_is_game() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    static LAST: AtomicIsize = AtomicIsize::new(0);
    static GAME: AtomicBool = AtomicBool::new(false);
    // SAFETY: plain Win32 call
    let hwnd = unsafe { GetForegroundWindow() }.0 as isize;
    if hwnd != 0 && hwnd == LAST.load(SeqCst) {
        return GAME.load(SeqCst);
    }
    let game = is_game(windows::Win32::Foundation::HWND(hwnd as _));
    LAST.store(hwnd, SeqCst);
    GAME.store(game, SeqCst);
    game
}

/// The game's window, wherever it is (found by League's window class and checked by its program).
pub(crate) fn game_window() -> Option<windows::Win32::Foundation::HWND> {
    use windows::core::w;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, IsWindow};
    static KNOWN: AtomicIsize = AtomicIsize::new(0);
    // SAFETY: plain Win32 calls
    unsafe {
        let k = HWND(KNOWN.load(SeqCst) as _);
        if !k.0.is_null() && IsWindow(k).as_bool() {
            return Some(k);
        }
        let h = FindWindowW(w!("RiotWindowClass"), None).ok()?;
        is_game(h).then(|| {
            KNOWN.store(h.0 as isize, SeqCst);
            h
        })
    }
}

/// The game can be seen: it is in front, or its window is up (not minimised) while another window is
/// in front – on another screen, or on its own screen covering part of it. The overlays then stay up
/// and `keep_on_top` keeps them just above the game, so a window over the game covers them too.
pub(crate) fn game_shown() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::IsIconic;
    if front_is_game() {
        return true;
    }
    let Some(game) = game_window() else {
        return false;
    };
    // SAFETY: plain Win32 call
    !unsafe { IsIconic(game) }.as_bool()
}

fn is_game(hwnd: windows::Win32::Foundation::HWND) -> bool {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    // SAFETY: the buffer outlives the call, the handle is closed
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return false;
        }
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok =
            QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
                .is_ok();
        let _ = CloseHandle(h);
        ok && String::from_utf16_lossy(&buf[..len as usize])
            .to_lowercase()
            .ends_with("league of legends.exe")
    }
}

/// Item id -> its whole price (League's item list, cached in assets.json).
pub(crate) async fn item_prices() -> HashMap<i64, i64> {
    live::game_assets(data()).await["items"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(id, x)| Some((id.parse().ok()?, x.get(3)?.as_i64()?)))
        .collect()
}

async fn read_game(prices: &HashMap<i64, i64>) -> Option<Value> {
    let players = riot::live_client("/liveclientdata/playerlist").await?;
    let me = riot::live_client("/liveclientdata/activeplayername").await?;
    lane_gold(&players, me.as_str()?, prices)
}

/// The lane pairs of the own team against the other: by position (draft and ranked), else in the
/// game's order. {total, rows: [{diff}], right} – diff > 0: the own side has more; right: the own team
/// is the scoreboard's right column (red side – the scoreboard keeps blue left).
pub fn lane_gold(players: &Value, me: &str, prices: &HashMap<i64, i64>) -> Option<Value> {
    let list = players.as_array()?;
    let mine = list.iter().find(|p| riot::player_id(p) == Some(me))?["team"].as_str()?;
    let gold = |p: &Value| -> i64 {
        p["items"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|i| {
                prices
                    .get(&i["itemID"].as_i64().unwrap_or(0))
                    .copied()
                    .unwrap_or(0)
                    * i["count"].as_i64().unwrap_or(1).max(1)
            })
            .sum()
    };
    let side = |own: bool| -> Vec<&Value> {
        let mut v: Vec<&Value> = list
            .iter()
            .filter(|p| (p["team"].as_str() == Some(mine)) == own)
            .collect();
        if v.iter()
            .all(|p| POSITIONS.contains(&p["position"].as_str().unwrap_or("")))
        {
            v.sort_by_key(|p| {
                POSITIONS
                    .iter()
                    .position(|x| Some(*x) == p["position"].as_str())
            });
        }
        v
    };
    let (a, b) = (side(true), side(false));
    let total: i64 =
        a.iter().map(|p| gold(p)).sum::<i64>() - b.iter().map(|p| gold(p)).sum::<i64>();
    let rows: Vec<Value> = a
        .iter()
        .zip(&b)
        .map(|(x, y)| json!({ "diff": gold(x) - gold(y) }))
        .collect();
    Some(json!({ "total": total, "rows": rows, "right": mine == "CHAOS" }))
}

/// Moves the window only (its size, place in the stack and page stay): one asynchronous call, nothing
/// for the page to lay out or draw again – dragging the benchmarks no longer judders (2026-12-11:
/// position and size set every 15 ms made the page lay out and draw itself on the CPU each time).
pub(crate) fn move_to(w: &WebviewWindow, x: i32, y: i32) {
    use windows::Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{
            SetWindowPos, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
        },
    };
    let Ok(h) = w.hwnd() else { return };
    // SAFETY: the window handle of a live Tauri window
    unsafe {
        let _ = SetWindowPos(
            HWND(h.0 as _),
            HWND::default(),
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strip_sits_on_the_middle_of_the_scoreboard() {
        // 5120×1440 (the screenshots): centred on the line between the teams
        assert_eq!(board_spot((0, 0, 5120, 1440)), (2385, 259, 346, 691));
        // 1920×1080 on a second screen to the right
        assert_eq!(board_spot((1920, 0, 1920, 1080)), (2749, 194, 259, 518));
        // 16:10 (1920×1200): still the height
        assert_eq!(board_spot((0, 0, 1920, 1200)).3, 576);
        // narrower than 16:10 (4:3): the width
        assert_eq!(board_spot((0, 0, 1440, 1080)).3, 432);
    }

    #[test]
    fn lane_pairs_by_position_with_the_item_values() {
        let prices: HashMap<i64, i64> = [(3078, 3300), (1055, 450), (3340, 0), (2003, 50)].into();
        let p = |id: &str, team: &str, pos: &str, champ: &str, items: Value| json!({ "riotId": id, "team": team, "position": pos, "rawChampionName": format!("game_character_displayname_{champ}"), "items": items });
        let list = json!([
            p(
                "Zed#1",
                "CHAOS",
                "MIDDLE",
                "Zed",
                json!([{ "itemID": 1055, "count": 1 }])
            ),
            p(
                "Me#EUW",
                "ORDER",
                "MIDDLE",
                "Ahri",
                json!([{ "itemID": 3078, "count": 1 }, { "itemID": 2003, "count": 2 }])
            ),
            p(
                "G#1",
                "ORDER",
                "TOP",
                "Garen",
                json!([{ "itemID": 1055, "count": 1 }])
            ),
            p(
                "D#1",
                "CHAOS",
                "TOP",
                "Darius",
                json!([{ "itemID": 3078, "count": 1 }, { "itemID": 3340, "count": 1 }])
            ),
        ]);
        let v = lane_gold(&list, "Me#EUW", &prices).unwrap();
        // top first: Garen 450 against Darius 3300; mid: Ahri 3400 against Zed 450
        assert_eq!(v["rows"], json!([{ "diff": -2850 }, { "diff": 2950 }]));
        assert_eq!(v["total"], 100);
        // blue side: the own team is the left column; Zed (red) sees it on the right
        assert_eq!(v["right"], false);
        assert_eq!(lane_gold(&list, "Zed#1", &prices).unwrap()["right"], true);
        // not in the game: nothing
        assert!(lane_gold(&list, "Other#1", &prices).is_none());
    }
}
