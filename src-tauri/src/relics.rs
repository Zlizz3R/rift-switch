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
/// Seconds from the plant in the middle (Butcher's Bridge) gone from the minimap to the next one:
/// measured 2026-12-08 57–60 s; the game shows a yellow hourglass for the last 2–3 s, which sets
/// the timer to PLANT_LAST.
pub const PLANT_BACK: f64 = 60.0;
const PLANT_LAST: f64 = 2.5;
/// Gone this long (s) before it counts as taken: a champion running over the spot hides it briefly.
const GONE_FOR: f64 = 2.0;
/// Two plus signs closer than this (minimap sizes) are the same spot.
const SAME: f64 = 0.035;
/// Seen at a spot this many looks in a row before it counts as a relic: something green passing by
/// (an icon, a ping) never gets a timer.
const CONFIRM: u32 = 4;
#[derive(Clone, Debug, PartialEq)]
enum State {
    Up,
    /// not seen since (game time); whether a champion's icon was by it meanwhile
    Gone(f64, bool),
    /// taken: back at (game time)
    Down(f64),
    /// its timer ran out and it is still not seen (hidden under an icon, or a slow respawn)
    Unknown,
}

#[derive(Default)]
pub struct Relics {
    /// spot, state, looks in a row it was seen (up to CONFIRM)
    spots: Vec<((f64, f64), State, u32)>,
    /// the plant's state, None until it was seen once (not every map has it)
    plant: Option<State>,
}

/// The four relics' spots on the minimap (measured 2026-12-08 on a 510 px minimap), in the order the
/// game's own Tab display lists their timers: blue outer, blue inner, red inner, red outer.
const SPOTS: [(f64, f64); 4] = [(0.376, 0.694), (0.459, 0.600), (0.588, 0.471), (0.694, 0.388)];
/// When each first appears (game time): the inner ones at 1:45, the outer ones at 2:30.
const FIRST: [f64; 4] = [150.0, 105.0, 105.0, 150.0];

impl Relics {
    /// The Howling Abyss: the four relics known from the start, counting down to their first spawn.
    pub fn aram() -> Self {
        Relics {
            spots: SPOTS.iter().zip(FIRST).map(|(&s, f)| (s, State::Down(f), CONFIRM)).collect(),
            plant: None,
        }
    }

    /// What the game's Tab display says for a relic (`slot` in its order): back in `left` seconds,
    /// or up when no time stands there. It sees what the minimap can't (taken in the fog).
    pub fn set_left(&mut self, slot: usize, now: f64, left: Option<f64>) {
        if let Some(s) = self.spots.get_mut(slot) {
            s.1 = match left {
                Some(l) if l > 0.5 => State::Down(now + l),
                _ => State::Up,
            };
            s.2 = CONFIRM;
        }
    }

    /// One look at the minimap at game time `now`: the plus signs found (0..1, y from the top) and
    /// whether a champion's icon is by a spot. A relic only counts as taken when it vanishes with a
    /// champion by it: in the fog of war the game hides the relic and draws no enemy there, so a
    /// relic gone with nobody by it is unknown, not taken (measured 2026-12-08: 30–150 ring pixels
    /// by every real pickup, 0 by every vanishing in the fog). `look` tells for a spot whether any of
    /// the plus's green is there (a plus half under an icon fails the shape test but is still up) and
    /// whether a champion is by it.
    pub fn update(&mut self, now: f64, found: &[(f64, f64)], look: impl Fn((f64, f64)) -> (bool, bool)) {
        let mut seen = vec![false; self.spots.len()];
        for &(x, y) in found {
            match self
                .spots
                .iter()
                .position(|((sx, sy), _, _)| (sx - x).abs() < SAME && (sy - y).abs() < SAME)
            {
                Some(i) if !seen[i] => {
                    seen[i] = true;
                    self.spots[i].1 = State::Up;
                    self.spots[i].2 = (self.spots[i].2 + 1).min(CONFIRM);
                }
                Some(_) => {}
                None => {
                    self.spots.push(((x, y), State::Up, 1));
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
            let (spot, mut st, n) = s;
            if !was_seen {
                st = match look(spot) {
                    (true, _) if n >= CONFIRM => State::Up,
                    (_, near) => Self::next(st, now, RELIC_BACK, near),
                };
            }
            self.spots.push((spot, st, n));
        }
    }

    /// A confirmed spot not seen in a look (`near`: a champion's icon by it now). Gone a while with a
    /// champion by it: taken; with nobody: unknown (the fog). A running timer keeps running.
    fn next(st: State, now: f64, back: f64, near: bool) -> State {
        match st {
            State::Up => State::Gone(now, near),
            // a champion still on it may just hide it: wait until the spot is clear
            State::Gone(at, _) if near => State::Gone(at, true),
            State::Gone(at, by) if now - at >= GONE_FOR => {
                if by { State::Down(at + back) } else { State::Unknown }
            }
            State::Down(back) if now > back + 5.0 => State::Unknown,
            s => s,
        }
    }

    /// One look at the plant's spot: its leaves seen or not, a champion's icon by it or not, the
    /// game's yellow hourglass there (the plant is back in a moment) or not.
    pub fn update_plant(&mut self, now: f64, seen: bool, near: bool, hourglass: bool) {
        self.plant = if seen {
            Some(State::Up)
        } else if hourglass && self.plant.is_some() {
            match self.plant.take() {
                Some(State::Down(back)) if back <= now + PLANT_LAST => Some(State::Down(back)),
                _ => Some(State::Down(now + PLANT_LAST)),
            }
        } else {
            self.plant.take().map(|st| Self::next(st, now, PLANT_BACK, near))
        };
    }

    /// The running timers, as timers.rs lists them: [{ "heal": true, "x", "y", "until" }].
    pub fn list(&self, now: f64) -> Vec<Value> {
        self.spots
            .iter()
            .filter_map(|((x, y), st, _)| match st {
                State::Down(back) if *back > now => {
                    Some(json!({ "heal": true, "x": x, "y": y, "until": back }))
                }
                _ => None,
            })
            .chain(match self.plant {
                Some(State::Down(back)) if back > now => {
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

/// Where the game's relic timers stand with Tab held, as a share of the interface unit: a strip at the
/// top of the screen, centred, `TAB_W` wide and `TAB_H` high (measured 2026-12-08: four times
/// "1:32 0:47 | 0:47 1:32", 80 px apart on a 1440 px high screen).
pub const TAB_W: f64 = 0.26;
pub const TAB_H: f64 = 0.03;

/// The times read in that strip: (slot 0..4 in the game's order, seconds left). `words` are the
/// reader's words with their middle's x in the strip, `w` the strip's width.
pub fn tab_times(words: &[(f64, String)], w: f64) -> Vec<(usize, f64)> {
    words
        .iter()
        .filter_map(|(cx, text)| {
            let t: String = text.chars().filter(|c| !c.is_whitespace()).collect();
            let (m, s) = t.split_once(':')?;
            let (m, s): (u32, u32) = (m.parse().ok()?, s.parse().ok()?);
            if s >= 60 || s.to_string().len() > 2 || m > 9 {
                return None;
            }
            let f = cx / w;
            let slot = if f < 0.29 { 0 } else if f < 0.5 { 1 } else if f < 0.71 { 2 } else { 3 };
            Some((slot, f64::from(m * 60 + s)))
        })
        .collect()
}

/// A champion's icon by a spot (0..1, y from the top): its ring's team blue or red in a square
/// ~ 10 % of the map wide (an icon's ring is ~ 200 such pixels at 510 px, the lane's dashes few).
pub fn champ_near(px: &[u8], size: usize, (fx, fy): (f64, f64)) -> bool {
    let s = size as f64;
    let r = (0.051 * s) as i64;
    let (cx, cy) = ((fx * s) as i64, (fy * s) as i64);
    let mut n = 0u32;
    for y in (cy - r).max(0)..=(cy + r).min(size as i64 - 1) {
        for x in (cx - r).max(0)..=(cx + r).min(size as i64 - 1) {
            let i = (y as usize * size + x as usize) * 4;
            if i + 2 >= px.len() {
                continue;
            }
            let (b, g, rr) = (i32::from(px[i]), i32::from(px[i + 1]), i32::from(px[i + 2]));
            if (b > rr + 70 && b > 170) || (rr > b + 80 && rr > 170 && g < 110) {
                n += 1;
            }
        }
    }
    f64::from(n) >= (8.0 * (s / 510.0).powi(2)).max(3.0)
}
/// Any of the relic plus's green in a small square at a spot (0..1): `find_plus` wants its whole
/// shape, which an icon lying half over it breaks.
pub fn green_at(px: &[u8], size: usize, spot: (f64, f64)) -> bool {
    count_at(px, size, spot, 0.016, |b, g, r| g > 150 && g > r + 25 && g > b + 50 && r > 90)
        >= ((size as f64 / 510.0).powi(2) * 5.0).max(3.0) as u32
}

/// The game's yellow hourglass at the plant's spot: the plant is back in 2–3 s (measured ~ 100
/// such pixels at 510 px, at least 31 half under a label; the timer label's own rim gives < 11).
pub fn plant_hourglass(px: &[u8], size: usize) -> bool {
    f64::from(count_at(px, size, PLANT, 0.035, |b, g, r| r > 200 && g > 170 && b < 110))
        >= (20.0 * (size as f64 / 510.0).powi(2)).max(5.0)
}

/// Pixels in a square around a spot (half side `half` of the map) that pass `test(b, g, r)`.
fn count_at(px: &[u8], size: usize, (fx, fy): (f64, f64), half: f64, test: impl Fn(i32, i32, i32) -> bool) -> u32 {
    let s = size as f64;
    let r = (half * s).ceil() as i64;
    let (cx, cy) = ((fx * s) as i64, (fy * s) as i64);
    let mut n = 0;
    for y in (cy - r).max(0)..=(cy + r).min(size as i64 - 1) {
        for x in (cx - r).max(0)..=(cx + r).min(size as i64 - 1) {
            let i = (y as usize * size + x as usize) * 4;
            if i + 2 < px.len() && test(i32::from(px[i]), i32::from(px[i + 1]), i32::from(px[i + 2])) {
                n += 1;
            }
        }
    }
    n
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
        r.update(5.0, &[(0.5, 0.5)], |_| (false, true));
        r.update(6.0, &[], |_| (false, true));
        r.update(9.0, &[], |_| (false, true));
        assert!(r.list(9.0).is_empty());
        // the relics: seen four looks in a row
        for t in [7.0, 8.0, 9.0, 10.0] {
            r.update(t, &[a, (0.37, 0.68)], |_| (false, true));
        }
        assert!(r.list(10.0).is_empty());
        // gone for a second: a champion over it, no timer yet
        r.update(11.0, &[(0.37, 0.68)], |_| (false, true));
        assert!(r.list(11.0).is_empty());
        r.update(12.0, &[(0.371, 0.681)], |_| (false, true));
        assert!(r.list(12.0).is_empty());
        // two seconds gone, the champion off it: taken (the time counts from the first look without it)
        r.update(13.0, &[(0.371, 0.681)], |_| (false, false));
        let l = r.list(13.0);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0]["until"], json!(11.0 + RELIC_BACK));
        assert_eq!(l[0]["x"], json!(0.68));
        // seen again early: it was only hidden
        r.update(20.0, &[a, (0.37, 0.68)], |_| (false, true));
        assert!(r.list(20.0).is_empty());
        // taken, then back on time
        r.update(30.0, &[(0.37, 0.68)], |_| (false, true));
        r.update(33.0, &[(0.37, 0.68)], |_| (false, false));
        assert_eq!(r.list(100.0).len(), 1);
        assert!(r.list(121.0).is_empty());
        r.update(121.0, &[a, (0.37, 0.68)], |_| (false, true));
        assert!(r.list(121.0).is_empty());
        // a champion standing on it: no timer while it stays
        r.update(130.0, &[(0.37, 0.68)], |_| (false, true));
        r.update(140.0, &[(0.37, 0.68)], |_| (false, true));
        assert!(r.list(140.0).is_empty());
        r.update(141.0, &[a, (0.37, 0.68)], |_| (false, false));
        // gone with nobody by it (the fog hides it): unknown, no timer
        r.update(150.0, &[(0.37, 0.68)], |_| (false, false));
        r.update(155.0, &[(0.37, 0.68)], |_| (false, false));
        assert!(r.list(155.0).is_empty());
    }

    /// A recorded game through the real code: RS_FRAMES = file of (u32 game second, u32 size, size²
    /// BGRA pixels) per look; prints every timer as it starts and ends.
    #[test]
    #[ignore]
    fn replay_frames() {
        let Some(f) = std::env::var_os("RS_FRAMES") else { return };
        let data = std::fs::read(f).unwrap();
        let (mut r, mut at, mut shown) = (Relics::aram(), 0usize, String::new());
        while at + 8 <= data.len() {
            let t = f64::from(u32::from_le_bytes(data[at..at + 4].try_into().unwrap()));
            let size = u32::from_le_bytes(data[at + 4..at + 8].try_into().unwrap()) as usize;
            let px = &data[at + 8..at + 8 + size * size * 4];
            at += 8 + size * size * 4;
            if in_colour(px, size) {
                r.update(t, &find_plus(px, size), |p| (green_at(px, size, p), champ_near(px, size, p)));
                r.update_plant(t, plant_seen(px, size), champ_near(px, size, PLANT), plant_hourglass(px, size));
            }
            let now: Vec<String> = r
                .list(t)
                .iter()
                .map(|x| format!("{}({:.2},{:.2})→{}", if x["plant"] == true { "plant" } else { "relic" },
                    x["x"].as_f64().unwrap(), x["y"].as_f64().unwrap(), x["until"]))
                .collect();
            let now = now.join(" ");
            if now != shown {
                println!("{t:>4}: {now}");
                shown = now;
            }
        }
    }

    #[test]
    fn the_tab_display_sets_the_relics() {
        // as read in a game (2026-12-08): a 374 px strip, "1:32 0:47 | 0:47 1:32"
        let words: Vec<(f64, String)> =
            [(95.0, "1:32"), (171.0, "0:47"), (251.0, "0:47"), (331.0, "1:32"), (200.0, "Gold")]
                .iter()
                .map(|(x, s)| (*x, s.to_string()))
                .collect();
        assert_eq!(tab_times(&words, 374.0), vec![(0, 92.0), (1, 47.0), (2, 47.0), (3, 92.0)]);
        // they set the relics' timers, even one the minimap never saw go (the fog)
        let mut r = Relics::aram();
        for (slot, s) in tab_times(&words, 374.0) {
            r.set_left(slot, 58.0, Some(s));
        }
        let l = r.list(58.0);
        assert_eq!(l.len(), 4);
        assert!(l.iter().any(|t| t["until"] == json!(105.0)));
        assert!(l.iter().any(|t| t["until"] == json!(150.0)));
    }

    #[test]
    fn the_plant_runs_60_seconds_or_to_its_hourglass() {
        let mut r = Relics::default();
        // never seen (a map without it): no timer however long it is missing
        r.update_plant(10.0, false, true, false);
        r.update_plant(20.0, false, true, false);
        assert!(r.list(20.0).is_empty());
        // seen, taken at 100 (as in the game: 4:11 → 5:08)
        r.update_plant(99.0, true, true, false);
        r.update_plant(100.0, false, true, false);
        r.update_plant(102.0, false, false, false);
        let l = r.list(102.0);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0]["plant"], true);
        assert_eq!(l[0]["until"], 160.0);
        // seen again early (it lay under an icon): the timer ends
        r.update_plant(110.0, true, true, false);
        assert!(r.list(110.0).is_empty());
        // the hourglass shows: back in 2.5 s, whatever the timer said
        r.update_plant(130.0, false, false, false);
        r.update_plant(133.0, false, false, false);
        r.update_plant(150.0, false, false, true);
        assert_eq!(r.list(150.0)[0]["until"], 152.5);
        r.update_plant(153.0, true, false, false);
        // gone with nobody by it (the fog hides it): unknown, no timer
        r.update_plant(111.0, false, false, false);
        r.update_plant(115.0, false, false, false);
        assert!(r.list(115.0).is_empty());
        // a champion by it later, still not there: still no timer (nobody saw when it was taken)
        r.update_plant(118.0, false, true, false);
        r.update_plant(121.0, false, true, false);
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
