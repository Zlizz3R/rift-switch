//! Objective timers (setting "objTimers"): when an inhibitor (Summoner's Rift, Howling Abyss) or a
//! nexus turret (Rift only: ARAM's stay down) falls, the time until it is back shows on the minimap,
//! on the spot where it stands (inhibitors 5:00, nexus turrets 3:00). On the Howling Abyss the health
//! relics' timers too (relics.rs). The game's own Live Client Data API (port 2999) tells what fell and
//! when ("InhibKilled", "TurretKilled", "InhibRespawned"); nothing is sent to the game. The window
//! covers the minimap, lets clicks through, never takes the focus, and is hidden while no timer runs
//! or the game can't be seen (overlay::game_shown).
//!
//! Where the minimap is: measured on screenshots (5120×1440) by its inhibitors' spots – at
//! MinimapScale 3 the map's square is 0.3542 heights big, 0.0147 heights from the right edge and
//! 0.0181 from the bottom; at 1.5 three quarters of that, at 0 half (gaps included). The interface
//! size (GlobalScale) doesn't change it. "MinimapScale" (0..3) and "FlipMiniMap" (left) come from
//! Config\game.cfg.
use super::*;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

static RUNNING: AtomicBool = AtomicBool::new(false);
/// The window's page has loaded (events sent before are lost).
static READY: AtomicBool = AtomicBool::new(false);
const LABEL: &str = "timers";
/// The benchmarks' own window: top right, under the game's FPS/ping line (bench.rs).
const BENCH_LABEL: &str = "bench";
/// The HUD's top right strip (score, K/D/A, CS, clock) in heights: width from the right edge, height.
const HUD_TOP_W: f64 = 0.36;
const HUD_TOP_H: f64 = 0.032;
static BENCH_READY: AtomicBool = AtomicBool::new(false);
/// The objective alert's own window: under the FPS line beside the benchmarks (above the minimap it
/// covered the teammates' health bars and the enemies' death timers, user 2026-12-11). The timers'
/// page in its alert mode.
const ALERT_LABEL: &str = "alert";
static ALERT_READY: AtomicBool = AtomicBool::new(false);
/// Its home in interface units (measured 2026-12-09, 5120×1440: the ping line ends 60 px down at
/// the right edge): top, right gap.
const BENCH_TOP: f64 = 0.05;
const BENCH_RIGHT: f64 = 0.006;
/// Seconds until a structure is back.
const INHIB_BACK: f64 = 300.0;
const NEXUS_TURRET_BACK: f64 = 180.0;
/// The big monsters' spawns, from the user's stored games (2026-12-09, ranked and normal, earliest
/// kills over ~300 games: voidgrubs 8:07, herald 15:17, dragon 5:23, baron 20:13): voidgrubs 8:00,
/// herald 15:00 (both once, the top pit), dragon 5:00 and 5:00 after each kill (6:00 once a team
/// holds four – the elder), baron 20:00 and 6:00 after each kill (the top pit too).
const GRUBS_AT: f64 = 480.0;
const HERALD_AT: f64 = 900.0;
const DRAGON_AT: f64 = 300.0;
const DRAGON_BACK: f64 = 300.0;
const ELDER_BACK: f64 = 360.0;
const BARON_AT: f64 = 1200.0;
const BARON_BACK: f64 = 360.0;
/// The game shows its own timer from three minutes before a spawn on ("2m+", seen 2026-12-09):
/// Rift Switch's stops there.
const GAME_SHOWS: f64 = 180.0;
/// Voidgrubs still up leave 15 s before the herald comes (14:45), a herald still up 15 s before the
/// baron (19:45); the game's own timer shows those last seconds (seen in the practice tool
/// 2026-12-11).
const LEAVE_BEFORE: f64 = 15.0;
/// The top river pit (voidgrubs, herald, baron) and the dragon pit on the minimap (0..1, y from the top).
const PIT: (f64, f64) = (4950.0 / WORLD, 1.0 - 10400.0 / WORLD);
const DRAGON_PIT: (f64, f64) = (9866.0 / WORLD, 1.0 - 4414.0 / WORLD);
/// The game's own "GameEnd" event: the nexus is down.
pub fn game_ended(events: Option<&Value>) -> bool {
    events
        .and_then(|e| e["Events"].as_array())
        .is_some_and(|l| l.iter().any(|e| e["EventName"] == "GameEnd"))
}

/// The Rift's Tab strip (top centre, held Tab; seen 2026-12-09 on a 1440 px high screen): six boxes,
/// their middles this far from the centre in interface units – blue side's blue and red buff, the
/// top pit, the dragon, red side's red and blue buff. Only the buffs are read (the game reports no
/// buff kills; the others come from its events). A time shows there only in the last 3 minutes.
const RIFT_TAB: [f64; 6] = [-0.155, -0.101, -0.035, 0.035, 0.097, 0.151];
const RIFT_TAB_W: f64 = 0.36;
/// The four buff camps in the order of the strip's buff boxes (0, 1, 4, 5).
const BUFF_CAMPS: [(f64, f64); 4] = [
    (3821.0, 7901.0),
    (7765.0, 4020.0),
    (7101.0, 10900.0),
    (11032.0, 6990.0),
];
/// The map's square in units of the game's height at MinimapScale 3, and its gaps to the screen's
/// edge (right or left, bottom).
const MAP: f64 = 0.3542;
const GAP_SIDE: f64 = 0.0147;
const GAP_BOTTOM: f64 = 0.0181;
/// Summoner's Rift's size in game units (the minimap shows 0..WORLD both ways).
const WORLD: f64 = 14870.0;

fn timers_on() -> bool {
    with(|c| c.st.set_bool("objTimers"))
}
/// Which benchmarks and overlays the strip's gear shows switched on.
fn bench_opts() -> Value {
    with(|c| {
        let mut o = serde_json::Map::new();
        for k in [
            "benchCs",
            "benchGold",
            "benchKda",
            "benchKp",
            "benchAlerts",
            "benchTrinket",
            "objTimers",
        ] {
            o.insert(k.into(), json!(c.st.set_bool(k)));
        }
        // the menu in German when the app is
        o.insert("de".into(), json!(c.st.lang() == "de"));
        // where it is, which way and how big (the gear's menu changes it, dragging moves it)
        o.insert(
            "layout".into(),
            c.st.settings
                .get("benchLayout")
                .cloned()
                .unwrap_or(Value::Null),
        );
        Value::Object(o)
    })
}

/// The objective alerts above the minimap (setting "benchAlerts", switched in the gear's menu).
fn alerts_on() -> bool {
    with(|c| c.st.set_bool("benchAlerts"))
}

/// ARAM and its maps (the Howling Abyss 12, Butcher's Bridge 14, Koeshin's Crossing and the modes on
/// them – Mayhem too): all have the four health relics.
fn is_aram(map: i64, mode: &str) -> bool {
    matches!(map, 12 | 14) || mode.to_ascii_uppercase().contains("ARAM") || mode == "KIWI"
}

/// The minimap around the relics recorded for the relic detection (setting "relicRec"; a test copy
/// also with RS_RELIC_REC).
fn relic_rec_on() -> bool {
    with(|c| c.st.set_bool("relicRec"))
        || (test_mode() && std::env::var_os("RS_RELIC_REC").is_some())
}

/// The benchmarks' layout (setting "benchLayout": their gear's menu changes it, dragging them moves
/// them; user 2026-12-11): their block's top right corner in shares of the game's area (None: home,
/// under the ping), a row instead of a column, and the size (0.6–2).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BenchLayout {
    pub at: Option<(f64, f64)>,
    pub horiz: bool,
    pub size: f64,
}

pub fn bench_layout_of(v: &Value) -> BenchLayout {
    BenchLayout {
        at: match (v["x"].as_f64(), v["y"].as_f64()) {
            (Some(x), Some(y)) => Some((x.clamp(0.0, 1.0), y.clamp(0.0, 1.0))),
            _ => None,
        },
        horiz: v["horiz"] == true,
        size: v["size"].as_f64().unwrap_or(1.0).clamp(0.6, 2.0),
    }
}

fn bench_layout() -> BenchLayout {
    with(|c| bench_layout_of(c.st.settings.get("benchLayout").unwrap_or(&Value::Null)))
}

/// The page's font size in interface units at size 1 (bench.html counts in it), and the window in it:
/// a column 6 wide at the window's right with the menu left of it (40 × 20), or a row at its top right
/// with the menu under it (34 × 20, the row 2.6 high).
const BENCH_EM: f64 = 0.012;
const BENCH_V: (f64, f64) = (40.0, 20.0);
const BENCH_HZ: (f64, f64) = (34.0, 20.0);
const BENCH_COL: f64 = 6.0;
const BENCH_ROW: f64 = 2.6;

/// The block's corner (top right, physical pixels) for a layout: home under the ping, or where it
/// was put.
fn bench_corner((left, top, w, h): (i32, i32, i32, i32), l: &BenchLayout) -> (f64, f64) {
    let u = overlay::board_unit(w, h);
    l.at.map_or(
        (
            f64::from(left + w) - BENCH_RIGHT * u,
            f64::from(top) + BENCH_TOP * u,
        ),
        |(fx, fy)| {
            (
                f64::from(left) + fx * f64::from(w),
                f64::from(top) + fy * f64::from(h),
            )
        },
    )
}

/// The benchmarks' window for the game's client area, a layout and the block's corner (physical
/// pixels): (x, y, width, height), and "flip" – the menu on the other side where there is no room for
/// it (a column at the left edge: the menu right of it; a row at the bottom: the menu above it).
pub fn bench_spot(
    (left, top, w, h): (i32, i32, i32, i32),
    l: &BenchLayout,
    (ax, ay): (f64, f64),
) -> ((i32, i32, u32, u32), bool) {
    let em = BENCH_EM * overlay::board_unit(w, h) * l.size;
    let (ww, wh) = if l.horiz { BENCH_HZ } else { BENCH_V };
    let (ww, wh) = (ww * em, wh * em);
    let (x, y, flip) = if l.horiz {
        let flip = ay + wh > f64::from(top + h);
        (
            ax - ww,
            if flip { ay + BENCH_ROW * em - wh } else { ay },
            flip,
        )
    } else {
        let flip = ax - ww < f64::from(left);
        (if flip { ax - BENCH_COL * em } else { ax - ww }, ay, flip)
    };
    (
        (
            x.round() as i32,
            y.round() as i32,
            ww.round().max(1.0) as u32,
            wh.round().max(1.0) as u32,
        ),
        flip,
    )
}

/// The block's box in its window (shares: x, y, width, height), as its page measured it ("bench-box").
static BENCH_BOX: std::sync::Mutex<Option<[f64; 4]>> = std::sync::Mutex::new(None);
pub(crate) fn set_bench_box(b: [f64; 4]) {
    *BENCH_BOX
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(b);
}
fn bench_box() -> Option<[f64; 4]> {
    *BENCH_BOX
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A press on the benchmarks' block: where it went down, the block's corner then, where the corner
/// is now (None: not moved yet – let go so, it was a click) and the press in the window's shares.
struct BenchDrag {
    from: (i32, i32),
    start: (f64, f64),
    corner: Option<(f64, f64)>,
    press: (f64, f64),
}

/// Where a point (physical pixels) lies in the window, as shares of its width and height (None:
/// elsewhere).
fn share_in(spot: (i32, i32, u32, u32), (px, py): (i32, i32)) -> Option<(f64, f64)> {
    let (x, y) = (f64::from(px - spot.0), f64::from(py - spot.1));
    let (w, h) = (f64::from(spot.2), f64::from(spot.3));
    (x >= 0.0 && y >= 0.0 && x < w && y < h).then_some((x / w, y / h))
}

/// The benchmark strip above the minimap (bench.rs) shares this window and this loop.
fn bench_on() -> bool {
    with(|c| c.st.set_bool("bench"))
}
fn wanted() -> bool {
    timers_on() || bench_on()
}
/// The benchmark strip's height in minimap sizes.
/// (0.1 until 2026-12-11; the user found the alerts too small)
const STRIP: f64 = 0.16;

/// A new game phase: the timers come with the game (and go after it).
pub(crate) fn on_phase(p: &str) {
    if crate::watcher::IN_GAME.contains(&p) && wanted() && !RUNNING.swap(true, SeqCst) {
        tauri::async_runtime::spawn(run());
    }
}

/// Where a structure stands (game units) by its name in the game's events.
fn spot_of(name: &str) -> Option<(f64, f64)> {
    Some(match name {
        "Barracks_T1_L1" => (1171.0, 3571.0),
        "Barracks_T1_C1" => (3203.0, 3208.0),
        "Barracks_T1_R1" => (3452.0, 1236.0),
        "Barracks_T2_L1" => (11261.0, 13676.0),
        "Barracks_T2_C1" => (11598.0, 11667.0),
        "Barracks_T2_R1" => (13604.0, 11316.0),
        "Turret_T1_C_01_A" => (1748.0, 2270.0),
        "Turret_T1_C_02_A" => (2177.0, 1807.0),
        "Turret_T2_C_01_A" => (12611.0, 13084.0),
        "Turret_T2_C_02_A" => (13052.0, 12612.0),
        _ => return None,
    })
}

/// The game's newer names ("Inhib_TChaos_L1_P1_…", "Turret_TOrder_L1_P5_…", seen 2026-12-09 in the
/// Practice Tool) in the older ones `spot_of` knows: L0 bottom, L1 mid, L2 top (checked there: the top
/// inhibitor is L2); the inhibitor is P1,
/// the turrets P1–P3 from the inhibitor out, the nexus turrets P4 and P5 (mid lane only, see below). Older names
/// stay as they are.
fn old_name(name: &str) -> String {
    let parts: Vec<&str> = name.split('_').collect();
    let (kind, side, lane, pos) = match parts.as_slice() {
        [k, s, l, p, ..] => (*k, *s, *l, *p),
        _ => return name.to_string(),
    };
    let t = match side {
        "TOrder" => "T1",
        "TChaos" => "T2",
        _ => return name.to_string(),
    };
    let l = match lane {
        "L0" => "R",
        "L1" => "C",
        "L2" => "L",
        _ => return name.to_string(),
    };
    match (kind, pos) {
        ("Inhib", "P1") => format!("Barracks_{t}_{l}1"),
        // the two nexus turrets are numbered from each side's own view: blue's P4 is the old C_02,
        // red's the old C_01 (checked in the Practice Tool on 2026-12-09: blue's P4 sat the other way)
        ("Turret", "P4" | "P5") if l == "C" => {
            let first = (pos == "P4") == (t == "T2");
            format!("Turret_{t}_C_0{}_A", if first { 1 } else { 2 })
        }
        _ => name.to_string(),
    }
}

/// The timers running at game time `now` from the game's events: [{ "team": 100|200 (the side the
/// structure belongs to), "inhib": bool, "x", "y" (0..1 on the minimap, y from the top), "until"
/// (game time it is back) }], soonest first.
pub fn timers_from(events: &[Value], now: f64, aram: bool) -> Vec<Value> {
    // name → (fell at, back after, minimap spot, inhibitor, team)
    type Down = (String, f64, f64, (f64, f64), bool, i64);
    let mut down: Vec<Down> = vec![];
    for e in events {
        let t = e["EventTime"].as_f64().unwrap_or(0.0);
        match e["EventName"].as_str().unwrap_or("") {
            "InhibKilled" => {
                let n = e["InhibKilled"].as_str().unwrap_or("").to_string();
                down.retain(|d| d.0 != n);
                let spot = if aram {
                    aram_spot(&n)
                } else {
                    rift_spot(&old_name(&n))
                };
                if let Some((spot, team)) = spot {
                    down.push((n, t, INHIB_BACK, spot, true, team));
                }
            }
            "TurretKilled" => {
                let n = e["TurretKilled"].as_str().unwrap_or("").to_string();
                down.retain(|d| d.0 != n);
                // only the Rift's nexus turrets come back (ARAM's stay down)
                let old = old_name(&n);
                let rift = if !aram && (old.contains("_C_01_") || old.contains("_C_02_")) {
                    rift_spot(&old)
                } else {
                    None
                };
                if let Some((spot, team)) = rift {
                    down.push((n, t, NEXUS_TURRET_BACK, spot, false, team));
                }
            }
            "InhibRespawned" => {
                let n = e["InhibRespawned"].as_str().unwrap_or("");
                down.retain(|d| d.0 != n);
            }
            _ => {}
        }
    }
    let mut out: Vec<Value> = down
        .into_iter()
        .filter(|d| d.1 + d.2 > now)
        .map(|(_, at, back, (x, y), inhib, team)| {
            json!({ "team": team, "inhib": inhib, "x": x, "y": y, "until": at + back })
        })
        .collect();
    out.sort_by(|a, b| {
        a["until"]
            .as_f64()
            .partial_cmp(&b["until"].as_f64())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

/// The countdowns to the big monsters on the Rift at game time `now`, in the shape of `timers_from`
/// ("obj": "grubs" | "herald" | "dragon" | "baron"), each until the game's own timer takes over a
/// minute before the spawn. Only in games that have them (`mode`: CLASSIC, PRACTICETOOL). The top
/// pit shows one at a time: the voidgrubs, then the herald (from their spawn at 8:00), then the baron (once the
/// herald is taken, or from 18:00). `team_of`: a killer's team (100 / 200) – four dragons to one
/// team make the next the elder.
pub fn objectives(
    events: &[Value],
    now: f64,
    mode: &str,
    team_of: &dyn Fn(&str) -> Option<i64>,
) -> Vec<Value> {
    // the herald still up (never taken, the first baron not yet): the game shows no baron timer, ours
    // runs to the spawn
    let herald_up = !events
        .iter()
        .any(|e| matches!(e["EventName"].as_str(), Some("HeraldKill" | "BaronKill")));
    // likewise the herald while voidgrubs are up (three of them, each a "HordeKill"): no herald timer
    // in the game, ours runs to the spawn
    let grubs_up = events
        .iter()
        .filter(|e| e["EventName"] == "HordeKill")
        .count()
        < 3;
    spawns(events, now, mode, team_of)
        .into_iter()
        .filter_map(|(obj, at, (x, y))| {
            // the one up before leaves 15 s early: ours ends there ("off": hidden that long before)
            let held = (obj == "baron" && herald_up) || (obj == "herald" && grubs_up);
            let off = if held { LEAVE_BEFORE } else { GAME_SHOWS };
            (now < at - off).then(|| json!({ "obj": obj, "x": x, "y": y, "until": at, "off": off }))
        })
        .collect()
}

/// How long before a spawn the alert shows on the strip (Blitz's "objective alerts").
const ALERT_BEFORE: f64 = 60.0;

/// The alert for a big monster spawning within `ALERT_BEFORE`: { "text": "Drache 0:42" } – or Null.
pub fn spawn_alert(
    events: &[Value],
    now: f64,
    mode: &str,
    team_of: &dyn Fn(&str) -> Option<i64>,
    de: bool,
) -> Value {
    let Some((obj, at, _)) = spawns(events, now, mode, team_of)
        .into_iter()
        .filter(|&(_, at, _)| now >= at - ALERT_BEFORE && now < at)
        .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
    else {
        return Value::Null;
    };
    let name = match (obj, de) {
        ("grubs", true) => "Grubs",
        ("grubs", false) => "Voidgrubs",
        ("herald", true) => "Herold",
        ("herald", false) => "Herald",
        ("dragon", true) => "Drache",
        ("dragon", false) => "Dragon",
        ("elder", _) => "Elder",
        _ => "Baron",
    };
    let left = (at - now).ceil() as i64;
    json!({ "text": format!("{name} {}:{:02}", left / 60, left % 60), "key": format!("{obj}{at}") })
}

/// The next spawn of each pit: (what, game time, minimap spot) – the top pit one at a time, the
/// dragon pit ("elder" once a team holds four dragons).
fn spawns(
    events: &[Value],
    now: f64,
    mode: &str,
    team_of: &dyn Fn(&str) -> Option<i64>,
) -> Vec<(&'static str, f64, (f64, f64))> {
    if !matches!(mode, "CLASSIC" | "PRACTICETOOL") {
        return vec![];
    }
    let (mut dragon, mut baron, mut herald_taken) = (None::<f64>, None::<f64>, false);
    let mut drakes = std::collections::HashMap::<i64, u32>::new();
    let mut soul = false;
    for e in events {
        let t = e["EventTime"].as_f64().unwrap_or(0.0);
        match e["EventName"].as_str().unwrap_or("") {
            "DragonKill" => {
                if e["DragonType"] != "Elder" {
                    if let Some(team) = team_of(e["KillerName"].as_str().unwrap_or("")) {
                        let n = drakes.entry(team).or_default();
                        *n += 1;
                        soul |= *n >= 4;
                    }
                }
                dragon = Some(t);
            }
            "BaronKill" => baron = Some(t),
            "HeraldKill" => herald_taken = true,
            _ => {}
        }
    }
    let dragon_at = match dragon {
        None => DRAGON_AT,
        Some(t) => t + if soul { ELDER_BACK } else { DRAGON_BACK },
    };
    let baron_at = baron.map_or(BARON_AT, |t| t + BARON_BACK);
    let top = if now < GRUBS_AT {
        Some(("grubs", GRUBS_AT))
    } else if (GRUBS_AT..HERALD_AT).contains(&now) && !herald_taken {
        Some(("herald", HERALD_AT))
    } else if baron.is_some() || herald_taken || now >= HERALD_AT {
        // with the herald up the game shows no baron timer of its own: ours from 15:00 on
        Some(("baron", baron_at))
    } else {
        None
    };
    let dragon = Some((if soul { "elder" } else { "dragon" }, dragon_at));
    [(top, PIT), (dragon, DRAGON_PIT)]
        .into_iter()
        .filter_map(|(o, spot)| o.map(|(obj, at)| (obj, at, spot)))
        .collect()
}

/// The buff times read in the Rift's Tab strip: (camp 0..3 as `BUFF_CAMPS`, seconds left). `words`:
/// the reader's words with their middle's x in the strip, `w` the strip's width, `u` the interface
/// unit. Only "m:ss" up to 5:00 counts, near a buff box.
pub fn rift_tab_buffs(words: &[(f64, String)], w: f64, u: f64) -> Vec<(usize, f64)> {
    words
        .iter()
        .filter_map(|(cx, text)| {
            let t: String = text.chars().filter(|c| !c.is_whitespace()).collect();
            let (m, s) = t.split_once(':')?;
            if m.len() != 1 || s.len() != 2 || !t.chars().all(|c| c.is_ascii_digit() || c == ':') {
                return None;
            }
            let (m, s): (u32, u32) = (m.parse().ok()?, s.parse().ok()?);
            if s >= 60 || m * 60 + s > 300 {
                return None;
            }
            let off = (cx - w / 2.0) / u;
            let (slot, d) = RIFT_TAB
                .iter()
                .enumerate()
                .map(|(i, o)| (i, (o - off).abs()))
                .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))?;
            let camp = match slot {
                0 => 0,
                1 => 1,
                4 => 2,
                5 => 3,
                _ => return None,
            };
            (d < 0.03).then_some((camp, f64::from(m * 60 + s)))
        })
        .collect()
}

/// The buff timers still running at `now` from their times back ("obj": "buff").
/// Not in the last 3 minutes: the game shows its own time on the minimap then.
const BUFF_OWN_TIMER: f64 = 180.0;
fn buff_list(buffs: &[Option<f64>; 4], now: f64) -> Vec<Value> {
    buffs
        .iter()
        .zip(BUFF_CAMPS)
        .filter_map(|(u, (x, y))| {
            let u = (*u)?;
            (u > now + BUFF_OWN_TIMER)
                .then(|| json!({ "obj": "buff", "x": x / WORLD, "y": 1.0 - y / WORLD, "until": u }))
        })
        .collect()
}

/// A Summoner's Rift structure: its spot on the minimap (0..1, y from the top) and team.
fn rift_spot(name: &str) -> Option<((f64, f64), i64)> {
    let (x, y) = spot_of(name)?;
    Some((
        (x / WORLD, 1.0 - y / WORLD),
        if name.contains("_T1_") { 100 } else { 200 },
    ))
}

/// The side an ARAM structure belongs to ("Inhib_TOrder_…", "Turret_TChaos_…").
fn aram_team(name: &str) -> Option<i64> {
    if name.contains("_TOrder_") {
        Some(100)
    } else if name.contains("_TChaos_") {
        Some(200)
    } else {
        None
    }
}

/// An ARAM inhibitor: its spot on the minimap, measured on captures 2026-12-08 (a 510 px minimap).
/// ARAM's turrets, the nexus ones too, don't come back: None.
fn aram_spot(name: &str) -> Option<((f64, f64), i64)> {
    let team = aram_team(name)?;
    if !name.starts_with("Inhib_") {
        return None;
    }
    Some((
        if team == 100 {
            (0.243, 0.753)
        } else {
            (0.751, 0.261)
        },
        team,
    ))
}

/// Every inhibitor and nexus turret fallen 10 s before `now` (test copies only, RS_TIMERS_DEMO).
fn demo_events(now: f64) -> Vec<Value> {
    [
        ("InhibKilled", "Barracks_T1_L1"),
        ("InhibKilled", "Barracks_T1_C1"),
        ("InhibKilled", "Barracks_T1_R1"),
        ("InhibKilled", "Barracks_T2_L1"),
        ("InhibKilled", "Barracks_T2_C1"),
        ("InhibKilled", "Barracks_T2_R1"),
        ("TurretKilled", "Turret_T1_C_01_A"),
        ("TurretKilled", "Turret_T1_C_02_A"),
        ("TurretKilled", "Turret_T2_C_01_A"),
        ("TurretKilled", "Turret_T2_C_02_A"),
    ]
    .iter()
    .map(|(kind, name)| json!({ "EventName": kind, "EventTime": now - 10.0, kind.to_string(): name }))
    .collect()
}

/// The minimap's square for a game client area: (x, y, size), physical pixels.
pub fn map_spot(
    (left, top, w, h): (i32, i32, i32, i32),
    mm_scale: f64,
    flip: bool,
) -> (i32, i32, u32) {
    let u = overlay::board_unit(w, h);
    // size 0..3: from half to the full size, in a straight line (measured at 0, 1.5 and 3)
    let f = 0.5 + mm_scale.clamp(0.0, 3.0) / 6.0;
    let (size, side, bottom) = (MAP * f * u, GAP_SIDE * f * u, GAP_BOTTOM * f * u);
    let x = if flip {
        f64::from(left) + side
    } else {
        f64::from(left + w) - side - size
    };
    (
        x.round() as i32,
        (f64::from(top + h) - bottom - size).round() as i32,
        size.round().max(1.0) as u32,
    )
}

/// "MinimapScale" and "FlipMiniMap" from Config\game.cfg (3 and false when they can't be read).
pub fn minimap_cfg(cfg: &str) -> (f64, bool) {
    let val = |k: &str| {
        cfg.lines()
            .find_map(|l| l.trim().strip_prefix(k))
            .map(|v| v.trim().to_string())
    };
    let scale = val("MinimapScale=")
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or(3.0);
    let flip = val("FlipMiniMap=").is_some_and(|v| v == "1");
    (scale, flip)
}

fn read_cfg() -> (f64, bool) {
    std::fs::read_to_string(
        std::path::Path::new(&riot::league_dir())
            .join("Config")
            .join("game.cfg"),
    )
    .map(|t| minimap_cfg(&t))
    .unwrap_or((3.0, false))
}

/// The own team (100 or 200), read once a game.
/// Every player's names (Riot ID's name, summoner name) with their team (100 / 200), for whose kill
/// a monster was.
async fn player_teams() -> std::collections::HashMap<String, i64> {
    let mut m = std::collections::HashMap::new();
    let Some(list) = riot::live_client("/liveclientdata/playerlist").await else {
        return m;
    };
    for p in list.as_array().into_iter().flatten() {
        let team = if p["team"] == "CHAOS" { 200 } else { 100 };
        for k in ["riotIdGameName", "summonerName", "riotId"] {
            if let Some(n) = p[k].as_str().filter(|n| !n.is_empty()) {
                m.insert(n.to_string(), team);
            }
        }
    }
    m
}

async fn my_team() -> Option<u64> {
    let p = riot::live_me().await?;
    Some(if p["team"] == "CHAOS" { 200 } else { 100 })
}

async fn run() {
    let (mut tries, mut tried_at) = (0u32, 0i64);
    let mut win: Option<WebviewWindow> = None;
    let (mut cfg, mut cfg_at) = (read_cfg(), now_ms());
    let mut team: Option<u64> = None;
    // the players' teams by name (the dragons each team took: the elder after four)
    let mut names = std::collections::HashMap::<String, i64>::new();
    // Summoner's Rift only (None: not known yet)
    let mut rift: Option<bool> = None;
    let mut list: Vec<Value> = vec![];
    // the game's clock at the last answer, and when that answer came (the clock runs on from there)
    let (mut now, mut asked_at, mut clock_at) = (0.0f64, 0i64, 0i64);
    // the benchmarks: the own pace now and the targets (read once a game)
    let mut bench_now: Option<Value> = None;
    let mut targets: Option<Value> = None;
    let mut prices: Option<std::collections::HashMap<i64, i64>> = None;
    // the own CS read off the HUD's top right (the game's API counts it in tens), and when it was read
    let (mut hud_cs, mut hud_cs_at): (Option<f64>, i64) = (None, 0);
    // ARAM's health relics (relics.rs): read off the minimap and Tab; made when the map is known
    let mut aram = false;
    let mut relics: Option<relics::Relics> = None;
    // when the minimap was last read for them, and the recording for the relic detection (if on)
    let mut eye_at = 0i64;
    let mut rift_rec_tried = false;
    let mut rec: Option<relic_eye::Rec> = None;
    // the Rift's buffs: when each is back (game time), read from the Tab strip
    let mut buffs: [Option<f64>; 4] = [None; 4];
    // the objective alert above the minimap (a big monster within a minute), Null without one
    let mut alert = Value::Null;
    // the nexus is down: the game hides its interface (the minimap too) for the explosion – the
    // timers go with it (seen 2026-12-10: they stood on in the explosion)
    let mut ended = false;
    // the benchmarks' window and what it shows
    let mut bench_win: Option<WebviewWindow> = None;
    let mut bench_shown: Option<((i32, i32, u32, u32), String)> = None;
    let mut bench_raised_at = 0i64;
    let mut bench_drag: Option<BenchDrag> = None;
    // the alert's window and what it shows
    let mut alert_win: Option<WebviewWindow> = None;
    let mut alert_shown: Option<((i32, i32, u32, u32), String)> = None;
    let mut alert_raised_at = 0i64;
    // where the mouse was over each window at the last look (sent to the page when it changes)
    let mut alert_hov: Option<(f64, f64)> = None;
    let mut bench_hov: Option<(f64, f64)> = None;
    let mut grabbed_at = 0i64;
    let mut raised_at = 0i64;
    // what the window shows now: (spot, list) – sent again only when it changes
    let mut shown: Option<((i32, i32, u32, u32), String)> = None;
    let mut hidden = true;
    let mut win_hidden_from_capture = false;
    while game_on() && wanted() {
        // the chat's relic pings are read for the relics' timers (spells.rs)
        relics::set_chat_wanted(aram && timers_on() && relics.is_some());
        // off the Rift there are no structure timers: only the benchmarks (or nothing to ask)
        if rift == Some(false) && !aram && !bench_on() {
            sleep(5000).await;
            continue;
        }
        let front = overlay::game_shown();
        if now_ms() - cfg_at > 5000 {
            cfg_at = now_ms();
            cfg = read_cfg();
        }
        // the game is asked only while it is in front, once a second: a fallen structure's timer shows
        // (with the benchmarks: one "allgamedata" answer has the events, the clock and the scores)
        if front && now_ms() - asked_at > 1000 {
            asked_at = now_ms();
            let bench_wanted = bench_on();
            let (stats, events) = if bench_wanted {
                match riot::live_client("/liveclientdata/allgamedata").await {
                    Some(all) => {
                        if targets.is_none() {
                            if let Some((champ, pos, mode)) = bench::champ_and_pos(&all).await {
                                targets = Some(bench::targets(champ, &pos, &mode).await);
                            }
                        }
                        if prices.is_none() {
                            prices = Some(overlay::item_prices().await);
                        }
                        bench_now = bench::live(&all, prices.as_ref().unwrap()).map(|mut b| {
                            b["t"] = if b["vs"].is_null() {
                                targets.clone().unwrap_or(Value::Null)
                            } else {
                                b["vs"].clone()
                            };
                            b["opts"] = bench_opts();
                            b
                        });
                        // the own CS exactly: off the HUD every 3 seconds, used when it fits the API's
                        // (that one is the HUD's rounded down to tens)
                        if bench_now.is_some() && now_ms() - hud_cs_at > 3000 {
                            hud_cs_at = now_ms();
                            if let Some(r) = overlay::game_rect() {
                                hud_cs = read_hud_cs(r).await;
                            }
                        }
                        if let (Some(b), Some(cs)) = (bench_now.as_mut(), hud_cs) {
                            let minutes =
                                all["gameData"]["gameTime"].as_f64().unwrap_or(0.0) / 60.0;
                            let api = b["cs"].as_f64().unwrap_or(0.0) * minutes;
                            if minutes > 0.0 && cs >= api - 0.5 && cs < api + 10.5 {
                                b["cs"] = json!(cs / minutes);
                            }
                        }
                        (Some(all["gameData"].clone()), Some(all["events"].clone()))
                    }
                    None => (None, None),
                }
            } else {
                bench_now = None;
                match riot::live_client("/liveclientdata/gamestats").await {
                    Some(g) => (
                        Some(g),
                        riot::live_client("/liveclientdata/eventdata").await,
                    ),
                    None => (None, None),
                }
            };
            ended = ended || game_ended(events.as_ref());
            if stats.is_some() {
                crate::screen::follow_locale().await;
            }
            if let Some(g) = stats {
                rift = Some(g["mapNumber"].as_i64() == Some(11));
                let (map_no, mode) = (
                    g["mapNumber"].as_i64().unwrap_or(0),
                    g["gameMode"].as_str().unwrap_or("").to_string(),
                );
                aram = is_aram(map_no, &mode);
                now = g["gameTime"].as_f64().unwrap_or(0.0);
                clock_at = now_ms();
                if aram && relics.is_none() {
                    relics = Some(relics::Relics::new(map_no, &mode));
                    relics::chat_reset();
                    if relic_rec_on() {
                        rec = relic_eye::Rec::start(map_no, &mode);
                    }
                }
                // the Rift: the squares around the four buffs, to teach a buff detection (one try a
                // game)
                if rift == Some(true) && !rift_rec_tried && relic_rec_on() {
                    rift_rec_tried = true;
                    rec = relic_eye::Rec::start(map_no, &mode);
                }
                if let Some(r) = relics.as_mut() {
                    r.begin(now);
                }
                list = match (&events, timers_on() && (rift == Some(true) || aram)) {
                    (Some(ev), true) => {
                        timers_from(ev["Events"].as_array().map_or(&[][..], |v| v), now, aram)
                    }
                    _ => vec![],
                };
                if rift == Some(true) && timers_on() {
                    if names.is_empty() {
                        names = player_teams().await;
                    }
                    let team_of = |n: &str| names.get(n).copied();
                    let ev = events
                        .as_ref()
                        .and_then(|e| e["Events"].as_array())
                        .map_or(&[][..], |v| v);
                    let mode = g["gameMode"].as_str().unwrap_or("");
                    list.extend(objectives(ev, now, mode, &team_of));
                    alert = if alerts_on() {
                        let de = with(|c| c.st.lang()) == "de";
                        spawn_alert(ev, now, mode, &team_of, de)
                    } else {
                        Value::Null
                    };
                }
                // test copies (RS_DATA) with RS_TIMERS_DEMO: every structure down, to see the spots
                if test_mode() && std::env::var_os("RS_TIMERS_DEMO").is_some() && timers_on() {
                    list = timers_from(&demo_events(now), now, false);
                }
                if let (true, true, Some(r)) = (aram, timers_on(), relics.as_ref()) {
                    list.extend(r.list(now));
                }
                if rift == Some(true) && timers_on() {
                    list.extend(buff_list(&buffs, now));
                }
                if team.is_none() && !list.is_empty() {
                    team = my_team().await;
                }
            }
        }
        // the relics off the minimap: ~3 looks a second, 10 while a window is open (an icon over a
        // spot); the game not in front is a look with no picture (relics.rs treats it like the fog).
        // The timers' window is kept out of the picture (hide_from_capture), its labels never hide a
        // plus.
        let busy = relics.as_ref().is_some_and(relics::Relics::busy);
        if aram && timers_on() && now_ms() - eye_at >= if busy { 100 } else { 330 } {
            eye_at = now_ms();
            let at = now + (now_ms() - clock_at) as f64 / 1000.0;
            let rect = if front { overlay::game_rect() } else { None };
            let shot = match rect {
                Some(r) => {
                    let (x, y, s) = map_spot(r, cfg.0, cfg.1);
                    tauri::async_runtime::spawn_blocking(move || {
                        crate::screen::grab_rect(x, y, s as i32, s as i32)
                            .map(|px| (px, s as usize))
                    })
                    .await
                    .ok()
                    .flatten()
                }
                None => None,
            };
            if let Some(r) = relics.as_mut() {
                let map = shot
                    .as_ref()
                    .map(|(px, size)| relic_eye::Map { px, size: *size });
                r.look(at, map.as_ref());
                // the relics' pings in the chat (spells.rs reads it): their times, exact
                for (slot, when, left) in relics::take_chat() {
                    match left {
                        Some(l) => r.set_left(slot, when, l),
                        None => r.set_up(slot, when),
                    }
                }
                if let (Some(rc), Some(m)) = (rec.as_mut(), map.as_ref()) {
                    rc.frame(at, m, &r.spots());
                }
                list.retain(|t| t["heal"] != true);
                list.extend(r.list(at));
            }
        }
        // the chat's new lines (spells.rs reads them while a recording runs)
        if let Some(rc) = rec.as_mut() {
            rc.chat();
        }
        // recording on the Rift: the buffs' squares ~3 times a second, the whole map every 5 s
        if rift == Some(true) && front && rec.is_some() && now_ms() - eye_at >= 330 {
            eye_at = now_ms();
            let at = now + (now_ms() - clock_at) as f64 / 1000.0;
            if let Some(r) = overlay::game_rect() {
                let (x, y, s) = map_spot(r, cfg.0, cfg.1);
                let shot = tauri::async_runtime::spawn_blocking(move || {
                    crate::screen::grab_rect(x, y, s as i32, s as i32)
                })
                .await
                .ok()
                .flatten();
                if let (Some(px), Some(rc)) = (shot, rec.as_mut()) {
                    let spots: Vec<(f64, f64)> = BUFF_CAMPS
                        .iter()
                        .map(|&(x, y)| (x / WORLD, 1.0 - y / WORLD))
                        .collect();
                    rc.frame(
                        at,
                        &relic_eye::Map {
                            px: &px,
                            size: s as usize,
                        },
                        &spots,
                    );
                }
            }
        }
        // the relics' and the Rift's buffs' times from the Tab strip: the game reports no buff kills,
        // its Tab strip has their times
        if front
            && (aram || rift == Some(true))
            && timers_on()
            && overlay::tab_down()
            && now_ms() - grabbed_at > 1000
        {
            grabbed_at = now_ms();
            if let Some(r) = overlay::game_rect() {
                let at = now + (now_ms() - clock_at) as f64 / 1000.0;
                let (left, top, w, h) = r;
                let u = overlay::board_unit(w, h);
                let (bw, bh) = (
                    ((if aram { relics::TAB_W } else { RIFT_TAB_W }) * u).round() as i32,
                    (relics::TAB_H * u).round() as i32,
                );
                let bx = left + w / 2 - bw / 2;
                // the times are small (~12 px on a 1080 px screen): read at 1080 and 1200 px only
                // bigger (screenshots 2026-12-11), so always bigger
                let k = if u < 1300.0 { 3 } else { 2 };
                let words = tauri::async_runtime::spawn_blocking(move || {
                    crate::screen::grab_rect(bx, top, bw, bh)
                        .and_then(|px| crate::screen::read_words_scaled(px, bw, bh, k))
                })
                .await
                .ok()
                .flatten()
                .unwrap_or_default();
                let words: Vec<(f64, String)> = words
                    .iter()
                    .map(|w| (w.x + w.w / 2.0, w.text.clone()))
                    .collect();
                if aram {
                    if let Some(r) = relics.as_mut() {
                        let times = relics::tab_times(&words, f64::from(bw));
                        for &(slot, secs) in &times {
                            r.set_left(slot, at, secs);
                            if let Some(rc) = rec.as_mut() {
                                rc.tab(at, slot, secs);
                            }
                        }
                        let with: Vec<usize> = times.iter().map(|x| x.0).collect();
                        r.tab_without(at, &with);
                        // the reading's end: replays see the relics without a time
                        if let Some(rc) = rec.as_mut() {
                            rc.tab(at, 255, 0.0);
                        }
                        list.retain(|t| t["heal"] != true);
                        list.extend(r.list(at));
                    }
                } else {
                    for (camp, secs) in rift_tab_buffs(&words, f64::from(bw), u) {
                        buffs[camp] = Some(at + secs);
                        // the truth for a buff detection: slots 10–13 (the camps in BUFF_CAMPS' order)
                        if let Some(rc) = rec.as_mut() {
                            rc.tab(at, 10 + camp, secs);
                        }
                    }
                    list.retain(|t| t["obj"] != "buff");
                    list.extend(buff_list(&buffs, at));
                }
            }
        }
        // a click: the game keeps the mouse while it is in front, so a click never reaches the
        // windows – a press seen here over one goes to its page as a click there
        let click = overlay::take_click();
        let mouse = overlay::cursor();
        // over one of the windows: the loop runs faster so the hover follows the mouse
        let mut over = false;
        // the window: the minimap's square, with the alert strip on top (kept while alerts are on,
        // so the timers never move)
        if ended {
            list.clear();
            alert = Value::Null;
        }
        let strip = alerts_on() && rift == Some(true);
        let want = match (front, list.is_empty()) {
            (true, false) => overlay::game_rect().map(|r| {
                let (x, y, s) = map_spot(r, cfg.0, cfg.1);
                (x, y, s, s)
            }),
            _ => None,
        };
        if want.is_some() && win.is_none() && tries < 3 && now_ms() - tried_at > 5000 {
            tries += 1;
            tried_at = now_ms();
            win = open();
        }
        // in ARAM the minimap is read: the window's labels must never be in that picture
        if aram && !win_hidden_from_capture {
            if let Some(w) = &win {
                crate::screen::hide_from_capture(w);
                win_hidden_from_capture = true;
            }
        }
        match (want, &win) {
            (Some(spot), Some(w)) if READY.load(SeqCst) => {
                let key = serde_json::to_string(&list).unwrap_or_default();
                if shown.as_ref().map(|s| s.0) != Some(spot) {
                    let _ = w.set_position(tauri::PhysicalPosition::new(spot.0, spot.1));
                    let _ = w.set_size(tauri::PhysicalSize::new(spot.2, spot.3));
                }
                if shown.as_ref().map(|s| &s.1) != Some(&key) || hidden {
                    let _ = app().emit_to(
                        LABEL,
                        "timers",
                        json!({ "show": true, "now": now + (now_ms() - clock_at) as f64 / 1000.0, "team": team.unwrap_or(100), "list": list }),
                    );
                    if hidden {
                        overlay::show_quietly(w, true);
                    }
                    hidden = false;
                }
                // back on top now and then: the game can come over it
                if now_ms() - raised_at > 300 {
                    raised_at = now_ms();
                    overlay::keep_on_top(w);
                }
                shown = Some((spot, key));
            }
            (_, Some(w)) if !hidden => {
                let _ = app().emit_to(LABEL, "timers", json!({ "show": false }));
                overlay::show_quietly(w, false);
                hidden = true;
                shown = None;
            }
            _ => {}
        }
        // the benchmarks: their own window top right, under the ping
        let layout = bench_layout();
        let game = overlay::game_rect();
        // the objective alert: its own window under the FPS line, beside the benchmarks
        let alert_want = match (front && strip && !alert.is_null() && !ended, game) {
            (true, Some(r)) => {
                let (_, _, s) = map_spot(r, cfg.0, cfg.1);
                Some(alert_spot(r, s, bench_on().then_some(&layout)))
            }
            _ => None,
        };
        if alert_want.is_some() && alert_win.is_none() {
            alert_win = open_alert();
        }
        match (alert_want, &alert_win) {
            (Some(spot), Some(w)) if ALERT_READY.load(SeqCst) => {
                let key = alert.to_string();
                if alert_shown.as_ref().map(|s| s.0) != Some(spot) {
                    let _ = w.set_position(tauri::PhysicalPosition::new(spot.0, spot.1));
                    let _ = w.set_size(tauri::PhysicalSize::new(spot.2, spot.3));
                }
                if alert_shown.as_ref().map(|s| &s.1) != Some(&key) {
                    let _ = app().emit_to(
                        ALERT_LABEL,
                        "timers",
                        json!({ "show": true, "alert": alert }),
                    );
                    if alert_shown.is_none() {
                        overlay::show_quietly(w, true);
                    }
                }
                // the mouse over it: the page lights up its ×; a click closes it
                let hov = mouse.and_then(|c| share_in(spot, c));
                over |= hov.is_some();
                if hov != alert_hov {
                    alert_hov = hov;
                    let _ = app().emit_to(
                        ALERT_LABEL,
                        "timers-hover",
                        hov.map(|(x, y)| json!({ "x": x, "y": y })),
                    );
                }
                if let Some((fx, fy)) = click.and_then(|c| share_in(spot, c)) {
                    let _ = app().emit_to(ALERT_LABEL, "timers-click", json!({ "x": fx, "y": fy }));
                }
                if now_ms() - alert_raised_at > 300 {
                    alert_raised_at = now_ms();
                    overlay::keep_on_top(w);
                }
                alert_shown = Some((spot, key));
            }
            (_, Some(w)) if alert_shown.is_some() => {
                let _ = app().emit_to(ALERT_LABEL, "timers", json!({ "show": false }));
                overlay::show_quietly(w, false);
                alert_shown = None;
            }
            _ => {}
        }
        let bench_want = match (front, &bench_now, game) {
            (true, Some(_), Some(r)) => {
                let corner = bench_drag
                    .as_ref()
                    .and_then(|d| d.corner)
                    .unwrap_or_else(|| bench_corner(r, &layout));
                Some(bench_spot(r, &layout, corner))
            }
            _ => None,
        };
        if bench_want.is_some() && bench_win.is_none() {
            bench_win = open_bench();
        }
        match (bench_want, &bench_win) {
            (Some((spot, flip)), Some(w)) if BENCH_READY.load(SeqCst) => {
                let key = format!(
                    "{}{flip}{}",
                    bench_now.as_ref().map(Value::to_string).unwrap_or_default(),
                    layout.horiz
                );
                let was = bench_shown.as_ref().map(|s| s.0);
                if was != Some(spot) {
                    // only moved (dragging): the window alone, the page stays as it is
                    if was.is_some_and(|o| (o.2, o.3) == (spot.2, spot.3)) {
                        overlay::move_to(w, spot.0, spot.1);
                    } else {
                        let _ = w.set_position(tauri::PhysicalPosition::new(spot.0, spot.1));
                        let _ = w.set_size(tauri::PhysicalSize::new(spot.2, spot.3));
                    }
                }
                if bench_shown.as_ref().map(|s| &s.1) != Some(&key) {
                    let _ = app().emit_to(
                        BENCH_LABEL,
                        "bench",
                        json!({ "show": true, "b": bench_now, "flip": flip, "horiz": layout.horiz }),
                    );
                    if bench_shown.is_none() {
                        overlay::show_quietly(w, true);
                    }
                }
                // while dragging the page hears nothing of the mouse (it would draw itself each time)
                let hov = if bench_drag.is_some() {
                    bench_hov
                } else {
                    mouse.and_then(|c| share_in(spot, c))
                };
                over |= hov.is_some();
                if hov != bench_hov {
                    bench_hov = hov;
                    let _ = app().emit_to(
                        BENCH_LABEL,
                        "bench-hover",
                        hov.map(|(x, y)| json!({ "x": x, "y": y })),
                    );
                }
                // a press on the block: dragged, it moves it (saved where it is let go); let go
                // where it went down, a click. Elsewhere in the window (the menu) a click at once.
                let in_block = |c: (i32, i32)| {
                    share_in(spot, c).filter(|&(fx, fy)| {
                        bench_box().is_some_and(|b| {
                            fx >= b[0] && fx <= b[0] + b[2] && fy >= b[1] && fy <= b[1] + b[3]
                        })
                    })
                };
                let bench_click = |(fx, fy): (f64, f64)| {
                    let _ = app().emit_to(BENCH_LABEL, "bench-click", json!({ "x": fx, "y": fy }));
                };
                if let Some(c) = click {
                    match (in_block(c), game) {
                        (Some(p), Some(r))
                            if bench_drag.is_none() && overlay::left_button_down() =>
                        {
                            bench_drag = Some(BenchDrag {
                                from: c,
                                start: bench_corner(r, &layout),
                                corner: None,
                                press: p,
                            });
                        }
                        _ => {
                            if let Some(p) = share_in(spot, c) {
                                bench_click(p);
                            }
                        }
                    }
                }
                if let (Some(d), Some((left, top, gw, gh))) = (bench_drag.as_mut(), game) {
                    if overlay::left_button_down() {
                        if let Some(m) = mouse {
                            let (dx, dy) = (m.0 - d.from.0, m.1 - d.from.1);
                            if d.corner.is_some() || dx.abs() + dy.abs() > 5 {
                                // the whole block stays on the game's area
                                let b = bench_box().unwrap_or([0.8, 0.0, 0.2, 0.6]);
                                let bw = b[2] * f64::from(spot.2);
                                let bh = b[3] * f64::from(spot.3);
                                let (l, t) = (f64::from(left), f64::from(top));
                                d.corner = Some((
                                    (d.start.0 + f64::from(dx)).clamp(l + bw, l + f64::from(gw)),
                                    (d.start.1 + f64::from(dy))
                                        .clamp(t, (t + f64::from(gh) - bh).max(t)),
                                ));
                            }
                        }
                    } else if let Some(d) = bench_drag.take() {
                        match d.corner {
                            Some((cx, cy)) => {
                                let v = json!({
                                    "x": (cx - f64::from(left)) / f64::from(gw),
                                    "y": (cy - f64::from(top)) / f64::from(gh),
                                    "horiz": layout.horiz, "size": layout.size
                                });
                                with(|c| c.st.settings.insert("benchLayout".into(), v));
                                crate::save();
                            }
                            None => bench_click(d.press),
                        }
                    }
                }
                over |= bench_drag.is_some();
                if now_ms() - bench_raised_at > 300 {
                    bench_raised_at = now_ms();
                    overlay::keep_on_top(w);
                }
                bench_shown = Some((spot, key));
            }
            (_, Some(w)) if bench_shown.is_some() => {
                let _ = app().emit_to(BENCH_LABEL, "bench", json!({ "show": false }));
                overlay::show_quietly(w, false);
                bench_shown = None;
            }
            _ => {}
        }
        sleep(if bench_drag.is_some() {
            15
        } else if over {
            60
        } else if busy {
            100
        } else {
            250
        })
        .await;
    }
    if let Some(w) = app().get_webview_window(LABEL) {
        let _ = w.close();
    }
    if let Some(w) = app().get_webview_window(BENCH_LABEL) {
        let _ = w.close();
    }
    if let Some(w) = app().get_webview_window(ALERT_LABEL) {
        let _ = w.close();
    }
    relics::set_chat_wanted(false);
    RUNNING.store(false, SeqCst);
}

/// The own CS off the HUD's top right: "K/D/A  CS  mm:ss" – the number between the score and the clock.
async fn read_hud_cs((left, top, w, h): (i32, i32, i32, i32)) -> Option<f64> {
    let u = overlay::board_unit(w, h);
    let (bw, bh) = (
        (HUD_TOP_W * u).round() as i32,
        (HUD_TOP_H * u).round() as i32,
    );
    let bx = left + w - bw;
    let words = tauri::async_runtime::spawn_blocking(move || {
        crate::screen::grab_rect(bx, top, bw, bh)
            .and_then(|px| crate::screen::read_words(px, bw, bh))
    })
    .await
    .ok()
    .flatten()?;
    let mut words: Vec<(f64, String)> = words.iter().map(|w| (w.x, w.text.clone())).collect();
    words.sort_by(|a, b| a.0.total_cmp(&b.0));
    hud_cs(&words)
}

/// The HUD's top right strip read: the own CS is the number just before the clock, after the K/D/A.
pub fn hud_cs(words: &[(f64, String)]) -> Option<f64> {
    let t: Vec<&str> = words
        .iter()
        .map(|w| w.1.trim())
        .filter(|t| !t.is_empty())
        .collect();
    let clock = t.iter().position(|x| {
        let mut p = x.split(':');
        matches!((p.next(), p.next(), p.next()), (Some(m), Some(s), None) if !m.is_empty() && m.chars().all(|c| c.is_ascii_digit()) && s.len() == 2 && s.chars().all(|c| c.is_ascii_digit()))
    })?;
    // the icons between them are read as stray letters ("e" for the clock's): the K/D/A last before the
    // clock, the CS the first plain number after it
    let kda = t[..clock]
        .iter()
        .rposition(|x| x.matches('/').count() == 2)?;
    t[kda + 1..clock]
        .iter()
        .find(|x| !x.is_empty() && x.chars().all(|c| c.is_ascii_digit()))?
        .parse()
        .ok()
}

/// The benchmarks' window: see-through, clicks go through (seen here instead), no focus.
fn open_bench() -> Option<WebviewWindow> {
    overlay::overlay_window(
        BENCH_LABEL,
        "bench.html",
        "Rift Switch benchmarks",
        (300.0, 160.0),
        &BENCH_READY,
        false,
    )
}

/// The alert's window: the timers' page in its alert mode.
fn open_alert() -> Option<WebviewWindow> {
    overlay::overlay_window(
        ALERT_LABEL,
        "timers.html#alert",
        "Rift Switch alert",
        (200.0, 40.0),
        &ALERT_READY,
        false,
    )
}

/// The alert's window (x, y, width, height; physical pixels) for the game's client area and the
/// minimap's size (it keeps the size it had above the minimap: as wide, 0.16 of it high): under the
/// FPS line at the right edge – left of the benchmarks' column, or under their row, while they stand
/// at home (`bench`: their layout while they are on).
pub fn alert_spot(
    (left, top, w, h): (i32, i32, i32, i32),
    s: u32,
    bench: Option<&BenchLayout>,
) -> (i32, i32, u32, u32) {
    let u = overlay::board_unit(w, h);
    let (ww, wh) = (f64::from(s), (f64::from(s) * STRIP).round().max(1.0));
    let mut x = f64::from(left + w) - BENCH_RIGHT * u - ww;
    let mut y = f64::from(top) + BENCH_TOP * u;
    if let Some(l) = bench.filter(|l| l.at.is_none()) {
        let em = BENCH_EM * u * l.size;
        if l.horiz {
            y += BENCH_ROW * em + 0.004 * u;
        } else {
            x -= BENCH_COL * em + 0.006 * u;
        }
    }
    (x.round() as i32, y.round() as i32, ww as u32, wh as u32)
}

/// The window: see-through, clicks go through, no focus; moved over the minimap when a timer runs.
fn open() -> Option<WebviewWindow> {
    overlay::overlay_window(
        LABEL,
        "timers.html",
        "Rift Switch timers",
        (200.0, 200.0),
        &READY,
        false,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallen_structures_run_until_they_are_back() {
        let ev = json!([
            { "EventName": "GameStart", "EventTime": 0.0 },
            { "EventName": "TurretKilled", "EventTime": 900.0, "TurretKilled": "Turret_T2_L_03_A" },
            { "EventName": "InhibKilled", "EventTime": 1000.0, "InhibKilled": "Barracks_T2_C1" },
            { "EventName": "TurretKilled", "EventTime": 1100.0, "TurretKilled": "Turret_T2_C_01_A" },
            { "EventName": "InhibKilled", "EventTime": 1050.0, "InhibKilled": "Barracks_T1_L1" },
            { "EventName": "InhibRespawned", "EventTime": 1200.0, "InhibRespawned": "Barracks_T1_L1" }
        ]);
        let ev = ev.as_array().unwrap();
        // at 1200: the mid inhibitor (back at 1300) and the nexus turret (back at 1280); an outer
        // turret has no timer, the top inhibitor came back
        let l = timers_from(ev, 1200.0, false);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0]["until"], json!(1280.0));
        assert_eq!(l[0]["inhib"], json!(false));
        assert_eq!(l[1]["until"], json!(1300.0));
        assert_eq!(l[1]["team"], json!(200));
        // on the map: red's mid inhibitor up right
        assert!(l[1]["x"].as_f64().unwrap() > 0.7 && l[1]["y"].as_f64().unwrap() < 0.3);
        // past its time: gone
        assert_eq!(timers_from(ev, 1290.0, false).len(), 1);
        assert!(timers_from(ev, 1300.0, false).is_empty());
    }

    #[test]
    fn on_the_abyss_only_inhibitors_come_back() {
        let ev = json!([
            { "EventName": "TurretKilled", "EventTime": 300.0, "TurretKilled": "Turret_TChaos_L1_P1_1234" },
            { "EventName": "InhibKilled", "EventTime": 400.0, "InhibKilled": "Inhib_TChaos_L1_P1_5678" },
            { "EventName": "TurretKilled", "EventTime": 410.0, "TurretKilled": "Turret_TChaos_L1_P2_99" }
        ]);
        let ev = ev.as_array().unwrap();
        let l = timers_from(ev, 450.0, true);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0]["inhib"], json!(true));
        assert_eq!(l[0]["team"], json!(200));
        assert_eq!(l[0]["until"], json!(400.0 + INHIB_BACK));
        assert!(l[0]["x"].as_f64().unwrap() > 0.7);
        // on the Rift the mid inhibitor
        let l = timers_from(ev, 450.0, false);
        assert_eq!(l.len(), 1);
        assert_eq!(
            (l[0]["x"].clone(), l[0]["team"].clone()),
            (json!(11598.0 / WORLD), json!(200))
        );
    }

    /// Live, read only: the own CS off the running game's HUD (cargo test hud_live -- --ignored).
    #[test]
    #[ignore]
    fn hud_live() {
        let r = overlay::game_rect().expect("no game");
        let (left, top, w, h) = r;
        let u = overlay::board_unit(w, h);
        let (bw, bh) = (
            (HUD_TOP_W * u).round() as i32,
            (HUD_TOP_H * u).round() as i32,
        );
        let words = crate::screen::grab_rect(left + w - bw, top, bw, bh)
            .and_then(|px| crate::screen::read_words(px, bw, bh))
            .unwrap_or_default();
        println!(
            "{:?}",
            words
                .iter()
                .map(|w| (w.x as i32, w.text.clone()))
                .collect::<Vec<_>>()
        );
        let cs = tauri::async_runtime::block_on(read_hud_cs(r));
        println!("hud cs: {cs:?}");
    }

    #[test]
    fn the_baron_timer_runs_to_the_spawn_while_the_herald_is_up() {
        let none = |_: &str| None;
        let baron = |ev: &[Value], now: f64| {
            objectives(ev, now, "CLASSIC", &none)
                .into_iter()
                .any(|o| o["obj"] == "baron")
        };
        // herald up: from 15:00 on and through the last three minutes (the game shows none)
        assert!(baron(&[], 16.0 * 60.0));
        assert!(baron(&[], 19.5 * 60.0));
        // … until it leaves at 19:45: the game's own timer for the last 15 s
        assert!(!baron(&[], 19.0 * 60.0 + 46.0));
        // herald taken: the game shows its own from 17:00, ours stops there
        let taken = [json!({ "EventName": "HeraldKill", "EventTime": 900.0 })];
        assert!(baron(&taken, 16.0 * 60.0));
        assert!(!baron(&taken, 17.5 * 60.0));
        // the herald likewise while voidgrubs are up; all three taken: the game's own from 12:00
        let herald = |ev: &[Value], now: f64| {
            objectives(ev, now, "CLASSIC", &none)
                .into_iter()
                .any(|o| o["obj"] == "herald")
        };
        assert!(herald(&[], 13.0 * 60.0));
        // the voidgrubs leave at 14:45: the game's own then
        assert!(herald(&[], 14.0 * 60.0 + 44.0));
        assert!(!herald(&[], 14.0 * 60.0 + 46.0));
        let grubs: Vec<Value> = (0..3)
            .map(|i| json!({ "EventName": "HordeKill", "EventTime": 500.0 + f64::from(i) }))
            .collect();
        assert!(herald(&grubs, 11.0 * 60.0));
        assert!(!herald(&grubs, 13.0 * 60.0));
    }

    #[test]
    fn the_own_cs_is_read_off_the_hud() {
        let w = |t: &[&str]| {
            t.iter()
                .enumerate()
                .map(|(i, s)| (i as f64, s.to_string()))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            hud_cs(&w(&["1", "vs", "2", "1/0/0", "7", "02:17"])),
            Some(7.0)
        );
        assert_eq!(
            hud_cs(&w(&["0", "vs", "0", "12/3/9", "214", "31:05"])),
            Some(214.0)
        );
        // the clock or the score missing: nothing
        assert_eq!(hud_cs(&w(&["1/0/0", "7"])), None);
        assert_eq!(hud_cs(&w(&["vs", "7", "02:17"])), None);
    }

    #[test]
    fn the_rift_with_the_newer_names() {
        // as the Practice Tool said on 2026-12-09: red mid pushed, the inhibitor and a nexus turret down
        let ev = json!([
            { "EventName": "TurretKilled", "EventTime": 100.0, "TurretKilled": "Turret_TChaos_L1_P3_2254202041_0_1073742012" },
            { "EventName": "TurretKilled", "EventTime": 125.0, "TurretKilled": "Turret_TChaos_L1_P1_2220646803_0_1073742049" },
            { "EventName": "InhibKilled", "EventTime": 133.0, "InhibKilled": "Inhib_TChaos_L1_P1_1931666598_0_1073741882" },
            { "EventName": "TurretKilled", "EventTime": 259.0, "TurretKilled": "Turret_TChaos_L1_P5_342097928_0_1073741909" },
            { "EventName": "InhibKilled", "EventTime": 260.0, "InhibKilled": "Inhib_TOrder_L0_P1_1" }
        ]);
        let l = timers_from(ev.as_array().unwrap(), 300.0, false);
        // soonest first: the red inhibitor (433), the nexus turret (439), the blue inhibitor; the lane
        // turrets never
        assert_eq!(l.len(), 3);
        assert_eq!(l[0]["until"], json!(133.0 + INHIB_BACK));
        assert_eq!(l[1]["inhib"], json!(false));
        assert_eq!(l[1]["until"], json!(259.0 + NEXUS_TURRET_BACK));
        assert_eq!(l[2]["team"], json!(100));
        assert_eq!(old_name("Inhib_TOrder_L2_P1_9"), "Barracks_T1_L1");
        assert_eq!(old_name("Inhib_TOrder_L0_P1_9"), "Barracks_T1_R1");
        assert_eq!(old_name("Barracks_T1_L1"), "Barracks_T1_L1");
        assert_eq!(old_name("Turret_TOrder_L1_P4_3"), "Turret_T1_C_02_A");
        assert_eq!(old_name("Turret_TChaos_L1_P4_3"), "Turret_T2_C_01_A");
    }

    #[test]
    fn the_big_monsters_count_down_until_the_game_shows_its_own() {
        let none = |_: &str| None;
        let at = |l: &[Value], obj: &str| {
            l.iter()
                .find(|t| t["obj"] == obj)
                .and_then(|t| t["until"].as_f64())
        };
        // the start: voidgrubs 8:00, dragon 5:00
        let l = objectives(&[], 60.0, "CLASSIC", &none);
        assert_eq!(
            (at(&l, "grubs"), at(&l, "dragon")),
            (Some(480.0), Some(300.0))
        );
        // the last three minutes before the dragon: the game's own timer, none here
        assert_eq!(
            at(&objectives(&[], 250.0, "CLASSIC", &none), "dragon"),
            None
        );
        // 7:50 … 9:00: the herald in the top pit from 9:00; a dragon taken at 6:00 is back at 11:00
        let ev = json!([{ "EventName": "DragonKill", "EventTime": 360.0, "DragonType": "Fire", "KillerName": "A" }]);
        let l = objectives(ev.as_array().unwrap(), 470.0, "PRACTICETOOL", &none);
        assert_eq!((at(&l, "grubs"), at(&l, "dragon")), (None, Some(660.0)));
        assert_eq!(
            at(&objectives(&[], 600.0, "CLASSIC", &none), "herald"),
            Some(900.0)
        );
        // the herald taken: the baron at 20:00; a baron taken at 25:00 is back at 31:00
        let ev = json!([{ "EventName": "HeraldKill", "EventTime": 960.0 }, { "EventName": "BaronKill", "EventTime": 1500.0 }]);
        assert_eq!(
            at(
                &objectives(&ev.as_array().unwrap()[..1], 1000.0, "CLASSIC", &none),
                "baron"
            ),
            Some(1200.0)
        );
        assert_eq!(
            at(
                &objectives(ev.as_array().unwrap(), 1600.0, "CLASSIC", &none),
                "baron"
            ),
            Some(1860.0)
        );
        // four dragons to one team: the elder 6:00 later
        let ev: Vec<Value> = (0..4)
            .map(|i| json!({ "EventName": "DragonKill", "EventTime": 400.0 + 300.0 * f64::from(i), "DragonType": "Earth", "KillerName": "Me" }))
            .collect();
        let mine = |n: &str| (n == "Me").then_some(100);
        assert_eq!(
            at(&objectives(&ev, 1400.0, "CLASSIC", &mine), "elder"),
            Some(1300.0 + 360.0)
        );
        assert_eq!(
            at(&objectives(&ev, 1400.0, "CLASSIC", &none), "dragon"),
            Some(1300.0 + 300.0)
        );
        // an alert in the minute before a spawn
        assert_eq!(
            spawn_alert(&[], 250.0, "CLASSIC", &none, true)["text"],
            json!("Drache 0:50")
        );
        assert_eq!(
            spawn_alert(&[], 430.0, "CLASSIC", &none, false)["text"],
            json!("Voidgrubs 0:50")
        );
        assert!(spawn_alert(&[], 200.0, "CLASSIC", &none, true).is_null());
        assert_eq!(
            spawn_alert(&ev, 1610.0, "CLASSIC", &mine, true)["text"],
            json!("Elder 0:50")
        );
        assert!(objectives(&[], 60.0, "SWIFTPLAY", &none).is_empty());
        assert!(objectives(&[], 60.0, "ARAM", &none).is_empty());
    }

    #[test]
    fn the_timers_go_when_the_nexus_is_down() {
        let ev = json!({ "Events": [{ "EventName": "GameStart" }, { "EventName": "GameEnd", "Result": "Win" }] });
        assert!(game_ended(Some(&ev)));
        assert!(!game_ended(Some(
            &json!({ "Events": [{ "EventName": "GameStart" }] })
        )));
        assert!(!game_ended(None));
    }

    /// A Tab strip grabbed off a screenshot (BGRA rows): RS_TAB_PIC=file,w,h,u
    #[test]
    #[ignore]
    fn tab_strip_from_a_picture() {
        let v = std::env::var("RS_TAB_PIC").unwrap();
        let p: Vec<&str> = v.split(',').collect();
        let (w, h, u): (i32, i32, f64) = (
            p[1].parse().unwrap(),
            p[2].parse().unwrap(),
            p[3].parse().unwrap(),
        );
        let px = std::fs::read(p[0]).unwrap();
        for k in 1..=4 {
            let words = crate::screen::read_words_scaled(px.clone(), w, h, k).unwrap_or_default();
            let words: Vec<(f64, String)> = words
                .iter()
                .map(|x| (x.x + x.w / 2.0, x.text.clone()))
                .collect();
            println!("k{k} words {words:?}");
            println!("k{k} buffs {:?}", rift_tab_buffs(&words, f64::from(w), u));
        }
    }

    #[test]
    fn the_benchmarks_go_where_they_are_put() {
        let r = (0, 0, 1920, 1080);
        let home = bench_layout_of(&Value::Null);
        assert_eq!(
            home,
            BenchLayout {
                at: None,
                horiz: false,
                size: 1.0
            }
        );
        // home: under the ping, the column at the window's right, the menu left of it
        let c = bench_corner(r, &home);
        assert_eq!(bench_spot(r, &home, c), ((1395, 54, 518, 259), false));
        // put at the left edge, 1.5 times as big: the menu opens right of the column
        let l = bench_layout_of(&json!({ "x": 0.05, "y": 0.5, "size": 1.5 }));
        let ((x, y, w, _), flip) = bench_spot(r, &l, bench_corner(r, &l));
        assert!(flip && x == -21 && y == 540 && w == 778, "{x} {y} {w}");
        // a row at the bottom: the menu above it
        let l = bench_layout_of(&json!({ "x": 0.9, "y": 0.95, "horiz": true }));
        assert!(bench_spot(r, &l, bench_corner(r, &l)).1);
        assert_eq!(bench_layout_of(&json!({ "size": 9 })).size, 2.0);
    }

    #[test]
    fn buff_times_come_from_the_tab_strip() {
        // as on 2026-12-09, 1440 px high: the strip 518 px wide; "1:20 1:33 | 1:19 | 3:00"
        let (u, w) = (1440.0, 518.0);
        let at = |off: f64| w / 2.0 + off * u;
        let words = vec![
            (at(-0.155), "1:20".to_string()),
            (at(-0.101), "1:33".to_string()),
            (at(-0.035), "1:19".to_string()),
            (at(0.151), "3:00".to_string()),
            (at(0.0), "9:99".to_string()),
        ];
        assert_eq!(
            rift_tab_buffs(&words, w, u),
            vec![(0, 80.0), (1, 93.0), (3, 180.0)]
        );
        let l = buff_list(&[Some(300.0), None, Some(200.0), Some(50.0)], 60.0);
        assert_eq!(
            l.len(),
            1,
            "gone in its last 3 minutes: the game's own timer shows then"
        );
        assert_eq!(l[0]["obj"], json!("buff"));
        assert_eq!(l[0]["until"], json!(300.0));
    }

    #[test]
    fn the_alert_stands_under_the_fps_line_beside_the_benchmarks() {
        let r = (0, 0, 5120, 1440);
        let home = BenchLayout {
            at: None,
            horiz: false,
            size: 1.0,
        };
        // no benchmarks: at the right edge, under the FPS line (0.05 of 1440 = 72 px down)
        let (x, y, w, h) = alert_spot(r, 510, None);
        assert_eq!((y, w, h), (72, 510, 82));
        assert_eq!(x + w as i32, 5120 - 9);
        // their column at home: left of it
        let (x2, y2, _, _) = alert_spot(r, 510, Some(&home));
        assert!(x2 + 510 < 5120 - 9 - 100);
        assert_eq!(y2, 72);
        // their row: under it, at the edge
        let row = BenchLayout {
            horiz: true,
            ..home
        };
        let (x3, y3, _, _) = alert_spot(r, 510, Some(&row));
        assert_eq!(x3, x);
        assert!(y3 > 72 + 40);
        // moved somewhere else: the edge again
        let moved = BenchLayout {
            at: Some((0.5, 0.5)),
            ..home
        };
        assert_eq!(alert_spot(r, 510, Some(&moved)), (x, y, w, h));
    }

    #[test]
    fn the_window_lies_on_the_minimap() {
        // measured: 5120×1440, size 3: the square from x 4589, y 904, 510 big
        assert_eq!(map_spot((0, 0, 5120, 1440), 3.0, false), (4589, 904, 510));
        let (x, _, s) = map_spot((0, 0, 1920, 1080), 3.0, true);
        assert_eq!((x, s), (16, 383));
        // size 0: half (measured: the square from x 4854, 255 big), 1.5: three quarters (383)
        assert_eq!(map_spot((0, 0, 5120, 1440), 0.0, false).2, 255);
        assert_eq!(map_spot((0, 0, 5120, 1440), 1.5, false).2, 383);
        // 1920×1200 (screenshots 2026-12-11): the square ~425 px from x 1478 at size 3, ~318 at
        // 1.5, ~210 from x 1700 at 0
        assert_eq!(map_spot((0, 0, 1920, 1200), 3.0, false), (1477, 753, 425));
        assert_eq!(map_spot((0, 0, 1920, 1200), 1.5, false).2, 319);
        assert_eq!(map_spot((0, 0, 1920, 1200), 0.0, false).0, 1699);
        assert!((map_spot((0, 0, 5120, 1440), 0.0, false).0 - 4854).abs() <= 2);
        assert_eq!(
            minimap_cfg("[HUD]\r\nMinimapScale=1.5000\r\nFlipMiniMap=1\r\n"),
            (1.5, true)
        );
        assert_eq!(minimap_cfg(""), (3.0, false));
    }
}
