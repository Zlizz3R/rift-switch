//! The teammates' ultimates (setting "ultTimers", user 2026-12-15): League draws a dial over each
//! teammate's portrait (the four above the minimap) – green while the ultimate is up, black before it
//! is learned, and on cooldown black with a dark blue wedge growing clockwise from 12 o'clock: the share
//! of the cooldown that is over (seen on a recording, 2026-12-15). How fast the wedge grows tells the
//! whole cooldown, so no item, rank or haste has to be known: the seconds left stand on the dial. Only
//! the own team's portraits have such dials – the enemies' ultimates are never shown (Riot's policies).
//! Nothing is sent to the game.
//!
//! Where the dials are is found, not assumed: a disc of the right size at the same spot again and again
//! on the minimap's side above it (5120×1440, interface size 0.5: the middles 734 px down, from x 4663
//! in steps of 130, 13 px from the middle to the green's edge) – green, or dark inside a gold rim (a
//! dial on cooldown from the start was never found before, Practice Tool 2026-12-16). The portraits may
//! also stand in a column at the screen's edge, up to about half the screen's height above the minimap
//! (the user's screenshots, 16.12.). Other interface sizes have not been seen yet; the band is wide
//! enough for them.
use super::*;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

static RUNNING: AtomicBool = AtomicBool::new(false);
/// The window's page has loaded (events sent before are lost).
static READY: AtomicBool = AtomicBool::new(false);
const LABEL: &str = "ults";

/// The band searched, in game heights: from the minimap's top this far up, and from this far left of
/// the minimap to the game's edge on the minimap's side.
const BAND_UP: f64 = 0.6;
const BAND_OUT: f64 = 0.08;
/// A dial's green disc: from the middle to its edge (0.0090 heights measured), what is taken for one.
const R_MIN: f64 = 0.005;
const R_MAX: f64 = 0.018;
/// A spot counts as a dial once seen green this often (a green blob in the game's picture doesn't stay).
const SURE: u32 = 3;
/// How often the dials are read (ms).
const EVERY_MS: i64 = 1000;

fn wanted() -> bool {
    with(|c| c.st.set_bool("ultTimers"))
}

/// A new game phase: the dials are read while a game runs.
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

/// What a pixel is on a dial.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Px {
    Green,
    Blue,
    Black,
    Other,
}

impl Cut<'_> {
    fn rgb(&self, x: i64, y: i64) -> Option<(i32, i32, i32)> {
        if x < 0 || y < 0 || x >= self.w as i64 || y >= self.h as i64 {
            return None;
        }
        let i = (y as usize * self.w + x as usize) * 4;
        let p = self.px.get(i..i + 3)?;
        Some((i32::from(p[2]), i32::from(p[1]), i32::from(p[0])))
    }

    fn kind(&self, x: f64, y: f64) -> Px {
        match self.rgb(x.round() as i64, y.round() as i64) {
            Some(c) => kind(c),
            None => Px::Other,
        }
    }

    /// The dials in the cut: green discs of a dial's size, and dark ones (black and blue) inside a gold
    /// rim – (x, y, from the middle to the edge), in the cut's pixels.
    pub fn discs(&self, u: f64) -> Vec<(f64, f64, f64)> {
        let mut out = self.blobs(u, |p| p == Px::Green);
        out.extend(
            self.blobs(u, |p| p == Px::Black || p == Px::Blue)
                .into_iter()
                .filter(|&(x, y, r)| self.gold_rim(x, y, r)),
        );
        out
    }

    /// A dial's gold rim just outside (x, y, r): most of a circle a little further out is gold.
    fn gold_rim(&self, x: f64, y: f64, r: f64) -> bool {
        [1.05, 1.15, 1.25, 1.35].iter().any(|k| {
            let gold = (0..36)
                .filter(|a| {
                    let (s, c) = f64::from(*a * 10).to_radians().sin_cos();
                    let p = self.rgb(
                        (x + s * r * k).round() as i64,
                        (y - c * r * k).round() as i64,
                    );
                    p.is_some_and(|(r, g, b)| r > 100 && g > 75 && r > b + 40 && g > b + 25)
                })
                .count();
            gold >= 24
        })
    }

    /// Round blobs of a dial's size made of the pixels `is` takes.
    fn blobs(&self, u: f64, is: impl Fn(Px) -> bool) -> Vec<(f64, f64, f64)> {
        let (w, h) = (self.w, self.h);
        let mut seen = vec![false; w * h];
        let mut out = vec![];
        let mut stack = vec![];
        for start in 0..w * h {
            if seen[start] {
                continue;
            }
            seen[start] = true;
            let green = |i: usize| {
                self.rgb((i % w) as i64, (i / w) as i64)
                    .is_some_and(|c| is(kind(c)))
            };
            if !green(start) {
                continue;
            }
            // the blob: its count, sums and box
            let (mut n, mut sx, mut sy) = (0usize, 0usize, 0usize);
            let (mut x0, mut x1, mut y0, mut y1) = (w, 0, h, 0);
            stack.push(start);
            while let Some(i) = stack.pop() {
                let (x, y) = (i % w, i / w);
                n += 1;
                sx += x;
                sy += y;
                (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
                let near = [
                    (x > 0).then(|| i - 1),
                    (x + 1 < w).then(|| i + 1),
                    (y > 0).then(|| i - w),
                    (y + 1 < h).then(|| i + w),
                ];
                for j in near.into_iter().flatten() {
                    if !seen[j] {
                        seen[j] = true;
                        if green(j) {
                            stack.push(j);
                        }
                    }
                }
            }
            let (bw, bh) = ((x1 - x0 + 1) as f64, (y1 - y0 + 1) as f64);
            let r = (bw + bh) / 4.0;
            // round, about full, a dial's size
            let round = bw / bh > 0.8 && bh / bw > 0.8;
            let full = n as f64 > 0.65 * std::f64::consts::PI * r * r;
            if round && full && r >= R_MIN * u && r <= R_MAX * u {
                out.push((sx as f64 / n as f64, sy as f64 / n as f64, r));
            }
        }
        out
    }

    /// The dial with its middle at (`x`, `y`) and the green's edge `r` from it.
    pub fn ring(&self, x: f64, y: f64, r: f64) -> Ring {
        let (mut green, mut blue, mut black, mut all) = (0, 0, 0, 0);
        for a in 0..360 {
            let (s, c) = f64::from(a).to_radians().sin_cos();
            // each ray by what most of its four points are
            let mut n = [0; 4];
            for k in [0.4, 0.55, 0.7, 0.85] {
                let p = self.kind(x + s * r * k, y - c * r * k);
                n[p as usize] += 1;
            }
            all += 1;
            match (0..4).max_by_key(|&i| n[i]).unwrap_or(3) {
                0 => green += 1,
                1 => blue += 1,
                2 => black += 1,
                _ => {}
            }
        }
        let share = |v: i32| f64::from(v) / f64::from(all);
        if share(green) >= 0.7 {
            Ring::Up
        } else if share(blue + black) >= 0.85 {
            Ring::Down(f64::from(blue) / f64::from(blue + black))
        } else {
            Ring::Unknown
        }
    }
}

fn kind((r, g, b): (i32, i32, i32)) -> Px {
    if g > 105 && g > r + 45 && b > 80 {
        Px::Green
    } else if b >= 38 && (22..105).contains(&g) && r < 50 && b > r + 28 {
        Px::Blue
    } else if r.max(g).max(b) < 36 {
        Px::Black
    } else {
        Px::Other
    }
}

/// What a dial shows.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ring {
    /// green: the ultimate is up
    Up,
    /// black, the share of the cooldown over in blue (0: not learned yet, or just used)
    Down(f64),
    /// neither (covered, the interface hidden)
    Unknown,
}

/// One teammate's ultimate, from the looks at its dial.
#[derive(Default, Debug)]
pub struct Ult {
    /// when it was last seen up (s)
    up_at: Option<f64>,
    cd: Option<Cd>,
}

/// A cooldown: the looks at it, when and the share over.
#[derive(Debug)]
struct Cd {
    pts: Vec<(f64, f64)>,
}

/// It was used when it was up this short a time before the first look on cooldown (s).
const SEEN_GO: f64 = 2.5;
/// A share this far off what the looks before say: the cooldown changed (a refund) – counted anew.
const OFF: f64 = 0.06;
/// The looks a line is drawn through: this many at least, this far apart (s) …
const PTS: usize = 3;
const SPAN: f64 = 2.5;
/// … and sure enough: the slope's standard error at most this share of it, the reads' scatter taken as
/// this much at least (a long cooldown's first guesses were up to 40 s short without, recording
/// 2026-12-15: its wedge grows less than a degree a second).
const SURE_SLOPE: f64 = 0.06;
const SCATTER: f64 = 0.006;
/// The wedge's edge reads this share more than is over (the first looks after a use: about 2 %) …
const EDGE: f64 = 0.02;
/// … and the dial stands full and blue a moment before it turns green (s; both from the cooldowns of the
/// recording).
const GREEN_LAG: f64 = 0.8;

impl Ult {
    /// A look at its dial at `t` (seconds).
    pub fn see(&mut self, t: f64, r: Ring) {
        match r {
            Ring::Up => {
                self.up_at = Some(t);
                self.cd = None;
            }
            Ring::Down(s) => {
                let last = self.cd.as_ref().and_then(|c| c.pts.last()).map(|p| p.1);
                let fresh = Cd { pts: vec![(t, s)] };
                if last.is_some_and(|l| s + 0.08 < l) {
                    // less over than before: used again (up between two looks)
                    self.cd = Some(fresh);
                } else if let Some(cd) = &mut self.cd {
                    if cd.left(t).is_some() && (cd.share_at(t) - s).abs() > OFF {
                        cd.pts.clear();
                    }
                    cd.pts.push((t, s));
                    if cd.pts.len() > 300 {
                        cd.pts.remove(0);
                    }
                } else if s > 0.02 || self.up_at.is_some_and(|u| t - u <= SEEN_GO) {
                    // used since the last look up, or first seen on its way back (the dial found late)
                    self.cd = Some(fresh);
                } else {
                    // black, not used since seen: not learned yet
                    self.up_at = None;
                }
            }
            Ring::Unknown => {}
        }
    }

    /// The seconds left at `t`, once known.
    pub fn left(&self, t: f64) -> Option<f64> {
        self.cd.as_ref()?.left(t)
    }
}

impl Cd {
    /// When the cooldown is over (s): a straight line through the looks, where it reaches the whole
    /// dial. Not through "used at 0": the wedge's edge reads about 2 % more from the start (recording
    /// 2026-12-15), which made a long cooldown's first guesses up to a minute short.
    fn end(&self) -> Option<f64> {
        let pts: Vec<(f64, f64)> = self
            .pts
            .iter()
            .copied()
            .filter(|p| p.1 >= 0.04 && p.1 < 0.98)
            .collect();
        let (first, last) = (pts.first()?, pts.last()?);
        if pts.len() < PTS || last.0 - first.0 < SPAN || last.1 - first.1 < 0.02 {
            return None;
        }
        let n = pts.len() as f64;
        let (mt, ms) = (
            pts.iter().map(|p| p.0).sum::<f64>() / n,
            pts.iter().map(|p| p.1).sum::<f64>() / n,
        );
        let (cov, var) = pts.iter().fold((0.0, 0.0), |(a, b), p| {
            (a + (p.0 - mt) * (p.1 - ms), b + (p.0 - mt) * (p.0 - mt))
        });
        if cov <= 0.0 {
            return None;
        }
        let k = cov / var;
        let res = pts
            .iter()
            .map(|p| (p.1 - ms - k * (p.0 - mt)).powi(2))
            .sum::<f64>();
        let scatter = (res / (n - 2.0)).sqrt().max(SCATTER);
        if scatter / var.sqrt() > SURE_SLOPE * k {
            return None;
        }
        let end = mt + (1.0 + EDGE - ms) / k + GREEN_LAG;
        // a whole cooldown of 5 s to 5 min: else a bad read
        let whole = var / cov;
        (end.is_finite() && (5.0..=300.0).contains(&whole)).then_some(end)
    }

    fn left(&self, t: f64) -> Option<f64> {
        self.end().map(|e| (e - t).max(0.0))
    }

    /// The share over at `t` by the looks so far.
    fn share_at(&self, t: f64) -> f64 {
        match (self.end(), self.pts.last()) {
            (Some(e), Some(&(t0, s0))) if e > t0 => s0 + (1.0 - s0) * (t - t0) / (e - t0),
            _ => 0.0,
        }
    }
}

/// The dials found so far: a spot (x, y, r in the band's pixels) and how often it was seen green.
#[derive(Default)]
pub struct Dials {
    spots: Vec<([f64; 3], u32, Ult)>,
}

impl Dials {
    /// One look at the band (`u`: the game's height unit) at `t` (s).
    pub fn look(&mut self, cut: &Cut, u: f64, t: f64) {
        for (x, y, r) in cut.discs(u) {
            let near = self
                .spots
                .iter()
                .position(|s| (s.0[0] - x).abs() < 3.0 && (s.0[1] - y).abs() < 3.0);
            match near {
                Some(i) => {
                    let s = &mut self.spots[i];
                    s.1 += 1;
                    // the middle settles (glare on the green makes it wander a little)
                    let k = f64::from(s.1.min(10));
                    s.0[0] += (x - s.0[0]) / k;
                    s.0[1] += (y - s.0[1]) / k;
                    s.0[2] += (r - s.0[2]) / k;
                }
                None if self.spots.len() < 40 => self.spots.push(([x, y, r], 1, Ult::default())),
                // full (round blobs in the game's world): the least seen unsure spot makes room, so
                // the real dials still get in (review 16.12.2026)
                None => {
                    let least = (0..self.spots.len())
                        .filter(|&i| self.spots[i].1 < SURE)
                        .min_by_key(|&i| self.spots[i].1);
                    if let Some(i) = least {
                        self.spots[i] = ([x, y, r], 1, Ult::default());
                    }
                }
            }
        }
        for s in self.spots.iter_mut().filter(|s| s.1 >= SURE) {
            let ring = cut.ring(s.0[0], s.0[1], s.0[2]);
            s.2.see(t, ring);
        }
    }

    /// The dials (at most four, in the row or the column most sure ones are in): middle, size and
    /// seconds left.
    pub fn shown(&self, t: f64) -> Vec<([f64; 3], Option<f64>)> {
        let sure: Vec<_> = self.spots.iter().filter(|s| s.1 >= SURE).collect();
        // each sure dial's row and column; the line with the most (then the most seen) wins
        let line = |k: usize, of: &[f64; 3]| -> Vec<_> {
            sure.iter()
                .filter(|s| (s.0[k] - of[k]).abs() < 4.0 && (s.0[2] - of[2]).abs() < of[2] * 0.25)
                .copied()
                .collect()
        };
        let Some((mut best, k)) = sure
            .iter()
            .flat_map(|s| [(line(1, &s.0), 0usize), (line(0, &s.0), 1usize)])
            .max_by_key(|(l, _)| (l.len(), l.iter().map(|s| s.1).sum::<u32>()))
        else {
            return vec![];
        };
        best.sort_by_key(|s| std::cmp::Reverse(s.1));
        best.truncate(4);
        best.sort_by(|a, b| a.0[k].total_cmp(&b.0[k]));
        best.iter().map(|s| (s.0, s.2.left(t))).collect()
    }
}

/// The band searched for a game client area: (x, y, w, h), physical pixels.
fn band(game: (i32, i32, i32, i32), mm: (f64, bool)) -> (i32, i32, i32, i32) {
    let (left, top, w, _) = game;
    let u = overlay::board_unit(w, game.3);
    let (mx, my, size) = crate::timers::map_spot(game, mm.0, mm.1);
    let (up, out) = ((BAND_UP * u) as i32, (BAND_OUT * u) as i32);
    let size = size as i32;
    let (x0, x1) = if mm.1 {
        (left, mx + size + out)
    } else {
        (mx - out, left + w)
    };
    let y0 = (my - up).max(top);
    (x0, y0, (x1 - x0).max(1), (my - y0).max(1))
}

async fn run() {
    let mut win: Option<WebviewWindow> = None;
    let mut tries = overlay::Tries::new();
    let mut dials = Dials::default();
    // the band the dials were found in: another one (the game's size, the minimap) starts anew
    let mut band_was: Option<(i32, i32, i32, i32)> = None;
    let mut shown: Option<String> = None;
    let mut looked_at = 0i64;
    let (mut mm, mut mm_at) = (read_mm(), now_ms());
    while game_on() && wanted() {
        sleep(250).await;
        if !overlay::game_shown() {
            if shown.take().is_some() {
                hide(&win);
            }
            continue;
        }
        if let Some(w) = win.as_ref().filter(|_| shown.is_some()) {
            overlay::keep_on_top(w);
        }
        if now_ms() - looked_at < EVERY_MS || !overlay::game_uncovered() {
            continue;
        }
        looked_at = now_ms();
        if now_ms() - mm_at > 5000 {
            (mm, mm_at) = (read_mm(), now_ms());
        }
        let Some(game) = overlay::game_rect() else {
            continue;
        };
        let u = overlay::board_unit(game.2, game.3);
        let b = band(game, mm);
        if band_was != Some(b) {
            band_was = Some(b);
            dials = Dials::default();
        }
        let t = now_ms() as f64 / 1000.0;
        let looked = tauri::async_runtime::spawn_blocking(move || {
            crate::perf::timed("ult dials", || {
                let px = crate::screen::grab_rect(b.0, b.1, b.2, b.3)?;
                let cut = Cut {
                    px: &px,
                    w: b.2 as usize,
                    h: b.3 as usize,
                };
                dials.look(&cut, u, t);
                Some(())
            });
            dials
        })
        .await;
        let Ok(d) = looked else {
            dials = Dials::default();
            continue;
        };
        dials = d;
        // the numbers: where each dial is in the window over the band, and its seconds left
        let list: Vec<Value> = dials
            .shown(t)
            .iter()
            .filter_map(|(at, left)| {
                let left = left.filter(|l| *l >= 1.0)?;
                // (shares of the window: the page's pixels may be scaled)
                let (w, h) = (f64::from(b.2), f64::from(b.3));
                Some(json!({ "x": at[0] / w, "y": at[1] / h, "r": at[2] / h, "left": (left * 10.0).round() / 10.0 }))
            })
            .collect();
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
        let key = format!("{b:?}");
        if shown.as_deref() != Some(key.as_str()) {
            let _ = w.set_position(tauri::PhysicalPosition::new(b.0, b.1));
            let _ = w.set_size(tauri::PhysicalSize::new(b.2 as u32, b.3 as u32));
        }
        let _ = app().emit_to(LABEL, "ults", json!({ "show": true, "list": list }));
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

/// The minimap's size and side (Config\game.cfg).
fn read_mm() -> (f64, bool) {
    std::fs::read_to_string(
        std::path::Path::new(&riot::league_dir())
            .join("Config")
            .join("game.cfg"),
    )
    .map(|t| crate::timers::minimap_cfg(&t))
    .unwrap_or((3.0, false))
}

fn hide(win: &Option<WebviewWindow>) {
    if let Some(w) = win {
        let _ = app().emit_to(LABEL, "ults", json!({ "show": false }));
        overlay::show_quietly(w, false);
    }
}

fn open() -> Option<WebviewWindow> {
    let w = overlay::overlay_window(
        LABEL,
        "ults.html",
        "Rift Switch ultimates",
        (200.0, 60.0),
        &READY,
        false,
    )?;
    // the numbers stand on the dials that are read: they must not read themselves
    crate::screen::hide_from_capture(&w);
    Some(w)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A dial as the game draws it, 13 px to the green's edge, in a picture 40 px wide: `share` of the
    /// cooldown over (None: up).
    fn dial(share: Option<f64>) -> Vec<u8> {
        dial_rim(share, [66, 117, 147])
    }

    /// The same with its rim in another colour (BGR; the game's gold, measured 16.12.: 147, 117, 66).
    fn dial_rim(share: Option<f64>, rim: [u8; 3]) -> Vec<u8> {
        let (n, c) = (40usize, 20.0);
        let mut px = vec![60u8; n * n * 4];
        for y in 0..n {
            for x in 0..n {
                let (dx, dy) = (x as f64 - c, y as f64 - c);
                let d = dx.hypot(dy);
                let p = &mut px[(y * n + x) * 4..][..3];
                // BGR: the gold rim, the green, the blue wedge, black
                if d > 13.0 && d < 16.0 {
                    p.copy_from_slice(&rim);
                } else if d <= 13.0 {
                    let at = dx.atan2(-dy).to_degrees().rem_euclid(360.0) / 360.0;
                    p.copy_from_slice(match share {
                        None => &[160, 200, 30],
                        Some(s) if at < s => &[75, 52, 0],
                        Some(_) => &[2, 1, 0],
                    });
                }
            }
        }
        px
    }

    #[test]
    fn a_dial_read() {
        let look = |s| {
            let px = dial(s);
            let cut = Cut {
                px: &px,
                w: 40,
                h: 40,
            };
            (cut.discs(1440.0), cut.ring(20.0, 20.0, 13.0))
        };
        let (found, up) = look(None);
        assert_eq!(up, Ring::Up);
        assert_eq!(found.len(), 1);
        assert!((found[0].0 - 20.0).abs() < 0.6 && (found[0].2 - 13.0).abs() < 1.0);
        for s in [0.1, 0.25, 0.5, 0.8, 0.95] {
            let (found, r) = look(Some(s));
            // a dial on cooldown is found too: dark inside its gold rim
            assert_eq!(found.len(), 1, "{s}");
            assert!(
                (found[0].0 - 20.0).abs() < 0.8 && (found[0].1 - 20.0).abs() < 0.8,
                "{s}: {found:?}"
            );
            let Ring::Down(read) = r else {
                panic!("{s}: {r:?}")
            };
            assert!((read - s).abs() < 0.03, "{s} read as {read}");
        }
        assert_eq!(look(Some(0.0)).1, Ring::Down(0.0));
    }

    #[test]
    fn a_dark_disc_without_the_gold_rim_is_no_dial() {
        let px = dial_rim(Some(0.3), [90, 90, 90]);
        let cut = Cut {
            px: &px,
            w: 40,
            h: 40,
        };
        assert!(cut.discs(1440.0).is_empty());
    }

    #[test]
    fn the_dials_may_stand_in_a_column() {
        // four dials one under the other (the portraits at the screen's edge), one stray disc beside
        let mut d = Dials::default();
        for (i, y) in [100.0, 230.0, 360.0, 490.0, 300.0].iter().enumerate() {
            let x = if i == 4 { 90.0 } else { 40.0 };
            d.spots.push(([x, *y, 14.0], 5, Ult::default()));
        }
        let shown: Vec<_> = d.shown(0.0).iter().map(|s| (s.0[0], s.0[1])).collect();
        assert_eq!(
            shown,
            vec![(40.0, 100.0), (40.0, 230.0), (40.0, 360.0), (40.0, 490.0)]
        );
    }

    #[test]
    fn the_seconds_left_from_how_fast_the_wedge_grows() {
        // up until 100, used at 100.5: a cooldown of 40 s, looks once a second
        let mut u = Ult::default();
        u.see(99.0, Ring::Up);
        u.see(100.0, Ring::Up);
        assert_eq!(u.left(100.0), None);
        u.see(101.0, Ring::Down(0.5 / 40.0));
        assert_eq!(u.left(101.0), None, "too little to tell");
        for t in 102..=110 {
            u.see(f64::from(t), Ring::Down((f64::from(t) - 100.5) / 40.0));
        }
        let left = u.left(110.0).unwrap() - GREEN_LAG - EDGE * 40.0;
        assert!((left - 30.5).abs() < 0.3, "{left}");
        u.see(141.0, Ring::Up);
        assert_eq!(u.left(141.0), None);
        // not learned: black from the start, nothing shown
        let mut u = Ult::default();
        for t in 0..10 {
            u.see(f64::from(t), Ring::Down(0.0));
        }
        assert_eq!(u.left(10.0), None);
    }

    #[test]
    fn found_late_or_cut_short_it_counts_anew() {
        // seen first halfway back: known after some looks, once the slope is sure (a minute's cooldown:
        // a share of 1/60 a second)
        let mut u = Ult::default();
        for t in 0..4 {
            u.see(f64::from(t), Ring::Down(0.5 + f64::from(t) / 60.0));
        }
        assert_eq!(u.left(3.0), None);
        for t in 4..10 {
            u.see(f64::from(t), Ring::Down(0.5 + f64::from(t) / 60.0));
        }
        let left = u.left(9.0).unwrap() - GREEN_LAG - EDGE * 60.0;
        assert!((left - 21.0).abs() < 0.5, "{left}");
        // a refund: the wedge jumps ahead – the count follows it
        for t in 10..20 {
            u.see(f64::from(t), Ring::Down(0.75 + f64::from(t - 10) / 60.0));
        }
        let left = u.left(19.0).unwrap() - GREEN_LAG - EDGE * 60.0;
        assert!((left - 6.0).abs() < 1.0, "{left}");
    }

    /// The portrait strip of a recorded game (5120×1440, interface 0.5), every look's pixels after
    /// another, 560×140 from (4560, 660), and a file with each look's game time beside it:
    /// RS_ULT_RAW=file (cargo test ult_recording -- --ignored --nocapture).
    #[test]
    #[ignore]
    fn ult_recording() {
        let Some(file) = std::env::var_os("RS_ULT_RAW") else {
            return;
        };
        let all = std::fs::read(&file).unwrap();
        let mut times_f = file.clone();
        times_f.push(".times");
        let times: Vec<f64> = std::fs::read_to_string(times_f)
            .unwrap()
            .lines()
            .filter_map(|l| l.trim().parse().ok())
            .collect();
        let (w, h) = (560usize, 140usize);
        let mut d = Dials::default();
        // per dial: when each cooldown began and ended, and what was said 5 s and 15 s in
        let mut was: Vec<Option<f64>> = vec![];
        let mut said: Vec<Vec<(f64, f64)>> = vec![];
        let (mut n_ok, mut n_all, mut worst) = (0, 0, 0.0f64);
        let mut spent = std::time::Duration::ZERO;
        for (i, px) in all.chunks_exact(w * h * 4).enumerate() {
            let t = times[i];
            let cut = Cut { px, w, h };
            let at = std::time::Instant::now();
            d.look(&cut, 1440.0, t);
            spent += at.elapsed();
            if let Ok(k) = std::env::var("RS_ULT_DIAL") {
                let k: usize = k.parse().unwrap();
                let spots = d.shown(t);
                if let Some((at, left)) = spots.get(k) {
                    println!("{t:.0} {:?} {left:?}", cut.ring(at[0], at[1], at[2]));
                }
            }
            let now = d.shown(t);
            was.resize(now.len(), None);
            said.resize(now.len(), vec![]);
            for (k, (at, left)) in now.iter().enumerate() {
                match (left, was[k]) {
                    (Some(l), _) => {
                        said[k].push((t, t + l));
                        was[k] = Some(t);
                    }
                    (None, Some(_)) => {
                        // over: how far off each guess of the end was
                        // (green between the last look and this one)
                        let end = t - 0.5;
                        let _ = at;
                        let first = said[k].first().map_or(0.0, |s| s.0);
                        let line: Vec<String> = said[k]
                            .iter()
                            .filter(|s| ((s.0 - first) as i64) % 5 == 0)
                            .map(|s| format!("{:+.1}", s.1 - end))
                            .collect();
                        println!(
                            "dial {k}: shown {first:.0}–{end:.0}, off by {}",
                            line.join(" ")
                        );
                        for s in &said[k] {
                            n_all += 1;
                            if (s.1 - end).abs() <= 2.0 {
                                n_ok += 1;
                            }
                            worst = worst.max((s.1 - end).abs());
                        }
                        said[k].clear();
                        was[k] = None;
                    }
                    _ => {}
                }
            }
        }
        println!(
            "dials {:?}; {n_ok} of {n_all} seconds shown within 2 s of the end, worst {worst:.1}",
            d.shown(0.0).iter().map(|s| s.0).collect::<Vec<_>>()
        );
        // (2026-12-15: 3058 of 3149, worst 5.1 s)
        println!(
            "one look: {:.2} ms",
            spent.as_secs_f64() * 1000.0 / times.len() as f64
        );
        assert!(n_all > 0 && n_ok * 20 >= n_all * 19);
    }
}
