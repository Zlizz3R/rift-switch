//! The skill hint (setting "skillHint"): in a game, while a skill point is free, a white arrow above
//! the level-up button of the skill to take next and a gold frame around it – the order 1-18 of the
//! official games (builds.rs `of`, "seq"). The game's own Live Client Data API (port 2999) says the
//! level and the skills' ranks; nothing is sent to the game. The window lets clicks through (the
//! button below is clicked as always), never takes the focus and shows only while the game is the
//! window in front.
//!
//! Where the buttons are: measured on screenshots (5120×1440) at the smallest and the biggest
//! interface size. The ability bar is anchored at the bottom centre and grows with League's
//! "GlobalScale" (Config\game.cfg, [HUD], 0..1) – read again every few seconds.
use super::*;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

static RUNNING: AtomicBool = AtomicBool::new(false);
/// The window's page has loaded (events sent before are lost).
static READY: AtomicBool = AtomicBool::new(false);
const LABEL: &str = "skillhint";
/// In units of the game's height (`overlay::board_unit`), at GlobalScale 0 and 1: the Q button's
/// centre from the window's centre (x) and from its bottom (up), the step from one button to the
/// next, the button's size.
const Q_DX: (f64, f64) = (-0.1246, -0.1878);
// measured again in a game 2026-12-08 (5120x1440, scale 0.5): centre 179 px up, button 54 px
const Q_UP: (f64, f64) = (0.1005, 0.1479);
const STEP: (f64, f64) = (0.0405, 0.0614);
const SIZE: (f64, f64) = (0.0297, 0.0453);

fn wanted() -> bool {
    with(|c| c.st.set_bool("skillHint"))
}

/// A new game phase: the hint comes with the game (and goes after it).
pub(crate) fn on_phase(p: &str) {
    if crate::watcher::IN_GAME.contains(&p) && wanted() && !RUNNING.swap(true, SeqCst) {
        tauri::async_runtime::spawn(run());
    }
}

/// What is read once a game: the order 1-18 for the own champion and position.
struct Ask {
    seq: Option<String>,
}

async fn run() {
    // the window is made only when there is something to show, and hidden in between: no
    // see-through window lies over the game for nothing
    let (mut tries, mut tried_at) = (0u32, 0i64);
    let mut win: Option<WebviewWindow> = None;
    let mut ask = Ask { seq: None };
    let (mut scale, mut scale_at) = (hud_scale(), now_ms());
    let (mut next, mut asked_at): (Option<usize>, i64) = (None, 0);
    // what the window shows now: (slot, spot) – sent again only when it changes
    let mut shown: Option<(usize, (i32, i32, u32, u32))> = None;
    let mut hidden = true;
    while game_on() && wanted() {
        // no order for this champion (no official games yet): nothing to ask the game for
        if ask.seq.as_deref() == Some("") {
            sleep(2000).await;
            continue;
        }
        let front = overlay::front_is_game();
        if now_ms() - scale_at > 5000 {
            scale_at = now_ms();
            scale = hud_scale();
        }
        // the game is asked only while it is in front; every 600 ms is enough for a level-up
        if front && now_ms() - asked_at > 600 {
            asked_at = now_ms();
            next = next_skill(&mut ask).await;
        }
        let want = match (next, front) {
            (Some(slot), true) => overlay::game_rect().map(|r| (slot, hint_spot(r, scale))),
            _ => None,
        };
        if want.is_some() && win.is_none() && tries < 3 && now_ms() - tried_at > 5000 {
            tries += 1;
            tried_at = now_ms();
            win = open();
        }
        match (want, &win) {
            (Some((slot, spot)), Some(w)) if READY.load(SeqCst) => {
                if shown.map(|s| s.1) != Some(spot) {
                    let _ = w.set_position(tauri::PhysicalPosition::new(spot.0, spot.1));
                    let _ = w.set_size(tauri::PhysicalSize::new(spot.2, spot.3));
                }
                if shown != Some((slot, spot)) || hidden {
                    let _ = app().emit_to(
                        LABEL,
                        "skillhint",
                        json!({ "show": true, "slot": slot, "geo": hint_geo(scale) }),
                    );
                    if hidden {
                        overlay::show_quietly(w, true);
                    }
                    shown = Some((slot, spot));
                    hidden = false;
                }
            }
            (_, Some(w)) if !hidden => {
                let _ = app().emit_to(LABEL, "skillhint", json!({ "show": false }));
                overlay::show_quietly(w, false);
                hidden = true;
            }
            _ => {}
        }
        sleep(150).await;
    }
    if let Some(w) = app().get_webview_window(LABEL) {
        let _ = w.close();
    }
    RUNNING.store(false, SeqCst);
}

/// The next skill to take (0-3) while a point is free, else None. The order 1-18 is read once a game
/// (the champion and the position don't change).
async fn next_skill(ask: &mut Ask) -> Option<usize> {
    let me = riot::live_client("/liveclientdata/activeplayer").await?;
    if ask.seq.is_none() {
        ask.seq = Some(order_for_game(&me).await.unwrap_or_default());
    }
    pick_next(ask.seq.as_deref().unwrap_or(""), &me)
}

/// The skill to take next from the order and the active player ({level, abilities: {Q: {abilityLevel}}}):
/// the points spent so far say where in the order the game is.
pub fn pick_next(seq: &str, me: &Value) -> Option<usize> {
    let level = me["level"].as_u64()? as usize;
    let spent: usize = ["Q", "W", "E", "R"]
        .iter()
        .map(|k| me["abilities"][k]["abilityLevel"].as_u64().unwrap_or(0) as usize)
        .sum();
    if spent >= level {
        return None;
    }
    let c = seq.chars().nth(spent)?;
    "QWER".find(c)
}

/// The order 1-18 for the own champion on the own position (ARAM: the ARAM column; no position: the
/// champion's busiest one).
async fn order_for_game(me: &Value) -> Option<String> {
    let name = me["riotId"].as_str().or(me["summonerName"].as_str())?;
    let players = riot::live_client("/liveclientdata/playerlist").await?;
    let p = players
        .as_array()?
        .iter()
        .find(|p| p["riotId"].as_str().or(p["summonerName"].as_str()) == Some(name))?;
    let raw = p["rawChampionName"].as_str().unwrap_or("");
    let alias = raw.rsplit('_').next().unwrap_or("").to_lowercase();
    let champ =
        live::champions(data()).await.as_array()?.iter().find(|c| {
            c["alias"].as_str().map(str::to_lowercase).as_deref() == Some(alias.as_str())
        })?["id"]
            .as_i64()?;
    let mode = riot::live_client("/liveclientdata/gamestats")
        .await
        .and_then(|g| g["gameMode"].as_str().map(str::to_string))
        .unwrap_or_default();
    let role = role_of(&mode, p["position"].as_str().unwrap_or(""));
    // no position (Practice Tool, custom games): the champion's most played one with an order
    let roles: Vec<&str> = if role.is_empty() {
        vec!["top", "jungle", "mid", "bot", "support"]
    } else {
        vec![role]
    };
    let cell = roles
        .into_iter()
        .map(|r| builds::of(data(), champ, r))
        .filter(|c| {
            c["skills"][0][0].is_string() || c["seq"].as_str().is_some_and(|x| !x.is_empty())
        })
        .max_by_key(|c| c["n"].as_u64().unwrap_or(0))?;
    let max = cell["skills"][0][0].as_str().unwrap_or("");
    Some(complete_seq(cell["seq"].as_str().unwrap_or(""), max))
}

/// The order 1-18: the official games' order as far as it goes, then on by the order the skills are
/// maxed ("QEW"): one point in each basic skill by level 3, R at 6, 11 and 16, else the first skill
/// in that order with a rank free (a skill's rank n needs level 2n-1). "" when there is neither.
pub fn complete_seq(seq: &str, max: &str) -> String {
    let order: Vec<usize> = max.chars().filter_map(|c| "QWE".find(c)).collect();
    let mut out: String = seq
        .chars()
        .filter(|c| "QWER".contains(*c))
        .take(18)
        .collect();
    if order.len() != 3 {
        return out;
    }
    let mut rank = [0usize; 4];
    for c in out.chars() {
        rank["QWER".find(c).unwrap_or(0)] += 1;
    }
    for lvl in out.len() + 1..=18 {
        let pick = if [6, 11, 16].contains(&lvl) && rank[3] < 3 {
            Some(3)
        } else if let Some(&s) = order.iter().find(|&&s| rank[s] == 0) {
            Some(s)
        } else {
            order
                .iter()
                .copied()
                .find(|&s| rank[s] < 5 && 2 * rank[s] < lvl)
        };
        let s = pick.unwrap_or(3);
        if s == 3 && rank[3] >= 3 {
            break;
        }
        rank[s] += 1;
        out.push(['Q', 'W', 'E', 'R'][s]);
    }
    out
}

/// The builds column for the game: ARAM (and Mayhem) its own, Summoner's Rift by the position, "" for
/// none (then the champion's busiest position fills in).
pub fn role_of(mode: &str, position: &str) -> &'static str {
    if mode == "ARAM" || mode == "KIWI" {
        return "aram";
    }
    match position {
        "TOP" => "top",
        "JUNGLE" => "jungle",
        "MIDDLE" => "mid",
        "BOTTOM" => "bot",
        "UTILITY" => "support",
        _ => "",
    }
}

/// League's interface size, 0..1 ("GlobalScale" in Config\game.cfg); 0.5 when it can't be read.
fn hud_scale() -> f64 {
    std::fs::read_to_string(
        std::path::Path::new(&riot::league_dir())
            .join("Config")
            .join("game.cfg"),
    )
    .ok()
    .and_then(|t| global_scale(&t))
    .unwrap_or(0.5)
}

pub fn global_scale(cfg: &str) -> Option<f64> {
    cfg.lines()
        .find_map(|l| l.trim().strip_prefix("GlobalScale="))
        .and_then(|v| v.trim().parse::<f64>().ok())
        .map(|v| v.clamp(0.0, 1.0))
}

fn lerp((a, b): (f64, f64), t: f64) -> f64 {
    a + (b - a) * t
}

/// The window over the four level-up buttons for a game client area: (x, y, width, height), physical
/// pixels. It reaches one button size left of Q and right of R, two above the buttons (the arrow)
/// and half a size below.
pub fn hint_spot((left, top, w, h): (i32, i32, i32, i32), scale: f64) -> (i32, i32, u32, u32) {
    let u = overlay::board_unit(w, h);
    let cx = f64::from(left) + f64::from(w) / 2.0;
    let (step, size) = (lerp(STEP, scale) * u, lerp(SIZE, scale) * u);
    let qx = cx + lerp(Q_DX, scale) * u;
    let y = f64::from(top + h) - lerp(Q_UP, scale) * u;
    (
        (qx - size).round() as i32,
        (y - 2.0 * size).round() as i32,
        (3.0 * step + 2.0 * size).round().max(1.0) as u32,
        (2.5 * size).round().max(1.0) as u32,
    )
}

/// Where the buttons are inside that window, as fractions for skillhint.js: the first centre (x, y),
/// the step and the size – x and step of the width, y and size of the height (size also of the width).
pub fn hint_geo(scale: f64) -> Value {
    let (step, size) = (lerp(STEP, scale), lerp(SIZE, scale));
    let (ww, wh) = (3.0 * step + 2.0 * size, 2.5 * size);
    json!({ "x": size / ww, "y": 2.0 * size / wh, "step": step / ww, "w": size / ww, "h": size / wh })
}

/// The window: see-through, clicks go through, no focus; moved over the ability bar when a hint shows.
fn open() -> Option<WebviewWindow> {
    if let Some(w) = app().get_webview_window(LABEL) {
        return Some(w);
    }
    READY.store(false, SeqCst);
    let mut b = WebviewWindowBuilder::new(app(), LABEL, WebviewUrl::App("skillhint.html".into()))
        .title("Rift Switch skill hint")
        .additional_browser_args(&crate::tray::browser_args())
        .inner_size(200.0, 80.0)
        .position(-10000.0, -10000.0)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .visible(false)
        // what is sent before the page has loaded is lost: sent only once it has
        .on_page_load(|_, p| {
            if p.event() == tauri::webview::PageLoadEvent::Finished {
                READY.store(true, SeqCst);
            }
        });
    if test_mode() {
        b = b.data_directory(data().join("webview"));
    }
    let w = b
        .build()
        .map_err(|e| log_error("skillhint", &e.to_string()))
        .ok()?;
    let _ = w.set_ignore_cursor_events(true);
    Some(w)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_skill_follows_the_points_spent() {
        let me = |lvl: u64, q: u64, w: u64, e: u64, r: u64| {
            json!({ "level": lvl, "abilities": {
            "Q": { "abilityLevel": q }, "W": { "abilityLevel": w }, "E": { "abilityLevel": e }, "R": { "abilityLevel": r } } })
        };
        let seq = "QWEQQRQEQEERE";
        // level 1, nothing taken: Q
        assert_eq!(pick_next(seq, &me(1, 0, 0, 0, 0)), Some(0));
        // level 6 with five points spent: R
        assert_eq!(pick_next(seq, &me(6, 3, 1, 1, 0)), Some(3));
        // no point free: nothing
        assert_eq!(pick_next(seq, &me(6, 3, 1, 1, 1)), None);
        // the order runs out (few games reached that level): nothing
        assert_eq!(pick_next("QWE", &me(4, 1, 1, 1, 0)), None);
        assert_eq!(pick_next("", &me(1, 0, 0, 0, 0)), None);
    }

    #[test]
    fn the_order_is_completed_from_the_max_order() {
        // nothing from the official games: Q, E, W first, R at 6, 11, 16, Q maxed (rank 5 at 9), then E, W
        let s = complete_seq("", "QEW");
        assert_eq!(s, "QEWQQRQEQEREEWWRWW");
        assert_eq!(s.len(), 18);
        // the official order as far as it goes, then on
        assert_eq!(&complete_seq("QWEQ", "QEW")[..6], "QWEQQR");
        // a full order stays as it is; without a max order nothing is made up
        assert_eq!(complete_seq("QWEQQRQEQEERE", ""), "QWEQQRQEQEERE");
        assert_eq!(complete_seq("", ""), "");
    }

    #[test]
    fn the_window_sits_over_the_level_up_buttons() {
        assert_eq!(
            global_scale("[HUD]\r\nMinimapScale=3.0000\r\nGlobalScale=0.5000\r\n"),
            Some(0.5)
        );
        assert_eq!(global_scale("[HUD]\nFlipMiniMap=0\n"), None);
        // 5120×1440 at the smallest size: Q's button 0.1246 heights left of the centre, 0.1005 up
        let (x, y, w, h) = hint_spot((0, 0, 5120, 1440), 0.0);
        let u: f64 = 1440.0;
        assert_eq!(x, (2560.0 - 0.1246 * u - 0.0297 * u).round() as i32);
        assert_eq!(y, (1440.0 - 0.1005 * u - 2.0 * 0.0297 * u).round() as i32);
        assert_eq!(
            (w, h),
            (
                (3.0 * 0.0405 * u + 2.0 * 0.0297 * u).round() as u32,
                (2.5 * 0.0297 * u).round() as u32
            )
        );
        // the geometry for the page: Q's centre one size in, two sizes down
        let g = hint_geo(1.0);
        assert!((g["y"].as_f64().unwrap() - 0.8).abs() < 1e-9);
        assert_eq!(role_of("KIWI", "TOP"), "aram");
        assert_eq!(role_of("CLASSIC", "UTILITY"), "support");
    }
}
