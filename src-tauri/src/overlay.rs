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
//!
//! The scoreboard can be dragged elsewhere, and so can each row within its team: with Tab held the
//! players' names are read off the screen (`read_board`), and the strip follows the board, each
//! row comparing the two players standing in it (as Blitz does – user's wish 2026-12-11). While the
//! board is dragged the strip goes with the mouse (`follow_drags`).
use super::*;
use std::sync::atomic::{
    AtomicBool, AtomicI32, AtomicIsize, AtomicU32, AtomicU64, Ordering::SeqCst,
};

static RUNNING: AtomicBool = AtomicBool::new(false);
/// The window's page has loaded (events sent before are lost).
static READY: AtomicBool = AtomicBool::new(false);
const LABEL: &str = "overlay";
const W: f64 = 120.0;
const H: f64 = 250.0;
/// The scoreboard in units of the game's height (`board_unit`), from the top: the strip is centred on
/// the line between the teams, spans the header (the teams' total) and the five rows;
/// overlay.html places the numbers on the rows inside it.
const STRIP_W: f64 = 0.40;
/// The strip with each player's item gold beside the board (overlay.js sideGold): the board is 1.06
/// heights wide, the numbers stand outside its edges.
const WIDE_W: f64 = 1.26;
/// The strip is the wide one ("tabSide" not hidden), as last placed.
static WIDE: AtomicBool = AtomicBool::new(false);
/// ARAM: Mayhem: each side has a panel with the players' augments out to 0.634 heights from the middle
/// (measured on a 5120×1440 screenshot, 2026-12-13) – the item gold stands outside it (overlay.html
/// "augs"), on a strip that much wider.
const AUGS_W: f64 = 1.50;
static AUGS: AtomicBool = AtomicBool::new(false);
fn strip_w(wide: bool) -> f64 {
    strip_for(wide, AUGS.load(SeqCst))
}
fn strip_for(wide: bool, augs: bool) -> f64 {
    match (wide, augs) {
        (true, true) => AUGS_W,
        (true, false) => WIDE_W,
        _ => STRIP_W,
    }
}
/// The line between the teams is a little left of the window's centre (measured on a screenshot,
/// moved a little right after a real game: 0.0012 heights).
pub(crate) const LINE_DX: f64 = -0.0012;
const STRIP_TOP: f64 = 0.18;
const STRIP_H: f64 = 0.48;
const POSITIONS: [&str; 5] = ["TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY"];
/// The rows' middles (overlay.js ROW0, ROW), in game heights from the top.
// (a measure, not 1/π)
#[allow(clippy::approx_constant)]
pub(crate) const ROW0: f64 = 0.318;
pub(crate) const ROW: f64 = 0.0696;
/// A player's name over the row, measured on screenshots (1920×1080 in its place, 5120×1440 moved):
/// its left end lies this far left of the line between the teams (blue, left column) or right of it
/// (red), its middle this far above the row's middle.
const NAME_L: f64 = 0.226;
const NAME_R: f64 = 0.273;
const NAME_DY: f64 = 0.020;

/// Where the scoreboard is and who stands in which row, as read off the screen with Tab held: its
/// shift from its usual place (physical pixels) and the players (riot ids) row by row, blue (left
/// column) and red; None where a name was not read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Board {
    pub dx: i32,
    pub dy: i32,
    pub blue: [Option<String>; 5],
    pub red: [Option<String>; 5],
}

/// The board as last read (this game).
static BOARD: std::sync::Mutex<Option<Board>> = std::sync::Mutex::new(None);

/// Following a drag of the scoreboard (Tab held, the left button pressed on the board): the strip goes
/// with the mouse every few milliseconds once the board is seen to move with it – a band of its header
/// found where the mouse took it – as Blitz's strip does (user 2026-12-11: ours hung in the air for a
/// second, then jumped). A row dragged instead leaves the board in its place: nothing moves. Looked at
/// only while Tab is held.
static FOLLOW_ON: AtomicBool = AtomicBool::new(false);
/// A drag is being followed: the run loop reads no board meanwhile.
static DRAGGING: AtomicBool = AtomicBool::new(false);
/// A drag that ended: how far the board went (followed), or None when no board went with the mouse
/// (rows dragged) – the run loop takes it and reads the board again soon.
static DRAG_END: std::sync::Mutex<Option<Option<(i32, i32)>>> = std::sync::Mutex::new(None);
/// The game's height unit (`board_unit`) as last placed, as f64 bits: the board's measures for the
/// follower.
static UNIT: AtomicU64 = AtomicU64::new(0);
/// The header band compared (game heights): over the kill score, under the plate; a quarter of the
/// board's width.
const BAND_TOP: f64 = 0.238;
const BAND_H: f64 = 0.024;
const BAND_W: f64 = 0.24;

/// How unlike two pictures are where `a` (`aw` × `ah`, BGRA) lies in `b` (`bw` wide) at (`ox`,
/// `oy`): the mean difference of the colours, every second pixel; None when `a` doesn't fit there.
#[allow(clippy::too_many_arguments)]
pub fn band_diff(
    a: &[u8],
    aw: i32,
    ah: i32,
    b: &[u8],
    bw: i32,
    bh: i32,
    ox: i32,
    oy: i32,
) -> Option<f64> {
    if aw <= 0 || ah <= 0 || ox < 0 || oy < 0 || ox + aw > bw || oy + ah > bh {
        return None;
    }
    let (mut sum, mut n) = (0u64, 0u64);
    for y in (0..ah).step_by(2) {
        for x in (0..aw).step_by(2) {
            let i = ((y * aw + x) * 4) as usize;
            let j = (((oy + y) * bw + ox + x) * 4) as usize;
            for c in 0..3 {
                sum += u64::from(a.get(i + c)?.abs_diff(*b.get(j + c)?));
            }
            n += 3;
        }
    }
    (n > 0).then(|| sum as f64 / n as f64)
}

/// Whether the board goes with the mouse: the header band as it was at the press (`band`, `bw` × `bh`)
/// looked for in `now` (the band's place grown by `pad` on every side) at the mouse's recent moves
/// (`moves`; the game draws the board a frame or two behind the mouse) and where it was. Some(true):
/// it moves; Some(false): it stays (a row dragged); None: not clear yet.
pub fn board_moved(
    band: &[u8],
    bw: i32,
    bh: i32,
    now: &[u8],
    pad: i32,
    moves: &[(i32, i32)],
) -> Option<bool> {
    let (nw, nh) = (bw + 2 * pad, bh + 2 * pad);
    let stay = band_diff(band, bw, bh, now, nw, nh, pad, pad)?;
    let best = moves
        .iter()
        .filter(|m| **m != (0, 0))
        .filter_map(|&(dx, dy)| band_diff(band, bw, bh, now, nw, nh, pad + dx, pad + dy))
        .fold(f64::MAX, f64::min);
    if best < 10.0 && stay > best * 2.0 + 6.0 {
        Some(true)
    } else if stay < 6.0 {
        Some(false)
    } else {
        None
    }
}

/// Moves the strip (and the spot Tab shows it at) without waiting for the window's thread.
fn move_strip(x: i32, y: i32) {
    SPOT_X.store(x, SeqCst);
    SPOT_Y.store(y, SeqCst);
    let h = WIN.load(SeqCst);
    if h == 0 || !ON_SCREEN.load(SeqCst) {
        return;
    }
    set_pos(h as _, x, y);
}

/// A press on the board being watched.
struct Drag {
    /// the mouse and the strip at the press
    at: (i32, i32),
    spot: (i32, i32),
    /// the header band then, and where on the screen (x, y, w, h)
    band: Vec<u8>,
    rect: (i32, i32, i32, i32),
    /// the mouse's last moves from the press
    moves: std::collections::VecDeque<(i32, i32)>,
    follows: Option<bool>,
    checked: std::time::Instant,
    delta: (i32, i32),
}

/// A press: on the board (its frame, roughly), the header band as it is now.
fn start_drag() -> Option<Drag> {
    let u = f64::from_bits(UNIT.load(SeqCst));
    if u.is_nan() || u <= 100.0 || !SPOT_OK.load(SeqCst) {
        return None;
    }
    let at = cursor()?;
    let spot = (SPOT_X.load(SeqCst), SPOT_Y.load(SeqCst));
    let line = f64::from(spot.0) + strip_w(WIDE.load(SeqCst)) / 2.0 * u;
    // the board's place: the game's top plus its shift
    let top = f64::from(spot.1) - STRIP_TOP * u;
    let (x, y) = (f64::from(at.0), f64::from(at.1));
    // the board with its side panels and the ornament over its top edge (it is dragged by any of it;
    // a press out at a side was missed: ±0.55, user 2026-12-11)
    if (x - line).abs() > 0.70 * u || y < top + 0.10 * u || y > top + 0.70 * u {
        return None;
    }
    let rect = (
        (line - BAND_W / 2.0 * u).round() as i32,
        (top + BAND_TOP * u).round() as i32,
        (BAND_W * u).round() as i32,
        (BAND_H * u).round() as i32,
    );
    let band = crate::screen::grab_rect(rect.0, rect.1, rect.2, rect.3)?;
    Some(Drag {
        at,
        spot,
        band,
        rect,
        moves: [(0, 0)].into(),
        follows: None,
        checked: std::time::Instant::now(),
        delta: (0, 0),
    })
}

/// Whether the board goes with the mouse now (see `board_moved`).
fn check_drag(d: &Drag) -> Option<bool> {
    let pad = d
        .moves
        .iter()
        .map(|m| m.0.abs().max(m.1.abs()))
        .max()?
        .min(600)
        + 2;
    let (x, y, w, h) = d.rect;
    let now = crate::screen::grab_rect(x - pad, y - pad, w + 2 * pad, h + 2 * pad)?;
    let moves: Vec<(i32, i32)> = d.moves.iter().copied().collect();
    board_moved(&d.band, w, h, &now, pad, &moves)
}

/// The follower's thread (while the overlay runs): every 4 ms while Tab is held, else every 30 ms.
fn follow_drags() {
    let mut drag: Option<Drag> = None;
    let mut was = false;
    while FOLLOW_ON.load(SeqCst) {
        let shown = ON_SCREEN.load(SeqCst);
        let down = shown && left_button_down();
        if down && !was {
            drag = start_drag();
        }
        if let (true, Some(d)) = (down, drag.as_mut()) {
            if let Some(c) = cursor() {
                let delta = (c.0 - d.at.0, c.1 - d.at.1);
                if d.moves.back() != Some(&delta) {
                    d.moves.push_back(delta);
                    if d.moves.len() > 16 {
                        d.moves.pop_front();
                    }
                }
                let far = delta.0.abs().max(delta.1.abs()) >= 10;
                if d.follows.is_none() && far && d.checked.elapsed().as_millis() >= 25 {
                    d.checked = std::time::Instant::now();
                    d.follows = check_drag(d);
                    if d.follows == Some(true) {
                        DRAGGING.store(true, SeqCst);
                    }
                }
                if d.follows == Some(true) && delta != d.delta {
                    d.delta = delta;
                    move_strip(d.spot.0 + delta.0, d.spot.1 + delta.1);
                }
            }
        }
        if !down && was {
            if let Some(d) = drag.take() {
                // a click without a move changes nothing
                if d.follows.is_some() || d.moves.len() > 1 {
                    *DRAG_END
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) =
                        Some((d.follows == Some(true)).then_some(d.delta));
                }
            }
            DRAGGING.store(false, SeqCst);
        }
        was = down;
        std::thread::sleep(std::time::Duration::from_millis(if shown { 4 } else { 30 }));
    }
    DRAGGING.store(false, SeqCst);
}

fn board() -> Option<Board> {
    BOARD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// A name as compared: letters and digits, small, the reader's look-alikes folded (I, l, 1; O, 0).
fn name_key(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .map(crate::spells::alike)
        .collect()
}

/// Where the names stand on a board as read: (x, y, width, height) in the client area – a row more
/// above and below and a margin to the sides, so a board dragged by up to a row still shows all its
/// names here (with part of them only, the rows read were taken for the first ones: the strip stood
/// a row too low, user 2026-12-11).
fn names_area(b: &Board, w: i32, h: i32) -> (i32, i32, i32, i32) {
    let u = board_unit(w, h);
    let line = f64::from(w) / 2.0 + LINE_DX * u + f64::from(b.dx);
    let x0 = (line - (NAME_L + 0.08) * u).max(0.0);
    let x1 = (line + (NAME_R + 0.21) * u).min(f64::from(w));
    let y0 = ((ROW0 - NAME_DY - ROW - 0.03) * u + f64::from(b.dy)).max(0.0);
    let y1 = ((ROW0 + 5.0 * ROW - NAME_DY + 0.03) * u + f64::from(b.dy)).min(f64::from(h));
    (
        x0 as i32,
        y0 as i32,
        (x1 - x0).max(0.0) as i32,
        (y1 - y0).max(0.0) as i32,
    )
}

/// Two reads of the board in the same place (a few pixels apart: the reader's jitter).
fn same_spot(a: &Board, b: &Board, u: f64) -> bool {
    f64::from((a.dx - b.dx).abs().max((a.dy - b.dy).abs())) <= 0.02 * u
}

/// The scoreboard on the screen now (Tab held), the game's client area `r`: first only where it
/// was read last (a fifteenth of a 5120 × 1440 picture: ~20 ms instead of 200); the whole picture
/// when it is not there any more or was dragged (a dragged board may stand partly outside that area).
fn look_for_board(
    r: (i32, i32, i32, i32),
    players: &Value,
    known: Option<&Board>,
) -> Option<Board> {
    let (left, top, w, h) = r;
    let names = |b: &Board| b.blue.iter().chain(&b.red).flatten().count();
    let mut moved = None;
    if let Some(b) = known.filter(|b| names(b) >= 3) {
        let (x0, y0, cw, ch) = names_area(b, w, h);
        let words = crate::screen::grab_rect(left + x0, top + y0, cw, ch)
            .and_then(|px| crate::screen::read_words(px, cw, ch));
        if let Some(mut words) = words {
            for x in &mut words {
                x.x += f64::from(x0);
                x.y += f64::from(y0);
            }
            if let Some(nb) = read_board(&words, players, w, h) {
                if same_spot(b, &nb, board_unit(w, h)) {
                    return Some(nb);
                }
                moved = Some(nb);
            }
        }
    }
    let whole = crate::screen::grab_rect(left, top, w, h)
        .and_then(|px| crate::screen::read_words(px, w, h))
        .and_then(|words| read_board(&words, players, w, h));
    whole.or(moved)
}

/// The own team's summoner spells on the board just read (tabspells.rs), while it is still shown.
async fn read_spells(r: (i32, i32, i32, i32), b: Board) {
    let me = riot::live_client("/liveclientdata/activeplayername").await;
    let Some(me) = me.as_ref().and_then(Value::as_str) else {
        return;
    };
    let blue = board_has(&b.blue, me);
    if !(blue || board_has(&b.red, me)) {
        return;
    }
    let read = tauri::async_runtime::spawn_blocking(move || {
        // Tab let go while the names were read: the game is there, not the board
        let read = if tab_held() {
            crate::perf::timed("tab spells", || crate::tabspells::read(r, &b, blue))
        } else {
            vec![]
        };
        if tab_held() {
            read
        } else {
            vec![]
        }
    });
    if let Ok(read) = read.await {
        if !read.is_empty() {
            crate::spells::on_tab(read).await;
        }
    }
}

fn board_has(col: &[Option<String>; 5], id: &str) -> bool {
    col.iter().any(|x| x.as_deref() == Some(id))
}

/// The scoreboard read off a picture of the game's client area (`w` × `h`; the words' places in
/// it): each player's name found among the words (a few letters may be wrong) gives where the board
/// is and which row the player stands in. None: too few names read (no scoreboard, names hidden).
pub fn read_board(words: &[crate::screen::Word], players: &Value, w: i32, h: i32) -> Option<Board> {
    let u = board_unit(w, h);
    // the words line by line, left to right
    let mut lines: Vec<Vec<&crate::screen::Word>> = vec![];
    for x in words {
        if lines.len() <= x.line {
            lines.resize(x.line + 1, vec![]);
        }
        lines[x.line].push(x);
    }
    for l in &mut lines {
        l.sort_by(|a, b| a.x.total_cmp(&b.x));
    }
    // every place a player's name stands (the board, a label over the champion in the game):
    // (player, blue, edits, left end, middle's height)
    let mut found: Vec<(String, bool, usize, f64, f64)> = vec![];
    for p in players.as_array()? {
        let Some(id) = riot::player_id(p) else {
            continue;
        };
        let shown = p["riotIdGameName"]
            .as_str()
            .unwrap_or_else(|| id.split('#').next().unwrap_or(id));
        let key = name_key(shown);
        let n = key.chars().count();
        if n < 3 {
            continue;
        }
        let most = (n / 4).max(1);
        for l in &lines {
            for s in 0..l.len() {
                let mut text = String::new();
                for (k, x) in l[s..].iter().take(4).enumerate() {
                    text.push_str(&name_key(&x.text));
                    let m = text.chars().count();
                    if m > n + 2 {
                        break;
                    }
                    if m + 2 < n {
                        continue;
                    }
                    let e = crate::screen::edits(&text, &key);
                    if e <= most {
                        let mid = l[s..=s + k].iter().map(|x| x.y + x.h / 2.0).sum::<f64>()
                            / (k + 1) as f64;
                        found.push((id.to_string(), p["team"] == "ORDER", e, l[s].x, mid));
                        break;
                    }
                }
            }
        }
    }
    // the line between the teams each place stands for; the board's line is the one most players
    // agree on
    let line_of = |f: &(String, bool, usize, f64, f64)| {
        if f.1 {
            f.3 + NAME_L * u
        } else {
            f.3 - NAME_R * u
        }
    };
    let near = 0.03 * u;
    // how many players have a place that fits
    fn players_at(
        found: &[(String, bool, usize, f64, f64)],
        fits: impl Fn(&(String, bool, usize, f64, f64)) -> bool,
    ) -> usize {
        let mut ids: Vec<&str> = found
            .iter()
            .filter(|f| fits(f))
            .map(|f| f.0.as_str())
            .collect();
        ids.sort_unstable();
        ids.dedup();
        ids.len()
    }
    let line = found
        .iter()
        .map(line_of)
        .max_by_key(|&l| players_at(&found, |f| (line_of(f) - l).abs() < near))?;
    found.retain(|f| (line_of(f) - line).abs() < near);
    // the line itself: the middle of what each team's names say, the two teams evened out (one name
    // read a few pixels off took the strip with it – "not quite in the middle", user 2026-12-11)
    let team_line = |blue: bool| median(found.iter().filter(|f| f.1 == blue).map(line_of));
    let line = match (team_line(true), team_line(false)) {
        (Some(a), Some(b)) => (a + b) / 2.0,
        (a, b) => a.or(b).unwrap_or(line),
    };
    // the rows likewise: the first row's height that puts the most players into the five rows
    let row_of = |y: f64, top: f64| {
        let r = (y - top) / (ROW * u);
        let i = r.round();
        ((r - i).abs() <= 0.3 && (0.0..5.0).contains(&i)).then_some(i as usize)
    };
    let top = found.iter().map(|f| f.4).max_by_key(|&top| {
        (
            players_at(&found, |f| row_of(f.4, top).is_some()),
            -(top as i64),
        )
    })?;
    if players_at(&found, |f| row_of(f.4, top).is_some()) < 3 {
        return None;
    }
    // and its height the middle of what the names in rows say
    let top = median(
        found
            .iter()
            .filter_map(|f| row_of(f.4, top).map(|i| f.4 - i as f64 * ROW * u)),
    )
    .unwrap_or(top);
    let mut board = Board {
        dx: (line - (f64::from(w) / 2.0 + LINE_DX * u)).round() as i32,
        dy: (top + NAME_DY * u - ROW0 * u).round() as i32,
        ..Board::default()
    };
    // each player in the row of the closest read of the name; a row held twice keeps the closer
    found.sort_by_key(|f| f.2);
    for f in &found {
        let Some(i) = row_of(f.4, top) else { continue };
        let col = if f.1 { &mut board.blue } else { &mut board.red };
        let placed = board_has(col, &f.0);
        if col[i].is_none() && !placed {
            col[i] = Some(f.0.clone());
        }
    }
    Some(board)
}

/// The middle value (of two in the middle their mean); None without any.
fn median(v: impl Iterator<Item = f64>) -> Option<f64> {
    let mut v: Vec<f64> = v.collect();
    v.sort_by(f64::total_cmp);
    let n = v.len();
    match n {
        0 => None,
        _ if n % 2 == 1 => Some(v[n / 2]),
        _ => Some((v[n / 2 - 1] + v[n / 2]) / 2.0),
    }
}

/// The place the strip keeps for a read of the board (`dx`, `dy`) given the reads of it in this place
/// so far (`reads`, the newest last, at most 8 kept): the mean of the reads, the place shown (`old`)
/// kept while that is less than 2 pixels off. Before 2026-12-11 the first read was kept for good
/// while later ones stood within 0.02 heights: a place a few pixels off (one read, a drag's mouse)
/// never got better.
fn settled(reads: &mut Vec<(i32, i32)>, read: (i32, i32), old: (i32, i32)) -> (i32, i32) {
    reads.push(read);
    if reads.len() > 8 {
        reads.remove(0);
    }
    let n = reads.len() as f64;
    let mx = (reads.iter().map(|r| f64::from(r.0)).sum::<f64>() / n).round() as i32;
    let my = (reads.iter().map(|r| f64::from(r.1)).sum::<f64>() / n).round() as i32;
    if (mx - old.0).abs().max((my - old.1).abs()) >= 2 {
        (mx, my)
    } else {
        old
    }
}

fn wanted() -> bool {
    with(|c| c.st.set_bool("tabOverlay"))
}

/// The looks to pick from in Settings › In-game overlay (user 2026-12-11: every design so far, each
/// part on its own, then "more colours, more options, above all for the teams' gold"): setting, its
/// name for overlay.js, the choices – the first one each time the default (gold bar, gold strokes,
/// dark pill). The teams' gold: a bar (gold-rimmed, dark, in the teams' colours, two shields, a line,
/// none, hidden); their difference; a row's; the teams' colours (blue/red, blue/orange for colour
/// blindness …); the frames' metal; the size in %; the opacity in %; the numbers (normal: teams
/// 57.4k and rows 1625, short: 1.6k too, exact: 57 425 too). Since 2026-12-12 each player's item
/// gold at the board's outer sides too (user: "how much the players' items are worth, with looks").
/// Which gold (user 2026-12-12): the items alone, or with what the levels are worth (overlay.js LEVEL) –
/// for the teams, head to head and each player on its own (user 2026-12-14), the teams' difference too
/// (user 2026-12-15).
pub const LOOKS: [Look; 13] = [
    ("tabGoldTeam", "goldteam", &["items", "level"]),
    ("tabGoldDiff", "golddiff", &["items", "level"]),
    ("tabGoldRow", "goldrow", &["items", "level"]),
    ("tabGoldSide", "goldside", &["items", "level"]),
    (
        "tabTeam",
        "team",
        &["plate", "dark", "team", "split", "line", "plain", "hidden"],
    ),
    (
        "tabDiff",
        "diff",
        &[
            "strokes", "bar", "medal", "banner", "gem", "diamond", "pill", "plain",
        ],
    ),
    (
        "tabRow",
        "row",
        &["pill", "diamond", "gem", "bar", "plain", "chevron"],
    ),
    (
        "tabSide",
        "side",
        &["tag", "pill", "bar", "plain", "hidden"],
    ),
    ("tabColors", "colors", &["br", "bo", "gr", "tp", "gp", "wg"]),
    ("tabFrame", "frame", &["gold", "silver", "hextech", "rose"]),
    ("tabSize", "size", &["100", "85", "115", "130"]),
    ("tabAlpha", "alpha", &["100", "85", "70"]),
    ("tabNum", "num", &["auto", "short", "exact"]),
];

/// A look: its setting, its name in the overlay's page, its choices (the first is the default).
pub type Look = (&'static str, &'static str, &'static [&'static str]);

/// The choices of a look's setting ("tabRow" → its list), the Baron and Elder banner's and the objective
/// alert's too.
pub fn look_list(key: &str) -> Option<&'static [&'static str]> {
    LOOKS
        .iter()
        .chain(&crate::banner::LOOKS)
        .chain(&crate::alert::LOOKS)
        .find(|l| l.0 == key)
        .map(|l| l.2)
}
/// What is picked for a look's setting ("" for a setting that is none).
pub fn picked(settings: &serde_json::Map<String, Value>, key: &str) -> &'static str {
    let list = look_list(key).unwrap_or(&[""]);
    let v = settings.get(key).and_then(Value::as_str);
    list.iter().find(|x| Some(**x) == v).unwrap_or(&list[0])
}

/// The picked looks for overlay.js: {goldteam, goldrow, goldside, team, diff, row, side, colors, frame, size, alpha, num, coin}.
fn look() -> Value {
    with(|c| {
        let mut o = serde_json::Map::new();
        for (key, name, _) in LOOKS {
            o.insert(name.into(), json!(picked(&c.st.settings, key)));
        }
        // the coin beside each team's gold
        o.insert("coin".into(), json!(c.st.set_bool("tabCoin")));
        Value::Object(o)
    })
}

/// Another look picked: the strip drawn again at once (it is drawn off the screen, Tab only moves it).
pub(crate) fn restyle() {
    if READY.load(SeqCst) {
        let _ = app().emit_to(LABEL, "overlay-look", look());
    }
}

/// A new game phase: the overlay comes with the game (and goes after it).
pub(crate) fn on_phase(p: &str) {
    // the skill hint comes with the game the same way
    crate::perf::on_phase(p);
    crate::skillhint::on_phase(p);
    crate::timers::on_phase(p);
    crate::augcards::on_phase(p);
    crate::spells::on_phase(p);
    crate::loadranks::on_phase(p);
    crate::ults::on_phase(p);
    crate::shopnums::on_phase(p);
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
        // straight above its place: the nearest monitor (and so the scaling) stays the game's
        let x = if SPOT_OK.load(SeqCst) {
            SPOT_X.load(SeqCst)
        } else {
            AWAY
        };
        (x, AWAY)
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
        CallNextHookEx, KBDLLHOOKSTRUCT, LLKHF_ALTDOWN, WM_KEYDOWN, WM_SYSKEYDOWN,
    };
    if code >= 0 {
        // SAFETY: for WH_KEYBOARD_LL, lParam points to a KBDLLHOOKSTRUCT for this call
        let k = unsafe { &*(l.0 as *const KBDLLHOOKSTRUCT) };
        if k.vkCode == u32::from(VK_TAB.0) {
            // (with Alt held it is Windows' window switcher: no scoreboard comes)
            let alt = (k.flags & LLKHF_ALTDOWN).0 != 0;
            let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN) && !alt;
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
    use windows::Win32::System::Threading::{
        GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
    };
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
        // every key waits for this thread: it goes before the game's when all cores are busy
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        HOOK_OK.store(true, SeqCst);
        let _ = id.send(GetCurrentThreadId());
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
        let _ = UnhookWindowsHookEx(h);
        HOOK_OK.store(false, SeqCst);
    }
}

/// Ends a hook's thread (its thread id; 0: none).
pub(crate) fn end_hook(t: u32) {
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
    let mut prices = std::sync::Arc::new((item_prices().await, item_parts().await));
    // a window that can't be made is tried again a few times, 5 s apart – never in a loop
    let (mut tries, mut tried_at) = (1u32, now_ms());
    let mut win = open();
    let (mut fetched, mut data, mut sent) = (0i64, Value::Null, false);
    let (mut placed, mut placed_at): (Option<(i32, i32, u32, u32)>, i64) = (None, 0);
    SPOT_OK.store(false, SeqCst);
    ON_SCREEN.store(false, SeqCst);
    TAB.store(false, SeqCst);
    AUGS.store(false, SeqCst);
    let (id_tx, id_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || hook_thread(id_tx));
    FOLLOW_ON.store(true, SeqCst);
    std::thread::spawn(follow_drags);
    let hook_id = id_rx
        .recv_timeout(std::time::Duration::from_secs(2))
        .unwrap_or(0);
    // the numbers are read by a task of their own: the loop never waits for the game's answer
    let (tx, rx) = std::sync::mpsc::channel::<Option<Value>>();
    let mut asking = false;
    // the scoreboard read off the screen the same way, once a Tab press; a new game: new players in
    // the rows, the board most likely where it was
    let (btx, brx) = std::sync::mpsc::channel::<Option<Board>>();
    let (mut reading, mut read_at, mut held_at, mut read_now) = (false, 0i64, None::<i64>, false);
    // the reads of the board in its place (`settled`), and whether the place known is only where the
    // mouse took it (a drag ended): the next read then decides it
    let (mut reads, mut dragged) = (Vec::<(i32, i32)>::new(), false);
    // where the mouse is on the strip, as the page heard it last
    let mut hover = None::<(f64, f64)>;
    if let Some(b) = BOARD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_mut()
    {
        b.blue = Default::default();
        b.red = Default::default();
    }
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
                UNIT.store(board_unit(r.2, r.3).to_bits(), SeqCst);
                let wide = with(|c| {
                    c.st.settings.get("tabSide").and_then(Value::as_str) != Some("hidden")
                });
                WIDE.store(wide, SeqCst);
                let mut spot = board_spot(r, wide);
                if let Some(b) = board() {
                    spot.0 += b.dx;
                    spot.1 += b.dy;
                }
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
        // a monitor with another scaling resizes the window as it comes onto it: the size set again
        if let (true, Some(w), Some(p)) = (shown, &win, placed) {
            if w.inner_size()
                .is_ok_and(|s| (s.width, s.height) != (p.2, p.3))
            {
                let _ = w.set_size(tauri::PhysicalSize::new(p.2, p.3));
            }
        }
        // Tab held a moment (the scoreboard drawn): where it is and who stands in which row, read
        // at a press (at most once a second) and every 1.5 s while held – the strip follows a board
        // dragged with Tab down; a picture of the game read in a thread of its own
        if !shown {
            held_at = None;
        } else if held_at.is_none() {
            held_at = Some(now_ms());
            read_now = true;
        }
        // a drag ended: the board moved by the mouse (placed again at once), read again soon
        let ended = DRAG_END
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if let Some(moved) = ended {
            if let Some((ddx, ddy)) = moved {
                let mut b = BOARD
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let b = b.get_or_insert_with(Board::default);
                b.dx += ddx;
                b.dy += ddy;
                placed_at = 0;
                dragged = true;
            }
            read_at = now_ms() - 1200;
        }
        let dragging = DRAGGING.load(SeqCst);
        if let (Some(s), false, false) = (held_at, reading, dragging) {
            let gap = if read_now { 1000 } else { 1500 };
            if now_ms() - s >= 150 && now_ms() - read_at >= gap {
                read_now = false;
                if let Some(r) = game_rect() {
                    reading = true;
                    read_at = now_ms();
                    let (btx, known) = (btx.clone(), board());
                    tauri::async_runtime::spawn(async move {
                        let b = match riot::live_client("/liveclientdata/playerlist").await {
                            Some(p) => tauri::async_runtime::spawn_blocking(move || {
                                crate::perf::timed("tab board", || {
                                    look_for_board(r, &p, known.as_ref())
                                })
                            })
                            .await
                            .ok()
                            .flatten(),
                            None => None,
                        };
                        let _ = btx.send(b.clone());
                        if let Some(b) = b {
                            read_spells(r, b).await;
                        }
                    });
                }
            }
        }
        if let Ok(b) = brx.try_recv() {
            reading = false;
            // read while a drag went on: an old place; a few pixels off the place known: the reader's
            // jitter – the strip on the mean of the reads there (`settled`; it hopped to and fro every
            // 1.5 s when it took each read, user 2026-12-11); after a drag the read decides
            let b = b.filter(|_| !dragging).map(|mut b| {
                match board() {
                    Some(old)
                        if !dragged && same_spot(&old, &b, f64::from_bits(UNIT.load(SeqCst))) =>
                    {
                        (b.dx, b.dy) = settled(&mut reads, (b.dx, b.dy), (old.dx, old.dy));
                    }
                    _ => reads = vec![(b.dx, b.dy)],
                }
                dragged = false;
                b
            });
            if let Some(b) = b.filter(|b| board().as_ref() != Some(b)) {
                *BOARD
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(b);
                // placed and counted again at once
                placed_at = 0;
                fetched = 0;
            }
        }
        if !asking && front && now_ms() - fetched > if shown { 1000 } else { 3000 } {
            fetched = now_ms();
            asking = true;
            // no prices yet (offline when the game began): asked again (live.rs waits in between)
            if prices.0.is_empty() {
                prices = std::sync::Arc::new((item_prices().await, item_parts().await));
            }
            let (tx, prices) = (tx.clone(), prices.clone());
            tauri::async_runtime::spawn(async move {
                let _ = tx.send(read_game(&prices.0, &prices.1).await);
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
            let _ = app().emit_to(
                LABEL,
                "overlay",
                json!({ "show": true, "d": data, "look": look() }),
            );
            sent = true;
        }
        // the mouse on a difference shows what it is made of (overlay.js `point`); clicks and the mouse
        // itself stay the game's
        let mouse = if shown && !dragging {
            placed.and_then(|p| {
                let at = (SPOT_X.load(SeqCst), SPOT_Y.load(SeqCst), p.2, p.3);
                crate::timers::share_in(at, cursor()?)
            })
        } else {
            None
        };
        if mouse != hover {
            hover = mouse;
            let at = mouse.map(|(x, y)| json!({ "x": x, "y": y }));
            let _ = app().emit_to(LABEL, "overlay-hover", at);
        }
        sleep(if hook { 100 } else { 15 }).await;
    }
    end_hook(hook_id);
    FOLLOW_ON.store(false, SeqCst);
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
pub(crate) const OFF: i32 = -10000;

/// An overlay window over the game: no frame, transparent, always on top, not in the taskbar, never
/// focused, clicks go through. Made off the screen, shown or not; `ready` turns true once its page has
/// loaded (what is sent before is lost). The same WebView2 start options as the main window: WebView2
/// refuses a second view with other ones ("the group or resource is not in the correct state").
/// Overlay windows WebView2 refused to make: the loops ask for theirs every 100 ms or so, and a refusal
/// (0x8007139F, 2026-12-07) was tried again and written to the error log each time – 1,147 lines in two
/// minutes. Now each label waits 1 s, then twice as long after every refusal up to a minute, and the log
/// hears of it once (and once more after ten tries).
static BUILD_FAILS: std::sync::Mutex<BuildFails> = std::sync::Mutex::new(BuildFails(Vec::new()));

/// Per window label: (refusals in a row, when the next try may be, ms).
struct BuildFails(Vec<(String, u32, i64)>);

impl BuildFails {
    fn may_try(&self, label: &str, now: i64) -> bool {
        self.0.iter().all(|(l, _, next)| l != label || now >= *next)
    }
    /// A refusal: the wait before the next try grows; Some(the log's note) when it is to be logged.
    fn failed(&mut self, label: &str, now: i64) -> Option<String> {
        let at = match self.0.iter().position(|(l, ..)| l == label) {
            Some(i) => i,
            None => {
                self.0.push((label.to_string(), 0, 0));
                self.0.len() - 1
            }
        };
        let e = &mut self.0[at];
        e.1 += 1;
        e.2 = now + (1000i64 << (e.1 - 1).min(6)).min(60_000);
        match e.1 {
            1 => Some(String::new()),
            10 => Some(" (10 tries, now once a minute)".into()),
            _ => None,
        }
    }
    fn worked(&mut self, label: &str) {
        self.0.retain(|(l, ..)| l != label);
    }
}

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
    if !BUILD_FAILS.lock().unwrap().may_try(label, now_ms()) {
        return None;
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
    let win = match b.build() {
        Ok(w) => w,
        Err(e) => {
            if let Some(note) = BUILD_FAILS.lock().unwrap().failed(label, now_ms()) {
                log_error(label, &format!("{e}{note}"));
            }
            return None;
        }
    };
    BUILD_FAILS.lock().unwrap().worked(label);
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
pub fn board_spot((left, top, w, h): (i32, i32, i32, i32), wide: bool) -> (i32, i32, u32, u32) {
    let strip = strip_w(wide);
    let u = board_unit(w, h);
    let cx = f64::from(left) + f64::from(w) / 2.0;
    (
        (cx + (LINE_DX - strip / 2.0) * u).round() as i32,
        (f64::from(top) + STRIP_TOP * u).round() as i32,
        (strip * u).round().max(1.0) as u32,
        (STRIP_H * u).round().max(1.0) as u32,
    )
}

/// League's Config\game.cfg as text, read at most every few seconds and shared: the minimap timers,
/// the ult dials, the skill hint and the augment cards each read it on their own before (review
/// 2026-12-16). Empty when it can't be read – every reader has its defaults for a missing key.
pub(crate) fn game_cfg() -> std::sync::Arc<str> {
    const EVERY_MS: i64 = 3000;
    static C: Mutex<Option<(i64, std::sync::Arc<str>)>> = Mutex::new(None);
    let mut c = C.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let now = now_ms();
    if let Some((at, t)) = &*c {
        if now - at < EVERY_MS {
            return t.clone();
        }
    }
    let t: std::sync::Arc<str> = std::fs::read_to_string(
        std::path::Path::new(&riot::league_dir())
            .join("Config")
            .join("game.cfg"),
    )
    .unwrap_or_default()
    .into();
    *c = Some((now, t.clone()));
    t
}

/// Tab held in the game (not in a window over it).
pub(crate) fn tab_held() -> bool {
    tab_down() && front_is_game()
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

/// The keys that open the shop (Windows key codes, a byte each, up to four; 0: not known), set by
/// shopnums.rs from League's input.ini.
pub(crate) static SHOP_KEYS: AtomicU32 = AtomicU32::new(0);
static SHOP_KEY_N: AtomicU64 = AtomicU64::new(0);
/// Presses of Esc (it closes League's shop)
static ESC_N: AtomicU64 = AtomicU64::new(0);

/// Whether Esc went down since the caller's last look (`seen`: the count then).
pub(crate) fn esc_since(seen: &mut u64) -> bool {
    watch_input();
    let n = ESC_N.load(SeqCst);
    std::mem::replace(seen, n) != n
}

/// Clicks and presses of a shop key since the caller's last look (`seen`: its counts then): where
/// the last of those clicks was, and whether such a key went down – the shop opens only after one.
/// The key always counts as pressed while the shop's keys aren't known.
pub(crate) fn shop_input_since(seen: &mut (u64, u64)) -> (Option<(i32, i32)>, bool) {
    watch_input();
    let (c, k) = (CLICK_N.load(SeqCst), SHOP_KEY_N.load(SeqCst));
    let click = (c != seen.0).then(|| unpack(CLICK_AT.load(SeqCst)));
    let key = k != seen.1 || SHOP_KEYS.load(SeqCst) == 0;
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

/// The thread that looks at the mouse button, the level-up keys and the shop's keys: every 15 ms in a game, every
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
        let (mut was, mut keys_was, mut shop_was, mut esc_was) = (false, false, false, false);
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
            let shop = SHOP_KEYS
                .load(SeqCst)
                .to_le_bytes()
                .iter()
                .any(|&k| k != 0 && held(i32::from(k)));
            if shop && !shop_was {
                SHOP_KEY_N.fetch_add(1, SeqCst);
            }
            shop_was = shop;
            let esc = held(0x1B);
            if esc && !esc_was {
                ESC_N.fetch_add(1, SeqCst);
            }
            esc_was = esc;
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

/// The nearest window above the game in the order of windows that isn't one of the overlays and isn't
/// always on top – Rift Switch's own main window counts (the overlays stood over it). None: the game
/// is the top window that isn't always on top.
fn window_above_game() -> Option<windows::Win32::Foundation::HWND> {
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindow, GetWindowLongW, GetWindowThreadProcessId, IsWindowVisible, GWL_EXSTYLE,
        GW_HWNDPREV, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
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
            let style = GetWindowLongW(w, GWL_EXSTYLE) as u32;
            let topmost = style & WS_EX_TOPMOST.0 != 0;
            // the overlays let clicks through, the main window doesn't
            let overlay = pid == me && style & WS_EX_TRANSPARENT.0 != 0;
            if !overlay && !topmost && IsWindowVisible(w).as_bool() {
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

/// Nothing lies over the game: only then its pixels may be read (the chat, the minimap, the HUD) – a
/// window over it would be read as the game. The game in front, or every point of a grid over it is
/// its own (the overlays let clicks through, so they don't count).
pub(crate) fn game_uncovered() -> bool {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, WindowFromPoint, GA_ROOT};
    if front_is_game() {
        return true;
    }
    let (Some(game), Some((left, top, w, h))) = (game_window(), game_rect()) else {
        return false;
    };
    (0..8).all(|i| {
        (0..5).all(|k| {
            let p = POINT {
                x: left + (w * (2 * i + 1)) / 16,
                y: top + (h * (2 * k + 1)) / 10,
            };
            // SAFETY: plain Win32 calls
            unsafe { GetAncestor(WindowFromPoint(p), GA_ROOT) == game }
        })
    })
}

/// A window that can't be made is tried again twice, 5 s apart – never in a loop.
#[derive(Default)]
pub(crate) struct Tries(u32, i64);
impl Tries {
    pub(crate) const fn new() -> Self {
        Self(0, 0)
    }
    pub(crate) fn next(&mut self) -> bool {
        if self.0 >= 3 || now_ms() - self.1 < 5000 {
            return false;
        }
        *self = Self(self.0 + 1, now_ms());
        true
    }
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

/// The same for the components alone (live.rs `item_kind`): what still builds into something.
async fn item_parts() -> HashMap<i64, i64> {
    live::game_assets(data()).await["items"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, x)| x.get(2).and_then(Value::as_str) == Some("c"))
        .filter_map(|(id, x)| Some((id.parse().ok()?, x.get(3)?.as_i64()?)))
        .collect()
}

async fn read_game(prices: &HashMap<i64, i64>, parts: &HashMap<i64, i64>) -> Option<Value> {
    let players = riot::live_client("/liveclientdata/playerlist").await?;
    let me = riot::live_client("/liveclientdata/activeplayername").await?;
    let mut d = lane_gold(&players, me.as_str()?, (prices, parts), board().as_ref())?;
    // (no answer this time: as it was)
    if let Some(g) = riot::live_client("/liveclientdata/gamestats").await {
        let mode = g["gameMode"].as_str().unwrap_or("");
        AUGS.store(mode.to_ascii_uppercase().starts_with("KIWI"), SeqCst);
    }
    d["augs"] = json!(AUGS.load(SeqCst));
    Some(d)
}

/// The lane pairs of the own team against the other: row by row as the scoreboard was read (`board`,
/// rows dragged), else by position (draft and ranked), else in the game's order. {total, blue, red,
/// rows: [{diff, own, foe, lv, part}], lv, part, right} – own, foe: the two players' items; lv: their
/// levels, and all of the teams' (blue, red); part: how much of the items is in components (`prices`: every
/// item's, and the components' alone), the same way – overlay.js counts them less as effective gold; diff > 0: the own side has more; blue, red: the teams' gold; right: the
/// own team is the scoreboard's right column (red side – the scoreboard keeps blue left).
pub fn lane_gold(
    players: &Value,
    me: &str,
    (prices, parts): (&HashMap<i64, i64>, &HashMap<i64, i64>),
    board: Option<&Board>,
) -> Option<Value> {
    let list = players.as_array()?;
    let mine = list.iter().find(|p| riot::player_id(p) == Some(me))?["team"].as_str()?;
    let worth = |p: &Value, prices: &HashMap<i64, i64>| -> i64 {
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
    let gold = |p: &Value| worth(p, prices);
    let part = |p: &Value| worth(p, parts);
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
        // the rows as read off the scoreboard; the players not read fill the others in this order
        let rows = board.map(|b| {
            if (mine == "ORDER") == own {
                &b.blue
            } else {
                &b.red
            }
        });
        if let Some(rows) = rows {
            let mut rest = v.clone();
            let mut placed: Vec<Option<&Value>> = rows
                .iter()
                .map(|id| {
                    let k = rest
                        .iter()
                        .position(|p| id.is_some() && riot::player_id(p) == id.as_deref())?;
                    Some(rest.remove(k))
                })
                .collect();
            for slot in placed.iter_mut().filter(|s| s.is_none()) {
                if !rest.is_empty() {
                    *slot = Some(rest.remove(0));
                }
            }
            v = placed.into_iter().flatten().chain(rest).collect();
        }
        v
    };
    let (a, b) = (side(true), side(false));
    let sum = |v: &[&Value]| v.iter().map(|p| gold(p)).sum::<i64>();
    let part_of = |v: &[&Value]| v.iter().map(|p| part(p)).sum::<i64>();
    let level = |p: &Value| p["level"].as_i64().unwrap_or(1);
    let levels = |v: &[&Value]| json!(v.iter().map(|p| level(p)).collect::<Vec<_>>());
    let (own, other) = (sum(&a), sum(&b));
    let rows: Vec<Value> = a
        .iter()
        .zip(&b)
        .map(|(x, y)| {
            let (own, foe) = (gold(x), gold(y));
            json!({ "diff": own - foe, "own": own, "foe": foe, "lv": [level(x), level(y)],
                "part": [part(x), part(y)] })
        })
        .collect();
    let (blue, red) = if mine == "CHAOS" { (&b, &a) } else { (&a, &b) };
    Some(json!({
        "total": own - other,
        "blue": sum(blue),
        "red": sum(red),
        "rows": rows,
        "lv": [levels(blue), levels(red)],
        "part": [part_of(blue), part_of(red)],
        "right": mine == "CHAOS"
    }))
}

/// Moves the window only (its size, place in the stack and page stay): one asynchronous call, nothing
/// for the page to lay out or draw again – dragging the benchmarks no longer judders (2026-12-11:
/// position and size set every 15 ms made the page lay out and draw itself on the CPU each time).
pub(crate) fn move_to(w: &WebviewWindow, x: i32, y: i32) {
    if let Ok(h) = w.hwnd() {
        set_pos(h.0 as _, x, y);
    }
}

/// One window moved, asynchronously, nothing else of it touched (size, stack, focus).
fn set_pos(h: isize, x: i32, y: i32) {
    use windows::Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{
            SetWindowPos, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
        },
    };
    // SAFETY: the handle of a live overlay window; SetWindowPos copies its arguments
    unsafe {
        let _ = SetWindowPos(
            HWND(h as _),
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

    /// A window WebView2 refuses is tried again ever later and logged once, not every 100 ms
    #[test]
    fn a_refused_window_waits_longer_each_time() {
        let mut f = BuildFails(Vec::new());
        // two minutes of a loop asking every 100 ms, every try refused
        let (mut tries, mut logged) = (0, 0);
        for t in (0..120_000).step_by(100) {
            if f.may_try("overlay", t) {
                tries += 1;
                logged += usize::from(f.failed("overlay", t).is_some());
            }
        }
        // at 0, 1, 3, 7, 15, 31 and 63 s (then once a minute): 7 tries, one line (1,200 before)
        assert_eq!((tries, logged), (7, 1));
        // another window is not held up; one that worked starts over
        assert!(f.may_try("timers", 1000));
        f.worked("overlay");
        assert!(f.may_try("overlay", 120_100));
        assert_eq!(f.failed("overlay", 120_100), Some(String::new()));
    }

    #[test]
    fn the_place_settles_on_the_mean_of_the_reads() {
        let mut reads = vec![];
        // the first read 10 px off what is shown (a drag's mouse, an old game): taken
        assert_eq!(settled(&mut reads, (-110, 0), (-100, 0)), (-110, 0));
        // jitter of a pixel or two around it: kept
        assert_eq!(settled(&mut reads, (-108, 1), (-110, 0)), (-110, 0));
        assert_eq!(settled(&mut reads, (-111, 0), (-110, 0)), (-110, 0));
        // a first read 4 px off, the next ones right: the strip goes most of the way at once, the
        // rest once the off read has left the last 8
        let mut reads = vec![(-104, 0)];
        let mut at = settled(&mut reads, (-100, 0), (-104, 0));
        assert_eq!(at, (-102, 0));
        for _ in 0..7 {
            at = settled(&mut reads, (-100, 0), at);
        }
        assert_eq!(at, (-100, 0));
        assert_eq!(median([3.0, 1.0, 2.0].into_iter()), Some(2.0));
        assert_eq!(median([4.0, 1.0].into_iter()), Some(2.5));
        assert_eq!(median(std::iter::empty()), None);
    }

    #[test]
    fn the_strip_sits_on_the_middle_of_the_scoreboard() {
        // 5120×1440 (the screenshots): centred on the line between the teams
        // (0.40 wide since the looks got sizes: 130 % fits; the line between the teams stays where it was)
        assert_eq!(board_spot((0, 0, 5120, 1440), false), (2270, 259, 576, 691));
        // 1920×1080 on a second screen to the right
        assert_eq!(
            board_spot((1920, 0, 1920, 1080), false),
            (2663, 194, 432, 518)
        );
        // with the players' item gold outside the board: wider, the same middle
        assert_eq!(
            board_spot((1920, 0, 1920, 1080), true),
            (2198, 194, 1361, 518)
        );
        // 16:10 (1920×1200): still the height
        assert_eq!(board_spot((0, 0, 1920, 1200), false).3, 576);
        // narrower than 16:10 (4:3): the width
        assert_eq!(board_spot((0, 0, 1440, 1080), false).3, 432);
    }

    #[test]
    fn lane_pairs_by_position_with_the_item_values() {
        let all: HashMap<i64, i64> = [(3078, 3300), (1055, 450), (3340, 0), (2003, 50)].into();
        // (as if the blade still built into something)
        let some: HashMap<i64, i64> = [(1055, 450)].into();
        let prices = (&all, &some);
        let p = |id: &str, team: &str, pos: &str, champ: &str, items: Value| json!({ "riotId": id, "team": team, "position": pos, "rawChampionName": format!("game_character_displayname_{champ}"), "items": items, "level": if id == "Zed#1" { 9 } else { 7 } });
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
        let v = lane_gold(&list, "Me#EUW", prices, None).unwrap();
        // top first: Garen 450 against Darius 3300; mid: Ahri 3400 against Zed 450
        let diffs = |v: &Value| [v["rows"][0]["diff"].clone(), v["rows"][1]["diff"].clone()];
        assert_eq!(diffs(&v), [json!(-2850), json!(2950)]);
        // each player's items, for the board's outer sides
        assert_eq!(
            v["rows"][1],
            json!({ "diff": 2950, "own": 3400, "foe": 450, "lv": [7, 9], "part": [0, 450] })
        );
        // the components in the teams' items, on both sides' boards
        assert_eq!(v["part"], json!([450, 450]));
        assert_eq!(v["total"], 100);
        // the levels: blue's, then red's, on both sides' boards
        assert_eq!(v["lv"], json!([[7, 7], [7, 9]]));
        assert_eq!(
            lane_gold(&list, "Zed#1", prices, None).unwrap()["lv"],
            v["lv"]
        );
        // blue side: the own team is the left column; Zed (red) sees it on the right
        assert_eq!(v["right"], false);
        assert_eq!(
            lane_gold(&list, "Zed#1", prices, None).unwrap()["right"],
            true
        );
        // not in the game: nothing
        assert!(lane_gold(&list, "Other#1", prices, None).is_none());
        // the teams' gold: blue 3850, red 3750
        assert_eq!(
            (v["blue"].clone(), v["red"].clone()),
            (json!(3850), json!(3750))
        );
        // rows dragged: Ahri moved up to the first row, Darius down – each row compares the two in it
        let b = Board {
            blue: [Some("Me#EUW".into()), None, None, None, None],
            red: [None, Some("D#1".into()), None, None, None],
            ..Board::default()
        };
        let v = lane_gold(&list, "Me#EUW", prices, Some(&b)).unwrap();
        // Ahri 3400 against Zed 450, Garen 450 against Darius 3300
        assert_eq!(diffs(&v), [json!(2950), json!(-2850)]);
        // seen from the red side: the same board, the own team right
        let v = lane_gold(&list, "Zed#1", prices, Some(&b)).unwrap();
        assert_eq!(diffs(&v), [json!(-2950), json!(2850)]);
        assert_eq!(v["total"], -100);
    }

    /// On a real picture (RS_BOARD_PIC=<bgra file>,<width>,<height>): the words read and the time
    #[test]
    #[ignore]
    fn read_a_board_picture() {
        let Ok(v) = std::env::var("RS_BOARD_PIC") else {
            return;
        };
        let p: Vec<&str> = v.split(',').collect();
        let px = std::fs::read(p[0]).unwrap();
        let (w, h): (i32, i32) = (p[1].parse().unwrap(), p[2].parse().unwrap());
        let t = std::time::Instant::now();
        let words = crate::screen::read_words(px, w, h).unwrap();
        println!("{} words in {:?}", words.len(), t.elapsed());
        for x in words.iter().filter(|x| x.text.chars().count() > 3) {
            println!("{:6.0} {:6.0} {:3.0} {}", x.x, x.y, x.h, x.text);
        }
    }

    /// The scoreboard read off the screen: moved left and up, a row dragged – the names (a letter
    /// misread here and there) tell where the board is and who stands in which row
    #[test]
    fn the_scoreboard_is_found_by_its_names() {
        let (w, h) = (1920, 1080);
        let u = board_unit(w, h);
        let line = f64::from(w) / 2.0 + LINE_DX * u - 300.0;
        let row = |i: usize| (ROW0 + ROW * i as f64) * u - 40.0;
        let mut words = vec![];
        let mut word = |x: f64, y: f64, text: &str| {
            let n = words.len();
            words.push(crate::screen::Word {
                x,
                y: y - 6.0,
                w: 60.0,
                h: 12.0,
                text: text.into(),
                line: n,
            });
        };
        // blue: Garen's player first, the own player (Ahri's) dragged to the middle row
        word(line - NAME_L * u, row(0) - NAME_DY * u, "GarenMain");
        word(line - NAME_L * u, row(2) - NAME_DY * u, "Me");
        word(line - NAME_L * u + 1.0, row(4) - NAME_DY * u, "SupportOne");
        // red: names with a letter misread, one in two words
        word(line + NAME_R * u, row(0) - NAME_DY * u, "DariusTop");
        word(line + NAME_R * u, row(2) - NAME_DY * u + 2.0, "Zed");
        word(line + NAME_R * u + 70.0, row(2) - NAME_DY * u + 2.0, "Fan");
        word(line + NAME_R * u, row(3) - NAME_DY * u, "Shiro5una");
        // a kill message elsewhere with a name in it: too far off the line, left out
        word(100.0, 900.0, "GarenMain");
        // a name over a champion in the game, above the board right where a name of it would be
        word(
            line - NAME_L * u,
            row(0) - NAME_DY * u - 150.0,
            "SupportOne",
        );
        // the reader puts "Zed" and "Fan" on one line
        words[5].line = words[4].line;
        let p = |id: &str, name: &str, team: &str| json!({ "riotId": id, "riotIdGameName": name, "team": team });
        let players = json!([
            p("GarenMain#1", "GarenMain", "ORDER"),
            p("Me#EUW", "Me", "ORDER"),
            p("SupportOne#2", "SupportOne", "ORDER"),
            p("DariusTop#1", "DariusTop", "CHAOS"),
            p("ZedFan#3", "Zed Fan", "CHAOS"),
            p("ShiroSuna#4", "ShiroSuna", "CHAOS"),
        ]);
        let b = read_board(&words, &players, w, h).unwrap();
        assert_eq!((b.dx, b.dy), (-300, -40));
        assert_eq!(
            b.blue,
            [
                Some("GarenMain#1".into()),
                None,
                None,
                None,
                Some("SupportOne#2".into())
            ]
        );
        assert_eq!(
            b.red,
            [
                Some("DariusTop#1".into()),
                None,
                Some("ZedFan#3".into()),
                Some("ShiroSuna#4".into()),
                None
            ]
        );
        // "Me" is too short to be told from other words: its row stays to be filled
        // nothing like the board: nothing
        assert!(read_board(&words[..2], &players, w, h).is_none());
    }

    /// Dragging: the header band found where the mouse took it – the board goes with it; found where
    /// it was – a row was dragged; unlike both – not clear yet
    #[test]
    fn a_dragged_board_is_told_from_a_dragged_row() {
        // a band with some pattern (numbers, icons): 40 × 10
        let (bw, bh) = (40, 10);
        let px = |x: i32, y: i32| -> [u8; 4] {
            let v = ((x * 37 + y * 91) % 200) as u8 + if (x / 5 + y / 3) % 2 == 0 { 40 } else { 0 };
            [v, v / 2, 255 - v, 255]
        };
        let band: Vec<u8> = (0..bh)
            .flat_map(|y| (0..bw).flat_map(move |x| px(x, y)))
            .collect();
        let pad = 20;
        // the screen around it, the band drawn at (dx, dy) from its old place on a dark ground
        let screen = |dx: i32, dy: i32| -> Vec<u8> {
            let (w, h) = (bw + 2 * pad, bh + 2 * pad);
            let mut v = vec![0u8; (w * h * 4) as usize];
            for y in 0..bh {
                for x in 0..bw {
                    let i = (((pad + dy + y) * w + pad + dx + x) * 4) as usize;
                    v[i..i + 4].copy_from_slice(&px(x, y));
                }
            }
            v
        };
        // the board one frame behind the mouse: found at an earlier move
        let moves = [(0, 0), (4, 1), (9, 2), (13, 3)];
        assert_eq!(
            board_moved(&band, bw, bh, &screen(9, 2), pad, &moves),
            Some(true)
        );
        // the board stayed: a row dragged
        assert_eq!(
            board_moved(&band, bw, bh, &screen(0, 0), pad, &moves),
            Some(false)
        );
        // somewhere else (clamped at the screen's edge): not clear
        assert_eq!(
            board_moved(&band, bw, bh, &screen(-15, 7), pad, &moves),
            None
        );
        // the band out of the picture: nothing to say
        assert_eq!(band_diff(&band, bw, bh, &screen(0, 0), bw, bh, 5, 0), None);
    }

    /// A board dragged by a row: the area read first still holds all its names, and the board read
    /// there counts as moved – the whole picture is read (user 2026-12-11: the strip a row too low)
    #[test]
    fn a_dragged_board_is_read_again() {
        let (w, h) = (5120, 1440);
        let u = board_unit(w, h);
        let b = Board {
            dx: 40,
            dy: -60,
            ..Board::default()
        };
        let (x0, y0, cw, ch) = names_area(&b, w, h);
        let inside = |y: f64| (f64::from(y0)..=f64::from(y0 + ch)).contains(&y);
        let name_y = |row: f64| (ROW0 + row * ROW - NAME_DY) * u + f64::from(b.dy);
        // dragged a row up or down: its first and last names still in
        assert!(inside(name_y(-1.0)) && inside(name_y(5.0)));
        let line = f64::from(w) / 2.0 + LINE_DX * u + f64::from(b.dx);
        assert!(f64::from(x0) < line - NAME_L * u - 0.05 * u);
        assert!(f64::from(x0 + cw) > line + NAME_R * u + 0.2 * u);
        // a few pixels: the same place; a row: dragged
        let at = |dx: i32, dy: i32| Board {
            dx,
            dy,
            ..Board::default()
        };
        assert!(same_spot(&b, &at(43, -57), u));
        assert!(!same_spot(&b, &at(40, -60 + (ROW * u) as i32), u));
        assert!(!same_spot(&b, &at(140, -60), u));
    }
}
