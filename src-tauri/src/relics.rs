//! Health relic timers in ARAM (Howling Abyss, Koeshin's Crossing, Butcher's Bridge; also Mayhem)
//! and the plant in the middle of Butcher's Bridge. The game's Live Client Data API says nothing
//! about them; Rift Switch reads only what the player sees: the minimap's pixels (relic_eye.rs) and
//! the timers above the scoreboard while the player holds Tab. No memory, no input to the game.
//!
//! The rules (docs "Anforderung ARAM-Relikt-Timer", 2026-12-10): the plus on the minimap is the last
//! known state, live only in sight and free. A pickup is never seen – the champion's icon always lies
//! over the plus then; only when the spot is free again does it show whether the plus is still there.
//! So a pickup lies in a window: from the last free look with the plus to the first free look
//! without. The fog keeps the plus as it was; on coming back into sight a missing plus was taken
//! some time in the fog. Tab overrides everything and teaches the respawn time D. When a time is not
//! known for sure the display says so ("~", "?") instead of guessing.
//!
//! A first try (taken out 2026-12-08) took a missing plus for a pickup at once: the fog, icons and
//! pings fooled it. Here only a window closed in sight ever starts a timer.
use super::*;
use crate::relic_eye::{Look, Map, Thing, LIT};

/// The four relics' spots on the minimap (measured 2026-12-08 on a 510 px minimap; the same on all
/// three ARAM maps within the screenshots' half a percent), in the order the game's own Tab display
/// lists their timers: blue by its base, blue towards the middle, red towards the middle, red by its
/// base. The game's chat calls the ones by a base "Inner", the two in the middle "Outer" (pings
/// read against Tab 2026-12-11).
const SPOTS: [(f64, f64); 4] = [
    (0.376, 0.694),
    (0.459, 0.600),
    (0.588, 0.471),
    (0.694, 0.388),
];
/// When each first appears (game time): the two in the middle at 1:45, the ones by the bases at 2:30.
const FIRST: [f64; 4] = [150.0, 105.0, 105.0, 150.0];
/// The plant below the middle of Butcher's Bridge (measured on captures).
const PLANT: (f64, f64) = (0.548, 0.564);
/// Seconds from a relic taken to the next one on its spot, the start value until Tab has taught a
/// better one (Tab taught 93–95 s; 92 put the eye's timers closest to Tab in 9 recorded games – the
/// pickup is seen a moment late, 2026-12-15; 90 had them 3–4 s early).
pub const RELIC_BACK: f64 = 92.0;
/// The plant: gone 57–60 s (measured 2026-12-08); the game shows a yellow hourglass for its last
/// 2–3 s.
pub const PLANT_BACK: f64 = 60.0;
const PLANT_LAST: f64 = 2.5;
/// The first seconds of a game: the loading screen, no minimap yet.
const SETTLE: f64 = 15.0;
/// Pictures after a grey map are trusted from this many seconds on.
const SETTLE_GREY: f64 = 2.0;
/// The plant's ground in sight (it lies on the dark river: 80–120, the fog ~ 60).
const LIT_PLANT: f64 = 100.0;
/// "Plus gone" counts only when it is gone this long without a break (rule 1).
pub const DEBOUNCE: f64 = 0.4;
/// Gone from one look to the next with nothing seen over it, or with only a ping over it before: no
/// pickup is that quick (a champion's icon lies over the plus a while then) – something not known
/// hides it, so it counts only when gone this long. The ping wheel held over the minimap did so for up
/// to a second (pings on the relics, 2026-12-11: six false pickups in half a minute).
pub const HIDDEN: f64 = 2.0;
/// Darker than the fog ever is (0.30 of the ground in sight at the least, four ARAM games measured
/// 2026-12-11): something dark lies over the minimap – the ping wheel's disc (0.11–0.21), the grey
/// while the player is dead. Such a look says nothing, like no picture.
pub const DARK: f64 = 0.25;
/// A spawn comes a moment late at most: due and not there after this, it was taken (or is not known).
const DUE_SLACK: f64 = 2.0;
/// A pickup read under an icon: the plus free again within this long – it was only hidden.
const UNDO: f64 = 30.0;
/// A plus under an icon counts as the relic this long after its time (a champion waiting on it).
const DUE_WINDOW: f64 = 10.0;
/// An icon on the spot this long after its time: taken the moment it came.
const SPAWN_COVER: f64 = 4.0;

/// How sure a running timer is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sure {
    /// a window up to 1 s, or Tab
    Exact,
    /// a window of 1–5 s (2 s after the fog): "~0:45"
    About,
    /// a wider window: "~0:45" too, the latest time, with the Tab hint ("≤" until 2026-12-11 – read
    /// as confusing)
    Latest,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum St {
    /// before its first spawn (rule 9)
    NotYet,
    /// there: seen in sight, or the last known state in the fog
    Up,
    /// something lies over it since `from`, the last look it was seen
    Covered { from: f64 },
    /// taken: back between `lo` and `hi`; `took` the pickup's window (to learn D from Tab)
    Down {
        lo: f64,
        hi: f64,
        sure: Sure,
        took: Option<(f64, f64)>,
    },
    /// its time ran out in the fog: up from `lo` on, not seen yet (rule 7)
    Expected { lo: f64 },
    /// not known: a start in the middle of a game, a timer that proved wrong (rule 11)
    Unknown,
}

struct Spot {
    at: (f64, f64),
    thing: Thing,
    first: f64,
    st: St,
    /// the last look with the plus seen free in sight
    seen: Option<f64>,
    /// the last look was not in sight (fog, or no picture): the next look in sight is a reveal
    blind: bool,
    /// the first look in sight after the fog, until the plus is seen or missed there
    reveal: Option<f64>,
    /// the first free look without the plus (rule 1)
    missing: Option<f64>,
    /// that look came right after one with the plus free (or a dark one): gone so suddenly it is
    /// only hidden until HIDDEN
    sudden: bool,
    /// the last look showed the plus free, only a ping over it, or was too dark to tell
    hid: bool,
    /// in sight without a break since then (None: in the fog now)
    sight: Option<f64>,
    /// seen under an icon, then gone under it at this look: the pickup's moment, once the icon goes
    /// and the plus is still not there
    gone: Option<f64>,
    /// Tab readings in a row without a time for this relic while it is due (it is there)
    tab_miss: u8,
    /// the running timer is a guess (an icon on the spot when it came): a free plus undoes it
    /// whenever it shows
    guess: bool,
    /// the ground's brightness here in sight (the fog is darker)
    lit: f64,
    /// the plant: nothing shown until it was seen once
    quiet: bool,
}

impl Spot {
    fn new(at: (f64, f64), thing: Thing, first: f64) -> Self {
        Spot {
            at,
            thing,
            first,
            st: if thing == Thing::Plant {
                St::Unknown
            } else {
                St::NotYet
            },
            seen: None,
            blind: true,
            reveal: None,
            missing: None,
            sudden: false,
            hid: false,
            sight: None,
            gone: None,
            tab_miss: 0,
            guess: false,
            lit: if thing == Thing::Plant {
                LIT_PLANT
            } else {
                LIT
            },
            quiet: thing == Thing::Plant,
        }
    }

    /// When it is back: the first spawn, or the window of a timer (lo, hi).
    fn due(&self) -> (f64, f64) {
        match self.st {
            St::Down { lo, hi, .. } => (lo, hi),
            _ => (self.first, self.first),
        }
    }

    /// A pickup in the window [a, b] (game time): back after `d`, as sure as the window is narrow
    /// (rule 3).
    fn taken(&mut self, a: f64, b: f64, d: f64) {
        self.guess = false;
        let w = b - a;
        let sure = if w <= 1.0 {
            Sure::Exact
        } else if w <= 5.0 {
            Sure::About
        } else {
            Sure::Latest
        };
        self.st = St::Down {
            lo: a + d,
            hi: b + d,
            sure,
            took: Some((a, b)),
        };
    }

    /// Missing on coming back into sight at `r`: taken in the fog after `up` (the earliest it was
    /// there), so back between max(up + D, r) and r + D (rule 5).
    fn taken_in_fog(&mut self, up: f64, r: f64, d: f64) {
        self.guess = false;
        let (lo, hi) = ((up + d).max(r), r + d);
        self.st = St::Down {
            lo,
            hi,
            sure: if hi - lo <= 2.0 {
                Sure::About
            } else {
                Sure::Latest
            },
            took: Some((up, r)),
        };
    }

    /// The plus not there at this look: since when, once it was gone long enough to count (rule 1;
    /// HIDDEN when it went suddenly).
    fn gone_for(&mut self, t: f64) -> Option<f64> {
        if self.missing.is_none() {
            self.missing = Some(t);
            self.sudden = self.hid;
        }
        let since = self.missing?;
        let need = if self.sudden { HIDDEN } else { DEBOUNCE };
        (t - since >= need).then_some(since)
    }

    /// One look at game time `t` (None: no picture – the game not in front, a grey map).
    fn step(&mut self, t: f64, look: Option<Look>, d: f64) {
        let Some(l) = look.filter(|l| !l.fog) else {
            // the fog, or nothing seen: the plus there is the last known state (rules 4, 7, 8)
            self.blind = true;
            self.sight = None;
            let Some(l) = look else {
                self.missing = None;
                return;
            };
            // In the fog the game draws a respawn (recorded 2026-12-08: the red outer relic's first
            // spawn appeared there) – and no plus where it was gone when the sight went: a plus
            // missing in the fog is a pickup, a plus drawn there only the last state (not seen now).
            if l.plus {
                self.missing = None;
                let appeared = match self.st {
                    St::NotYet => t >= self.first - 2.0,
                    St::Expected { .. } | St::Unknown => true,
                    St::Down { lo, .. } => t >= lo - 2.0,
                    _ => false,
                };
                if appeared {
                    self.seen = Some(t);
                    self.quiet = false;
                    self.st = St::Up;
                } else if let St::Covered { from } = self.st {
                    // under an icon when the sight went, and drawn: up, last seen then
                    self.seen = Some(from.max(self.seen.unwrap_or(from)));
                    self.st = St::Up;
                }
                return;
            }
            if let St::Up | St::Covered { .. } = self.st {
                // gone in the fog: taken between the last look it was drawn and this one
                if let Some(since) = self.gone_for(t) {
                    let from = match self.st {
                        St::Covered { from } => from.max(self.seen.unwrap_or(from)),
                        _ => self.seen.unwrap_or(since),
                    };
                    let end = self.gone.take().unwrap_or(since);
                    self.missing = None;
                    self.taken(from, end, d);
                }
                return;
            }
            self.missing = None;
            self.st = match self.st {
                St::Down { lo, hi, .. } if t >= hi => St::Expected { lo },
                // due a whole respawn ago and still not seen: it may have come and gone – not known
                St::Expected { lo } if t > lo + d => St::Unknown,
                St::NotYet if t >= self.first => St::Expected { lo: self.first },
                s => s,
            };
            return;
        };
        if self.blind {
            self.blind = false;
            self.reveal = Some(t);
        }
        if self.sight.is_none() {
            self.sight = Some(t);
        }
        // a plus before it can be there (before the first spawn, before a known time is up) is
        // something else: green in a champion's icon (recorded 2026-12-10 on Koeshin's Crossing –
        // it hid a running timer)
        let early = match self.st {
            St::NotYet => t < self.first - 2.0,
            St::Down { lo, .. } => t < lo - 2.0,
            _ => false,
        };
        // a pickup read from a plus gone under an icon, and the plus free again soon after: the icon
        // only hid it
        if let St::Down {
            took: Some((_, b)), ..
        } = self.st
        {
            if l.plus && !l.occ && (t < b + UNDO || self.guess) {
                self.guess = false;
                self.missing = None;
                self.seen = Some(t);
                self.st = St::Up;
                return;
            }
        }
        if l.plus && early {
            return;
        }
        // green under an icon counts only where the relic is up, or around its time (a champion
        // waiting on it): champions' icons have green in them (it hid a timer – recorded 2026-12-10)
        let around = match self.st {
            St::Up | St::Covered { .. } => true,
            St::NotYet => t < self.first + DUE_WINDOW,
            St::Down { hi, .. } => t < hi + DUE_WINDOW,
            St::Expected { lo } => t < lo + DUE_WINDOW,
            St::Unknown => false,
        };
        if l.plus && l.occ && !around {
            self.missing = None;
            return;
        }
        if l.plus {
            self.missing = None;
            self.gone = None;
            if !l.occ {
                // there and free: whatever was before, it is up now
                self.seen = Some(t);
                self.reveal = None;
                self.quiet = false;
                self.st = St::Up;
            } else {
                // there, under something: up as long as it can be seen; the window starts now
                self.reveal = None;
                self.quiet = false;
                self.st = St::Covered { from: t };
            }
            return;
        }
        // an icon on the spot the moment it comes: taken at once – champions wait on it in a fight
        // (recorded 2026-12-10 on Butcher's Bridge: twice under a fight for 40 and 90 s, Tab told it
        // was taken within seconds; a grey 0:00 stood all that time). A plus free soon after undoes it.
        // Not the plant: it was still there in two of three such fights (recorded 2026-12-10 and -14).
        if l.occ && self.thing == Thing::Relic {
            let due = match self.st {
                St::NotYet => Some(self.first),
                St::Down { hi, .. } => Some(hi),
                St::Expected { lo } => Some(lo),
                _ => None,
            };
            if let Some(due) = due.filter(|&due| t >= due && t <= due + SPAWN_COVER) {
                self.missing = None;
                self.gone = None;
                self.taken(due, due + SPAWN_COVER, d);
                self.guess = true;
                return;
            }
        }
        if l.occ {
            // seen under the icon and gone under it: the pickup – the plus goes while the icon only
            // half covers it (recorded 2026-12-10: at the edge of the heal's radius, and in a fight on
            // Koeshin's Crossing at the time Tab told)
            if let St::Covered { from } = self.st {
                if from > self.seen.unwrap_or(f64::MIN) + 0.01 && self.gone.is_none() {
                    self.gone = Some(t);
                }
            }
            // nothing to see under it: a window opens when it was up
            self.missing = None;
            if self.st == St::Up {
                // (after the fog the last look it was seen: taken some time since then)
                self.st = St::Covered {
                    from: self.seen.unwrap_or(t),
                };
            }
            return;
        }
        // free and no plus: only after it stays so a moment (rule 1)
        let Some(since) = self.gone_for(t) else {
            return;
        };
        let reveal = self.reveal.take();
        self.st = match self.st {
            St::Covered { from } => {
                // the window closed: taken between its start and the first free look (rule 3); a
                // window opened in the fog follows rule 5
                let end = self.gone.take().unwrap_or(since);
                match reveal {
                    Some(r) if self.seen.is_some_and(|s| s < r) && from < r => {
                        self.taken_in_fog(from, r, d)
                    }
                    _ => self.taken(from, end, d),
                }
                return;
            }
            St::Up => {
                match (reveal, self.seen) {
                    // gone while in the fog (rule 5)
                    (Some(r), Some(s)) => self.taken_in_fog(s, r, d),
                    (Some(_), None) => self.st = St::Unknown,
                    // gone in sight between two looks (an icon passed in between): that window
                    (None, Some(s)) => self.taken(s, since, d),
                    (None, None) => self.st = St::Unknown,
                }
                return;
            }
            // up again in the fog after its time, and taken again before this look
            St::Expected { lo } => {
                self.taken_in_fog(lo, reveal.unwrap_or(since), d);
                return;
            }
            // due and not there, in sight since before: taken the moment it came, under an icon
            // standing on it (recorded 2026-12-10: in the same second) – between its time and the
            // first free look; free all along and never seen: not known
            St::NotYet | St::Down { .. } if t >= self.due().1 + DUE_SLACK => {
                let (lo, _) = self.due();
                match self.sight {
                    Some(s) if s <= lo && since >= lo => self.taken(lo, since, d),
                    Some(s) if s > lo && since >= s => self.taken_in_fog(lo, s, d),
                    _ => self.st = St::Unknown,
                }
                return;
            }
            s => s,
        };
    }

    /// The plant's hourglass (its leaves not seen): back in a moment. A running timer keeps its time
    /// when it ends about then.
    fn hourglass(&mut self, t: f64) {
        if let St::Down { hi, .. } = self.st {
            if (hi - (t + PLANT_LAST)).abs() <= PLANT_LAST {
                return;
            }
        }
        self.quiet = false;
        self.st = St::Down {
            lo: t + PLANT_LAST,
            hi: t + PLANT_LAST,
            sure: Sure::Exact,
            took: None,
        };
    }

    /// What the overlay shows here at `now` (None: nothing – it is up, or its time is over and nothing
    /// was seen yet: then it is there or was taken at once, and a grey 0 said neither. It stood up to
    /// 82 s under a fight or in the fog; user 2026-12-14: a grey 0 is never right).
    fn show(&self, now: f64) -> Option<Value> {
        if self.quiet {
            return None;
        }
        let tab_hint = self.thing == Thing::Relic;
        let (until, mark, tab) = match self.st {
            St::NotYet if self.first > now => (self.first, "", false),
            St::Down { lo, hi, sure, .. } => {
                let (until, mark) = match sure {
                    Sure::Exact => ((lo + hi) / 2.0, ""),
                    Sure::About => ((lo + hi) / 2.0, "~"),
                    Sure::Latest => (hi, "~"),
                };
                if until <= now {
                    return None;
                }
                let wide = sure == Sure::Latest && hi - lo > 5.0;
                (until, mark, wide && tab_hint)
            }
            // (the plant comes back after the same time, always: no "?" either, and no Tab to ask)
            St::Unknown if self.thing == Thing::Relic => (now, "?", true),
            _ => return None,
        };
        // unknown has no clock: the same entry every look (the window is not sent again)
        let until = if mark == "?" {
            Value::Null
        } else {
            json!(until)
        };
        let mut v = json!({ "heal": true, "x": self.at.0, "y": self.at.1, "until": until });
        if !mark.is_empty() {
            v["mark"] = json!(mark);
        }
        if tab {
            v["tab"] = json!(true);
        }
        if self.thing == Thing::Plant {
            v["plant"] = json!(true);
        }
        Some(v)
    }
}

/// A respawn time outside this is none: a Tab reading after two pickups in a row (taught 184 s on
/// Howling Abyss in Mayhem, the timers showed over 2 minutes, user 2026-12-11; the game's is ~90).
const D_MIN: f64 = 30.0;
const D_MAX: f64 = 120.0;

/// The respawn time D learned for a map and mode: it lies between `lo` and `hi` (rule 10).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Learn {
    pub lo: f64,
    pub hi: f64,
}

impl Learn {
    /// D to use: the middle once known within a few seconds, else the start value.
    pub fn d(&self) -> f64 {
        if self.hi - self.lo <= 6.0 {
            (self.lo + self.hi) / 2.0
        } else {
            RELIC_BACK
        }
    }
    /// One more interval from a Tab reading: the two cut; when they don't meet (a patch changed the
    /// time) the new one wins.
    pub fn cut(&mut self, lo: f64, hi: f64) {
        if lo > D_MAX || hi < D_MIN {
            return;
        }
        let (a, b) = (self.lo.max(lo), self.hi.min(hi));
        *self = if a <= b {
            Learn { lo: a, hi: b }
        } else {
            Learn { lo, hi }
        };
    }
}

impl Default for Learn {
    fn default() -> Self {
        Learn {
            lo: 0.0,
            hi: 1000.0,
        }
    }
}

/// The relics (and the plant) of one ARAM game.
pub struct Relics {
    spots: Vec<Spot>,
    learn: Learn,
    /// the map and mode D is kept under ("12|ARAM")
    key: String,
    begun: bool,
    /// the last look without a picture of the game's (grey map, game in the back)
    grey_at: Option<f64>,
    /// the relic detection's net (relic_net.rs), when one is in the data folder
    net: Option<crate::relic_net::Net>,
}

impl Relics {
    /// An ARAM map at the start: the four relics counting down to their first spawn, and the
    /// plant's spot (only Butcher's Bridge has one).
    pub fn new(map: i64, mode: &str) -> Self {
        let mut spots: Vec<Spot> = SPOTS
            .iter()
            .zip(FIRST)
            .map(|(&at, f)| Spot::new(at, Thing::Relic, f))
            .collect();
        // the plant: Butcher's Bridge has it, but the game names that map 12 too (seen 2026-12-10) –
        // so every ARAM map gets the spot; it stays quiet until its leaves were seen
        spots.push(Spot::new(PLANT, Thing::Plant, 0.0));
        let key = format!("{map}|{mode}");
        Relics {
            spots,
            learn: learned().get(&key).copied().unwrap_or_default(),
            key,
            begun: false,
            grey_at: None,
            net: crate::relic_net::Net::load(),
        }
    }

    /// The Howling Abyss (the tests' map).
    #[cfg(test)]
    pub fn aram() -> Self {
        Relics::new(12, "ARAM")
    }

    /// The first clock of this game: started late (Rift Switch came in the middle of a game), the
    /// relics past their first spawn are unknown until seen (rule 11).
    pub fn begin(&mut self, now: f64) {
        if !self.begun {
            self.begun = true;
            for s in &mut self.spots {
                if s.thing == Thing::Relic && now > s.first + 1.0 {
                    s.st = St::Unknown;
                }
            }
        }
    }

    /// The minimap's spots: where each relic (and the plant) lies, 0..1.
    pub fn spots(&self) -> Vec<(f64, f64)> {
        self.spots.iter().map(|s| s.at).collect()
    }

    /// One picture of the minimap at game time `t` (None: no picture, or not the game's).
    pub fn look(&mut self, t: f64, map: Option<&Map>) {
        // the first seconds show the loading screen's pictures, not the minimap; after a grey map
        // (the player dead) the colours come back over a moment – the plus is missing meanwhile
        // (recorded 2026-12-08: 2 s with no plus in sight, then there)
        let map = map.filter(|m| t >= SETTLE && m.valid());
        if map.is_none() {
            self.grey_at = Some(t);
        }
        let map = map.filter(|_| self.grey_at.is_none_or(|g| t - g >= SETTLE_GREY));
        let d = self.learn.d();
        for s in &mut self.spots {
            // the ground's brightness in sight: the fog only darkens, so the brightest seen lately
            // (fading slowly, never below most of the start value)
            // the net (stage 2) when one lies in the data folder, else the rules (relic_eye.rs)
            let look = map.map(|m| match (&self.net, s.thing) {
                (Some(net), Thing::Relic) => net.look(m, s.at),
                _ => m.look(s.at, s.thing, s.lit),
            });
            let dark = map.is_some_and(|m| f64::from(m.ground(s.at)) < s.lit * DARK);
            // (only from a free spot: icons there are darker or brighter than the ground)
            if let (Some(m), false) = (map, dark || look.is_some_and(|l| l.occ)) {
                let g = f64::from(m.ground(s.at));
                let start = if s.thing == Thing::Plant {
                    LIT_PLANT
                } else {
                    LIT
                };
                s.lit = if g > s.lit {
                    g.min(230.0)
                } else {
                    (s.lit * 0.9995).max(start * 0.8)
                };
            }
            let back = if s.thing == Thing::Plant {
                PLANT_BACK
            } else {
                d
            };
            s.step(t, look.filter(|_| !dark), back);
            s.hid = dark || look.is_some_and(|l| (l.plus && !l.occ) || l.ping);
            // the hourglass: back in a moment – also when it was taken in the fog unseen
            if s.thing == Thing::Plant
                && !look.is_some_and(|l| l.plus)
                && map.is_some_and(|m| m.hourglass(s.at))
            {
                s.hourglass(t);
            }
        }
    }

    /// One look already read (tests, and replays of recorded games): the spot's `Look` or no picture.
    #[cfg(test)]
    pub fn step(&mut self, i: usize, t: f64, look: Option<Look>) {
        let d = if self.spots[i].thing == Thing::Plant {
            PLANT_BACK
        } else {
            self.learn.d()
        };
        self.spots[i].step(t, look, d);
    }

    /// Whether a window is open somewhere (an icon over a spot, a plus just gone): then the minimap is
    /// read more often, the window's ends matter.
    pub fn busy(&self) -> bool {
        self.spots
            .iter()
            .any(|s| matches!(s.st, St::Covered { .. }) || s.missing.is_some())
    }

    /// What the game's Tab display says for a relic (`slot` in its order): back in `left` seconds.
    /// It beats every other state (rule 6) and narrows D when a pickup's window is known (rule 10).
    /// A Tab reading's relics without a time (`with`: those with one, set by `set_left`): the game shows
    /// no time for a relic that is there. One shown as due (grey 0:00) or unknown is up once two
    /// readings in a row show no time for it (a number the reader missed once changes nothing);
    /// a running timer is never touched (reported 2026-12-10: grey 0:00 stayed with Tab held).
    pub fn tab_without(&mut self, now: f64, with: &[usize]) {
        for (i, s) in self.spots.iter_mut().enumerate() {
            if s.thing != Thing::Relic {
                continue;
            }
            let due = match s.st {
                St::Expected { .. } | St::Unknown => true,
                St::NotYet => now >= s.first,
                St::Down { hi, .. } => now >= hi - 1.0,
                _ => false,
            };
            if with.contains(&i) || !due {
                s.tab_miss = 0;
                continue;
            }
            s.tab_miss += 1;
            if s.tab_miss >= 2 {
                s.tab_miss = 0;
                s.missing = None;
                s.gone = None;
                s.seen = Some(now);
                s.quiet = false;
                s.st = St::Up;
            }
        }
    }

    pub fn set_left(&mut self, slot: usize, now: f64, left: f64) {
        let Some(s) = self.spots.get_mut(slot).filter(|s| s.thing == Thing::Relic) else {
            return;
        };
        let back = now + left;
        if let St::Down {
            took: Some((a, b)), ..
        } = s.st
        {
            // a pickup seen after it was back is the next one (a chat line read late): it stays
            if a >= back {
                return;
            }
            // the shown seconds are whole: ± 1 s; a pickup seen after `now` was none (it was away
            // then): nothing to learn from it
            if a < now {
                self.learn.cut(back - b - 1.0, back - a + 1.0);
                remember(&self.key, self.learn);
            }
        }
        s.quiet = false;
        s.guess = false;
        s.st = St::Down {
            lo: back,
            hi: back,
            sure: Sure::Exact,
            took: None,
        };
    }

    /// A ping in the chat says the relic in `slot` was there at `at`: up – unless a pickup was seen
    /// since (a line stays in the chat for minutes), or it is up anyway.
    pub fn set_up(&mut self, slot: usize, at: f64) {
        let Some(s) = self.spots.get_mut(slot).filter(|s| s.thing == Thing::Relic) else {
            return;
        };
        match s.st {
            St::Up | St::Covered { .. } => return,
            St::Down {
                took: Some((a, _)), ..
            } if a >= at => return,
            _ => {}
        }
        s.tab_miss = 0;
        s.missing = None;
        s.gone = None;
        s.seen = Some(at);
        s.quiet = false;
        s.guess = false;
        s.st = St::Up;
    }

    /// The overlay's entries, as timers.rs lists them: [{ "heal": true, "x", "y", "until", "mark"?,
    /// "tab"?, "plant"? }]; "mark" "~" (about or at the latest), "?" (unknown); nothing for one that is
    /// due and not seen yet; "tab": a hint to hold Tab.
    pub fn list(&self, now: f64) -> Vec<Value> {
        self.spots.iter().filter_map(|s| s.show(now)).collect()
    }

    /// Every spot's state (replays).
    #[cfg(test)]
    pub fn states(&self) -> String {
        self.spots
            .iter()
            .map(|s| format!("{:?}", s.st))
            .collect::<Vec<_>>()
            .join(" | ")
    }

    /// D as learned now.
    #[cfg(test)]
    pub fn learned_d(&self) -> Learn {
        self.learn
    }
}

/// The learned D per map and mode, kept in the data folder (relic-back.json).
fn learned() -> std::collections::HashMap<String, Learn> {
    let Some(dir) = DATA.get() else {
        return Default::default();
    };
    std::fs::read(dir.join("relic-back.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| {
            v.as_object().map(|o| {
                o.iter()
                    .filter_map(|(k, v)| {
                        Some((
                            k.clone(),
                            Learn {
                                lo: v[0].as_f64()?,
                                hi: v[1].as_f64()?,
                            },
                        ))
                    })
                    // one learned wrong before there was a limit
                    .filter(|(_, l)| l.lo <= D_MAX && l.hi >= D_MIN)
                    .collect()
            })
        })
        .unwrap_or_default()
}

fn remember(key: &str, l: Learn) {
    let Some(dir) = DATA.get() else { return };
    let mut all = learned();
    all.insert(key.to_string(), l);
    let v: serde_json::Map<String, Value> = all
        .into_iter()
        .map(|(k, l)| (k, json!([l.lo, l.hi])))
        .collect();
    let _ = std::fs::write(dir.join("relic-back.json"), Value::Object(v).to_string());
}

/// A relic's ping in the chat as the reader made of it: "07:24 Zlizz3R (Lissandra): Allied Inner
/// Relic - Spawning in 0:47", "… Enemy Inner Relic - Alive". The game's own words with the exact
/// time – a truth like Tab's whenever anyone in the team pings a relic (user's idea, 2026-12-11).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChatPing {
    /// the game time written in front (when it was pinged)
    pub at: f64,
    pub allied: bool,
    /// the game's "Inner": by the base ("Outer": towards the middle)
    pub inner: bool,
    /// back in so many seconds from `at`; None: there
    pub left: Option<f64>,
}

/// The letters of a line as compared: letters and digits only, small, without their marks, I, l and
/// 1 alike.
fn folded(s: &str) -> Vec<char> {
    s.chars()
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_alphanumeric())
        .map(crate::spells::alike)
        .collect()
}

/// Where `pat` (folded) stands in `text` with at most `most` letters wrong: (start, end, edits) of
/// the best place.
fn find_near(text: &[char], pat: &str, most: usize) -> Option<(usize, usize, usize)> {
    let pat: String = folded(pat).into_iter().collect();
    let n = pat.chars().count();
    let mut best: Option<(usize, usize, usize)> = None;
    for len in [n, n + 1, n.saturating_sub(1)] {
        if len == 0 || len > text.len() {
            continue;
        }
        for s in 0..=text.len() - len {
            let w: String = text[s..s + len].iter().collect();
            let e = crate::screen::edits(&w, &pat);
            if e <= most && best.is_none_or(|b| e < b.2) {
                best = Some((s, s + len, e));
            }
        }
    }
    best
}

/// The time a relic is back in ("0:47"; O for 0 and I or l for 1 as read, spaces around the colon),
/// wherever it stands behind the name (some languages put it before their words); at most 2:30, the
/// longest a relic is away.
fn spawn_left(line: &str) -> Option<f64> {
    let s: Vec<char> = line.chars().collect();
    // the written time in front is not it
    let first = s.iter().position(|c| c.is_alphabetic())?;
    (first..s.len())
        .rev()
        .filter(|&i| s[i] == ':')
        .find_map(|i| time_at(&s, i))
}

/// "m:ss" around the colon at `i`.
fn time_at(s: &[char], i: usize) -> Option<f64> {
    let digit = |c: char| match c {
        'O' | 'o' => Some(0),
        'I' | 'l' | '|' => Some(1),
        c => c.to_digit(10),
    };
    let mut k = i + 1;
    while s.get(k) == Some(&' ') {
        k += 1;
    }
    let (hi, lo) = (digit(*s.get(k)?)?, digit(*s.get(k + 1)?)?);
    if s.get(k + 2).is_some_and(char::is_ascii_digit) {
        return None;
    }
    let mut j = i;
    while j > 0 && s[j - 1] == ' ' {
        j -= 1;
    }
    if j == 0 {
        return None;
    }
    let m = digit(s[j - 1])?;
    // a digit before the minutes: no time of this kind
    if j >= 2 && s[j - 2].is_ascii_digit() {
        return None;
    }
    let secs = m * 60 + hi * 10 + lo;
    (hi < 6 && secs <= 150).then_some(f64::from(secs))
}

/// The game's words in a relic's ping, per language: the four relics (allied inner, allied outer,
/// enemy inner, enemy outer), "Alive" and "Spawning in". Out of the game's own text
/// (`game_dynamicmenutext_[timers]_alliedinnerrelic` …, `game_ping_[jungle]_alive` / `_notalive`;
/// read from CommunityDragon's copy, 2026-12-11).
struct Words {
    locales: &'static [&'static str],
    relics: [&'static str; 4],
    alive: &'static str,
    spawning: &'static str,
}

#[rustfmt::skip]
const WORDS: [Words; 23] = [
    Words {
        locales: &["en_us", "en_gb", "en_au", "en_ph", "en_sg"],
        relics: ["Allied Inner Relic", "Allied Outer Relic", "Enemy Inner Relic", "Enemy Outer Relic"],
        alive: "Alive",
        spawning: "Spawning in",
    },
    Words {
        locales: &["ar_ae"],
        relics: ["تحفة داخلية لدى الحلفاء", "تحفة خارجية لدى الحلفاء", "تحفة داخلية لدى الأعداء", "تحفة خارجية لدى الأعداء"],
        alive: "على قيد الحياة",
        spawning: "التولّد خلال",
    },
    Words {
        locales: &["cs_cz"],
        relics: ["Spojenecká vnitřní relikvie", "Spojenecká vnější relikvie", "Nepřátelská vnitřní relikvie", "Nepřátelská vnější relikvie"],
        alive: "naživu",
        spawning: "zrodí se za",
    },
    Words {
        locales: &["de_de"],
        relics: ["Verbündetes inneres Relikt", "Verbündetes äußeres Relikt", "Gegnerisches inneres Relikt", "Gegnerisches äußeres Relikt"],
        alive: "Lebendig",
        spawning: "Erscheint in",
    },
    Words {
        locales: &["el_gr"],
        relics: ["Συμμαχικό Εσωτερικό Κειμήλιο", "Συμμαχικό Εξωτερικό Κειμήλιο", "Εχθρικό Εσωτερικό Κειμήλιο", "Εχθρικό Εξωτερικό Κειμήλιο"],
        alive: "Ζει",
        spawning: "Επιστροφή σε",
    },
    Words {
        locales: &["es_es"],
        relics: ["Reliquia interior aliada", "Reliquia exterior aliada", "Reliquia interior enemiga", "Reliquia exterior enemiga"],
        alive: "Con vida",
        spawning: "Aparece en",
    },
    Words {
        locales: &["es_mx", "es_ar"],
        relics: ["Reliquia Interior Aliada", "Reliquia Exterior Aliada", "Reliquia Interior Enemiga", "Reliquia Exterior Enemiga"],
        alive: "Con vida",
        spawning: "Regenerándose en",
    },
    Words {
        locales: &["fr_fr"],
        relics: ["Relique alliée intérieure", "Relique alliée extérieure", "Relique ennemie intérieure", "Relique ennemie extérieure"],
        alive: "En vie",
        spawning: "Apparition dans",
    },
    Words {
        locales: &["hu_hu"],
        relics: ["Szövetséges belső ereklye", "Szövetséges külső ereklye", "Ellenséges belső ereklye", "Ellenséges külső ereklye"],
        alive: "él",
        spawning: "múlva újjáéled",
    },
    Words {
        locales: &["id_id"],
        relics: ["Inner Relic Sekutu", "Outer Relic Sekutu", "Inner Relic Musuh", "Outer Relic Musuh"],
        alive: "Hidup",
        spawning: "Spawn dalam",
    },
    Words {
        locales: &["it_it"],
        relics: ["Reliquia alleata interna", "Reliquia alleata esterna", "Reliquia nemica interna", "Reliquia nemica esterna"],
        alive: "Vivo",
        spawning: "Generazione in",
    },
    Words {
        locales: &["ja_jp"],
        relics: ["味方陣営の内側の遺宝", "味方陣営の外側の遺宝", "敵陣営の内側の遺宝", "敵陣営の外側の遺宝"],
        alive: "生存中",
        spawning: "復活まで",
    },
    Words {
        locales: &["ko_kr"],
        relics: ["아군 안쪽 유물", "아군 바깥쪽 유물", "적 안쪽 유물", "적 바깥쪽 유물"],
        alive: "생존",
        spawning: "후 재생성",
    },
    Words {
        locales: &["pl_pl"],
        relics: ["Wewnętrzny Sojuszniczy Relikt", "Zewnętrzny Sojuszniczy Relikt", "Wewnętrzny Wrogi Relikt", "Zewnętrzny Wrogi Relikt"],
        alive: "odrodzone",
        spawning: "odrodzi się za",
    },
    Words {
        locales: &["pt_br"],
        relics: ["Relíquia Interior Aliada", "Relíquia Exterior Aliada", "Relíquia Interior Inimiga", "Relíquia Exterior Inimiga"],
        alive: "Vive",
        spawning: "Surgirá em",
    },
    Words {
        locales: &["ro_ro"],
        relics: ["Artifact interior aliat", "Artifact exterior aliat", "Artifact interior inamic", "Artifact exterior inamic"],
        alive: "în viață",
        spawning: "se regenerează în",
    },
    Words {
        locales: &["ru_ru"],
        relics: ["Первая реликвия союзников", "Вторая реликвия союзников", "Первая реликвия противников", "Вторая реликвия противников"],
        alive: "жив",
        spawning: "возродится через",
    },
    Words {
        locales: &["th_th"],
        relics: ["Relic ด้านในของฝ่ายเรา", "Relic ด้านนอกของฝ่ายเรา", "Relic ด้านในของฝ่ายศัตรู", "Relic ด้านนอกของฝ่ายศัตรู"],
        alive: "ยังมีชีวิตอยู่",
        spawning: "ออกมาใหม่ใน",
    },
    Words {
        locales: &["tr_tr"],
        relics: ["Dost İç Yadigâr", "Dost Dış Yadigâr", "Rakip İç Yadigâr", "Rakip Dış Yadigâr"],
        alive: "Canlı",
        spawning: "sonra dirilecek",
    },
    Words {
        locales: &["vi_vn"],
        relics: ["Cổ Vật Trong Đồng Minh", "Cổ Vật Ngoài Đồng Minh", "Cổ Vật Trong Đối Phương", "Cổ Vật Ngoài Đối Phương"],
        alive: "Còn sống",
        spawning: "Xuất hiện trong",
    },
    Words {
        locales: &["zh_cn"],
        relics: ["友方内侧圣物", "友方外侧圣物", "敌方内侧圣物", "敌方外侧圣物"],
        alive: "存活",
        spawning: "秒内刷新",
    },
    Words {
        locales: &["zh_tw"],
        relics: ["友軍內部遺跡聖物", "友軍外部遺跡聖物", "敵軍內部遺跡聖物", "敵軍外部遺跡聖物"],
        alive: "存活",
        spawning: "後重生",
    },
    Words {
        locales: &["zh_my"],
        relics: ["友军内部遗迹圣物", "友军外部遗迹圣物", "敌军内部遗迹圣物", "敌军外部遗迹圣物"],
        alive: "存活",
        spawning: "后重生",
    },
];

/// The words of the game's language ("de_DE"): that one, else one of its language, else English.
fn words(locale: &str) -> &'static Words {
    let l = locale.to_ascii_lowercase();
    let lang = l.split('_').next().unwrap_or("");
    WORDS
        .iter()
        .find(|w| w.locales.contains(&l.as_str()))
        .or_else(|| {
            WORDS
                .iter()
                .find(|w| w.locales.iter().any(|x| x.split('_').next() == Some(lang)))
        })
        .unwrap_or(&WORDS[0])
}

/// Letters that may be read wrong in a word of n letters (none in the shortest: two Chinese
/// characters are a whole word).
fn may_miss(n: usize) -> usize {
    match n {
        0..=3 => 0,
        4..=7 => 1,
        n => (n / 6).max(2),
    }
}

/// A line of the chat as a relic's ping, in the game's language (None: no such line, or not read
/// well enough to be sure).
pub fn chat_ping(line: &str) -> Option<ChatPing> {
    chat_ping_in(line, words(&crate::screen::game_locale()))
}

fn chat_ping_in(line: &str, w: &Words) -> Option<ChatPing> {
    let at = crate::spells::written_time(line)?;
    let text = folded(line);
    // which relic: one of four, the best clearly
    let mut fits: Vec<(usize, usize, bool, bool)> = w
        .relics
        .iter()
        .zip([(true, true), (true, false), (false, true), (false, false)])
        .filter_map(|(name, (allied, inner))| {
            let most = may_miss(folded(name).len());
            find_near(&text, name, most).map(|(_, end, e)| (e, end, allied, inner))
        })
        .collect();
    fits.sort_by_key(|f| f.0);
    let &(e, end, allied, inner) = fits.first()?;
    if fits.get(1).is_some_and(|f| f.0 == e) {
        return None;
    }
    let after = &text[end..];
    let spawning = find_near(after, w.spawning, may_miss(folded(w.spawning).len())).is_some();
    let left = match spawn_left(line) {
        Some(s) if spawning => Some(s),
        // "Alive" only where "Spawning in" is not (Hungarian "él" is in "újjáéled")
        _ if !spawning && find_near(after, w.alive, may_miss(folded(w.alive).len())).is_some() => {
            None
        }
        _ => return None,
    };
    Some(ChatPing {
        at,
        allied,
        inner,
        left,
    })
}

/// The slot (SPOTS' order) of a relic the chat names; `blue`: the player's team is blue (ORDER).
pub fn chat_slot(p: &ChatPing, blue: bool) -> usize {
    match (p.allied == blue, p.inner) {
        (true, true) => 0,
        (true, false) => 1,
        (false, false) => 2,
        (false, true) => 3,
    }
}

/// Pings read off the chat, on their way to the relics' loop (timers.rs): a ping counts once it
/// was read alike twice (the reader misreads a digit now and then), once, and only while fresh –
/// a line stays in the chat for minutes and must not overrule what happened since.
struct ChatState {
    /// (slot, written time, left or -1) → reads
    reads: std::collections::HashMap<(usize, i64, i64), u8>,
    ready: Vec<(usize, f64, Option<f64>)>,
}
static CHAT: std::sync::Mutex<Option<ChatState>> = std::sync::Mutex::new(None);
/// The relics' loop runs (an ARAM game with relic timers): the chat is wanted.
static CHAT_WANTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_chat_wanted(on: bool) {
    CHAT_WANTED.store(on, std::sync::atomic::Ordering::SeqCst);
}
pub fn chat_wanted() -> bool {
    CHAT_WANTED.load(std::sync::atomic::Ordering::SeqCst)
}

/// A line read off the chat at game time `now` (spells.rs); `blue`: the player's team.
pub fn chat_line(now: f64, line: &str, blue: bool) {
    let Some(p) = chat_ping(line) else { return };
    // written within the last minute (the clock's own second of slack)
    if p.at > now + 2.0 || p.at < now - 60.0 {
        return;
    }
    let slot = chat_slot(&p, blue);
    let key = (slot, p.at as i64, p.left.map_or(-1, |l| l as i64));
    let mut c = CHAT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let c = c.get_or_insert_with(|| ChatState {
        reads: std::collections::HashMap::new(),
        ready: vec![],
    });
    c.reads.retain(|k, _| (k.1 as f64) > now - 180.0);
    let n = c.reads.entry(key).or_insert(0);
    *n = n.saturating_add(1);
    if *n == 2 {
        c.ready.push((slot, p.at, p.left));
    }
}

/// The pings ready since the last call: (slot, when, back in so many seconds or None: there).
pub fn take_chat() -> Vec<(usize, f64, Option<f64>)> {
    CHAT.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_mut()
        .map(|c| std::mem::take(&mut c.ready))
        .unwrap_or_default()
}

/// A new game: what the last one's chat said goes.
pub fn chat_reset() {
    *CHAT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
}

/// Where the game's relic timers stand with Tab held, as a share of the interface unit: a strip at the
/// top of the screen, centred, `TAB_W` wide and `TAB_H` high (measured 2026-12-08: four times
/// "1:32 0:47 | 0:47 1:32", 80 px apart on a 1440 px high screen).
pub const TAB_W: f64 = 0.26;
pub const TAB_H: f64 = 0.03;

/// The times read in that strip: (slot 0..4 in the game's order, seconds left). `words` are the
/// reader's words with their middle's x in the strip, `w` the strip's width. Only "m:ss" counts,
/// and no relic is ever more than 2:30 away. Each time belongs to the quarter of the strip it stands
/// in – the game keeps a relic's place there.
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

#[cfg(test)]
mod tests {
    use super::*;

    const D: f64 = RELIC_BACK;

    /// Relic pings as the reader made them of the chat in an ARAM game (2026-12-11), misreadings
    /// included; the ones read too badly say nothing.
    #[test]
    fn relic_pings_in_the_chat() {
        let p = |l: &str| chat_ping(l).map(|x| (x.at, x.allied, x.inner, x.left));
        assert_eq!(
            p("07:24 Zlizz3R (Lissandra): Allied Inner Relic - Spawning in 0:47"),
            Some((444.0, true, true, Some(47.0)))
        );
        assert_eq!(
            p("07:25 Zlizz3R (Lissandra): Enemy Outer Relic - Spawning in 0:52"),
            Some((445.0, false, false, Some(52.0)))
        );
        assert_eq!(
            p("07:26 Zlizz3R (Lissandra): Enemy Inner Relic - Alive"),
            Some((446.0, false, true, None))
        );
        // misread a little
        assert_eq!(
            p("01 :33 Zlizz3R (Lissahdra): Allied Inner Relic - Spawning in 0:57"),
            Some((93.0, true, true, Some(57.0)))
        );
        assert_eq!(
            p("03:58 Zlizz3R (Lissandra): Enemy Outer Relic - Spayming in 0:57"),
            Some((238.0, false, false, Some(57.0)))
        );
        assert_eq!(
            p("07:26 Zlizz3R (Lissandra): Enemy InnereRelic - Alive"),
            Some((446.0, false, true, None))
        );
        assert_eq!(
            p("07:25 Zlizz3R (Lissahdra): Allied Outer Relic - Spawning in O: 19"),
            Some((445.0, true, false, Some(19.0)))
        );
        // read too badly: nothing
        for l in [
            "01 :33VZlizz3fQLissandra): Allied11hh FRelic - Spawning in 0:57",
            "07:24 Zlizz3R (Lissandra): Allied Inner Relic Spawning in047",
            "0 4 Zlizz3R (Lissandra): Allied Inner Relic - Spawning in 0:47",
            "QI:30 Zlizz3R (Liyahdra): Allied Outer Relic - Spawning in 0:15",
            "01 Zlizz3R (Lissandra): Allied Outer Relic Spawning in",
            "07:25 Zlizz3R (Lissandra): Allied Outer Relic - Spawning in 0.01",
            "06:41 Gekkoin (Ezreal) has slain tempete2feu (Lux) for a double kill!",
        ] {
            assert_eq!(p(l), None, "{l}");
        }
        // which spot: "Inner" by the base, "Outer" towards the middle – for a blue player and a red one
        let ping = |allied, inner| ChatPing {
            at: 0.0,
            allied,
            inner,
            left: None,
        };
        let slots = |blue| {
            [(true, true), (true, false), (false, false), (false, true)]
                .map(|(a, i)| chat_slot(&ping(a, i), blue))
        };
        assert_eq!(slots(true), [0, 1, 2, 3]);
        assert_eq!(slots(false), [3, 2, 1, 0]);
    }

    /// Relic pings in other languages: the game's words for each, the time where the language puts
    /// it, marks the reader left off
    #[test]
    fn relic_pings_in_other_languages() {
        let p =
            |loc: &str, l: &str| chat_ping_in(l, words(loc)).map(|x| (x.allied, x.inner, x.left));
        assert_eq!(
            p(
                "de_DE",
                "07:24 Zlizz3R (Lissandra): Verbündetes inneres Relikt – Erscheint in 0:47"
            ),
            Some((true, true, Some(47.0)))
        );
        assert_eq!(
            p(
                "de_DE",
                "07:24 Zlizz3R (Lissandra): Gegnerisches auBeres Relikt - Lebendig"
            ),
            Some((false, false, None))
        );
        assert_eq!(
            p(
                "fr_FR",
                "07:24 Zlizz3R (Lissandra): Relique ennemie interieure - Apparition dans 1:05"
            ),
            Some((false, true, Some(65.0)))
        );
        assert_eq!(
            p(
                "ko_KR",
                "07:24 Zlizz3R (Lissandra): 아군 바깥쪽 유물 - 0:47 후 재생성"
            ),
            Some((true, false, Some(47.0)))
        );
        assert_eq!(
            p(
                "hu_HU",
                "07:24 Zlizz3R (Lissandra): Ellenséges külső ereklye – 0:30 múlva újjáéled"
            ),
            Some((false, false, Some(30.0)))
        );
        assert_eq!(
            p(
                "hu_HU",
                "07:24 Zlizz3R (Lissandra): Szövetséges belső ereklye – él"
            ),
            Some((true, true, None))
        );
        assert_eq!(
            p(
                "ru_RU",
                "07:24 Zlizz3R (Lissandra): Вторая реликвия противников – жив"
            ),
            Some((false, false, None))
        );
        assert_eq!(
            p(
                "zh_CN",
                "07:24 Zlizz3R (Lissandra): 敌方内侧圣物 - 0:47秒内刷新"
            ),
            Some((false, true, Some(47.0)))
        );
        // another English, an unknown language: English; Mexico's Spanish for Argentina's
        assert_eq!(words("en_GB").relics[0], "Allied Inner Relic");
        assert_eq!(words("xx_XX").relics[0], "Allied Inner Relic");
        assert_eq!(words("es_AR").spawning, "Regenerándose en");
        // a German line in an English game: nothing
        assert_eq!(
            p(
                "en_US",
                "07:24 Zlizz3R (Lissandra): Verbündetes inneres Relikt – Erscheint in 0:47"
            ),
            None
        );
    }

    /// The chat's word on a relic: a timer from "Spawning in", up from "Alive" – a pickup seen after
    /// the line stays
    #[test]
    fn a_relic_ping_sets_the_timer() {
        let mut r = Relics::new(12, "ARAM");
        r.begin(300.0);
        r.set_left(1, 300.0, 47.0);
        assert_eq!(
            r.states().split(" | ").nth(1),
            Some("Down { lo: 347.0, hi: 347.0, sure: Exact, took: None }")
        );
        r.set_up(1, 301.0);
        assert_eq!(r.states().split(" | ").nth(1), Some("Up"));
        // a pickup seen at 400: a line from 390 changes nothing, one from 410 does
        r.spots[2].taken(400.0, 400.5, D);
        r.set_up(2, 390.0);
        assert!(r.states().split(" | ").nth(2).unwrap().starts_with("Down"));
        r.set_left(2, 300.0, 50.0);
        assert!(r
            .states()
            .split(" | ")
            .nth(2)
            .unwrap()
            .contains(&format!("lo: {:.1}", 400.0 + D)));
        r.set_up(2, 410.0);
        assert_eq!(r.states().split(" | ").nth(2), Some("Up"));
    }

    /// A ping counts once read alike twice, once, and only while it is fresh
    #[test]
    fn a_relic_ping_counts_once_read_twice() {
        chat_reset();
        let line = "07:24 Zlizz3R (Lissandra): Allied Inner Relic - Spawning in 0:47";
        chat_line(445.0, line, true);
        assert!(take_chat().is_empty());
        chat_line(446.0, line, true);
        assert_eq!(take_chat(), vec![(0, 444.0, Some(47.0))]);
        chat_line(447.0, line, true);
        assert!(take_chat().is_empty());
        // a line still in the chat a few minutes on: nothing
        let old = "03:59 Zlizz3R (Lissandra): Enemy Inner Relic - Alive";
        chat_line(450.0, old, true);
        chat_line(451.0, old, true);
        assert!(take_chat().is_empty());
        chat_reset();
    }
    fn free(plus: bool) -> Option<Look> {
        Some(Look {
            plus,
            fog: false,
            occ: false,
            ping: false,
        })
    }
    fn icon(plus: bool) -> Option<Look> {
        Some(Look {
            plus,
            fog: false,
            occ: true,
            ping: false,
        })
    }
    fn fog(plus: bool) -> Option<Look> {
        Some(Look {
            plus,
            fog: true,
            occ: false,
            ping: false,
        })
    }
    /// relic 1 (blue inner) through looks every 0.2 s from `from` to `to`
    fn run(r: &mut Relics, from: f64, to: f64, look: Option<Look>) {
        let mut t = from;
        while t <= to + 1e-9 {
            r.step(1, t, look);
            t += 0.2;
        }
    }
    fn shown(r: &Relics, now: f64) -> Option<(f64, String, bool)> {
        r.list(now)
            .into_iter()
            .find(|v| v["x"] == json!(0.459))
            .map(|v| {
                (
                    v["until"].as_f64().unwrap_or(-1.0),
                    v["mark"].as_str().unwrap_or("").to_string(),
                    v["tab"] == true,
                )
            })
    }
    fn up(r: &mut Relics) {
        r.begin(0.0);
        run(r, 106.0, 120.0, free(true));
    }

    #[test]
    fn an_icon_on_the_spot_when_it_comes_is_a_pickup() {
        // champions fight on the spot from before its time on: taken the moment it came, about
        let mut r = Relics::aram();
        r.begin(90.0);
        run(&mut r, 90.0, 104.8, icon(false));
        assert_eq!(
            shown(&r, 104.8).unwrap().1,
            "",
            "counting down to the first spawn"
        );
        run(&mut r, 105.0, 140.0, icon(false));
        let (until, mark, _) = shown(&r, 140.0).unwrap();
        assert!(
            (until - (107.0 + D)).abs() < 0.01 && mark == "~",
            "{until} {mark}"
        );
        // it was only beside it: the plus free, also long after – up, the guess gone
        run(&mut r, 160.0, 161.0, free(true));
        assert_eq!(shown(&r, 161.0), None);
    }

    #[test]
    fn tab_without_a_time_means_the_relic_is_there() {
        // due and not seen (nothing shown): two Tab readings without its time – up
        let mut r = Relics::aram();
        r.begin(100.0);
        run(&mut r, 105.0, 130.0, fog(false));
        assert_eq!(shown(&r, 130.0), None);
        let due = |r: &Relics| matches!(r.spots[1].st, St::Expected { .. });
        r.tab_without(130.0, &[]);
        assert!(due(&r), "one reading is not enough");
        r.tab_without(131.0, &[]);
        assert!(matches!(r.spots[1].st, St::Up));
        // a running timer stays, also when a reading misses its number
        let mut r = Relics::aram();
        up(&mut r);
        r.set_left(1, 130.0, 60.0);
        r.tab_without(131.0, &[]);
        r.tab_without(132.0, &[]);
        assert_eq!(shown(&r, 132.0).unwrap().0, 190.0);
    }

    #[test]
    fn the_first_spawns_count_down_from_the_start() {
        let mut r = Relics::aram();
        r.begin(3.0);
        assert_eq!(r.list(10.0).len(), 4);
        assert_eq!(shown(&r, 10.0), Some((105.0, String::new(), false)));
        // seen at 1:45: nothing shown any more
        run(&mut r, 105.0, 106.0, free(true));
        assert_eq!(shown(&r, 106.0), None);
        // started in the middle of a game: unknown, with a hint to press Tab (rule 11)
        let mut r = Relics::aram();
        r.begin(400.0);
        assert_eq!(shown(&r, 400.0), Some((-1.0, "?".into(), true)));
        run(&mut r, 400.0, 401.0, free(true));
        assert_eq!(shown(&r, 401.0), None);
    }

    #[test]
    fn an_icon_passing_over_is_no_pickup() {
        let mut r = Relics::aram();
        up(&mut r);
        run(&mut r, 120.2, 125.0, icon(false));
        run(&mut r, 125.2, 130.0, free(true));
        assert_eq!(shown(&r, 130.0), None);
    }

    #[test]
    fn a_pickup_under_an_icon_starts_a_timer_as_sure_as_its_window() {
        // a short window (0.6 s): exact
        let mut r = Relics::aram();
        up(&mut r);
        run(&mut r, 120.2, 120.6, icon(false));
        run(&mut r, 120.8, 122.0, free(false));
        let (until, mark, tab) = shown(&r, 122.0).unwrap();
        assert!(
            (until - (120.4 + D)).abs() < 0.01 && mark.is_empty() && !tab,
            "{until} {mark}"
        );
        // 3 s: about, the window's middle
        let mut r = Relics::aram();
        up(&mut r);
        run(&mut r, 120.2, 123.0, icon(false));
        run(&mut r, 123.2, 125.0, free(false));
        let (until, mark, _) = shown(&r, 125.0).unwrap();
        assert!(
            (until - (121.6 + D)).abs() < 0.01 && mark == "~",
            "{until} {mark}"
        );
        // a champion standing on it 20 s: at the latest, Tab hint
        let mut r = Relics::aram();
        up(&mut r);
        run(&mut r, 120.2, 140.0, icon(false));
        run(&mut r, 140.2, 142.0, free(false));
        let (until, mark, tab) = shown(&r, 142.0).unwrap();
        assert!(
            (until - (140.2 + D)).abs() < 0.01 && mark == "~" && tab,
            "{until} {mark}"
        );
        // the plus back in sight: up, the timer gone
        run(&mut r, 215.0, 216.0, free(true));
        assert_eq!(shown(&r, 216.0), None);
    }

    #[test]
    fn a_plus_seen_beside_the_icon_shortens_the_window() {
        let mut r = Relics::aram();
        up(&mut r);
        // 15 s under icons, half the plus seen until 129.6, gone under the icon at 129.8: the
        // pickup then (recorded 2026-12-10) – shown once the icon goes and the plus is not there
        run(&mut r, 120.2, 129.6, icon(true));
        run(&mut r, 129.8, 135.0, icon(false));
        assert_eq!(shown(&r, 135.0), None);
        run(&mut r, 135.2, 136.0, free(false));
        let (until, mark, _) = shown(&r, 136.0).unwrap();
        assert!(
            (until - (129.7 + D)).abs() < 0.01 && mark.is_empty(),
            "{until} {mark}"
        );
        // gone under an icon passing over, there again when it goes: no timer at all
        let mut r = Relics::aram();
        up(&mut r);
        run(&mut r, 120.2, 121.0, icon(true));
        run(&mut r, 121.2, 123.0, icon(false));
        run(&mut r, 123.2, 124.0, free(true));
        assert_eq!(shown(&r, 124.0), None);
    }

    #[test]
    fn a_short_gap_is_no_pickup() {
        // one look without the plus (a flicker): not gone (rule 1)
        let mut r = Relics::aram();
        up(&mut r);
        r.step(1, 120.2, free(false));
        r.step(1, 120.4, free(true));
        assert_eq!(shown(&r, 121.0), None);
    }

    #[test]
    fn the_fog_keeps_the_last_state_and_the_reveal_tells() {
        // seen up at 120, fog 120–150: the plus stays as it was, no timer
        let mut r = Relics::aram();
        up(&mut r);
        run(&mut r, 120.2, 150.0, fog(true));
        assert_eq!(shown(&r, 150.0), None);
        // back in sight, the plus there: up
        run(&mut r, 150.2, 151.0, free(true));
        assert_eq!(shown(&r, 151.0), None);
        // fog again 151–200, then in sight without it: taken in 151..200 → back between 241 and 290
        run(&mut r, 151.2, 200.0, fog(true));
        run(&mut r, 200.2, 201.0, free(false));
        let (until, mark, tab) = shown(&r, 201.0).unwrap();
        assert!(
            (until - (200.2 + D)).abs() < 0.01 && mark == "~" && tab,
            "{until} {mark}"
        );
        // a short fog (1 s): about
        let mut r = Relics::aram();
        up(&mut r);
        run(&mut r, 120.2, 121.0, fog(true));
        run(&mut r, 121.2, 122.0, free(false));
        let (_, mark, _) = shown(&r, 122.0).unwrap();
        assert_eq!(mark, "~");
        // no picture at all (game in the back) works like the fog (rule 8)
        let mut r = Relics::aram();
        up(&mut r);
        run(&mut r, 120.2, 160.0, None);
        run(&mut r, 160.2, 161.0, free(false));
        assert_eq!(shown(&r, 161.0).unwrap().1, "~");
    }

    #[test]
    fn a_timer_running_out_in_the_fog_is_expected() {
        let mut r = Relics::aram();
        up(&mut r);
        run(&mut r, 120.2, 120.4, icon(false));
        run(&mut r, 120.6, 121.0, free(false));
        // fog until after its time: due, nothing shown (a grey 0 said neither "there" nor "taken")
        run(&mut r, 121.2, 215.0, fog(false));
        assert_eq!(shown(&r, 215.0), None);
        assert!(matches!(r.spots[1].st, St::Expected { .. }));
        // in sight with the plus: up
        run(&mut r, 215.2, 216.0, free(true));
        assert_eq!(shown(&r, 216.0), None);
        // a timer that runs out in sight and no plus comes: unknown after a moment
        let mut r = Relics::aram();
        up(&mut r);
        run(&mut r, 120.2, 120.4, icon(false));
        run(&mut r, 120.6, 220.0, free(false));
        assert_eq!(shown(&r, 220.0).unwrap().1, "?");
    }

    #[test]
    fn a_window_closing_in_the_fog_follows_the_reveal() {
        // covered at 120.2, the fog comes at 125 and draws no plus: taken under the icon, between
        // 120 (last seen) and 125.2 – back by 215.2 at the latest, known in the fog already
        let mut r = Relics::aram();
        up(&mut r);
        run(&mut r, 120.2, 125.0, icon(false));
        run(&mut r, 125.2, 126.0, fog(false));
        let (until, mark, _) = shown(&r, 126.0).unwrap();
        assert!(
            (until - (125.2 + D)).abs() < 0.01 && mark == "~",
            "{until} {mark}"
        );
        // covered, the fog draws the plus: up (the last state), nothing shown
        let mut r = Relics::aram();
        up(&mut r);
        run(&mut r, 120.2, 125.0, icon(false));
        run(&mut r, 125.2, 140.0, fog(true));
        assert_eq!(shown(&r, 140.0), None);
        // a respawn due long ago and never seen: not known after a whole respawn time
        let mut r = Relics::aram();
        up(&mut r);
        run(&mut r, 120.2, 120.4, icon(false));
        run(&mut r, 120.6, 121.0, free(false));
        run(&mut r, 121.2, 215.0, fog(false));
        assert_eq!(shown(&r, 215.0), None);
        assert!(matches!(r.spots[1].st, St::Expected { .. }));
        let late = 121.0 + 2.0 * D + 2.0;
        run(&mut r, 215.2, late, fog(false));
        assert_eq!(shown(&r, late).unwrap().1, "?");
    }

    #[test]
    fn tab_beats_everything_and_teaches_d() {
        let mut r = Relics::aram();
        up(&mut r);
        // a pickup in 120.0..120.8
        run(&mut r, 120.2, 120.6, icon(false));
        run(&mut r, 120.8, 121.4, free(false));
        // Tab at 130 says 1:24 → back at 214: D in 214 − 120.8 − 1 .. 214 − 120.0 + 1
        r.set_left(1, 130.0, 84.0);
        let l = r.learned_d();
        assert!(
            (l.lo - 92.2).abs() < 0.01 && (l.hi - 95.0).abs() < 0.01,
            "{l:?}"
        );
        assert_eq!(shown(&r, 130.0), Some((214.0, String::new(), false)));
        // a second pickup narrows it; the new D (the middle) is used from then on
        run(&mut r, 214.0, 215.0, free(true));
        run(&mut r, 215.2, 215.4, icon(false));
        run(&mut r, 215.6, 216.4, free(false));
        r.set_left(1, 220.0, 89.0);
        let l = r.learned_d();
        assert!(l.hi - l.lo <= 2.9, "{l:?}");
        assert!((l.d() - (l.lo + l.hi) / 2.0).abs() < 1e-9);
        // Tab over an unknown relic: exact
        let mut r = Relics::aram();
        r.begin(500.0);
        r.set_left(1, 500.0, 30.0);
        assert_eq!(shown(&r, 500.0), Some((530.0, String::new(), false)));
    }

    #[test]
    fn learning_d_keeps_the_cut_or_starts_again() {
        let mut l = Learn::default();
        assert_eq!(l.d(), RELIC_BACK);
        l.cut(92.0, 95.0);
        l.cut(93.0, 97.0);
        assert_eq!(l, Learn { lo: 93.0, hi: 95.0 });
        assert_eq!(l.d(), 94.0);
        // a patch made it 60: the old interval goes
        l.cut(59.0, 61.0);
        assert_eq!(l, Learn { lo: 59.0, hi: 61.0 });
        // two pickups in a row read as one (184 s): no respawn time, nothing learned
        l.cut(181.4, 187.4);
        assert_eq!(l, Learn { lo: 59.0, hi: 61.0 });
        l.cut(5.0, 9.0);
        assert_eq!(l.d(), 60.0);
    }

    #[test]
    fn the_plant_shows_only_once_seen_and_its_hourglass_sets_it() {
        let mut r = Relics::new(14, "ARAM");
        r.begin(0.0);
        assert_eq!(
            r.list(10.0).iter().filter(|v| v["plant"] == true).count(),
            0
        );
        let p = 4;
        let mut t = 60.0;
        while t < 62.0 {
            r.step(p, t, free(true));
            t += 0.2;
        }
        while t < 62.6 {
            r.step(p, t, icon(false));
            t += 0.2;
        }
        while t < 64.0 {
            r.step(p, t, free(false));
            t += 0.2;
        }
        let v = r
            .list(64.0)
            .into_iter()
            .find(|v| v["plant"] == true)
            .unwrap();
        let until = v["until"].as_f64().unwrap();
        assert!((until - (62.2 + PLANT_BACK)).abs() < 0.5, "{until}");
        // the hourglass far from the timer's end sets it (taken again unseen); near it, the timer stays
        r.spots[p].hourglass(100.0);
        let v = r
            .list(100.0)
            .into_iter()
            .find(|v| v["plant"] == true)
            .unwrap();
        assert_eq!(v["until"], json!(100.0 + PLANT_LAST));
        r.spots[p].hourglass(101.0);
        let v = r
            .list(101.0)
            .into_iter()
            .find(|v| v["plant"] == true)
            .unwrap();
        assert_eq!(v["until"], json!(100.0 + PLANT_LAST));
    }

    #[test]
    fn the_plant_shows_nothing_once_its_time_is_over() {
        let mut r = Relics::new(14, "ARAM");
        r.begin(0.0);
        let p = 4;
        let shown = |r: &Relics, t: f64| r.list(t).into_iter().find(|v| v["plant"] == true);
        r.spots[p].hourglass(100.0);
        assert!(shown(&r, 101.0).unwrap()["mark"].is_null());
        // due, and a champion on it all the time
        let mut t = 101.0;
        while t < 170.0 {
            r.step(p, t, icon(false));
            t += 0.2;
        }
        assert!(shown(&r, 104.0).is_none());
        assert!(shown(&r, t).is_none());
        // in the fog for long: nothing either, no "?"
        while t < 300.0 {
            r.step(p, t, fog(false));
            t += 0.2;
        }
        assert!(shown(&r, t).is_none());
        // its hourglass again: the time is back
        r.spots[p].hourglass(t);
        assert!(shown(&r, t).unwrap()["mark"].is_null());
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
        // they set the relics' timers on their own spots
        let mut r = Relics::aram();
        r.begin(400.0);
        r.set_left(3, 400.0, 30.0);
        let l: Vec<Value> = r
            .list(400.0)
            .into_iter()
            .filter(|v| v["mark"].is_null())
            .collect();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0]["until"], json!(430.0));
        assert_eq!(l[0]["x"], json!(0.694));
    }

    /// A recorded game through the real code: RS_FRAMES = file of (u32 game second – f32 in
    /// *.f32frames –, u32 size, size²
    /// A recording of the app (`relic-rec/*.rsr.gz`, setting relicRec) through the real code:
    /// RS_REC = the file. RS_EYE=1: the minimap alone, held against what Tab said (right within
    /// 3 s, off, none, a timer on a relic Tab showed up); RS_SPOT=k,t0,t1 prints a spot's looks,
    /// RS_DUMP=t,file writes the picture at t (raw BGRA). Recordings from 2026-12-11 13:48 to 16:11
    /// hold the app's own labels (not yet kept out of the picture then): leave them out. Every look is the last whole picture with the spots' squares pasted in; the
    /// Tab readings go in as they came. Prints every change of what the overlay shows.
    #[test]
    #[ignore]
    fn replay_rec() {
        use std::io::Read;
        let Some(f) = std::env::var_os("RS_REC") else {
            return;
        };
        let mut data = vec![];
        flate2::read::GzDecoder::new(std::fs::File::open(f).unwrap())
            .read_to_end(&mut data)
            .unwrap();
        assert_eq!(&data[..4], b"RSR1");
        let u16_at = |d: &[u8], i: usize| u16::from_le_bytes([d[i], d[i + 1]]) as usize;
        let f32_at =
            |d: &[u8], i: usize| f64::from(f32::from_le_bytes(d[i..i + 4].try_into().unwrap()));
        let (mut at, mut r, mut full, mut shown) =
            (4usize, None::<Relics>, Vec::<u8>::new(), String::new());
        let mut full_size = 0usize;
        let mut tab_with: Vec<usize> = vec![];
        let mut tab_last = std::collections::HashMap::<usize, f64>::new();
        let mut tab_score = [0u32; 4];
        let mut tab_seen: Vec<usize> = vec![];
        let mut false_at = std::collections::HashMap::<usize, f64>::new();
        while at < data.len() {
            let tag = data[at];
            at += 1;
            match tag {
                b'M' => {
                    let n = u16_at(&data, at);
                    let m: Value = serde_json::from_slice(&data[at + 2..at + 2 + n]).unwrap();
                    println!("meta {m}");
                    r = Some(Relics::new(
                        m["map"].as_i64().unwrap_or(12),
                        m["mode"].as_str().unwrap_or("ARAM"),
                    ));
                    at += 2 + n;
                }
                b'T' => {
                    let (t, slot, secs) = (
                        f32_at(&data, at),
                        data[at + 4] as usize,
                        f32_at(&data, at + 5),
                    );
                    at += 9;
                    // RS_EYE: the eye alone, without Tab and the chat – Tab is the truth it is held
                    // against (each relic once per pickup: its first reading in a run)
                    let eye = std::env::var_os("RS_EYE").is_some();
                    // a Tab reading's end: a relic without a time there is up – a timer the eye shows
                    // for it is false (counted once per timer)
                    if let (true, 255, Some(r)) = (eye, slot, r.as_ref()) {
                        for (k, at) in r.spots().into_iter().enumerate().take(4) {
                            if tab_seen.contains(&k) {
                                continue;
                            }
                            let shown = r
                                .list(t)
                                .iter()
                                .find(|v| {
                                    v["plant"] != true
                                        && (v["x"].as_f64().unwrap_or(-1.0) - at.0).abs() < 0.01
                                })
                                .and_then(|v| v["until"].as_f64());
                            if let Some(u) =
                                shown.filter(|&u| u > t + 5.0 && false_at.get(&k) != Some(&u))
                            {
                                false_at.insert(k, u);
                                tab_score[3] += 1;
                                println!(
                                    "  tab {t:.1}: relic {k} up, shown {u:.0} {:?}",
                                    r.spots[k].st
                                );
                            }
                        }
                        tab_seen.clear();
                    }
                    if eye && slot < 4 {
                        tab_seen.push(slot);
                    }
                    if let (true, Some(r)) = (eye && slot < 4, r.as_ref()) {
                        let back = t + secs;
                        if tab_last
                            .get(&slot)
                            .is_none_or(|&b: &f64| (b - back).abs() > 5.0)
                        {
                            let x = r.spots()[slot].0;
                            let shown = r
                                .list(t)
                                .iter()
                                .find(|v| {
                                    v["plant"] != true
                                        && (v["x"].as_f64().unwrap_or(-1.0) - x).abs() < 0.01
                                })
                                .and_then(|v| v["until"].as_f64());
                            let k = match shown {
                                Some(u) if (u - back).abs() <= 3.0 => 0,
                                Some(_) => 1,
                                None => 2,
                            };
                            tab_score[k] += 1;
                            if k > 0 {
                                println!("  tab {t:.1}: relic {slot} back {back:.0}, shown {shown:?} {:?}", r.spots[slot].st);
                            }
                        }
                        tab_last.insert(slot, back);
                    }
                    if let Some(r) = r.as_mut().filter(|_| !eye) {
                        // slot 255: the reading's end (recorded since 2026-12-10) – the relics
                        // without a time in it
                        if slot == 255 {
                            r.tab_without(t, &tab_with);
                            tab_with.clear();
                        } else {
                            r.set_left(slot, t, secs);
                            tab_with.push(slot);
                        }
                    }
                }
                b'F' => {
                    let size = u16_at(&data, at + 4);
                    at += 6;
                    full = data[at..at + size * size * 4].to_vec();
                    full_size = size;
                    at += size * size * 4;
                }
                b'P' => {
                    let t = f32_at(&data, at);
                    let (size, side, n) = (
                        u16_at(&data, at + 4),
                        u16_at(&data, at + 6),
                        data[at + 8] as usize,
                    );
                    at += 9;
                    let pats = &data[at..at + n * side * side * 4];
                    at += n * side * side * 4;
                    let Some(r) = r.as_mut() else { continue };
                    if full_size != size {
                        continue;
                    }
                    let mut img = full.clone();
                    let half = (side / 2) as i64;
                    for (k, (fx, fy)) in r.spots().into_iter().enumerate().take(n) {
                        let (cx, cy) = ((fx * size as f64) as i64, (fy * size as f64) as i64);
                        for dy in 0..side as i64 {
                            for dx in 0..side as i64 {
                                let (x, y) = (cx - half + dx, cy - half + dy);
                                if x < 0 || y < 0 || x >= size as i64 || y >= size as i64 {
                                    continue;
                                }
                                let src =
                                    ((k * side * side) + (dy as usize * side + dx as usize)) * 4;
                                let dst = (y as usize * size + x as usize) * 4;
                                img[dst..dst + 4].copy_from_slice(&pats[src..src + 4]);
                            }
                        }
                    }
                    // RS_DUMP=t,file: the picture at that time as raw BGRA
                    if let Ok(v) = std::env::var("RS_DUMP") {
                        let (when, file) = v.split_once(',').unwrap();
                        if (t - when.parse::<f64>().unwrap()).abs() < 0.06 {
                            std::fs::write(file, &img).unwrap();
                            println!("dumped {t:.1} size {size}");
                        }
                    }
                    r.begin(t);
                    // RS_SPOT=k,t0,t1: that spot's look in that time
                    if let Ok(v) = std::env::var("RS_SPOT") {
                        let p: Vec<f64> = v.split(',').filter_map(|x| x.parse().ok()).collect();
                        if t >= p[1] && t <= p[2] {
                            let m = Map { px: &img, size };
                            let at = r.spots()[p[0] as usize];
                            let lit = r.spots.get(p[0] as usize).map(|s| s.lit).unwrap_or(0.0);
                            let th = r.spots[p[0] as usize].thing;
                            let l = m.look(at, th, lit);
                            println!(
                                "{t:>6.1} plus={} fog={} occ={} cover={:?} ground {} lit {lit:.0} {:?}",
                                l.plus,
                                l.fog,
                                l.occ,
                                m.cover_counts(at, th),
                                m.ground(at),
                                r.spots[p[0] as usize].st
                            );
                        }
                    }
                    r.look(t, Some(&Map { px: &img, size }));
                    let now: Vec<String> = r
                        .list(t)
                        .iter()
                        .map(|x| {
                            format!(
                                "{}({:.2})→{:.0}{}",
                                if x["plant"] == true { "plant" } else { "relic" },
                                x["x"].as_f64().unwrap(),
                                x["until"].as_f64().unwrap_or(-1.0),
                                x["mark"].as_str().unwrap_or("")
                            )
                        })
                        .collect();
                    let mut now = now.join(" ");
                    if std::env::var_os("RS_DBG").is_some() {
                        now = r.states();
                    }
                    if now != shown {
                        println!("{t:>6.1}: {now}");
                        shown = now;
                    }
                }
                // the chat: a line as read, the new lines as seen (since 2026-12-11)
                b'C' => {
                    let n = u16_at(&data, at + 4);
                    let (t, line) = (
                        f32_at(&data, at),
                        String::from_utf8_lossy(&data[at + 6..at + 6 + n]).to_string(),
                    );
                    at += 6 + n;
                    // the relics' pings in it, as the app takes them (RS_TEAM=red: the player red)
                    // (the recording holds a line once; the app reads it every few seconds while it stands)
                    let blue = std::env::var("RS_TEAM").map_or(true, |v| v != "red");
                    chat_line(t, &line, blue);
                    chat_line(t, &line, blue);
                    if let Some(r) = r.as_mut().filter(|_| std::env::var_os("RS_EYE").is_none()) {
                        for (slot, when, left) in take_chat() {
                            println!("{t:7.1} chat: relic {slot} {when:.0} {left:?}");
                            match left {
                                Some(l) => r.set_left(slot, when, l),
                                None => r.set_up(slot, when),
                            }
                        }
                    }
                }
                b'H' => {
                    let (w, h) = (u16_at(&data, at + 4), u16_at(&data, at + 6));
                    at += 8 + w * h * 4;
                }
                _ => panic!("bad record at {at}"),
            }
        }
        if tab_score.iter().sum::<u32>() > 0 {
            println!(
                "tab: right {}, off {}, none {}, false {}",
                tab_score[0], tab_score[1], tab_score[2], tab_score[3]
            );
        }
    }

    /// BGRA pixels) per look; prints every change of what the overlay shows.
    #[test]
    #[ignore]
    fn replay_frames() {
        let Some(f) = std::env::var_os("RS_FRAMES") else {
            return;
        };
        let map_no = std::env::var("RS_MAP")
            .ok()
            .and_then(|m| m.parse().ok())
            .unwrap_or(14);
        let data = std::fs::read(f).unwrap();
        let (mut r, mut at, mut shown) = (Relics::new(map_no, "ARAM"), 0usize, String::new());
        // "*.f32frames": the game time as f32 (several looks a second)
        let f32_time = std::env::var("RS_FRAMES").unwrap().ends_with(".f32frames");
        while at + 8 <= data.len() {
            let raw: [u8; 4] = data[at..at + 4].try_into().unwrap();
            let t = if f32_time {
                f64::from(f32::from_le_bytes(raw))
            } else {
                f64::from(u32::from_le_bytes(raw))
            };
            let size = u32::from_le_bytes(data[at + 4..at + 8].try_into().unwrap()) as usize;
            let px = &data[at + 8..at + 8 + size * size * 4];
            at += 8 + size * size * 4;
            r.begin(t);
            r.look(t, Some(&Map { px, size }));
            let now: Vec<String> = r
                .list(t)
                .iter()
                .map(|x| {
                    format!(
                        "{}({:.2})→{:.0}{}",
                        if x["plant"] == true { "plant" } else { "relic" },
                        x["x"].as_f64().unwrap(),
                        x["until"].as_f64().unwrap_or(-1.0),
                        x["mark"].as_str().unwrap_or("")
                    )
                })
                .collect();
            let now = now.join(" ");
            if now != shown {
                println!("{t:>4}: {now}");
                shown = now;
            }
        }
    }
}
