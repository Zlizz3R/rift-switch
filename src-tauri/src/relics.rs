//! Health relic timers on the Howling Abyss (ARAM, Mayhem). The game's Live Client Data API says
//! nothing about the relics; the only sure source is the game itself: with Tab held it lists the four
//! relics' timers at the top of the screen. The timers' window (timers.rs) reads that strip while Tab
//! is down and keeps each time running on the minimap after Tab is let go. Before that, the first
//! spawns are known (inner 1:45, outer 2:30).
//!
//! Reading the minimap's pixels instead (a relic's green plus gone = taken) was tried and taken out
//! on 2026-12-08: the fog of war, champion icons and pings fooled it again and again.
use super::*;

/// The four relics' spots on the minimap (measured 2026-12-08 on a 510 px minimap), in the order the
/// game's own Tab display lists their timers: blue outer, blue inner, red inner, red outer.
const SPOTS: [(f64, f64); 4] = [
    (0.376, 0.694),
    (0.459, 0.600),
    (0.588, 0.471),
    (0.694, 0.388),
];
/// When each first appears (game time): the inner ones at 1:45, the outer ones at 2:30.
const FIRST: [f64; 4] = [150.0, 105.0, 105.0, 150.0];

/// Each relic's time back (game time); one in the past is up, or unknown.
pub struct Relics {
    back: [f64; 4],
}

impl Relics {
    /// The Howling Abyss at the start: the four relics counting down to their first spawn.
    pub fn aram() -> Self {
        Relics { back: FIRST }
    }

    /// What the game's Tab display says for a relic (`slot` in its order): back in `left` seconds.
    pub fn set_left(&mut self, slot: usize, now: f64, left: f64) {
        if let Some(b) = self.back.get_mut(slot) {
            *b = now + left;
        }
    }

    /// The running timers, as timers.rs lists them: [{ "heal": true, "x", "y", "until" }].
    pub fn list(&self, now: f64) -> Vec<Value> {
        SPOTS
            .iter()
            .zip(self.back)
            .filter(|(_, back)| *back > now)
            .map(|((x, y), back)| json!({ "heal": true, "x": x, "y": y, "until": back }))
            .collect()
    }
}

/// Where the game's relic timers stand with Tab held, as a share of the interface unit: a strip at the
/// top of the screen, centred, `TAB_W` wide and `TAB_H` high (measured 2026-12-08: four times
/// "1:32 0:47 | 0:47 1:32", 80 px apart on a 1440 px high screen).
pub const TAB_W: f64 = 0.26;
pub const TAB_H: f64 = 0.03;

/// The times read in that strip: (slot 0..4 in the game's order, seconds left). `words` are the
/// reader's words with their middle's x in the strip, `w` the strip's width. Only "m:ss" counts,
/// and no relic is ever more than 2:30 away.
pub fn tab_times(words: &[(f64, String)], w: f64) -> Vec<(usize, f64)> {
    words
        .iter()
        .filter_map(|(cx, text)| {
            let t: String = text.chars().filter(|c| !c.is_whitespace()).collect();
            let (m, s) = t.split_once(':')?;
            if m.len() != 1 || s.len() != 2 || !t.chars().all(|c| c.is_ascii_digit() || c == ':') {
                return None;
            }
            let (m, s): (u32, u32) = (m.parse().ok()?, s.parse().ok()?);
            if s >= 60 || m * 60 + s > 150 {
                return None;
            }
            let f = cx / w;
            let slot = if f < 0.29 {
                0
            } else if f < 0.5 {
                1
            } else if f < 0.71 {
                2
            } else {
                3
            };
            Some((slot, f64::from(m * 60 + s)))
        })
        .collect()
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

/// Keeps a window out of screen captures (Windows 10 2004 and later; else nothing happens): the
/// windows whose spot is read off the screen (card letters, loading ranks) must not read themselves.
/// This also keeps them out of the player's own screenshots and streams.
pub fn hide_from_capture(w: &WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE,
    };
    // test copies with RS_CAPTURE_OK stay on screenshots (to check the overlays)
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
    fn the_first_spawns_count_down_from_the_start() {
        let r = Relics::aram();
        assert_eq!(r.list(10.0).len(), 4);
        // the inner ones are up at 1:45, the outer ones at 2:30
        assert_eq!(r.list(110.0).len(), 2);
        assert!(r.list(151.0).is_empty());
    }

    #[test]
    fn the_tab_display_sets_the_relics() {
        // as read in a game (2026-12-08): a 374 px strip, "1:32 0:47 | 0:47 1:32"
        let words: Vec<(f64, String)> = [
            (95.0, "1:32"),
            (171.0, "0:47"),
            (251.0, "0:47"),
            (331.0, "1:32"),
            (200.0, "Gold"),
        ]
        .iter()
        .map(|(x, s)| (*x, s.to_string()))
        .collect();
        assert_eq!(
            tab_times(&words, 374.0),
            vec![(0, 92.0), (1, 47.0), (2, 47.0), (3, 92.0)]
        );
        // a clock or other text in the strip is no relic time
        let other: Vec<(f64, String)> = [
            (95.0, "7:32"),
            (171.0, "12:05"),
            (251.0, "0:4"),
            (331.0, "a:12"),
        ]
        .iter()
        .map(|(x, s)| (*x, s.to_string()))
        .collect();
        assert!(tab_times(&other, 374.0).is_empty());
        // they set the relics' timers; one taken later reads uneven and lands on its own spot
        let mut r = Relics::aram();
        r.set_left(3, 400.0, 30.0);
        let l = r.list(400.0);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0]["until"], json!(430.0));
        assert_eq!(l[0]["x"], json!(0.694));
        assert!(r.list(431.0).is_empty());
    }
}
