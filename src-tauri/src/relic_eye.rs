//! What one picture of the minimap says at a relic's spot (or the plant's): the green plus there or
//! not, the spot in the fog of war or in sight, something over it (a champion's icon, the camera's
//! white frame, a ping) or not. Only the picture – what follows from it is relics.rs' job (the rules
//! of the ARAM relic timer, docs 2026-12-10).
//!
//! The numbers were measured on real minimaps of 510 px (2026-12-08, Butcher's Bridge, 1 look a
//! second) and scale with the map's size: the plus 7–12 green pixels in sight, 5–7 in the fog, none
//! when taken; the ground around a spot 140–170 bright in sight, 60–75 in the fog; a champion's
//! ring 30–300 team-blue or red pixels.

/// One spot in one picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    /// the plus (or the plant's leaves) there, also only partly
    pub plus: bool,
    /// the spot lies in the fog of war (the plus there is only the last known state)
    pub fog: bool,
    /// something lies over the spot: an icon, the camera frame's line, a ping
    pub occ: bool,
    /// what lies over it is only a ping (yellow or pink, no champion's ring, no label): no pickup
    /// under it
    pub ping: bool,
}

/// What kind of thing sits at a spot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thing {
    Relic,
    Plant,
}

/// A picture of the minimap: `size` × `size` BGRA pixels (rows from the top).
pub struct Map<'a> {
    pub px: &'a [u8],
    pub size: usize,
}

impl Map<'_> {
    /// The map's size against the measured 510 px (pixel counts scale with its square).
    fn area(&self) -> f64 {
        (self.size as f64 / 510.0).powi(2)
    }

    /// The pixels in a square around a spot (0..1, y from the top), half its side `half` of the map:
    /// calls `f(b, g, r)` for each.
    fn each(&self, (fx, fy): (f64, f64), half: f64, mut f: impl FnMut(i32, i32, i32)) {
        let s = self.size as f64;
        let r = (half * s).ceil() as i64;
        let (cx, cy) = ((fx * s) as i64, (fy * s) as i64);
        let last = self.size as i64 - 1;
        for y in (cy - r).max(0)..=(cy + r).min(last) {
            for x in (cx - r).max(0)..=(cx + r).min(last) {
                let i = (y as usize * self.size + x as usize) * 4;
                if i + 2 < self.px.len() {
                    f(
                        i32::from(self.px[i]),
                        i32::from(self.px[i + 1]),
                        i32::from(self.px[i + 2]),
                    );
                }
            }
        }
    }

    fn count(&self, spot: (f64, f64), half: f64, test: impl Fn(i32, i32, i32) -> bool) -> u32 {
        let mut n = 0;
        self.each(spot, half, |b, g, r| n += u32::from(test(b, g, r)));
        n
    }

    /// The white pixels in a square around a spot: how many, in how many rows, in how many columns.
    fn white(&self, (fx, fy): (f64, f64), half: f64) -> (u32, u32, u32) {
        let s = self.size as f64;
        let r = (half * s).ceil() as i64;
        let (cx, cy) = ((fx * s) as i64, (fy * s) as i64);
        let last = self.size as i64 - 1;
        let (mut n, mut rows) = (0u32, 0u32);
        let mut cols = vec![false; (2 * r + 1) as usize];
        for y in (cy - r).max(0)..=(cy + r).min(last) {
            let mut any = false;
            for x in (cx - r).max(0)..=(cx + r).min(last) {
                let i = (y as usize * self.size + x as usize) * 4;
                if i + 2 < self.px.len()
                    && self.px[i] > 215
                    && self.px[i + 1] > 215
                    && self.px[i + 2] > 215
                {
                    n += 1;
                    any = true;
                    cols[(x - cx + r) as usize] = true;
                }
            }
            rows += u32::from(any);
        }
        (n, rows, cols.iter().filter(|c| **c).count() as u32)
    }

    /// Whether the picture shows the game's colours: while the player is dead the game greys the
    /// screen (no team blue or red left at all) – such a picture says nothing (measured ~ 12,000 such
    /// pixels alive, none then). A shop or menu over the map leaves the same gap.
    pub fn valid(&self) -> bool {
        let n = self
            .px
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| {
                let (b, r) = (i32::from(p[0]), i32::from(p[2]));
                (b > r + 60 && b > 120) || (r > b + 60 && r > 120)
            })
            .count();
        self.size > 16 && n as f64 >= (self.size * self.size) as f64 * 0.002
    }

    /// The ground's brightness around a spot: the middle value of a square ~ 10 % of the map wide
    /// (an icon or the plus there moves the middle little).
    pub fn ground(&self, spot: (f64, f64)) -> u8 {
        let mut hist = [0u32; 256];
        let mut n = 0u32;
        self.each(spot, 0.051, |b, g, r| {
            let l = (299 * r + 587 * g + 114 * b) / 1000;
            hist[l.clamp(0, 255) as usize] += 1;
            n += 1;
        });
        let mut acc = 0;
        for (l, c) in hist.iter().enumerate() {
            acc += c;
            if acc * 2 >= n {
                return l as u8;
            }
        }
        0
    }

    /// The plus at a relic's spot: its light green (about 137, 180, 92), any of it – a plus half
    /// under an icon still counts. The square is a little larger than the plus: the spots are
    /// measured to ~ 0.5 % of the map.
    fn relic_plus(&self, spot: (f64, f64)) -> bool {
        let n = self.count(spot, 0.02, |b, g, r| {
            g > 150 && g > r + 25 && g > b + 50 && r > 90
        });
        f64::from(n) >= (5.0 * self.area()).max(3.0)
    }

    /// The plant's leaves at its spot (pale green, ~ 4 % of the map wide).
    fn plant_leaves(&self, spot: (f64, f64)) -> bool {
        let n = self.count(spot, 0.035, |b, g, r| g > 140 && g > r + 20 && g > b + 40);
        f64::from(n) >= (15.0 * self.area()).max(4.0)
    }

    /// The game's yellow hourglass at the plant's spot: it is back in 2–3 s (measured ~ 100 such
    /// pixels at 510 px).
    pub fn hourglass(&self, spot: (f64, f64)) -> bool {
        let n = self.count(spot, 0.035, |b, g, r| r > 200 && g > 170 && b < 110);
        f64::from(n) >= (20.0 * self.area()).max(5.0)
    }

    /// Something over a spot: a champion icon's team ring (blue or red) near it, a white blob (a
    /// label), a yellow ping right on it or a pink one near it (the danger ping's triangle: 170–225
    /// such pixels at 510 px; four ARAM games without pings had none – 2026-12-11, where pings on
    /// the relics had read as pickups). Minion dots count too – when in doubt, covered: the rules
    /// then wait instead of seeing a pickup. The camera frame's white line is no cover: 1–2 px, the
    /// plus stays plain to see beside it (recorded 2026-12-10).
    fn covered(&self, spot: (f64, f64), thing: Thing) -> (bool, bool) {
        let (ring, white, ping, pink) = self.cover_counts(spot, thing);
        let a = self.area();
        let icon = f64::from(ring) >= (8.0 * a).max(3.0) || f64::from(white) >= (4.0 * a).max(2.0);
        let pinged =
            f64::from(ping) >= (4.0 * a).max(2.0) || f64::from(pink) >= (24.0 * a).max(6.0);
        (icon || pinged, pinged && !icon)
    }

    /// What `covered` counts at a spot: team ring pixels, white label pixels, yellow ping pixels,
    /// pink ping pixels.
    pub fn cover_counts(&self, spot: (f64, f64), thing: Thing) -> (u32, u32, u32, u32) {
        let team =
            |b: i32, g: i32, r: i32| (b > r + 70 && b > 170) || (r > b + 80 && r > 170 && g < 110);
        let ring = if thing == Thing::Plant {
            self.count(spot, 0.06, team)
        } else {
            self.ring_over(spot, team)
        };
        // white: only a patch with height and width (a label's digits: 11 × 10 px at 510), never a
        // line (the camera frame: 1–3 px one way)
        let (white, rows, cols) = self.white(spot, 0.014);
        let thick = (4.0 * (self.size as f64 / 510.0)).max(2.0);
        let white = if f64::from(rows) >= thick && f64::from(cols) >= thick {
            white
        } else {
            0
        };
        // the plant's own hourglass is yellow: no ping test there
        let ping = if thing == Thing::Plant {
            0
        } else {
            self.count(spot, 0.014, |b, g, r| r > 200 && g > 170 && b < 110)
        };
        let half = if thing == Thing::Plant { 0.06 } else { 0.045 };
        let pink = self.count(spot, half, |b, g, r| {
            r > 180 && b > 140 && r - g > 80 && b - g > 50
        });
        (ring, white, ping, pink)
    }

    /// Team-coloured pixels that put a relic's spot under an icon: their count, or 0 when the icon(s)
    /// only stand beside it. Under an icon means its ring goes round the spot (seen from the spot,
    /// ring pixels in nearly every direction within an icon's width) or runs right over the plus.
    /// Champions standing near the middle relics – nearly always in ARAM – had kept a free spot
    /// "covered" for minutes, the plus gone in plain sight never timed (user 2026-12-15; recorded
    /// 2026-12-10: 100 s with the spot free, icons 10–20 px beside it).
    fn ring_over(&self, (fx, fy): (f64, f64), team: impl Fn(i32, i32, i32) -> bool) -> u32 {
        let s = self.size as f64;
        // an icon is ~ 40 px wide at 510: from any spot under one its ring lies within ~ 30 px in
        // all directions but the far side's (and the recording keeps 0.06 of the map round a spot)
        let reach = REC_HALF * s;
        let near = (0.013 * s).max(2.0);
        let (cx, cy) = (fx * s, fy * s);
        let r = reach.ceil() as i64;
        let last = self.size as i64 - 1;
        let (mut n, mut close, mut sectors) = (0u32, 0u32, 0u16);
        for y in (cy as i64 - r).max(0)..=(cy as i64 + r).min(last) {
            for x in (cx as i64 - r).max(0)..=(cx as i64 + r).min(last) {
                let (dx, dy) = (x as f64 + 0.5 - cx, y as f64 + 0.5 - cy);
                let d = dx.hypot(dy);
                if d > reach {
                    continue;
                }
                let i = (y as usize * self.size + x as usize) * 4;
                let Some(p) = self.px.get(i..i + 3) else {
                    continue;
                };
                if !team(i32::from(p[0]), i32::from(p[1]), i32::from(p[2])) {
                    continue;
                }
                n += 1;
                close += u32::from(d <= near);
                let k = ((dy.atan2(dx) / std::f64::consts::TAU + 1.0) * 16.0) as usize % 16;
                sectors |= 1 << k;
            }
        }
        let round = sectors.count_ones() >= SECTORS;
        if f64::from(close) >= (2.0 * self.area()).max(2.0) || round {
            n
        } else {
            0
        }
    }

    /// One spot. `lit` is the ground's brightness this spot shows in sight (relics.rs learns it per
    /// spot): darker than 2/3 of that is the fog. Something over the spot is never the fog: an ally's
    /// icon gives sight there, an enemy's shows only in sight – and the icons' dark faces pull the
    /// ground down (recorded 2026-12-10 on Koeshin's Crossing: a fight on a relic looked like fog).
    pub fn look(&self, spot: (f64, f64), thing: Thing, lit: f64) -> Look {
        let plus = match thing {
            Thing::Relic => self.relic_plus(spot),
            Thing::Plant => self.plant_leaves(spot),
        };
        let (occ, ping) = self.covered(spot, thing);
        Look {
            plus,
            fog: !occ && f64::from(self.ground(spot)) < lit * FOG,
            occ,
            ping,
        }
    }
}

/// The fog: the ground darker than this share of its brightness in sight (measured 60–75 against
/// 140–170).
pub const FOG: f64 = 0.66;
/// Of 16 directions round a relic's spot, team ring in at least this many: an icon over it (from a
/// spot under an icon's edge its far side lies out of reach in 2–3).
const SECTORS: u32 = 12;
/// The ground's brightness in sight before a spot was seen lit (the measured low end).
pub const LIT: f64 = 140.0;

/// A recording of the minimap around the relics, to teach and test the detection (setting
/// "relicRec"): `relic-rec/<time>.rsr.gz` in the data folder. Records, little-endian:
///  "RSR1" once, then
///  b'M' u16 len, JSON {"map", "mode"}
///  b'P' f32 game time, u16 map size, u16 side, u8 n, n × side² BGRA – the squares around the spots
///  b'F' f32 game time, u16 map size, size² BGRA – the whole minimap, every 5 s
///  b'T' f32 game time, u8 slot, f32 seconds – a time read in the Tab strip
///  b'C' f32 game time, u16 len, UTF-8 – a new line in the chat as read (since 2026-12-11: pings of
///       the relics there say their times – a truth like the Tab strip's)
///  b'H' f32 game time, u16 width, u16 height, width × height BGRA – the chat's new lines as seen
/// About 70 MB a game; nothing leaves the PC.
pub struct Rec {
    out: flate2::write::GzEncoder<std::fs::File>,
    whole_at: f64,
}

/// The squares recorded around each spot: half their side as a share of the map (a champion's icon
/// near the spot stays in it).
pub const REC_HALF: f64 = 0.06;

/// The chat while a recording runs: spells.rs reads it, the recording's loop (timers.rs) writes what
/// it put here – records ready to write.
static CHAT: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());
static CHAT_WANTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A recording runs and wants the chat.
pub fn chat_wanted() -> bool {
    CHAT_WANTED.load(std::sync::atomic::Ordering::SeqCst)
}

fn chat_push(rec: &[u8]) {
    let mut q = CHAT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    // a recording's loop that stopped looking: no more than 8 MB wait
    if chat_wanted() && q.len() + rec.len() <= 8 << 20 {
        q.extend_from_slice(rec);
    }
}

/// A new line in the chat, as read, at game time `t`.
pub fn chat_line(t: f64, line: &str) {
    let text = &line.as_bytes()[..line.len().min(1000)];
    let mut b = vec![b'C'];
    b.extend_from_slice(&(t as f32).to_le_bytes());
    b.extend_from_slice(&(text.len() as u16).to_le_bytes());
    b.extend_from_slice(text);
    chat_push(&b);
}

/// The chat's new lines as seen (BGRA, `w` × `h`).
pub fn chat_picture(t: f64, w: usize, h: usize, px: &[u8]) {
    if w == 0 || h == 0 || w > 4000 || h > 2000 || px.len() != w * h * 4 {
        return;
    }
    let mut b = vec![b'H'];
    b.extend_from_slice(&(t as f32).to_le_bytes());
    b.extend_from_slice(&(w as u16).to_le_bytes());
    b.extend_from_slice(&(h as u16).to_le_bytes());
    b.extend_from_slice(px);
    chat_push(&b);
}

impl Rec {
    /// What the chat reader put aside since the last call, into the file.
    pub fn chat(&mut self) {
        use std::io::Write;
        let q = std::mem::take(
            &mut *CHAT
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
        if !q.is_empty() {
            let _ = self.out.write_all(&q);
        }
    }

    pub fn start(map: i64, mode: &str) -> Option<Rec> {
        use std::io::Write;
        let dir = crate::DATA.get()?.join("relic-rec");
        std::fs::create_dir_all(&dir).ok()?;
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let file = std::fs::File::create(dir.join(format!("{secs}-map{map}.rsr.gz"))).ok()?;
        let mut out = flate2::write::GzEncoder::new(file, flate2::Compression::fast());
        let meta = serde_json::json!({ "map": map, "mode": mode }).to_string();
        out.write_all(b"RSR1").ok()?;
        out.write_all(b"M").ok()?;
        out.write_all(&(meta.len() as u16).to_le_bytes()).ok()?;
        out.write_all(meta.as_bytes()).ok()?;
        CHAT.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
        CHAT_WANTED.store(true, std::sync::atomic::Ordering::SeqCst);
        Some(Rec {
            out,
            whole_at: f64::MIN,
        })
    }

    /// One picture: the squares around `spots`, and the whole map every 5 s.
    pub fn frame(&mut self, t: f64, map: &Map, spots: &[(f64, f64)]) {
        use std::io::Write;
        let size = map.size;
        let half = (REC_HALF * size as f64).round() as i64;
        let side = (2 * half + 1) as usize;
        let mut buf = Vec::with_capacity(9 + spots.len() * side * side * 4);
        buf.push(b'P');
        buf.extend_from_slice(&(t as f32).to_le_bytes());
        buf.extend_from_slice(&(size as u16).to_le_bytes());
        buf.extend_from_slice(&(side as u16).to_le_bytes());
        buf.push(spots.len() as u8);
        for &(fx, fy) in spots {
            let (cx, cy) = ((fx * size as f64) as i64, (fy * size as f64) as i64);
            for y in cy - half..=cy + half {
                for x in cx - half..=cx + half {
                    let i = (y * size as i64 + x) * 4;
                    if x >= 0 && y >= 0 && (x as usize) < size && (y as usize) < size {
                        buf.extend_from_slice(&map.px[i as usize..i as usize + 4]);
                    } else {
                        buf.extend_from_slice(&[0, 0, 0, 0]);
                    }
                }
            }
        }
        let _ = self.out.write_all(&buf);
        if t - self.whole_at >= 5.0 {
            self.whole_at = t;
            let mut head = vec![b'F'];
            head.extend_from_slice(&(t as f32).to_le_bytes());
            head.extend_from_slice(&(size as u16).to_le_bytes());
            let _ = self.out.write_all(&head);
            let _ = self.out.write_all(map.px);
        }
    }

    /// A time read in the Tab strip (the truth the detection is checked against).
    pub fn tab(&mut self, t: f64, slot: usize, secs: f64) {
        use std::io::Write;
        let mut b = vec![b'T'];
        b.extend_from_slice(&(t as f32).to_le_bytes());
        b.push(slot as u8);
        b.extend_from_slice(&(secs as f32).to_le_bytes());
        let _ = self.out.write_all(&b);
    }
}

impl Drop for Rec {
    fn drop(&mut self) {
        CHAT_WANTED.store(false, std::sync::atomic::Ordering::SeqCst);
        self.chat();
        let _ = self.out.try_finish();
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// The chat's records as the recording gets them: a line, then its picture
    #[test]
    fn chat_records_for_a_recording() {
        CHAT_WANTED.store(true, std::sync::atomic::Ordering::SeqCst);
        chat_line(83.5, "01:23 Someone (Ahri): Nami Flash");
        chat_picture(83.5, 3, 2, &[7u8; 24]);
        chat_picture(83.5, 3, 2, &[7u8; 5]); // not 3 × 2 pixels: left out
        CHAT_WANTED.store(false, std::sync::atomic::Ordering::SeqCst);
        chat_line(90.0, "no recording: none");
        let q = std::mem::take(&mut *CHAT.lock().unwrap());
        assert_eq!(q[0], b'C');
        assert_eq!(f32::from_le_bytes(q[1..5].try_into().unwrap()), 83.5);
        let n = u16::from_le_bytes([q[5], q[6]]) as usize;
        assert_eq!(&q[7..7 + n], b"01:23 Someone (Ahri): Nami Flash");
        let h = &q[7 + n..];
        assert_eq!(
            (
                h[0],
                u16::from_le_bytes([h[5], h[6]]),
                u16::from_le_bytes([h[7], h[8]])
            ),
            (b'H', 3, 2)
        );
        assert_eq!(h.len(), 9 + 24);
    }

    /// A test minimap: `size` px of a ground of brightness `l`, with things painted on.
    pub struct Paint {
        pub size: usize,
        pub px: Vec<u8>,
    }
    impl Paint {
        pub fn new(size: usize, l: u8) -> Self {
            Paint {
                size,
                px: [l, l, l, 255].repeat(size * size),
            }
        }
        /// a filled square of colour (b, g, r) at a spot, half side `half` (share of the map)
        pub fn square(&mut self, (fx, fy): (f64, f64), half: f64, bgr: (u8, u8, u8)) -> &mut Self {
            let s = self.size as f64;
            let r = (half * s).round() as i64;
            let (cx, cy) = ((fx * s) as i64, (fy * s) as i64);
            for y in (cy - r).max(0)..=(cy + r).min(self.size as i64 - 1) {
                for x in (cx - r).max(0)..=(cx + r).min(self.size as i64 - 1) {
                    let i = (y as usize * self.size + x as usize) * 4;
                    self.px[i..i + 3].copy_from_slice(&[bgr.0, bgr.1, bgr.2]);
                }
            }
            self
        }
        /// the relic's plus: two light green bars
        pub fn plus(&mut self, (fx, fy): (f64, f64)) -> &mut Self {
            let s = self.size as f64;
            let (cx, cy) = ((fx * s) as i64, (fy * s) as i64);
            let arm = (0.008 * s).round() as i64;
            let w = (0.002 * s).round().max(1.0) as i64;
            for d in -arm..=arm {
                for t in -w..=w {
                    for (x, y) in [(cx + d, cy + t), (cx + t, cy + d)] {
                        let i = (y as usize * self.size + x as usize) * 4;
                        self.px[i..i + 3].copy_from_slice(&[92, 180, 137]);
                    }
                }
            }
            self
        }
        /// some team colour left and right on the map (the picture is "in colour")
        pub fn colours(&mut self) -> &mut Self {
            self.square((0.1, 0.9), 0.05, (230, 120, 20))
                .square((0.9, 0.1), 0.05, (20, 40, 230))
        }
        pub fn map(&self) -> Map<'_> {
            Map {
                px: &self.px,
                size: self.size,
            }
        }
    }

    const AT: (f64, f64) = (0.459, 0.600);

    #[test]
    fn the_plus_is_seen_in_sight_and_in_the_fog() {
        for size in [255, 510, 700] {
            let mut p = Paint::new(size, 160);
            p.colours().plus(AT);
            assert_eq!(
                p.map().look(AT, Thing::Relic, LIT),
                Look {
                    plus: true,
                    fog: false,
                    occ: false,
                    ping: false
                },
                "{size} px"
            );
            // the fog darkens the ground; the plus stays
            let mut p = Paint::new(size, 65);
            p.plus(AT);
            assert_eq!(
                p.map().look(AT, Thing::Relic, 160.0),
                Look {
                    plus: true,
                    fog: true,
                    occ: false,
                    ping: false
                }
            );
            // taken: no green
            assert!(!Paint::new(size, 160).map().look(AT, Thing::Relic, LIT).plus);
        }
    }

    #[test]
    fn an_icon_or_the_camera_frame_covers_a_spot() {
        // a champion's icon: blue ring around a face, right on the plus
        let mut p = Paint::new(510, 160);
        p.square(AT, 0.035, (240, 140, 40))
            .square(AT, 0.028, (90, 110, 130));
        let l = p.map().look(AT, Thing::Relic, LIT);
        assert!(l.occ && !l.plus);
        // an enemy's red ring a little off the spot, the plus half seen beside it
        let mut p = Paint::new(510, 160);
        p.plus(AT).square((AT.0 + 0.03, AT.1), 0.02, (40, 40, 220));
        let l = p.map().look(AT, Thing::Relic, LIT);
        assert!(l.occ && l.plus);
        // the camera frame's white line across the plus: no cover, the plus still seen
        let mut p = Paint::new(510, 160);
        p.plus(AT);
        for i in -14..=14 {
            p.square((AT.0 + f64::from(i) / 510.0, AT.1), 0.0, (255, 255, 255));
        }
        let l = p.map().look(AT, Thing::Relic, LIT);
        assert!(!l.occ && l.plus);
        // a white blob on it (a label): covered
        let mut p = Paint::new(510, 160);
        p.square(AT, 0.008, (255, 255, 255));
        assert!(p.map().look(AT, Thing::Relic, LIT).occ);
        // a free spot: nothing over it
        assert!(!Paint::new(510, 160).map().look(AT, Thing::Relic, LIT).occ);
        // the danger ping's pink triangle (255, 105, 222) over the plus: covered, not taken
        let mut p = Paint::new(510, 160);
        p.square(AT, 0.012, (222, 105, 255));
        let l = p.map().look(AT, Thing::Relic, LIT);
        assert!(l.occ && l.ping && !l.plus);
        // a ping on a champion's icon: the icon counts
        p.square((AT.0 + 0.03, AT.1), 0.02, (40, 40, 220));
        let l = p.map().look(AT, Thing::Relic, LIT);
        assert!(l.occ && !l.ping);
        // a pale pink ground is no cover
        let mut p = Paint::new(510, 160);
        p.square(AT, 0.04, (225, 190, 235));
        assert!(!p.map().look(AT, Thing::Relic, LIT).occ);
    }

    #[test]
    fn a_grey_map_says_nothing() {
        let mut p = Paint::new(300, 120);
        assert!(!p.map().valid());
        p.colours();
        assert!(p.map().valid());
    }

    #[test]
    fn the_plant_and_its_hourglass() {
        let at = (0.548, 0.564);
        let mut p = Paint::new(510, 160);
        p.square(at, 0.012, (70, 200, 120));
        assert!(p.map().look(at, Thing::Plant, LIT).plus);
        // the relic test would not take its leaves for a plus elsewhere
        assert!(!p.map().look(AT, Thing::Relic, LIT).plus);
        let mut p = Paint::new(510, 160);
        p.square(at, 0.01, (60, 200, 240));
        assert!(p.map().hourglass(at));
        assert!(
            !p.map().look(at, Thing::Plant, LIT).occ,
            "its own yellow is no ping"
        );
    }
}
