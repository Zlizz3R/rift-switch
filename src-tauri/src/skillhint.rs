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
/// The trinket's slot from Q's centre in steps, and its size in steps (measured 2026-12-09,
/// 5120×1440, scale ≈ 0.5: Q at x 2340, the trinket at 2931, 38 px, a step 72.7 px).
const TRINKET_STEPS: f64 = 8.13;
const TRINKET_SIZE: f64 = 0.52;
/// The trinket's middle below the level-up buttons' middle, in steps (it sits on the ability bar's row,
/// the level-up buttons above it: 56 px at 5120×1440, scale 0.5, read in a game 2026-12-09).
const TRINKET_DY: f64 = 0.76;
/// How long the trinket's frame shows once its charges are full.
const TRINKET_MS: i64 = 3000;
/// How often the game is looked at for the shop while a hint shows.
const SHOP_EVERY_MS: i64 = 500;
/// How often the trinket's slot is read.
const TRINKET_EVERY_MS: i64 = 400;
/// Still full: the frame again after this long.
const TRINKET_AGAIN_MS: i64 = 60_000;
/// A charge more counts when the count before held this long (a charge takes far longer).
const TRINKET_HELD_MS: i64 = 3000;
/// The slot number the page takes for the trinket.
const TRINKET_SLOT: usize = 4;
/// A level-up button clicked or Ctrl+Q/W/E/R: the hint goes at once and the game is asked again this
/// much later (it has the point by then) – before 2026-12-11 the hint stayed until the next question,
/// up to 0.6 s and more after the point was spent.
const QUIET_MS: i64 = 700;

/// The trinket reminder (setting "benchTrinket", in Settings and in the benchmarks' gear menu).
fn trinket_on() -> bool {
    with(|c| c.st.set_bool("benchTrinket"))
}

/// The level-up hint (setting "skillHint"); each of the two runs without the other.
fn skill_on() -> bool {
    with(|c| c.st.set_bool("skillHint"))
}

fn wanted() -> bool {
    skill_on() || trinket_on()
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
    // the order the basic skills are maxed in ("QEW")
    max: String,
    // how the champion's skills go up (Udyr, the ones with R from level 1)
    kind: Kind,
    // the game clock has run (past the loading screen)
    started: bool,
    // the champion's level at the last question, and the basic skills that were full then
    level: i64,
    full: String,
    // the order is asked for again from then on (ms)
    again_at: i64,
}

async fn run() {
    // the window is made only when there is something to show, and hidden in between: no
    // see-through window lies over the game for nothing
    let (mut tries, mut tried_at) = (0u32, 0i64);
    let mut win: Option<WebviewWindow> = None;
    let mut ask = Ask {
        seq: None,
        max: String::new(),
        kind: Kind::Normal,
        started: false,
        level: 1,
        full: String::new(),
        again_at: 0,
    };
    let (mut scale, mut scale_at) = (hud_scale(), now_ms());
    let (mut next, mut asked_at): (Option<usize>, i64) = (None, 0);
    // what the window shows now: (slot, spot) – sent again only when it changes
    let mut shown: Option<(usize, (i32, i32, u32, u32))> = None;
    let mut hidden = true;
    // the trinket: its charges full at the last look, and until when its frame shows
    let (mut charges_was, mut trinket_until, mut trinket_at) = (None::<u32>, 0i64, 0i64);
    let mut trinket_shown_at = 0i64;
    let (mut last_read, mut same) = (None::<(u32, u32)>, 0u32);
    // since when the count reads as it does, and how long the one before held
    let (mut charges_since, mut held) = (now_ms(), 0i64);
    // clicks and level-up keys seen so far, and until when the hint stays away after one
    let mut seen = (0u64, 0u64);
    overlay::input_since(&mut seen);
    let mut quiet_until = 0i64;
    // the shop open at the last look, and when that was
    let (mut shop_open, mut shop_at) = (false, 0i64);
    while game_on() && wanted() {
        // no order for this champion (no official games yet): no level-up hint, the trinket still
        let no_order = ask.seq.as_deref() == Some("");
        // (augment cards up: the hint lay over what stands below the middle one)
        let front = overlay::game_shown() && !crate::augcards::choice_up();
        if now_ms() - scale_at > 5000 {
            scale_at = now_ms();
            scale = hud_scale();
        }
        // the point spent (a level-up button clicked, Ctrl+Q/W/E/R): the hint goes now
        let (click, key) = overlay::input_since(&mut seen);
        let skill_shown = !hidden && shown.is_some_and(|s| s.0 < TRINKET_SLOT);
        if skill_shown
            && overlay::front_is_game()
            && (key
                || click
                    .zip(overlay::game_rect())
                    .is_some_and(|(c, r)| level_button_at(r, scale, c).is_some()))
        {
            quiet_until = now_ms() + QUIET_MS;
            next = None;
            asked_at = 0;
        }
        // the game is asked only while it is in front; every 600 ms is enough for a level-up (every
        // 300 ms while the hint shows: spent another way, it goes sooner)
        let every = if skill_shown { 300 } else { 600 };
        if !skill_on() {
            next = None;
        } else if front && !no_order && now_ms() >= quiet_until && now_ms() - asked_at > every {
            asked_at = now_ms();
            next = next_skill(&mut ask).await;
        }
        // the trinket's charges, once a second: a charge more – its frame for 3 seconds; still full a
        // minute later – again (a reminder to use it)
        // not while a frame is up (or just gone): its light over the slot read as a cooldown, and the
        // count coming back after it as a charge more (2026-12-09)
        let frame_up =
            (!hidden && shown.map(|s| s.0) == Some(TRINKET_SLOT)) || now_ms() < trinket_until + 600;
        if trinket_on()
            && !frame_up
            && now_ms() - trinket_at > TRINKET_EVERY_MS
            && overlay::game_uncovered()
        {
            trinket_at = now_ms();
            let read = match overlay::game_rect() {
                Some(r) => trinket_charges(r, scale).await,
                None => None,
            };
            // a count only once read three times in a row: a use and a charge coming back flash on the
            // slot for up to 0.4 s and read as 0 or 2 (logged every 100 ms, 2026-12-09)
            same = if read.is_some() && read == last_read {
                same + 1
            } else {
                1
            };
            last_read = read;
            let steady = read.filter(|_| same >= 3);
            if let Some((n, max)) = steady {
                // a charge more (0 → 1, 1 → 2) after the lower count held a while – right after a use
                // the slot flashes and reads as none for a moment (2026-12-09) – or still full a
                // minute after the last frame
                if charges_was != Some(n) {
                    charges_since = now_ms();
                }
                let more = charges_was.is_some_and(|was| n > was) && held >= TRINKET_HELD_MS;
                if more || (n >= max && now_ms() - trinket_shown_at > TRINKET_AGAIN_MS) {
                    trinket_until = now_ms() + TRINKET_MS;
                    trinket_shown_at = now_ms();
                }
                charges_was = Some(n);
            }
            held = now_ms() - charges_since;
        }
        let next = if now_ms() < trinket_until {
            Some(TRINKET_SLOT)
        } else {
            next
        };
        // the shop open: nothing over it (the hint lay over its list and flickered with its numbers,
        // user 2026-12-16) – looked at before a hint shows, and twice a second while one does
        if next.is_none() {
            shop_at = 0;
        } else if front && now_ms() - shop_at >= SHOP_EVERY_MS {
            shop_at = now_ms();
            shop_open = tauri::async_runtime::spawn_blocking(|| {
                crate::perf::timed("skill hint shop", crate::shopnums::shop_open_now)
            })
            .await
            .unwrap_or(false);
        }
        let front = front && !(next.is_some() && shop_open);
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
                        json!({ "show": true, "slot": slot, "geo": hint_geo(scale),
                            "prio": label(ask.seq.as_deref().unwrap_or(""), &ask.max, ask.kind, ask.level, &ask.full) }),
                    );
                    if hidden {
                        // a moment for the page to draw the new frame: the window showed its last
                        // picture first (the frame of a skill sliding over to the trinket)
                        sleep(60).await;
                        overlay::show_quietly(w, true);
                    }
                    shown = Some((slot, spot));
                    hidden = false;
                }
                // over the game, under a window that covers it (overlay.rs)
                overlay::keep_on_top(w);
            }
            (_, Some(w)) if !hidden => {
                let _ = app().emit_to(LABEL, "skillhint", json!({ "show": false }));
                // the page clears its frame before the window goes, so it doesn't come back with it
                sleep(80).await;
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
    // the loading screen: the game answers already (level 1, no point spent) – nothing before the
    // clock runs; ARAM opens with a flight over the map without the interface (Koeshin's Crossing,
    // 2026-12-10: the interface back at about 10 s)
    if !ask.started {
        let g = riot::live_client("/liveclientdata/gamestats").await?;
        let t = g["gameTime"].as_f64()?;
        if t < start_after(g["mapNumber"].as_i64().unwrap_or(0)) {
            return None;
        }
        ask.started = true;
    }
    let me = riot::live_client("/liveclientdata/activeplayer").await?;
    ask.level = me["level"].as_i64().unwrap_or(1);
    ask.full = maxed(&me);
    if ask.seq.is_none() {
        // no answer this time: asked again in 5 s (it turned the hint off for the whole game)
        if now_ms() < ask.again_at {
            return None;
        }
        ask.again_at = now_ms() + 5000;
        let (seq, max, alias) = order_for_game(&me).await?;
        ask.seq = Some(seq);
        ask.max = max;
        ask.kind = kind_of(&alias);
    }
    let seq = ask.seq.as_deref().unwrap_or("");
    match ask.kind {
        Kind::Normal => pick_by_max(seq, &ask.max, &me),
        k => pick_next(seq, &me, k),
    }
}

/// How a champion's skills go up.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// R at 6, 11 and 16; the hint follows the first point and the max order
    Normal,
    /// Udyr: R is a stance like the others (four skills to 6)
    Udyr,
    /// R from level 1 without a point, more ranks at 6, 11 and 16 with one (Nidalee, Elise, Karma: R
    /// 4 ranks, basic skills 5): the whole order counts
    FreeR,
    /// Jayce: R from level 1 and never more (1 rank), his basic skills go to 6 – R is never a point
    /// (the hint told R at 6, user 2026-12-11)
    NoR,
}
/// By Riot's data (Data Dragon 16.24 `maxrank`: Jayce 6 6 6 1, Elise/Nidalee/Karma 5 5 5 4, Udyr
/// 6 6 6 6; every other champion 5 5 5 3 but Aphelios and Yuumi).
pub fn kind_of(alias: &str) -> Kind {
    match alias.to_lowercase().as_str() {
        "udyr" => Kind::Udyr,
        "jayce" => Kind::NoR,
        "nidalee" | "elise" | "karma" => Kind::FreeR,
        _ => Kind::Normal,
    }
}

/// The basic skills at their last rank ("Q" from level 9 on, mostly): 5, 6 for Udyr and Jayce, whom
/// the game's answer names only in a skill's internal name ("JayceToTheSkies", "UdyrQ").
pub fn maxed(me: &Value) -> String {
    let six = ["Q", "W", "E", "R"].iter().any(|k| {
        let id = me["abilities"][k]["id"].as_str().unwrap_or("");
        id.starts_with("Udyr") || id.starts_with("Jayce")
    });
    let most = if six { 6 } else { 5 };
    "QWE"
        .chars()
        .filter(|c| {
            me["abilities"][c.to_string()]["abilityLevel"]
                .as_u64()
                .is_some_and(|n| n >= most)
        })
        .collect()
}

/// The hint's label: the first point and the max order without R ("Lv1 Q · Max: Q › E › W"; the first
/// point only at level 1 – later it says nothing, user 2026-12-11); for the champions whose whole
/// order counts the order of the four (R first, not Udyr's). A skill that is `full` is gone from it
/// (user 2026-12-13).
pub fn label(seq: &str, max: &str, kind: Kind, level: i64, full: &str) -> String {
    let max: String = max.chars().filter(|c| "QWE".contains(*c)).collect();
    // Jayce reads like most (his R is no point)
    if !matches!(kind, Kind::Normal | Kind::NoR) || max.len() != 3 {
        return prio(seq, kind == Kind::Udyr)
            .chars()
            .filter(|c| (kind != Kind::NoR || *c != 'R') && !full.contains(*c))
            .map(String::from)
            .collect::<Vec<_>>()
            .join(" › ");
    }
    let first = seq
        .chars()
        .next()
        .filter(|c| level <= 1 && "QWE".contains(*c));
    let order = max
        .chars()
        .filter(|c| !full.contains(*c))
        .map(String::from)
        .collect::<Vec<_>>()
        .join(" › ");
    // "Max:" before the order: four letters in a row read as one sequence (user, 2026-12-11)
    match first {
        Some(f) => format!("Lv1 {f} · Max: {order}"),
        None => format!("Max: {order}"),
    }
}

/// The next skill for most champions: R whenever it can go up; levels 1-3 as the official games
/// take them (counted per skill); then the max order – the first skill in it with a rank free. The
/// order 1-18 per level is each level's most taken skill and need not fit together: Darius top read
/// "QEEQQ…" and a player who took W at 3 was told E until level 13 (2026-12-10).
pub fn pick_by_max(seq: &str, max: &str, me: &Value) -> Option<usize> {
    let order: Vec<usize> = max.chars().filter_map(|c| "QWE".find(c)).collect();
    if order.len() != 3 {
        return pick_next(seq, me, Kind::Normal);
    }
    let level = me["level"].as_u64()? as usize;
    let rank: Vec<usize> = ["Q", "W", "E", "R"]
        .iter()
        .map(|k| me["abilities"][k]["abilityLevel"].as_u64().unwrap_or(0) as usize)
        .collect();
    if rank.iter().sum::<usize>() >= level {
        return None;
    }
    let caps = rank_caps(level, Kind::Normal);
    let free = |i: usize| rank[i] < caps[i];
    if free(3) {
        return Some(3);
    }
    if level <= 3 {
        let mut planned = [0usize; 4];
        for c in seq.chars().take(3) {
            let Some(i) = "QWE".find(c) else { continue };
            planned[i] += 1;
            if planned[i] > rank[i] && free(i) {
                return Some(i);
            }
        }
    }
    order.into_iter().find(|&i| free(i))
}

/// The highest rank each skill (Q, W, E, R) can have at a level: a basic skill's rank n needs level
/// 2n-1 (at most 5), R comes at 6, 11 and 16 – Udyr's R is a basic skill (his four go to 6); R from
/// level 1 has a rank more (its basic skills to 5); Jayce's R stays at 1, his basic skills go to 6.
pub fn rank_caps(level: usize, kind: Kind) -> [usize; 4] {
    let basic = |max: usize| level.div_ceil(2).min(max);
    if kind == Kind::Udyr {
        return [basic(6); 4];
    }
    if kind == Kind::NoR {
        return [basic(6), basic(6), basic(6), 1];
    }
    if kind == Kind::FreeR {
        let r = 1 + [6, 11, 16].iter().filter(|&&l| level >= l).count();
        return [basic(5), basic(5), basic(5), r];
    }
    let r = [6, 11, 16].iter().filter(|&&l| level >= l).count();
    [basic(5), basic(5), basic(5), r]
}

/// A trinket's most charges: the yellow (Stealth Ward) and the red (Oracle Lens) 2, the blue
/// (Farsight) 1; others none.
pub fn trinket_max(item: i64) -> Option<u32> {
    match item {
        3340 | 3364 => Some(2),
        3363 => Some(1),
        _ => None,
    }
}

/// The charges from the white pixels on the slot: the count's box in the bottom right corner – a "1" is
/// narrow, a "2" about two thirds as wide as tall (read in a game 2026-12-09: 9 × 13 px) – and whether a
/// cooldown's number is in the middle. None: nothing readable.
pub fn charges_from(
    count: Option<(i32, i32, usize)>,
    cooling: Option<(i32, i32, usize)>,
    max: u32,
) -> Option<u32> {
    // none left: the game writes the cooldown big across the slot ("2:28") – it reaches into the
    // count's corner too, so it decides first (read in a game 2026-12-09)
    let cooling = cooling.is_some_and(|(_, h, n)| n >= 6 && h >= 5);
    if cooling {
        return Some(0);
    }
    let digit = count.filter(|(w, h, n)| *n >= 6 && *h >= 5 && *w >= 1);
    if let Some((w, h, _)) = digit {
        return Some(
            if f64::from(w) / f64::from(h) < 0.45 {
                1
            } else {
                2
            }
            .min(max),
        );
    }
    // no count drawn and no cooldown: one charge at most – full; two – unreadable
    (max == 1).then_some(1)
}

/// The own trinket's charges and their most: its kind from the game's item list (slot 6), the count
/// read off its slot on the screen – the game's item list doesn't tell charges.
/// The game time from which the hint shows: after the loading screen, in ARAM after its intro.
pub fn start_after(map: i64) -> f64 {
    if map == 12 {
        12.0
    } else {
        1.0
    }
}

async fn trinket_charges(rect: (i32, i32, i32, i32), scale: f64) -> Option<(u32, u32)> {
    let me = riot::live_client("/liveclientdata/activeplayer").await?;
    let players = riot::live_client("/liveclientdata/playerlist").await?;
    let name = riot::player_id(&me).unwrap_or_default().to_string();
    let item = players
        .as_array()
        .into_iter()
        .flatten()
        .find(|p| riot::player_id(p) == Some(name.as_str()))
        .and_then(|p| {
            p["items"]
                .as_array()?
                .iter()
                .find(|i| i["slot"].as_i64() == Some(6))?["itemID"]
                .as_i64()
        });
    let max = item.and_then(trinket_max)?;
    // the slot's middle and a step, physical pixels
    let (left, top, w, h) = rect;
    let u = overlay::board_unit(w, h);
    let step = lerp(STEP, scale) * u;
    let tx = f64::from(left) + f64::from(w) / 2.0 + lerp(Q_DX, scale) * u + TRINKET_STEPS * step;
    let ty = f64::from(top + h) - lerp(Q_UP, scale) * u + TRINKET_DY * step;
    // the count's corner (bottom right) and the middle (a cooldown's number), physical pixels
    let corner = (
        (tx + 0.02 * step).round() as i32,
        (ty - 0.02 * step).round() as i32,
        (0.3 * step).round() as i32,
        (0.36 * step).round() as i32,
    );
    // the middle's left half only: the count sits right of the middle and would read as a cooldown
    let middle = (
        (tx - 0.3 * step).round() as i32,
        (ty - 0.2 * step).round() as i32,
        (0.28 * step).round() as i32,
        (0.3 * step).round() as i32,
    );
    let read = tauri::async_runtime::spawn_blocking(move || {
        let grab = |(x, y, w, h): (i32, i32, i32, i32)| {
            crate::screen::grab_rect(x, y, w, h).map(|px| bright_box(&px, w, h))
        };
        crate::perf::timed("trinket", || Some((grab(corner)?, grab(middle)?)))
    })
    .await
    .ok()
    .flatten();
    let (count, cooling) = read?;
    Some((charges_from(count, cooling, max)?, max))
}

/// The white digits' box in a BGRA picture: (width, height, pixels) – None without any. The game draws
/// its numbers white; the icons under them are darker or coloured. Only pixels with a white neighbour
/// beside, above or below count: the cooldown's sweep is a thin diagonal line (it made a "1" as wide as
/// a "2", read in a game 2026-12-09).
fn bright_box(px: &[u8], w: i32, h: i32) -> Option<(i32, i32, usize)> {
    let white = |x: i32, y: i32| {
        x >= 0 && y >= 0 && x < w && y < h && {
            let i = ((y * w + x) * 4) as usize;
            px.get(i..i + 3).is_some_and(|p| p.iter().all(|c| *c > 190))
        }
    };
    let (mut x0, mut y0, mut x1, mut y1, mut n) = (i32::MAX, i32::MAX, -1, -1, 0usize);
    for y in 0..h {
        for x in 0..w {
            if white(x, y)
                && (white(x - 1, y) || white(x + 1, y) || white(x, y - 1) || white(x, y + 1))
            {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
                n += 1;
            }
        }
    }
    (n > 0).then_some((x1 - x0 + 1, y1 - y0 + 1, n))
}

/// The skill to take next while a point is free (else None), from the order and the active player
/// ({level, abilities: {Q: {abilityLevel}}}). R first whenever it can go up (not Udyr's); then the
/// order's first point that isn't taken yet – counted per skill, so points spent another way are
/// skipped, never a full skill suggested; past the order the skill maxed first (`prio`) with a rank
/// free.
pub fn pick_next(seq: &str, me: &Value, kind: Kind) -> Option<usize> {
    let udyr = kind == Kind::Udyr;
    let level = me["level"].as_u64()? as usize;
    let rank: Vec<usize> = ["Q", "W", "E", "R"]
        .iter()
        .map(|k| me["abilities"][k]["abilityLevel"].as_u64().unwrap_or(0) as usize)
        .collect();
    // R from level 1 is no point spent
    let given = usize::from(matches!(kind, Kind::FreeR | Kind::NoR) && rank[3] > 0);
    if rank.iter().sum::<usize>() >= level + given {
        return None;
    }
    let caps = rank_caps(level, kind);
    let free = |i: usize| rank[i] < caps[i];
    let no_r = kind == Kind::NoR;
    if !udyr && !no_r && free(3) {
        return Some(3);
    }
    let mut planned = [0usize; 4];
    for c in seq.chars() {
        let Some(i) = "QWER".find(c) else { continue };
        planned[i] += 1;
        if planned[i] > rank[i] && free(i) && (udyr || i != 3) {
            return Some(i);
        }
    }
    prio(seq, udyr)
        .chars()
        .filter_map(|c| "QWER".find(c))
        .find(|&i| free(i) && !(no_r && i == 3))
}

/// The order skills go up in, for the hint's label: R first (not Udyr's), then the basic skills by
/// when the order gives them their last point (the one maxed first first). "" without an order.
pub fn prio(seq: &str, udyr: bool) -> String {
    if seq.is_empty() {
        return String::new();
    }
    let keys: &[char] = if udyr {
        &['Q', 'W', 'E', 'R']
    } else {
        &['Q', 'W', 'E']
    };
    let mut by: Vec<(usize, char)> = keys
        .iter()
        .map(|&k| (seq.rfind(k).unwrap_or(usize::MAX), k))
        .collect();
    // a skill maxed early gets its last point early – but one barely taken also has an early last
    // point: by how many points it gets first, then by when the last comes
    by.sort_by_key(|&(at, k)| (std::cmp::Reverse(seq.matches(k).count().min(5)), at));
    let mut out: String = if udyr { String::new() } else { "R".into() };
    out.extend(by.into_iter().map(|(_, k)| k));
    out
}

/// The order 1-18 for the own champion on the own position (ARAM: the ARAM column; no position: the
/// champion's busiest one).
/// (the order, the skills' max order, the champion's alias) – the first two empty without official
/// games; None: the game or the champion list didn't answer.
async fn order_for_game(me: &Value) -> Option<(String, String, String)> {
    let name = riot::player_id(me)?;
    let players = riot::live_client("/liveclientdata/playerlist").await?;
    let p = players
        .as_array()?
        .iter()
        .find(|p| riot::player_id(p) == Some(name))?;
    let raw = p["rawChampionName"].as_str().unwrap_or("");
    let alias = raw.rsplit('_').next().unwrap_or("").to_lowercase();
    let champ =
        live::champions(data()).await.as_array()?.iter().find(|c| {
            c["alias"].as_str().map(str::to_lowercase).as_deref() == Some(alias.as_str())
        })?["id"]
            .as_i64()?;
    let mode = riot::live_client("/liveclientdata/gamestats")
        .await
        .and_then(|g| g["gameMode"].as_str().map(str::to_string))?;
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
        .max_by_key(|c| c["n"].as_u64().unwrap_or(0));
    let Some(cell) = cell else {
        return Some((String::new(), String::new(), alias));
    };
    let max = cell["skills"][0][0].as_str().unwrap_or("");
    Some((
        complete_seq(cell["seq"].as_str().unwrap_or(""), max),
        max.to_string(),
        alias,
    ))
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
pub(crate) fn hud_scale() -> f64 {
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
        hint_width(step, size).round().max(1.0) as u32,
        hint_height(step, size).round().max(1.0) as u32,
    )
}

/// The level-up button (0-3, Q to R) at a point of the screen (physical pixels), with a little room
/// around each.
pub fn level_button_at(
    (left, top, w, h): (i32, i32, i32, i32),
    scale: f64,
    (x, y): (i32, i32),
) -> Option<usize> {
    let u = overlay::board_unit(w, h);
    let cx = f64::from(left) + f64::from(w) / 2.0;
    let (step, size) = (lerp(STEP, scale) * u, lerp(SIZE, scale) * u);
    let qx = cx + lerp(Q_DX, scale) * u;
    let by = f64::from(top + h) - lerp(Q_UP, scale) * u;
    let room = size * 0.65;
    if (f64::from(y) - by).abs() > room {
        return None;
    }
    (0..4usize).find(|&i| (f64::from(x) - (qx + i as f64 * step)).abs() <= room)
}

/// The window's height: two sizes above the buttons' middle (the arrow) down past the trinket.
fn hint_height(step: f64, size: f64) -> f64 {
    (2.0 * size + (TRINKET_DY + TRINKET_SIZE / 2.0 + 0.08) * step).max(2.5 * size)
}

/// The window's width: from Q's left edge to past the trinket's slot.
fn hint_width(step: f64, size: f64) -> f64 {
    size + (TRINKET_STEPS + TRINKET_SIZE) * step
}

/// Where the buttons are inside that window, as fractions for skillhint.js: the first centre (x, y),
/// the step and the size – x and step of the width, y and size of the height (size also of the width).
pub fn hint_geo(scale: f64) -> Value {
    let (step, size) = (lerp(STEP, scale), lerp(SIZE, scale));
    let (ww, wh) = (hint_width(step, size), hint_height(step, size));
    let t = TRINKET_SIZE * step;
    json!({ "x": size / ww, "y": 2.0 * size / wh, "step": step / ww, "w": size / ww, "h": size / wh,
        "tx": (size + TRINKET_STEPS * step) / ww, "ty": (2.0 * size + TRINKET_DY * step) / wh, "tw": t / ww, "th": t / wh })
}

/// The window: see-through, clicks go through, no focus; moved over the ability bar when a hint shows.
fn open() -> Option<WebviewWindow> {
    overlay::overlay_window(
        LABEL,
        "skillhint.html",
        "Rift Switch skill hint",
        (200.0, 80.0),
        &READY,
        false,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_during_the_aram_intro() {
        assert_eq!(start_after(12), 12.0);
        assert_eq!(start_after(11), 1.0);
    }

    #[test]
    fn the_next_skill_follows_the_points_spent() {
        let me = |lvl: u64, q: u64, w: u64, e: u64, r: u64| {
            json!({ "level": lvl, "abilities": {
            "Q": { "abilityLevel": q }, "W": { "abilityLevel": w }, "E": { "abilityLevel": e }, "R": { "abilityLevel": r } } })
        };
        let seq = "QWEQQRQEQEERE";
        // level 1, nothing taken: Q
        let n = Kind::Normal;
        assert_eq!(pick_next(seq, &me(1, 0, 0, 0, 0), n), Some(0));
        // level 6 with five points spent: R
        assert_eq!(pick_next(seq, &me(6, 3, 1, 1, 0), n), Some(3));
        // no point free: nothing
        assert_eq!(pick_next(seq, &me(6, 3, 1, 1, 1), n), None);
        // nothing at all to go by: nothing
        assert_eq!(pick_next("", &me(1, 0, 0, 0, 0), n), None);
        // R from level 1 is no point spent: Elise at 2 with Q and R has a point free
        assert_eq!(pick_next("QWE", &me(2, 1, 0, 0, 1), Kind::FreeR), Some(1));
        // and her R goes up at 6 with a point
        assert_eq!(pick_next(seq, &me(6, 3, 1, 1, 1), Kind::FreeR), Some(3));
        // Jayce: never R – at 6 the order goes on (Q at its cap for the level: E), past its end by
        // priority (user, 2026-12-11)
        let jayce = Kind::NoR;
        assert_eq!(pick_next(seq, &me(2, 1, 0, 0, 1), jayce), Some(1));
        assert_eq!(pick_next(seq, &me(6, 3, 1, 1, 1), jayce), Some(2));
        assert_eq!(pick_next("QWEQ", &me(6, 3, 1, 1, 1), jayce), Some(1));
        // all 18 points in his basic skills: Q at 6 from level 11
        assert_eq!(pick_next("", &me(11, 5, 3, 2, 1), jayce), None);
        assert_eq!(pick_next("QEW", &me(11, 5, 3, 2, 1), jayce), Some(0));
        assert_eq!(pick_next("QEW", &me(18, 6, 6, 5, 1), jayce), Some(2));
        assert_eq!(pick_next("QEW", &me(18, 6, 6, 6, 1), jayce), None);
    }

    #[test]
    fn skills_levelled_another_way_are_skipped() {
        let me = |lvl: u64, q: u64, w: u64, e: u64, r: u64| {
            json!({ "level": lvl, "abilities": {
            "Q": { "abilityLevel": q }, "W": { "abilityLevel": w }, "E": { "abilityLevel": e }, "R": { "abilityLevel": r } } })
        };
        let seq = "QEWQQRQEQEREEWWRWW";
        // E maxed instead of Q (level 10: E 5, Q 2, W 1, R 1): never E again, Q next
        let n = Kind::Normal;
        assert_eq!(pick_next(seq, &me(10, 2, 1, 5, 1), n), Some(0));
        // Q at its cap for the level (level 5: rank 3 at most) and W never taken: W
        assert_eq!(pick_next(seq, &me(5, 3, 0, 1, 0), n), Some(1));
        // Q at its cap, E never taken: E
        assert_eq!(pick_next(seq, &me(5, 3, 1, 0, 0), n), Some(2));
        // R before anything once it can go up, even off the order
        assert_eq!(pick_next(seq, &me(11, 5, 1, 3, 1), n), Some(3));
        // past the order's end: by priority
        assert_eq!(pick_next("QEW", &me(4, 1, 1, 1, 0), n), Some(0));
        assert_eq!(prio(seq, false), "RQEW");
        // Udyr: no R first, R a skill like the others
        assert_eq!(pick_next("QWERQQ", &me(6, 1, 1, 1, 1), Kind::Udyr), Some(0));
        assert_eq!(rank_caps(6, Kind::Udyr), [3; 4]);
        assert_eq!(rank_caps(10, n), [5, 5, 5, 1]);
        assert_eq!(rank_caps(6, Kind::FreeR), [3, 3, 3, 2]);
        assert_eq!(rank_caps(18, Kind::FreeR), [5, 5, 5, 4]);
        assert_eq!(rank_caps(18, Kind::NoR), [6, 6, 6, 1]);
        assert_eq!(kind_of("Jayce"), Kind::NoR);
        assert_eq!(kind_of("Elise"), Kind::FreeR);
        assert_eq!(kind_of("Darius"), Kind::Normal);
    }

    #[test]
    fn most_champions_go_by_the_first_point_and_the_max_order() {
        let me = |lvl: u64, q: u64, w: u64, e: u64, r: u64| {
            json!({ "level": lvl, "abilities": {
            "Q": { "abilityLevel": q }, "W": { "abilityLevel": w }, "E": { "abilityLevel": e }, "R": { "abilityLevel": r } } })
        };
        // Darius top as the official games read (2026-12-10): E twice early, W at 13
        let seq = "QEEQQRQEQEREWWWRWW";
        // level 1-3 as the games take them
        assert_eq!(pick_by_max(seq, "QEW", &me(1, 0, 0, 0, 0)), Some(0));
        assert_eq!(pick_by_max(seq, "QEW", &me(2, 1, 0, 0, 0)), Some(2));
        // W taken at 3 instead of the second E: Q from 4 on, never E all the time
        assert_eq!(pick_by_max(seq, "QEW", &me(4, 1, 1, 1, 0)), Some(0));
        assert_eq!(pick_by_max(seq, "QEW", &me(5, 2, 1, 1, 0)), Some(0));
        // Q at its cap for the level: the next in the max order
        assert_eq!(pick_by_max(seq, "QEW", &me(4, 2, 1, 0, 0)), Some(2));
        // R first when it can go up
        assert_eq!(pick_by_max(seq, "QEW", &me(6, 3, 1, 1, 0)), Some(3));
        // Q maxed: E
        assert_eq!(pick_by_max(seq, "QEW", &me(10, 5, 1, 2, 1)), Some(2));
        assert_eq!(pick_by_max(seq, "QEW", &me(10, 5, 1, 3, 1)), None);
        // the label: first point, then the max order without R
        let lab = |seq: &str, max: &str, kind: Kind, level: i64| label(seq, max, kind, level, "");
        assert_eq!(lab(seq, "QEW", Kind::Normal, 1), "Lv1 Q · Max: Q › E › W");
        assert_eq!(
            lab("WQEQQ", "QEW", Kind::Normal, 1),
            "Lv1 W · Max: Q › E › W"
        );
        // from level 2 the first point is past
        assert_eq!(lab("WQEQQ", "QEW", Kind::Normal, 2), "Max: Q › E › W");
        // the whole order for the champions where it counts
        assert_eq!(lab("QWERQQ", "QWE", Kind::Udyr, 5), "Q › W › E › R");
        assert_eq!(lab(seq, "QEW", Kind::FreeR, 1), "R › Q › E › W");
        // Jayce like most: no R in it
        assert_eq!(lab(seq, "QEW", Kind::NoR, 1), "Lv1 Q · Max: Q › E › W");
        assert_eq!(lab(seq, "", Kind::NoR, 1), "Q › E › W");
        // a full skill is gone
        assert_eq!(label(seq, "QEW", Kind::Normal, 9, "Q"), "Max: E › W");
        assert_eq!(label(seq, "QEW", Kind::FreeR, 9, "Q"), "R › E › W");
        assert_eq!(maxed(&me(9, 5, 1, 2, 1)), "Q");
        let mut jayce = me(9, 5, 2, 2, 1);
        jayce["abilities"]["Q"]["id"] = json!("JayceToTheSkies");
        assert_eq!(maxed(&jayce), "");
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

    /// Live, read only: what is read on the trinket's slot (cargo test trinket_live -- --ignored).
    #[test]
    #[ignore]
    fn trinket_live() {
        let (left, top, w, h) = overlay::game_rect().expect("no game");
        let scale = hud_scale();
        let u = overlay::board_unit(w, h);
        let step = lerp(STEP, scale) * u;
        let tx =
            f64::from(left) + f64::from(w) / 2.0 + lerp(Q_DX, scale) * u + TRINKET_STEPS * step;
        let ty = f64::from(top + h) - lerp(Q_UP, scale) * u + TRINKET_DY * step;
        println!("scale {scale} step {step:.1} trinket at {tx:.0},{ty:.0}");
        // the count's corner: bright pixels' box
        let (cx0, cy0) = (
            (tx + 0.02 * step).round() as i32,
            (ty - 0.02 * step).round() as i32,
        );
        let cw = (0.3 * step).round() as i32;
        let px = crate::screen::grab_rect(cx0, cy0, cw, cw).unwrap();
        for y in 0..cw {
            let row: String = (0..cw)
                .map(|x| {
                    let i = ((y * cw + x) * 4) as usize;
                    let (b, g, r) = (px[i], px[i + 1], px[i + 2]);
                    if r > 190 && g > 190 && b > 190 {
                        '#'
                    } else if r > 120 && g > 120 && b > 120 {
                        '+'
                    } else {
                        '.'
                    }
                })
                .collect();
            println!("{row}");
        }
        let full = tauri::async_runtime::block_on(trinket_charges((left, top, w, h), scale));
        println!("charges: {full:?}");
    }

    /// Live, read only: the count's corner every 200 ms for two minutes, each new picture printed
    /// (cargo test trinket_watch -- --ignored --nocapture).
    #[test]
    #[ignore]
    fn trinket_watch() {
        let (left, top, w, h) = overlay::game_rect().expect("no game");
        let scale = hud_scale();
        let u = overlay::board_unit(w, h);
        let step = lerp(STEP, scale) * u;
        let tx =
            f64::from(left) + f64::from(w) / 2.0 + lerp(Q_DX, scale) * u + TRINKET_STEPS * step;
        let ty = f64::from(top + h) - lerp(Q_UP, scale) * u + TRINKET_DY * step;
        let (cx0, cy0) = (
            (tx + 0.02 * step).round() as i32,
            (ty - 0.02 * step).round() as i32,
        );
        let (cw, ch) = ((0.3 * step).round() as i32, (0.36 * step).round() as i32);
        let mut seen = std::collections::HashSet::new();
        for _ in 0..600 {
            let px = crate::screen::grab_rect(cx0, cy0, cw, ch).unwrap();
            let pic: String = (0..ch)
                .map(|y| {
                    (0..cw)
                        .map(|x| {
                            let i = ((y * cw + x) * 4) as usize;
                            if px[i..i + 3].iter().all(|c| *c > 190) {
                                '#'
                            } else {
                                '.'
                            }
                        })
                        .collect::<String>()
                        + "
"
                })
                .collect();
            if seen.insert(pic.clone()) {
                println!(
                    "{:?}
{pic}",
                    bright_box(&px, cw, ch)
                );
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }

    /// Live, read only: the charges every 300 ms for three minutes, each change printed with the time
    /// (cargo test trinket_log -- --ignored --nocapture).
    #[test]
    #[ignore]
    fn trinket_log() {
        let rect = overlay::game_rect().expect("no game");
        let scale = hud_scale();
        let mut last = None;
        let t0 = now_ms();
        while now_ms() - t0 < 180_000 {
            let r = tauri::async_runtime::block_on(trinket_charges(rect, scale));
            if r != last {
                println!("{:6.1}s {r:?}", (now_ms() - t0) as f64 / 1000.0);
                last = r;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }

    #[test]
    fn trinket_charges_are_read_off_the_slot() {
        // the "2" read in a game: 9 wide, 13 tall – full for the yellow one; a "1": narrow
        assert_eq!(charges_from(Some((9, 13, 60)), None, 2), Some(2));
        assert_eq!(charges_from(Some((4, 13, 20)), None, 2), Some(1));
        // the blue one: no count; a cooldown in the middle – not full, none – full
        assert_eq!(charges_from(None, Some((14, 12, 40)), 1), Some(0));
        assert_eq!(charges_from(None, None, 1), Some(1));
        assert_eq!(charges_from(None, None, 2), None);
        // none left: the cooldown across the slot outweighs anything in the corner
        assert_eq!(
            charges_from(Some((9, 13, 60)), Some((30, 12, 90)), 2),
            Some(0)
        );
        assert_eq!(trinket_max(3340), Some(2));
        assert_eq!(trinket_max(3363), Some(1));
        // a picture from text: '#' white
        let pic = |rows: &[&str]| {
            let w = rows[0].len() as i32;
            let px: Vec<u8> = rows
                .iter()
                .flat_map(|r| r.chars())
                .flat_map(|c| {
                    if c == '#' {
                        [255, 255, 255, 255]
                    } else {
                        [0, 0, 0, 255]
                    }
                })
                .collect();
            bright_box(&px, w, rows.len() as i32)
        };
        // the "1" read in a game with the cooldown's diagonal sweep through the corner: the sweep left out
        let one = pic(&[
            "#.........",
            ".#........",
            "..#.......",
            "...#..##..",
            "....#.##..",
            "......##..",
            "......##..",
            "......##..",
        ]);
        assert_eq!(one.map(|b| (b.0, b.1)), Some((2, 5)));
        assert_eq!(
            charges_from(one.map(|(w, _, n)| (w, 12, n.max(6))), None, 2),
            Some(1)
        );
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
                (0.0297 * u + (TRINKET_STEPS + TRINKET_SIZE) * 0.0405 * u).round() as u32,
                ((2.0 * 0.0297 + (TRINKET_DY + TRINKET_SIZE / 2.0 + 0.08) * 0.0405) * u).round()
                    as u32
            )
        );
        // the geometry for the page: Q's centre one size in, two sizes down
        let g = hint_geo(1.0);
        let (s, st) = (lerp(SIZE, 1.0), lerp(STEP, 1.0));
        assert!((g["y"].as_f64().unwrap() - 2.0 * s / hint_height(st, s)).abs() < 1e-9);
        assert_eq!(role_of("KIWI", "TOP"), "aram");
        assert_eq!(role_of("CLASSIC", "UTILITY"), "support");
    }

    /// A click on a level-up button: which one; on the ability bar below or beside them: none
    #[test]
    fn a_click_on_a_level_up_button() {
        let r = (0, 0, 1920, 1200);
        let u: f64 = 1200.0;
        let (qx, by) = (960.0 - 0.1246 * u, 1200.0 - 0.1005 * u);
        let at = |x: f64, y: f64| level_button_at(r, 0.0, (x.round() as i32, y.round() as i32));
        assert_eq!(at(qx, by), Some(0));
        assert_eq!(at(qx + 3.0 * 0.0405 * u, by + 5.0), Some(3));
        assert_eq!(at(qx + 0.0405 * u, by), Some(1));
        // the skills' icons a row lower, between two buttons, past R
        assert_eq!(at(qx, by + 0.0405 * u), None);
        assert_eq!(at(qx + 0.5 * 0.0405 * u, by), None);
        assert_eq!(at(qx + 5.0 * 0.0405 * u, by), None);
    }
}
