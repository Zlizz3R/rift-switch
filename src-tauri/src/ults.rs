//! The teammates' ultimates (setting "ultTimers", user 2026-12-15): League draws a dial over each
//! teammate's portrait (the four above the minimap) – green while the ultimate is up, black before it
//! is learned, and on cooldown black with a dark blue wedge growing clockwise from 12 o'clock: the share
//! of the cooldown that is over (seen on a recording, 2026-12-15). How fast the wedge grows tells the
//! whole cooldown: the seconds left stand on the dial. A long cooldown's wedge grows about 1 % a second,
//! so its pace was sure only after 10–15 s (the user, 16.12.2026); so the first number comes from the
//! teammate's champion – the ultimate's cooldown for the rank their level gives, less their items' haste
//! (the Live Client's player list, CommunityDragon) – and the wedge's pace takes over as it grows sure.
//! The portraits stand in the player list's order; a measured cooldown far off its teammate's twice
//! turns that off for the game. Only the own team's portraits have such dials – the enemies' ultimates
//! are never shown (Riot's policies). Nothing is sent to the game.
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
/// A dark disc takes in the black line around the dial too: its size by this much is the dial's (the
/// user's game 16.12.2026: 17.5 px against 14.8 px green, 5120×1440; read at the larger size, the
/// wedge's edge was read off the line, a cooldown's end up to 3 s late).
const DARK_R: f64 = 0.845;
/// How often the band is looked through for dials (ms) …
const EVERY_MS: i64 = 1000;
/// … and the found dials read while one is on cooldown – only their own small box: the wedge of a long
/// cooldown grows about 1 % a second, so its pace was sure only after 12–15 s at a look a second (the
/// user waited 10 s and more for a number, 16.12.2026); four looks a second halve that.
const FAST_MS: i64 = 250;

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
    #[cfg(test)]
    pub fn discs(&self, u: f64) -> Vec<(f64, f64, f64)> {
        self.discs_of(u)
            .into_iter()
            .map(|d| (d.0, d.1, d.2))
            .collect()
    }

    /// The same, each with whether it is green (its middle and size the surer).
    fn discs_of(&self, u: f64) -> Vec<(f64, f64, f64, bool)> {
        let mut out: Vec<_> = self
            .blobs(u, |p| p == Px::Green)
            .into_iter()
            .map(|(x, y, r)| (x, y, r, true))
            .collect();
        out.extend(
            self.blobs(u, |p| p == Px::Black || p == Px::Blue)
                .into_iter()
                .filter(|&(x, y, r)| self.gold_rim(x, y, r))
                .map(|(x, y, r)| (x, y, r * DARK_R, false)),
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
    /// its teammate's whole cooldown when it began (s): a running cooldown keeps it, whatever is bought
    /// or levelled meanwhile
    said: Option<f64>,
    /// held against `said` once its line was sure
    checked: bool,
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
/// Measured cooldowns this many times far off their teammates': the order is not the portraits'.
const MISFITS: u32 = 2;
/// A teammate's cooldown as said is this share of it off at most, as a standard error (runes and the
/// dragons' soul add haste the game doesn't tell).
const MATE_SD: f64 = 0.1;
/// The teammates' cooldowns that may stand for a dial together are at most this far apart (a share).
const CANDS_NEAR: f64 = 1.12;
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
                let fresh = Cd {
                    pts: vec![(t, s)],
                    said: None,
                    checked: false,
                };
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
    #[cfg(test)]
    pub fn left(&self, t: f64) -> Option<f64> {
        self.cd.as_ref()?.left(t)
    }

    /// The same, before the wedge's pace is sure: by its teammate's whole cooldown (`own`, s), else by
    /// the one of all of them (`all`) the looks fit.
    pub fn left_by(&self, t: f64, own: Option<f64>, all: &[f64]) -> Option<f64> {
        let cd = self.cd.as_ref()?;
        own.and(cd.said)
            .and_then(|c| cd.end_at(c))
            .or_else(|| cd.end())
            .or_else(|| cd.end_by(all))
            .map(|e| (e - t).max(0.0))
    }
}

/// A straight line through looks (time, share): their middle, its slope and the slope's standard error
/// (the reads' scatter taken as SCATTER at least). None with fewer than three looks or under a second.
fn line(pts: &[(f64, f64)]) -> Option<(f64, f64, f64, f64)> {
    let (first, last) = (pts.first()?, pts.last()?);
    if pts.len() < 3 || last.0 - first.0 < 1.0 {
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
    let k = cov / var;
    let res = pts
        .iter()
        .map(|p| (p.1 - ms - k * (p.0 - mt)).powi(2))
        .sum::<f64>();
    let se = (res / (n - 2.0)).sqrt().max(SCATTER) / var.sqrt();
    (k.is_finite() && se.is_finite()).then_some((mt, ms, k, se))
}

impl Cd {
    /// The looks a line goes through: the first ones after a use read low, a full dial says nothing.
    fn pts(&self) -> Vec<(f64, f64)> {
        self.pts
            .iter()
            .copied()
            .filter(|p| p.1 >= 0.04 && p.1 < 0.98)
            .collect()
    }

    /// The sure line: when the cooldown is over (s) and its pace (share a second). Not through "used at
    /// 0": the wedge's edge reads about 2 % more from the start (recording 2026-12-15), which made a
    /// long cooldown's first guesses up to a minute short.
    fn fit(&self) -> Option<(f64, f64)> {
        let pts = self.pts();
        let (first, last) = (pts.first()?, pts.last()?);
        if pts.len() < PTS || last.0 - first.0 < SPAN || last.1 - first.1 < 0.02 {
            return None;
        }
        let (mt, ms, k, se) = line(&pts)?;
        if k <= 0.0 || se > SURE_SLOPE * k {
            return None;
        }
        let end = mt + (1.0 + EDGE - ms) / k + GREEN_LAG;
        // a whole cooldown of 5 s to 5 min: else a bad read
        (end.is_finite() && (5.0..=300.0).contains(&(1.0 / k))).then_some((end, k))
    }

    fn end(&self) -> Option<f64> {
        self.fit().map(|f| f.0)
    }

    fn left(&self, t: f64) -> Option<f64> {
        self.end().map(|e| (e - t).max(0.0))
    }

    /// The whole cooldown by the sure line (s).
    fn whole(&self) -> Option<f64> {
        self.fit().map(|f| 1.0 / f.1)
    }

    /// When it is over, its teammate's whole cooldown `whole` (s) known: the pace that one says and the
    /// looks' own, each weighed by how sure it is (the said one within MATE_SD: haste from runes and
    /// the dragons' soul isn't known) – from the first look on, and smoothly over to the looks' line.
    fn end_at(&self, whole: f64) -> Option<f64> {
        let all: Vec<(f64, f64)> = self.pts.iter().copied().filter(|p| p.1 < 0.98).collect();
        let pts = if self.pts().is_empty() {
            all
        } else {
            self.pts()
        };
        let n = pts.len() as f64;
        if pts.is_empty() || whole <= 0.0 {
            return None;
        }
        let (mt, ms) = (
            pts.iter().map(|p| p.0).sum::<f64>() / n,
            pts.iter().map(|p| p.1).sum::<f64>() / n,
        );
        let k0 = 1.0 / whole;
        let k = match line(&pts) {
            Some((_, _, k, se)) if k > 0.0 => {
                let (w0, w) = ((MATE_SD * k0).powi(-2), se.powi(-2));
                (k0 * w0 + k * w) / (w0 + w)
            }
            _ => k0,
        };
        let end = mt + (1.0 + EDGE - ms) / k + GREEN_LAG;
        end.is_finite().then_some(end)
    }

    /// When it is over by one of the teammates' whole cooldowns (`cands`, s), while the looks' line is
    /// not sure yet: those the looks' pace fits – with one look or two close ones any – must all lie
    /// within CANDS_NEAR of each other. Their pace may be faster than said (haste from runes, the
    /// dragons' soul: up to about a third), hardly slower.
    fn end_by(&self, cands: &[f64]) -> Option<f64> {
        let pts = self.pts();
        let n = pts.len() as f64;
        if pts.is_empty() {
            return None;
        }
        let (mt, ms) = (
            pts.iter().map(|p| p.0).sum::<f64>() / n,
            pts.iter().map(|p| p.1).sum::<f64>() / n,
        );
        let (k, se) = line(&pts).map_or((0.0, f64::INFINITY), |l| (l.2, l.3));
        let fits: Vec<f64> = cands
            .iter()
            .copied()
            .filter(|c| {
                let kc = 1.0 / c;
                k >= kc * 0.9 - 2.0 * se && k <= kc * 1.5 + 2.0 * se
            })
            .collect();
        let lo = fits.iter().copied().fold(f64::MAX, f64::min);
        let hi = fits.iter().copied().fold(0.0, f64::max);
        if fits.is_empty() || hi > lo * CANDS_NEAR {
            return None;
        }
        let whole = (lo + hi) / 2.0;
        Some(mt + (1.0 + EDGE - ms) * whole + GREEN_LAG)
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
    /// the teammates' whole ultimate cooldowns now (s; None: not learned yet), in the game's order of
    /// players – the portraits' order: the first numbers, before the wedge's pace is sure
    /// (`teammates_cds`)
    pub mates: Vec<Option<f64>>,
    /// a dial's measured cooldown didn't fit its teammate's: the order is not the portraits' – only
    /// the measuring counts in this game
    misfits: u32,
}

impl Dials {
    /// One look at the band (`u`: the game's height unit) at `t` (s).
    pub fn look(&mut self, cut: &Cut, u: f64, t: f64) {
        for (x, y, r, green) in cut.discs_of(u) {
            let near = self
                .spots
                .iter()
                .position(|s| (s.0[0] - x).abs() < 3.0 && (s.0[1] - y).abs() < 3.0);
            match near {
                Some(i) => {
                    let s = &mut self.spots[i];
                    s.1 += 1;
                    // the middle settles (glare on the green makes it wander a little); a dark disc's
                    // edge is the black line's, a little off the dial's – it only counts
                    if !green {
                        continue;
                    }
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
        self.check_mates();
    }

    /// The box around the sure dials (x, y, w, h in the band's pixels), when one of them is on cooldown:
    /// read every FAST_MS.
    pub fn fast_box(&self) -> Option<(i32, i32, i32, i32)> {
        let sure: Vec<_> = self.spots.iter().filter(|s| s.1 >= SURE).collect();
        if !sure.iter().any(|s| s.2.cd.is_some()) {
            return None;
        }
        let pad = |s: &&([f64; 3], u32, Ult)| s.0[2] * 1.5 + 2.0;
        let x0 = sure
            .iter()
            .map(|s| s.0[0] - pad(s))
            .fold(f64::MAX, f64::min);
        let y0 = sure
            .iter()
            .map(|s| s.0[1] - pad(s))
            .fold(f64::MAX, f64::min);
        let x1 = sure
            .iter()
            .map(|s| s.0[0] + pad(s))
            .fold(f64::MIN, f64::max);
        let y1 = sure
            .iter()
            .map(|s| s.0[1] + pad(s))
            .fold(f64::MIN, f64::max);
        let (x0, y0) = (x0.max(0.0).floor() as i32, y0.max(0.0).floor() as i32);
        Some((x0, y0, x1.ceil() as i32 - x0, y1.ceil() as i32 - y0))
    }

    /// A look at the sure dials only, in a cut of the band starting at (ox, oy).
    pub fn see_sure(&mut self, cut: &Cut, ox: f64, oy: f64, t: f64) {
        for s in self.spots.iter_mut().filter(|s| s.1 >= SURE) {
            let ring = cut.ring(s.0[0] - ox, s.0[1] - oy, s.0[2]);
            s.2.see(t, ring);
        }
    }

    /// The dials (at most four, in the row or the column most sure ones are in): middle, size and
    /// seconds left.
    pub fn shown(&self, t: f64) -> Vec<([f64; 3], Option<f64>)> {
        let order = self.order();
        // (the teammates' cooldowns off twice: none of them is trusted any more)
        let all: Vec<f64> = if self.misfits < MISFITS {
            self.mates.iter().flatten().copied().collect()
        } else {
            vec![]
        };
        order
            .iter()
            .enumerate()
            .map(|(i, &k)| {
                let s = &self.spots[k];
                (s.0, s.2.left_by(t, self.mate(i, order.len()), &all))
            })
            .collect()
    }

    /// The teammate's whole cooldown for the `i`th of `n` dials: the portraits stand in the order of
    /// the game's player list (Practice Tool 16.12.2026: four bots, not by role) – when there is a dial
    /// for each and none has misfit.
    fn mate(&self, i: usize, n: usize) -> Option<f64> {
        (n == self.mates.len() && self.misfits < MISFITS)
            .then(|| self.mates.get(i).copied().flatten())
            .flatten()
    }

    /// Each new cooldown gets its teammate's whole one, and each sure line is held against it: far off
    /// twice says the order is not the portraits' – only the measuring counts for the rest of the game.
    /// Shorter is allowed (haste from runes and the dragons' soul), longer hardly.
    fn check_mates(&mut self) {
        let order = self.order();
        let said: Vec<Option<f64>> = (0..order.len())
            .map(|i| self.mate(i, order.len()))
            .collect();
        for (i, &k) in order.iter().enumerate() {
            let Some(cd) = self.spots[k].2.cd.as_mut() else {
                continue;
            };
            if cd.said.is_none() && cd.pts.len() <= 2 {
                cd.said = said[i];
            }
            let (Some(c), Some(w), false) = (cd.said, cd.whole(), cd.checked) else {
                continue;
            };
            cd.checked = true;
            if !(0.6..=1.2).contains(&(w / c)) {
                self.misfits += 1;
            }
        }
    }

    /// The shown dials' spots, in the row's or column's order.
    fn order(&self) -> Vec<usize> {
        let sure: Vec<usize> = (0..self.spots.len())
            .filter(|&i| self.spots[i].1 >= SURE)
            .collect();
        let at = |i: usize| &self.spots[i];
        // each sure dial's row and column; the line with the most (then the most seen) wins
        let line = |k: usize, of: &[f64; 3]| -> Vec<usize> {
            sure.iter()
                .copied()
                .filter(|&i| {
                    let s = &at(i).0;
                    (s[k] - of[k]).abs() < 4.0 && (s[2] - of[2]).abs() < of[2] * 0.25
                })
                .collect()
        };
        let Some((mut best, k)) = sure
            .iter()
            .flat_map(|&i| [(line(1, &at(i).0), 0usize), (line(0, &at(i).0), 1usize)])
            .max_by_key(|(l, _)| (l.len(), l.iter().map(|&i| at(i).1).sum::<u32>()))
        else {
            return vec![];
        };
        best.sort_by_key(|&i| std::cmp::Reverse(at(i).1));
        best.truncate(4);
        best.sort_by(|&a, &b| at(a).0[k].total_cmp(&at(b).0[k]));
        best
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

/// How often the teammates' cooldowns are worked out anew (ms; levels and items change).
const CANDS_MS: i64 = 5000;

/// The teammates' whole ultimate cooldowns now (s), in the player list's order: each one's rank by
/// level (6, 11, 16), Riot's cooldown for it, shortened by the haste of their items; None before
/// level 6. Empty unless every learned one is known – an unknown teammate could be the one a dial
/// belongs to.
async fn teammates_cds() -> Vec<Option<f64>> {
    async {
        let me = riot::live_client("/liveclientdata/activeplayername").await?;
        let me = me.as_str()?;
        let list = riot::live_client("/liveclientdata/playerlist").await?;
        let list = list.as_array()?;
        let team = list.iter().find(|p| riot::player_id(p) == Some(me))?["team"].clone();
        let mates: Vec<&Value> = list
            .iter()
            .filter(|p| p["team"] == team && riot::player_id(p) != Some(me))
            .collect();
        let champs = live::champions(data()).await;
        let id_of = |p: &Value| -> Option<i64> {
            let alias = p["rawChampionName"]
                .as_str()?
                .rsplit('_')
                .next()?
                .to_lowercase();
            champs.as_array()?.iter().find(|c| {
                c["alias"].as_str().map(str::to_lowercase).as_deref() == Some(alias.as_str())
            })?["id"]
                .as_i64()
        };
        let ids: Vec<Option<i64>> = mates.iter().map(|p| id_of(p)).collect();
        let known: Vec<i64> = ids.iter().flatten().copied().collect();
        let cds = live::ult_cooldowns(data(), &known).await;
        let haste = live::ult_haste().await?;
        let mut out = vec![];
        for (p, id) in mates.iter().zip(&ids) {
            let rank = match p["level"].as_i64().unwrap_or(0) {
                16.. => 3,
                11.. => 2,
                6.. => 1,
                _ => {
                    out.push(None);
                    continue;
                }
            };
            let base = *cds.get(&(*id)?)?.get(rank - 1)?;
            let h: f64 = p["items"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|i| haste.get(&i["itemID"].as_i64()?))
                .sum();
            out.push(Some(base * 100.0 / (100.0 + h)));
        }
        Some(out)
    }
    .await
    .unwrap_or_default()
}

async fn run() {
    let mut win: Option<WebviewWindow> = None;
    let mut tries = overlay::Tries::new();
    let mut dials = Dials::default();
    // the band the dials were found in: another one (the game's size, the minimap) starts anew
    let mut band_was: Option<(i32, i32, i32, i32)> = None;
    let mut shown: Option<String> = None;
    let (mut looked_at, mut read_at, mut cands_at) = (0i64, 0i64, 0i64);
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
        let now = now_ms();
        let full = now - looked_at >= EVERY_MS;
        let fast = (!full && now - read_at >= FAST_MS)
            .then(|| dials.fast_box())
            .flatten();
        if (!full && fast.is_none()) || !overlay::game_uncovered() {
            continue;
        }
        read_at = now;
        if full {
            looked_at = now;
        }
        if now - cands_at > CANDS_MS {
            cands_at = now;
            dials.mates = teammates_cds().await;
        }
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
            dials = Dials {
                mates: std::mem::take(&mut dials.mates),
                ..Dials::default()
            };
        }
        let t = now_ms() as f64 / 1000.0;
        let looked = tauri::async_runtime::spawn_blocking(move || {
            if let Some((x, y, w, h)) = fast {
                // the dials' own box only
                crate::perf::timed("ult dials fast", || {
                    let px = crate::screen::grab_rect(b.0 + x, b.1 + y, w, h)?;
                    let cut = Cut {
                        px: &px,
                        w: w as usize,
                        h: h as usize,
                    };
                    dials.see_sure(&cut, f64::from(x), f64::from(y), t);
                    Some(())
                });
                return dials;
            }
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
    fn a_teammates_cooldown_gives_a_number_at_the_first_look() {
        let mut u = Ult::default();
        u.see(0.0, Ring::Up);
        u.see(1.0, Ring::Down(0.01));
        assert_eq!(u.left_by(1.0, Some(100.0), &[]), None, "not yet said");
        u.cd.as_mut().unwrap().said = Some(100.0);
        // used at about 0.5 s: over at 100.5, green 0.8 s later
        let left = u.left_by(1.0, Some(100.0), &[]).unwrap();
        assert!((left - 100.3).abs() < 2.0, "{left}");
        // the order no longer trusted: only the looks count
        assert_eq!(u.left_by(1.0, None, &[]), None);
    }

    #[test]
    fn the_said_pace_gives_way_to_the_measured_one() {
        // said 100 s, but it runs 80 s (haste the game doesn't tell): late on the looks' pace wins
        let mut u = Ult::default();
        u.see(0.0, Ring::Up);
        for i in 1..=120 {
            let t = f64::from(i) * 0.25;
            u.see(t, Ring::Down(t / 80.0 + EDGE));
        }
        u.cd.as_mut().unwrap().said = Some(100.0);
        let left = u.left_by(30.0, Some(100.0), &[]).unwrap() - GREEN_LAG;
        assert!((left - 50.0).abs() < 3.0, "{left}");
    }

    #[test]
    fn cooldowns_far_off_their_teammates_turn_the_order_off() {
        let mut d = Dials::default();
        for x in [40.0, 170.0] {
            let mut u = Ult::default();
            u.see(0.0, Ring::Up);
            for i in 1..=40 {
                let t = f64::from(i) * 0.5;
                u.see(t, Ring::Down(t / 100.0 + EDGE));
            }
            d.spots.push(([x, 50.0, 14.0], 5, u));
        }
        d.mates = vec![Some(50.0), Some(50.0)];
        for s in &mut d.spots {
            s.2.cd.as_mut().unwrap().said = Some(50.0);
        }
        assert_eq!(d.mate(0, 2), Some(50.0));
        d.check_mates();
        assert_eq!(d.misfits, 2);
        assert_eq!(d.mate(0, 2), None);
        // and a fitting one doesn't
        let mut d2 = Dials::default();
        d2.spots.push(d.spots.remove(0));
        d2.spots[0].2.cd.as_mut().unwrap().said = Some(95.0);
        d2.spots[0].2.cd.as_mut().unwrap().checked = false;
        d2.mates = vec![Some(95.0)];
        d2.check_mates();
        assert_eq!(d2.misfits, 0);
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

    /// What each look of a strip finds (RS_ULT_RAW as for ult_recording; RS_ULT_W, RS_ULT_H: its size,
    /// else 560 × 140): the discs, and the dials shown after it.
    #[test]
    #[ignore]
    fn ult_discs() {
        let Some(file) = std::env::var_os("RS_ULT_RAW") else {
            return;
        };
        let all = std::fs::read(&file).unwrap();
        let num = |k: &str, d: usize| {
            std::env::var(k)
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(d)
        };
        let (w, h) = (num("RS_ULT_W", 560), num("RS_ULT_H", 140));
        let mut times_f = file.clone();
        times_f.push(".times");
        let times: Vec<f64> = std::fs::read_to_string(times_f)
            .map(|t| t.lines().filter_map(|l| l.trim().parse().ok()).collect())
            .unwrap_or_default();
        let mut d = Dials::default();
        let mut last = f64::MIN;
        for (i, px) in all.chunks_exact(w * h * 4).enumerate() {
            let t = times.get(i).copied().unwrap_or(i as f64);
            let cut = Cut { px, w, h };
            // as the app does: the whole band once a second, the dials in between (RS_ULT_SLOW: only
            // the look a second)
            if t - last >= 0.99 {
                last = t;
                d.look(&cut, 1440.0, t);
            } else if std::env::var_os("RS_ULT_SLOW").is_none() && d.fast_box().is_some() {
                d.see_sure(&cut, 0.0, 0.0, t);
            } else {
                continue;
            }
            let dials: Vec<String> = d
                .shown(t)
                .iter()
                .map(|(at, left)| {
                    let ring = match cut.ring(at[0], at[1], at[2]) {
                        Ring::Up => "up".to_string(),
                        Ring::Down(s) => format!("{s:.3}"),
                        Ring::Unknown => "?".to_string(),
                    };
                    format!(
                        "{:.0}:{ring} {}",
                        at[0],
                        left.map_or("-".into(), |l| format!("{l:.0}s"))
                    )
                })
                .collect();
            println!("{t:6.2} {}", dials.join("  "));
        }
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
        // the teammates' cooldowns by the time (RS_ULT_CANDS: lines "t c1 c2 …"), the latest before each look
        let cands: Vec<(f64, Vec<f64>)> = std::env::var("RS_ULT_CANDS")
            .ok()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .map(|t| {
                t.lines()
                    .filter_map(|l| {
                        let v: Vec<f64> = l
                            .split_whitespace()
                            .filter_map(|x| x.parse().ok())
                            .collect();
                        Some((*v.first()?, v[1..].to_vec()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        // per dial: when each cooldown began and ended, and what was said 5 s and 15 s in
        let mut was: Vec<Option<f64>> = vec![];
        let mut said: Vec<Vec<(f64, f64)>> = vec![];
        let (mut n_ok, mut n_all, mut worst) = (0, 0, 0.0f64);
        let mut spent = std::time::Duration::ZERO;
        for (i, px) in all.chunks_exact(w * h * 4).enumerate() {
            let t = times[i];
            let cut = Cut { px, w, h };
            if let Some(c) = cands.iter().rev().find(|c| c.0 <= t) {
                d.mates = c.1.iter().map(|&x| Some(x)).collect();
            }
            let at = std::time::Instant::now();
            let misfits = d.misfits;
            d.look(&cut, 1440.0, t);
            spent += at.elapsed();
            if d.misfits > misfits {
                println!("misfit {} at {t:.0}: {:?}", d.misfits, d.mates);
            }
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
                // used again right at its end (no green look between): the said end leaps
                let leap = matches!((left, said[k].last()), (Some(l), Some(p)) if t + l > p.1 + 15.0 && p.1 < t + 3.0);
                let left = if leap { &None } else { left };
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
        // (2026-12-15: 3058 of 3149, worst 5.1 s; with RS_ULT_CANDS taken from the dials' own cooldowns,
        // 16.12.: 3491 of 3661, worst 5.5 s – a number from the first look on)
        println!(
            "one look: {:.2} ms",
            spent.as_secs_f64() * 1000.0 / times.len() as f64
        );
        assert!(n_all > 0 && n_ok * 20 >= n_all * 19);
    }
}
