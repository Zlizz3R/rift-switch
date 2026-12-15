//! Which dragon the objective alert announces (timers.rs shows it, alert.html draws it; user 2026-12-12:
//! "pictures for the Cloud, the Mountain, the Hextech …, in as cool a design as the banners").
//!
//! The game tells programs which one comes only from the third on (the map has changed to it then:
//! "mapTerrain"; the fallen ones' kinds are in its events). For the first two the player's own Tab
//! strip says it: the icon under the dragon's time, read by its colour when Tab is held – the game's
//! icons differ enough in it (checked on screenshots and on the same icons in recorded minimaps,
//! 2026-12-12). Not known: simply "Dragon".
use super::*;

/// The next dragon's icon in the Tab strip (interface units from the screen's top middle): left, top,
/// width, height. Measured on two screenshots (1920×1200, 5120×1440): its middle 0.031 right, 0.033
/// down, 0.015 wide.
const ICON: (f64, f64, f64, f64) = (0.018, 0.0235, 0.027, 0.02);

/// Each icon's colour as shares of red, green and blue (the bright part of the game's own icons).
const ICONS: [(&str, [f64; 3]); 7] = [
    ("chemtech", [0.352, 0.476, 0.173]),
    ("cloud", [0.261, 0.342, 0.396]),
    ("hextech", [0.205, 0.366, 0.429]),
    ("infernal", [0.590, 0.291, 0.119]),
    ("mountain", [0.409, 0.326, 0.265]),
    ("ocean", [0.260, 0.382, 0.358]),
    ("elder", [0.322, 0.298, 0.380]),
];

/// How the alert looks and where it stands: (the setting, its name in alert.js, the choices – the first
/// is the default). slim: a small dark pill with the monster's round portrait (user 2026-12-13); the others
/// are the Baron and Elder banner's four shapes, with round ends, "compact" the default (user 2026-12-14).
/// "tr" is its own place beside the benchmarks, the others are the banner's (banner.rs `place`).
pub const LOOKS: [overlay::Look; 3] = [
    (
        "alertLook",
        "form",
        &["compact", "slim", "wide", "mirror", "frame"],
    ),
    ("alertSize", "size", &["100", "70", "85", "115", "130"]),
    (
        "alertPos",
        "pos",
        &[
            "tr", "tl", "tc", "ml", "mr", "bl", "br", "hl", "hp", "hc", "hr",
        ],
    ),
];

/// What it says: "Baron spawning", in the app's language (ui/i18n.js `alert.…`, the dragons' own names
/// as the players say them everywhere).
pub fn says(kind: &str, lang: &str) -> String {
    let name = menu::tr(lang, &format!("alert.{kind}"), &[]);
    let key = if kind == "grubs" {
        "alert.sayMany"
    } else {
        "alert.say"
    };
    menu::tr(lang, key, &[("name", &name)])
}

/// The picks of one moment: the page's part ({form, side}), the size, the place.
pub fn look() -> (Value, f64, &'static str) {
    with(|c| {
        let p = |key: &str| overlay::picked(&c.st.settings, key);
        let pos = p("alertPos");
        // (a pill narrower than the window stands on the side its place is at)
        let side = match pos {
            "hl" | "hp" => "r",
            "hr" => "l",
            _ => &pos[1..],
        };
        let size = p("alertSize").parse::<f64>().unwrap_or(100.0) / 100.0;
        (json!({ "form": p("alertLook"), "side": side }), size, pos)
    })
}

/// The picture for it (art.rs): an unknown dragon has the general one's, which is the Infernal's.
pub fn picture(kind: &str) -> &str {
    if kind == "dragon" {
        "infernal"
    } else {
        kind
    }
}

/// A dragon by the game's words for it: the events' "Fire", the map's "Infernal", …
fn kind_of(word: &str) -> Option<&'static str> {
    Some(match word.to_ascii_lowercase().as_str() {
        "fire" | "infernal" => "infernal",
        "earth" | "mountain" => "mountain",
        "water" | "ocean" => "ocean",
        "air" | "cloud" => "cloud",
        "hextech" => "hextech",
        "chemtech" => "chemtech",
        _ => return None,
    })
}

fn fallen(events: &[Value]) -> impl Iterator<Item = &Value> {
    events
        .iter()
        .filter(|e| e["EventName"] == "DragonKill" && e["DragonType"] != "Elder")
}

/// How many dragons have fallen (without the Elder).
pub fn drakes_down(events: &[Value]) -> usize {
    fallen(events).count()
}

/// Which dragon comes next, as far as it can be known: the map's element, from the third on the last
/// one's kind, before that the icon seen in the Tab strip (`seen`: how many had fallen then, which).
pub fn next_drake(
    events: &[Value],
    terrain: &str,
    seen: Option<(usize, &'static str)>,
) -> Option<&'static str> {
    let n = drakes_down(events);
    if n >= 2 {
        if let Some(k) = kind_of(terrain) {
            return Some(k);
        }
    }
    if n >= 3 {
        return fallen(events)
            .last()
            .and_then(|e| kind_of(e["DragonType"].as_str().unwrap_or("")));
    }
    seen.filter(|s| s.0 == n && s.1 != "elder").map(|s| s.1)
}

/// Where that icon is (x, y, width, height), for the game's client area.
fn icon_box((left, top, w, h): (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
    let u = overlay::board_unit(w, h);
    let at = |v: f64| (v * u).round() as i32;
    (
        left + w / 2 + at(ICON.0),
        top + at(ICON.1),
        at(ICON.2),
        at(ICON.3),
    )
}

/// The dragon's icon in the Tab strip that is open now.
pub fn drake_icon(game: (i32, i32, i32, i32)) -> Option<&'static str> {
    let (x, y, w, h) = icon_box(game);
    drake_of(&crate::screen::grab_rect(x, y, w, h)?)
}

/// The icon in a picture (BGRA) on the strip's dark ground, by the colour of what stands out: the
/// nearest of the game's, if it is near and no other one is about as near.
pub fn drake_of(px: &[u8]) -> Option<&'static str> {
    let bright = |p: &[u8; 4]| p[0].max(p[1]).max(p[2]);
    let mut all: Vec<u8> = px.as_chunks::<4>().0.iter().map(bright).collect();
    if all.len() < 50 {
        return None;
    }
    all.sort_unstable();
    let top = all[all.len() - 1 - all.len() / 50];
    let from = (f64::from(top) * 0.6).max(70.0);
    let (mut sum, mut n) = ([0.0f64; 3], 0usize);
    for p in px.as_chunks::<4>().0 {
        if f64::from(bright(p)) > from {
            for (s, v) in sum.iter_mut().zip([p[2], p[1], p[0]]) {
                *s += f64::from(v);
            }
            n += 1;
        }
    }
    // an icon is there: neither next to nothing nor half the picture
    let lit = n as f64 / all.len() as f64;
    if !(0.04..0.5).contains(&lit) {
        return None;
    }
    let whole: f64 = sum.iter().sum();
    let mut near: Vec<(f64, &str)> = ICONS
        .iter()
        .map(|(k, c)| {
            let d: f64 = c
                .iter()
                .zip(sum)
                .map(|(c, s)| (c - s / whole).powi(2))
                .sum();
            (d.sqrt(), *k)
        })
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    (near[0].0 < 0.03 && near[1].0 > near[0].0 * 2.0).then_some(near[0].1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_says_what_comes() {
        assert_eq!(says("baron", "en"), "Baron spawning");
        assert_eq!(says("grubs", "de"), "Grubs spawnen");
        // every monster in every language: no key left standing
        for l in [
            "ar", "bn", "de", "en", "es", "fr", "hi", "pt", "ru", "ur", "zh",
        ] {
            for k in crate::art::all().iter().chain(&["dragon"]) {
                let s = says(k, l);
                assert!(!s.contains("alert.") && !s.contains('{'), "{l} {k}: {s}");
            }
        }
    }

    fn kill(kind: &str) -> Value {
        json!({ "EventName": "DragonKill", "EventTime": 400.0, "DragonType": kind })
    }

    #[test]
    fn the_next_dragon_as_far_as_it_is_known() {
        // nothing known at first; the Tab strip tells
        assert_eq!(next_drake(&[], "Default", None), None);
        assert_eq!(next_drake(&[], "", Some((0, "cloud"))), Some("cloud"));
        // that was the first one: after it fell nothing is known of the second
        let one = [kill("Air")];
        assert_eq!(next_drake(&one, "Default", Some((0, "cloud"))), None);
        assert_eq!(
            next_drake(&one, "Default", Some((1, "ocean"))),
            Some("ocean")
        );
        // two down: the map changes, every later one is of its element
        let two = [kill("Air"), kill("Water")];
        assert_eq!(next_drake(&two, "Hextech", None), Some("hextech"));
        assert_eq!(next_drake(&two, "Default", None), None);
        let four = [
            kill("Air"),
            kill("Water"),
            kill("Chemtech"),
            kill("Elder"),
            kill("Chemtech"),
        ];
        assert_eq!(drakes_down(&four), 4);
        assert_eq!(next_drake(&four, "", None), Some("chemtech"));
        // every kind has its picture
        for (k, _) in ICONS {
            assert!(crate::art::all().contains(&picture(k)), "{k}");
        }
        assert_eq!(picture("dragon"), "infernal");
    }

    /// The icon off a screenshot of the whole game (BGRA rows): RS_DRAKE_PIC=file,w,h
    #[test]
    #[ignore]
    fn drake_from_a_picture() {
        let v = std::env::var("RS_DRAKE_PIC").unwrap();
        let p: Vec<&str> = v.split(',').collect();
        let (w, h): (i32, i32) = (p[1].parse().unwrap(), p[2].parse().unwrap());
        let px = std::fs::read(p[0]).unwrap();
        let (x, y, bw, bh) = icon_box((0, 0, w, h));
        let cut: Vec<u8> = (y..y + bh)
            .flat_map(|r| {
                let at = ((r * w + x) * 4) as usize;
                px[at..at + (bw * 4) as usize].to_vec()
            })
            .collect();
        println!("{:?} in {:?}", drake_of(&cut), (x, y, bw, bh));
    }

    /// An icon's colour on the strip's dark ground, as big a share of the picture as there.
    fn icon([r, g, b]: [u8; 3]) -> Vec<u8> {
        (0..24 * 22)
            .flat_map(|i| {
                if i % 6 == 0 {
                    [b, g, r, 255]
                } else {
                    [28, 14, 10, 255]
                }
            })
            .collect()
    }

    #[test]
    fn the_icons_are_told_apart_by_their_colour() {
        // the mean colours of the game's own icons, and what real pictures gave: the Tab strip of a
        // 1920×1200 screenshot (mountain), recorded minimaps (chemtech, hextech, mountain)
        for (c, kind) in [
            ([142, 192, 70], "chemtech"),
            ([156, 205, 237], "cloud"),
            ([85, 153, 178], "hextech"),
            ([214, 105, 43], "infernal"),
            ([158, 126, 102], "mountain"),
            ([137, 200, 188], "ocean"),
            ([169, 157, 199], "elder"),
            ([150, 125, 104], "mountain"),
            ([142, 192, 71], "chemtech"),
            ([79, 142, 165], "hextech"),
            ([154, 124, 100], "mountain"),
        ] {
            assert_eq!(drake_of(&icon(c)), Some(kind), "{c:?}");
        }
        // digits (white), a red buff's icon, the dark strip alone: none
        for c in [[220, 220, 215], [220, 60, 70], [28, 20, 16]] {
            assert_eq!(drake_of(&icon(c)), None, "{c:?}");
        }
    }
}
