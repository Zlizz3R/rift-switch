//! The Baron and Elder banner (setting "buffBanner", user 2026-12-12: "a banner with the Baron behind it
//! and in it the champions who still have the buff" – to know whether to engage): after a Baron or an
//! Elder one banner per team's buff – the exact time left and the portraits of those who have the buff,
//! beside them a cinematic picture, under them a bar running down; or small, the monster's round picture
//! with a ring or bar. What shows while Tab is up and while it is held, the small one's shape, place,
//! size, opacity and background are picked in Settings (LOOKS, user 2026-12-12); its button (or a click
//! on the small one) makes it small or big in the game, dragging moves it.
//!
//! Who has it: the killer's teammates alive at the kill ("Hand of Baron" 180 s, "Aspect of the Dragon"
//! 150 s – the wiki's Baron Nashor and Elder Dragon pages, read 2026-12-12); who dies loses it. Kills and
//! deaths come from the game's own events (timers.rs asks once a second; this module shares its loop).
//! League sends nothing about the buff itself.
//!
//! The pictures come from art.rs; until they are there the monsters' round portraits stand in.
use super::*;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

const BARON_FOR: f64 = 180.0;
const ELDER_FOR: f64 = 150.0;
const LABEL: &str = "banner";
static READY: AtomicBool = AtomicBool::new(false);
/// This far from the game's edges (interface units).
const EDGE: (f64, f64) = (0.012, 0.02);

/// How it looks and when it shows: (the setting, its name here and in banner.js, the choices – the first
/// is the default). free / tab: while Tab is up / held.
pub const LOOKS: [overlay::Look; 8] = [
    ("buffBig", "big", &["full", "slim", "mirror", "frame"]),
    ("buffFree", "free", &["small", "big", "none"]),
    ("buffTab", "tab", &["big", "small", "same", "none"]),
    (
        "buffForm",
        "form",
        &["ringin", "ringtime", "ring", "under", "right"],
    ),
    ("buffBg", "bg", &["fade", "dark"]),
    (
        "buffPos",
        "pos",
        &[
            "tl", "tc", "tr", "ml", "mr", "bl", "br", "hl", "hp", "hc", "hr",
        ],
    ),
    ("buffSize", "size", &["100", "70", "85", "115", "130"]),
    ("buffAlpha", "alpha", &["100", "85", "70"]),
];

/// The picks of one moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    free: &'static str,
    tab: &'static str,
    /// the big one's shape, and the small one's
    big: &'static str,
    form: &'static str,
    /// shown on the big one: how far the team got ahead since the kill, those who lost the buff
    gold: bool,
    fallen: bool,
    bg: &'static str,
    pos: &'static str,
    size: f64,
    alpha: &'static str,
    /// the teams' colours: the pair picked for the Tab gold
    colors: &'static str,
    /// dragged there in the game (shares of its area); None: at `pos`
    at: Option<(f64, f64)>,
}
impl Look {
    fn now() -> Look {
        with(|c| {
            let p = |key: &str| overlay::picked(&c.st.settings, key);
            Look {
                free: p("buffFree"),
                tab: p("buffTab"),
                big: p("buffBig"),
                form: p("buffForm"),
                gold: c.st.set_bool("buffGold"),
                fallen: c.st.set_bool("buffFallen"),
                bg: p("buffBg"),
                pos: p("buffPos"),
                size: p("buffSize").parse::<f64>().unwrap_or(100.0) / 100.0,
                alpha: p("buffAlpha"),
                colors: p("tabColors"),
                at: c.st.settings.get("buffAt").and_then(spot_of),
            }
        })
    }
    /// Small or big, with Tab held or not; None: nothing shows then.
    fn mini(&self, held: bool) -> Option<bool> {
        match if held && self.tab != "same" {
            self.tab
        } else {
            self.free
        } {
            "none" => None,
            v => Some(v == "small"),
        }
    }
    /// Each big banner's width as a share of the full one, as banner.js bigW has it: the compact one is
    /// as wide as the time and its portraits need, and the gold when it shows.
    fn widths(&self, list: &[Value]) -> Vec<f64> {
        list.iter()
            .map(|b| {
                let n = b["champs"].as_array().map_or(0, |c| {
                    c.iter().filter(|c| self.fallen || c["out"] != true).count()
                });
                match self.big {
                    "slim" => {
                        let gold = self.gold && b["gold"].is_number();
                        0.214 + 0.107 * n.min(5) as f64 + if gold { 0.176 } else { 0.0 }
                    }
                    _ => 1.0,
                }
            })
            .collect()
    }
    /// The side the narrower ones stand on: that of the screen's edge, or of the HUD, they are at.
    fn side(&self) -> &'static str {
        match self.pos {
            "hl" | "hp" => "r",
            "hr" => "l",
            p => &p[1..],
        }
    }
    /// Does Tab change what shows?
    fn tab_matters(&self) -> bool {
        self.mini(true) != self.mini(false)
    }
    /// A click on its button: the setting it changes, and to what.
    fn toggled(&self, held: bool) -> Option<(&'static str, &'static str)> {
        let to = if self.mini(held)? { "big" } else { "small" };
        let key = if held && self.tab != "same" {
            "buffTab"
        } else {
            "buffFree"
        };
        Some((key, to))
    }
}

/// One banner in its window, in interface units (`overlay::board_unit`), as banner.html draws it: width,
/// height, the gap after it; `row`: several stand side by side (the upright small ones).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    w: f64,
    h: f64,
    gap: f64,
    row: bool,
    /// the big one's width at this size
    big_w: f64,
}
/// A window of one piece this big, for `place` (the objective alert's).
pub fn piece(w: f64, h: f64) -> Cell {
    Cell {
        w,
        h,
        gap: 0.0,
        row: false,
        big_w: w,
    }
}
pub fn cell(mini: bool, form: &str, size: f64) -> Cell {
    let (w, h, gap, row) = match (mini, form) {
        // 15.2 vw + 1.8 vw; the bar on the right: 33 vw + 4 vw
        (false, _) => (0.33, 0.152 * 0.33, 0.018 * 0.33, false),
        (_, "right") => (0.1, 0.033, 0.004, false),
        (_, "under") => (0.036, 0.047, 0.007, true),
        (_, "ring") => (0.042, 0.042, 0.007, true),
        (_, "ringin") => (0.047, 0.047, 0.007, true),
        _ => (0.042, 0.059, 0.007, true),
    };
    Cell {
        w: w * size,
        h: h * size,
        gap: gap * size,
        row,
        big_w: 0.33 * size,
    }
}

pub fn on() -> bool {
    with(|c| c.st.set_bool("buffBanner"))
}

/// A team's buff from one kill.
#[derive(Clone, Debug, PartialEq)]
struct Buff {
    elder: bool,
    at: f64,
    team: i64,
    /// the names (as `name_of`) of those who got it, in the game's order
    had: Vec<String>,
    lost: HashSet<String>,
    /// the team's lead in items at the kill (None: the app wasn't watching), and the gain since then
    lead: Option<f64>,
    gain: Option<f64>,
}
impl Buff {
    fn total(&self) -> f64 {
        if self.elder {
            ELDER_FOR
        } else {
            BARON_FOR
        }
    }
}

fn name_of(p: &Value) -> String {
    for k in ["riotIdGameName", "summonerName", "riotId"] {
        if let Some(n) = p[k].as_str().filter(|n| !n.is_empty()) {
            return n.to_string();
        }
    }
    String::new()
}
/// A player of that name in the game's events (they use the Riot ID's name, older ones the summoner's).
fn is_named(p: &Value, name: &str) -> bool {
    !name.is_empty()
        && ["riotIdGameName", "summonerName", "riotId"]
            .iter()
            .any(|k| p[k].as_str() == Some(name))
}
fn team_of(p: &Value) -> i64 {
    if p["team"] == "CHAOS" {
        200
    } else {
        100
    }
}

/// A Baron's or Elder's kill: (elder, when) – None for every other event.
fn kill(e: &Value) -> Option<(bool, f64)> {
    let elder = match e["EventName"].as_str()? {
        "BaronKill" => false,
        "DragonKill" if e["DragonType"] == "Elder" => true,
        _ => return None,
    };
    Some((elder, e["EventTime"].as_f64()?))
}

/// Is a buff running at `now`? (only then the players are asked for)
pub fn running(events: &[Value], now: f64) -> bool {
    events
        .iter()
        .filter_map(kill)
        .any(|(elder, at)| now >= at && now < at + if elder { ELDER_FOR } else { BARON_FOR })
}

/// The running buffs brought up to date with the game's events and players at `now`.
fn follow(buffs: &mut Vec<Buff>, events: &[Value], players: &[Value], now: f64) {
    // (a practice tool game set back to its start takes its buffs with it)
    buffs.retain(|b| now >= b.at - 1.0 && now < b.at + b.total());
    if players.is_empty() {
        return;
    }
    // when a player last died before / first died after a moment
    let deaths = |p: &Value| -> Vec<f64> {
        events
            .iter()
            .filter(|e| {
                e["EventName"] == "ChampionKill"
                    && e["VictimName"].as_str().is_some_and(|n| is_named(p, n))
            })
            .filter_map(|e| e["EventTime"].as_f64())
            .collect()
    };
    for e in events {
        let Some((elder, at)) = kill(e) else { continue };
        let total = if elder { ELDER_FOR } else { BARON_FOR };
        if now < at || now >= at + total {
            continue;
        }
        // the killer's team; one who isn't a player (a minion took it): the first helper's
        let by = std::iter::once(&e["KillerName"])
            .chain(e["Assisters"].as_array().into_iter().flatten())
            .filter_map(Value::as_str)
            .find_map(|n| players.iter().find(|p| is_named(p, n)));
        let Some(team) = by.map(team_of) else {
            continue;
        };
        if buffs.iter().any(|b| b.elder == elder && b.at == at) {
            continue;
        }
        // the same buff taken again: the new one counts
        buffs.retain(|b| !(b.elder == elder && b.team == team));
        // alive at the kill: not dead now, or dead only since
        let had = players
            .iter()
            .filter(|p| team_of(p) == team)
            .filter(|p| p["isDead"] != true || deaths(p).iter().any(|&t| t > at))
            .map(name_of)
            .collect();
        buffs.push(Buff {
            elder,
            at,
            team,
            had,
            lost: HashSet::new(),
            lead: None,
            gain: None,
        });
    }
    for b in buffs.iter_mut() {
        for p in players.iter().filter(|p| team_of(p) == b.team) {
            if p["isDead"] == true || deaths(p).iter().any(|&t| t > b.at) {
                b.lost.insert(name_of(p));
            }
        }
    }
}

/// How far each buff's team got ahead since the kill, in what the players' items are worth (the gold in
/// the pockets of the others the game doesn't tell) – like the "power play" of the pros' broadcasts.
fn gains(buffs: &mut [Buff], players: &[Value], prices: &HashMap<i64, i64>, now: f64) {
    if players.is_empty() || prices.is_empty() {
        return;
    }
    for b in buffs {
        let lead: f64 = players
            .iter()
            .map(|p| {
                let w = crate::bench::worth(p, prices);
                if team_of(p) == b.team {
                    w
                } else {
                    -w
                }
            })
            .sum();
        // the start only right after the kill: later on nobody knows what it was
        if b.lead.is_none() && now - b.at <= 5.0 {
            b.lead = Some(lead);
        }
        b.gain = b.lead.map(|l| (lead - l).round());
    }
}

/// The page's list: your team's buffs first, then the one that ends first; who lost the buff has "out".
/// A buff nobody has any more is gone. `ids`: the champions' numbers by alias.
fn rows(buffs: &[Buff], players: &[Value], own: i64, ids: &HashMap<String, i64>) -> Vec<Value> {
    let mut v: Vec<(&Buff, Vec<Value>)> = buffs
        .iter()
        .map(|b| {
            let champs = b
                .had
                .iter()
                .filter_map(|n| players.iter().find(|p| name_of(p) == *n))
                .map(|p| {
                    let mut c = json!({ "id": ids.get(&alias(p)).copied().unwrap_or(-1) });
                    if b.lost.contains(&name_of(p)) {
                        c["out"] = json!(true);
                    }
                    c
                })
                .collect::<Vec<_>>();
            (b, champs)
        })
        .filter(|(_, c)| c.iter().any(|c| c["out"] != true))
        .collect();
    v.sort_by(|(a, _), (b, _)| {
        (a.team != own)
            .cmp(&(b.team != own))
            .then((a.at + a.total()).total_cmp(&(b.at + b.total())))
    });
    v.into_iter()
        .map(|(b, champs)| {
            json!({ "kind": if b.elder { "elder" } else { "baron" }, "mine": b.team == own,
                    "until": b.at + b.total(), "total": b.total(), "gold": b.gain, "champs": champs })
        })
        .collect()
}

/// A champion's alias in small letters ("game_character_displayname_MonkeyKing" → "monkeyking").
fn alias(p: &Value) -> String {
    p["rawChampionName"]
        .as_str()
        .unwrap_or("")
        .rsplit('_')
        .next()
        .unwrap_or("")
        .to_lowercase()
}

/// The setting "buffAt": { x, y }, each 0–1.
pub fn spot_of(v: &Value) -> Option<(f64, f64)> {
    let n = |k: &str| v[k].as_f64().filter(|x| x.is_finite());
    Some((n("x")?.clamp(0.0, 1.0), n("y")?.clamp(0.0, 1.0)))
}

/// What the picked places keep clear of (physical pixels): the minimap's square (timers.rs `map_spot`)
/// with the team's portraits above it and its two buttons beside it, and the top right corner left free
/// under the score, the FPS line and Rift Switch's own alerts and benchmarks.
#[derive(Clone, Copy, Debug)]
pub struct Around {
    pub map: (i32, i32, u32),
    pub flip: bool,
    pub corner: (i32, i32),
    /// the HUD's size in the middle, against the one measured (timers.rs `hud_cfg`)
    pub hud: f64,
}
/// Measured on two 5120×1440 screenshots (interface units): the team's portraits above the minimap, the
/// buttons beside it, and half the width of the HUD in the middle.
const PORTRAITS: f64 = 0.14;
const MAP_BUTTONS: f64 = 0.1;
const HUD_HALF: f64 = 0.38;
/// The HUD at its middle size (a 5120×1440 screenshot, 2026-12-12; from the screen's middle and its
/// bottom): the left end with the champion's numbers open, the right end, the left end of the buffs
/// over it, its top and the top of two rows of buffs. `GAP` clear of them.
const HUD_LEFT: f64 = 0.467;
const HUD_RIGHT: f64 = 0.336;
const HUD_BUFFS: f64 = 0.242;
const HUD_TOP: f64 = 0.118;
const HUD_BUFFS_TOP: f64 = 0.179;
const GAP: f64 = 0.008;

/// The window (x, y, width, height; physical pixels) for `n` banners in the game's client area: where it
/// was dragged, else at `pos` ("tl" top left … "br" bottom right, "m" in the middle of a side, "h" at the
/// HUD) clear of what is `around`; always whole inside the game.
pub fn place(
    (left, top, w, h): (i32, i32, i32, i32),
    n: usize,
    c: Cell,
    pos: &str,
    around: &Around,
    at: Option<(f64, f64)>,
) -> (i32, i32, u32, u32) {
    let u = overlay::board_unit(w, h);
    let n = n as f64;
    let (cw, ch) = if c.row {
        (n * (c.w + c.gap), c.h)
    } else {
        (c.w, n * (c.h + c.gap))
    };
    let (ww, wh) = ((cw * u).round().max(1.0), (ch * u).round().max(1.0));
    let (gw, gh) = (f64::from(w), f64::from(h));
    // (the gap after the last one doesn't count at the right and the bottom edge)
    let (gx, gy) = if c.row {
        (c.gap * u, 0.0)
    } else {
        (0.0, c.gap * u)
    };
    // at the HUD ("h"): left or right of it, over the champion's picture (left of the buffs there) or
    // over the buffs in the middle
    let at_hud = |side: u8| {
        let (mid, k, gap) = (gw / 2.0, around.hud * u, GAP * u);
        let over = |top: f64| gh - top * k - gap - wh + gy;
        let (mx, ms) = (f64::from(around.map.0 - left), f64::from(around.map.2));
        // free from here to there: the minimap with its buttons on one side
        let (from, to) = if around.flip {
            (mx + ms + MAP_BUTTONS * u, gw - EDGE.0 * u)
        } else {
            (EDGE.0 * u, mx - MAP_BUTTONS * u)
        };
        let best = match side {
            b'l' => mid - HUD_LEFT * k - gap - ww + gx,
            b'p' => mid - HUD_BUFFS * k - gap - ww + gx,
            b'r' => mid + HUD_RIGHT * k + gap,
            _ => (gw - ww + gx) / 2.0,
        };
        let x = best.min(to - ww + gx).max(from);
        if matches!(side, b'l' | b'r') && (x - best).abs() < 1.0 {
            return (x, gh - EDGE.1 * u - wh + gy);
        }
        // over the HUD, and over the buffs where they are (no room beside it: over its end)
        let buffs = x + ww - gx > mid - HUD_BUFFS * k && x < mid + 0.05 * k;
        (x, over(if buffs { HUD_BUFFS_TOP } else { HUD_TOP }))
    };
    let home = || {
        if let Some(side) = pos.strip_prefix('h') {
            return at_hud(side.as_bytes()[0]);
        }
        let (row, side) = (pos.as_bytes()[0], pos.as_bytes()[1]);
        let mut x = match side {
            b'c' => (gw - ww + gx) / 2.0,
            b'r' => gw - EDGE.0 * u - ww + gx,
            _ => EDGE.0 * u,
        };
        let mut y = match row {
            b'm' => (gh - wh + gy) / 2.0,
            b'b' => gh - EDGE.1 * u - wh + gy,
            _ => EDGE.1 * u,
        };
        if pos == "tr" {
            x = f64::from(around.corner.0 - left) - ww + gx;
            y = f64::from(around.corner.1 - top);
        } else if row != b't' && side == if around.flip { b'l' } else { b'r' } {
            // the minimap's side: beside it at the bottom where the big one has room there (a wide
            // screen; the small one goes the same way, so that Tab doesn't throw it about), else and
            // in the middle above the team's portraits
            let (mx, my, ms) = around.map;
            let (mx, my, ms) = (f64::from(mx - left), f64::from(my - top), f64::from(ms));
            let room = if around.flip {
                gw / 2.0 - HUD_HALF * u - (mx + ms + MAP_BUTTONS * u)
            } else {
                mx - MAP_BUTTONS * u - (gw / 2.0 + HUD_HALF * u)
            };
            if row == b'b' && room >= c.big_w * u {
                x = if around.flip {
                    mx + ms + MAP_BUTTONS * u
                } else {
                    mx - MAP_BUTTONS * u - ww + gx
                };
            } else {
                y = y.min(my - PORTRAITS * u - wh + gy);
            }
        }
        (x, y)
    };
    let (x, y) = at.map_or_else(home, |(x, y)| (x * gw, y * gh));
    (
        left + x.min(gw - ww).max(0.0).round() as i32,
        top + y.min(gh - wh).max(0.0).round() as i32,
        ww as u32,
        wh as u32,
    )
}

/// Where a point in the window (shares) lies on the big banner there: how far down its row, and how far
/// from the side its button is on (shares of the full width). `widths`: the banners' own, `side`: where
/// the narrower ones stand (l, c or r). None: beside a narrower one.
fn on_big((fx, fy): (f64, f64), widths: &[f64], side: &str, mirror: bool) -> Option<(f64, f64)> {
    let y = fy * widths.len() as f64;
    let w = *widths.get(y as usize)?;
    let widest = widths.iter().copied().fold(0.0, f64::max);
    let x = fx * widest
        - match side {
            "r" => widest - w,
            "c" => (widest - w) / 2.0,
            _ => 0.0,
        };
    (x >= 0.0 && x <= w).then(|| (y.fract(), if mirror { x } else { w - x }))
}
/// The button's corner with a little room around it (banner.html .min).
fn on_button((row, from_side): (f64, f64)) -> bool {
    from_side < 0.1 && row < 0.52
}

struct Drag {
    from: (i32, i32),
    start: (i32, i32),
    press: (f64, f64),
    moved: Option<(f64, f64)>,
}

/// The banner of one game: the buffs and the window.
#[derive(Default)]
pub struct Banner {
    buffs: Vec<Buff>,
    list: Vec<Value>,
    ids: HashMap<String, i64>,
    win: Option<WebviewWindow>,
    tries: overlay::Tries,
    art_sent: bool,
    shown: Option<((i32, i32, u32, u32), String)>,
    /// whether Tab was held the last time, and the looks then
    held: bool,
    look: Option<Look>,
    /// the game time sent last, and when
    sent: (f64, i64),
    hov: Option<(f64, f64)>,
    raised_at: i64,
    drag: Option<Drag>,
}

impl Banner {
    /// The game's answer of this second: its events and, while a buff runs, its players.
    pub async fn game(
        &mut self,
        events: &[Value],
        players: &[Value],
        prices: &HashMap<i64, i64>,
        now: f64,
        own: i64,
    ) {
        if !on() {
            self.buffs.clear();
            self.list.clear();
            return;
        }
        if self.ids.is_empty() && !players.is_empty() {
            self.ids = crate::live::champions(data())
                .await
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| Some((c["alias"].as_str()?.to_lowercase(), c["id"].as_i64()?)))
                .collect();
        }
        follow(&mut self.buffs, events, players, now);
        gains(&mut self.buffs, players, prices, now);
        if !players.is_empty() || self.buffs.is_empty() {
            self.list = rows(&self.buffs, players, own, &self.ids);
        }
    }

    /// Does a press or release of Tab change what shows now? (the loop then looks at the key often)
    pub fn watches_tab(&self) -> Option<bool> {
        (self.shown.is_some() && self.look.as_ref().is_some_and(Look::tab_matters))
            .then_some(self.held)
    }

    /// Shows, moves or hides the window. `rect`: the game's area while it can be seen, `at`: the game
    /// time now, `around`: what its place keeps clear of there, `click` and `mouse` only while the game is in front. Returns whether the mouse is on
    /// it and whether it is being dragged (the loop then runs faster).
    pub fn show(
        &mut self,
        rect: Option<(i32, i32, i32, i32)>,
        around: impl Fn((i32, i32, i32, i32)) -> Around,
        at: f64,
        click: Option<(i32, i32)>,
        mouse: Option<(i32, i32)>,
    ) -> (bool, bool) {
        let n = self.list.len();
        let look = Look::now();
        let never = look.mini(true).is_none() && look.mini(false).is_none();
        let Some(rect) = rect.filter(|_| n > 0 && !never && on()) else {
            self.drag = None;
            if let (Some(w), Some(_)) = (&self.win, self.shown.take()) {
                let _ = app().emit_to(LABEL, "banner", json!({ "show": false }));
                overlay::show_quietly(w, false);
            }
            return (false, false);
        };
        if self.win.is_none() && self.tries.next() {
            self.art_sent = false;
            self.win = overlay::overlay_window(
                LABEL,
                "banner.html",
                "Rift Switch buff banner",
                (300.0, 90.0),
                &READY,
                false,
            );
            // Windows makes no such window smaller than 136×39 unless told so: one ring is
            if let Some(w) = &self.win {
                let _ = w.set_min_size(Some(tauri::PhysicalSize::new(1, 1)));
            }
        }
        let Some(w) = self.win.clone().filter(|_| READY.load(SeqCst)) else {
            return (false, false);
        };
        if !self.art_sent {
            self.art_sent = true;
            tauri::async_runtime::spawn(async {
                let a = crate::art::of(&crate::art::BANNER).await;
                let _ = app().emit_to(LABEL, "banner-art", a);
            });
        }
        // what shows with Tab as it is; nothing then: what the other state shows waits off the screen,
        // drawn already, so that Tab only moves it in
        let held = overlay::tab_held();
        let hidden = look.mini(held).is_none();
        let mini = look.mini(held).or(look.mini(!held)).unwrap_or(false);
        let corner = self.drag.as_ref().and_then(|d| d.moved).or(look.at);
        // narrower ones (compact) stand on the side of the screen they are at; dragged, on the left
        let side = if corner.is_some() { "l" } else { look.side() };
        let widths = look.widths(&self.list);
        let mut shape = cell(mini, look.form, look.size);
        if !mini {
            shape.w *= widths.iter().copied().fold(0.0, f64::max);
        }
        let mut spot = place(rect, n, shape, look.pos, &around(rect), corner);
        if hidden {
            (spot.0, spot.1) = (overlay::OFF, overlay::OFF);
            self.drag = None;
        }
        self.held = held;
        // the page first: with its new shape it waits for the window's new size (banner.js `fits`)
        let unit = 0.0033 * look.size * overlay::board_unit(rect.2, rect.3);
        let key = format!(
            "{mini}{side}{unit}{look:?}{}",
            Value::from(self.list.clone())
        );
        let drift = (self.sent.0 + (now_ms() - self.sent.1) as f64 / 1000.0 - at).abs();
        let first = self.shown.is_none();
        if self.shown.as_ref().map(|s| &s.1) != Some(&key) || drift > 0.5 {
            self.sent = (at, now_ms());
            let _ = app().emit_to(
                LABEL,
                "banner",
                json!({ "show": true, "now": at, "mini": mini, "list": self.list,
                        "shape": f64::from(spot.2) / f64::from(spot.3), "unit": unit,
                        "look": { "form": look.form, "big": look.big, "gold": look.gold, "fallen": look.fallen,
                                  "side": side, "bg": look.bg, "colors": look.colors, "alpha": look.alpha } }),
            );
        }
        let was = self.shown.as_ref().map(|s| s.0);
        if was != Some(spot) {
            if was.is_some_and(|o| (o.2, o.3) == (spot.2, spot.3)) {
                overlay::move_to(&w, spot.0, spot.1);
            } else {
                let _ = w.set_position(tauri::PhysicalPosition::new(spot.0, spot.1));
                let _ = w.set_size(tauri::PhysicalSize::new(spot.2, spot.3));
            }
        }
        if first {
            overlay::show_quietly(&w, true);
        }
        self.shown = Some((spot, key));
        self.look = Some(look.clone());
        if !hidden && now_ms() - self.raised_at > 300 {
            self.raised_at = now_ms();
            overlay::keep_on_top(&w);
        }
        // the mouse: its button lights up, a press that stays a click hits it, one that moves drags
        // (beside a narrower one the window is see-through: nothing there)
        let on_it = |m: (i32, i32)| {
            timers::share_in(spot, m)
                .filter(|&p| mini || on_big(p, &widths, side, look.big == "mirror").is_some())
        };
        let hov = mouse.and_then(on_it);
        if self.drag.is_none() && hov != self.hov {
            self.hov = hov;
            let _ = app().emit_to(
                LABEL,
                "banner-hover",
                hov.map(|(x, y)| json!({ "x": x, "y": y })),
            );
        }
        if let (None, Some(c)) = (&self.drag, click) {
            if let Some(press) = on_it(c) {
                self.drag = Some(Drag {
                    from: c,
                    start: (spot.0, spot.1),
                    press,
                    moved: None,
                });
            }
        }
        if let Some(d) = self.drag.as_mut() {
            if overlay::left_button_down() {
                if let Some(m) = mouse {
                    let (dx, dy) = (m.0 - d.from.0, m.1 - d.from.1);
                    if d.moved.is_some() || dx.abs() + dy.abs() > 5 {
                        d.moved = Some((
                            f64::from(d.start.0 + dx - rect.0) / f64::from(rect.2),
                            f64::from(d.start.1 + dy - rect.1) / f64::from(rect.3),
                        ));
                    }
                }
            } else if let Some(d) = self.drag.take() {
                match d.moved {
                    // kept where it really is (whole inside the game)
                    Some(_) => {
                        let v = json!({ "x": f64::from(spot.0 - rect.0) / f64::from(rect.2),
                                        "y": f64::from(spot.1 - rect.1) / f64::from(rect.3) });
                        with(|c| c.st.settings.insert("buffAt".into(), v));
                        crate::save();
                    }
                    // the small one is a button as a whole
                    None if mini
                        || on_big(d.press, &widths, side, look.big == "mirror")
                            .is_some_and(on_button) =>
                    {
                        if let Some((k, v)) = look.toggled(held) {
                            with(|c| c.st.settings.insert(k.into(), json!(v)));
                            crate::save();
                        }
                    }
                    None => {}
                }
            }
        }
        (hov.is_some(), self.drag.is_some())
    }

    /// The game is over: the window goes.
    pub fn close(&mut self) {
        if let Some(w) = self.win.take() {
            let _ = w.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(name: &str, team: &str, dead: bool) -> Value {
        json!({ "riotIdGameName": name, "team": team, "isDead": dead,
                "rawChampionName": format!("game_character_displayname_{name}") })
    }
    fn ids() -> HashMap<String, i64> {
        [
            ("ahri", 103),
            ("garen", 86),
            ("zed", 238),
            ("monkeyking", 62),
        ]
        .into_iter()
        .map(|(a, i)| (a.to_string(), i))
        .collect()
    }

    #[test]
    fn the_living_get_the_baron_and_the_dead_lose_it() {
        let mut b = vec![];
        let mut events = vec![
            json!({ "EventName": "ChampionKill", "EventTime": 1490.0, "VictimName": "Garen" }),
            json!({ "EventName": "BaronKill", "EventTime": 1500.0, "KillerName": "Ahri" }),
        ];
        assert!(running(&events, 1501.0));
        assert!(!running(&events, 1680.0));
        // Garen lies dead at the kill: he never gets it
        let players = [
            p("Ahri", "ORDER", false),
            p("Garen", "ORDER", true),
            p("MonkeyKing", "ORDER", false),
            p("Zed", "CHAOS", false),
        ];
        follow(&mut b, &events, &players, 1501.0);
        let r = rows(&b, &players, 100, &ids());
        assert_eq!(r.len(), 1);
        assert_eq!(r[0]["kind"], "baron");
        assert_eq!(r[0]["mine"], true);
        assert_eq!(r[0]["until"], json!(1680.0));
        assert_eq!(r[0]["champs"], json!([{ "id": 103 }, { "id": 62 }]));
        // back alive he still has none; Wukong dies and loses it for good
        events.push(
            json!({ "EventName": "ChampionKill", "EventTime": 1520.0, "VictimName": "MonkeyKing" }),
        );
        let later = [
            p("Ahri", "ORDER", false),
            p("Garen", "ORDER", false),
            p("MonkeyKing", "ORDER", false),
            p("Zed", "CHAOS", false),
        ];
        follow(&mut b, &events, &later, 1560.0);
        assert_eq!(
            rows(&b, &later, 100, &ids())[0]["champs"],
            json!([{ "id": 103 }, { "id": 62, "out": true }])
        );
        // the last one falls: no banner; and after three minutes it is over anyway
        let mut none = later.to_vec();
        none[0]["isDead"] = json!(true);
        follow(&mut b, &events, &none, 1561.0);
        assert!(rows(&b, &none, 100, &ids()).is_empty());
        follow(&mut b, &events, &later, 1680.0);
        assert!(b.is_empty());
    }

    #[test]
    fn both_teams_and_a_kill_seen_late() {
        // the app started in the middle: Zed died before the Elder and is back, Ahri died after it
        let events = vec![
            json!({ "EventName": "DragonKill", "EventTime": 900.0, "DragonType": "Fire", "KillerName": "Ahri" }),
            json!({ "EventName": "DragonKill", "EventTime": 2000.0, "DragonType": "Elder", "KillerName": "Minion", "Assisters": ["Zed"] }),
            json!({ "EventName": "BaronKill", "EventTime": 2030.0, "KillerName": "Ahri" }),
            json!({ "EventName": "ChampionKill", "EventTime": 2040.0, "VictimName": "Ahri" }),
        ];
        let players = [
            p("Ahri", "ORDER", true),
            p("Garen", "ORDER", false),
            p("Zed", "CHAOS", false),
        ];
        let mut b = vec![];
        follow(&mut b, &events, &players, 2050.0);
        let r = rows(&b, &players, 100, &ids());
        // yours first, then theirs; the fire drake gives no such buff
        assert_eq!(
            r.iter().map(|x| x["kind"].clone()).collect::<Vec<_>>(),
            [json!("baron"), json!("elder")]
        );
        assert_eq!(
            r[0]["champs"],
            json!([{ "id": 103, "out": true }, { "id": 86 }])
        );
        assert_eq!(r[1]["champs"], json!([{ "id": 238 }]));
        assert_eq!(r[1]["until"], json!(2150.0));
        // seen from the other side the Elder stands first
        assert_eq!(rows(&b, &players, 200, &ids())[0]["kind"], "elder");
    }

    #[test]
    fn its_window_stays_inside_the_game() {
        let at = |g, n, c, pos, dragged| place(g, n, c, pos, &around(g, false), dragged);
        let g = (0, 0, 5120, 1440);
        let big = cell(false, "ring", 1.0);
        // home: top left, as wide as the banner
        assert_eq!(at(g, 1, big, "tl", None), (17, 29, 475, 81));
        assert_eq!(at(g, 2, big, "tl", None).3, 162);
        // dragged past the right edge: whole inside
        let s = at(g, 1, big, "tl", Some((1.0, 1.0)));
        assert_eq!((s.0 + s.2 as i32, s.1 + s.3 as i32), (5120, 1440));
        // a second screen to the left
        let hd = (-1920, 0, 1920, 1080);
        assert_eq!(
            at(hd, 1, cell(true, "right", 1.0), "tl", None),
            (-1907, 22, 108, 40)
        );
        // the upright small ones side by side, half as big again
        let ring = cell(true, "ring", 1.0);
        assert_eq!(at(hd, 2, ring, "tl", None), (-1907, 22, 106, 45));
        assert_eq!(
            at(hd, 1, cell(true, "ring", 1.3), "tl", None),
            (-1907, 22, 69, 59)
        );
        // the other places: as far from their edges as at home, the gap after the last one aside
        let s = at(g, 1, big, "tc", None);
        assert!((s.0 * 2 + s.2 as i32 - 5120).abs() <= 1 && s.1 == 29);
        let s = at(g, 1, ring, "ml", None);
        assert!((s.1 * 2 + s.3 as i32 - 1440).abs() <= 1 && s.0 == 17);
        // the button: each banner's top right corner
        let hit = |p, w: &[f64], side, mirror| on_big(p, w, side, mirror).map(on_button);
        let two = [1.0, 1.0];
        assert_eq!(hit((0.95, 0.1), &two, "l", false), Some(true));
        assert_eq!(hit((0.95, 0.6), &two, "l", false), Some(true));
        assert_eq!(hit((0.95, 0.4), &two, "l", false), Some(false));
        assert_eq!(hit((0.95, 0.9), &two, "l", false), Some(false));
        assert_eq!(hit((0.5, 0.1), &two[..1], "l", false), Some(false));
        // mirrored, the top left one
        assert_eq!(hit((0.05, 0.1), &two, "r", true), Some(true));
        assert_eq!(hit((0.95, 0.1), &two, "r", true), Some(false));
        // two compact ones, the second half as wide: its button is further in, beside it is nothing
        let w = [1.0, 0.5];
        assert_eq!(hit((0.45, 0.6), &w, "l", false), Some(true));
        assert_eq!(hit((0.7, 0.6), &w, "l", false), None);
        assert_eq!(hit((0.7, 0.1), &w, "l", false), Some(false));
        assert_eq!(hit((0.95, 0.6), &w, "r", false), Some(true));
        assert_eq!(hit((0.3, 0.6), &w, "r", false), None);
        assert_eq!(hit((0.7, 0.6), &w, "c", false), Some(true));
    }

    /// The minimap at full size and the free corner, as timers.rs gives them.
    fn around(g: (i32, i32, i32, i32), flip: bool) -> Around {
        Around {
            map: timers::map_spot(g, 3.0, flip),
            flip,
            corner: (g.0 + g.2 - 110, g.1 + 160),
            hud: 1.0,
        }
    }

    #[test]
    fn the_picked_places_keep_clear_of_the_games_own() {
        let (wide, hd) = ((0, 0, 5120, 1440), (-1920, 0, 1920, 1080));
        let (big, ring) = (cell(false, "ring", 1.0), cell(true, "ring", 1.0));
        let right = |s: (i32, i32, u32, u32)| s.0 + s.2 as i32;
        let low = |s: (i32, i32, u32, u32)| s.1 + s.3 as i32;
        // top right: in the free corner
        let s = place(wide, 1, big, "tr", &around(wide, false), None);
        assert_eq!((right(s), s.1), (5010, 160));
        for flip in [false, true] {
            for (g, beside) in [(wide, true), (hd, false)] {
                let a = around(g, flip);
                let u = overlay::board_unit(g.2, g.3);
                let gap = (0.007 * u) as i32 + 2;
                let frames = a.map.1 - (0.13 * u) as i32;
                let (m, b) = if flip { ("ml", "bl") } else { ("mr", "br") };
                for (n, c) in [(1, big), (2, big), (1, ring), (2, ring)] {
                    // the middle of the minimap's side: above the team's portraits
                    let s = place(g, n, c, m, &a, None);
                    assert!(low(s) <= frames + gap && s.1 > g.1, "{s:?}");
                    // the bottom: beside the minimap with room for the big one, else above the portraits –
                    // small and big the same way
                    let s = place(g, n, c, b, &a, None);
                    let clear = if flip {
                        s.0 > a.map.0 + a.map.2 as i32
                    } else {
                        right(s) < a.map.0
                    };
                    assert_eq!(clear, beside, "{s:?}");
                    assert_eq!(low(s) <= frames + gap, !beside, "{s:?}");
                }
                // the other side's corners are free
                let o = if flip { "br" } else { "bl" };
                let s = place(g, 1, big, o, &a, None);
                assert!((low(s) - (g.1 + g.3 - (0.02 * u) as i32)).abs() <= gap);
            }
        }
    }

    #[test]
    fn around_the_hud() {
        let (wide, hd) = ((0, 0, 5120, 1440), (0, 0, 1920, 1080));
        let (big, ring) = (cell(false, "ring", 1.0), cell(true, "ringin", 1.0));
        for flip in [false, true] {
            for g in [wide, hd] {
                let a = around(g, flip);
                let u = overlay::board_unit(g.2, g.3);
                let (mid, low) = (f64::from(g.2) / 2.0, f64::from(g.3));
                for (n, c) in [(1, big), (2, big), (1, ring), (2, ring)] {
                    for pos in ["hl", "hp", "hc", "hr"] {
                        let s = place(g, n, c, pos, &a, None);
                        let (x, y) = (f64::from(s.0), f64::from(s.1));
                        // (the gap after the last one lies in the window too)
                        let (r, b) = (
                            x + f64::from(s.2) - if c.row { c.gap * u } else { 0.0 },
                            y + f64::from(s.3) - if c.row { 0.0 } else { c.gap * u },
                        );
                        let what = format!("{pos} {n} {s:?} in {g:?} flip {flip}");
                        // never over the HUD, its buffs or the minimap
                        let beside = r <= mid - HUD_LEFT * u || x >= mid + HUD_RIGHT * u;
                        assert!(beside || b <= low - HUD_TOP * u, "{what}");
                        let buffs = r > mid - HUD_BUFFS * u && x < mid + 0.05 * u;
                        assert!(!buffs || b <= low - HUD_BUFFS_TOP * u, "{what}");
                        let (mx, ms) = (f64::from(a.map.0), f64::from(a.map.2));
                        assert!(r <= mx || x >= mx + ms, "{what}");
                    }
                }
            }
        }
        // where the user had dragged the rings on 2026-12-12: over the champion's picture
        let s = place(wide, 2, ring, "hp", &around(wide, false), None);
        assert!((s.0 - 2050).abs() < 40 && (s.1 - 1190).abs() < 30, "{s:?}");
        // a bigger HUD: further away
        let mut a = around(wide, false);
        a.hud = 1.3;
        assert!(
            place(wide, 1, big, "hl", &a, None).0
                < place(wide, 1, big, "hl", &around(wide, false), None).0
        );
    }

    #[test]
    fn the_gold_since_the_kill() {
        let prices: HashMap<i64, i64> = [(1, 3000), (2, 1000)].into();
        let with = |name, team, items: &[i64]| {
            let mut x = p(name, team, false);
            x["items"] = items
                .iter()
                .map(|i| json!({ "itemID": i, "count": 1 }))
                .collect();
            x
        };
        let events =
            [json!({ "EventName": "BaronKill", "EventTime": 1500.0, "KillerName": "Ahri" })];
        let at = |b: &mut Vec<Buff>, ahri: &[i64], zed: &[i64], now| {
            let pl = [with("Ahri", "ORDER", ahri), with("Zed", "CHAOS", zed)];
            follow(b, &events, &pl, now);
            gains(b, &pl, &prices, now);
            rows(b, &pl, 100, &ids())[0]["gold"].clone()
        };
        // 2000 ahead at the kill; then an item for each, the enemy's the smaller one
        let mut b = vec![];
        assert_eq!(at(&mut b, &[1], &[2], 1501.0), json!(0.0));
        assert_eq!(at(&mut b, &[1, 1], &[2], 1560.0), json!(3000.0));
        assert_eq!(at(&mut b, &[1, 1], &[2, 1, 2], 1600.0), json!(-1000.0));
        // the app came later: nobody knows
        assert_eq!(at(&mut vec![], &[1], &[2], 1530.0), Value::Null);
    }

    #[test]
    fn compact_ones_are_as_wide_as_their_portraits_need() {
        let mut l = look("big", "same");
        let list = [
            json!({ "champs": [{ "id": 1 }, { "id": 2 }, { "id": 3 }, { "id": 4 }, { "id": 5 }] }),
            json!({ "champs": [{ "id": 1 }, { "id": 2, "out": true }] }),
        ];
        assert_eq!(l.widths(&list), [1.0, 1.0]);
        l.big = "slim";
        let w = l.widths(&list);
        assert!((w[0] - 0.749).abs() < 1e-9 && (w[1] - 0.321).abs() < 1e-9);
        l.fallen = true;
        assert!((l.widths(&list)[1] - 0.428).abs() < 1e-9);
        // the gold takes its place only where there is a number
        l.gold = true;
        let w = l.widths(&[
            json!({ "gold": 500.0, "champs": [{ "id": 1 }] }),
            json!({ "gold": null, "champs": [{ "id": 1 }] }),
        ]);
        assert!((w[0] - 0.497).abs() < 1e-9 && (w[1] - 0.321).abs() < 1e-9);
    }

    fn look(free: &'static str, tab: &'static str) -> Look {
        Look {
            free,
            tab,
            big: "full",
            gold: false,
            fallen: false,
            form: "ring",
            bg: "fade",
            pos: "tl",
            size: 1.0,
            alpha: "100",
            colors: "br",
            at: None,
        }
    }

    #[test]
    fn what_shows_with_tab_and_without() {
        // the same either way: Tab changes nothing, the button changes both
        let l = look("big", "same");
        assert_eq!((l.mini(false), l.mini(true)), (Some(false), Some(false)));
        assert!(!l.tab_matters());
        assert_eq!(l.toggled(true), Some(("buffFree", "small")));
        // small, big while Tab is held: the button changes what is seen at the time
        let l = look("small", "big");
        assert_eq!((l.mini(false), l.mini(true)), (Some(true), Some(false)));
        assert!(l.tab_matters());
        assert_eq!(l.toggled(false), Some(("buffFree", "big")));
        assert_eq!(l.toggled(true), Some(("buffTab", "small")));
        // only while Tab is held, and then the small one
        let l = look("none", "small");
        assert_eq!((l.mini(false), l.mini(true)), (None, Some(true)));
        assert!(l.tab_matters() && l.toggled(false).is_none());
        // never
        assert!(look("none", "same").mini(true).is_none());
    }
}
