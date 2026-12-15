//! The red and blue buff camps off the minimap: when one was slain, and how long its wisp lies there.
//! The game reports no buff kills; its Tab strip has their times, but only while Tab is held. On the
//! minimap the camp's orange icon goes the moment it is slain **in sight**; in the fog it stays (an
//! enemy's kill) and goes when sight comes back – then nobody knows the time, and none is shown (the
//! Tab strip may still tell it). From the second drake on a slain buff leaves a red or blue wisp for
//! 60 seconds; picked up, it is gone from the map.
//!
//! Measured on the 19 recordings of 2026-12-11/12 (510 px, ~2 looks a second): the icon 58 orange
//! pixels (± 8 × ± 5 px), the wisp ~ 215 deep red or blue ones (9 px around), the ground 50–60
//! bright in the fog (20–30 under the Elemental Rift's dark) and 90–150 in sight. All of it scales
//! with the map's size.
use crate::relic_eye::Map;
use serde_json::{json, Value};

/// The four camps: the icon's and the wisp's middle (0..1 of the map, y from the top) and whether
/// its buff is the blue one. The order of the Tab strip's buff boxes.
struct Spot {
    icon: (f64, f64),
    wisp: (f64, f64),
    blue: bool,
}
const fn at(x: f64, y: f64) -> (f64, f64) {
    (x / 510.0, y / 510.0)
}
const SPOTS: [Spot; 4] = [
    Spot {
        icon: at(131.2, 238.7),
        wisp: at(133.2, 240.7),
        blue: true,
    },
    Spot {
        icon: at(268.6, 374.9),
        wisp: at(265.9, 372.6),
        blue: false,
    },
    Spot {
        icon: at(243.2, 136.2),
        wisp: at(243.1, 136.8),
        blue: false,
    },
    Spot {
        icon: at(379.4, 273.5),
        wisp: at(377.9, 270.9),
        blue: true,
    },
];

/// A buff camp is back 5 minutes after it was slain, in Swiftplay 30 seconds sooner (Riot's support
/// page and the wiki, read 2026-12-14).
const BACK: f64 = 300.0;
const SWIFT_BACK: f64 = 270.0;
/// Not in the last 3 minutes: the game shows its own time on the minimap then.
const OWN_TIMER: f64 = 180.0;
/// The buff's wisp: once the Elemental Rift is there (from the second drake slain on) red and blue
/// are Draconic, and one slain leaves its buff as a wisp at the camp for 60 seconds – an ally walking
/// over it takes it (patch 14.1, still so in 26.01 by the wiki, read 2026-12-11).
const WISP_FOR: f64 = 60.0;

/// What one picture shows at a camp.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Seen {
    what: What,
    /// the ground around the icon is in sight (not in the fog)
    lit: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    /// the camp's icon
    Icon,
    /// a part of it, the rest under something
    Part,
    /// the buff's wisp
    Wisp,
    /// plain ground where the icon would be
    Free,
    /// something over it (a champion's icon), or a picture that says nothing
    Covered,
}

struct Px {
    r: i32,
    g: i32,
    b: i32,
}
impl Px {
    fn lum(&self) -> i32 {
        (299 * self.r + 587 * self.g + 114 * self.b) / 1000
    }
    fn sat(&self) -> i32 {
        self.r.max(self.g).max(self.b) - self.r.min(self.g).min(self.b)
    }
    /// as bright as the ground is, in sight or in the fog
    fn ground(&self) -> bool {
        (18..200).contains(&self.lum())
    }
    /// the bare floor's colour
    fn floor(&self, rift: bool) -> bool {
        if rift {
            self.sat() < 110
        } else {
            self.sat() < 70 && (self.r - self.g).abs() < 20 && self.b < self.g + 6
        }
    }
    /// the camp icon's orange
    fn orange(&self) -> bool {
        self.r > 130
            && self.g > 50
            && self.r - self.b > 70
            && self.r - self.g > 35
            && self.g - self.b > 15
    }
    fn wisp(&self, blue: bool) -> bool {
        if blue {
            self.b > 120 && self.r < 60 && self.g < 100 && self.b - self.g > 70
        } else {
            self.r > 130 && self.g < 60 && self.b < 60
        }
    }
    fn far(&self, o: &Px) -> bool {
        (self.r - o.r)
            .abs()
            .max((self.g - o.g).abs())
            .max((self.b - o.b).abs())
            > 24
    }
}

fn px(m: &Map, x: i64, y: i64) -> Px {
    let last = m.size as i64 - 1;
    let i = (y.clamp(0, last) as usize * m.size + x.clamp(0, last) as usize) * 4;
    let p = m.px.get(i..i + 3).unwrap_or(&[0, 0, 0]);
    Px {
        r: i32::from(p[2]),
        g: i32::from(p[1]),
        b: i32::from(p[0]),
    }
}

/// The longest run of `true`.
fn run(v: impl Iterator<Item = bool>) -> usize {
    let (mut best, mut n) = (0, 0);
    for x in v {
        n = if x { n + 1 } else { 0 };
        best = best.max(n);
    }
    best
}

/// `rift`: the Elemental Rift is there – its ground may have any colour, before it is olive.
fn look(m: &Map, s: &Spot, rift: bool) -> Seen {
    let size = m.size as f64;
    let k = size / 510.0;
    let area = k * k;
    let mid = |p: (f64, f64)| ((p.0 * size) as i64, (p.1 * size) as i64);
    let long = |n: f64| (n * k).round() as i64;
    // the icon's box: its orange, and the rows and columns of plain ground in it
    let (cx, cy) = mid(s.icon);
    let (hx, hy) = (long(8.0), long(6.0));
    let (w, h) = ((2 * hx + 1) as usize, (2 * hy + 1) as usize);
    let mut orange = 0;
    let mut plain = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            let (gx, gy) = (cx - hx + x as i64, cy - hy + y as i64);
            let p = px(m, gx, gy);
            let o = p.orange();
            orange += i32::from(o);
            plain[y * w + x] = !o && p.ground() && p.floor(rift) && !p.far(&px(m, gx + 1, gy));
        }
    }
    let most = |n: usize, of: usize| n as f64 >= of as f64 * 0.85;
    let cols = run((0..w).map(|x| most((0..h).filter(|y| plain[y * w + x]).count(), h)));
    let rows = run((0..h).map(|y| most((0..w).filter(|x| plain[y * w + x]).count(), w)));
    let bare = cols.max(rows) as f64 >= 6.0 * k;
    // around it: the ground's brightness, orange that is a face's, the walls' black (the game's end
    // and menus have none)
    let (near, far) = (long(8.0), long(15.0));
    let mut ground: Vec<i32> = vec![];
    let (mut face, mut black, mut all) = (0, 0, 0);
    for y in -far..=far {
        for x in -far..=far {
            let d = x * x + y * y;
            let p = px(m, cx + x, cy + y);
            all += 1;
            black += i32::from(p.r.max(p.g).max(p.b) < 16);
            if d < near * near || d > far * far {
                continue;
            }
            if x.abs() > hx || y.abs() > hy {
                face += i32::from(p.orange());
            }
            if p.sat() < 90 && p.ground() {
                ground.push(p.lum());
            }
        }
    }
    ground.sort_unstable();
    let lit = ground.len() as f64 >= 20.0 * area
        && ground.get(ground.len() * 7 / 10).is_some_and(|&l| l > 75);
    // the wisp: its deep colour around its middle
    let (cx, cy) = mid(s.wisp);
    let r = long(9.0);
    let mut wisp = 0;
    for y in -r..=r {
        for x in -r..=r {
            if x * x + y * y <= r * r {
                wisp += i32::from(px(m, cx + x, cy + y).wisp(s.blue));
            }
        }
    }
    let orange = f64::from(orange);
    let what = if f64::from(wisp) >= 60.0 * area {
        What::Wisp
    } else if (42.0 * area..80.0 * area).contains(&orange) && f64::from(face) < 10.0 * area {
        What::Icon
    } else if bare && f64::from(black) >= f64::from(all) * 0.08 {
        What::Free
    } else if orange >= 12.0 * area {
        What::Part
    } else {
        What::Covered
    };
    Seen { what, lit }
}

#[derive(Clone, Copy, Debug, Default)]
struct Camp {
    /// the icon was there when the camp was last seen
    up: bool,
    /// its icon was seen since it came (not only back by its time): only then its going is a kill
    real: bool,
    /// the last look with the icon
    icon: f64,
    /// the ground around the icon in sight: since when, and the last look so
    sight: Option<(f64, f64)>,
    /// that run as it was at the last look with the icon (sight a moment later starts a new run, which
    /// hid that the icon had stood in sight: recordings 2026-12-15)
    icon_sight: Option<(f64, f64)>,
    /// since when something has covered the icon wholly
    cover: Option<f64>,
    /// looks where it was not seen whole: the first and the last in a row
    part: Option<(f64, f64)>,
    /// the looks in a row with the icon gone: how many, the first's time
    gone: (u8, f64),
    /// the camp is back then (None: not known)
    back: Option<f64>,
    /// the wisp lies there
    wisp: bool,
    /// the first of the looks in a row without the wisp
    no_wisp: Option<f64>,
}

#[derive(Default)]
pub struct Buffs {
    camps: [Camp; 4],
    swift: bool,
}

/// The icon comes back up to this long after its time (the kill is known to a second or so).
const BACK_LATE: f64 = 2.5;
/// How long an icon must have been in sight before its going is a kill: sight coming back takes the
/// icon of a camp slain earlier within half a second (recordings: ≤ 0.5 s there, ≥ 1.5 s at a kill).
const IN_SIGHT: f64 = 1.0;
/// Looks in the fog (or with nothing over the icon) for longer than this end such a run: the jungler
/// steps away before the last hit.
const SIGHT_GAP: f64 = 1.6;
/// Something over the icon for at least this long, the camp gone after it: slain under it (the
/// second: with the rift there and no wisp left – someone crossing an empty camp: ≤ 2.7 s). Much
/// longer is no fight.
const FOUGHT: (f64, f64) = (2.5, 3.5);
const FOUGHT_MOST: f64 = 30.0;
/// The wisp at most this long after the icon's last look: seen dying now.
const WISP_NOW: f64 = 1.5;
/// A champion half over the icon for at least this long, then the wisp (or bare ground): slain there
/// (someone only walking up to an empty camp: ≤ 2.3 s in the recordings, then bare ground).
const BESIDE: (f64, f64) = (2.0, 4.0);

impl Buffs {
    /// Whether it is a Swiftplay game.
    pub fn swift(&mut self, on: bool) {
        self.swift = on;
    }

    fn back(&self) -> f64 {
        if self.swift {
            SWIFT_BACK
        } else {
            BACK
        }
    }

    /// One picture of the minimap at game time `at`. `rift`: the Elemental Rift is there (a slain
    /// buff leaves a wisp).
    pub fn look(&mut self, at: f64, m: &Map, rift: bool) {
        if !m.valid() {
            return;
        }
        let seen = SPOTS.each_ref().map(|s| look(m, s, rift));
        self.take(at, &seen, rift);
    }

    fn take(&mut self, at: f64, seen: &[Seen; 4], rift: bool) {
        // three camps or more bare at once, all just there: the map is gone, not the camps
        let bare = |(c, s): (&Camp, &Seen)| c.up && s.what == What::Free && at - c.icon < 1.5;
        if self.camps.iter().zip(seen).filter(|x| bare(*x)).count() > 2 {
            for c in &mut self.camps {
                *c = Camp {
                    back: c.back,
                    ..Camp::default()
                };
            }
            return;
        }
        let after = self.back();
        for (c, s) in self.camps.iter_mut().zip(seen) {
            c.take(at, *s, rift, after);
        }
    }

    /// A time read in the Tab strip: `secs` left at `at`.
    pub fn tab(&mut self, camp: usize, at: f64, secs: f64) {
        self.camps[camp].back = Some(at + secs);
    }

    /// The timers at `now`: at a camp with its wisp ("obj": "wisp") only the time that stays, else
    /// the time until it is back ("obj": "buff").
    pub fn list(&self, now: f64) -> Vec<Value> {
        let mut out = vec![];
        for (c, s) in self.camps.iter().zip(&SPOTS) {
            let Some(back) = c.back else { continue };
            let gone = back - self.back() + WISP_FOR;
            if c.wisp && now < gone {
                let (x, y) = s.wisp;
                out.push(json!({ "obj": "wisp", "x": x, "y": y, "until": gone, "blue": s.blue }));
            } else if back > now + OWN_TIMER {
                let (x, y) = s.icon;
                out.push(json!({ "obj": "buff", "x": x, "y": y, "until": back, "blue": s.blue }));
            }
        }
        out
    }
}

impl Camp {
    /// `after`: how long after the kill the camp is back.
    fn take(&mut self, at: f64, mut seen: Seen, rift: bool, after: f64) {
        // (before the rift nothing leaves a wisp: a face's red or blue)
        if !rift && seen.what == What::Wisp {
            seen.what = What::Covered;
        }
        // back by its time, perhaps with the jungler already over it
        if let Some(b) = self.back.filter(|b| *b <= at) {
            if self.up {
                self.back = None;
            } else {
                *self = Camp {
                    up: true,
                    real: false,
                    icon: b + BACK_LATE,
                    ..Camp::default()
                };
            }
        }
        let longer = |run: Option<(f64, f64)>| match run {
            Some((from, last)) if at - last <= SIGHT_GAP => Some((from, at)),
            _ => Some((at, at)),
        };
        if self.up && seen.lit {
            self.sight = longer(self.sight);
        }
        if self.up && matches!(seen.what, What::Part | What::Covered) {
            self.part = longer(self.part);
        }
        match seen.what {
            What::Icon | What::Part => {
                if seen.what == What::Icon && !self.up {
                    *self = Camp {
                        up: true,
                        real: true,
                        // (a time off Tab may be there before the icon goes: a kill in the fog)
                        back: self.back.filter(|b| *b > at + 1.0),
                        ..Camp::default()
                    };
                }
                if self.up {
                    self.icon = at;
                    self.icon_sight = self.sight;
                    self.real = true;
                    (self.gone.0, self.cover) = (0, None);
                }
            }
            What::Covered => {
                if self.up {
                    self.cover.get_or_insert(at);
                }
            }
            // (its icon may come a moment after its time)
            What::Free if self.up && at < self.icon => {}
            What::Free | What::Wisp => {
                let wisp = seen.what == What::Wisp;
                if self.up {
                    if self.gone.0 == 0 {
                        self.gone.1 = at;
                    }
                    self.gone.0 += 1;
                    if self.gone.0 < if wisp { 2 } else { 3 } {
                        return;
                    }
                    let first = self.gone.1;
                    // (a time off Tab is there already: that kill's, exact)
                    if self.back.is_none() {
                        self.back = self.slain(first, wisp, rift).map(|t| t + after);
                    }
                    self.up = false;
                    self.wisp = wisp;
                } else if self.wisp {
                    if wisp {
                        self.no_wisp = None;
                    } else if self.no_wisp.is_some() {
                        self.wisp = false;
                    } else {
                        self.no_wisp = Some(at);
                    }
                }
            }
        }
    }

    /// When the camp was slain: its icon last seen at `icon`, first gone at `gone`, with the buff's
    /// wisp there or not. None: not known (slain in the fog, seen only now).
    fn slain(&self, gone: f64, wisp: bool, rift: bool) -> Option<f64> {
        let held = |run: Option<(f64, f64)>, till: f64, least: f64| {
            run.is_some_and(|(from, last)| till - from >= least && till - last <= SIGHT_GAP)
        };
        let least = if rift && !wisp { FOUGHT.1 } else { FOUGHT.0 };
        let fought =
            self.cover.is_some_and(|c| gone - c >= least) && gone - self.icon < FOUGHT_MOST;
        let beside = held(self.part, gone, if wisp { BESIDE.0 } else { BESIDE.1 });
        let seen = held(self.icon_sight, self.icon, IN_SIGHT);
        // the wisp right after the icon: its death was seen now, though the ring around the camp may
        // still read as fog (sight in the camp alone: recordings 2026-12-15) – unless sight had only just
        // come, which shows an old kill's wisp
        let came = self.icon_sight.is_some_and(|(from, last)| {
            self.icon - from < IN_SIGHT && self.icon - last <= SIGHT_GAP
        });
        let wisp_now = wisp && gone - self.icon <= WISP_NOW && !came && self.cover.is_none();
        // with the rift there a kill in plain sight leaves its wisp: bare ground is an old kill
        // back only by its time and never seen since: an earlier time was wrong, not a kill now (a wrong
        // kill made the next one, 5 minutes later, recordings 2026-12-15)
        let known = (self.real || fought)
            && (fought || seen || beside || wisp_now)
            && gone - self.icon < FOUGHT_MOST;
        known.then(|| {
            if gone - self.icon <= 2.0 {
                (self.icon + gone) / 2.0
            } else {
                // covered in between: the jungler leaves a second or so after the kill
                (gone - 1.0).max(self.icon)
            }
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// looks from `from` to `to`, two a second, at camp `c` (the others say nothing)
    fn feed(b: &mut Buffs, c: usize, from: f64, to: f64, what: What, lit: bool, rift: bool) {
        for i in 0..=((to - from) * 2.0) as i32 {
            let mut seen = [Seen {
                what: What::Covered,
                lit: false,
            }; 4];
            seen[c] = Seen { what, lit };
            b.take(from + f64::from(i) / 2.0, &seen, rift);
        }
    }
    fn shown(b: &Buffs, now: f64) -> Vec<(String, f64)> {
        b.list(now)
            .iter()
            .map(|t| {
                (
                    t["obj"].as_str().unwrap().to_string(),
                    t["until"].as_f64().unwrap(),
                )
            })
            .collect()
    }

    #[test]
    fn an_icon_going_in_sight_is_a_kill() {
        let mut b = Buffs::default();
        feed(&mut b, 0, 100.0, 105.0, What::Icon, true, false);
        feed(&mut b, 0, 105.5, 107.0, What::Free, true, false);
        assert_eq!(shown(&b, 107.0), vec![("buff".into(), 405.25)]);
        // its last three minutes are the game's own timer's
        assert!(shown(&b, 230.0).is_empty());
        // back, slain again under the jungler's icon
        feed(&mut b, 0, 404.0, 410.0, What::Icon, false, false);
        feed(&mut b, 0, 410.5, 420.0, What::Covered, true, false);
        feed(&mut b, 0, 420.5, 422.0, What::Free, true, false);
        assert_eq!(shown(&b, 422.0), vec![("buff".into(), 719.5)]);
    }

    #[test]
    fn an_icon_going_with_the_fog_is_an_old_kill() {
        let mut b = Buffs::default();
        feed(&mut b, 1, 100.0, 120.0, What::Icon, false, false);
        feed(&mut b, 1, 120.5, 121.0, What::Icon, true, false);
        feed(&mut b, 1, 121.5, 125.0, What::Free, true, false);
        assert!(shown(&b, 125.0).is_empty());
        // Tab knows it: its time stays, also when the icon goes later
        let mut b = Buffs::default();
        feed(&mut b, 1, 100.0, 120.0, What::Icon, true, false);
        b.tab(1, 120.0, 290.0);
        feed(&mut b, 1, 120.5, 125.0, What::Free, true, false);
        assert_eq!(shown(&b, 125.0), vec![("buff".into(), 410.0)]);
    }

    #[test]
    fn a_wisp_has_its_own_time_until_it_is_taken() {
        let mut b = Buffs::default();
        feed(&mut b, 2, 700.0, 705.0, What::Icon, true, true);
        feed(&mut b, 2, 705.5, 710.0, What::Wisp, true, true);
        // only the wisp's minute, not the camp's time too
        assert_eq!(shown(&b, 710.0), vec![("wisp".into(), 765.25)]);
        // an ally walks over it: gone, the camp's time shows
        feed(&mut b, 2, 710.5, 713.0, What::Covered, true, true);
        assert_eq!(shown(&b, 713.0)[0].0, "wisp");
        feed(&mut b, 2, 713.5, 715.0, What::Free, true, true);
        assert_eq!(shown(&b, 715.0), vec![("buff".into(), 1005.25)]);
        // nobody takes it: its minute over, the camp's time
        let mut b = Buffs::default();
        feed(&mut b, 2, 700.0, 705.0, What::Icon, true, true);
        feed(&mut b, 2, 705.5, 764.0, What::Wisp, false, true);
        assert_eq!(shown(&b, 766.0), vec![("buff".into(), 1005.25)]);
    }

    #[test]
    fn bare_ground_with_the_rift_there_is_a_kill_too() {
        // the jungler standing on the camp takes its wisp at once (user 2026-12-15: an icon going in
        // plain sight was often not timed – after the second drake it took a wisp)
        let mut b = Buffs::default();
        feed(&mut b, 3, 900.0, 905.0, What::Icon, true, true);
        feed(&mut b, 3, 905.5, 907.0, What::Free, true, true);
        assert_eq!(shown(&b, 907.0), [("buff".to_string(), 905.25 + BACK)]);
        // sight that has only just come: an old kill's icon going, no time
        let mut b = Buffs::default();
        feed(&mut b, 3, 900.0, 904.5, What::Icon, false, true);
        feed(&mut b, 3, 905.0, 905.0, What::Icon, true, true);
        feed(&mut b, 3, 905.5, 907.0, What::Free, true, true);
        assert!(shown(&b, 907.0).is_empty());
    }

    #[test]
    fn the_wisp_right_after_the_icon_is_a_kill_in_the_fog_too() {
        // sight in the camp alone: the ring around it reads as fog
        let mut b = Buffs::default();
        feed(&mut b, 1, 900.0, 905.0, What::Icon, false, true);
        feed(&mut b, 1, 905.5, 907.0, What::Wisp, false, true);
        assert_eq!(shown(&b, 907.0)[0].0, "wisp");
    }

    #[test]
    fn back_by_its_time_but_never_seen_is_no_kill() {
        // a kill timed wrong: five minutes later the camp counts as back, its icon never comes
        let mut b = Buffs::default();
        feed(&mut b, 2, 100.0, 105.0, What::Icon, true, false);
        feed(&mut b, 2, 105.5, 107.0, What::Free, true, false);
        assert_eq!(shown(&b, 107.0).len(), 1);
        feed(&mut b, 2, 107.5, 420.0, What::Free, true, false);
        assert!(shown(&b, 420.0).is_empty());
    }

    #[test]
    fn a_map_gone_is_no_kill() {
        let mut b = Buffs::default();
        let all = |what| [Seen { what, lit: true }; 4];
        for i in 0..20 {
            b.take(100.0 + f64::from(i) / 2.0, &all(What::Icon), false);
        }
        for i in 0..20 {
            b.take(110.0 + f64::from(i) / 2.0, &all(What::Free), false);
        }
        assert!(shown(&b, 120.0).is_empty());
    }

    /// A painted camp: black walls, the floor, the icon's orange or the wisp on it.
    #[test]
    fn the_picture_is_read_at_every_size() {
        use crate::relic_eye::tests::Paint;
        for size in [287, 382, 510, 700] {
            for s in &SPOTS {
                let mut p = Paint::new(size, 0);
                let see = |p: &Paint, rift| look(&p.map(), s, rift);
                p.square(s.icon, 0.026, (115, 150, 145));
                assert_eq!(
                    see(&p, false),
                    Seen {
                        what: What::Free,
                        lit: true
                    }
                );
                p.square(s.icon, 0.026, (45, 57, 57));
                assert_eq!(
                    see(&p, false),
                    Seen {
                        what: What::Free,
                        lit: false
                    }
                );
                p.square(s.icon, 0.0065, (48, 96, 192));
                assert_eq!(
                    see(&p, false),
                    Seen {
                        what: What::Icon,
                        lit: false
                    },
                    "{size}"
                );
                p.square(s.icon, 0.026, (45, 57, 57));
                let c = if s.blue { (168, 30, 10) } else { (0, 0, 168) };
                p.square(s.wisp, 0.014, c);
                assert_eq!(see(&p, true).what, What::Wisp);
                // a champion's icon over it all
                p.square(s.icon, 0.03, (230, 150, 70));
                assert_eq!(see(&p, true).what, What::Covered);
            }
        }
    }

    fn mmss(t: f64) -> String {
        format!("{}:{:04.1}", (t / 60.0) as i64, t % 60.0)
    }

    /// What one look costs: cargo test look_cost -- --ignored --nocapture
    #[test]
    #[ignore]
    fn look_cost() {
        let mut b = Buffs::default();
        let (mut grab, mut read) = (vec![], vec![]);
        for i in 0..60 {
            let t = std::time::Instant::now();
            let px = crate::screen::grab_rect(0, 0, 510, 510).unwrap();
            grab.push(t.elapsed().as_secs_f64() * 1000.0);
            let t = std::time::Instant::now();
            b.look(f64::from(i), &Map { px: &px, size: 510 }, true);
            for s in &SPOTS {
                std::hint::black_box(look(&Map { px: &px, size: 510 }, s, true));
            }
            read.push(t.elapsed().as_secs_f64() * 1000.0);
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        for v in [&mut grab, &mut read] {
            v.sort_by(f64::total_cmp);
        }
        println!(
            "grab {:.2} ms, read {:.2} ms (median of 60)",
            grab[30], read[30]
        );
    }

    /// Every recording of the Rift in a folder (RS_RECS) through the real code, against the times
    /// read off Tab: cargo test replay_buffs -- --ignored --nocapture
    #[test]
    #[ignore]
    fn replay_buffs() {
        let Some(dir) = std::env::var_os("RS_RECS") else {
            return;
        };
        let scale: f64 = std::env::var("RS_SCALE")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(1.0);
        let mut files: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|f| Some(f.ok()?.path()))
            .filter(|p| p.to_string_lossy().ends_with("map11.rsr.gz"))
            .collect();
        files.sort();
        let jobs: Vec<_> = files
            .into_iter()
            .map(|f| std::thread::spawn(move || replay(&f, scale)))
            .collect();
        let (mut hit, mut off) = (0, vec![]);
        for j in jobs {
            let (text, h, o) = j.join().unwrap();
            print!("{text}");
            hit += h;
            off.extend(o);
        }
        off.sort_by(f64::total_cmp);
        println!("{hit} kills with a Tab time, off by {off:.1?}");
    }

    /// The whole records of a recording (the last one may be cut off: the game ended the app).
    pub(crate) fn unpack(f: &std::path::Path) -> Vec<u8> {
        use std::io::Read;
        let mut gz = flate2::read::GzDecoder::new(std::fs::File::open(f).unwrap());
        let (mut data, mut part) = (vec![], vec![0u8; 1 << 20]);
        while let Ok(n @ 1..) = gz.read(&mut part) {
            data.extend_from_slice(&part[..n]);
        }
        data
    }

    /// The whole maps in it: (game time, pixels, size).
    pub(crate) fn maps(data: &[u8], mut each: impl FnMut(f64, &[u8], usize)) {
        let u16_at = |i: usize| u16::from_le_bytes([data[i], data[i + 1]]) as usize;
        let mut at = 4usize;
        while at + 10 <= data.len() {
            let i = at + 1;
            at = match data[at] {
                b'M' => i + 2 + u16_at(i),
                b'C' => i + 6 + u16_at(i + 4),
                b'H' => i + 8 + u16_at(i + 4) * u16_at(i + 6) * 4,
                b'T' => i + 9,
                b'P' => i + 9 + data[i + 8] as usize * u16_at(i + 6).pow(2) * 4,
                b'F' => {
                    let (size, from) = (u16_at(i + 4), i + 6);
                    let to = from + size * size * 4;
                    if to > data.len() {
                        return;
                    }
                    let t = f32::from_le_bytes(data[i..i + 4].try_into().unwrap());
                    each(f64::from(t), &data[from..to], size);
                    to
                }
                _ => return,
            };
        }
    }

    fn replay(f: &std::path::Path, scale: f64) -> (String, usize, Vec<f64>) {
        use std::fmt::Write;
        let name = f.file_name().unwrap().to_string_lossy()[6..10].to_string();
        let data = unpack(f);
        let u16_at = |i: usize| u16::from_le_bytes([data[i], data[i + 1]]) as usize;
        let f32_at = |i: usize| f64::from(f32::from_le_bytes(data[i..i + 4].try_into().unwrap()));
        let (mut at, mut full, mut full_size) = (4usize, vec![], 0);
        let mut b = Buffs::default();
        // RS_TABS: the Tab times go in too, as in a game
        let feed = std::env::var_os("RS_TABS").is_some();
        // RS_OWN: the wisp's ring and time of ui/timers.html are in the picture, as in a game
        let own = std::env::var_os("RS_OWN").is_some();
        // the rift's time is not recorded: the first wisps seen (3 looks in a row)
        let (mut rift, mut wisps) = (false, [0; 4]);
        let debug = std::env::var("RS_BUFF_DEBUG").ok().and_then(|d| {
            let v: Vec<&str> = d.split(',').collect();
            Some((
                v.first()?.to_string(),
                v.get(1)?.parse::<usize>().ok()?,
                v.get(2)?.parse::<f64>().ok()?,
                v.get(3)?.parse::<f64>().ok()?,
            ))
        });
        let debug = debug.as_ref().map(|d| (d.0.as_str(), d.1, d.2, d.3));
        let mut tabs: [Vec<f64>; 4] = Default::default();
        let mut kills: [Vec<(f64, f64, f64)>; 4] = Default::default();
        let mut lost: [Vec<(f64, f64)>; 4] = Default::default();
        let mut taken: [Vec<f64>; 4] = Default::default();
        let mut step = |at: &mut usize| -> Option<()> {
            let tag = *data.get(*at)?;
            let i = *at + 1;
            let need = |n: usize| (i + n <= data.len()).then_some(());
            need(9)?;
            match tag {
                b'M' => *at = i + 2 + u16_at(i),
                b'C' => *at = i + 6 + u16_at(i + 4),
                b'H' => *at = i + 8 + u16_at(i + 4) * u16_at(i + 6) * 4,
                b'T' => {
                    let camp = data[i + 4] as usize;
                    if (10..14).contains(&camp) {
                        tabs[camp - 10].push(f32_at(i) + f32_at(i + 5) - 300.0);
                        if feed {
                            b.tab(camp - 10, f32_at(i), f32_at(i + 5));
                        }
                    }
                    *at = i + 9;
                }
                b'F' => {
                    let size = u16_at(i + 4);
                    need(6 + size * size * 4)?;
                    full = data[i + 6..i + 6 + size * size * 4].to_vec();
                    full_size = size;
                    *at = i + 6 + size * size * 4;
                }
                b'P' => {
                    let t = f32_at(i);
                    let (size, side, n) = (u16_at(i + 4), u16_at(i + 6), data[i + 8] as usize);
                    let len = n * side * side * 4;
                    need(9 + len)?;
                    let pats = &data[i + 9..i + 9 + len];
                    *at = i + 9 + len;
                    if full_size != size || n != 4 {
                        return Some(());
                    }
                    let mut img = full.clone();
                    let half = side / 2;
                    for (k, (x, y)) in crate::timers::buff_spots().into_iter().enumerate() {
                        let (cx, cy) = ((x * size as f64) as usize, (y * size as f64) as usize);
                        for dy in 0..side {
                            let to = ((cy - half + dy) * size + cx - half) * 4;
                            let from = (k * side + dy) * side * 4;
                            img[to..to + side * 4].copy_from_slice(&pats[from..from + side * 4]);
                        }
                    }
                    if own {
                        for x in b.list(t).iter().filter(|x| x["obj"] == "wisp") {
                            ring(&mut img, size, x, t);
                        }
                    }
                    let (img, size) = smaller(img, size, scale);
                    let before = b.camps;
                    let m = Map { px: &img, size };
                    if !rift && t > 420.0 {
                        for (n, s) in wisps.iter_mut().zip(&SPOTS) {
                            *n = if look(&m, s, true).what == What::Wisp {
                                *n + 1
                            } else {
                                0
                            };
                            rift |= *n > 2;
                        }
                    }
                    b.look(t, &m, rift);
                    // RS_BUFF_DEBUG=name,camp,from,to (s): every look there
                    if let Some((c, from, to)) =
                        debug.filter(|d| d.0 == name).map(|d| (d.1, d.2, d.3))
                    {
                        if (from..=to).contains(&t) {
                            let seen = look(&m, &SPOTS[c], rift);
                            println!(
                                "{name} {c} {} {:?} lit={} rift={rift} up={} gone={:?} sight={:?} part={:?} cover={:?}",
                                mmss(t), seen.what, seen.lit, b.camps[c].up, b.camps[c].gone, b.camps[c].sight, b.camps[c].part, b.camps[c].cover
                            );
                        }
                    }
                    for (c, (o, n)) in before.iter().zip(&b.camps).enumerate() {
                        if o.up && !n.up {
                            let first = o.gone.1;
                            if o.back.is_some() {
                                continue;
                            }
                            match o.slain(first, n.wisp, rift) {
                                Some(s) => kills[c].push((s, o.icon, first)),
                                None => lost[c].push((o.icon, first)),
                            }
                        }
                        if o.wisp && !n.wisp && !n.up {
                            taken[c].push(o.no_wisp.unwrap());
                        }
                    }
                }
                _ => return None,
            }
            Some(())
        };
        while step(&mut at).is_some() {}
        let (mut out, mut hit, mut off) = (String::new(), 0, vec![]);
        for c in 0..4 {
            // the Tab times of one kill lie within a second or two
            let mut t = std::mem::take(&mut tabs[c]);
            t.retain(|t| *t > 60.0);
            t.sort_by(f64::total_cmp);
            let mut truth: Vec<Vec<f64>> = vec![];
            for x in t {
                match truth.last_mut() {
                    Some(v) if x - v[v.len() - 1] < 2.5 => v.push(x),
                    _ => truth.push(vec![x]),
                }
            }
            let mut left = kills[c].clone();
            for v in &truth {
                let t = v[v.len() / 2];
                let near = left.iter().position(|k| (k.0 - t).abs() < 30.0);
                if let Some(k) = near.map(|i| left.remove(i)) {
                    hit += 1;
                    off.push(k.0 - t);
                    let flag = if (k.0 - t).abs() > 2.5 { "  <<<" } else { "" };
                    let _ = writeln!(
                        out,
                        "{name} {c} Tab {} kill {:+.1} (icon {:+.1}, gone {:+.1}){flag}",
                        mmss(t),
                        k.0 - t,
                        k.1 - t,
                        k.2 - t
                    );
                } else {
                    let l = lost[c].iter().find(|l| l.1 > t - 3.0 && l.1 < t + 300.0);
                    let l = l.map_or("never".into(), |l| format!("{:+.1}", l.1 - t));
                    let _ = writeln!(out, "{name} {c} Tab {} not timed: icon gone {l}", mmss(t));
                }
            }
            for k in left {
                let _ = writeln!(
                    out,
                    "{name} {c}     kill {} without a Tab time (icon {:+.1}, gone {:+.1})",
                    mmss(k.0),
                    k.1 - k.0,
                    k.2 - k.0
                );
            }
            for t in &taken[c] {
                let k = kills[c].iter().rev().find(|k| k.0 < *t);
                let _ = writeln!(
                    out,
                    "{name} {c}     wisp gone {} ({:.0} s)",
                    mmss(*t),
                    k.map_or(-1.0, |k| t - k.0)
                );
            }
        }
        (out, hit, off)
    }

    /// The wisp's ring (timers.html .t.wisp: what is left bright, all of it on a dark one) and its time
    /// under it, as a block of black and white.
    fn ring(img: &mut [u8], size: usize, x: &Value, now: f64) {
        let s = size as f64;
        let (cx, cy) = (x["x"].as_f64().unwrap() * s, x["y"].as_f64().unwrap() * s);
        let unit = s * 0.058 / 29.0;
        let left = (x["until"].as_f64().unwrap() - now) / WISP_FOR;
        let color = if x["blue"] == true {
            [255.0, 140.0, 63.0]
        } else {
            [47.0, 74.0, 255.0]
        };
        for py in (cy - 34.0 * unit) as usize..(cy + 34.0 * unit) as usize {
            for px in (cx - 18.0 * unit) as usize..(cx + 18.0 * unit) as usize {
                let (dx, dy) = (px as f64 + 0.5 - cx, py as f64 + 0.5 - cy);
                let off = (dx.hypot(dy) / unit - 12.4).abs();
                let turn = (dx.atan2(-dy) / std::f64::consts::TAU).rem_euclid(1.0);
                let i = (py * size + px) * 4;
                let mut put = |c: [f64; 3], a: f64| {
                    for (k, v) in c.into_iter().enumerate() {
                        img[i + k] = (f64::from(img[i + k]) * (1.0 - a) + v * a) as u8;
                    }
                };
                // (soft edges: half a pixel more)
                if off < 2.1 + 0.5 / unit {
                    put([9.0, 5.0, 3.0], 0.8);
                }
                if off < 1.2 + 0.5 / unit && turn < left {
                    put(color, 1.0);
                }
                if dx.abs() < 9.0 * unit && (15.0 * unit..28.0 * unit).contains(&dy) {
                    put(if px % 5 < 2 { [255.0; 3] } else { [0.0; 3] }, 1.0);
                }
            }
        }
    }

    /// The picture scaled down (smaller screens have smaller minimaps).
    fn smaller(img: Vec<u8>, size: usize, k: f64) -> (Vec<u8>, usize) {
        if k >= 1.0 {
            return (img, size);
        }
        let n = (size as f64 * k).round() as usize;
        let step = size as f64 / n as f64;
        let mut out = vec![0u8; n * n * 4];
        for y in 0..n {
            for x in 0..n {
                let (x0, x1) = (
                    (x as f64 * step) as usize,
                    ((x + 1) as f64 * step).ceil() as usize,
                );
                let (y0, y1) = (
                    (y as f64 * step) as usize,
                    ((y + 1) as f64 * step).ceil() as usize,
                );
                let (x1, y1) = (x1.min(size), y1.min(size));
                for c in 0..3 {
                    let mut sum = 0usize;
                    for yy in y0..y1 {
                        for xx in x0..x1 {
                            sum += img[(yy * size + xx) * 4 + c] as usize;
                        }
                    }
                    out[(y * n + x) * 4 + c] = (sum / ((x1 - x0) * (y1 - y0))) as u8;
                }
            }
        }
        (out, n)
    }
}
