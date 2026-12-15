//! The own team's summoner spells off League's scoreboard (Tab held): the game draws each ally's running
//! cooldown on the spell's picture as a clock – two white hands from its middle, one at 12 o'clock, one
//! going round clockwise; what it has passed is bright, the rest dark (seen on recordings, 2026-12-14).
//! The hand's angle is the share of the cooldown that is over. The enemies' spells show none.
//! The overlay (overlay.rs) knows where the board is and who stands in which row; the cooldowns
//! themselves are kept in spells.rs. Nothing is sent to the game.
use crate::overlay::{Board, LINE_DX, ROW, ROW0};

/// The spells' middles from the line between the teams (blue's column, red's), the first and the second
/// one's from the row's middle, and half a picture – in game heights (5120×1440 recordings).
const X: [f64; 2] = [-0.4775, 0.0210];
const Y: [f64; 2] = [-0.0082, 0.0168];
const HALF: f64 = 0.0115;
/// How far off the middle may be (the board's place is read a few pixels off)
const OFF: f64 = 0.005;

/// The brightest a ray of the dark part is (most of the recordings' are 40–70)
const DARK: f64 = 100.0;

/// What a spell's picture shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dial {
    /// no clock on it
    Up,
    /// the share of the cooldown that is over (0–1)
    Down(f64),
    /// a clock that can't be read: the hands lie on each other (just used, nearly back)
    Unclear,
}

/// A picture cut off the screen: BGRA rows.
pub struct Cut<'a> {
    pub px: &'a [u8],
    pub w: usize,
    pub h: usize,
}

impl Cut<'_> {
    /// How dark or bright the weakest colour of a pixel is: white is the only one with all three high.
    fn white(&self, x: f64, y: f64) -> f64 {
        let (x, y) = (x.round(), y.round());
        if x < 0.0 || y < 0.0 || x >= self.w as f64 || y >= self.h as f64 {
            return 0.0;
        }
        let i = (y as usize * self.w + x as usize) * 4;
        self.px
            .get(i..i + 3)
            .map_or(0.0, |p| f64::from(p[0].min(p[1]).min(p[2])))
    }

    /// The share of a hand from the middle (`cx`, `cy`) to the picture's edge at `deg` (clockwise from
    /// 12) that is white.
    fn hand(&self, cx: f64, cy: f64, half: f64, deg: f64) -> f64 {
        let (s, c) = deg.to_radians().sin_cos();
        let len = half / s.abs().max(c.abs());
        let n = len.floor().max(4.0) as usize;
        let hit = (1..n)
            .filter(|i| {
                let r = len * *i as f64 / n as f64;
                self.white(cx + s * r, cy - c * r) >= 165.0
            })
            .count();
        hit as f64 / (n - 1) as f64
    }

    /// How bright the picture is along a ray (the mean of its pixels' three colours).
    fn light(&self, cx: f64, cy: f64, half: f64, deg: f64) -> f64 {
        let (s, c) = deg.to_radians().sin_cos();
        let len = half / s.abs().max(c.abs());
        let mut sum = 0.0;
        for i in 4..10 {
            let r = len * f64::from(i) / 10.0;
            let (x, y) = ((cx + s * r).round(), (cy - c * r).round());
            let at = (y.max(0.0) as usize * self.w + x.max(0.0) as usize) * 4;
            sum += self
                .px
                .get(at..at + 3)
                .map_or(0.0, |p| p.iter().map(|v| f64::from(*v)).sum::<f64>() / 3.0);
        }
        sum / 6.0
    }

    /// The clock on the picture whose middle is about at (`x`, `y`).
    pub fn dial(&self, x: f64, y: f64, u: f64) -> Dial {
        let (half, off) = (HALF * u, (OFF * u).round().max(2.0) as i32);
        let mut best = (0.0, 0.0);
        let mut upright = false;
        for dx in -off..=off {
            let cx = x + f64::from(dx);
            for dy in -off..=off {
                let cy = y + f64::from(dy);
                let up = self.hand(cx, cy, half * 0.95, 0.0);
                // (the hand is a line: white left and right of it too is a white picture)
                if up < 0.85
                    || self.hand(cx - 3.0, cy, half * 0.95, 0.0) > 0.3
                    || self.hand(cx + 3.0, cy, half * 0.95, 0.0) > 0.5
                {
                    continue;
                }
                upright = true;
                for d in 10..=350 {
                    let deg = f64::from(d);
                    let line = self.hand(cx, cy, half * 0.95, deg);
                    if line < 0.7 {
                        continue;
                    }
                    // everything it has not passed yet is dark
                    let lit = (1..36)
                        .map(|k| f64::from(k) * 10.0)
                        .filter(|r| *r > deg + 8.0 && *r < 352.0)
                        .any(|r| self.light(cx, cy, half, r) > DARK);
                    if lit {
                        continue;
                    }
                    // bright on the side it has passed, dark on the other
                    let edge =
                        self.light(cx, cy, half, deg - 14.0) - self.light(cx, cy, half, deg + 14.0);
                    if edge < 15.0 && (24.0..336.0).contains(&deg) {
                        continue;
                    }
                    let at = line + up * 0.1 + (edge / 200.0).clamp(0.0, 0.4);
                    if at > best.0 {
                        best = (at, deg);
                    }
                }
            }
        }
        match (upright, best.0 >= 0.85) {
            (false, _) => Dial::Up,
            (true, true) => Dial::Down(best.1 / 360.0),
            (true, false) => Dial::Unclear,
        }
    }
}

/// The spells' column of a team: (left, top, width, height) in the game's client area, `w` wide.
pub fn column(b: &Board, blue: bool, w: i32, u: f64) -> (i32, i32, i32, i32) {
    let (x, top) = middle(b, blue, w, u, 0, 0);
    let pad = HALF + 2.0 * OFF;
    (
        (x - pad * u) as i32,
        (top - pad * u) as i32,
        (2.0 * pad * u).ceil() as i32,
        ((4.0 * ROW + Y[1] - Y[0] + 2.0 * pad) * u).ceil() as i32,
    )
}

fn middle(b: &Board, blue: bool, w: i32, u: f64, row: usize, spell: usize) -> (f64, f64) {
    (
        f64::from(w) / 2.0 + f64::from(b.dx) + (LINE_DX + X[usize::from(!blue)]) * u,
        f64::from(b.dy) + (ROW0 + row as f64 * ROW + Y[spell]) * u,
    )
}

/// The own team's dials on the board now: (the player's Riot ID, the two spells). `game`: the game's
/// client area on the screen.
pub fn read(game: (i32, i32, i32, i32), b: &Board, blue: bool) -> Vec<(String, [Dial; 2])> {
    let (left, top, w, h) = game;
    let u = crate::overlay::board_unit(w, h);
    let (x0, y0, cw, ch) = column(b, blue, w, u);
    let Some(px) = crate::screen::grab_rect(left + x0, top + y0, cw, ch) else {
        return vec![];
    };
    let cut = Cut {
        px: &px,
        w: cw as usize,
        h: ch as usize,
    };
    let ids = if blue { &b.blue } else { &b.red };
    ids.iter()
        .enumerate()
        .filter_map(|(row, id)| {
            let dial = |k| {
                let (x, y) = middle(b, blue, w, u, row, k);
                cut.dial(x - f64::from(x0), y - f64::from(y0), u)
            };
            Some((id.clone()?, [dial(0), dial(1)]))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture 33 pixels wide with the clock at `deg` (None: without one), drawn as the game does.
    fn spell(deg: Option<f64>) -> Vec<u8> {
        let (n, c) = (49usize, 24.0);
        let mut px = vec![20u8; n * n * 4];
        for y in 0..n {
            for x in 0..n {
                let (dx, dy) = (x as f64 - c, y as f64 - c);
                if dx.abs() > 16.0 || dy.abs() > 16.0 {
                    continue;
                }
                let at = dx.atan2(-dy).to_degrees().rem_euclid(360.0);
                let dark = deg.is_some_and(|d| at > d);
                let p = &mut px[(y * n + x) * 4..][..3];
                p.copy_from_slice(if dark { &[50, 50, 30] } else { &[60, 200, 220] });
            }
        }
        for d in deg.into_iter().flat_map(|d| [0.0, d]) {
            let (s, k) = f64::to_radians(d).sin_cos();
            let len = 16.0 / s.abs().max(k.abs());
            for i in 0..=64 {
                let r = len * f64::from(i) / 64.0;
                let (x, y) = ((c + s * r).round() as usize, (c - k * r).round() as usize);
                px[(y * n + x) * 4..][..3].fill(250);
            }
        }
        px
    }

    #[test]
    fn the_clock_on_a_spell() {
        let look = |deg| {
            let px = spell(deg);
            let cut = Cut {
                px: &px,
                w: 49,
                h: 49,
            };
            // (the middle known a few pixels off)
            cut.dial(26.0, 21.0, 1440.0)
        };
        assert_eq!(look(None), Dial::Up);
        for deg in [30.0, 90.0, 135.0, 200.0, 290.0, 340.0] {
            let Dial::Down(p) = look(Some(deg)) else {
                panic!("{deg}: {:?}", look(Some(deg)))
            };
            assert!(
                (p * 360.0 - deg).abs() <= 4.0,
                "{deg} read as {}",
                p * 360.0
            );
        }
        assert_eq!(look(Some(1.0)), Dial::Unclear);
    }

    /// The spells' columns cut out of recordings of 5120×1440 (both teams' side by side, 60×560 each
    /// from 1840 and 2560, 400): RS_TAB_RAW=folder, RS_TAB_SCALE=0.75 for a 1080 high picture
    /// (cargo test tab_recordings -- --ignored --nocapture).
    #[test]
    #[ignore]
    fn tab_recordings() {
        let Some(dir) = std::env::var_os("RS_TAB_RAW") else {
            return;
        };
        let k: f64 = std::env::var("RS_TAB_SCALE")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(1.0);
        let b = Board::default();
        for f in std::fs::read_dir(dir).unwrap().flatten() {
            let all = std::fs::read(f.path()).unwrap();
            println!(
                "{:?} {} pictures",
                f.file_name(),
                all.len() / (120 * 560 * 4)
            );
            for (n, big) in all.as_chunks::<{ 120 * 560 * 4 }>().0.iter().enumerate() {
                let (w, h) = ((120.0 * k) as usize, (560.0 * k) as usize);
                let mut px = vec![0u8; w * h * 4];
                for y in 0..h {
                    for x in 0..w {
                        // (the whitest of the pixels it stands for: the hands stay lines)
                        let span =
                            |v: usize| (v as f64 / k) as usize..((v + 1) as f64 / k) as usize;
                        let best = span(y)
                            .flat_map(|by| span(x).map(move |bx| (by * 120 + bx) * 4))
                            .max_by_key(|i| big[*i..i + 3].iter().min())
                            .unwrap();
                        px[(y * w + x) * 4..][..4].copy_from_slice(&big[best..best + 4]);
                    }
                }
                let cut = Cut { px: &px, w, h };
                let mut line = String::new();
                let mut any = 0;
                for blue in [true, false] {
                    for row in 0..5 {
                        for s in 0..2 {
                            let (x, y) = middle(&b, blue, 5120, 1440.0, row, s);
                            let x = x - if blue { 1840.0 } else { 2500.0 };
                            let d = cut.dial(x * k, (y - 400.0) * k, 1440.0 * k);
                            line += &match d {
                                Dial::Up => "  . ".to_string(),
                                Dial::Unclear => "  ? ".to_string(),
                                Dial::Down(p) => {
                                    any += 1;
                                    format!("{:>3} ", (p * 100.0).round())
                                }
                            };
                        }
                        line.push('|');
                    }
                    line.push_str("   ");
                }
                if any > 0 {
                    println!("{n:>4} {line}");
                }
            }
        }
    }
}
