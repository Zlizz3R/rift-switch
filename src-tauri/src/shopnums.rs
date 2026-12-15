//! The item set's numbers in the shop (setting "shopNums", user 2026-12-15): while the shop shows its tab
//! "Item Sets" with Rift Switch's own set, every item gets its number of games above it and its win
//! rate under its price – the same counts the set was made from (itemsets.rs, Riot's official API via
//! the stats job). Only looked at: nothing is sent to the game, nothing read from its memory.
//!
//! The shop is found, not assumed – it can be dragged anywhere and scaled (Shop Scale 0 to 1 doubles
//! it). Measured on a Practice Tool recording (5120×1440, 15.12.2026), all in units u = the main
//! panel's width / 962 (u = 1 at Shop Scale 0 on a 1440 px high game, 2 at Shop Scale 1):
//! - the main panel between two golden vertical lines 962 u apart;
//! - the tabs' glowing cyan underline, centred 97 u (Recommended), 288 u (All Items) and 480 u (Item
//!   Sets) right of the left line – its middle row is the height everything below is measured from;
//! - the item list: rows 106.25 u apart, the first icon's top 137 u under the underline at the top of
//!   the list; icons 36.5 u wide, 51.5 u apart, the first 66 u right of the left line; the list shows
//!   from 96 u to 594 u under the underline;
//! - the list's scrollbar thumb 577 u right of the left line, 35 u long, its top from 105 u (the list
//!   at the top) to 552 u (at the bottom) under the underline.
//!
//! Which block a row of icons is comes from the number of icons in the rows seen, checked against the
//! set's blocks, and the scrollbar where that leaves more than one answer. A row that doesn't fit (an
//! other set, the shop drawn wrongly – see docs/plans/shop-bug) shows nothing.
use super::*;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

static RUNNING: AtomicBool = AtomicBool::new(false);
/// The window's page has loaded (events sent before are lost).
static READY: AtomicBool = AtomicBool::new(false);
const LABEL: &str = "shopnums";

/// The numbers of the set written last (itemsets.rs): per block, per item (id, games, wins).
static NUMBERS: Mutex<Option<Nums>> = Mutex::new(None);
pub(crate) type Nums = Vec<Vec<(i64, u32, u32)>>;

/// The main panel's width in units.
const PANEL: f64 = 962.0;
/// The tabs' middles right of the left line.
const TABS: [f64; 3] = [97.0, 288.0, 480.0];
const FIRST_X: f64 = 66.0;
const STEP_X: f64 = 51.5;
const ICON: f64 = 36.5;
const ROW: f64 = 106.25;
const FIRST_Y: f64 = 137.0;
const LIST_TOP: f64 = 96.0;
const LIST_BOTTOM: f64 = 594.0;
const THUMB_X: f64 = 577.0;
const THUMB_TOP: f64 = 105.0;
const THUMB_BOTTOM: f64 = 552.0;
/// How far the list scrolls: its rows' height less this (measured: 7 blocks scroll 248 u).
const SCROLL_LESS: f64 = 496.0;
/// At most this many items in a row (itemsets.rs CHOICES).
const MAX_ICONS: usize = 8;
/// How often the shop is looked for while it isn't known (ms), and how often a known one is read.
const SEARCH_MS: i64 = 1000;
const SEARCH_SLOW_MS: i64 = 3000;
const READ_MS: i64 = 400;
/// A known shop not seen: the whole game is looked at this often too (it may have been moved).
const MOVED_MS: i64 = 6000;

fn wanted() -> bool {
    with(|c| c.st.set_bool("shopNums"))
}

/// The set just written to the account: its numbers are the ones shown.
pub(crate) fn remember(n: Nums) {
    *NUMBERS.lock().unwrap() = Some(n);
}

/// A new game phase: the shop is looked at while a game runs.
pub(crate) fn on_phase(p: &str) {
    if crate::watcher::IN_GAME.contains(&p) && wanted() && !RUNNING.swap(true, SeqCst) {
        tauri::async_runtime::spawn(run());
    }
}

/// A picture cut off the screen: BGRA rows.
pub struct Cut<'a> {
    pub px: &'a [u8],
    pub w: usize,
    pub h: usize,
}

/// The shop with its tab "Item Sets" open: its left line (x), the underline's middle row (y), the unit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shop {
    pub l: f64,
    pub y0: f64,
    pub u: f64,
}

/// A row of icons seen in the list: its icons' top and how many.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub top: f64,
    pub icons: usize,
}

impl Cut<'_> {
    fn rgb(&self, x: usize, y: usize) -> (i32, i32, i32) {
        let p = &self.px[(y * self.w + x) * 4..];
        (i32::from(p[2]), i32::from(p[1]), i32::from(p[0]))
    }
    /// The panel's golden frame.
    fn gold(&self, x: usize, y: usize) -> bool {
        let (r, g, b) = self.rgb(x, y);
        r > 85 && r - b > 35 && g * 10 > r * 6 && g < r && b * 4 < g * 3
    }
    /// The open tab's glowing underline.
    fn cyan(&self, x: usize, y: usize) -> bool {
        let (r, g, b) = self.rgb(x, y);
        g > 200 && b > 200 && r < 110
    }
    /// An icon's grey frame (the list's background is a dark teal: little red, more blue).
    fn frame(&self, x: usize, y: usize) -> bool {
        let (r, g, b) = self.rgb(x, y);
        r >= 20 && b - r < 22 && g - r < 16 && r < 140
    }

    /// Golden vertical lines: (x, top, length) – the longest run of each column group, every second
    /// column and row looked at.
    fn lines(&self, min: usize) -> Vec<(usize, usize, usize)> {
        let mut cols: Vec<(usize, usize, usize)> = vec![];
        for x in (0..self.w).step_by(2) {
            let (mut run, mut best, mut top) = (0, 0, 0);
            for y in (0..self.h).step_by(2) {
                if self.gold(x, y) {
                    run += 2;
                    if run > best {
                        best = run;
                        top = y + 2 - run;
                    }
                } else {
                    run = 0;
                }
            }
            if best >= min {
                cols.push((x, top, best));
            }
        }
        // neighbouring columns are one line: its leftmost column, its longest run
        let mut out: Vec<(usize, usize, usize)> = vec![];
        for c in cols {
            match out.last_mut() {
                Some(l) if c.0 <= l.0 + 6 => {
                    if c.2 > l.2 {
                        (l.1, l.2) = (c.1, c.2);
                    }
                }
                _ => out.push(c),
            }
        }
        out
    }

    /// The underline's middle row in a band, and how many of its pixels are cyan there.
    fn underline(&self, x0: f64, x1: f64, y0: f64, y1: f64) -> Option<(f64, usize)> {
        let cl = |v: f64, n: usize| (v.max(0.0) as usize).min(n);
        let (x0, x1) = (cl(x0, self.w), cl(x1, self.w));
        let (y0, y1) = (cl(y0, self.h), cl(y1, self.h));
        let counts: Vec<(usize, usize)> = (y0..y1)
            .map(|y| (y, (x0..x1).filter(|&x| self.cyan(x, y)).count()))
            .collect();
        let best = counts.iter().map(|c| c.1).max()?;
        if best == 0 {
            return None;
        }
        // the rows of at least half the best one: their weighted middle
        let (mut sum, mut wt) = (0.0, 0.0);
        for &(y, n) in counts.iter().filter(|c| c.1 * 2 >= best) {
            sum += y as f64 * n as f64;
            wt += n as f64;
        }
        Some((sum / wt, best))
    }

    /// The shop with "Item Sets" open, looked for in the whole picture.
    pub fn find(&self) -> Option<Shop> {
        let k = self.h as f64 / 1440.0;
        let lines = self.lines((150.0 * k) as usize);
        let mut best: Option<(Shop, usize)> = None;
        for (i, a) in lines.iter().enumerate() {
            for b in &lines[i + 1..] {
                let u = (b.0 - a.0) as f64 / PANEL;
                if u < 0.9 * k || u > 2.2 * k || a.2 < (150.0 * u) as usize {
                    continue;
                }
                if (a.1 as f64 - b.1 as f64).abs() > 90.0 * u {
                    continue;
                }
                if let Some(s) = self.check(a.0 as f64, a.1 as f64, u) {
                    let n = a.2 + b.2;
                    if best.is_none_or(|x| n > x.1) {
                        best = Some((s, n));
                    }
                }
            }
        }
        best.map(|b| b.0)
    }

    /// Is the left line at `l` (its run from `top`) a shop with "Item Sets" open? The underline is
    /// looked for near the line's top; the other tabs' places must glow less.
    pub fn check(&self, l: f64, top: f64, u: f64) -> Option<Shop> {
        let (y0, y1) = (top - 120.0 * u, top + 140.0 * u);
        let half = 75.0 * u;
        let (y, n) = self.underline(l + TABS[2] * u - half, l + TABS[2] * u + half, y0, y1)?;
        if (n as f64) < 18.0 * u {
            return None;
        }
        for t in &TABS[..2] {
            let other =
                self.underline(l + t * u - half, l + t * u + half, y - 4.0 * u, y + 4.0 * u);
            if other.is_some_and(|o| o.1 >= n) {
                return None;
            }
        }
        let s = Shop { l, y0: y, u };
        // a list must stand under it, the icons in their places
        Some(s)
    }

    /// The fraction of an icon's top edge that is frame at a row (the corners left out: a star sits on
    /// the top left one).
    fn edge(&self, x: f64, y: f64, u: f64) -> f64 {
        let yi = y.round();
        if yi < 0.0 || yi as usize >= self.h {
            return 0.0;
        }
        let (a, b) = ((x + 8.0 * u).round() as i64, (x + 30.0 * u).round() as i64);
        if a < 0 || b as usize >= self.w || b <= a {
            return 0.0;
        }
        let n = (a..b)
            .filter(|&xx| self.frame(xx as usize, yi as usize))
            .count();
        n as f64 / (b - a) as f64
    }

    /// The rows of icons wholly in the list, top to bottom.
    pub fn rows(&self, s: &Shop) -> Vec<Row> {
        let u = s.u;
        let x0 = s.l + FIRST_X * u;
        // (a row cut off by the list's top would show its cut as its top)
        let (from, to) = (
            s.y0 + (LIST_TOP + 3.0) * u,
            s.y0 + LIST_BOTTOM * u - ICON * u,
        );
        let mut out: Vec<Row> = vec![];
        let mut y = from.max(0.0).ceil();
        while y <= to && (y as usize) < self.h {
            let e = self.edge(x0, y, u);
            // a top edge: frame here, the list's background just above
            if e >= 0.6 && self.edge(x0, y - 2.0 * u, u) < 0.2 {
                // the best row of the edge (it may be two pixels thick)
                let top = (0..3)
                    .map(|d| y + f64::from(d))
                    .max_by(|a, b| self.edge(x0, *a, u).total_cmp(&self.edge(x0, *b, u)))
                    .unwrap_or(y);
                // the bottom edge must be there too: an icon, not a line of text
                let bottom =
                    (-2..=2).any(|d| self.edge(x0, top + ICON * u + f64::from(d), u) >= 0.5);
                if bottom && out.last().is_none_or(|r| top - r.top > ICON * u) {
                    let icons = (0..MAX_ICONS)
                        .take_while(|&i| {
                            let x = x0 + i as f64 * STEP_X * u;
                            (-1..=2).any(|d| self.edge(x, top + f64::from(d), u) >= 0.5)
                        })
                        .count();
                    out.push(Row { top, icons });
                    y = top + ICON * u;
                }
            }
            y += 1.0;
        }
        out
    }

    /// Where the scrollbar's thumb stands: 0 at the top, 1 at the bottom (None: not seen).
    pub fn thumb(&self, s: &Shop) -> Option<f64> {
        let u = s.u;
        let (from, to) = (
            s.y0 + (THUMB_TOP - 10.0) * u,
            s.y0 + (THUMB_BOTTOM + 45.0) * u,
        );
        let mut best: Option<(f64, usize)> = None;
        for dx in -4..=4 {
            let x = (s.l + THUMB_X * u).round() as i64 + dx;
            if x < 0 || x as usize >= self.w {
                continue;
            }
            let (mut run, mut st) = (0usize, 0usize);
            for y in from.max(0.0) as usize..(to as usize).min(self.h) {
                let (r, g, b) = self.rgb(x as usize, y);
                if r > 70 && r + g + b > 200 {
                    if run == 0 {
                        st = y;
                    }
                    run += 1;
                } else {
                    if run as f64 >= 25.0 * u && best.is_none_or(|b| run > b.1) {
                        best = Some((st as f64, run));
                    }
                    run = 0;
                }
            }
        }
        let (top, _) = best?;
        let f = (top - (s.y0 + THUMB_TOP * u)) / ((THUMB_BOTTOM - THUMB_TOP) * u);
        Some(f.clamp(0.0, 1.0))
    }
}

/// Which block each row seen is (None for a row that doesn't fit). The rows must stand one block
/// apart; their numbers of icons are the blocks' (at most 8) – all of them, or all but one (something
/// over the shop). More than one answer: the one the scrollbar says. None: the set isn't this one.
pub fn place(
    rows: &[Row],
    thumb: Option<f64>,
    s: &Shop,
    counts: &[usize],
) -> Option<Vec<Option<usize>>> {
    if rows.is_empty() || counts.is_empty() {
        return None;
    }
    // the rows one block apart from the most others (a tooltip's row in between doesn't count)
    let apart = |a: &Row, b: &Row| {
        let d = (b.top - a.top) / s.u / ROW;
        (d >= -0.01 && ((d - d.round()) * ROW).abs() <= 4.0).then(|| d.round() as usize)
    };
    let first = (0..rows.len())
        .max_by_key(|&i| rows.iter().filter(|b| apart(&rows[i], b).is_some()).count())?;
    let first = (0..=first)
        .find(|&i| apart(&rows[i], &rows[first]).is_some())
        .unwrap_or(first);
    let kept: Vec<(usize, &Row)> = rows
        .iter()
        .enumerate()
        .filter(|(_, b)| apart(&rows[first], b).is_some())
        .collect();
    let at: Vec<usize> = kept
        .iter()
        .filter_map(|(_, b)| apart(&rows[first], b))
        .collect();
    let rows_all = rows;
    let rows: Vec<&Row> = kept.iter().map(|k| k.1).collect();
    let shown: Vec<usize> = counts.iter().map(|&c| c.min(MAX_ICONS)).collect();
    let span = at.last().copied().unwrap_or(0) + 1;
    let hits = |k: usize| {
        rows.iter()
            .zip(&at)
            .filter(|(r, &j)| r.icons == shown[k + j])
            .count()
    };
    let need = rows.len().saturating_sub(1).max(1).max(rows.len().min(2));
    let fits: Vec<usize> = (0..shown.len())
        .filter(|&k| k + span <= shown.len() && hits(k) >= need)
        .collect();
    let best = fits.iter().map(|&k| hits(k)).max()?;
    let fits: Vec<usize> = fits.into_iter().filter(|&k| hits(k) == best).collect();
    let k = if fits.len() == 1 {
        fits[0]
    } else {
        let f = thumb?;
        // how far the list is scrolled for each answer, against what the thumb says
        let top = s.y0 + FIRST_Y * s.u;
        let most = (shown.len() as f64 * ROW - SCROLL_LESS).max(1.0) * s.u;
        fits.into_iter().min_by(|a, b| {
            let d = |k: usize| ((k as f64 * ROW * s.u - (rows[0].top - top)) / most - f).abs();
            d(*a).total_cmp(&d(*b))
        })?
    };
    let mut out = vec![None; rows_all.len()];
    for ((i, r), &j) in kept.iter().zip(&at) {
        out[*i] = (r.icons == shown[k + j]).then_some(k + j);
    }
    Some(out)
}

/// What the page shows: each item of the rows seen – its icon's middle, top and size in shares of the
/// window over the list (`area`), its games and win rate.
fn labels(
    rows: &[Row],
    blocks: &[Option<usize>],
    s: &Shop,
    nums: &Nums,
    area: (f64, f64, f64, f64),
) -> Vec<Value> {
    let mut out = vec![];
    // the win rate stands under the price: not when that is under the list's bottom
    let low = s.y0 + (LIST_BOTTOM - 70.0) * s.u;
    for (r, k) in rows.iter().zip(blocks) {
        let Some(row) = k.and_then(|k| nums.get(k)) else {
            continue;
        };
        for (i, &(_, n, w)) in row.iter().take(MAX_ICONS).enumerate() {
            if n == 0 {
                continue;
            }
            let x = s.l + (FIRST_X + i as f64 * STEP_X + ICON / 2.0) * s.u;
            out.push(json!({
                "x": (x - area.0) / area.2,
                "y": (r.top - area.1) / area.3,
                "s": ICON * s.u / area.3,
                "first": i == 0,
                "n": n,
                "wr": (r.top <= low).then(|| (f64::from(w) * 1000.0 / f64::from(n)).round() / 10.0),
            }));
        }
    }
    out
}

/// The window over the list: (x, y, w, h) in the game's pixels, the games' line above the first row
/// included.
fn area(s: &Shop) -> (f64, f64, f64, f64) {
    let u = s.u;
    (
        s.l + (FIRST_X - 10.0) * u,
        s.y0 + (LIST_TOP - 14.0) * u,
        (MAX_ICONS as f64 * STEP_X + 20.0) * u,
        (LIST_BOTTOM - LIST_TOP + 14.0) * u,
    )
}

async fn run() {
    let mut win: Option<WebviewWindow> = None;
    let mut tries = overlay::Tries::new();
    let mut known: Option<Shop> = None;
    let mut shown: Option<String> = None;
    let (mut looked_at, since, mut searched) = (0i64, now_ms(), 0i64);
    while game_on() && wanted() {
        sleep(150).await;
        if !overlay::game_shown() {
            if shown.take().is_some() {
                hide(&win);
            }
            continue;
        }
        if let Some(w) = win.as_ref().filter(|_| shown.is_some()) {
            overlay::keep_on_top(w);
        }
        // no set of Rift Switch's written: nothing to show, nothing looked for
        let nums = NUMBERS.lock().unwrap().clone();
        if nums.is_none() {
            continue;
        }
        let every = match known {
            Some(_) => READ_MS,
            None if now_ms() - since > 60_000 => SEARCH_SLOW_MS,
            None => SEARCH_MS,
        };
        if now_ms() - looked_at < every || !overlay::game_uncovered() {
            continue;
        }
        looked_at = now_ms();
        let Some(game) = overlay::game_rect() else {
            continue;
        };
        let counts: Vec<usize> = nums.iter().flatten().map(Vec::len).collect();
        // the known shop's spot is looked at; now and then the whole game (it may have been moved
        // while closed)
        let was = known.filter(|_| now_ms() - searched < MOVED_MS);
        if was.is_none() {
            searched = now_ms();
        }
        let looked = tauri::async_runtime::spawn_blocking(move || {
            crate::perf::timed("shop numbers", || look(game, was, &counts))
        })
        .await
        .ok()
        .flatten();
        let Some((shop, rows, blocks)) = looked else {
            // not seen: closed (looked for again where it was) or moved (the whole game, see above)
            if shown.take().is_some() {
                hide(&win);
            }
            continue;
        };
        known = Some(shop);
        let (Some(nums), Some(blocks)) = (nums, blocks) else {
            if shown.take().is_some() {
                hide(&win);
            }
            continue;
        };
        let a = area(&shop);
        let list = labels(&rows, &blocks, &shop, &nums, a);
        if list.is_empty() {
            if shown.take().is_some() {
                hide(&win);
            }
            continue;
        }
        if win.is_none() && tries.next() {
            win = open();
        }
        let Some(w) = win.as_ref().filter(|_| READY.load(SeqCst)) else {
            continue;
        };
        let rect = (
            game.0 + a.0.round() as i32,
            game.1 + a.1.round() as i32,
            a.2.round() as i32,
            a.3.round() as i32,
        );
        let key = format!("{rect:?}");
        if shown.as_deref() != Some(key.as_str()) {
            let _ = w.set_position(tauri::PhysicalPosition::new(rect.0, rect.1));
            let _ = w.set_size(tauri::PhysicalSize::new(rect.2 as u32, rect.3 as u32));
        }
        let _ = app().emit_to(LABEL, "shopnums", json!({ "show": true, "list": list }));
        if shown.is_none() {
            overlay::show_quietly(w, true);
            overlay::keep_on_top(w);
        }
        shown = Some(key);
    }
    if let Some(w) = app().get_webview_window(LABEL) {
        let _ = w.close();
    }
    RUNNING.store(false, SeqCst);
}

/// One look: the known shop's spot first (a small cut), else the whole game. The shop, its rows and
/// which blocks they are (None: they don't fit the set).
type Look = (Shop, Vec<Row>, Option<Vec<Option<usize>>>);
fn look(game: (i32, i32, i32, i32), known: Option<Shop>, counts: &[usize]) -> Option<Look> {
    let (gx, gy, gw, gh) = game;
    let read = |s: Shop, cut: &Cut, dx: f64, dy: f64| -> Look {
        let rows = cut.rows(&s);
        let blocks = place(&rows, cut.thumb(&s), &s, counts);
        let s = Shop {
            l: s.l + dx,
            y0: s.y0 + dy,
            u: s.u,
        };
        let rows = rows
            .into_iter()
            .map(|r| Row {
                top: r.top + dy,
                icons: r.icons,
            })
            .collect();
        (s, rows, blocks)
    };
    if let Some(k) = known {
        // the panel's left part, from the underline's band to the list's bottom
        let x = (k.l - 10.0 * k.u).max(0.0).round() as i32;
        let y = (k.y0 - 20.0 * k.u).max(0.0).round() as i32;
        let w = ((PANEL * 0.62) * k.u).round() as i32;
        let h = ((LIST_BOTTOM + 30.0) * k.u).round() as i32;
        let (w, h) = (w.min(gw - x), h.min(gh - y));
        if w > 0 && h > 0 {
            let px = crate::screen::grab_rect(gx + x, gy + y, w, h)?;
            let cut = Cut {
                px: &px,
                w: w as usize,
                h: h as usize,
            };
            let local = Shop {
                l: k.l - f64::from(x),
                y0: k.y0 - f64::from(y),
                u: k.u,
            };
            let top = local.y0 - 40.0 * k.u;
            if let Some(s) = cut.check(local.l, top.max(0.0), k.u) {
                if (s.y0 - local.y0).abs() < 3.0 * k.u {
                    return Some(read(local, &cut, f64::from(x), f64::from(y)));
                }
            }
        }
        return None;
    }
    let px = crate::screen::grab_rect(gx, gy, gw, gh)?;
    let cut = Cut {
        px: &px,
        w: gw as usize,
        h: gh as usize,
    };
    let s = cut.find()?;
    Some(read(s, &cut, 0.0, 0.0))
}

fn hide(win: &Option<WebviewWindow>) {
    if let Some(w) = win {
        let _ = app().emit_to(LABEL, "shopnums", json!({ "show": false }));
        overlay::show_quietly(w, false);
    }
}

fn open() -> Option<WebviewWindow> {
    let w = overlay::overlay_window(
        LABEL,
        "shopnums.html",
        "Rift Switch item set numbers",
        (300.0, 300.0),
        &READY,
        false,
    )?;
    // the numbers lie over the list that is read: they must not read themselves
    crate::screen::hide_from_capture(&w);
    Some(w)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shop() -> Shop {
        Shop {
            l: 100.0,
            y0: 50.0,
            u: 2.0,
        }
    }
    /// The k-th block's row with the list scrolled by `scroll` u.
    fn at(k: f64, icons: usize, scroll: f64) -> Row {
        Row {
            top: 50.0 + (FIRST_Y + k * ROW - scroll) * 2.0,
            icons,
        }
    }
    fn row(k: f64, icons: usize) -> Row {
        at(k, icons, 0.0)
    }

    #[test]
    fn rows_are_placed_by_their_icons_and_the_scrollbar() {
        let s = shop();
        let set = [6, 8, 6, 8, 8, 8, 8, 8];
        // the start, item 1, the boots: only one answer
        let r = [row(0.0, 6), row(1.0, 8), row(2.0, 6)];
        assert_eq!(
            place(&r, None, &s, &set),
            Some(vec![Some(0), Some(1), Some(2)])
        );
        // four rows of eight: the scrollbar says which (at the bottom: the last four)
        // (n blocks scroll n × 106.25 − 496 u, as measured)
        let r: Vec<Row> = (4..8).map(|k| at(f64::from(k), 8, 354.0)).collect();
        assert_eq!(place(&r, None, &s, &set), None);
        let bottom = Some(vec![Some(4), Some(5), Some(6), Some(7)]);
        assert_eq!(place(&r, Some(1.0), &s, &set), bottom);
        let r: Vec<Row> = (3..7).map(|k| at(f64::from(k), 8, 230.0)).collect();
        let mid = Some(vec![Some(3), Some(4), Some(5), Some(6)]);
        assert_eq!(place(&r, Some(0.65), &s, &set), mid);
        // something over one row: the others still have their numbers
        // (blocks 2 to 5 would fit as well: the scrollbar at the top says which)
        let r = [row(0.0, 6), row(1.0, 8), row(2.0, 2), row(3.0, 8)];
        assert_eq!(
            place(&r, Some(0.0), &s, &set),
            Some(vec![Some(0), Some(1), None, Some(3)])
        );
        // a row in between (a tooltip) is left out
        let mut r = vec![row(0.0, 6), row(1.0, 8), row(2.0, 6)];
        r.insert(
            1,
            Row {
                top: r[0].top + 40.0,
                icons: 3,
            },
        );
        assert_eq!(
            place(&r, None, &s, &set),
            Some(vec![Some(0), None, Some(1), Some(2)])
        );
        // an other set
        let r = [row(0.0, 5), row(1.0, 4), row(2.0, 7)];
        assert_eq!(place(&r, Some(0.0), &s, &set), None);
    }

    #[test]
    fn the_labels_stand_on_their_items() {
        let s = shop();
        let nums: Nums = vec![vec![(1055, 200, 110), (2003, 0, 0)], vec![(3031, 50, 20)]];
        let rows = [row(0.0, 2), row(1.0, 1)];
        let a = area(&s);
        let l = labels(&rows, &[Some(0), None], &s, &nums, a);
        // the item without games and the row that doesn't fit have none
        assert_eq!(l.len(), 1);
        assert_eq!(l[0]["n"], 200);
        assert_eq!(l[0]["wr"], 55.0);
        let x = l[0]["x"].as_f64().unwrap() * a.2 + a.0;
        assert!((x - (100.0 + (FIRST_X + ICON / 2.0) * 2.0)).abs() < 1e-6);
        // a row low in the list: its win rate would be under the list's bottom
        let low = Row {
            top: 50.0 + (LIST_BOTTOM - 50.0) * 2.0,
            icons: 2,
        };
        let l = labels(&[low], &[Some(0)], &s, &nums, a);
        assert!(l[0]["wr"].is_null());
    }

    /// Replays the shop recording (raw RGB pictures 5120×1440 in RS_SHOP): what is found in each.
    #[test]
    #[ignore]
    fn replay_shop() {
        let Ok(dir) = std::env::var("RS_SHOP") else {
            return;
        };
        let counts: Vec<usize> = std::env::var("RS_COUNTS")
            .unwrap_or_else(|_| "6,8,6,8,8,8,8".into())
            .split(',')
            .filter_map(|x| x.parse().ok())
            .collect();
        let mut names: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "rgb"))
            .collect();
        names.sort();
        for p in names {
            let rgb = std::fs::read(&p).unwrap();
            let mut px = vec![0u8; rgb.len() / 3 * 4];
            for (i, c) in rgb.chunks(3).enumerate() {
                px[i * 4..i * 4 + 3].copy_from_slice(&[c[2], c[1], c[0]]);
            }
            let cut = Cut {
                px: &px,
                w: 5120,
                h: 1440,
            };
            let t = std::time::Instant::now();
            let s = cut.find();
            let ms = t.elapsed().as_secs_f64() * 1000.0;
            let name = p.file_stem().unwrap().to_string_lossy().to_string();
            match s {
                None => println!("{name} – ({ms:.1} ms)"),
                Some(s) => {
                    let rows = cut.rows(&s);
                    let th = cut.thumb(&s);
                    let b = place(&rows, th, &s, &counts);
                    // RS_LABELS: what the page gets, with made-up numbers
                    if std::env::var("RS_LABELS").is_ok() {
                        let nums: Nums = counts
                            .iter()
                            .enumerate()
                            .map(|(k, &c)| {
                                (0..c)
                                    .map(|i| {
                                        (
                                            1,
                                            40 + 97 * (k + i) as u32 % 900,
                                            20 + 53 * (k + i) as u32 % 450,
                                        )
                                    })
                                    .collect()
                            })
                            .collect();
                        let l = labels(&rows, b.as_deref().unwrap_or(&[]), &s, &nums, area(&s));
                        println!("{name} {}", json!(l));
                    }
                    let r: Vec<String> = rows
                        .iter()
                        .map(|r| format!("{:.0}:{}", (r.top - s.y0) / s.u, r.icons))
                        .collect();
                    println!(
                        "{name} l {:.0} y0 {:.1} u {:.3} rows {} thumb {:?} blocks {b:?} ({ms:.1} ms)",
                        s.l,
                        s.y0,
                        s.u,
                        r.join(" "),
                        th.map(|f| (f * 100.0).round())
                    );
                }
            }
        }
    }
}
