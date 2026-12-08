//! Health relic timers on the Howling Abyss (ARAM, Mayhem): the game's Live Client Data API says
//! nothing about the relics, but the minimap shows each one as a small green plus. The timers'
//! window (timers.rs) has this module read the minimap's pixels once a second: where a plus was
//! seen, it remembers the spot; when it is gone for a moment, the relic was taken and is back after
//! RELIC_BACK seconds (measured in a Mayhem game 2026-12-08: gone 94 s at one second a look). A plus
//! seen again early – a champion's icon lay on it, nobody took it – ends the timer.
//! The timers' window is kept out of screen captures, so its own labels never hide a plus.
use super::*;

/// Seconds from a relic taken to the next one on its spot.
pub const RELIC_BACK: f64 = 90.0;
/// Seconds from the plant in the middle (Butcher's Bridge) taken to the next one: measured 2026-12-08,
/// taken at 1:40, back at 2:37; the game shows an hourglass for the last ~9 s.
pub const PLANT_BACK: f64 = 57.0;
/// Gone this long (s) before it counts as taken: a champion running over the spot hides it briefly.
const GONE_FOR: f64 = 2.0;
/// Two plus signs closer than this (minimap sizes) are the same spot.
const SAME: f64 = 0.035;
/// Seen at a spot this many looks in a row before it counts as a relic: something green passing by
/// (an icon, a ping) never gets a timer.
const CONFIRM: u32 = 4;
/// Ground darker than this share of its light when the relic was seen: fog of war (measured
/// 2026-12-08: ~ 120–145 lit, 50–65 in the fog, 80–100 with a champion's icon over it).
const FOG: f64 = 0.6;

#[derive(Clone, Debug, PartialEq)]
enum State {
    Up,
    /// not seen since (game time)
    Gone(f64),
    /// taken: back at (game time)
    Down(f64),
    /// its timer ran out and it is still not seen (hidden under an icon, or a slow respawn)
    Unknown,
}

#[derive(Default)]
pub struct Relics {
    /// spot, state, looks in a row it was seen (up to CONFIRM), how light its ground is when seen
    spots: Vec<((f64, f64), State, u32, f64)>,
    /// the plant's state and its ground's light, None until it was seen once (not every map has it)
    plant: Option<(State, f64)>,
}

impl Relics {
    /// One look at the minimap at game time `now`: the plus signs found (0..1, y from the top) and
    /// how light the ground is around a spot (fog of war darkens it: a relic in the fog isn't shown,
    /// which says nothing about whether it was taken).
    pub fn update(&mut self, now: f64, found: &[(f64, f64)], light: impl Fn((f64, f64)) -> f64) {
        let mut seen = vec![false; self.spots.len()];
        for &(x, y) in found {
            match self
                .spots
                .iter()
                .position(|((sx, sy), _, _, _)| (sx - x).abs() < SAME && (sy - y).abs() < SAME)
            {
                Some(i) if !seen[i] => {
                    seen[i] = true;
                    self.spots[i].1 = State::Up;
                    self.spots[i].2 = (self.spots[i].2 + 1).min(CONFIRM);
                    let l = light(self.spots[i].0);
                    self.spots[i].3 = 0.8 * self.spots[i].3 + 0.2 * l;
                }
                Some(_) => {}
                None => {
                    self.spots.push(((x, y), State::Up, 1, light((x, y))));
                    seen.push(true);
                }
            }
        }
        // not seen and never confirmed: forgotten (it was something passing by)
        let mut kept = vec![];
        for (s, was_seen) in std::mem::take(&mut self.spots).into_iter().zip(seen) {
            if was_seen || s.2 >= CONFIRM {
                kept.push((s, was_seen));
            }
        }
        for (s, was_seen) in kept {
            let (spot, mut st, n, lit) = s;
            if !was_seen {
                st = Self::unseen(st, now, RELIC_BACK, light(spot) < FOG * lit);
            }
            self.spots.push((spot, st, n, lit));
        }
    }

    /// A confirmed spot not seen in a look.
    fn next(st: State, now: f64, back: f64) -> State {
        match st {
            State::Up => State::Gone(now),
            State::Gone(at) if now - at >= GONE_FOR => State::Down(at + back),
            State::Down(back) if now > back + 5.0 => State::Unknown,
            s => s,
        }
    }

    /// Not seen in a look: in the fog a relic that was up (or just gone) is unknown – no timer –
    /// while a running timer keeps running; in sight it counts as taken.
    fn unseen(st: State, now: f64, back: f64, fog: bool) -> State {
        match st {
            State::Up | State::Gone(_) if fog => State::Unknown,
            s if fog => s,
            s => Self::next(s, now, back),
        }
    }

    /// One look at the plant's spot: its leaves seen or not, and how light its ground is.
    pub fn update_plant(&mut self, now: f64, seen: bool, light: f64) {
        self.plant = match self.plant.take() {
            _ if seen && light > 0.0 => {
                let lit = self.plant_lit().map_or(light, |l| 0.8 * l + 0.2 * light);
                Some((State::Up, lit))
            }
            Some((st, lit)) => Some((Self::unseen(st, now, PLANT_BACK, light < FOG * lit), lit)),
            None => None,
        };
    }

    fn plant_lit(&self) -> Option<f64> {
        self.plant.as_ref().map(|p| p.1)
    }

    /// The running timers, as timers.rs lists them: [{ "heal": true, "x", "y", "until" }].
    pub fn list(&self, now: f64) -> Vec<Value> {
        self.spots
            .iter()
            .filter_map(|((x, y), st, _, _)| match st {
                State::Down(back) if *back > now => {
                    Some(json!({ "heal": true, "x": x, "y": y, "until": back }))
                }
                _ => None,
            })
            .chain(match self.plant {
                Some((State::Down(back), _)) if back > now => {
                    Some(json!({ "heal": true, "plant": true, "x": PLANT.0, "y": PLANT.1, "until": back }))
                }
                _ => None,
            })
            .collect()
    }
}

/// The green plus signs in a picture of the minimap (BGRA rows, `size` × `size`): their centres as
/// 0..1. The plus is ~ 1.7 % of the map wide, light green (about 137, 180, 92); the corner badge at
/// the bottom left (a base's mark) and the plant below the lane's middle (it grows back on its own
/// clock, not a relic's) are left out.
/// Where the plant in the middle of the ARAM map sits on the minimap (measured on captures).
const PLANT: (f64, f64) = (0.548, 0.564);

/// How light the minimap's ground is around a spot (0..1, y from the top): the mean of its pixels'
/// channels in a square 8 % of the map wide.
pub fn light_at(px: &[u8], size: usize, (fx, fy): (f64, f64)) -> f64 {
    let s = size as f64;
    let r = (0.04 * s) as i64;
    let (cx, cy) = ((fx * s) as i64, (fy * s) as i64);
    let (mut sum, mut n) = (0u64, 0u64);
    for y in (cy - r).max(0)..=(cy + r).min(size as i64 - 1) {
        for x in (cx - r).max(0)..=(cx + r).min(size as i64 - 1) {
            let i = (y as usize * size + x as usize) * 4;
            if i + 2 < px.len() {
                sum += u64::from(px[i]) + u64::from(px[i + 1]) + u64::from(px[i + 2]);
                n += 3;
            }
        }
    }
    if n == 0 { 0.0 } else { sum as f64 / n as f64 }
}

/// The plant's spot on the minimap.
pub fn plant_spot() -> (f64, f64) {
    PLANT
}

/// Whether the minimap shows its colours: while the player dies the game greys the screen for a few
/// seconds (no team blue or red left at all), and then nothing green can be seen either – such a
/// look says nothing about the relics (measured 2026-12-08: ~ 12,000 such pixels alive, 0 then).
pub fn in_colour(px: &[u8], size: usize) -> bool {
    let n = px
        .chunks_exact(4)
        .filter(|p| {
            let (b, r) = (i32::from(p[0]), i32::from(p[2]));
            (b > r + 60 && b > 120) || (r > b + 60 && r > 120)
        })
        .count();
    n as f64 >= (size * size) as f64 * 0.002
}

/// The plant's leaves (pale green, ~ 4 % of the map wide) at its spot in a picture of the minimap.
pub fn plant_seen(px: &[u8], size: usize) -> bool {
    let s = size as f64;
    let r = (0.035 * s) as i64;
    let (cx, cy) = ((PLANT.0 * s) as i64, (PLANT.1 * s) as i64);
    let mut n = 0;
    for y in (cy - r).max(0)..=(cy + r).min(size as i64 - 1) {
        for x in (cx - r).max(0)..=(cx + r).min(size as i64 - 1) {
            let i = (y as usize * size + x as usize) * 4;
            if i + 2 >= px.len() {
                continue;
            }
            let (b, g, rr) = (px[i] as i32, px[i + 1] as i32, px[i + 2] as i32);
            if g > 140 && g > rr + 20 && g > b + 40 {
                n += 1;
            }
        }
    }
    f64::from(n) >= (15.0 * (s / 510.0).powi(2)).max(4.0)
}

pub fn find_plus(px: &[u8], size: usize) -> Vec<(f64, f64)> {
    let green = |i: usize| {
        let (b, g, r) = (px[i] as i32, px[i + 1] as i32, px[i + 2] as i32);
        g > 150 && g > r + 25 && g > b + 50 && r > 90
    };
    // the green pixels' connected patches (8 neighbours): a plus is a small one
    let mut mask: Vec<bool> = (0..size * size).map(|p| p * 4 + 2 < px.len() && green(p * 4)).collect();
    let most = ((size as f64) * 0.035).ceil() as usize;
    let min_px = ((size as f64 / 565.0).powi(2) * 5.0).max(3.0) as usize;
    let mut out = vec![];
    for start in 0..size * size {
        if !mask[start] {
            continue;
        }
        mask[start] = false;
        let mut todo = vec![start];
        let (mut n, mut sx, mut sy) = (0usize, 0usize, 0usize);
        let (mut x0, mut x1, mut y0, mut y1) = (size, 0, size, 0);
        while let Some(p) = todo.pop() {
            let (x, y) = (p % size, p / size);
            n += 1;
            sx += x;
            sy += y;
            x0 = x0.min(x);
            x1 = x1.max(x);
            y0 = y0.min(y);
            y1 = y1.max(y);
            for (dx, dy) in [(-1i64, -1i64), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                if nx < 0 || ny < 0 || nx >= size as i64 || ny >= size as i64 {
                    continue;
                }
                let q = ny as usize * size + nx as usize;
                if mask[q] {
                    mask[q] = false;
                    todo.push(q);
                }
            }
        }
        if n < min_px || x1 - x0 > most || y1 - y0 > most {
            continue;
        }
        // a plus: about as wide as high, its arms fill roughly half its box, its middle is green
        // (an icon's rim, a ring or a letter fails one of these)
        let (bw, bh) = ((x1 - x0 + 1) as f64, (y1 - y0 + 1) as f64);
        let fill = n as f64 / (bw * bh);
        let mid = ((y0 + y1) / 2) * size + (x0 + x1) / 2;
        let middle_green = mid * 4 + 2 < px.len() && green(mid * 4);
        if bw < 3.0 || bh < 3.0 || bw / bh > 1.5 || bh / bw > 1.5 || !(0.3..=0.75).contains(&fill) || !middle_green {
            continue;
        }
        let (fx, fy) = (sx as f64 / n as f64 / size as f64, sy as f64 / n as f64 / size as f64);
        let plant = (fx - PLANT.0).hypot(fy - PLANT.1) < 0.04;
        if !(fx < 0.12 && fy > 0.8) && !plant {
            out.push((fx, fy));
        }
    }
    out
}
/// The screen's pixels in a square (physical pixels): BGRA rows, None when it can't be read.
pub fn grab(x: i32, y: i32, size: i32) -> Option<Vec<u8>> {
    grab_rect(x, y, size, size)
}

/// The screen's pixels in a rectangle (physical pixels): BGRA rows, None when it can't be read.
pub fn grab_rect(x: i32, y: i32, w: i32, h: i32) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::*;
    if w <= 0 || h <= 0 {
        return None;
    }
    unsafe {
        let screen = GetDC(HWND::default());
        if screen.is_invalid() {
            return None;
        }
        let mem = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(mem, bmp);
        let ok = BitBlt(mem, 0, 0, w, h, screen, x, y, SRCCOPY).is_ok();
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut buf = vec![0u8; (w * h * 4) as usize];
        SelectObject(mem, old);
        let n = GetDIBits(
            mem,
            bmp,
            0,
            h as u32,
            Some(buf.as_mut_ptr().cast()),
            &mut bi,
            DIB_RGB_COLORS,
        );
        let _ = DeleteObject(bmp);
        let _ = DeleteDC(mem);
        ReleaseDC(HWND::default(), screen);
        (ok && n > 0).then_some(buf)
    }
}

/// Keeps a window out of screen captures (Windows 10 2004 and later; else nothing happens).
pub fn hide_from_capture(w: &WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE};
    // test copies with RS_CAPTURE_OK stay on screenshots (to check the overlays; a label may then
    // hide a plus that came back early)
    if test_mode() && std::env::var_os("RS_CAPTURE_OK").is_some() {
        return;
    }
    if let Ok(h) = w.hwnd() {
        unsafe {
            let _ = SetWindowDisplayAffinity(HWND(h.0 as _), WDA_EXCLUDEFROMCAPTURE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_relic_taken_runs_until_it_is_back() {
        let mut r = Relics::default();
        let a = (0.68, 0.37);
        // a green thing seen once and gone: forgotten, no timer
        r.update(5.0, &[(0.5, 0.5)], |_| 100.0);
        r.update(6.0, &[], |_| 100.0);
        r.update(9.0, &[], |_| 100.0);
        assert!(r.list(9.0).is_empty());
        // the relics: seen four looks in a row
        for t in [7.0, 8.0, 9.0, 10.0] {
            r.update(t, &[a, (0.37, 0.68)], |_| 100.0);
        }
        assert!(r.list(10.0).is_empty());
        // gone for a second: a champion over it, no timer yet
        r.update(11.0, &[(0.37, 0.68)], |_| 100.0);
        assert!(r.list(11.0).is_empty());
        r.update(12.0, &[(0.371, 0.681)], |_| 100.0);
        assert!(r.list(12.0).is_empty());
        // two seconds gone: taken (the time counts from the first look without it)
        r.update(13.0, &[(0.371, 0.681)], |_| 100.0);
        let l = r.list(13.0);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0]["until"], json!(11.0 + RELIC_BACK));
        assert_eq!(l[0]["x"], json!(0.68));
        // seen again early: it was only hidden
        r.update(20.0, &[a, (0.37, 0.68)], |_| 100.0);
        assert!(r.list(20.0).is_empty());
        // taken, then back on time
        r.update(30.0, &[(0.37, 0.68)], |_| 100.0);
        r.update(33.0, &[(0.37, 0.68)], |_| 100.0);
        assert_eq!(r.list(100.0).len(), 1);
        assert!(r.list(121.0).is_empty());
        r.update(121.0, &[a, (0.37, 0.68)], |_| 100.0);
        assert!(r.list(121.0).is_empty());
    }

    #[test]
    fn the_plant_runs_57_seconds() {
        let mut r = Relics::default();
        // never seen (a map without it): no timer however long it is missing
        r.update_plant(10.0, false, 100.0);
        r.update_plant(20.0, false, 100.0);
        assert!(r.list(20.0).is_empty());
        // seen, taken at 100 (as in the game: 4:11 → 5:08)
        r.update_plant(99.0, true, 100.0);
        r.update_plant(100.0, false, 100.0);
        r.update_plant(102.0, false, 100.0);
        let l = r.list(102.0);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0]["plant"], true);
        assert_eq!(l[0]["until"], 157.0);
        // seen again early (it lay under an icon): the timer ends
        r.update_plant(110.0, true, 100.0);
        assert!(r.list(110.0).is_empty());
        // gone while its ground lies in the fog (darker than 60 % of its light): unknown, no timer
        r.update_plant(111.0, false, 40.0);
        r.update_plant(115.0, false, 40.0);
        assert!(r.list(115.0).is_empty());
        // out of the fog and still not there: still no timer (nobody saw when it was taken)
        r.update_plant(118.0, false, 100.0);
        r.update_plant(121.0, false, 100.0);
        assert!(r.list(121.0).is_empty());
        // a picture with leaves at its spot is seen, an empty one not
        let size = 100;
        let mut px = vec![20u8; size * size * 4];
        assert!(!plant_seen(&px, size));
        for y in 54..58 {
            for x in 53..57 {
                let i = (y * size + x) * 4;
                px[i..i + 3].copy_from_slice(&[110, 200, 150]);
            }
        }
        assert!(plant_seen(&px, size));
    }

    #[test]
    fn the_plus_signs_are_found() {
        // a 100×100 picture: dark, one plus (5 px arms) at (30, 40), a big green patch, the corner badge
        let size = 100;
        let mut px = vec![20u8; size * size * 4];
        let mut put = |x: usize, y: usize| {
            let i = (y * size + x) * 4;
            px[i] = 92;
            px[i + 1] = 180;
            px[i + 2] = 137;
        };
        for d in 0..5 {
            put(28 + d, 40);
            put(30, 38 + d);
        }
        for y in 60..90 {
            for x in 60..90 {
                put(x, y);
            }
        }
        for d in 0..5 {
            put(4 + d, 90);
            put(6, 88 + d);
        }
        let f = find_plus(&px, size);
        assert_eq!(f.len(), 1, "{f:?}");
        assert!((f[0].0 - 0.30).abs() < 0.01 && (f[0].1 - 0.40).abs() < 0.01);
    }
}
