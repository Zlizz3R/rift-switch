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
//! width on screens narrower than 16:9), so the strip follows the game window's client area.
use super::*;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

static RUNNING: AtomicBool = AtomicBool::new(false);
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
    if crate::watcher::IN_GAME.contains(&p) && wanted() && !RUNNING.swap(true, SeqCst) {
        tauri::async_runtime::spawn(run());
    }
}

async fn run() {
    let prices = std::sync::Arc::new(item_prices().await);
    // a window that can't be made is tried again a few times, 5 s apart – never in a loop
    let (mut tries, mut tried_at) = (1u32, now_ms());
    let mut win = open();
    let (mut shown, mut fetched, mut data) = (false, 0i64, Value::Null);
    let (mut placed, mut placed_at): (Option<(i32, i32, u32, u32)>, i64) = (None, 0);
    // the numbers are read by a task of their own: the key is never kept waiting for the game's
    // answer (up to 2 × 800 ms when it is slow)
    let (tx, rx) = std::sync::mpsc::channel::<Option<Value>>();
    let mut asking = false;
    // instant on Tab: the numbers are fetched ahead (every 3 s while the game is in front, every
    // second while shown) and the strip is placed ahead; the key is looked at every 15 ms. The window
    // is hidden while Tab is up: no see-through window lies over the game and costs it frames
    let mut hidden = false;
    while game_on() && wanted() {
        if win.is_none() && tries < 4 && now_ms() - tried_at > 5000 {
            tries += 1;
            tried_at = now_ms();
            win = open();
        }
        let front = front_is_game();
        let held = front && tab_down();
        // the strip goes where the scoreboard is (again when the game window moved or changed size)
        if (held && !shown) || (front && now_ms() - placed_at > 1000) {
            placed_at = now_ms();
            if let (Some(w), Some(r)) = (&win, game_rect()) {
                let spot = board_spot(r);
                if placed != Some(spot) {
                    let _ = w.set_position(tauri::PhysicalPosition::new(spot.0, spot.1));
                    let _ = w.set_size(tauri::PhysicalSize::new(spot.2, spot.3));
                    placed = Some(spot);
                }
            }
        }
        if held && !shown && !data.is_null() {
            let _ = app().emit_to(LABEL, "overlay", json!({ "show": true, "d": data }));
            shown = true;
        } else if !held && shown {
            let _ = app().emit_to(LABEL, "overlay", json!({ "show": false }));
            shown = false;
        }
        if let (Some(w), true, true) = (&win, shown, hidden) {
            show_quietly(w, true);
            hidden = false;
        } else if let (Some(w), false, false) = (&win, shown, hidden) {
            show_quietly(w, false);
            hidden = true;
        }
        // the game is asked only while it is in front (its answers cost it time too)
        if !asking && front && now_ms() - fetched > if held { 1000 } else { 3000 } {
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
                let new = d != data;
                data = d;
                // shown: the new numbers at once (held with no numbers yet: they show now)
                if held && (new || !shown) {
                    let _ = app().emit_to(LABEL, "overlay", json!({ "show": true, "d": data }));
                    shown = true;
                }
            }
        }
        sleep(15).await;
    }
    if let Some(w) = app().get_webview_window(LABEL) {
        let _ = w.close();
    }
    RUNNING.store(false, SeqCst);
}

/// The window: see-through, clicks go through, no focus; moved onto the scoreboard's middle
/// (`board_spot`) as soon as the game is the window in front. Until then on the right of the main
/// screen.
fn open() -> Option<WebviewWindow> {
    if let Some(w) = app().get_webview_window(LABEL) {
        return Some(w);
    }
    let (x, y) = app()
        .primary_monitor()
        .ok()
        .flatten()
        .map(|m| {
            let s = m.scale_factor();
            let size = m.size();
            let p = m.position();
            (
                f64::from(p.x) / s + f64::from(size.width) / s - W - 12.0,
                f64::from(p.y) / s + (f64::from(size.height) / s - H) * 0.4,
            )
        })
        .unwrap_or((1600.0, 300.0));
    // the same WebView2 start options as the main window: WebView2 refuses a second view with other
    // ones ("the group or resource is not in the correct state")
    let mut b = WebviewWindowBuilder::new(app(), LABEL, WebviewUrl::App("overlay.html".into()))
        .title("Rift Switch overlay")
        .additional_browser_args(&crate::tray::browser_args())
        .inner_size(W, H)
        .position(x, y)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .visible(false);
    if test_mode() {
        b = b.data_directory(data().join("webview"));
    }
    let w = b
        .build()
        .map_err(|e| log_error("overlay", &e.to_string()))
        .ok()?;
    let _ = w.set_ignore_cursor_events(true);
    Some(w)
}

/// The client area of the window in front on the screen in physical pixels: (left, top, width,
/// height) – only used while that is the game (`front_is_game`).
pub(crate) fn game_rect() -> Option<(i32, i32, i32, i32)> {
    use windows::Win32::Foundation::{POINT, RECT};
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, GetForegroundWindow};
    // SAFETY: plain Win32 calls with stack values
    unsafe {
        let hwnd = GetForegroundWindow();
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

/// League's interface unit: the height, or less on screens narrower than 16:9.
pub(crate) fn board_unit(w: i32, h: i32) -> f64 {
    f64::from(h).min(f64::from(w) * 9.0 / 16.0)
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
fn tab_down() -> bool {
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

/// The window in front is the game's. Asked often (every 15 ms while a game runs), so the answer is
/// kept for the window it was found for and looked up again only when another window comes to front.
pub(crate) fn front_is_game() -> bool {
    use std::sync::atomic::AtomicIsize;
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    static LAST: AtomicIsize = AtomicIsize::new(0);
    static GAME: AtomicBool = AtomicBool::new(false);
    // SAFETY: plain Win32 call
    let hwnd = unsafe { GetForegroundWindow() }.0 as isize;
    if hwnd != 0 && hwnd == LAST.load(SeqCst) {
        return GAME.load(SeqCst);
    }
    let game = window_is_game();
    LAST.store(hwnd, SeqCst);
    GAME.store(game, SeqCst);
    game
}

fn window_is_game() -> bool {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    // SAFETY: the buffer outlives the call, the handle is closed
    unsafe {
        let hwnd = GetForegroundWindow();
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
async fn item_prices() -> HashMap<i64, i64> {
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
/// game's order. {total, rows: [{diff}]} – diff > 0: the own side has more.
pub fn lane_gold(players: &Value, me: &str, prices: &HashMap<i64, i64>) -> Option<Value> {
    let list = players.as_array()?;
    fn id_of(p: &Value) -> &str {
        p["riotId"]
            .as_str()
            .or(p["summonerName"].as_str())
            .unwrap_or("")
    }
    let mine = list.iter().find(|p| id_of(p) == me)?["team"].as_str()?;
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
    Some(json!({ "total": total, "rows": rows }))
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
        // narrower than 16:9 (1920×1200): the width decides
        assert_eq!(board_spot((0, 0, 1920, 1200)).3, 518);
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
        // not in the game: nothing
        assert!(lane_gold(&list, "Other#1", &prices).is_none());
    }
}
