//! The cannon minions' symbols on the minimap: each walks its wave's usual way by the clock, smoothly,
//! until the wave is held up – then it goes, and stays gone (user 2026-12-15: "only the route the cannons
//! walk, not the live place; the symbol goes as soon as the usual route is held up").
//!
//! `waves.rs` knows when and how a wave walks; that is right to a few pixels as long as nothing holds it
//! up. The symbol never leaves that way: no jumps, no standing, no coming back (the try before, which
//! put it where the minimap showed its wave, made it stick and jump). The minimap only says when the way
//! ends. It draws every minion in sight as the same small dot, flat in one colour (blue: yours, red:
//! theirs, on either side of the map); one look unrolls a lane (`Strip`): where the dots are, and where
//! the ground is bare – anything else hides it: champions, towers, pings, symbols. A wave is held up
//! (`Track::see`), in two looks in a row:
//! - when the other team's minions are at its first ones' place by the clock: the waves meet;
//! - when its first minions are clearly behind that place, with bare ground between (a champion stopped
//!   them, or a tower) – or far behind, whatever hides the ground;
//! - when that place and the way to it are bare and none of its minions is there: it is dead.
//!
//! Theirs show only in sight: in the fog their symbol walks on, until it meets yours (in sight). Once the
//! next wave has come up to it nobody can tell them apart: its end.
//!
//! Is the minimap not read (another window over the game), or are no dots found where your own waves
//! surely walk (other colours), the clock alone counts, to the lane's middle (`sure`).
//!
//! The symbols are in the picture that is read: what they cover counts as unknown, so the window needn't
//! be kept out of screenshots. Sizes are measured at 510 px and scale with the map.
use crate::relic_eye::Map;
use crate::timers::WORLD;
use crate::waves::{self, Look};
use serde_json::{json, Value};

/// A minion dot's colour (RGB), the same flat one in every recorded game: [yours, theirs].
const DOT: [[i32; 3]; 2] = [[76, 152, 216], [217, 57, 47]];
/// Looked at to each side of the lane's line, and its own ground (px at 510).
const BESIDE: f64 = 15.0;
const GROUND: f64 = 7.0;
/// A symbol of ours covers this much to each side (px at 510).
const SYMBOL: f64 = 14.0;

// (game units from here on; a pixel at 510 is 29)
/// A dot this far before a walking wave's first one is still its own.
const SLACK: f64 = 250.0;
/// So far around a symbol its wave's dots are looked for.
const AROUND: f64 = 1200.0;
/// The other team's first minion this close before a wave's first one by the clock: they meet.
const MEET: f64 = 300.0;
/// Its first minions this far behind where the clock has them, with bare ground between: held up …
const BEHIND: f64 = 700.0;
/// … and this far, whatever hides the ground (a tower's picture over them).
const STUCK: f64 = 1600.0;
/// Held up in so many looks in a row, over at least so many seconds: the symbol goes.
const STOP: (u32, f64) = (2, 1.5);
/// Seconds between two looks, and how long one counts.
const EVERY: f64 = 0.9;
const FRESH: f64 = 4.0;

type Lane = Vec<((f64, f64), f64)>;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Ground {
    Lit,
    Fog,
    /// a champion's picture, a tower, a ping, a symbol of ours … or dots
    Hidden,
}

/// One look at a lane, unrolled from your nexus on.
struct Strip {
    /// a step's length
    unit: f64,
    ground: Vec<Ground>,
    /// how far along the dots are, the nearest first: [yours, theirs]
    dots: [Vec<f64>; 2],
}

fn rgb(m: &Map, x: i64, y: i64) -> [i32; 3] {
    let n = m.size as i64;
    if x < 0 || y < 0 || x >= n || y >= n {
        return [0; 3];
    }
    let i = ((y * n + x) * 4) as usize;
    match m.px.get(i..i + 3) {
        Some(p) => [i32::from(p[2]), i32::from(p[1]), i32::from(p[0])],
        None => [0; 3],
    }
}

fn near(a: [i32; 3], b: [i32; 3], by: i32) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < by)
}

/// The middle of a dot: flat in its colour (a champion's ring has another, its picture is never flat). On
/// a small map little of a dot is flat: there its middle is, and what is beside it nearly.
fn is_dot(m: &Map, x: i64, y: i64, colour: [i32; 3]) -> bool {
    let like = |u: i64, v: i64, by: i32| near(rgb(m, x + u, y + v), colour, by);
    like(0, 0, 13)
        && if m.size < 430 {
            like(1, 0, 50) && like(-1, 0, 50) && like(0, 1, 50) && like(0, -1, 50)
        } else {
            (-1..=1).all(|v| (-1..=1).all(|u| like(u, v, 13)))
        }
}

/// The lane's bare ground (how bright), in sight or in the fog: sandy, stone in the bases, water.
fn bare([r, g, b]: [i32; 3]) -> Option<i32> {
    let lum = (299 * r + 587 * g + 114 * b) / 1000;
    let sand = (r - g * 94 / 100).abs() < 9 && (b - g * 72 / 100).abs() < 12;
    let water = r < g + 4 && b < g * 13 / 10 + 14 && b > g * 72 / 100 - 10;
    ((sand || water) && (33..165).contains(&lum)).then_some(lum)
}

impl Strip {
    /// `lane`: from your nexus on.
    fn read(m: &Map, lane: &Lane) -> Strip {
        let size = m.size as f64;
        let k = size / 510.0;
        let unit = WORLD / size;
        let side = (BESIDE * k).round() as i64;
        let wide = (2 * side + 1) as usize;
        let mut ground = vec![];
        let mut hits = [vec![], vec![]];
        let mut way = 0.0;
        for w in lane.windows(2) {
            let ((a, da), (b, db)) = (w[0], w[1]);
            let len = (db - da).max(1.0);
            let (dx, dy) = ((b.0 - a.0) / len, (b.1 - a.1) / len);
            while way < db {
                let (x, y) = (a.0 + dx * (way - da), a.1 + dy * (way - da));
                let (mut lit, mut fog, mut all) = (0, 0, 0);
                let mut last = None;
                for off in -side..=side {
                    // (the map's y grows downwards)
                    let gx = (x / unit - dy * off as f64).floor() as i64;
                    let gy = (size - y / unit - dx * off as f64).floor() as i64;
                    for (hits, colour) in hits.iter_mut().zip(DOT) {
                        hits.push(is_dot(m, gx, gy, colour));
                    }
                    if off.abs() as f64 <= GROUND * k {
                        all += 1;
                        let c = rgb(m, gx, gy);
                        // (and even: pictures are not)
                        let even = last.is_some_and(|o| near(o, c, 14));
                        match bare(c).filter(|_| even) {
                            Some(lum) if lum > 85 => lit += 1,
                            Some(_) => fog += 1,
                            None => {}
                        }
                        last = Some(c);
                    }
                }
                ground.push(if (lit + fog) * 100 < all * 40 {
                    Ground::Hidden
                } else if lit >= fog {
                    Ground::Lit
                } else {
                    Ground::Fog
                });
                way += unit;
            }
        }
        let dots = hits.map(|h| spots(h, wide, unit));
        Strip { unit, ground, dots }
    }
}

/// The middles of the patches of hits (rows of `wide`, one a step): how far along each is.
fn spots(mut hits: Vec<bool>, wide: usize, unit: f64) -> Vec<f64> {
    let mut out = vec![];
    for i in 0..hits.len() {
        if !hits[i] {
            continue;
        }
        hits[i] = false;
        let (mut todo, mut sum, mut n) = (vec![i], 0, 0);
        while let Some(j) = todo.pop() {
            let (a, b) = ((j / wide) as i64, (j % wide) as i64);
            sum += a;
            n += 1;
            for (u, v) in (-1..=1).flat_map(|u| (-1..=1).map(move |v| (u, v))) {
                let (p, q) = (a + u, b + v);
                if p < 0 || q < 0 || q >= wide as i64 {
                    continue;
                }
                let to = p as usize * wide + q as usize;
                if hits.get(to) == Some(&true) {
                    hits[to] = false;
                    todo.push(to);
                }
            }
        }
        out.push(sum as f64 / f64::from(n) * unit);
    }
    out.sort_by(f64::total_cmp);
    out
}

/// A look at a lane as one team sees it: from its own nexus on.
struct Side<'a> {
    strip: &'a Strip,
    own: bool,
    /// the lane's length
    len: f64,
    /// where our own symbols are (from your nexus on): what they cover says nothing
    ours: &'a [f64],
}

impl Side<'_> {
    fn turn(&self, s: f64) -> f64 {
        if self.own {
            s
        } else {
            self.len - s
        }
    }
    /// The team's dots, or the other's.
    fn dots(&self, mine: bool) -> impl Iterator<Item = f64> + '_ {
        let v = &self.strip.dots[usize::from(mine != self.own)];
        v.iter().map(|&s| self.turn(s))
    }
    fn ground(&self, s: f64) -> Ground {
        let i = (self.turn(s) / self.strip.unit) as usize;
        let g = self.strip.ground.get(i);
        g.copied().unwrap_or(Ground::Hidden)
    }
    /// Would its minions be seen there? Yours see around themselves, theirs only show in sight.
    fn open(&self, s: f64) -> bool {
        match self.ground(s) {
            Ground::Lit => true,
            Ground::Fog => self.own,
            Ground::Hidden => false,
        }
    }
    fn covered(&self, s: f64) -> bool {
        let r = SYMBOL * WORLD / 510.0;
        self.ours.iter().any(|&o| (self.turn(o) - s).abs() < r)
    }
    /// How much of the way from `a` to `b` is open (0 … 1), without what our own symbols cover.
    fn share_open(&self, a: f64, b: f64) -> f64 {
        let (mut n, mut open) = (0.0f64, 0.0);
        let mut s = a.max(0.0);
        while s < b.min(self.len) {
            if !self.covered(s) {
                n += 1.0;
                open += f64::from(u8::from(self.open(s)));
            }
            s += self.strip.unit;
        }
        open / n.max(1.0)
    }
}

/// One cannon minion's way, from its own nexus on.
struct Track {
    wave: u32,
    lane: usize,
    team: i64,
    /// when its wave spawned, when it is at the path's start, when in the lane's middle
    at: f64,
    start: f64,
    mid: f64,
    /// held up: since when, in how many looks in a row
    stop: Option<(f64, u32)>,
    gone: bool,
}

impl Track {
    fn new(w: &waves::Wave) -> Track {
        Track {
            wave: w.wave,
            lane: w.lane,
            team: w.team,
            at: w.at,
            start: w.start,
            mid: w.mid,
            stop: None,
            gone: false,
        }
    }
    fn side(&self) -> bool {
        self.lane != 1
    }
    /// How far it is on its way at `t`: always as the clock says.
    fn way(&self, t: f64) -> f64 {
        waves::walked(self.wave, self.at, self.side(), t - self.start)
    }
    /// The path for the page: [x, y, when there] at each corner of the lane.
    fn path(&self) -> Vec<Value> {
        let lane = waves::lane(self.lane, self.team);
        let point = |s: f64, t: f64| {
            let (x, y) = place(&lane, s);
            let r = |v: f64, k: f64| (v * k).round() / k;
            json!([r(x / WORLD, 1e4), r(1.0 - y / WORLD, 1e4), r(t, 100.0)])
        };
        let when = |d: f64| self.start + waves::needs(self.wave, self.at, self.side(), d);
        lane.iter().map(|c| point(c.1, when(c.1))).collect()
    }

    /// One look at its lane: is its wave held up?
    fn see(&mut self, t: f64, look: &Side) {
        if self.gone {
            return;
        }
        // the first of the dots that can be its wave's: not the next wave's, none is faster than the clock
        let head = |w: u32| waves::ends(w, self.lane, self.team, t).map(|e| e.1);
        let way = self.way(t);
        let next = if way > 4000.0 {
            head(self.wave + 1).map_or(0.0, |h| h + SLACK)
        } else {
            -1.0
        };
        let Some(lead) = head(self.wave) else { return };
        if way < next || way > look.len {
            self.gone = true;
            return;
        }
        let first = look
            .dots(true)
            .filter(|&d| d > next && d < lead + SLACK)
            .reduce(f64::max);
        let foe = look.dots(false).reduce(f64::min);
        let met = foe.is_some_and(|f| f < lead + MEET);
        let held = match first {
            Some(f) => {
                lead - f > STUCK || lead - f > BEHIND && look.share_open(f + 200.0, lead) > 0.7
            }
            // none of it in sight where it walks, nor before: dead (theirs: only where it would show)
            None => look.share_open(lead - AROUND, lead + 200.0) > 0.7,
        };
        if !(met || held) {
            self.stop = None;
            return;
        }
        let (since, n) = self.stop.map_or((t, 1), |(since, n)| (since, n + 1));
        self.stop = Some((since, n));
        self.gone = n >= STOP.0 && t - since >= STOP.1;
    }
}

/// The place on a lane so far along it.
fn place(lane: &Lane, s: f64) -> (f64, f64) {
    let i = lane[1..lane.len() - 1]
        .iter()
        .position(|p| p.1 > s)
        .unwrap_or(lane.len() - 2);
    let ((a, da), (b, db)) = (lane[i], lane[i + 1]);
    let k = ((s - da) / (db - da).max(1.0)).clamp(0.0, 1.0);
    (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k)
}

#[derive(Default)]
pub struct Cannons {
    tracks: Vec<Track>,
    /// when the minimap was last read
    looked: Option<f64>,
    /// your own waves just out of the base, where they surely walk: looks with their dots, and with bare
    /// ground instead
    sure: [u32; 2],
}

impl Cannons {
    /// The waves under way at `now` as entries for the timers' page ("obj": "cannon", its "id" and
    /// "path"); the same as long as nothing changes.
    pub fn list(
        &mut self,
        events: &[Value],
        now: f64,
        mode: &str,
        pos: &str,
        look: Look,
    ) -> Vec<Value> {
        if !look.icons {
            self.tracks.clear();
            return vec![];
        }
        for w in waves::under_way(events, now, mode, pos, look) {
            let old = |t: &Track| (t.wave, t.lane, t.team) == (w.wave, w.lane, w.team);
            if !self.tracks.iter().any(old) {
                self.tracks.push(Track::new(&w));
            }
        }
        // (a game taken up anew starts over: a track of later on goes as well)
        self.tracks
            .retain(|t| now >= t.start && now < t.start + 240.0 && t.at >= look.from);
        let read = self.looked.is_some_and(|l| (now - l).abs() < FRESH);
        // the minimap says what the dots of your own waves should
        let sure = self.sure[0] > 2 * self.sure[1];
        let shows = |t: &Track| match (sure, read) {
            (true, true) => !t.gone,
            // the clock alone, to the middle
            (true, false) => !t.gone && now < t.mid,
            (false, _) => now < t.mid,
        };
        self.tracks
            .iter()
            .filter(|t| shows(t))
            .map(|t| {
                json!({
                    "obj": "cannon", "team": t.team, "path": t.path(),
                    "id": format!("{}-{}-{}", t.team, t.lane, t.wave),
                })
            })
            .collect()
    }

    /// Time for another look: about once a second, while a wave is on its way.
    pub fn due(&self, now: f64) -> bool {
        self.looked.is_none_or(|l| (now - l).abs() >= EVERY)
            && self.tracks.iter().any(|t| !t.gone && now >= t.start)
    }

    /// One picture of the minimap at game time `t`; `own`: your team.
    pub fn look(&mut self, t: f64, m: &Map, own: i64) {
        self.looked = Some(t);
        for ln in 0..3 {
            let on = |c: &Track| c.lane == ln && !c.gone && t >= c.start;
            if !self.tracks.iter().any(on) {
                continue;
            }
            let lane = waves::lane(ln, own);
            let len = lane[lane.len() - 1].1;
            let strip = Strip::read(m, &lane);
            let ours: Vec<f64> = self
                .tracks
                .iter()
                .filter(|c| c.lane == ln && !c.gone)
                .map(|c| {
                    if c.team == own {
                        c.way(t)
                    } else {
                        len - c.way(t)
                    }
                })
                .collect();
            let side = |own: bool| Side {
                strip: &strip,
                own,
                len,
                ours: &ours,
            };
            for c in self.tracks.iter().filter(|c| on(c) && c.team == own) {
                let at = c.way(t);
                if (1500.0..4500.0).contains(&at) {
                    let dot = strip.dots[0].iter().any(|d| (d - at).abs() < AROUND);
                    let open = side(true).share_open(at - 500.0, at + 500.0) > 0.8;
                    self.sure[0] += u32::from(dot);
                    self.sure[1] += u32::from(!dot && open);
                }
            }
            for c in self.tracks.iter_mut().filter(|c| on(c)) {
                c.see(t, &side(c.team == own));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOK: Look = Look {
        icons: true,
        mid: false,
        spawn: false,
        until: waves::Until::Full,
        from: 0.0,
    };
    const SIZE: usize = 510;

    /// A picture of the middle lane for blue: bare ground in sight, or in the fog past `fog`.
    struct Pic(Vec<u8>);
    impl Pic {
        fn new(fog: f64) -> Pic {
            let mut p = Pic([112, 154, 145, 255].repeat(SIZE * SIZE));
            let whole = waves::lane(1, 100).last().unwrap().1;
            let mut s = fog;
            while s < whole {
                p.disc(s, 0.0, 24.0, |_, _| [40, 56, 52]);
                s += 200.0;
            }
            p
        }
        fn disc(&mut self, way: f64, beside: f64, r: f64, bgr: impl Fn(i64, i64) -> [u8; 3]) {
            let (x, y) = place(&waves::lane(1, 100), way);
            let k = SIZE as f64 / WORLD;
            let (cx, cy) = (x * k + beside * 0.7, SIZE as f64 - y * k + beside * 0.7);
            for v in (-r as i64)..=r as i64 {
                for u in (-r as i64)..=r as i64 {
                    let (gx, gy) = (cx as i64 + u, cy as i64 + v);
                    let n = SIZE as i64;
                    if ((u * u + v * v) as f64) <= r * r
                        && (0..n).contains(&gx.min(gy))
                        && gx.max(gy) < n
                    {
                        let i = (gy * n + gx) as usize * 4;
                        self.0[i..i + 3].copy_from_slice(&bgr(u, v));
                    }
                }
            }
        }
        fn dot(&mut self, way: f64, beside: f64, blue: bool) {
            let c = if blue { [216, 152, 76] } else { [47, 57, 217] };
            self.disc(way, beside, 5.0, |_, _| [0, 0, 0]);
            self.disc(way, beside, 3.7, |_, _| c);
        }
        /// A champion's picture, or a symbol of ours.
        fn face(&mut self, way: f64, r: f64) {
            let c = |u: i64, v: i64| [0, 31, 67].map(|k| ((u * 73 + v * 151 + k) & 255) as u8);
            self.disc(way, 0.0, r, c);
        }
    }

    /// What is there at a time: the minions' ways, each from its own nexus; champions; from where on fog.
    #[derive(Default)]
    struct Scene {
        blue: Vec<f64>,
        red: Vec<f64>,
        faces: Vec<f64>,
        fog: Option<f64>,
    }
    fn whole() -> f64 {
        waves::lane(1, 100).last().unwrap().1
    }
    /// A wave's seven by the clock, none farther than `end`, there `apart`.
    fn wave(team: i64, t: f64, end: f64, apart: f64) -> Vec<f64> {
        let on = |k: i32| waves::place_of(2, 1, team, t + 0.792 * f64::from(3 - k));
        let held = |(k, s): (usize, f64)| s.min(end - apart * k as f64);
        let all = (0..7).filter_map(on).filter(|s| *s > 0.0);
        all.enumerate().map(held).collect()
    }
    /// In a game whose dots are known.
    fn known() -> Cannons {
        Cannons {
            sure: [20, 0],
            ..Default::default()
        }
    }
    /// A second a look from `a` to `b`, with our own symbols in the picture as in a game; `each` gets the
    /// shown symbols: (team, how far along).
    fn run(
        c: &mut Cannons,
        (a, b): (f64, f64),
        scene: impl Fn(f64) -> Scene,
        mut each: impl FnMut(f64, &[(i64, f64)]),
    ) {
        let shown = |c: &mut Cannons, t: f64| -> Vec<(i64, f64)> {
            let v = c.list(&[], t, "CLASSIC", "MIDDLE", LOOK);
            let id = |t: &Track| format!("{}-{}-{}", t.team, t.lane, t.wave);
            let on = c
                .tracks
                .iter()
                .filter(|x| v.iter().any(|v| v["id"] == id(x)));
            on.map(|x| (x.team, x.way(t))).collect()
        };
        let mut t = a;
        while t <= b {
            let s = scene(t);
            let mut p = Pic::new(s.fog.unwrap_or(1e9));
            for (v, blue) in [(&s.blue, true), (&s.red, false)] {
                for (i, w) in v.iter().enumerate() {
                    let way = if blue { *w } else { whole() - w };
                    p.dot(way, [0.0, 7.0, -7.0, 3.0][i % 4], blue);
                }
            }
            s.faces.iter().for_each(|f| p.face(*f, 22.0));
            for (team, w) in shown(c, t) {
                p.face(if team == 100 { w } else { whole() - w }, 13.0);
            }
            // (no more looks once every symbol is gone)
            if c.due(t) {
                c.look(
                    t,
                    &Map {
                        px: &p.0,
                        size: SIZE,
                    },
                    100,
                );
            }
            each(t, &shown(c, t));
            t += 1.0;
        }
    }
    fn of(v: &[(i64, f64)], team: i64) -> Option<f64> {
        v.iter().find(|x| x.0 == team).map(|x| x.1)
    }

    /// It is where the clock has it whenever it shows.
    fn on_clock(t: f64, v: &[(i64, f64)]) {
        for &(team, s) in v {
            let clock = waves::place_of(2, 1, team, t).unwrap();
            assert!(
                (s - clock).abs() < 1.0,
                "{t}: {team} at {s}, the clock says {clock}"
            );
        }
    }

    #[test]
    fn it_walks_by_the_clock_and_goes_where_the_waves_meet() {
        // nothing in the way: they meet in the middle
        let mid = whole() / 2.0;
        let scene = |t: f64| Scene {
            blue: wave(100, t, mid - 60.0, 60.0),
            red: wave(200, t, mid - 60.0, 60.0),
            ..Default::default()
        };
        let met = (188..280)
            .map(|k| f64::from(k) * 0.5)
            .find(|t| waves::ends(2, 1, 100, *t).unwrap().1 > mid - 60.0)
            .unwrap();
        let mut c = known();
        let mut seen = vec![];
        run(&mut c, (94.0, 140.0), scene, |t, v| {
            on_clock(t, v);
            if t < met - 1.0 {
                assert_eq!(v.len(), 2, "{t}: both walk");
            }
            if t > met + 4.0 {
                assert!(v.is_empty(), "{t}: they met at {met}");
            }
            seen.push(v.len());
        });
        // gone is gone
        let first = seen.iter().position(|n| *n == 0).unwrap();
        assert!(seen[first..].iter().all(|n| *n == 0));
    }

    #[test]
    fn held_up_it_goes_and_stays_gone() {
        // a champion holds blue's wave at 40 % until 125, then it walks on; red's are dead (in sight)
        let at = whole() * 0.4;
        let scene = |t: f64| Scene {
            blue: wave(100, t, if t < 125.0 { at } else { 1e9 }, 60.0),
            faces: if t < 125.0 { vec![at + 250.0] } else { vec![] },
            ..Default::default()
        };
        // when its first ones by the clock are far past it: the champion's picture hides the ground
        let past = (188..280)
            .map(|k| f64::from(k) * 0.5)
            .find(|t| waves::ends(2, 1, 100, *t).unwrap().1 > at + STUCK)
            .unwrap();
        run(&mut known(), (94.0, 135.0), scene, |t, v| {
            on_clock(t, v);
            if t < past - 4.0 {
                assert!(of(v, 100).is_some(), "{t}: it walks");
            }
            if t > past + 3.0 {
                assert_eq!(of(v, 100), None, "{t}: held up at {past}, gone for good");
            }
        });
    }

    #[test]
    fn a_dead_wave_goes_and_the_fog_hides_only_theirs() {
        let mut c = known();
        // both walk; blue's fall at 104 (no minion, the fog closes in), red's are not seen at all
        let scene = |t: f64| Scene {
            blue: if t < 104.0 {
                wave(100, t, 1e9, 0.0)
            } else {
                vec![]
            },
            fog: Some(if t < 112.0 { 0.0 } else { 1e9 }),
            ..Default::default()
        };
        run(&mut c, (94.0, 118.0), scene, |t, v| {
            on_clock(t, v);
            assert_eq!(of(v, 100).is_some(), t < 106.0, "{t}");
            // … until their place is in sight and bare
            if t < 112.0 {
                assert!(of(v, 200).is_some(), "{t}");
            }
            if t > 114.5 {
                assert_eq!(of(v, 200), None);
            }
        });
    }

    #[test]
    fn a_short_gap_does_not_end_it_nor_does_what_hides_them() {
        let mut c = known();
        // no dot to be read for two seconds; later champions over the whole wave
        let scene = |t: f64| {
            let seen = !(100.0..102.0).contains(&t);
            let head = waves::ends(2, 1, 100, t).unwrap().1;
            Scene {
                blue: if seen { wave(100, t, 1e9, 0.0) } else { vec![] },
                faces: if (104.0..110.0).contains(&t) {
                    (-3..=1).map(|i| head + f64::from(i) * 400.0).collect()
                } else {
                    vec![]
                },
                ..Default::default()
            }
        };
        run(&mut c, (94.0, 114.0), scene, |t, v| {
            on_clock(t, v);
            assert!(of(v, 100).is_some(), "{t}");
        });
    }

    #[test]
    fn not_read_or_other_colours_the_clock_counts() {
        let teams = |c: &mut Cannons, t: f64| -> Vec<i64> {
            let v = c.list(&[], t, "CLASSIC", "MIDDLE", LOOK);
            v.iter().map(|x| x["team"].as_i64().unwrap()).collect()
        };
        // no picture: to the middle
        let mut c = Cannons::default();
        assert_eq!(teams(&mut c, 100.0), [100, 200]);
        assert!(teams(&mut c, 125.0).is_empty());
        // bare ground where your own must be: these dots are not known
        let mut c = Cannons::default();
        run(
            &mut c,
            (94.0, 112.0),
            |_| Scene::default(),
            |t, v| {
                let clock = waves::place_of(2, 1, 100, t).unwrap();
                assert_eq!(v, [(100, clock), (200, clock)]);
            },
        );
        assert!(teams(&mut c, 125.0).is_empty());
    }

    #[test]
    fn a_look_once_a_second_while_one_walks() {
        let mut c = Cannons::default();
        assert!(!c.due(50.0));
        c.list(&[], 95.0, "CLASSIC", "MIDDLE", LOOK);
        assert!(c.due(95.0));
        let px = Pic::new(1e9).0;
        c.look(
            95.0,
            &Map {
                px: &px,
                size: SIZE,
            },
            100,
        );
        assert!(!c.due(95.5) && c.due(96.0));
        // the path: the lane's corners, each when the clock has it there
        let t = Track::new(&waves::under_way(&[], 95.0, "CLASSIC", "MIDDLE", LOOK)[0]);
        let p = t.path();
        let when: Vec<f64> = p.iter().map(|x| x[2].as_f64().unwrap()).collect();
        assert!(when.windows(2).all(|w| w[0] < w[1]) && when.len() >= 2);
    }

    /// A practice tool recording (RS_REC: its file): where the own waves' first dots are on the middle lane
    /// against where the clock has them, around the clock being turned forward.
    #[test]
    #[ignore]
    fn practice_skip() {
        let Some(f) = std::env::var_os("RS_REC") else {
            return;
        };
        let data = crate::buffs::tests::unpack(std::path::Path::new(&f));
        let mut last = 0.0;
        crate::buffs::tests::maps(&data, |t, px, size| {
            let m = Map { px, size };
            let own = 100;
            let lane_no: usize = std::env::var("RS_LANE")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(1);
            let lane = waves::lane(lane_no, own);
            let strip = Strip::read(&m, &lane);
            let side = Side {
                strip: &strip,
                own: true,
                len: lane.last().unwrap().1,
                ours: &[],
            };
            let mut dots: Vec<f64> = side.dots(true).collect();
            dots.sort_by(f64::total_cmp);
            let heads: Vec<String> = (0..200)
                .filter_map(|w| {
                    waves::ends(w, lane_no, own, t)
                        .filter(|e| e.1 > 0.0 && e.0 < lane.last().unwrap().1)
                        .map(|e| format!("w{w}:{:.0}-{:.0}", e.0, e.1))
                })
                .collect();
            let foes: Vec<f64> = side.dots(false).collect();
            println!(
                "{t:7.1} (+{:.1}) mine {:?} | theirs {} | clock {}",
                t - last,
                dots.iter().map(|d| *d as i64).collect::<Vec<_>>(),
                foes.len(),
                heads.join(" ")
            );
            last = t;
        });
    }

    /// The recordings (RS_RECS: their folder), judged by the dots in each whole map: how often a wave that
    /// plainly walks freely has no symbol, how often one plainly held up still has one. The clock alone beside it.
    /// Their maps are 5 s apart, far fewer looks than in a game.
    /// cargo test replay_cannons -- --ignored --nocapture
    #[test]
    #[ignore]
    fn replay_cannons() {
        let Some(dir) = std::env::var_os("RS_RECS") else {
            return;
        };
        // [clock, now]: walking freely, of those without a symbol; held up, of those with one; shown
        let mut sum = [[0u32; 5]; 2];
        let (mut took, mut looks) = (std::time::Duration::ZERO, 0u32);
        let files = std::fs::read_dir(dir).unwrap();
        for f in files.filter_map(|f| Some(f.ok()?.path())) {
            if !f.to_string_lossy().ends_with("map11.rsr.gz") {
                continue;
            }
            let data = crate::buffs::tests::unpack(&f);
            // (the practice tool's clock was turned forward)
            if data.windows(12).take(200).any(|w| w == b"PRACTICETOOL") {
                continue;
            }
            let mut c = Cannons::default();
            let mut own = 0;
            crate::buffs::tests::maps(&data, |t, px, size| {
                if !(30.0..900.0).contains(&t) {
                    return;
                }
                if own == 0 {
                    // your own base is in sight
                    let base = |x: usize, y: usize| -> u32 {
                        let at = |k: usize| ((x + k % 14) * size / 100, (y + k / 14) * size / 100);
                        let g = |(x, y): (usize, usize)| u32::from(px[(y * size + x) * 4 + 1]);
                        (0..196).map(at).map(g).sum()
                    };
                    own = if base(8, 78) > base(78, 8) { 100 } else { 200 };
                }
                let m = Map { px, size };
                c.list(&[], t, "CLASSIC", "", LOOK);
                let from = std::time::Instant::now();
                c.look(t, &m, own);
                took += from.elapsed();
                looks += 1;
                let shown = c.list(&[], t, "CLASSIC", "", LOOK);
                for x in &c.tracks {
                    let lane = waves::lane(x.lane, own);
                    let (strip, mine) = (Strip::read(&m, &lane), x.team == own);
                    let side = Side {
                        strip: &strip,
                        own: mine,
                        len: lane.last().unwrap().1,
                        ours: &[],
                    };
                    let head = |w| waves::ends(w, x.lane, x.team, t).map_or(-1.0, |e| e.1);
                    let (next, lead) = (head(x.wave + 1) + SLACK, head(x.wave));
                    let dots: Vec<f64> = side
                        .dots(true)
                        .filter(|&d| d > next && d < lead + SLACK)
                        .collect();
                    if dots.len() < 2 {
                        continue;
                    }
                    let foe = side.dots(false).reduce(f64::min);
                    // its first ones (nothing hides more of them before it)
                    let first = dots
                        .iter()
                        .copied()
                        .reduce(f64::max)
                        .filter(|f| side.share_open(f + 180.0, f + 480.0) > 0.7);
                    let free = first.is_some_and(|f| (lead - f).abs() < 400.0)
                        && foe.is_none_or(|o| o > lead + 1000.0);
                    let held = first.is_some_and(|f| {
                        lead - f > 1200.0 && side.share_open(f + 200.0, lead) > 0.7
                    });
                    let id = format!("{}-{}-{}", x.team, x.lane, x.wave);
                    let now = shown.iter().any(|v| v["id"] == id);
                    for (n, on) in sum.iter_mut().zip([t < x.mid, now]) {
                        n[0] += u32::from(free);
                        n[1] += u32::from(free && !on);
                        n[2] += u32::from(held);
                        n[3] += u32::from(held && on);
                        n[4] += u32::from(on);
                    }
                }
            });
        }
        for (who, n) in ["clock", "now"].into_iter().zip(sum) {
            println!(
                "{who}: walking freely {} without a symbol {}, held up {} with one {}, shown {}",
                n[0], n[1], n[2], n[3], n[4]
            );
        }
        println!("{looks} looks, {:?} each", took / looks.max(1));
        // 15.12.2026: walking freely 1313, without a symbol 2 (the clock alone 30); held up 58, still with one
        // 10 – the recordings' maps are 5 s apart, so the two looks it takes are 5–10 s here, 1–2 s in a game
        assert!(sum[1][1] * 20 < sum[1][0] && sum[1][3] * 4 < sum[1][2]);
    }
}
