//! The item set's numbers in the shop (setting "shopNums", user 2026-12-15): while the shop shows its tab
//! "Item Sets" with one of Rift Switch's sets, every item gets its number of games above it and its win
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
//! Since 2026-12-16 (the user's first game with it: numbers gone on hover, changing, late while
//! scrolling, seconds away after a resize) the list is followed like a page, as the scoreboard's strip
//! follows a drag: the window lies over the list's visible part and holds the numbers of the whole set,
//! one under the other; only how far the list is scrolled changes (a `transform` on the page). Which set
//! and where in it is settled once (the icons in each row, the scrollbar) and then held: a row hidden by
//! a tooltip changes nothing, only rows that clearly fit another place or set do. The mouse wheel over
//! the list (a low-level hook, only while the numbers show) moves the page as League moves its list –
//! the same distance, the same glide (`turn`), at once instead of after a look at the screen, which
//! always came a few frames late and stopped before League's glide did (the user's second game,
//! 16.12.); a whole read checks where the list stopped. The left button held (the scrollbar dragged)
//! makes it look every few milliseconds at just the icons' first column and the scrollbar; otherwise a
//! glance at the tab's underline (still open?) and now and then a whole read to check. A shop gone from
//! its place (resized, moved) is looked for at once, several times, before the slow search again.
use super::*;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering::SeqCst};

static RUNNING: AtomicBool = AtomicBool::new(false);
/// The window's page has loaded (events sent before are lost).
static READY: AtomicBool = AtomicBool::new(false);
const LABEL: &str = "shopnums";

/// The numbers of the sets written last (itemsets.rs): per set (its title), per block, per item (id,
/// games, wins). Kept in a file too: the app started again in a game still knows them. They show only
/// on a set whose title the shop shows (the user's own Heimerdinger set got another champion's numbers
/// by its rows of icons alone, 16.12.).
static NUMBERS: Mutex<Option<std::sync::Arc<Sets>>> = Mutex::new(None);
/// When the file was last tried while no numbers were known (it is read at most every NUMBERS_RETRY).
static NUMBERS_TRIED: AtomicI64 = AtomicI64::new(0);
const NUMBERS_RETRY: i64 = 5000;
/// Where the shop was last seen open (any tab), for the skill hint's quick look (`shop_open_now`).
static LAST_SHOP: Mutex<Option<Shop>> = Mutex::new(None);
/// When `shop_open_now` last looked through the whole game.
static LAST_FULL: AtomicI64 = AtomicI64::new(0);
const FULL_EVERY: i64 = 2000;
pub(crate) type Nums = Vec<Vec<(i64, u32, u32)>>;
pub(crate) type Sets = Vec<(String, Nums)>;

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
/// While the shop isn't known: the whole game looked at this often (ms), slower after a minute – only
/// when League's shop keys can't be read. Else a look follows a shop key or a click on the HUD (the
/// shop opens only after one), and only this often without one (a right click on the shopkeeper; the
/// whole game every 3 s was the shop numbers' biggest cost in a game, review 2026-12-16).
const SEARCH_MS: i64 = 1000;
const SEARCH_SLOW_MS: i64 = 3000;
const IDLE_MS: i64 = 10_000;
/// After a shop key or a click on the HUD: the first look this long after it (the shop drawn).
const OPENING_MS: i64 = 100;
/// A known shop closed: is it open again where it was (a glance at the tabs)? And the whole game
/// now and then (it may have been moved while closed).
const CHECK_MS: i64 = 150;
const MOVED_MS: i64 = 6000;
/// A shop just gone from its place (resized; mostly closed): the whole game this often for this long –
/// three looks, each a grab of the whole game (was ten, every 0.15 s: the moment a player walks out
/// of the fountain, review 16.12.2026). Dragged shops are followed (`ShopDrag`).
const LOST_EVERY: i64 = 400;
const LOST_FOR: i64 = 1200;
/// The numbers shown: a whole read to check them this often while nothing moves.
const VERIFY_MS: i64 = 1000;
/// The item's own window looked for this often while the mouse is over the shop.
const TIP_MS: i64 = 120;
/// How League's list moves on a notch of the wheel (measured on recordings at 5120×1440, 16.12.2026,
/// at 60 frames a second the second time): down it glides – what is left shrinks to 1/e every 0.2 s,
/// all the way, done after about 1 s –, up it jumps at once. A notch goes 120 screen pixels whatever
/// the shop's size (one wheel delta; measured with the shop at u = 1.0, 1.29, 1.48 and 2.0 – 81 u was
/// right only at 1.48). No longer learned from the reads after a glide: they are a few pixels off,
/// and what was learned of them made the numbers stop short of the list.
const GLIDE_MS: f64 = 200.0;
const GLIDE_DONE_MS: i64 = 1000;
const NOTCH_PX: f64 = 120.0;
/// Where the set's title stands (the list to pick it from, over the item list): u under the underline,
/// and right of the left line.
const TITLE_Y: (f64, f64) = (58.0, 92.0);
const TITLE_X: (f64, f64) = (8.0, 560.0);
/// The title read again this often while the numbers show (another set picked).
const TITLE_MS: i64 = 2000;

/// A whole read that finds none of the rows where they should be, this many times in a row: another
/// set is chosen, the numbers go.
const MISSES: u8 = 3;
/// A whole read moves the numbers only when it finds them this many pixels off or more: the reads
/// are a pixel or two off themselves, and each such small step was seen as the numbers slipping
/// back and forth after every scroll (user, 16.12.2026).
const HOLD_PX: f64 = 3.0;

fn wanted() -> bool {
    with(|c| c.st.set_bool("shopNums"))
}

fn file() -> PathBuf {
    data().join("shop-numbers.json")
}

/// The sets just written to the account: their numbers are the ones shown.
pub(crate) fn remember(n: Sets) {
    let _ = store::write_atomic(&file(), json!(n).to_string().as_bytes());
    *NUMBERS.lock().unwrap() = Some(std::sync::Arc::new(n));
}

/// The numbers of the sets written last, from the file after a new start (tried again only every few
/// seconds while there is none: the loop asks 20 times a second).
fn numbers() -> Option<std::sync::Arc<Sets>> {
    let mut g = NUMBERS.lock().unwrap();
    if g.is_none() {
        let now = now_ms();
        if now - NUMBERS_TRIED.load(SeqCst) < NUMBERS_RETRY {
            return None;
        }
        NUMBERS_TRIED.store(now, SeqCst);
        *g = std::fs::read_to_string(file())
            .ok()
            .and_then(|t| serde_json::from_str::<Sets>(&t).ok())
            .map(std::sync::Arc::new);
    }
    g.clone().filter(|s| !s.is_empty())
}

/// The keys bound to open the shop in League's input.ini ("evtOpenShop=[p],[F4]"; P when not set):
/// Windows key codes of letters, digits and F1–F12, a byte each, up to four. 0 when a binding is
/// anything else (with Shift, a mouse button) – then the whole game is looked at by the clock.
pub fn shop_keys(ini: &str) -> u32 {
    let Some(v) = ini
        .lines()
        .find_map(|l| l.trim().strip_prefix("evtOpenShop="))
    else {
        return u32::from(b'P');
    };
    let mut keys = [0u8; 4];
    let bindings: Vec<&str> = v
        .split(',')
        .map(str::trim)
        .filter(|b| !b.is_empty())
        .collect();
    if bindings.is_empty() || bindings.len() > keys.len() {
        return 0;
    }
    for (i, b) in bindings.iter().enumerate() {
        let Some(k) = b.strip_prefix('[').and_then(|b| b.strip_suffix(']')) else {
            return 0;
        };
        let up = k.to_ascii_uppercase();
        keys[i] = match up.as_bytes() {
            [c] if c.is_ascii_alphanumeric() => *c,
            [b'F', ..] => match up[1..].parse::<u8>() {
                Ok(n @ 1..=12) => 0x6F + n,
                _ => return 0,
            },
            _ => return 0,
        };
    }
    u32::from_le_bytes(keys)
}

/// League's shop keys handed to the input watch (overlay.rs), read again once a minute.
fn load_shop_keys() {
    static AT: AtomicI64 = AtomicI64::new(i64::MIN / 2);
    let now = now_ms();
    if now - AT.load(SeqCst) < 60_000 {
        return;
    }
    AT.store(now, SeqCst);
    let keys = std::fs::read_to_string(
        std::path::Path::new(&riot::league_dir())
            .join("Config")
            .join("input.ini"),
    )
    .map(|t| shop_keys(&t))
    .unwrap_or(0);
    overlay::SHOP_KEYS.store(keys, SeqCst);
}

/// A click where League's ways into the shop are – the gold and the shop button, at the bottom in
/// the HUD's middle at any HUD size; a click elsewhere (a move, an attack) opens nothing.
pub fn on_hud(game: (i32, i32, i32, i32), c: (i32, i32)) -> bool {
    let (x, y, w, h) = game;
    let (dx, h) = (f64::from(c.0 - (x + w / 2)).abs(), f64::from(h));
    dx <= 0.6 * h && f64::from(c.1) >= f64::from(y) + 0.8 * h && c.1 < y + game.3
}

/// A shop key pressed or the HUD clicked since `seen` – or the shop's keys unknown.
fn shop_asked(game: (i32, i32, i32, i32), seen: &mut (u64, u64)) -> bool {
    load_shop_keys();
    let (click, key) = overlay::shop_input_since(seen);
    key || click.is_some_and(|c| on_hud(game, c))
}

/// A shop key or Esc pressed since the last look (`input`, `esc`: the counts then) – only when
/// League's shop keys are known (else every look counts as one).
fn closing(input: &mut (u64, u64), esc: &mut u64) -> bool {
    let key = overlay::shop_input_since(input).1 && overlay::SHOP_KEYS.load(SeqCst) != 0;
    overlay::esc_since(esc) || key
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

    /// The shop with "Item Sets" open, looked for in the whole picture (the loop uses `find_tab`).
    #[cfg(test)]
    pub fn find(&self) -> Option<Shop> {
        self.find_by(Self::check)
    }

    /// The shop open on any of its tabs, looked for in the whole picture.
    pub fn find_any(&self) -> Option<Shop> {
        self.find_by(Self::any_tab)
    }

    /// The shop open on any tab, and whether it is "Item Sets" – one look through the picture. A shop
    /// first opened on another tab is known by its place then, so the switch to "Item Sets" is seen
    /// by the quick glance at its tabs: it waited for the next look through the whole game before,
    /// up to 10 s (user 2026-12-18: "sometimes 5–10 seconds").
    pub fn find_tab(&self) -> Option<(Shop, bool)> {
        self.find_by(|c, l, top, u| {
            c.check(l, top, u)
                .map(|s| (s, true))
                .or_else(|| c.any_tab(l, top, u).map(|s| (s, false)))
        })
    }

    /// Is the left line at `l` (its run from `top`) a shop open on any tab?
    fn any_tab(&self, l: f64, top: f64, u: f64) -> Option<Shop> {
        let half = 75.0 * u;
        TABS.iter()
            .filter_map(|t| {
                self.underline(
                    l + t * u - half,
                    l + t * u + half,
                    top - 120.0 * u,
                    top + 140.0 * u,
                )
            })
            .filter(|x| x.1 as f64 >= 18.0 * u)
            .max_by_key(|x| x.1)
            .map(|(y, _)| Shop { l, y0: y, u })
    }

    /// The panel's two golden lines 962 u apart, with a tab open as `tab` says.
    fn find_by<T>(&self, tab: impl Fn(&Self, f64, f64, f64) -> Option<T>) -> Option<T> {
        let k = self.h as f64 / 1440.0;
        let lines = self.lines((150.0 * k) as usize);
        let mut best: Option<(T, usize)> = None;
        for (i, a) in lines.iter().enumerate() {
            for b in &lines[i + 1..] {
                let u = (b.0 - a.0) as f64 / PANEL;
                if u < 0.9 * k || u > 2.2 * k || a.2 < (150.0 * u) as usize {
                    continue;
                }
                if (a.1 as f64 - b.1 as f64).abs() > 90.0 * u {
                    continue;
                }
                if let Some(s) = tab(self, a.0 as f64, a.1 as f64, u) {
                    let n = a.2 + b.2;
                    if best.as_ref().is_none_or(|x| n > x.1) {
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
        let (y, _) = self.tab_line(l, u, y0, y1)?;
        Some(Shop { l, y0: y, u })
    }

    /// The underline under "Item Sets" in a band of rows, glowing more than under the other tabs.
    fn tab_line(&self, l: f64, u: f64, y0: f64, y1: f64) -> Option<(f64, usize)> {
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
        Some((y, n))
    }

    /// The shop still open on any tab right where it was (an underline within 3 u).
    pub fn open_any(&self, s: &Shop) -> bool {
        let half = 75.0 * s.u;
        TABS.iter().any(|t| {
            self.underline(
                s.l + t * s.u - half,
                s.l + t * s.u + half,
                s.y0 - 8.0 * s.u,
                s.y0 + 8.0 * s.u,
            )
            .is_some_and(|(y, n)| n as f64 >= 18.0 * s.u && (y - s.y0).abs() < 3.0 * s.u)
        })
    }

    /// The shop still open on "Item Sets" right where it was (its underline within 3 u).
    pub fn still_open(&self, s: &Shop) -> bool {
        self.tab_line(s.l, s.u, s.y0 - 8.0 * s.u, s.y0 + 8.0 * s.u)
            .is_some_and(|(y, _)| (y - s.y0).abs() < 3.0 * s.u)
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

    /// The rows of icons wholly in the list, top to bottom (a cut of the first column only: each with
    /// one icon).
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

/// The set shown and how far its list is scrolled (game pixels), held between reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lock {
    /// which of the sets (`Sets`)
    pub set: usize,
    pub scroll: f64,
    /// whole reads in a row that found no row in its place
    pub misses: u8,
}

/// The scroll at which a row's top stands where block `k`'s does.
fn scroll_for(top: f64, k: usize, s: &Shop) -> f64 {
    (FIRST_Y + k as f64 * ROW) * s.u - (top - s.y0)
}

/// How far the list can scroll with this many blocks (game pixels).
fn most(blocks: usize, s: &Shop) -> f64 {
    (blocks as f64 * ROW - SCROLL_LESS).max(0.0) * s.u
}

/// The rows against a set scrolled by `scroll`: how many fit their block, how many clearly don't (a
/// row off the blocks' places – a tooltip's – counts as neither), and the scroll the fitting ones say.
fn score(rows: &[Row], scroll: f64, s: &Shop, counts: &[usize]) -> (usize, usize, Option<f64>) {
    let (mut fit, mut not, mut sum) = (0, 0, 0.0);
    for r in rows {
        let d = ((r.top - s.y0 + scroll) / s.u - FIRST_Y) / ROW;
        let k = d.round();
        if ((d - k) * ROW).abs() > 6.0 {
            continue;
        }
        match (k >= 0.0).then(|| counts.get(k as usize)).flatten() {
            Some(&c) if c.min(MAX_ICONS) == r.icons => {
                fit += 1;
                sum += scroll_for(r.top, k as usize, s);
            }
            _ => not += 1,
        }
    }
    (fit, not, (fit > 0).then(|| sum / fit as f64))
}

/// A whole read taken in: which set and scroll (`place` on every set) when none is held yet or when
/// another one fits clearly better; the held one kept through rows hidden or changed by the mouse,
/// let go only after `MISSES` reads that find nothing in its place. `sets`: each set's icons per block.
pub fn settle(
    lock: Option<Lock>,
    rows: &[Row],
    thumb: Option<f64>,
    s: &Shop,
    sets: &[Vec<usize>],
) -> Option<Lock> {
    // (the rows' tops are a pixel or so off: never past the list's ends)
    settle_rows(lock, rows, thumb, s, sets).map(|mut l| {
        l.scroll = l.scroll.clamp(0.0, most(sets[l.set].len(), s));
        l
    })
}

fn settle_rows(
    lock: Option<Lock>,
    rows: &[Row],
    thumb: Option<f64>,
    s: &Shop,
    sets: &[Vec<usize>],
) -> Option<Lock> {
    // the best answer of each set, from the rows alone
    let mut cands: Vec<(usize, usize, f64)> = vec![];
    for (i, counts) in sets.iter().enumerate() {
        let Some(b) = place(rows, thumb, s, counts) else {
            continue;
        };
        let fit: Vec<(usize, usize)> = b
            .iter()
            .enumerate()
            .filter_map(|(j, k)| k.map(|k| (j, k)))
            .collect();
        if let Some(&(j, k)) = fit.first() {
            cands.push((i, fit.len(), scroll_for(rows[j].top, k, s)));
        }
    }
    let top = cands.iter().map(|c| c.1).max().unwrap_or(0);
    let best: Vec<&(usize, usize, f64)> = cands.iter().filter(|c| c.1 == top).collect();
    // two sets fit the same rows as well: which one it is stays open (unless one is held)
    let clear = (best.len() == 1).then(|| *best[0]);
    let Some(mut l) = lock.filter(|l| l.set < sets.len()) else {
        return clear.map(|(set, _, scroll)| Lock {
            set,
            scroll,
            misses: 0,
        });
    };
    let (fit, not, said) = score(rows, l.scroll, s, &sets[l.set]);
    // another place fits clearly more rows (out of step: the held set's, also when another set fits
    // as well), or another set does (chosen in the shop)
    let other = best.iter().find(|c| c.0 == l.set).map(|c| **c).or(clear);
    if let Some((set, _, scroll)) = other.filter(|c| c.1 >= 2 && c.1 > fit) {
        return Some(Lock {
            set,
            scroll,
            misses: 0,
        });
    }
    if let Some(sc) = said {
        if (sc - l.scroll).abs() >= HOLD_PX {
            l.scroll = sc;
        }
        l.misses = 0;
    } else if not >= 2 {
        l.misses += 1;
        if l.misses >= MISSES {
            return None;
        }
    }
    Some(l)
}

/// The list moving after the wheel: from where it was to where it goes, since when.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Glide {
    from: f64,
    to: f64,
    at: i64,
}

impl Glide {
    /// Where the list is now (u × pixels, like the scroll).
    fn now(&self, now: i64) -> f64 {
        self.to - (self.to - self.from) * (-((now - self.at) as f64) / GLIDE_MS).exp()
    }
}

/// `notches` more (up positive) while `g` runs (or the list stands at `scroll`), one notch scrolling
/// `notch` pixels, at most `most`: down a glide from where the list is now, up a jump; each notch
/// goes on from where the last one goes, as League's do.
fn turn(g: Option<Glide>, scroll: f64, notches: f64, notch: f64, most: f64, now: i64) -> Glide {
    let goes = g.map_or(scroll, |g| g.to) - notches * notch;
    let to = goes.clamp(0.0, most.max(0.0));
    Glide {
        from: if notches > 0.0 {
            to
        } else {
            g.map_or(scroll, |g| g.now(now))
        },
        to,
        at: now,
    }
}

/// The scroll from a quick look (the icons' first column, the scrollbar): the thumb says roughly
/// where, the rows' tops exactly; without the thumb (covered) the last scroll is the guess. Clamped to
/// what the list can scroll.
pub fn follow(was: f64, tops: &[f64], thumb: Option<f64>, s: &Shop, blocks: usize) -> f64 {
    let most = most(blocks, s);
    if most <= 0.0 {
        return 0.0;
    }
    let row = ROW * s.u;
    let near = |est: f64| -> Vec<f64> {
        tops.iter()
            .map(|&t| {
                let base = scroll_for(t, 0, s);
                let k = ((est - base) / row).round().clamp(0.0, (blocks - 1) as f64);
                base + k * row
            })
            .filter(|c| (c - est).abs() < row / 2.0)
            .collect()
    };
    let est = thumb.map_or(was, |f| f * most);
    let mut c = near(est);
    if c.is_empty() {
        c = near(was);
    }
    // the value most rows agree on
    let agree = |x: f64| c.iter().filter(|y| (*y - x).abs() < 3.0 * s.u).count();
    let out = match c.iter().copied().max_by_key(|&x| agree(x)) {
        Some(x) => {
            let same: Vec<f64> = c
                .iter()
                .copied()
                .filter(|y| (y - x).abs() < 3.0 * s.u)
                .collect();
            same.iter().sum::<f64>() / same.len() as f64
        }
        None if thumb.is_some() => est,
        None => was,
    };
    out.clamp(0.0, most)
}

/// The window over the list's visible part: (x, y, w, h) in the game's pixels – the icons' columns
/// and the room left of the scrollbar (the legend).
fn area(s: &Shop) -> (f64, f64, f64, f64) {
    let u = s.u;
    (
        s.l + (FIRST_X - 10.0) * u,
        s.y0 + LIST_TOP * u,
        (THUMB_X - 8.0 - FIRST_X + 10.0) * u,
        (LIST_BOTTOM - LIST_TOP) * u,
    )
}

/// What the page holds: every item of the set – its icon's middle, its top with the list at the top
/// and its size, in shares of the window (x of its width, y and s of its height) –, its block, games and
/// win rate.
fn labels(nums: &Nums, s: &Shop, area: (f64, f64, f64, f64)) -> Vec<Value> {
    let mut out = vec![];
    for (k, row) in nums.iter().enumerate() {
        let top = s.y0 + (FIRST_Y + k as f64 * ROW) * s.u;
        for (i, &(_, n, w)) in row.iter().take(MAX_ICONS).enumerate() {
            if n == 0 {
                continue;
            }
            let x = s.l + (FIRST_X + i as f64 * STEP_X + ICON / 2.0) * s.u;
            out.push(json!({
                "x": (x - area.0) / area.2,
                "y": (top - area.1) / area.3,
                "s": ICON * s.u / area.3,
                "row": k,
                "n": n,
                "wr": (f64::from(w) * 1000.0 / f64::from(n)).round() / 10.0,
            }));
        }
    }
    out
}

/// A rectangle of the game (client pixels), cut to it, off the screen: the pixels, where it starts
/// and its size.
fn grab(
    game: (i32, i32, i32, i32),
    x: f64,
    y: f64,
    w: f64,
    h: f64,
) -> Option<(Vec<u8>, i32, i32, i32, i32)> {
    let (gx, gy, gw, gh) = game;
    let (x0, y0) = (x.round().max(0.0) as i32, y.round().max(0.0) as i32);
    let (x1, y1) = (
        ((x + w).round() as i32).min(gw),
        ((y + h).round() as i32).min(gh),
    );
    let (w, h) = (x1 - x0, y1 - y0);
    if w <= 0 || h <= 0 {
        return None;
    }
    let px = crate::screen::grab_rect(gx + x0, gy + y0, w, h)?;
    Some((px, x0, y0, w, h))
}

/// The shop in a cut starting at (x, y).
fn moved(s: &Shop, x: i32, y: i32) -> Shop {
    Shop {
        l: s.l - f64::from(x),
        y0: s.y0 - f64::from(y),
        u: s.u,
    }
}

/// Still open on "Item Sets" where it was: a glance at the tabs' underline only.
fn open_at(game: (i32, i32, i32, i32), s: Shop) -> bool {
    tabs_at(game, s, |c, s| c.still_open(s))
}

/// The tabs' underline where the shop was, looked at by `open`.
fn tabs_at(game: (i32, i32, i32, i32), s: Shop, open: impl Fn(&Cut, &Shop) -> bool) -> bool {
    let u = s.u;
    let Some((px, x, y, w, h)) = grab(
        game,
        s.l + (TABS[0] - 80.0) * u,
        s.y0 - 10.0 * u,
        (TABS[2] - TABS[0] + 160.0) * u,
        20.0 * u,
    ) else {
        return false;
    };
    let cut = Cut {
        px: &px,
        w: w as usize,
        h: h as usize,
    };
    open(&cut, &moved(&s, x, y))
}

/// The whole game looked through for the shop: where it is, and whether "Item Sets" is open.
fn search(game: (i32, i32, i32, i32)) -> Option<(Shop, bool)> {
    let (gx, gy, gw, gh) = game;
    let px = crate::screen::grab_rect(gx, gy, gw, gh)?;
    let cut = Cut {
        px: &px,
        w: gw as usize,
        h: gh as usize,
    };
    cut.find_tab()
}

/// A whole read of the list where the shop is: its rows (game pixels) and the scrollbar. None: not
/// open on "Item Sets" there.
fn read_full(game: (i32, i32, i32, i32), s: Shop) -> Option<(Vec<Row>, Option<f64>)> {
    let u = s.u;
    let (px, x, y, w, h) = grab(
        game,
        s.l - 10.0 * u,
        s.y0 - 20.0 * u,
        PANEL * 0.62 * u,
        (LIST_BOTTOM + 30.0) * u,
    )?;
    let cut = Cut {
        px: &px,
        w: w as usize,
        h: h as usize,
    };
    let local = moved(&s, x, y);
    if !cut.still_open(&local) {
        return None;
    }
    let rows = cut
        .rows(&local)
        .into_iter()
        .map(|r| Row {
            top: r.top + f64::from(y),
            icons: r.icons,
        })
        .collect();
    Some((rows, cut.thumb(&local)))
}

/// A quick look while the list is followed: the icons' first column and the scrollbar only – the
/// rows' tops (game pixels) and the thumb.
fn glance(game: (i32, i32, i32, i32), s: Shop) -> (Vec<f64>, Option<f64>) {
    let u = s.u;
    let tops = grab(
        game,
        s.l + (FIRST_X + 2.0) * u,
        s.y0 + (LIST_TOP - 2.0) * u,
        34.0 * u,
        (LIST_BOTTOM - LIST_TOP + 6.0) * u,
    )
    .map(|(px, x, y, w, h)| {
        let cut = Cut {
            px: &px,
            w: w as usize,
            h: h as usize,
        };
        cut.rows(&moved(&s, x, y))
            .into_iter()
            .map(|r| r.top + f64::from(y))
            .collect()
    })
    .unwrap_or_default();
    let thumb = grab(
        game,
        s.l + THUMB_X * u - 8.0,
        s.y0 + (THUMB_TOP - 12.0) * u,
        16.0,
        (THUMB_BOTTOM - THUMB_TOP + 60.0) * u,
    )
    .and_then(|(px, x, y, w, h)| {
        let cut = Cut {
            px: &px,
            w: w as usize,
            h: h as usize,
        };
        cut.thumb(&moved(&s, x, y))
    });
    (tops, thumb)
}

/// The shop dragged by its top (the tabs' row and the frame over it): the numbers go with the mouse
/// once the tabs' row is seen to move with it, as the scoreboard's strip does (overlay.rs
/// `board_moved`, user 2026-12-16) – not only after it was found again where it was let go.
struct ShopDrag {
    /// the mouse at the press
    at: (i32, i32),
    /// the tabs' row then, and where on the screen (x, y, w, h)
    band: Vec<u8>,
    rect: (i32, i32, i32, i32),
    /// the mouse's last moves from the press
    moves: std::collections::VecDeque<(i32, i32)>,
    follows: Option<bool>,
    checked: i64,
    delta: (i32, i32),
}

/// A press on the shop's top (between the frame's top and the tabs' underline): its tabs' row now.
fn start_drag(game: (i32, i32, i32, i32), s: Shop) -> Option<ShopDrag> {
    let at = overlay::cursor()?;
    let (x, y) = (f64::from(at.0 - game.0), f64::from(at.1 - game.1));
    let u = s.u;
    if x < s.l || x > s.l + PANEL * u || y < s.y0 - 50.0 * u || y > s.y0 + 4.0 * u {
        return None;
    }
    let rect = (
        game.0 + (s.l + 40.0 * u).round() as i32,
        game.1 + (s.y0 - 30.0 * u).round() as i32,
        (500.0 * u).round() as i32,
        (24.0 * u).round() as i32,
    );
    let band = crate::screen::grab_rect(rect.0, rect.1, rect.2, rect.3)?;
    Some(ShopDrag {
        at,
        band,
        rect,
        moves: [(0, 0)].into(),
        follows: None,
        checked: 0,
        delta: (0, 0),
    })
}

/// The mouse's move since the press, and whether the shop goes with it (looked at every 25 ms
/// until that is clear).
fn follow_drag(d: &mut ShopDrag, now: i64) {
    let Some(c) = overlay::cursor() else {
        return;
    };
    let delta = (c.0 - d.at.0, c.1 - d.at.1);
    if d.moves.back() != Some(&delta) {
        d.moves.push_back(delta);
        if d.moves.len() > 16 {
            d.moves.pop_front();
        }
    }
    d.delta = delta;
    let far = delta.0.abs().max(delta.1.abs()) >= 10;
    if d.follows.is_none() && far && now - d.checked >= 25 {
        d.checked = now;
        let pad = d
            .moves
            .iter()
            .map(|m| m.0.abs().max(m.1.abs()))
            .max()
            .unwrap_or(0)
            .min(600)
            + 2;
        let (x, y, w, h) = d.rect;
        if let Some(px) = crate::screen::grab_rect(x - pad, y - pad, w + 2 * pad, h + 2 * pad) {
            let moves: Vec<(i32, i32)> = d.moves.iter().copied().collect();
            d.follows = overlay::board_moved(&d.band, w, h, &px, pad, &moves);
        }
    }
}

/// The item's own window, shown while the mouse rests on an item (its stats and effects): League's
/// near black, BGR (15, 11, 7) – the list under it is (29, 19, 0). Measured on a recording, 16.12.2026.
fn tip_px(p: &[u8]) -> bool {
    p[0].abs_diff(15) <= 4 && p[1].abs_diff(11) <= 4 && p[2].abs_diff(7) <= 4
}

/// The longest stretch of trues, gaps of up to `gap` falses bridged: its first and last index.
fn longest(on: &[bool], gap: usize) -> Option<(usize, usize)> {
    let (mut best, mut cur) = (None::<(usize, usize)>, None::<(usize, usize)>);
    for (i, _) in on.iter().enumerate().filter(|(_, o)| **o) {
        let c = match cur {
            Some((a, b)) if i - b <= gap + 1 => (a, i),
            _ => (i, i),
        };
        cur = Some(c);
        if best.is_none_or(|(a, b)| c.1 - c.0 > b - a) {
            best = Some(c);
        }
    }
    best
}

/// Where the item's window lies in a picture of the list (BGRA, `w` × `h`; x0, y0, x1, y1 with a
/// margin): rows with 60 u of its colour or more, at least 40 u of them together, and the columns
/// that have it in a third of those rows or more. Lines of it between the list's rows are no window.
pub fn tip_box(px: &[u8], w: usize, h: usize, u: f64) -> Option<(f64, f64, f64, f64)> {
    let at = |x: usize, y: usize| {
        px.get((y * w + x) * 4..(y * w + x) * 4 + 3)
            .is_some_and(tip_px)
    };
    let ys: Vec<usize> = (0..h).step_by(2).collect();
    let xs: Vec<usize> = (0..w).step_by(2).collect();
    let gap = (4.0 * u).round() as usize;
    let rows: Vec<bool> = ys
        .iter()
        .map(|&y| xs.iter().filter(|&&x| at(x, y)).count() as f64 >= 30.0 * u)
        .collect();
    let (r0, r1) = longest(&rows, gap)?;
    if ((ys[r1] - ys[r0]) as f64) < 40.0 * u {
        return None;
    }
    let tall: Vec<usize> = (r0..=r1).filter(|&i| rows[i]).map(|i| ys[i]).collect();
    let cols: Vec<bool> = xs
        .iter()
        .map(|&x| tall.iter().filter(|&&y| at(x, y)).count() * 10 >= tall.len() * 3)
        .collect();
    let (c0, c1) = longest(&cols, gap)?;
    if ((xs[c1] - xs[c0]) as f64) < 60.0 * u {
        return None;
    }
    let pad = 4.0 * u;
    Some((
        xs[c0] as f64 - pad,
        ys[r0] as f64 - pad,
        xs[c1] as f64 + 2.0 + pad,
        ys[r1] as f64 + 2.0 + pad,
    ))
}

/// The item's window over the numbers' area `a` (game pixels): where, in shares of the area.
fn tip_in(game: (i32, i32, i32, i32), s: Shop, a: (f64, f64, f64, f64)) -> Option<[f64; 4]> {
    let (px, x, y, w, h) = grab(game, a.0, a.1, a.2, a.3)?;
    let (x0, y0, x1, y1) = tip_box(&px, w as usize, h as usize, s.u)?;
    let (ox, oy) = (f64::from(x) - a.0, f64::from(y) - a.1);
    Some([
        ((x0 + ox) / a.2).clamp(0.0, 1.0),
        ((y0 + oy) / a.3).clamp(0.0, 1.0),
        ((x1 + ox) / a.2).clamp(0.0, 1.0),
        ((y1 + oy) / a.3).clamp(0.0, 1.0),
    ])
}

/// Is the shop open (any tab)? A look at the whole game – for the skill hint, which stays away
/// while it is (it lay over the shop and flickered with its numbers, user 2026-12-16).
/// Where it was last seen it is a glance at its tabs; the whole game is looked through at most every
/// 2 s (it was every 0.5 s while a hint was due – a grab of the whole game each time, review
/// 16.12.2026).
pub(crate) fn shop_open_now() -> bool {
    let Some(game) = overlay::game_rect() else {
        return false;
    };
    let last = *LAST_SHOP.lock().unwrap();
    if last.is_some_and(|s| tabs_at(game, s, |c, s| c.open_any(s))) {
        return true;
    }
    // the whole game: only after a shop key or a click on the HUD (or now and then without)
    static SEEN: Mutex<(u64, u64)> = Mutex::new((0, 0));
    let asked = shop_asked(game, &mut SEEN.lock().unwrap());
    let now = now_ms();
    let since = now - LAST_FULL.load(SeqCst);
    if since < FULL_EVERY || (!asked && since < IDLE_MS) {
        return false;
    }
    LAST_FULL.store(now, SeqCst);
    let (gx, gy, gw, gh) = game;
    let found = crate::screen::grab_rect(gx, gy, gw, gh).and_then(|px| {
        Cut {
            px: &px,
            w: gw as usize,
            h: gh as usize,
        }
        .find_any()
    });
    if found.is_some() {
        *LAST_SHOP.lock().unwrap() = found;
    }
    found.is_some()
}

/// The set's title as the shop shows it (None: no picture, or no reader for it).
fn read_title(game: (i32, i32, i32, i32), s: Shop) -> Option<String> {
    let u = s.u;
    let (px, _, _, w, h) = grab(
        game,
        s.l + TITLE_X.0 * u,
        s.y0 + TITLE_Y.0 * u,
        (TITLE_X.1 - TITLE_X.0) * u,
        (TITLE_Y.1 - TITLE_Y.0) * u,
    )?;
    // small letters read better bigger
    let k = if u < 1.4 { 2 } else { 1 };
    let words = crate::screen::read_words_scaled(px, w, h, k)?;
    Some(
        words
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" "),
    )
}

fn plain(s: &str) -> Vec<char> {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn edits(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut last = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let next = (row[j + 1] + 1)
                .min(row[j] + 1)
                .min(last + usize::from(ca != cb));
            last = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()]
}

/// Which of the sets the title read off the shop names (None: none of them): the read starts with the
/// title, a letter wrong in ten allowed (the reader) and a few more after it (the list's arrow); of
/// two that fit, the longer ("Rift Switch: Ahri" and "Rift Switch: Ahri vs Zed").
pub fn titled(read: &str, titles: &[String]) -> Option<usize> {
    let r = plain(read);
    titles
        .iter()
        .enumerate()
        .filter_map(|(i, t)| {
            let t = plain(t);
            if t.is_empty() {
                return None;
            }
            let ok = (t.len().saturating_sub(1)..=t.len() + 3)
                .filter(|k| *k <= r.len())
                .map(|k| edits(&r[..k], &t))
                .min()?;
            (ok <= (t.len() / 10).max(1)).then_some((i, t.len()))
        })
        .max_by_key(|x| x.1)
        .map(|x| x.0)
}

/// The wheel's turns over the list not yet followed (120 a notch, up positive), from the hook.
static WHEEL_SUM: AtomicI64 = AtomicI64::new(0);
/// When the last of them came (ms since 1970): the glide starts then, as League's does – not when the
/// loop or the page hears of it (that came 20–40 ms late, just when League's list moves fastest).
static WHEEL_T: AtomicI64 = AtomicI64::new(0);
/// The list's place on the screen (left, top, right, bottom) while the numbers show: a turn elsewhere
/// doesn't scroll it.
static OVER: Mutex<Option<(i32, i32, i32, i32)>> = Mutex::new(None);
/// Wakes the loop at a turn.
static WHEEL_KICK: tokio::sync::Notify = tokio::sync::Notify::const_new();

/// The low-level mouse hook: counts the wheel's turns over the list. Every input goes on unchanged and
/// at once.
unsafe extern "system" fn mouse_proc(
    code: i32,
    w: windows::Win32::Foundation::WPARAM,
    l: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::UI::WindowsAndMessaging::{CallNextHookEx, MSLLHOOKSTRUCT, WM_MOUSEWHEEL};
    if code >= 0 && w.0 as u32 == WM_MOUSEWHEEL && l.0 != 0 {
        // SAFETY: for WM_MOUSEWHEEL a low-level hook's lParam points at an MSLLHOOKSTRUCT
        let m = unsafe { &*(l.0 as *const MSLLHOOKSTRUCT) };
        let over = OVER.lock().map(|o| *o).unwrap_or(None);
        if over.is_some_and(|(a, b, c, d)| m.pt.x >= a && m.pt.x < c && m.pt.y >= b && m.pt.y < d) {
            WHEEL_SUM.fetch_add(i64::from((m.mouseData >> 16) as u16 as i16), SeqCst);
            WHEEL_T.store(now_ms(), SeqCst);
            WHEEL_KICK.notify_one();
        }
    }
    // SAFETY: passing the call on, as the hook chain requires
    unsafe { CallNextHookEx(None, code, w, l) }
}

/// The hook's own thread while the numbers show (it waits for messages; ends on WM_QUIT). Sends its
/// thread id once the hook is set (0 when it can't be – then only the left button and the reads
/// follow the list).
fn hook_thread(id: std::sync::mpsc::Sender<u32>) {
    use windows::Win32::System::Threading::{
        GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetMessageW, SetWindowsHookExW, UnhookWindowsHookEx, MSG, WH_MOUSE_LL,
    };
    // SAFETY: the hook procedure lives as long as the program; the message loop is this thread's
    unsafe {
        let Ok(h) = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), None, 0) else {
            log_error("shopnums", "the mouse hook could not be set");
            let _ = id.send(0);
            return;
        };
        // every mouse move waits for this thread: it goes before the game's when all cores are busy
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let _ = id.send(GetCurrentThreadId());
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
        let _ = UnhookWindowsHookEx(h);
    }
}

/// Starts the hook's thread and waits for it (blocking: run off the async threads). Set late, after
/// the wait: ended as soon as it is there, so no hook is ever left running unknown.
fn start_hook() -> u32 {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || hook_thread(tx));
    match rx.recv_timeout(std::time::Duration::from_secs(2)) {
        Ok(id) => id,
        Err(_) => {
            std::thread::spawn(move || {
                if let Ok(id) = rx.recv() {
                    overlay::end_hook(id);
                }
            });
            0
        }
    }
}

/// Runs a look off the async threads, with the stopwatch.
async fn blocking<T: Send + 'static>(
    job: &'static str,
    f: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    tauri::async_runtime::spawn_blocking(move || crate::perf::timed(job, f))
        .await
        .ok()
}

async fn run() {
    let mut win: Option<WebviewWindow> = None;
    let mut tries = overlay::Tries::new();
    // where the shop was last seen, whether it is open there now, the set and scroll held
    let (mut known, mut open, mut lock) = (None::<Shop>, false, None::<Lock>);
    // what the page has: the window's place, the set, the scroll (shares of its height)
    let (mut shown, mut sent) = (None::<((i32, i32, i32, i32), usize)>, f64::NAN);
    let since = now_ms();
    let (mut checked, mut searched, mut lost, mut verified, mut on_top) =
        (0i64, 0i64, 0i64, 0i64, 0i64);
    // the mouse hook's thread while the numbers show (0: none)
    let mut hook = 0u32;
    // shop keys and clicks seen so far (the shop opens only after one)
    let mut input = (0u64, 0u64);
    load_shop_keys();
    overlay::shop_input_since(&mut input);
    // presses of Esc so far (it closes the shop)
    let mut esc = 0u64;
    overlay::esc_since(&mut esc);
    // the list gliding after the wheel
    let mut glide = None::<Glide>;
    // the set whose title was read last, when, and whether it is that set's
    let mut title: Option<(usize, i64, bool)> = None;
    // a press on the shop's top being watched, and the button at the last look
    let (mut drag, mut was_down) = (None::<ShopDrag>, false);
    // the press began on the list or its scrollbar (only then is it followed closely)
    let mut press_in = false;
    // the item's window over the numbers (shares of their area) and when it was looked for
    let (mut tip, mut tip_look) = (None::<[f64; 4]>, 0i64);
    let hide = |shown: &mut Option<_>, hook: &mut u32, win: &Option<WebviewWindow>| {
        *OVER.lock().unwrap() = None;
        if shown.take().is_some() {
            if let Some(w) = win {
                let _ = app().emit_to(LABEL, "shopnums", json!({ "show": false }));
                overlay::show_quietly(w, false);
            }
        }
        overlay::end_hook(std::mem::take(hook));
    };
    while game_on() && wanted() {
        // the scrollbar dragged: followed closely (the wheel wakes the loop itself) – a press anywhere
        // else (moving, the minimap) keeps the slow pace (review 16.12.2026)
        let fast = press_in && shown.is_some() && overlay::left_button_down();
        tokio::select! {
            _ = sleep(if fast { 8 } else { 50 }) => {}
            _ = WHEEL_KICK.notified() => {}
        }
        if !overlay::game_shown() {
            hide(&mut shown, &mut hook, &win);
            continue;
        }
        // no set of Rift Switch's written: nothing to show, nothing looked for
        let Some(sets) = numbers() else {
            continue;
        };
        if !overlay::game_uncovered() {
            continue;
        }
        let Some(game) = overlay::game_rect() else {
            continue;
        };
        let now = now_ms();
        // the shop dragged by its top: the numbers go with the mouse, at once
        let down = (shown.is_some() || drag.is_some()) && overlay::left_button_down();
        if down && !was_down && shown.is_some() {
            drag = known.and_then(|k| start_drag(game, k));
            let over = *OVER.lock().unwrap();
            press_in = overlay::cursor().is_some_and(|c| {
                over.is_some_and(|(a, b, r, d)| c.0 >= a && c.0 < r && c.1 >= b && c.1 < d)
            });
        }
        if !down {
            press_in = false;
        }
        was_down = down;
        let active = down && press_in;
        let mut drag_over = false;
        if let Some(d) = drag.as_mut() {
            if down {
                follow_drag(d, now);
                match d.follows {
                    Some(true) => {
                        if let (Some(w), Some((r, _))) = (win.as_ref(), shown) {
                            overlay::move_to(w, r.0 + d.delta.0, r.1 + d.delta.1);
                        }
                        // no wheel over the list meanwhile, no look at the shop where it was
                        *OVER.lock().unwrap() = None;
                        continue;
                    }
                    // not clear yet: nothing looked at where the shop was (it may be on its way – a
                    // look there hid the numbers before they could follow, user 2026-12-16)
                    None => continue,
                    Some(false) => drag_over = true,
                }
            } else {
                // let go: the shop looked for at once (where it went, else where the mouse took it)
                if d.follows == Some(true) || d.delta.0.abs().max(d.delta.1.abs()) >= 10 {
                    let moved = known.map(|k| Shop {
                        l: k.l + f64::from(d.delta.0),
                        y0: k.y0 + f64::from(d.delta.1),
                        u: k.u,
                    });
                    let found = blocking("shop numbers", move || search(game))
                        .await
                        .flatten()
                        .map(|f| f.0)
                        .filter(|f| moved.is_none_or(|m| (f.u - m.u).abs() < 0.01));
                    known = found.or(moved);
                    (checked, verified) = (0, 0);
                }
                drag_over = true;
            }
        }
        if drag_over {
            drag = None;
        }
        if !open {
            // closed (or never seen): a glance where it was, the whole game after a shop key or a
            // click on the HUD (a few times, as for a shop just gone), now and then without
            let keyed = overlay::SHOP_KEYS.load(SeqCst) != 0;
            if shop_asked(game, &mut input) && keyed {
                if now - lost >= LOST_FOR {
                    searched = now - LOST_EVERY + OPENING_MS;
                }
                lost = now;
            }
            if let Some(k) = known.filter(|_| now - checked >= CHECK_MS) {
                checked = now;
                open = blocking("shop check", move || open_at(game, k)).await == Some(true);
            }
            let every = if now - lost < LOST_FOR {
                LOST_EVERY
            } else if keyed {
                IDLE_MS
            } else if known.is_some() {
                MOVED_MS
            } else if now - since > 60_000 {
                SEARCH_SLOW_MS
            } else {
                SEARCH_MS
            };
            if !open && now - searched >= every {
                searched = now;
                if let Some((s, sets)) = blocking("shop numbers", move || search(game))
                    .await
                    .flatten()
                {
                    // moved or scaled: the scroll held is in the old pixels
                    if known.is_some_and(|k| (k.u - s.u).abs() > 0.01) {
                        lock = None;
                    }
                    known = Some(s);
                    *LAST_SHOP.lock().unwrap() = known;
                    // another tab: the glance at the tabs (above) sees "Item Sets" opened
                    open = sets;
                }
            }
            // the shop seen: the numbers' window made now, so it is ready when they are due (a new
            // WebView takes a moment – the first numbers of a game waited for it)
            if known.is_some() && win.is_none() && tries.next() {
                win = open_window();
            }
            if !open {
                continue;
            }
            verified = 0;
        } else if closing(&mut input, &mut esc) {
            // the shop key or Esc while it is open: it closes – the numbers go at once instead of
            // with the next look (user 2026-12-16: they came at once but went late). Looked at again
            // shortly after: when it didn't close (the key typed in the chat), they come back.
            open = false;
            lost = now;
            (checked, searched) = (now + CHECK_MS, now);
            title = None;
            hide(&mut shown, &mut hook, &win);
            continue;
        } else if now - checked >= CHECK_MS {
            checked = now;
            let Some(k) = known else {
                open = false;
                continue;
            };
            if blocking("shop check", move || open_at(game, k)).await != Some(true) {
                // closed, another tab, or gone from its place (resized, dragged): looked for at once
                open = false;
                lost = now;
                searched = 0;
                title = None;
                hide(&mut shown, &mut hook, &win);
                continue;
            }
        }
        let Some(s) = known else { continue };
        // the item's own window over the list (the mouse resting on an item): no numbers on it, and
        // the list not read meanwhile – its icons hidden, the reads lost the set and hid everything
        if shown.is_none() {
            tip = None;
        } else if now - tip_look >= TIP_MS {
            tip_look = now;
            let a = area(&s);
            let inside = overlay::cursor().is_some_and(|c| {
                let (x, y) = (f64::from(c.0 - game.0), f64::from(c.1 - game.1));
                x >= s.l
                    && x <= s.l + PANEL * s.u
                    && y >= s.y0
                    && y <= s.y0 + (LIST_BOTTOM + 40.0) * s.u
            });
            let seen = if inside {
                blocking("shop tip", move || tip_in(game, s, a))
                    .await
                    .flatten()
            } else {
                None
            };
            if seen != tip {
                tip = seen;
                let _ = app().emit_to(LABEL, "shoptip", json!({ "r": tip }));
            }
        }
        let tip_up = tip.is_some();
        let counts: Vec<Vec<usize>> = sets
            .iter()
            .map(|(_, n)| n.iter().map(Vec::len).collect())
            .collect();
        // the wheel over the list: the page moves as League's list does, at once
        let turned = WHEEL_SUM.swap(0, SeqCst) as f64 / 120.0;
        let mut glided = None;
        if let (true, Some(l)) = (turned != 0.0 && shown.is_some(), lock.as_mut()) {
            let most = most(counts.get(l.set).map_or(0, Vec::len), &s);
            let g = turn(
                glide,
                l.scroll,
                turned,
                NOTCH_PX,
                most,
                WHEEL_T.load(SeqCst).min(now),
            );
            l.scroll = g.to;
            glided = Some(g.from != g.to);
            glide = Some(g);
        }
        // its glide over: a whole read says where it stopped (and how far a notch goes)
        let glide_over = glide.is_some_and(|g| now - g.at >= GLIDE_DONE_MS);
        if glide_over {
            verified = 0;
        }
        if glide.is_some() && !glide_over && !active {
            // gliding: the page knows where to
        } else if (!active && !tip_up && now - verified >= VERIFY_MS)
            || (lock.is_none() && now - verified >= 300)
        {
            verified = now;
            if let Some((rows, thumb)) = blocking("shop numbers", move || read_full(game, s))
                .await
                .flatten()
            {
                lock = settle(lock, &rows, thumb, &s, &counts);
            }
            glide = None;
        } else if let (true, Some(l)) = (active && !tip_up, lock.as_mut()) {
            // the scrollbar dragged: what the screen shows, no glide any more
            glide = None;
            let n = counts.get(l.set).map_or(0, Vec::len);
            if let Some((tops, thumb)) = blocking("shop follow", move || glance(game, s)).await {
                l.scroll = follow(l.scroll, &tops, thumb, &s, n);
            }
        }
        let Some(l) = lock.filter(|l| l.set < sets.len()) else {
            glide = None;
            hide(&mut shown, &mut hook, &win);
            continue;
        };
        // only on one of Rift Switch's sets: its title in the shop (read again now and then – another
        // set picked from the list); no reader at all: by the rows of icons alone, as before
        if !tip_up && title.is_none_or(|(set, at, _)| set != l.set || now - at >= TITLE_MS) {
            let titles: Vec<String> = sets.iter().map(|(t, _)| t.clone()).collect();
            let read = blocking("shop title", move || read_title(game, s))
                .await
                .flatten();
            let fits = read.is_none_or(|r| titled(&r, &titles) == Some(l.set));
            title = Some((l.set, now, fits));
        }
        if title.is_some_and(|t| !t.2) {
            glide = None;
            hide(&mut shown, &mut hook, &win);
            continue;
        }
        if win.is_none() && tries.next() {
            win = open_window();
        }
        let Some(w) = win.as_ref().filter(|_| READY.load(SeqCst)) else {
            continue;
        };
        let a = area(&s);
        let rect = (
            game.0 + a.0.round() as i32,
            game.1 + a.1.round() as i32,
            a.2.round() as i32,
            a.3.round() as i32,
        );
        let y = l.scroll / a.3;
        if shown != Some((rect, l.set)) {
            if shown.is_none_or(|x| x.0 != rect) {
                let _ = w.set_position(tauri::PhysicalPosition::new(rect.0, rect.1));
                let _ = w.set_size(tauri::PhysicalSize::new(rect.2 as u32, rect.3 as u32));
            }
            let list = labels(&sets[l.set].1, &s, a);
            let lx = (8.0 * STEP_X + 4.0) * s.u / a.2;
            let lang = with(|c| c.st.lang());
            let _ = app().emit_to(
                LABEL,
                "shopnums",
                json!({ "show": true, "list": list, "y": y, "lx": lx, "lang": lang }),
            );
            if shown.is_none() {
                // kept out of screen captures, unless a recording was asked for (seen())
                crate::screen::show_in_capture(w, seen());
                overlay::show_quietly(w, true);
                overlay::keep_on_top(w);
                if hook == 0 {
                    hook = blocking("shop hook", start_hook).await.unwrap_or(0);
                }
            }
            shown = Some((rect, l.set));
            sent = y;
        } else if let Some(g) = glided {
            // a notch: where to, and how (down a glide with League's pace, up a jump)
            let ms = if g { GLIDE_MS } else { 0.0 };
            let at = glide.map_or(now, |g| g.at);
            let _ = app().emit_to(LABEL, "shopscroll", json!({ "y": y, "ms": ms, "t": at }));
            sent = y;
        } else if (y - sent).abs() * a.3 >= 0.5 {
            let _ = app().emit_to(LABEL, "shopscroll", json!({ "y": y, "ms": 0 }));
            sent = y;
        }
        // where the wheel scrolls the list: its rows and its scrollbar
        let over = (
            game.0 + s.l.round() as i32,
            rect.1,
            game.0 + (s.l + (THUMB_X + 20.0) * s.u).round() as i32,
            rect.1 + rect.3,
        );
        *OVER.lock().unwrap() = Some(over);
        if now - on_top >= 150 {
            on_top = now;
            overlay::keep_on_top(w);
        }
    }
    overlay::end_hook(hook);
    if let Some(w) = app().get_webview_window(LABEL) {
        let _ = w.close();
    }
    RUNNING.store(false, SeqCst);
}

fn open_window() -> Option<WebviewWindow> {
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

/// On the developer's PC with a file `shop-seen.on` in the data folder: the numbers stay on screen
/// recordings, to compare their glide with the list's frame by frame (user 2026-12-16: "pixel
/// perfect"). Looked at each time they appear, so it works however the app was started. (Moved up
/// off the icons' read edges they reached into the blocks' headings – looked wrong, user 16.12.)
/// Only for a recording: the app's own reads see the numbers then too, a few pixels off.
fn seen() -> bool {
    crate::dev_build() && crate::data().join("shop-seen.on").exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shop_keys_come_from_input_ini() {
        assert_eq!(
            shop_keys("[GameEvents]\nevtOpenShop=[p]\n"),
            u32::from(b'P')
        );
        assert_eq!(shop_keys("x=1"), u32::from(b'P'));
        assert_eq!(
            shop_keys("evtOpenShop=[p],[F4]"),
            u32::from_le_bytes([b'P', 0x73, 0, 0])
        );
        assert_eq!(shop_keys("evtOpenShop=[7]"), u32::from(b'7'));
        // with Shift, a mouse button, nothing: unknown – the clock decides again
        assert_eq!(shop_keys("evtOpenShop=[Shift][p]"), 0);
        assert_eq!(shop_keys("evtOpenShop=[Button 4]"), 0);
        assert_eq!(shop_keys("evtOpenShop="), 0);
    }

    #[test]
    fn only_a_click_on_the_hud_can_open_the_shop() {
        let game = (0, 0, 5120, 1440);
        // the gold, right of the items at the bottom middle
        assert!(on_hud(game, (2560 + 300, 1400)));
        // the middle of the map, the minimap's corner, above the HUD
        assert!(!on_hud(game, (2560, 700)));
        assert!(!on_hud(game, (4900, 1400)));
        assert!(!on_hud(game, (2560 + 300, 1100)));
    }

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
    fn the_set_and_its_scroll_are_held_through_the_mouse() {
        let s = shop();
        // the champion's set and the matchup's (fewer starting items)
        let sets = vec![vec![6, 8, 6, 8, 8, 8, 8, 8], vec![3, 8, 6, 8, 8, 8, 8, 8]];
        let top = [row(0.0, 6), row(1.0, 8), row(2.0, 6), row(3.0, 8)];
        let l = settle(None, &top, Some(0.0), &s, &sets).unwrap();
        assert_eq!((l.set, l.scroll), (0, 0.0));
        let l2 = settle(
            None,
            &[row(0.0, 3), row(1.0, 8), row(2.0, 6)],
            Some(0.0),
            &s,
            &sets,
        );
        assert_eq!(l2.map(|l| l.set), Some(1));
        // the rows of eight alone fit both sets: nothing new is settled …
        let eights: Vec<Row> = (4..8).map(|k| at(f64::from(k), 8, 354.0)).collect();
        assert_eq!(settle(None, &eights, Some(1.0), &s, &sets), None);
        // … but the held one stays, its scroll taken from them
        let held = settle(Some(l), &eights, Some(1.0), &s, &sets).unwrap();
        assert_eq!(held.set, 0);
        assert!((held.scroll - 354.0 * 2.0).abs() < 1e-6, "{held:?}");
        // a tooltip over the list: no row where one should be – held, no miss
        let tip = [Row {
            top: 50.0 + 200.0,
            icons: 2,
        }];
        assert_eq!(settle(Some(l), &tip, None, &s, &sets), Some(l));
        assert_eq!(settle(Some(l), &[], None, &s, &sets), Some(l));
        // a read a pixel or two off: the numbers stay where they are (no slipping back and forth)
        let near: Vec<Row> = (0..4)
            .map(|k| at(f64::from(k), [6, 8, 6, 8][k as usize], 0.8))
            .collect();
        assert_eq!(settle(Some(l), &near, Some(0.0), &s, &sets), Some(l));
        // one row changed under the mouse: held
        let hover = [row(0.0, 6), row(1.0, 3), row(2.0, 6)];
        assert_eq!(
            settle(Some(l), &hover, Some(0.0), &s, &sets).unwrap().set,
            0
        );
        // another set chosen (its rows fit nowhere in ours): gone after a few reads
        let other = [row(0.0, 2), row(1.0, 5), row(2.0, 1)];
        let mut x = Some(l);
        for _ in 0..MISSES {
            x = settle(x, &other, Some(0.0), &s, &sets);
        }
        assert_eq!(x, None);
        // the matchup's set chosen: taken at once
        let mu = [row(0.0, 3), row(1.0, 8), row(2.0, 6)];
        assert_eq!(settle(Some(l), &mu, Some(0.0), &s, &sets).unwrap().set, 1);
    }

    /// League's list after one notch down, from the recording of 16.12.2026 (5120×1440, 30 pictures
    /// a second): ms after the notch, pixels moved of 120.
    const LEAGUE_GLIDE: [(i64, f64); 8] = [
        (67, 42.0),
        (133, 53.0),
        (200, 72.0),
        (300, 91.0),
        (400, 104.0),
        (533, 112.0),
        (700, 117.0),
        (967, 120.0),
    ];

    #[test]
    fn a_notch_moves_the_page_as_league_moves_its_list() {
        // one notch down glides like League's own list (within a few pixels: the picture's
        // moment of the notch is known only to 1/30 s)
        let g = turn(None, 0.0, -1.0, 120.0, 369.0, 0);
        assert_eq!((g.from, g.to), (0.0, 120.0));
        for (ms, px) in LEAGUE_GLIDE {
            assert!(
                (g.now(ms) - px).abs() < 8.0,
                "{ms} ms: {} not {px}",
                g.now(ms)
            );
        }
        // a second notch on the way: on from where the first goes, from where the list is now
        let g2 = turn(Some(g), 0.0, -1.0, 120.0, 369.0, 200);
        assert_eq!(g2.to, 240.0);
        assert!((g2.from - g.now(200)).abs() < 1e-9);
        // the end of the list stops it (as League's: 369 px there)
        let g3 = turn(Some(g2), 0.0, -2.0, 120.0, 369.0, 300);
        assert_eq!(g3.to, 369.0);
        // up: a jump, at once
        let up = turn(None, 369.0, 1.0, 120.0, 369.0, 0);
        assert_eq!((up.from, up.to), (249.0, 249.0));
        assert_eq!(up.now(1), 249.0);
        assert_eq!(turn(None, 9.0, 1.0, 120.0, 369.0, 0).to, 0.0);
    }

    /// A dark picture with the panel's golden lines and a tab's underline lit.
    fn panel_picture(tab: usize) -> Vec<u8> {
        let (w, h) = (1600usize, 900usize);
        let mut px = vec![0u8; w * h * 4];
        let mut put = |x: usize, y: usize, bgr: [u8; 3]| {
            px[(y * w + x) * 4..(y * w + x) * 4 + 3].copy_from_slice(&bgr);
        };
        for y in 100..700 {
            for x in [200, 200 + PANEL as usize] {
                for dx in 0..4 {
                    put(x + dx, y, [60, 150, 200]);
                }
            }
        }
        let mid = 200 + TABS[tab] as usize;
        for y in 149..152 {
            for x in mid - 40..mid + 40 {
                put(x, y, [230, 230, 60]);
            }
        }
        px
    }

    #[test]
    fn the_items_window_is_found_and_lines_are_not() {
        let (w, h) = (700usize, 700usize);
        let mut px = vec![0u8; w * h * 4];
        let put = |px: &mut Vec<u8>, x0: usize, y0: usize, x1: usize, y1: usize, bgr: [u8; 3]| {
            for y in y0..y1 {
                for x in x0..x1 {
                    px[(y * w + x) * 4..(y * w + x) * 4 + 3].copy_from_slice(&bgr);
                }
            }
        };
        put(&mut px, 0, 0, w, h, [29, 19, 0]);
        // a line of the window's colour between two rows of the list: no window
        put(&mut px, 20, 100, 500, 102, [15, 11, 7]);
        assert_eq!(tip_box(&px, w, h, 1.0), None);
        // the window, with lines of text in it, running out of the picture on the right
        put(&mut px, 300, 250, w, 560, [15, 11, 7]);
        for y in (270..540).step_by(30) {
            put(&mut px, 320, y, 520, y + 12, [200, 200, 200]);
        }
        let (x0, y0, x1, y1) = tip_box(&px, w, h, 1.0).unwrap();
        assert!(
            (x0 - 296.0).abs() <= 3.0 && (x1 - 704.0).abs() <= 3.0,
            "{x0} {x1}"
        );
        assert!(
            (y0 - 246.0).abs() <= 3.0 && (y1 - 564.0).abs() <= 3.0,
            "{y0} {y1}"
        );
    }

    /// The item's window on a picture of the list (RS_TIP_PIC=file,w,h,u: BGRA).
    #[test]
    #[ignore]
    fn read_the_items_window() {
        let v = std::env::var("RS_TIP_PIC").unwrap();
        let p: Vec<&str> = v.split(',').collect();
        let px = std::fs::read(p[0]).unwrap();
        let (w, h, u) = (
            p[1].parse().unwrap(),
            p[2].parse().unwrap(),
            p[3].parse().unwrap(),
        );
        println!("{:?}", tip_box(&px, w, h, u));
    }

    #[test]
    fn the_shop_is_seen_on_any_tab() {
        let p = panel_picture(0);
        let cut = Cut {
            px: &p,
            w: 1600,
            h: 900,
        };
        // "Recommended" open: the shop is there, but not its item sets
        assert!(cut.find_any().is_some());
        assert!(cut.find().is_none());
        // the one look of the loop: the place, "Item Sets" not open – at the same row as on that tab
        let (other, sets) = cut.find_tab().expect("the shop on another tab");
        assert!(!sets);
        let p = panel_picture(2);
        let cut = Cut {
            px: &p,
            w: 1600,
            h: 900,
        };
        assert!(cut.find().is_some() && cut.find_any().is_some());
        let (s, sets) = cut.find_tab().expect("the shop on Item Sets");
        assert!(sets && Some(s) == cut.find());
        assert!((s.l - other.l).abs() < 1.0 && (s.y0 - other.y0).abs() < 3.0 * s.u);
        let dark = vec![0u8; 1600 * 900 * 4];
        let cut = Cut {
            px: &dark,
            w: 1600,
            h: 900,
        };
        assert!(cut.find_any().is_none());
    }

    #[test]
    fn numbers_only_on_a_set_of_that_title() {
        let t = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let sets = t(&["Rift Switch: Ahri", "Rift Switch: Ahri vs Zed"]);
        assert_eq!(titled("Rift Switch: Ahri v", &sets), Some(0));
        assert_eq!(titled("Rift Switch: Ahri vs Zed ~", &sets), Some(1));
        // a letter misread
        assert_eq!(titled("Rift Swltch: Ahri", &sets), Some(0));
        // the player's own sets
        assert_eq!(titled("Heimer", &sets), None);
        assert_eq!(titled("Rift Switch: Shaco", &sets), None);
        assert_eq!(titled("", &sets), None);
        let long = t(&["Kai'Sa vs Miss Fortune"]);
        assert_eq!(titled("KaiSa vs Miss Fortune", &long), Some(0));
    }

    #[test]
    fn a_quick_look_follows_the_scroll() {
        let s = shop();
        let tops = |scroll: f64| -> Vec<f64> {
            (0..8)
                .map(|k| at(f64::from(k), 8, scroll).top)
                .filter(|t| *t > 50.0 + LIST_TOP * 2.0 && *t < 50.0 + (LIST_BOTTOM - ICON) * 2.0)
                .collect()
        };
        let most = most(8, &s);
        // the thumb says roughly, the rows exactly
        let f = follow(0.0, &tops(150.0), Some(150.0 * 2.0 / most + 0.02), &s, 8);
        assert!((f - 300.0).abs() < 1e-6, "{f}");
        // the thumb covered: from where it was
        let f = follow(280.0, &tops(150.0), None, &s, 8);
        assert!((f - 300.0).abs() < 1e-6, "{f}");
        // nothing seen: the thumb alone, else as it was
        assert!((follow(0.0, &[], Some(0.5), &s, 8) - most / 2.0).abs() < 1e-6);
        assert_eq!(follow(77.0, &[], None, &s, 8), 77.0);
        // a set that doesn't scroll
        assert_eq!(follow(50.0, &tops(0.0), None, &s, 4), 0.0);
    }

    #[test]
    fn the_page_holds_the_whole_set() {
        let s = shop();
        let nums: Nums = vec![vec![(1055, 200, 110), (2003, 0, 0)], vec![(3031, 50, 20)]];
        let a = area(&s);
        let l = labels(&nums, &s, a);
        // the item without games has none
        assert_eq!(l.len(), 2);
        assert_eq!(l[0]["n"], 200);
        assert_eq!(l[0]["wr"], 55.0);
        assert_eq!(l[1]["row"], 1);
        let x = l[0]["x"].as_f64().unwrap() * a.2 + a.0;
        assert!((x - (100.0 + (FIRST_X + ICON / 2.0) * 2.0)).abs() < 1e-6);
        // the second block a row lower, past the window's bottom when there are many
        let dy = (l[1]["y"].as_f64().unwrap() - l[0]["y"].as_f64().unwrap()) * a.3;
        assert!((dy - ROW * 2.0).abs() < 1e-6);
    }

    /// The set's title read off a picture (raw RGB: RS_SHOP_PIC=file,w,h): where the shop is and what
    /// the title says there.
    #[test]
    #[ignore]
    fn read_the_title() {
        let Ok(v) = std::env::var("RS_SHOP_PIC") else {
            return;
        };
        let p: Vec<&str> = v.split(',').collect();
        let (w, h): (usize, usize) = (p[1].parse().unwrap(), p[2].parse().unwrap());
        let rgb = std::fs::read(p[0]).unwrap();
        let mut px = vec![0u8; rgb.len() / 3 * 4];
        for (i, c) in rgb.chunks(3).enumerate() {
            px[i * 4..i * 4 + 3].copy_from_slice(&[c[2], c[1], c[0]]);
        }
        // where the shop is: found, or given (RS_SHOP_AT=l,y0,u – a picture without the whole panel)
        let s = match std::env::var("RS_SHOP_AT") {
            Ok(at) => {
                let a: Vec<f64> = at.split(',').map(|x| x.parse().unwrap()).collect();
                Shop {
                    l: a[0],
                    y0: a[1],
                    u: a[2],
                }
            }
            Err(_) => Cut { px: &px, w, h }.find().expect("no shop"),
        };
        let u = s.u;
        let (x0, y0) = (
            (s.l + TITLE_X.0 * u) as usize,
            (s.y0 + TITLE_Y.0 * u) as usize,
        );
        let (tw, th) = (
            (((TITLE_X.1 - TITLE_X.0) * u) as usize).min(w - x0),
            ((TITLE_Y.1 - TITLE_Y.0) * u) as usize,
        );
        let mut cut = vec![];
        for y in y0..y0 + th {
            cut.extend_from_slice(&px[(y * w + x0) * 4..(y * w + x0 + tw) * 4]);
        }
        let k = if u < 1.4 { 2 } else { 1 };
        let words = crate::screen::read_words_scaled(cut, tw as i32, th as i32, k).unwrap();
        let read: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
        println!(
            "shop l {:.0} y0 {:.0} u {u:.3}: \"{}\"",
            s.l,
            s.y0,
            read.join(" ")
        );
    }

    /// Replays the shop recording (raw RGB pictures 5120×1440 in RS_SHOP): what is found in each, and
    /// the set held from picture to picture.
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
        let mut lock = None;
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
                    lock = settle(lock, &rows, th, &s, std::slice::from_ref(&counts));
                    let r: Vec<String> = rows
                        .iter()
                        .map(|r| format!("{:.0}:{}", (r.top - s.y0) / s.u, r.icons))
                        .collect();
                    println!(
                        "{name} l {:.0} y0 {:.1} u {:.3} rows {} thumb {:?} blocks {b:?} held {:?} ({ms:.1} ms)",
                        s.l,
                        s.y0,
                        s.u,
                        r.join(" "),
                        th.map(|f| (f * 100.0).round()),
                        lock.map(|l| (l.scroll / s.u).round())
                    );
                }
            }
        }
    }
}
