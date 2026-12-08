//! Augment tiers on the cards (setting "augCards"): in ARAM: Mayhem, while the augment choice is up,
//! a badge with the tier (S–D, augtiers.rs) sits on the top edge of each card. The game tells no one
//! which augments it offers, so the cards' titles are read off the screen with Windows' own text
//! recognition (Windows.Media.Ocr) – only while a choice can be up (the first two minutes, or while
//! the player is dead) and the game is in front, once a second. Nothing is sent to the game.
//!
//! Where the cards are: measured on a screenshot (5120×1440, GlobalScale 0.5): four cards, their
//! centres 0.510 and 0.170 heights left and right of the middle, their top edge 0.179 heights from
//! the top, the titles 0.410 down.
use super::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

static RUNNING: AtomicBool = AtomicBool::new(false);
static READY: AtomicBool = AtomicBool::new(false);
const LABEL: &str = "augcards";
/// The cards' centres from the middle, in heights (`overlay::board_unit`).
const CARD_DX: [f64; 4] = [-0.510, -0.170, 0.168, 0.508];
/// Half the band the four cards span, the titles' band and the cards' top edge (heights).
const HALF: f64 = 0.68;
const TITLE: (f64, f64) = (0.392, 0.427);
const TOP: f64 = 0.179;
/// The badges' window: this high (heights), centred on the top edge.
const BADGE_BAND: f64 = 0.06;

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

fn edits(a: &str, b: &str) -> usize {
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

/// The words in a picture (BGRA rows) and where they stand (their centre, 0..1 of the width).
fn read_words(mut px: Vec<u8>, w: i32, h: i32) -> Option<Vec<(f64, String)>> {
    use windows::core::HSTRING;
    use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Security::Cryptography::CryptographicBuffer;
    unsafe {
        let _ = windows::Win32::System::WinRT::RoInitialize(
            windows::Win32::System::WinRT::RO_INIT_MULTITHREADED,
        );
    }
    // GDI leaves the alpha at 0: opaque, or the picture reads as empty
    for a in px.iter_mut().skip(3).step_by(4) {
        *a = 255;
    }
    // the cards are in English when the game is: an English reader if Windows has one
    let engine = windows::Globalization::Language::CreateLanguage(&HSTRING::from("en-US"))
        .ok()
        .and_then(|l| OcrEngine::TryCreateFromLanguage(&l).ok())
        .or_else(|| OcrEngine::TryCreateFromUserProfileLanguages().ok())?;
    let buf = CryptographicBuffer::CreateFromByteArray(&px).ok()?;
    let bmp = SoftwareBitmap::CreateCopyFromBuffer(&buf, BitmapPixelFormat::Bgra8, w, h).ok()?;
    let res = engine.RecognizeAsync(&bmp).ok()?.get().ok()?;
    let mut out = vec![];
    for line in res.Lines().ok()? {
        for word in line.Words().ok()? {
            let r = word.BoundingRect().ok()?;
            out.push((f64::from(r.X + r.Width / 2.0) / f64::from(w), word.Text().ok()?.to_string()));
        }
    }
    Some(out)
}

/// The words grouped by card (a quarter of the band each).
pub fn by_card(words: &[(f64, String)]) -> [String; 4] {
    let mut cards: [String; 4] = Default::default();
    for (x, t) in words {
        let i = ((x * 4.0).floor() as usize).min(3);
        if !cards[i].is_empty() {
            cards[i].push(' ');
        }
        cards[i].push_str(t);
    }
    cards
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
                .find(|p| p["riotId"].as_str().or(p["summonerName"].as_str()) == Some(name.as_str()))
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
    while game_on() && wanted() {
        sleep(1000).await;
        if mayhem == Some(false) {
            sleep(4000).await;
            continue;
        }
        if !overlay::front_is_game() {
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
        // a choice is up at the start and while dead; else nothing is read
        let may = now < 150.0 || me_dead().await;
        let Some(rect) = overlay::game_rect().filter(|_| may) else {
            if shown.take().is_some() {
                hide(&win);
            }
            continue;
        };
        if tiers.is_none() {
            if let Some(all) = riot::live_client("/liveclientdata/allgamedata").await {
                if let Some((champ, _, _)) = bench::champ_and_pos(&all).await {
                    let t = augtiers::of(data(), champ).await;
                    let known = crate::live::game_assets(data()).await["augments"].clone();
                    tiers = Some(name_tiers(&t["tiers"], &known));
                }
            }
        }
        let Some(names) = tiers.as_ref() else {
            continue;
        };
        let (left, top, w, h) = rect;
        let u = overlay::board_unit(w, h);
        let cx = f64::from(left) + f64::from(w) / 2.0;
        let (bx, by) = ((cx - HALF * u).round() as i32, (f64::from(top) + TITLE.0 * u).round() as i32);
        let (bw, bh) = ((2.0 * HALF * u).round() as i32, ((TITLE.1 - TITLE.0) * u).round() as i32);
        let words = tauri::async_runtime::spawn_blocking(move || {
            relics::grab_rect(bx, by, bw, bh).and_then(|px| read_words(px, bw, bh))
        })
        .await
        .ok()
        .flatten()
        .unwrap_or_default();
        let cards = by_card(&words);
        let found: Vec<Option<&str>> = cards.iter().map(|c| match_tier(c, names)).collect();
        // two cards known at least: the choice is up (one could be any text on screen)
        if found.iter().flatten().count() < 2 {
            misses += 1;
            if misses >= 2 && shown.take().is_some() {
                hide(&win);
            }
            continue;
        }
        misses = 0;
        let key = format!("{found:?}");
        if shown.as_deref() == Some(key.as_str()) {
            continue;
        }
        if win.is_none() {
            win = open();
        }
        let Some(w) = win.as_ref().filter(|_| READY.load(SeqCst)) else {
            continue;
        };
        let wy = f64::from(top) + (TOP - BADGE_BAND / 2.0) * u;
        let _ = w.set_position(tauri::PhysicalPosition::new(bx, wy.round() as i32));
        let _ = w.set_size(tauri::PhysicalSize::new(bw as u32, (BADGE_BAND * u).round() as u32));
        let at: Vec<f64> = CARD_DX.iter().map(|dx| (dx + HALF) / (2.0 * HALF)).collect();
        let _ = app().emit_to(LABEL, "augcards", json!({ "show": true, "at": at, "tiers": found }));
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

    /// Windows' text recognition on a strip of titles (raw BGRA, 1958×50):
    /// RS_OCR_FILE=<file> cargo test ocr_strip -- --ignored --nocapture
    #[test]
    #[ignore]
    fn ocr_strip() {
        let Some(f) = std::env::var_os("RS_OCR_FILE") else { return };
        let px = std::fs::read(f).unwrap();
        let words = read_words(px, 1958, 50).expect("no text recognition");
        let cards = by_card(&words);
        println!("{cards:?}");
        assert_eq!(norm(&cards[3]), "heavyhitter");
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
        // words by where they stand: a quarter of the band per card
        let words = vec![
            (0.10, "Trusty".to_string()),
            (0.15, "Weapon".to_string()),
            (0.37, "Mind".to_string()),
            (0.38, "to".to_string()),
            (0.40, "Matter".to_string()),
            (0.88, "Heavy".to_string()),
            (0.90, "Hitter".to_string()),
        ];
        let c = by_card(&words);
        assert_eq!(c[0], "Trusty Weapon");
        assert_eq!(c[1], "Mind to Matter");
        assert_eq!(c[2], "");
        assert_eq!(c[3], "Heavy Hitter");
    }
}
