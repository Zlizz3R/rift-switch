//! Cannon waves on the minimap (setting "cannons", user 2026-12-11: "a cannon symbol at its lane, in the
//! fog of war too, so that one knows when the next cannon wave comes – a good moment to recall"). On
//! Summoner's Rift the cannon minions of both teams walk their lane as small pictures from their spawn
//! until the waves meet in the middle – worked out from the clock, where they are nobody sees – and at
//! the lane stands the time until the next one is there. The own lane only; all three for a jungler (or
//! when the game names no position). How long in a game they show is picked ("cannonUntil", 15 minutes by
//! default: later on they say little). From 25:15 on every wave has one: no time to the next any more.
//!
//! The rules are the League wiki's ("Minion", its state of 2026-11-16): waves from 0:30 every 30 s, from
//! 14:00 every 25 s, from 30:00 every 20 s; a cannon first in the third wave (1:30), then in every third
//! one, after 14:00 in every second (14:25, 15:15 …), after 25:00 in each; none in a wave with super
//! minions. The minions spawn 0.79 s apart, the cannon after the melee ones. With a cannon a wave has one
//! melee minion less from 14:00 on, every wave one caster less from 30:00 on (then five with it).
//! Recorded games say the same: every third wave has a seventh minion until 13:30, the speeds fit; the way
//! and the start are measured there, and the cannons are still in the middle of their waves at 36:00.
use super::*;

/// The minions' way (game units) from blue's nexus to red's, as they really walk: measured on nine
/// recorded games (about 33,000 minion dots on 2,200 pictures of the minimap, 2026-12-12; the dots lie
/// within 50 units of it).
const TOP: [(f64, f64); 23] = [
    (1150.0, 2250.0),
    (1288.0, 2852.0),
    (1381.0, 3207.0),
    (1460.0, 3930.0),
    (1371.0, 4870.0),
    (1254.0, 5832.0),
    (1175.0, 6787.0),
    (1200.0, 8341.0),
    (1252.0, 9834.0),
    (1371.0, 10876.0),
    (1584.0, 11668.0),
    (2037.0, 12449.0),
    (2677.0, 12999.0),
    (3491.0, 13389.0),
    (4482.0, 13555.0),
    (6415.0, 13621.0),
    (7872.0, 13645.0),
    (8913.0, 13558.0),
    (9906.0, 13441.0),
    (10883.0, 13386.0),
    (11573.0, 13419.0),
    (12446.0, 13640.0),
    (12748.0, 13709.0),
];
const MID: [(f64, f64); 15] = [
    (2164.0, 2341.0),
    (2629.0, 3028.0),
    (3191.0, 3677.0),
    (4088.0, 4407.0),
    (4804.0, 5093.0),
    (5548.0, 5738.0),
    (6357.0, 6467.0),
    (7400.0, 7430.0),
    (8455.0, 8458.0),
    (9234.0, 9184.0),
    (10003.0, 9908.0),
    (11056.0, 10815.0),
    (11515.0, 11216.0),
    (12128.0, 11920.0),
    (12617.0, 12544.0),
];
const BOT: [(f64, f64); 24] = [
    (2300.0, 1259.0),
    (2833.0, 1423.0),
    (3773.0, 1524.0),
    (4894.0, 1433.0),
    (5832.0, 1312.0),
    (6700.0, 1212.0),
    (8339.0, 1227.0),
    (9331.0, 1258.0),
    (10323.0, 1315.0),
    (11254.0, 1463.0),
    (11710.0, 1667.0),
    (12390.0, 2101.0),
    (12946.0, 2721.0),
    (13356.0, 3557.0),
    (13627.0, 4552.0),
    (13728.0, 5496.0),
    (13704.0, 7022.0),
    (13670.0, 8500.0),
    (13497.0, 9511.0),
    (13319.0, 10439.0),
    (13292.0, 10983.0),
    (13338.0, 11673.0),
    (13616.0, 12544.0),
    (13689.0, 12809.0),
];
/// Where the waves meet (game units). The time to the next cannon stands outside the minimap there
/// (user 2026-12-15: on the map it could hide a jungler): top and mid beside the map at that height
/// ("side"), bottom under the map below that point ("below") – timers.js puts it there.
const NEXT_AT: [(f64, f64); 3] = [(2950.0, 11350.0), (8700.0, 6350.0), (11300.0, 3150.0)];
/// Where the time to the next cannon's spawn stands: on the own nexus [blue, red], where the minions
/// come from (user 2026-12-12; it stood at the start of the bottom lane).
const SPAWN_AT: [(f64, f64); 2] = [(1550.0, 1600.0), (13250.0, 13060.0)];
/// The minions leave their spawn this far apart (s).
const APART: f64 = 0.792;
/// When a wave's first minion is at the path's start, seconds after its spawn: [lane][blue, red]
/// (measured on the same games) …
const LATE: [[f64; 2]; 3] = [[0.7, 0.5], [1.1, 1.1], [1.0, 0.3]];
/// … and the waves come later and later from about 6:40 on: 0.75 s at 24:25 (measured as well).
fn drift(at: f64) -> f64 {
    ((at - 400.0) / 1065.0 * 0.75).max(0.0)
}
/// The cannon comes after three melee minions, from 14:00 on after two (its wave has one fewer then).
fn behind(at: f64) -> f64 {
    APART * if at < 840.0 { 3.0 } else { 2.0 }
}
/// From this wave on each has a cannon.
const EVERY_WAVE: f64 = 1515.0;

pub fn on() -> bool {
    with(|c| c.st.set_bool("cannons"))
}

/// Every wave, without an end: (its number from 0, its spawn, has a cannon).
fn all() -> impl Iterator<Item = (u32, f64, bool)> {
    let mut t = 30.0;
    (0u32..).map(move |i| {
        let at = t;
        t += if at < 840.0 {
            30.0
        } else if at + 25.0 < 1800.0 {
            25.0
        } else {
            20.0
        };
        let cannon = if at < 840.0 {
            i % 3 == 2
        } else {
            // 14:25, then every second one
            at >= EVERY_WAVE || at >= 865.0 && ((at - 865.0) / 25.0).round() as i64 % 2 == 0
        };
        (i, at, cannon)
    })
}

/// A minion's base speed by the game's minute (350, from 11:00 to 26:00 25 more every 5 minutes).
pub fn speed(at: f64) -> f64 {
    let steps = if at < 660.0 {
        0.0
    } else {
        (((at - 660.0) / 300.0).floor() + 1.0).min(4.0)
    };
    350.0 + 25.0 * steps
}

/// How far a minion of wave `i` (spawned at `at`) has walked after `t` seconds. The side lanes' walk
/// faster until 14:00, from the second wave on (+111, 4.5 less each wave), for 25 seconds in four steps.
pub fn walked(i: u32, at: f64, side: bool, t: f64) -> f64 {
    let mut way = speed(at) * t;
    if side && i >= 1 && at < 840.0 {
        let first = 111.0 - 4.5 * f64::from(i - 1);
        let mut from = 0.0;
        for (k, len) in [7.0, 7.0, 7.0, 4.0].into_iter().enumerate() {
            let here = (t - from).clamp(0.0, len);
            way += (first - 15.0 * k as f64).max(0.0) * here;
            from += len;
        }
    }
    way
}

/// The lane's corners seen from a team's nexus, each with how far it is.
pub fn lane(lane: usize, team: i64) -> Vec<((f64, f64), f64)> {
    let mut p: Vec<(f64, f64)> = match lane {
        0 => TOP.to_vec(),
        1 => MID.to_vec(),
        _ => BOT.to_vec(),
    };
    if team == 200 {
        p.reverse();
    }
    let mut way = 0.0;
    let mut out = vec![(p[0], 0.0)];
    for w in p.windows(2) {
        way += (w[0].0 - w[1].0).hypot(w[0].1 - w[1].1);
        out.push((w[1], way));
    }
    out
}
/// How far it is to the lane's middle.
fn half(of: usize, team: i64) -> f64 {
    lane(of, team).last().map_or(0.0, |p| p.1 / 2.0)
}
/// When the cannon of the wave at `at` is at the path's start.
fn start(at: f64, lane: usize, team: i64) -> f64 {
    at + behind(at) + drift(at) + LATE[lane][usize::from(team == 200)]
}
/// How far a wave (with a cannon or not) is on its way at `t`, as far as the clock says.
#[cfg(test)]
pub fn place_of(wave: u32, lane: usize, team: i64, t: f64) -> Option<f64> {
    let (i, at, _) = all().nth(wave as usize)?;
    let from = start(at, lane, team);
    (t >= from).then(|| walked(i, at, lane != 1, t - from))
}
/// Where a walking wave's last and its first minion are at `t` (0 before their start).
pub fn ends(wave: u32, lane: usize, team: i64, t: f64) -> Option<(f64, f64)> {
    let (i, at, _) = all().nth(wave as usize)?;
    let on = t - start(at, lane, team);
    let way = |t: f64| walked(i, at, lane != 1, t.max(0.0));
    let first = on + behind(at);
    (first >= 0.0).then(|| (way(on - 3.0 * APART), way(first)))
}

/// A cannon minion under way (cannons.rs): its wave's number and spawn, when it is at the path's start
/// and in the lane's middle.
pub struct Wave {
    pub wave: u32,
    pub lane: usize,
    pub team: i64,
    pub at: f64,
    pub start: f64,
    pub mid: f64,
}
/// Those of the lanes of `pos` on the way at `now` (or dead since: the clock doesn't know).
pub fn under_way(events: &[Value], now: f64, mode: &str, pos: &str, look: Look) -> Vec<Wave> {
    let mut out = vec![];
    if !matches!(mode, "CLASSIC" | "PRACTICETOOL") {
        return out;
    }
    let end = look.until.at(events).min(now);
    for (wave, at, _) in all()
        .filter(|w| w.2)
        .take_while(|w| w.1 <= end)
        .filter(|w| w.1 >= look.from)
    {
        for &lane in lanes(pos).0 {
            for team in [100, 200] {
                let start = start(at, lane, team);
                if now < start || now > start + 90.0 || supers(events, team, lane, at) {
                    continue;
                }
                let mid = start + needs(wave, at, lane != 1, half(lane, team));
                out.push(Wave {
                    wave,
                    lane,
                    team,
                    at,
                    start,
                    mid,
                });
            }
        }
    }
    out
}

/// The seconds a minion of the wave needs for a way.
pub fn needs(i: u32, at: f64, side: bool, way: f64) -> f64 {
    let (mut a, mut b) = (0.0, 120.0);
    for _ in 0..30 {
        let m = (a + b) / 2.0;
        if walked(i, at, side, m) < way {
            a = m;
        } else {
            b = m;
        }
    }
    (a + b) / 2.0
}

/// Does the team's wave at `at` bring super minions on the lane (the enemy's inhibitor there down, or
/// all three)? Then it has no cannon.
fn supers(events: &[Value], team: i64, lane: usize, at: f64) -> bool {
    let foe = if team == 100 { "T2" } else { "T1" };
    let down = |l: &str| {
        let name = format!("Barracks_{foe}_{l}1");
        events.iter().any(|e| {
            e["EventName"] == "InhibKilled"
                && e["InhibKilled"].as_str().is_some_and(|n| n.contains(&name))
                && e["EventTime"]
                    .as_f64()
                    .is_some_and(|t| at >= t && at < t + 300.0)
        })
    };
    down(["L", "C", "R"][lane]) || ["L", "C", "R"].iter().all(|l| down(l))
}

/// The lanes to show for a position of the game's ("TOP", "MIDDLE", "BOTTOM", "UTILITY", else all),
/// and the one with the time.
fn lanes(pos: &str) -> (&'static [usize], usize) {
    match pos {
        "TOP" => (&[0], 0),
        "MIDDLE" => (&[1], 1),
        "BOTTOM" | "UTILITY" => (&[2], 2),
        _ => (&[0, 1, 2], 1),
    }
}

/// What shows (settings "cannonIcons" and "cannonTime", user 2026-12-12: "till the wave arrives, until
/// it spawns, or both"): the cannons on their way, the time until the next one is in the lane's middle,
/// the time until the next wave with one spawns; and for how long.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub icons: bool,
    pub mid: bool,
    pub spawn: bool,
    pub until: Until,
    /// waves that spawned before this game time are gone: the practice tool's clock was turned forward,
    /// and the game clears the lanes then (recording 2026-12-14: 75 s ahead at 2:43, no minion of
    /// either team left on any lane, the next waves by the clock again; user 16.12.)
    pub from: f64,
}

/// The practice tool's clock this much ahead of where it ran on to (s): turned forward.
pub const SKIPPED: f64 = 5.0;
/// "cannonTime"'s choices, the default first (user 2026-12-12: the walking icons, no timer).
pub const TIMES: [&str; 4] = ["none", "mid", "spawn", "both"];

/// The last waves that show (setting "cannonUntil", user 2026-12-12: "late in the game that is
/// extremely irrelevant"): those that spawn until then; the ones on their way walk on to the middle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Until {
    /// this far into the game (s)
    At(f64),
    /// the first inhibitor's fall, of either team
    Inhib,
    /// to the end, in every wave from 25:15 on
    Full,
}
/// Its choices, the default first: minutes, "own" (the minutes typed in, "cannonMin").
pub const UNTIL: [&str; 6] = ["15", "10", "20", "inhib", "full", "own"];
/// "cannonMin": its range, and what it is at first.
pub const MINUTES: (i64, i64, i64) = (2, 90, 25);
pub fn until(choice: &str, own: f64) -> Until {
    match choice {
        "inhib" => Until::Inhib,
        "full" => Until::Full,
        "own" => Until::At(own * 60.0),
        m => Until::At(m.parse().unwrap_or(15.0) * 60.0),
    }
}
impl Until {
    /// In game time, as far as the events tell.
    fn at(self, events: &[Value]) -> f64 {
        match self {
            Until::At(t) => t,
            Until::Full => f64::MAX,
            Until::Inhib => events
                .iter()
                .filter(|e| e["EventName"] == "InhibKilled")
                .filter_map(|e| e["EventTime"].as_f64())
                .fold(f64::MAX, f64::min),
        }
    }
}

pub fn look() -> Look {
    with(|c| {
        let text = |k: &str| c.st.settings.get(k).and_then(Value::as_str);
        let time = text("cannonTime");
        let own = c.st.settings.get("cannonMin").and_then(Value::as_f64);
        Look {
            icons: c.st.set_bool("cannonIcons"),
            mid: matches!(time, Some("mid" | "both")),
            spawn: matches!(time, Some("spawn" | "both")),
            until: until(
                text("cannonUntil").unwrap_or(UNTIL[0]),
                own.unwrap_or(MINUTES.2 as f64),
            ),
            from: 0.0,
        }
    })
}

/// For the timers' page at game time `now`: the time until the next one is in the lane's middle ("obj":
/// "cnext") and until the next wave with one spawns (the same with "spawn", at the base of `team`). The
/// walking ones are cannons.rs'.
pub fn list(
    events: &[Value],
    now: f64,
    mode: &str,
    (pos, team): (&str, i64),
    look: Look,
) -> Vec<Value> {
    if !matches!(mode, "CLASSIC" | "PRACTICETOOL") {
        return vec![];
    }
    let map = |(x, y): (f64, f64)| (x / timers::WORLD, 1.0 - y / timers::WORLD);
    let round = |v: f64, k: f64| (v * k).round() / k;
    let main = lanes(pos).1;
    let mut out = vec![];
    // the next one's time in the middle, the next one's spawn (no more once every wave has one)
    let (mut next, mut born): (Option<f64>, Option<f64>) = (None, None);
    let end = look.until.at(events);
    for (i, at, _) in all().filter(|w| w.2).take_while(|w| w.1 <= end) {
        if at >= EVERY_WAVE {
            break;
        }
        if at < look.from {
            continue;
        }
        for of in [100, 200] {
            if supers(events, of, main, at) {
                continue;
            }
            let there = start(at, main, of) + needs(i, at, main != 1, half(main, of));
            if there > now {
                next = Some(next.unwrap_or(there).min(there));
            }
            if at > now {
                born = born.or(Some(at));
            }
        }
        // a wave that is still to spawn: the later ones change nothing any more
        if born.is_some() {
            break;
        }
    }
    let at = |p: (f64, f64)| {
        let (x, y) = map(p);
        (round(x, 1e4), round(y, 1e4))
    };
    if let Some(t) = next.filter(|_| look.mid) {
        let (x, y) = at(NEXT_AT[main]);
        let out_at = if main == 2 { "below" } else { "side" };
        out.push(json!({ "obj": "cnext", "out": out_at, "x": x, "y": y, "until": round(t, 10.0) }));
    }
    if let Some(t) = born.filter(|_| look.spawn) {
        let (x, y) = at(SPAWN_AT[usize::from(team == 200)]);
        out.push(json!({ "obj": "cnext", "spawn": true, "x": x, "y": y, "until": t }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cannons and the time to the middle, for blue, until every wave has one.
    fn list(events: &[Value], now: f64, mode: &str, pos: &str) -> Vec<Value> {
        let look = Look {
            icons: true,
            mid: true,
            spawn: false,
            until: Until::At(EVERY_WAVE - 1.0),
            from: 0.0,
        };
        both(events, now, mode, (pos, 100), look)
    }
    /// With the walking ones (cannons.rs), as far as the clock says.
    fn both(ev: &[Value], now: f64, mode: &str, own: (&str, i64), look: Look) -> Vec<Value> {
        let mut v = crate::cannons::Cannons::default().list(ev, now, mode, own.0, look);
        v.extend(super::list(ev, now, mode, own, look));
        v
    }

    #[test]
    fn the_waves_with_a_cannon() {
        let w: Vec<f64> = all().take_while(|w| w.1 < 1900.0).map(|w| w.1).collect();
        let c: Vec<f64> = all()
            .filter(|w| w.2)
            .map(|w| w.1)
            .take_while(|t| *t < 1900.0)
            .collect();
        // the wiki's sequences: 1:30, every third wave to 13:30; 14:25, 15:15 … 24:25
        assert_eq!(&c[..3], &[90.0, 180.0, 270.0]);
        for t in [720.0, 810.0, 865.0, 915.0, 965.0, 1465.0] {
            assert!(c.contains(&t), "{t}");
        }
        for t in [840.0, 890.0, 1440.0] {
            assert!(!c.contains(&t), "{t}");
        }
        // 24:25, 25:15, 25:40: in each from then on
        let late = |v: &[f64]| -> Vec<f64> { v.iter().copied().filter(|t| *t >= 1515.0).collect() };
        assert!(c.contains(&1465.0) && !c.contains(&1490.0));
        assert_eq!(late(&c), late(&w));
        // 29:25, 29:50, 30:10: every 20 seconds
        let i = w.iter().position(|t| *t == 1765.0).unwrap();
        assert_eq!(&w[i..i + 4], &[1765.0, 1790.0, 1810.0, 1830.0]);
    }

    #[test]
    fn they_show_for_as_long_as_is_picked() {
        let show = |now: f64, choice: &str, own: f64, ev: &[Value]| {
            let look = Look {
                icons: true,
                mid: true,
                spawn: true,
                until: until(choice, own),
                from: 0.0,
            };
            let v = both(ev, now, "CLASSIC", ("MIDDLE", 100), look);
            let n = |k: &str| v.iter().filter(|x| x["obj"] == k).count();
            (n("cannon"), n("cnext"))
        };
        // 14:25 is the last before 15:00: it walks on past it, nothing is announced after it
        assert_eq!(show(860.0, "15", 0.0, &[]), (0, 2));
        assert_eq!(show(880.0, "15", 0.0, &[]), (2, 1));
        assert_eq!(show(925.0, "15", 0.0, &[]), (0, 0));
        assert_eq!(show(925.0, "20", 0.0, &[]), (2, 2));
        assert_eq!(show(925.0, "own", 15.0, &[]), (0, 0));
        assert_eq!(show(925.0, "own", 16.0, &[]), (2, 1));
        // once every wave has one: only the walking ones, to the end if picked
        assert_eq!(show(1530.0, "full", 0.0, &[]), (2, 0));
        assert_eq!(show(2400.0, "full", 0.0, &[]), (2, 0));
        // until the first inhibitor falls (either team's); the wave out already walks on
        let fell = |t: f64| {
            [json!({ "EventName": "InhibKilled", "EventTime": t, "InhibKilled": "Barracks_T1_R1" })]
        };
        assert_eq!(show(1530.0, "inhib", 0.0, &[]), (2, 0));
        assert_eq!(show(1530.0, "inhib", 0.0, &fell(1520.0)), (2, 0));
        assert_eq!(show(1560.0, "inhib", 0.0, &fell(1520.0)), (0, 0));
        // an unknown choice: 15 minutes
        assert_eq!(until("x", 3.0), Until::At(900.0));
    }

    #[test]
    fn they_meet_about_when_the_middle_does() {
        assert_eq!(speed(90.0), 350.0);
        assert_eq!(speed(660.0), 375.0);
        assert_eq!(speed(1900.0), 450.0);
        // the faster side lanes: there within a few seconds of the middle lane (that is what the
        // speed is for)
        let t = |lane: usize| needs(2, 90.0, lane != 1, half(lane, 100));
        assert!((20.0..25.0).contains(&t(1)), "{}", t(1));
        assert!((t(0) - t(1)).abs() < 5.0, "{} {}", t(0), t(1));
        assert!((t(2) - t(1)).abs() < 5.0, "{} {}", t(2), t(1));
        // both teams have the same way
        assert!((half(0, 100) - half(0, 200)).abs() < 1.0);
    }

    #[test]
    fn the_own_lane_with_its_time() {
        let kinds = |v: &[Value]| -> Vec<String> {
            v.iter()
                .map(|x| x["obj"].as_str().unwrap().to_string())
                .collect()
        };
        // before the third wave: only the time, beside the top lane's corner
        let v = list(&[], 60.0, "CLASSIC", "TOP");
        assert_eq!(kinds(&v), ["cnext"]);
        assert!((0.1..0.25).contains(&v[0]["x"].as_f64().unwrap()));
        assert!((0.1..0.25).contains(&v[0]["y"].as_f64().unwrap()));
        let there = v[0]["until"].as_f64().unwrap();
        assert!((112.0..120.0).contains(&there), "{there}");
        // on their way: one of each team; the path starts at the spawn, ends when they meet
        let v = list(&[], 100.0, "CLASSIC", "TOP");
        assert_eq!(kinds(&v), ["cannon", "cannon", "cnext"]);
        assert_eq!(v[0]["path"][0][2], json!(93.08));
        // (the time is the first team's to be there)
        assert_eq!(v[2]["until"], json!(there));
        // the same list a second later: nothing to send again
        assert_eq!(v, list(&[], 101.0, "CLASSIC", "TOP"));
        // a jungler sees every lane
        assert_eq!(list(&[], 100.0, "CLASSIC", "JUNGLE").len(), 7);
        // met: the next one's time (3:00)
        let v = list(&[], 125.0, "CLASSIC", "TOP");
        assert_eq!(kinds(&v), ["cnext"]);
        assert!((200.0..210.0).contains(&v[0]["until"].as_f64().unwrap()));
        // other modes, and once every wave has one: nothing
        assert!(list(&[], 100.0, "ARAM", "").is_empty());
        assert!(list(&[], 1520.0, "CLASSIC", "TOP").is_empty());
    }

    #[test]
    fn the_clock_turned_forward_clears_the_lanes() {
        // the practice tool's clock turned to 3:15: the cannon wave of 3:00 doesn't walk (recording
        // 2026-12-14: none was left on any lane) – the next one in the middle is the 4:30 wave's
        let look = Look {
            icons: true,
            mid: true,
            spawn: false,
            until: Until::Full,
            from: 195.0,
        };
        let at = |now: f64, look: Look| both(&[], now, "PRACTICETOOL", ("MIDDLE", 100), look);
        let v = at(200.0, look);
        assert!(v.iter().all(|x| x["obj"] != "cannon"), "{v:?}");
        let there = v[0]["until"].as_f64().unwrap();
        assert!(there > 280.0, "{there}");
        // the same without the turn: the 3:00 wave walks
        let v = at(200.0, Look { from: 0.0, ..look });
        assert!(v.iter().any(|x| x["obj"] == "cannon"), "{v:?}");
        // and the waves after it again by the clock
        let v = at(290.0, look);
        assert!(v.iter().any(|x| x["obj"] == "cannon"), "{v:?}");
    }

    #[test]
    fn what_shows_is_picked() {
        let show = |now: f64, team: i64, icons: bool, mid: bool, spawn: bool| {
            both(
                &[],
                now,
                "CLASSIC",
                ("TOP", team),
                Look {
                    icons,
                    mid,
                    spawn,
                    until: Until::At(EVERY_WAVE - 1.0),
                    from: 0.0,
                },
            )
        };
        // at 1:40 the third wave walks; the next cannon spawns at 3:00
        let v = show(100.0, 100, true, true, true);
        assert_eq!(v.len(), 4);
        let spawn = v.last().unwrap();
        assert_eq!(
            (&spawn["spawn"], &spawn["until"]),
            (&json!(true), &json!(180.0))
        );
        // at the own base: blue's bottom left, red's top right
        assert!(spawn["x"].as_f64().unwrap() < 0.15 && spawn["y"].as_f64().unwrap() > 0.85);
        let red = show(100.0, 200, false, false, true);
        assert_eq!(red.len(), 1);
        assert!(red[0]["x"].as_f64().unwrap() > 0.85 && red[0]["y"].as_f64().unwrap() < 0.15);
        // only the walking ones, only the time to the middle, nothing
        assert_eq!(show(100.0, 100, true, false, false).len(), 2);
        let mid = show(100.0, 100, false, true, false);
        assert!(mid.len() == 1 && mid[0]["spawn"].is_null());
        assert!(show(100.0, 100, false, false, false).is_empty());
        // at 24:30 the last of them walks: none spawns any more that stands out
        assert!(show(1470.0, 100, false, false, true).is_empty());
        assert_eq!(show(1470.0, 100, false, true, true).len(), 1);
    }

    /// Where the cannon's dot was on the minimap of real games (share of the map): the fourth of its
    /// wave until 14:00, the third after it. Within half the way between two minions.
    #[test]
    fn they_are_where_real_games_had_them() {
        for (now, pos, seen) in [
            (107.48, "TOP", (0.0818, 0.4222)),
            (107.48, "BOTTOM", (0.5741, 0.9178)),
            (1084.83, "BOTTOM", (0.602, 0.9157)),
            (1235.89, "TOP", (0.0827, 0.3644)),
            (1284.15, "TOP", (0.082, 0.3866)),
        ] {
            let v = list(&[], now, "CLASSIC", pos);
            let path: Vec<[f64; 3]> = v
                .iter()
                .find(|x| x["obj"] == "cannon" && x["team"] == 100)
                .and_then(|x| serde_json::from_value(x["path"].clone()).ok())
                .unwrap();
            let w = path.windows(2).find(|w| now < w[1][2]).unwrap();
            let k = (now - w[0][2]) / (w[1][2] - w[0][2]);
            let at = |i: usize| w[0][i] + (w[1][i] - w[0][i]) * k;
            let off = (at(0) - seen.0).hypot(at(1) - seen.1);
            assert!(off < 0.01, "{now} {pos}: {off}");
        }
    }

    #[test]
    fn no_cannon_beside_super_minions() {
        // red's top inhibitor down: blue's top waves have super minions
        let ev = [
            json!({ "EventName": "InhibKilled", "EventTime": 1300.0, "InhibKilled": "Barracks_T2_L1" }),
        ];
        let v = list(&ev, 1372.0, "CLASSIC", "TOP");
        let teams: Vec<i64> = v.iter().filter_map(|x| x["team"].as_i64()).collect();
        assert_eq!(teams, [200]);
        // the other lanes as always
        assert_eq!(list(&ev, 1372.0, "CLASSIC", "MIDDLE").len(), 3);
    }
}
