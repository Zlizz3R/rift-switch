//! Augment tiers on the cards (setting "augCards"): in ARAM: Mayhem, while the augment choice is up,
//! a badge with the tier (S–D, augtiers.rs) sits above each card's title. The game tells no one
//! which augments it offers, so the cards' titles are read off the screen with Windows' own text
//! recognition (Windows.Media.Ocr) – only while a choice can be up (the first minutes, while the
//! player is dead and a while after, or while one is seen) and the game is in front, once a second. Nothing is sent to the game.
//!
//! Where: the titles are found where the reader finds them (see BAND).
use super::*;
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

/// Letters and digits, lower case: "Mind to Matter" → "mindtomatter".
pub fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

pub(crate) fn edits(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut prev = row[0];
        row[0] = i;
        for j in 1..=b.len() {
            let cur = row[j];
            row[j] = (row[j] + 1)
                .min(row[j - 1] + 1)
                .min(prev + usize::from(a[i - 1] != b[j - 1]));
            prev = cur;
        }
    }
    row[b.len()]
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

/// A word read off the screen: its box in the picture (pixels) and its text.
#[derive(Clone, Debug)]
pub struct Word {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub text: String,
    /// which line of the reader's answer it is in
    pub line: usize,
}

/// The words in a picture (BGRA rows). Windows' reader takes pictures up to MaxImageDimension
/// (2600 px) a side: a wider one (a 5120 px screen) is read in overlapping strips.
pub(crate) fn read_words(mut px: Vec<u8>, w: i32, h: i32) -> Option<Vec<Word>> {
    use windows::Media::Ocr::OcrEngine;
    unsafe {
        let _ = windows::Win32::System::WinRT::RoInitialize(
            windows::Win32::System::WinRT::RO_INIT_MULTITHREADED,
        );
    }
    // GDI leaves the alpha at 0: opaque, or the picture reads as empty
    for a in px.iter_mut().skip(3).step_by(4) {
        *a = 255;
    }
    let max = OcrEngine::MaxImageDimension().map_or(2600, |m| m as i32);
    if h > max {
        return None;
    }
    if w <= max {
        return read_part(&px, w, h, 0);
    }
    let over = 300;
    let step = max - over;
    let mut out = vec![];
    let mut x0 = 0;
    let mut part = 0;
    while x0 < w {
        let pw = max.min(w - x0);
        let mut strip = Vec::with_capacity((pw * h * 4) as usize);
        for row in 0..h {
            let s = ((row * w + x0) * 4) as usize;
            strip.extend_from_slice(&px[s..s + (pw * 4) as usize]);
        }
        // a word in the overlap belongs to the strip its middle is in
        let (own0, own1) = (
            if x0 == 0 { 0 } else { over / 2 },
            if x0 + pw >= w { pw } else { pw - over / 2 },
        );
        for mut word in read_part(&strip, pw, h, part * 100_000)? {
            let mid = word.x + word.w / 2.0;
            if mid >= f64::from(own0) && mid < f64::from(own1) {
                word.x += f64::from(x0);
                out.push(word);
            }
        }
        if x0 + pw >= w {
            break;
        }
        x0 += step;
        part += 1;
    }
    Some(out)
}

thread_local! {
    /// the reader, made once per thread (making one costs more than a read)
    static ENGINE: Option<windows::Media::Ocr::OcrEngine> = {
        use windows::core::HSTRING;
        use windows::Media::Ocr::OcrEngine;
        // the cards are in English when the game is: an English reader if Windows has one
        windows::Globalization::Language::CreateLanguage(&HSTRING::from("en-US"))
            .ok()
            .and_then(|l| OcrEngine::TryCreateFromLanguage(&l).ok())
            .or_else(|| OcrEngine::TryCreateFromUserProfileLanguages().ok())
    };
}

/// One picture no bigger than the reader takes; `line0` keeps line numbers apart between strips.
fn read_part(px: &[u8], w: i32, h: i32, line0: usize) -> Option<Vec<Word>> {
    use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
    use windows::Security::Cryptography::CryptographicBuffer;
    let engine = ENGINE.with(Clone::clone)?;
    let buf = CryptographicBuffer::CreateFromByteArray(px).ok()?;
    let bmp = SoftwareBitmap::CreateCopyFromBuffer(&buf, BitmapPixelFormat::Bgra8, w, h).ok()?;
    let res = engine.RecognizeAsync(&bmp).ok()?.get().ok()?;
    let mut out = vec![];
    for (line, l) in res.Lines().ok()?.into_iter().enumerate() {
        for word in l.Words().ok()? {
            let r = word.BoundingRect().ok()?;
            out.push(Word {
                x: f64::from(r.X),
                y: f64::from(r.Y),
                w: f64::from(r.Width),
                h: f64::from(r.Height),
                text: word.Text().ok()?.to_string(),
                line: line0 + line,
            });
        }
    }
    Some(out)
}
/// A title: words of one line close together (cards side by side can share a line – a gap wider
/// than the letters are high splits them). Its centre x, top y and letter height, in pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Title {
    pub cx: f64,
    pub top: f64,
    pub h: f64,
    /// its width, first letter to last
    pub w: f64,
    pub text: String,
}

pub fn titles(words: &[Word]) -> Vec<Title> {
    let mut ws: Vec<&Word> = words.iter().collect();
    ws.sort_by(|a, b| (a.line, a.x as i64).cmp(&(b.line, b.x as i64)));
    let mut out: Vec<Title> = vec![];
    let mut cur: Vec<&Word> = vec![];
    let flush = |cur: &mut Vec<&Word>, out: &mut Vec<Title>| {
        if cur.is_empty() {
            return;
        }
        let x0 = cur.iter().map(|w| w.x).fold(f64::MAX, f64::min);
        let x1 = cur.iter().map(|w| w.x + w.w).fold(f64::MIN, f64::max);
        out.push(Title {
            cx: (x0 + x1) / 2.0,
            top: cur.iter().map(|w| w.y).fold(f64::MAX, f64::min),
            h: cur.iter().map(|w| w.h).fold(0.0, f64::max),
            w: x1 - x0,
            text: cur
                .iter()
                .map(|w| w.text.as_str())
                .collect::<Vec<_>>()
                .join(" "),
        });
        cur.clear();
    };
    for w in ws {
        if let Some(last) = cur.last() {
            if last.line != w.line || w.x - (last.x + last.w) > 1.2 * last.h.max(w.h) {
                flush(&mut cur, &mut out);
            }
        }
        cur.push(w);
    }
    flush(&mut cur, &mut out);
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
    let Some(name) = riot::live_client("/liveclientdata/activeplayername").await else {
        return false;
    };
    let name = name.as_str().unwrap_or("").to_string();
    riot::live_client("/liveclientdata/playerlist")
        .await
        .and_then(|l| {
            l.as_array()?
                .iter()
                .find(|p| {
                    p["riotId"].as_str().or(p["summonerName"].as_str()) == Some(name.as_str())
                })
                .map(|p| p["isDead"] == true)
        })
        .unwrap_or(false)
}

async fn run() {
    let mut win: Option<WebviewWindow> = None;
    let mut tiers: Option<HashMap<String, String>> = None;
    let mut mayhem: Option<bool> = None;
    let mut shown: Option<String> = None;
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
        // the game out of sight (minimised, or covered on its screen): the letters with it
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
            relics::grab_rect(bx, by, bw, bh).and_then(|px| read_words(px, bw, bh))
        })
        .await
        .ok()
        .flatten()
        .unwrap_or_default();
        // each known title gets a badge just above it, sized by its letters
        let badges: Vec<Value> = titles(&words)
            .iter()
            .filter_map(|t| {
                let tier = match_tier(&t.text, names)?;
                let size = 1.7 * t.h;
                Some(json!({ "tier": tier, "x": t.cx / f64::from(bw),
                    "y": (t.top - 1.3 * t.h) / f64::from(bh), "size": size / f64::from(bh) }))
            })
            .collect();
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
        let _ = app().emit_to(LABEL, "augcards", json!({ "show": true, "badges": badges }));
        overlay::show_quietly(w, true);
        shown = Some(key);
    }
    if let Some(w) = app().get_webview_window(LABEL) {
        let _ = w.close();
    }
    RUNNING.store(false, SeqCst);
}

fn hide(win: &Option<WebviewWindow>) {
    if let Some(w) = win {
        let _ = app().emit_to(LABEL, "augcards", json!({ "show": false }));
        overlay::show_quietly(w, false);
    }
}

fn open() -> Option<WebviewWindow> {
    if let Some(w) = app().get_webview_window(LABEL) {
        return Some(w);
    }
    READY.store(false, SeqCst);
    let mut b = WebviewWindowBuilder::new(app(), LABEL, WebviewUrl::App("augcards.html".into()))
        .title("Rift Switch augment tiers")
        .additional_browser_args(&crate::tray::browser_args())
        .inner_size(200.0, 40.0)
        .position(-10000.0, -10000.0)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .visible(false)
        .on_page_load(|_, p| {
            if p.event() == tauri::webview::PageLoadEvent::Finished {
                READY.store(true, SeqCst);
            }
        });
    if test_mode() {
        b = b.data_directory(data().join("webview"));
    }
    let w = b
        .build()
        .map_err(|e| log_error("augcards", &e.to_string()))
        .ok()?;
    let _ = w.set_ignore_cursor_events(true);
    relics::hide_from_capture(&w);
    Some(w)
}

#[cfg(test)]
mod tests {
    use super::*;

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
            let px = crate::relics::grab_rect(v[0], v[1], v[2], v[3]).unwrap();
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
