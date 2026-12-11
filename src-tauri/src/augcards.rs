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
static READY: AtomicBool = AtomicBool::new(false);
const LABEL: &str = "augcards";
/// The band searched for titles, in heights (`overlay::board_unit`): half its width around the
/// middle, and from/to below the top. The titles stood 0.41 down with three and with four cards
/// (GlobalScale 0.5); the band leaves room for other interface sizes. The badges go by what is read
/// – above each title, as big as its letters – so neither the card count nor the size is assumed.
const BAND_HALF: f64 = 0.9;
const BAND: (f64, f64) = (0.30, 0.52);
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
    // the window is made once; when that fails, three more tries five seconds apart
    let (mut tries, mut tried_at) = (0, 0);
    // game time the player was last seen dead: a choice stays up after the respawn until taken
    let mut dead_at = f64::MIN;
    // a choice also comes with some level-ups: read for a short while after each one
    let (mut level, mut up_at) = (0, f64::MIN);
    // while a choice can be up: a look every 450 ms, so the letters come and go with the cards
    let mut fast = false;
    while game_on() && wanted() {
        sleep(if fast { 450 } else { 1000 }).await;
        if mayhem == Some(false) {
            break;
        }
        // the game out of sight (minimised): the letters with it
        if !overlay::game_shown() {
            if shown.take().is_some() {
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
                    let t = augtiers::of(data(), champ).await;
                    let known = crate::live::game_assets(data()).await["augments"].clone();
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
        let may = now < 150.0 || now - dead_at < 90.0 || now - up_at < 20.0 || shown.is_some();
        fast = may;
        let Some(rect) = overlay::game_rect().filter(|_| may) else {
            if shown.take().is_some() {
                hide(&win);
            }
            continue;
        };
        let Some(names) = tiers.as_ref() else {
            trace(&format!("{now:.1} no tiers yet"));
            continue;
        };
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
        let read_at = now_ms();
        let words = tauri::async_runtime::spawn_blocking(move || {
            grab_rect(bx, by, bw, bh).and_then(|px| read_words(px, bw, bh))
        })
        .await
        .ok()
        .flatten()
        .unwrap_or_default();
        // each known title gets a badge above it – all on one line and one size (the titles' middle
        // values: a title's own box grows with letters like g or y, user 2026-12-11), kept while shown
        let found: Vec<(f64, f64, f64, &str)> = titles(&words)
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
            titles(&words).len(),
            badges.len()
        ));
        // two cards known at least: the choice is up (one could be any text on screen). Gone after
        // two reads in a row without (one bad read, a card growing under the mouse, is no choice taken)
        if badges.len() < 2 {
            misses += 1;
            if misses >= 2 && shown.take().is_some() {
                hide(&win);
            }
            continue;
        }
        misses = 0;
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
    }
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

fn hide(win: &Option<WebviewWindow>) {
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
