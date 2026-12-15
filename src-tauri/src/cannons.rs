//! The cannon minions' symbols on the minimap: each walks with its wave as far as that really gets, stops
//! where it fights and goes when the wave is dead.
//!
//! `waves.rs` knows when and how a wave walks; that is right to a few pixels as long as nothing holds it
//! up, and it is what counts until the minimap clearly says otherwise. The minimap draws every minion in
//! sight as the same small dot, flat in one colour (blue: yours, red: theirs, on either side of the map),
//! so the cannon itself can't be told from the others: the symbol goes with its wave. One look unrolls a
//! lane (`Strip`): where the dots are, and where the ground is bare – anything else hides it: champions,
//! towers, pings, symbols. Then for each wave (`Track::see`):
//! - it is never before its own first dot, never past the other team's first one, and nowhere on bare
//!   ground without a dot; what is hidden can be anywhere in there;
//! - the two cannons of a wave never pass each other: hidden both, they stand where their symbols meet;
//! - it is gone when there is bare ground around it and no dot, in several looks over some seconds (theirs:
//!   only ground in sight; in the fog it walks on) – and back as soon as dots show it was wrong;
//! - once the next wave has come up to it nobody can tell them apart: its end.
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
/// A fighting wave's cannon is this far behind its first minions, and before the enemy's.
const REAR: f64 = 450.0;
const GAP: f64 = 550.0;
/// A dot this far before a walking wave's first one is still its own.
const SLACK: f64 = 250.0;
/// So far around a symbol its wave's dots are looked for.
const AROUND: f64 = 1200.0;
/// Waves with their first dots closer than this fight.
const FIGHT: f64 = 1300.0;
/// The symbol is put right when it is off by more than this.
const OFF: f64 = 180.0;
/// Bare ground shorter than this between hidden pieces counts as hidden.
const CLEFT: f64 = 350.0;
/// Their minions this far past a symbol that stands: its wave is dead.
const PASSED: f64 = 600.0;
/// No limit on the way.
const FAR: f64 = 1e6;

/// Nothing there: gone after so many looks in a row over so many seconds …
const EMPTY: (u32, f64) = (2, 3.0);
/// … before the waves can have met …
const SURELY: (u32, f64) = (3, 5.0);
/// … when that was wrong once (our symbol had covered it) …
const COVERED: (u32, f64) = (5, 10.0);
/// … and with one of their minions past it.
const PAST: (u32, f64) = (2, 0.8);
/// A front not seen any more counts this long (s).
const KEPT: f64 = 40.0;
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

    /// Between your first dot and their first one, when they are close: there the waves fight.
    fn front(&self) -> Option<f64> {
        let (own, foe) = (*self.dots[0].last()?, *self.dots[1].first()?);
        (foe - own < FIGHT).then_some((own + foe) / 2.0)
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
    /// How far on from `a` towards `b` it can have come without showing. Under a symbol of ours the ground
    /// is as beside it.
    fn unseen_to(&self, a: f64, b: f64) -> f64 {
        let (mut end, mut at, mut open) = (a, a, false);
        while at < b {
            if !self.covered(at) {
                open = self.open(at);
            }
            if !open {
                end = at;
            } else if at - end >= CLEFT {
                return end;
            }
            at += self.strip.unit;
        }
        b
    }
    /// How far what hides the ground at `s` goes on (`s` itself when it is bare).
    fn hidden_to(&self, s: f64) -> f64 {
        let (mut end, mut at) = (s, s);
        while at < self.len && at - end < CLEFT {
            if self.ground(at) == Ground::Hidden || self.covered(at) {
                end = at;
            }
            at += self.strip.unit;
        }
        end
    }
}

/// How a symbol goes on.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Plan {
    /// as the clock says (waves.rs)
    Clock,
    /// on from a place at a time, up to another place
    Walk(f64, f64, f64),
    Stand(f64),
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
    plan: Plan,
    /// where it was at the last look: when, how far along
    held: Option<(f64, f64)>,
    /// the first of its wave's dots at the last look: the same
    first: Option<(f64, f64)>,
    /// nothing there: since when, in how many looks
    empty: Option<(f64, u32)>,
    gone: bool,
    /// it was gone and then seen again
    back: bool,
    /// the next wave has come up to it
    over: bool,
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
            plan: Plan::Clock,
            held: None,
            first: None,
            empty: None,
            gone: false,
            back: false,
            over: false,
        }
    }
    fn side(&self) -> bool {
        self.lane != 1
    }
    fn speed(&self) -> f64 {
        waves::speed(self.at)
    }
    fn clock(&self, t: f64) -> f64 {
        waves::walked(self.wave, self.at, self.side(), t - self.start)
    }
    /// How far it is on its way at `t`.
    fn way(&self, t: f64) -> f64 {
        match self.plan {
            Plan::Clock => self.clock(t),
            Plan::Walk(s, from, to) => (s + self.speed() * (t - from)).min(to),
            Plan::Stand(s) => s,
        }
    }
    /// The path for the page: [x, y, when there] …; a single point: it stands.
    fn path(&self, plan: Plan) -> Vec<Value> {
        let lane = waves::lane(self.lane, self.team);
        let point = |s: f64, t: f64| {
            let (x, y) = place(&lane, s);
            let r = |v: f64, k: f64| (v * k).round() / k;
            json!([r(x / WORLD, 1e4), r(1.0 - y / WORLD, 1e4), r(t, 100.0)])
        };
        let corners = lane.iter().map(|c| c.1);
        match plan {
            Plan::Clock => corners
                .map(|d| {
                    let t = waves::needs(self.wave, self.at, self.side(), d);
                    point(d, self.start + t)
                })
                .collect(),
            Plan::Stand(s) => vec![point(s, 0.0)],
            Plan::Walk(s, from, to) => {
                let there = |d: f64| from + (d - s) / self.speed();
                // (the page's clock may lag a little behind: it is there before too)
                let mut out = vec![point(s, from - 5.0), point(s, from)];
                out.extend(
                    corners
                        .filter(|&d| d > s + 1.0 && d < to)
                        .map(|d| point(d, there(d))),
                );
                // held up there: it waits for the next look
                if to < FAR {
                    out.extend([point(to, there(to)), point(to, there(to) + 10.0)]);
                }
                out
            }
        }
    }

    /// It is at `s` now and can walk on to `to`; the plan stays as long as it says about that.
    fn put(&mut self, t: f64, s: f64, to: f64) {
        self.held = Some((t, s));
        let off = (self.way(t) - s).abs() > OFF;
        // it gets there before the next look or two
        let near = to < s + 2.0 * self.speed();
        self.plan = match self.plan {
            Plan::Stand(o) if to <= s + 1.0 && (o - s).abs() < OFF => return,
            _ if to <= s + 1.0 => Plan::Stand(s),
            _ if !near && (s - self.clock(t)).abs() < OFF => Plan::Clock,
            Plan::Walk(_, _, end) if !off && (end - to).abs() < OFF => return,
            Plan::Walk(_, _, end) if !off && !near && end >= FAR => return,
            _ => Plan::Walk(s, t, if near { to } else { FAR }),
        };
    }

    /// One look at its lane; `front`: where the waves fight, as far as known.
    fn see(&mut self, t: f64, look: &Side, front: Option<f64>) {
        let (clock, v) = (self.clock(t), self.speed());
        // on from where it was; what holds it up is seen below
        let mut s = match (self.plan, self.held) {
            (Plan::Clock, _) | (_, None) => clock,
            (_, Some((at, s))) => (s + v * (t - at)).min(clock),
        };
        let was = self.held.map_or(s, |h| h.1).min(s);
        // the first of the dots that can be its wave's: not the next wave's, none is faster than the clock
        let head = |w: u32| waves::ends(w, self.lane, self.team, t).map_or(0.0, |e| e.1) + SLACK;
        let next = if clock > 4000.0 {
            head(self.wave + 1)
        } else {
            -1.0
        };
        if s < next || s > look.len {
            (self.over, self.gone) = (true, true);
            return;
        }
        let walks = head(self.wave);
        let first = look
            .dots(true)
            .filter(|&d| d > next && d < walks)
            .reduce(f64::max);
        let foe = look.dots(false).reduce(f64::min);
        // theirs past where it stands and none of its own in sight: it fell
        let passed = if first.is_none() && matches!(self.plan, Plan::Stand(_)) {
            look.dots(false).filter(|&f| f < was - PASSED).count()
        } else {
            0
        };
        // how far it can be now, and what stands in its way
        let (mut cap, mut wall) = (clock, FAR);
        if passed > 0 {
            wall = was;
        } else if let Some(f) = foe {
            wall = f - GAP;
        }
        if let Some(f) = first {
            // others of it may be hidden before that dot: as far as these can be
            let to = look.hidden_to(f + 150.0);
            let hidden = to > f + 150.0;
            let most = match front {
                Some(at) if hidden && at > f && at < to => at,
                _ if hidden => (f + to) / 2.0,
                _ => f,
            } - REAR;
            // (our own symbol over them: it stays)
            let over = f < was && look.covered(f + 250.0);
            let most = if over { most.max(was) } else { most };
            cap = cap.min(most);
            // (a walking wave's first one is that far before the cannon)
            s = s.max(f - (walks - SLACK - clock));
            // they don't come on: they fight, or hit a tower
            let halts = self.first.is_some_and(|(at, o)| f - o < 0.4 * v * (t - at));
            if halts {
                wall = wall.min(most);
            }
        } else {
            // none in sight: it doesn't leave what hides it without showing
            let end = s + 2.0 * v;
            let to = look.unseen_to(was, end);
            let to = if to < end { to } else { FAR };
            let to = front.map_or(to, |f| to.min(f - REAR));
            wall = wall.min(to.max(was));
        }
        self.first = first.map(|f| (t, f));
        let s = s.min(cap).min(wall).max(0.0);
        self.put(t, s, wall);

        // is it still there?
        if first.is_some_and(|f| f > s - AROUND) {
            self.empty = None;
            self.back |= self.gone;
            self.gone = false;
            return;
        }
        if passed == 0 && look.share_open(s - 600.0, s + 600.0) < 0.7 {
            return;
        }
        let (since, n) = self.empty.map_or((t, 1), |(since, n)| (since, n + 1));
        self.empty = Some((since, n));
        let (looks, secs) = if passed > 0 {
            PAST
        } else if self.back {
            COVERED
        } else if t < self.mid - 2.5 {
            SURELY
        } else {
            EMPTY
        };
        self.gone |= passed > 1 || n >= looks && t - since >= secs;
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
    /// where the waves last fought in each lane (from your nexus on), and when
    fronts: [Option<(f64, f64)>; 3],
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
            .retain(|t| now >= t.start && now < t.start + 240.0);
        let read = self.looked.is_some_and(|l| (now - l).abs() < FRESH);
        // the minimap says what the dots of your own waves should
        let sure = self.sure[0] > 2 * self.sure[1];
        let plan = |t: &Track| {
            let shows = match (sure, read) {
                (true, true) => !t.gone,
                // the clock alone, to the middle
                (true, false) => !t.gone && now < t.mid,
                (false, _) => now < t.mid,
            };
            shows.then_some(if sure && read { t.plan } else { Plan::Clock })
        };
        self.tracks
            .iter()
            .filter_map(|t| {
                Some(json!({
                    "obj": "cannon", "team": t.team, "path": t.path(plan(t)?),
                    "id": format!("{}-{}-{}", t.team, t.lane, t.wave),
                }))
            })
            .collect()
    }

    /// Time for another look: about once a second, while a wave is on its way.
    pub fn due(&self, now: f64) -> bool {
        self.looked.is_none_or(|l| (now - l).abs() >= EVERY)
            && self.tracks.iter().any(|t| !t.over && now >= t.start)
    }

    /// One picture of the minimap at game time `t`; `own`: your team.
    pub fn look(&mut self, t: f64, m: &Map, own: i64) {
        self.looked = Some(t);
        for ln in 0..3 {
            let on = |c: &Track| c.lane == ln && !c.over && t >= c.start;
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
                let at = c.clock(t);
                if (1500.0..4500.0).contains(&at) {
                    let dot = strip.dots[0].iter().any(|d| (d - at).abs() < AROUND);
                    let open = side(true).share_open(at - 500.0, at + 500.0) > 0.8;
                    self.sure[0] += u32::from(dot);
                    self.sure[1] += u32::from(!dot && open);
                }
            }
            let old = self.fronts[ln].filter(|f| t - f.1 < KEPT);
            self.fronts[ln] = strip.front().map(|f| (f, t)).or(old);
            let front = self.fronts[ln].map(|f| f.0).or_else(|| {
                let (i, j) = self.met(ln, t, own, len)?;
                Some((self.tracks[i].way(t) + len - self.tracks[j].way(t)) / 2.0)
            });
            for c in self.tracks.iter_mut().filter(|c| on(c)) {
                let side = side(c.team == own);
                c.see(t, &side, front.map(|f| side.turn(f)));
            }
            // the two never pass each other
            if let Some((i, j)) = self.met(ln, t, own, len) {
                let at = (self.tracks[i].way(t) + len - self.tracks[j].way(t)) / 2.0;
                for (k, at) in [(i, at), (j, len - at)] {
                    let s = (at - GAP / 2.0).max(0.0);
                    if (self.tracks[k].way(t) - s).abs() > OFF / 2.0 {
                        self.tracks[k].plan = Plan::Stand(s);
                    }
                    self.tracks[k].put(t, s, s);
                }
            }
        }
    }

    /// The two cannons of a wave, yours and theirs, as far as their symbols have come up to each other.
    fn met(&self, lane: usize, t: f64, own: i64, len: f64) -> Option<(usize, usize)> {
        let on = |c: &Track| c.lane == lane && !c.gone && t >= c.start;
        let c = &self.tracks;
        (0..c.len())
            .filter(|&i| c[i].team == own && on(&c[i]))
            .find_map(|i| {
                let j = c
                    .iter()
                    .position(|b| b.wave == c[i].wave && b.team != own && on(b))?;
                (c[i].way(t) + c[j].way(t) + GAP * 0.8 > len).then_some((i, j))
            })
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
            assert!(c.due(t));
            c.look(
                t,
                &Map {
                    px: &p.0,
                    size: SIZE,
                },
                100,
            );
            each(t, &shown(c, t));
            t += 1.0;
        }
    }
    fn of(v: &[(i64, f64)], team: i64) -> Option<f64> {
        v.iter().find(|x| x.0 == team).map(|x| x.1)
    }

    #[test]
    fn it_stops_where_its_wave_fights_and_goes_on_with_it() {
        // the lane is pushed: they fight at 60 % of blue's way until 125, then red's are dead
        let at = whole() * 0.6;
        for apart in [90.0, 130.0, 170.0] {
            let scene = |t: f64| {
                let on = if t < 125.0 { 0.0 } else { (t - 125.0) * 350.0 };
                let red = wave(200, t, whole() - at - 60.0, apart);
                Scene {
                    blue: wave(100, t, at - 60.0 + on, apart),
                    red: if t < 125.0 { red } else { vec![] },
                    ..Default::default()
                }
            };
            run(&mut Cannons::default(), (94.0, 136.0), scene, |t, v| {
                let blue = of(v, 100).expect("its wave lives");
                let front = at + (t - 125.0).max(0.0) * 350.0;
                assert!(blue < front, "{t}: {blue} past its first ones");
                if t < 125.0 {
                    let red = of(v, 200).expect("its wave lives");
                    assert!(blue + red < whole(), "{t}: past each other");
                }
                if t > 120.0 {
                    assert!(blue > front - 1300.0, "{t}: {blue} far behind");
                }
                if t > 132.0 {
                    assert_eq!(of(v, 200), None, "dead, its place in sight");
                }
            });
        }
    }

    #[test]
    fn under_champions_they_stand_where_they_met() {
        let mut c = Cannons::default();
        let mid = whole() / 2.0;
        // two champions over the whole fight
        let scene = |t: f64| Scene {
            blue: wave(100, t, mid - 60.0, 60.0),
            red: wave(200, t, mid - 60.0, 60.0),
            faces: (-2..=2).map(|i| mid + f64::from(i) * 500.0).collect(),
            ..Default::default()
        };
        run(&mut c, (94.0, 135.0), scene, |t, v| {
            let (a, b) = (of(v, 100).unwrap(), of(v, 200).unwrap());
            assert!(a + b < whole(), "{t}: {a} {b} past each other");
            if t > 118.0 {
                assert!((a - mid).abs() < 1300.0 && (b - mid).abs() < 1300.0);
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
            assert_eq!(of(v, 100).is_some(), t < 109.0, "{t}");
            // … until their place is in sight and bare
            if t < 112.0 {
                assert!(of(v, 200).is_some(), "{t}");
            }
            if t > 117.5 {
                assert_eq!(of(v, 200), None);
            }
        });
    }

    #[test]
    fn short_gaps_do_not_end_it_and_it_comes_back_when_seen() {
        let mut c = known();
        // no dot to be read for two seconds, later for eight
        let scene = |t: f64| {
            let seen = !(100.0..102.0).contains(&t) && !(104.0..112.0).contains(&t);
            Scene {
                blue: if seen { wave(100, t, 1e9, 0.0) } else { vec![] },
                ..Default::default()
            }
        };
        run(&mut c, (94.0, 114.0), scene, |t, v| {
            let shown = of(v, 100);
            if t < 108.0 || t >= 112.0 {
                let clock = waves::place_of(2, 1, 100, t).unwrap();
                assert!((shown.expect("alive") - clock).abs() < 400.0, "{t}");
            } else if t > 110.0 {
                assert_eq!(shown, None);
            }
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
        // the path: there before it is due, at its end until the next looks
        let mut t = Track::new(&waves::under_way(&[], 95.0, "CLASSIC", "MIDDLE", LOOK)[0]);
        t.put(100.0, 1000.0, 1500.0);
        assert_eq!(t.plan, Plan::Walk(1000.0, 100.0, 1500.0));
        let p = t.path(t.plan);
        assert!(
            p[0][2].as_f64().unwrap() < 100.0 && p.last().unwrap()[2].as_f64().unwrap() > 110.0
        );
        assert_eq!(t.way(130.0), 1500.0);
    }

    /// The recordings (RS_RECS: their folder), judged by the dots in each whole map: how often a wave that
    /// is plainly there has no symbol, how often one is past its wave or theirs. The clock alone beside it.
    /// Their maps are 5 s apart, far fewer looks than in a game.
    /// cargo test replay_cannons -- --ignored --nocapture
    #[test]
    #[ignore]
    fn replay_cannons() {
        let Some(dir) = std::env::var_os("RS_RECS") else {
            return;
        };
        // [clock, now]: alive before they met, without a symbol; alive after, without; shown, past, bare
        let mut sum = [[0u32; 7]; 2];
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
                    let head = |w| waves::ends(w, x.lane, x.team, t).map_or(-1.0, |e| e.1 + SLACK);
                    let (next, walks) = (head(x.wave + 1), head(x.wave));
                    let dots: Vec<f64> =
                        side.dots(true).filter(|&d| d > next && d < walks).collect();
                    let foe = side.dots(false).reduce(f64::min);
                    let first = dots.iter().copied().reduce(f64::max);
                    // (nothing hides more of them before it)
                    let first = first.filter(|f| side.share_open(f + 180.0, f + 480.0) > 0.7);
                    let met = foe.is_some_and(|f| f < x.clock(t) + 1600.0);
                    let id = format!("{}-{}-{}", x.team, x.lane, x.wave);
                    let now = shown.iter().any(|v| v["id"] == id).then(|| x.way(t));
                    let clock = (t < x.mid).then(|| x.clock(t));
                    for (n, at) in sum.iter_mut().zip([clock, now]) {
                        if dots.len() > 1 {
                            n[usize::from(met) * 2] += 1;
                            n[usize::from(met) * 2 + 1] += u32::from(at.is_none());
                        }
                        let Some(s) = at else { continue };
                        n[4] += 1;
                        let past = |d: Option<f64>, by: f64| d.is_some_and(|d| s > d + by);
                        n[5] += u32::from(past(foe, 100.0) || dots.len() > 1 && past(first, 300.0));
                        let bare = side.share_open(s - 600.0, s + 600.0) > 0.7;
                        n[6] += u32::from(bare && !side.dots(true).any(|d| (d - s).abs() < AROUND));
                    }
                }
            });
        }
        for (who, n) in ["clock", "now"].into_iter().zip(sum) {
            println!(
                "{who}: not met {} without a symbol {}, met {} without {}, shown {} past {} on bare ground {}",
                n[0], n[1], n[2], n[3], n[4], n[5], n[6]
            );
        }
        println!("{looks} looks, {:?} each", took / looks.max(1));
        assert!(sum[1][1] * 10 < sum[0][1] && sum[1][5] * 50 < sum[1][4]);
    }
}
