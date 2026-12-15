//! Augment tiers on the cards (setting "augCards"): in ARAM: Mayhem, while the augment choice is up,
//! a badge with the tier (S–D, augtiers.rs) sits above each card's title. The game tells no one
//! which augments it offers, so the cards' titles are read off the screen with Windows' own text
//! recognition (Windows.Media.Ocr) – only while a choice can be up (the first minutes, while the
//! player is dead and a while after, or while one is seen) and the game is in front, once a second. Nothing is sent to the game.
//!
//! Where: the titles are found where the reader finds them (see BAND).
use super::*;
#[cfg(test)]
use crate::screen::Word;
use crate::screen::{edits, grab_rect, norm, read_words, titles};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

static RUNNING: AtomicBool = AtomicBool::new(false);
/// Augment cards are up now, as far as their titles were read.
static CHOICE: AtomicBool = AtomicBool::new(false);

/// Whether an augment choice is on the screen: the skill hint keeps away from it (skillhint.rs; it lay
/// over what stands below the middle card, user 2026-12-14). Never with the letters switched off.
pub(crate) fn choice_up() -> bool {
    CHOICE.load(SeqCst)
}
static READY: AtomicBool = AtomicBool::new(false);
const LABEL: &str = "augcards";
/// The band searched for titles, in heights (`overlay::board_unit`): half its width around the
/// middle, and from/to below the top. The titles stood 0.41 down with three and with four cards
/// (GlobalScale 0.5); the band leaves room for other interface sizes. The badges go by what is read
/// – above each title, as big as its letters – so neither the card count nor the size is assumed.
const BAND_HALF: f64 = 0.9;
const BAND: (f64, f64) = (0.30, 0.52);
/// A click on a card takes it, and the letters go with the click (user 2026-12-14: they stood on for a
/// moment after it): a card reaches this far above and below its title, in heights.
const CARD: (f64, f64) = (0.22, 0.27);
/// After such a click the same cards are no choice for this long (ms): League fades them out. Others
/// (the next choice, a reroll) show at once; the same ones still there after it as well.
const FADE_MS: i64 = 1500;
/// The titles' line stays where it is for a game's size and its interface's: once seen, only a strip
/// around it is read (this far up and down, in heights) – the reader's time goes by the picture's size.
/// Every so many looks the whole band all the same, should the cards have moved.
const STRIP: f64 = 0.035;
const WHOLE_EVERY: u32 = 12;
/// The game's width and height, its interface's size (in hundredths), and the titles' middle (heights
/// below the top).
static LINE: std::sync::Mutex<Option<(Size, f64)>> = std::sync::Mutex::new(None);
type Size = (i32, i32, i64);

/// The part of the height to read at this look, below the top.
fn part_of(known: Option<f64>, look: u32) -> (f64, f64) {
    match known {
        Some(y) if !look.is_multiple_of(WHOLE_EVERY) => {
            ((y - STRIP).max(BAND.0), (y + STRIP).min(BAND.1))
        }
        _ => BAND,
    }
}
fn wanted() -> bool {
    with(|c| c.st.set_bool("augCards"))
}

pub(crate) fn on_phase(p: &str) {
    if crate::watcher::IN_GAME.contains(&p) && wanted() && !RUNNING.swap(true, SeqCst) {
        tauri::async_runtime::spawn(run());
    }
}

/// The tier of what was read on a card: the closest name (a few letters off is fine – the text
/// recognition misreads some), None when nothing is close.
pub fn match_tier<'a>(read: &str, tiers: &'a HashMap<String, String>) -> Option<&'a str> {
    let r = norm(read);
    if r.len() < 3 {
        return None;
    }
    let (best, d) = tiers
        .iter()
        .map(|(name, t)| (t, edits(&r, name)))
        .min_by_key(|x| x.1)?;
    (d <= (r.len() / 6).max(1)).then_some(best.as_str())
}

/// Name (normalised) → tier for a champion, from augtiers' answer and the augment list; a name that
/// stands twice (Arena and Mayhem ids) keeps its better tier.
pub fn name_tiers(tiers: &Value, known: &Value) -> HashMap<String, String> {
    let mut out: HashMap<String, String> = HashMap::new();
    for rarity in ["prismatic", "gold", "silver"] {
        for row in tiers[rarity].as_array().into_iter().flatten() {
            let (Some(id), Some(t)) = (row[0].as_i64(), row[1].as_str()) else {
                continue;
            };
            let Some(name) = known[id.to_string()][1].as_str() else {
                continue;
            };
            let k = norm(name);
            let rank = |x: &str| "SABCD".find(x).unwrap_or(9);
            if out.get(&k).is_none_or(|old| rank(old) > rank(t)) {
                out.insert(k, t.to_string());
            }
        }
    }
    out
}

/// Test copies only: what the loop did when, to data/augcards.log.
fn trace(line: &str) {
    if test_mode() {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(data().join("augcards.log"))
        {
            let _ = writeln!(f, "{} {line}", now_ms());
        }
    }
}

/// The player's level, 0 when it can't be read.
async fn my_level() -> i64 {
    riot::live_client("/liveclientdata/activeplayer")
        .await
        .and_then(|p| p["level"].as_i64())
        .unwrap_or(0)
}

async fn me_dead() -> bool {
    riot::live_me().await.is_some_and(|p| p["isDead"] == true)
}

/// Waits, and looks for a click on a card every 30 ms meanwhile: whether there was one. `cards`: the
/// screen rectangles of the cards shown (left, top, right, bottom).
async fn clicked_within(ms: u64, cards: &[[f64; 4]], clicks: &mut (u64, u64)) -> bool {
    if cards.is_empty() {
        sleep(ms).await;
        overlay::input_since(clicks);
        return false;
    }
    let until = now_ms() + ms as i64;
    while now_ms() < until {
        sleep(30).await;
        if let (Some((x, y)), _) = overlay::input_since(clicks) {
            if on_card(cards, f64::from(x), f64::from(y)) {
                return true;
            }
        }
    }
    false
}

fn on_card(cards: &[[f64; 4]], x: f64, y: f64) -> bool {
    cards
        .iter()
        .any(|c| (c[0]..c[2]).contains(&x) && (c[1]..c[3]).contains(&y))
}

/// The cards around their titles' middles (`at`: screen pixels), `u` a height: each as wide as the
/// titles are apart, the outer ones too.
fn cards_at(at: &[(f64, f64)], u: f64) -> Vec<[f64; 4]> {
    let mut x: Vec<f64> = at.iter().map(|a| a.0).collect();
    x.sort_by(f64::total_cmp);
    let apart = x
        .windows(2)
        .map(|w| w[1] - w[0])
        .fold(f64::INFINITY, f64::min);
    let half = apart.min(0.5 * u) / 2.0;
    at.iter()
        .map(|&(cx, y)| [cx - half, y - CARD.0 * u, cx + half, y + CARD.1 * u])
        .collect()
}

/// Whether these are other cards than those a click has just taken: a title that wasn't among them
/// (a few letters off is the same one, read badly).
fn other_cards(taken: &[String], now: &[String]) -> bool {
    now.iter()
        .any(|n| taken.iter().all(|t| edits(t, n) > (t.len() / 4).max(2)))
}

/// How many of the titles are no augment's: beside them on a choice there is only the odd misread one.
fn strangers(read: &[crate::screen::Title], names: &HashMap<String, String>) -> usize {
    read.iter()
        .filter(|t| norm(&t.text).len() >= 5 && match_tier(&t.text, names).is_none())
        .count()
}

async fn run() {
    let mut win: Option<WebviewWindow> = None;
    let mut tiers: Option<HashMap<String, String>> = None;
    // the champion the tiers are for: its icon by each letter (they are its own, not everyone's)
    let mut champ_id = 0i64;
    let mut mayhem: Option<bool> = None;
    let mut shown: Option<String> = None;
    // the badges' line (top, letter height) while a choice is shown: every badge as big and as high
    let mut line: Option<(f64, f64)> = None;
    let mut misses = 0;
    // the cards shown: where they are and their titles; after a click on one: until when, and which
    let (mut cards, mut names_up): (Vec<[f64; 4]>, Vec<String>) = (vec![], vec![]);
    let mut taken: Option<(i64, Vec<String>)> = None;
    let mut clicks = (0, 0);
    let mut looks = 0u32;
    // the window is made once; when that fails, three more tries five seconds apart
    let (mut tries, mut tried_at) = (0, 0);
    // game time the player was last seen dead: a choice stays up after the respawn until taken
    let mut dead_at = f64::MIN;
    // a choice also comes with some level-ups: read for a short while after each one
    let (mut level, mut up_at) = (0, f64::MIN);
    // while a choice can be up: a look every 450 ms, so the letters come and go with the cards
    let mut fast = false;
    while game_on() && wanted() {
        if shown.is_none() {
            cards.clear();
        }
        if clicked_within(if fast { 450 } else { 1000 }, &cards, &mut clicks).await {
            // (the choice counts as up until the cards are gone: the skill hint stays away)
            put_away(&win);
            shown = None;
            taken = Some((now_ms() + FADE_MS, std::mem::take(&mut names_up)));
            continue;
        }
        // another mode: nothing to do until the game is over (ended here, it was started anew with
        // every look at the game's phase)
        if mayhem == Some(false) {
            sleep(5000).await;
            continue;
        }
        // the game out of sight (minimised): the letters with it
        if !overlay::game_shown() {
            if shown.take().is_some() || taken.take().is_some() {
                hide(&win);
            }
            continue;
        }
        let Some(stats) = riot::live_client("/liveclientdata/gamestats").await else {
            continue;
        };
        mayhem = Some(stats["gameMode"] == "KIWI");
        if mayhem != Some(true) {
            continue;
        }
        let now = stats["gameTime"].as_f64().unwrap_or(0.0);
        // the tiers and the window ready before the first choice: the first cards show at once
        if tiers.is_none() {
            if let Some(all) = riot::live_client("/liveclientdata/allgamedata").await {
                if let Some((champ, _, _)) = bench::champ_and_pos(&all).await {
                    champ_id = champ;
                    // (offline when the game began: the names come later)
                    let known = crate::live::game_assets(data()).await["augments"].clone();
                    if known.as_object().is_none_or(|k| k.is_empty()) {
                        continue;
                    }
                    let t = augtiers::of(data(), champ).await;
                    tiers = Some(name_tiers(&t["tiers"], &known));
                    trace(&format!(
                        "{now:.1} tiers ready: {} names",
                        tiers.as_ref().map_or(0, HashMap::len)
                    ));
                }
            }
        }
        if win.is_none() && tries < 4 && now_ms() - tried_at > 5000 {
            tries += 1;
            tried_at = now_ms();
            win = open();
        }
        // a choice comes at the start and while dead, and stays up until taken: read then, while one
        // is seen, and for a while after a respawn; else nothing is read
        if me_dead().await {
            dead_at = now;
        }
        let lv = my_level().await;
        if lv > level {
            level = lv;
            up_at = now;
        }
        let may = now < 150.0
            || now - dead_at < 90.0
            || now - up_at < 20.0
            || shown.is_some()
            || taken.is_some();
        fast = may;
        let Some(rect) = overlay::game_rect().filter(|_| may) else {
            if shown.take().is_some() || taken.take().is_some() {
                hide(&win);
            }
            continue;
        };
        let Some(names) = tiers.as_ref() else {
            trace(&format!("{now:.1} no tiers yet"));
            continue;
        };
        // a window over the game: what is there stays, nothing is read through it
        if !overlay::game_uncovered() {
            continue;
        }
        // the band the titles can be in: wide and high enough for any card count and interface size
        let (left, top, w, h) = rect;
        let u = overlay::board_unit(w, h);
        let cx = f64::from(left) + f64::from(w) / 2.0;
        let half = (BAND_HALF * u).min(f64::from(w) / 2.0);
        let (bx, by) = (
            (cx - half).round() as i32,
            (f64::from(top) + BAND.0 * u).round() as i32,
        );
        let (bw, bh) = (
            (2.0 * half).round() as i32,
            ((BAND.1 - BAND.0) * u).round() as i32,
        );
        // the strip around the titles' line, once it is known
        let size = (w, h, (crate::skillhint::hud_scale() * 100.0).round() as i64);
        let known = LINE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .filter(|l| l.0 == size)
            .map(|l| l.1);
        looks = looks.wrapping_add(1);
        let part = part_of(known, looks);
        let (sy, sh) = (
            (f64::from(top) + part.0 * u).round() as i32,
            ((part.1 - part.0) * u).round() as i32,
        );
        let read_at = now_ms();
        let mut words = tauri::async_runtime::spawn_blocking(move || {
            crate::perf::timed("augments", || {
                grab_rect(bx, sy, bw, sh).and_then(|px| read_words(px, bw, sh))
            })
        })
        .await
        .ok()
        .flatten()
        .unwrap_or_default();
        // (their places in the whole band)
        for x in &mut words {
            x.y += f64::from(sy - by);
        }
        // each known title gets a badge above it – all on one line and one size (the titles' middle
        // values: a title's own box grows with letters like g or y, user 2026-12-11), kept while shown
        let all = titles(&words);
        let found: Vec<(f64, f64, f64, &str)> = all
            .iter()
            .filter_map(|t| Some((t.cx, t.top, t.h, match_tier(&t.text, names)?)))
            .collect();
        if shown.is_none() {
            line = badge_line(&found);
        }
        let badges: Vec<Value> = line.map_or(vec![], |(top, h)| {
            found
                .iter()
                .map(|&(cx, _, _, tier)| {
                    json!({ "tier": tier, "x": cx / f64::from(bw),
                        "y": (top - 1.3 * h) / f64::from(bh), "size": 1.7 * h / f64::from(bh) })
                })
                .collect()
        });
        trace(&format!(
            "{now:.1} may={may} read {} words in {} ms, {} titles, {} badges",
            words.len(),
            now_ms() - read_at,
            all.len(),
            badges.len()
        ));
        // two cards known at least: the choice is up (one could be any text on screen). Gone after
        // two reads in a row without (one bad read, a card growing under the mouse, is no choice taken)
        if badges.len() < 2 {
            // other cards stand there, read well (a stat anvil's, user 2026-12-14): gone at once
            misses += if strangers(&all, names) >= 2 { 2 } else { 1 };
            if misses >= 2 && (shown.take().is_some() || taken.take().is_some()) {
                hide(&win);
            }
            continue;
        }
        misses = 0;
        if let Some((y, high)) = badge_line(&found) {
            let mid = BAND.0 + (y + high / 2.0) / u;
            *LINE
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some((size, mid));
        }
        let read: Vec<String> = all
            .iter()
            .filter(|t| match_tier(&t.text, names).is_some())
            .map(|t| norm(&t.text))
            .collect();
        // a card was clicked: what still stands there is fading out
        if let Some((until, old)) = &taken {
            if now_ms() < *until && !other_cards(old, &read) {
                continue;
            }
            taken = None;
        }
        let at: Vec<(f64, f64)> = found
            .iter()
            .map(|f| (f64::from(bx) + f.0, f64::from(by) + f.1))
            .collect();
        cards = cards_at(&at, u);
        names_up = read;
        let key = format!("{bx},{by},{bw},{bh}{badges:?}");
        if shown.as_deref() == Some(key.as_str()) {
            if let Some(w) = win.as_ref() {
                overlay::keep_on_top(w);
            }
            continue;
        }
        let Some(w) = win.as_ref().filter(|_| READY.load(SeqCst)) else {
            continue;
        };
        let _ = w.set_position(tauri::PhysicalPosition::new(bx, by));
        let _ = w.set_size(tauri::PhysicalSize::new(bw as u32, bh as u32));
        let _ = app().emit_to(
            LABEL,
            "augcards",
            json!({ "show": true, "badges": badges, "champ": champ_id }),
        );
        overlay::show_quietly(w, true);
        shown = Some(key);
        CHOICE.store(true, SeqCst);
    }
    CHOICE.store(false, SeqCst);
    if let Some(w) = app().get_webview_window(LABEL) {
        let _ = w.close();
    }
    RUNNING.store(false, SeqCst);
}

/// One line for all badges: the middle top and the middle letter height of the titles read (cx, top,
/// height, tier); None without any.
pub fn badge_line(found: &[(f64, f64, f64, &str)]) -> Option<(f64, f64)> {
    if found.is_empty() {
        return None;
    }
    let mid = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    Some((
        mid(found.iter().map(|f| f.1).collect()),
        mid(found.iter().map(|f| f.2).collect()),
    ))
}

/// The choice is over: the letters away, the skill hint may come again.
fn hide(win: &Option<WebviewWindow>) {
    CHOICE.store(false, SeqCst);
    put_away(win);
}

fn put_away(win: &Option<WebviewWindow>) {
    if let Some(w) = win {
        let _ = app().emit_to(LABEL, "augcards", json!({ "show": false }));
        overlay::show_quietly(w, false);
    }
}

fn open() -> Option<WebviewWindow> {
    let w = overlay::overlay_window(
        LABEL,
        "augcards.html",
        "Rift Switch augment tiers",
        (200.0, 40.0),
        &READY,
        false,
    )?;
    // the letters stand over the band that is read: they must not read themselves
    screen::hide_from_capture(&w);
    Some(w)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_on_a_card_takes_the_letters_away() {
        // three cards 400 px apart, the titles 590 down, the game 1440 high
        let cards = cards_at(&[(2160.0, 590.0), (2560.0, 590.0), (2960.0, 591.0)], 1440.0);
        assert!(on_card(&cards, 2560.0, 600.0));
        assert!(on_card(&cards, 2000.0, 900.0));
        // beside them, and the reroll buttons under them
        assert!(!on_card(&cards, 1900.0, 600.0));
        assert!(!on_card(&cards, 2560.0, 1050.0));
        assert!(!on_card(&[], 2560.0, 600.0));
    }

    #[test]
    fn the_cards_fading_out_are_no_new_choice() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let old = s(&["heavyhitter", "typhoon", "madscientist"]);
        assert!(!other_cards(&old, &s(&["heavyhitter", "typhoon"])));
        assert!(!other_cards(&old, &s(&["heavvhiter", "typhoon"])));
        assert!(other_cards(
            &old,
            &s(&["heavyhitter", "goliath", "madscientist"])
        ));
    }

    #[test]
    fn only_the_titles_line_is_read_once_it_is_known() {
        assert_eq!(part_of(None, 1), BAND);
        let (a, b) = part_of(Some(0.41), 1);
        assert!((a - 0.375).abs() < 1e-9 && (b - 0.445).abs() < 1e-9);
        // now and then the whole band, and never beyond it
        assert_eq!(part_of(Some(0.41), WHOLE_EVERY), BAND);
        assert_eq!(part_of(Some(0.31), 1).0, BAND.0);
    }

    #[test]
    fn every_badge_on_one_line_and_one_size() {
        // "Typhoon" reads taller (its y) than "Mad Scientist"
        let found = [
            (100.0, 40.0, 20.0, "S"),
            (300.0, 40.0, 26.0, "A"),
            (500.0, 41.0, 20.0, "B"),
        ];
        assert_eq!(badge_line(&found), Some((40.0, 20.0)));
        assert_eq!(badge_line(&[]), None);
    }

    fn word(x: f64, y: f64, text: &str, line: usize) -> Word {
        Word {
            x,
            y,
            w: 12.0 * text.len() as f64,
            h: 26.0,
            text: text.into(),
            line,
        }
    }

    /// Windows' text recognition on a strip of titles (raw BGRA, 1958×50):
    /// RS_OCR_FILE=<file> cargo test ocr_strip -- --ignored --nocapture
    #[test]
    #[ignore]
    fn ocr_strip() {
        let Some(f) = std::env::var_os("RS_OCR_FILE") else {
            return;
        };
        let px = std::fs::read(f).unwrap();
        let words = read_words(px, 1958, 50).expect("no text recognition");
        let t = titles(&words);
        println!("{t:?}");
        assert_eq!(t.len(), 4);
        assert_eq!(norm(&t[3].text), "heavyhitter");
        assert!((t[3].cx - 1958.0 * 0.875).abs() < 40.0);
    }

    /// Any picture: RS_OCR_FILE (BGRA), RS_OCR_W × RS_OCR_H; prints the titles found.
    #[test]
    #[ignore]
    fn ocr_any() {
        if let Ok(r) = std::env::var("RS_OCR_GRAB") {
            let v: Vec<i32> = r.split(',').map(|s| s.parse().unwrap()).collect();
            let px = grab_rect(v[0], v[1], v[2], v[3]).unwrap();
            let words = read_words(px, v[2], v[3]).expect("no text recognition");
            println!(
                "{} words, max x {:.0}",
                words.len(),
                words.iter().map(|w| w.x).fold(0.0, f64::max)
            );
            for t in titles(&words) {
                println!("TITLE {:?} cx={:.0} top={:.0}", t.text, t.cx, t.top);
            }
            return;
        }
        let (Some(f), Some(w), Some(h)) = (
            std::env::var_os("RS_OCR_FILE"),
            std::env::var("RS_OCR_W").ok(),
            std::env::var("RS_OCR_H").ok(),
        ) else {
            return;
        };
        let (w, h): (i32, i32) = (w.parse().unwrap(), h.parse().unwrap());
        let words = read_words(std::fs::read(f).unwrap(), w, h).expect("no text recognition");
        for t in titles(&words) {
            println!(
                "TITLE {:?} cx={:.0} top={:.0} h={:.0}",
                t.text, t.cx, t.top, t.h
            );
        }
    }

    #[test]
    fn card_titles_find_their_tier() {
        let known = json!({ "1181": ["", "Heavy Hitter", "silver"], "181": ["", "Heavy Hitter", "silver"],
            "1056": ["", "Mind to Matter", "silver"], "1319": ["", "Upgrade Immolate", "silver"] });
        let tiers = json!({ "silver": [[1181, "S"], [181, "C"], [1056, "B"], [1319, "A"]] });
        let names = name_tiers(&tiers, &known);
        // the better tier of a name that stands twice
        assert_eq!(names["heavyhitter"], "S");
        // read a little wrong: still found; other text: nothing
        assert_eq!(match_tier("Heavy Hiter", &names), Some("S"));
        assert_eq!(match_tier("Upgrade lmmolate", &names), Some("A"));
        assert_eq!(match_tier("Damage", &names), None);
        assert_eq!(match_tier("", &names), None);
        // a stat anvil's cards are none of them
        let t = |text: &str| crate::screen::Title {
            cx: 0.0,
            top: 0.0,
            h: 20.0,
            w: 90.0,
            text: text.into(),
        };
        let anvil = ["Attack Damage Shard", "Health Shard", "Two Random Shards"].map(t);
        assert_eq!(strangers(&anvil, &names), 3);
        let choice = ["Heavy Hitter", "Mind to Matter", "Uqgrabe lmmoate"].map(t);
        assert_eq!(strangers(&choice, &names), 1);
        // three cards in one line of the reader: split where the gap is wide
        let words = vec![
            word(130.0, 290.0, "Double", 0),
            word(220.0, 290.0, "Time", 0),
            word(620.0, 290.0, "Skilled", 0),
            word(715.0, 290.0, "Sniper", 0),
            word(1110.0, 290.0, "Upgrade", 1),
            word(1210.0, 290.0, "Sheen", 1),
        ];
        let t = titles(&words);
        assert_eq!(t.len(), 3);
        assert_eq!(t[0].text, "Double Time");
        assert_eq!(t[1].text, "Skilled Sniper");
        assert_eq!(t[2].text, "Upgrade Sheen");
        assert_eq!(t[0].top, 290.0);
        assert_eq!(t[0].h, 26.0);
        assert!((t[1].cx - (620.0 + 715.0 + 72.0) / 2.0).abs() < 1e-9);
    }
}
