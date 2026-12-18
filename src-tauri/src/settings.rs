//! Settings: defaults and the one place that decides what a value may be
//! (used for changes from the window and for imported files alike).

use crate::accounts::{truthy, Obj};
use serde_json::{json, Value};

pub const LANGS: [&str; 11] = [
    "en", "de", "zh", "hi", "es", "fr", "ar", "bn", "pt", "ru", "ur",
];

pub fn defaults() -> Obj {
    let mut d = json!({
        "autostart": false, "startMinimized": false, "askedStart": false, "updateCheck": true, "autoAccept": false, "matchNotify": false, "autoPlay": true, "confirmSwitch": true,
        "sort": "level", "lang": "en", "theme": "dark", "champPool": null, "lane": "top", "laneChosen": false, "tile": null,
        "streamer": false, "streamerHide": null, "streamerGame": false, "tabOverlay": true, "skillHint": true, "objTimers": true, "relicRec": false, "bench": true, "augCards": true, "spellPings": true, "loadRanks": true, "runesAuto": false, "spellsAuto": false, "statsAuto": true, "streamerMe": "off", "uiScale": "100", "layout": "tiles", "seenVersion": "", "uiTabs": null,
        "othersLimit": "5000", "tagsLong": false, "tagTier": "2", "autoLoad": true, "ovLayout": null, "showcase": null, "highlights": null
    })
    .as_object()
    .unwrap()
    .clone();
    // the benchmark strip's switches (its gear; the macro above is at its size limit)
    for (k, on) in [
        ("benchCs", true),
        ("benchGold", true),
        ("benchKda", true),
        ("benchLvl", false),
        ("benchKp", false),
        ("benchAlerts", true),
        ("benchTrinket", true),
        ("benchFancy", false),
        // the Baron and Elder banner (banner.rs)
        ("buffBanner", true),
        // the cannon waves on the minimap (waves.rs)
        ("cannons", true),
        ("cannonIcons", true),
        // the teammates' ultimates on their dials (ults.rs)
        ("ultTimers", true),
        // games and win rate on the items of the shop's item set (shopnums.rs)
        ("shopNums", true),
        // the game's sound in the stream to friends (stream.rs)
        ("streamSound", true),
    ] {
        d.insert(k.into(), json!(on));
    }
    // the build style picked per champion in Live › Builds: { "77": "ap" } (builds.rs)
    d.insert("buildStyle".into(), Value::Null);
    // the span of the official counts in Live › Builds: "90" days, "30" days or the newest "patch"
    d.insert("buildsSpan".into(), json!("90"));
    // the Tab overlay's, the Baron banner's and the alert's looks (LOOKS: the first of each list), the
    // Tab's coins
    let looks = crate::overlay::LOOKS.iter().chain(&crate::banner::LOOKS);
    for &(key, _, list) in looks.chain(&crate::alert::LOOKS) {
        d.insert(key.into(), json!(list[0]));
    }
    d.insert("tabCoin".into(), json!(true));
    // which time the cannon waves show, and how long in a game they do (waves.rs)
    d.insert("cannonTime".into(), json!(crate::waves::TIMES[0]));
    d.insert("cannonUntil".into(), json!(crate::waves::UNTIL[0]));
    d.insert("cannonMin".into(), json!(crate::waves::MINUTES.2));
    // the big Baron banner's gold since the kill and its greyed out fallen (banner.rs)
    d.insert("buffGold".into(), json!(false));
    d.insert("buffFallen".into(), json!(false));
    // the benchmarks' place, way and size in the game (timers.rs BenchLayout)
    d.insert("benchLayout".into(), Value::Null);
    // what the benchmarks stand next to: the lane opponent, the stored games' median or top quarter
    d.insert("benchVs".into(), json!(crate::bench::VS[0]));
    // the Baron and Elder banner's place (banner.rs spot_of)
    d.insert("buffAt".into(), Value::Null);
    // where the objective alert was dragged to (timers.rs)
    d.insert("alertAt".into(), Value::Null);
    // new item sets into the pool at sign-in (itemsets.rs) – missing here it was never kept: the
    // switch went off again by itself (user, 2026-12-11). On, like "statsAuto": a set can be deleted
    // or ignored at any time (user, 2026-12-12)
    d.insert("isCollect".into(), json!(true));
    d
}

/// The app's language for Windows' display languages ("de-DE", "zh-Hans-CN", …, most preferred
/// first): the first one the app has, else English.
pub fn lang_for(tags: &[String]) -> &'static str {
    tags.iter()
        .filter_map(|t| {
            let base = t
                .split(['-', '_'])
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            LANGS.iter().find(|l| **l == base).copied()
        })
        .next()
        .unwrap_or("en")
}

/// Windows' display languages of this user, most preferred first (empty if Windows doesn't say).
#[cfg(not(test))]
fn windows_langs() -> Vec<String> {
    use windows::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
    let (mut n, mut len) = (0u32, 0u32);
    // SAFETY: first call asks for the size, the second fills a buffer of that size
    unsafe {
        if GetUserPreferredUILanguages(
            MUI_LANGUAGE_NAME,
            &mut n,
            windows::core::PWSTR::null(),
            &mut len,
        )
        .is_err()
            || len == 0
        {
            return vec![];
        }
        let mut buf = vec![0u16; len as usize];
        if GetUserPreferredUILanguages(
            MUI_LANGUAGE_NAME,
            &mut n,
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_err()
        {
            return vec![];
        }
        String::from_utf16_lossy(&buf)
            .split('\0')
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect()
    }
}
#[cfg(test)]
fn windows_langs() -> Vec<String> {
    vec![]
}
/// The language on the very first start: Windows' own (see lang_for).
pub fn first_lang() -> &'static str {
    lang_for(&windows_langs())
}

fn switches(v: &Value) -> Value {
    match v.as_object() {
        Some(o) => Value::Object(
            o.iter()
                .filter(|(k, x)| {
                    (1..=20).contains(&k.len())
                        && k.chars().all(|c| c.is_ascii_alphanumeric())
                        && x.is_boolean()
                })
                .map(|(k, x)| (k.clone(), x.clone()))
                .collect(),
        ),
        None => Value::Null,
    }
}

fn as_num(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// The cards of "At a glance" (ui/summary.js SUM_CARDS) – anything else is dropped.
const OV_CARDS: [&str; 10] = [
    "figs", "form", "traits", "champs", "roles", "style", "rec", "mast", "games", "map",
];
/// The Overview's showcase (ui/showcase.js): { size: 1–3, items: [{ k, id, n, p }] } – at most 24
/// items of the four kinds, a name and a game-data picture path; anything else is dropped.
const SHOW_KINDS: [&str; 4] = ["icon", "skin", "ward", "emote"];
/// Highlights: which games' replays the League client downloads by itself (ui/highlights.js).
/// { on, rules: [{ id, on, name, all: [{ k, v }] }], done: [{ id, at, rule, champ }] } – a rule
/// counts when all its conditions hold; done: the last downloads (shown, and never twice).
const HL_KEYS: [(&str, f64, f64); 10] = [
    ("multi", 2.0, 5.0),
    ("score", 0.0, 10.0),
    ("mvp", 1.0, 1.0),
    ("win", 1.0, 1.0),
    ("ranked", 1.0, 1.0),
    ("k", 0.0, 99.0),
    ("d", 0.0, 99.0),
    ("a", 0.0, 99.0),
    ("kda", 0.0, 99.0),
    ("dmg", 0.0, 999_999.0),
];
fn hl_text(v: &Value, max: usize) -> String {
    v.as_str()
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .take(max)
        .collect::<String>()
        .trim()
        .to_string()
}
fn highlights(v: &Value) -> Value {
    let Some(o) = v.as_object() else {
        return Value::Null;
    };
    let mut rules: Vec<Value> = vec![];
    for (i, r) in o
        .get("rules")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(12)
        .enumerate()
    {
        let id = r["id"]
            .as_str()
            .filter(|s| (1..=20).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric()))
            .map_or_else(|| format!("r{i}"), String::from);
        if rules.iter().any(|x| x["id"] == id.as_str()) {
            continue;
        }
        let mut all: Vec<Value> = vec![];
        for c in r["all"].as_array().into_iter().flatten().take(8) {
            let Some(&(k, lo, hi)) = HL_KEYS.iter().find(|x| c["k"].as_str() == Some(x.0)) else {
                continue;
            };
            let Some(n) = c["v"].as_f64().filter(|n| n.is_finite()) else {
                continue;
            };
            if all.iter().any(|x| x["k"] == k) {
                continue;
            }
            all.push(json!({ "k": k, "v": (n.clamp(lo, hi) * 10.0).round() / 10.0 }));
        }
        rules.push(
            json!({ "id": id, "on": r["on"] == true, "name": hl_text(&r["name"], 40), "all": all }),
        );
    }
    let mut done: Vec<Value> = vec![];
    for d in o
        .get("done")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(id) = d["id"]
            .as_str()
            .filter(|s| (1..=20).contains(&s.len()) && s.chars().all(|c| c.is_ascii_digit()))
        else {
            continue;
        };
        if done.iter().any(|x| x["id"] == id) || done.len() >= 40 {
            continue;
        }
        done.push(
            json!({ "id": id, "at": d["at"].as_i64().unwrap_or(0), "rule": hl_text(&d["rule"], 40),
            "champ": d["champ"].as_i64().unwrap_or(0) }),
        );
    }
    json!({ "on": o.get("on") == Some(&json!(true)), "rules": rules, "done": done })
}
fn showcase(v: &Value) -> Value {
    let Some(o) = v.as_object() else {
        return Value::Null;
    };
    let size = o
        .get("size")
        .and_then(Value::as_u64)
        .filter(|n| (1..=3).contains(n))
        .unwrap_or(2);
    let mut items: Vec<Value> = vec![];
    for x in o
        .get("items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let (Some(k), Some(id)) = (
            x["k"].as_str().filter(|k| SHOW_KINDS.contains(k)),
            x["id"].as_i64(),
        ) else {
            continue;
        };
        if id < 0 || items.iter().any(|y| y["k"] == k && y["id"] == id) || items.len() >= 24 {
            continue;
        }
        let n: String = x["n"].as_str().unwrap_or("").chars().take(80).collect();
        let p = x["p"]
            .as_str()
            .filter(|p| p.starts_with("/lol-game-data/assets/") && p.len() <= 300)
            .unwrap_or("");
        items.push(json!({ "k": k, "id": id, "n": n, "p": p }));
    }
    json!({ "size": size, "items": items })
}
fn ov_layout(v: &Value) -> Value {
    let Some(o) = v.as_object() else {
        return Value::Null;
    };
    let cards = |k: &str| -> Vec<Value> {
        let mut out: Vec<Value> = vec![];
        for x in o.get(k).and_then(Value::as_array).into_iter().flatten() {
            if let Some(s) = x.as_str().filter(|s| OV_CARDS.contains(s)) {
                if !out.iter().any(|y| y == s) {
                    out.push(json!(s));
                }
            }
        }
        out
    };
    let size: serde_json::Map<String, Value> = o
        .get("size")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter(|(k, x)| {
            OV_CARDS.contains(&k.as_str()) && x.as_u64().is_some_and(|n| (1..=4).contains(&n))
        })
        .map(|(k, x)| (k.clone(), x.clone()))
        .collect();
    json!({ "order": cards("order"), "hidden": cards("hidden"), "size": size })
}

/// Some(value) for an allowed key (value cleaned), None for a key that isn't a setting.
pub fn clean_setting(key: &str, value: &Value) -> Option<Value> {
    let defs = defaults();
    let def = defs.get(key)?;
    let s = match value {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    };
    let pick = |list: &[&str], fallback: &str| {
        json!(if list.contains(&s.as_str()) {
            s.as_str()
        } else {
            fallback
        })
    };
    Some(match key {
        "tile" | "streamerHide" => switches(value),
        // the last chosen sub-tab per page ({ "dash": "mast" }) and similar small choices
        "buildStyle" => match value.as_object() {
            Some(o) => Value::Object(
                o.iter()
                    .filter(|(k, x)| {
                        (1..=6).contains(&k.len())
                            && k.chars().all(|c| c.is_ascii_digit())
                            && x.as_str()
                                .is_some_and(|s| crate::builds::STYLES.contains(&s))
                    })
                    .take(400)
                    .map(|(k, x)| (k.clone(), x.clone()))
                    .collect(),
            ),
            None => Value::Null,
        },
        "uiTabs" => match value.as_object() {
            Some(o) => Value::Object(
                o.iter()
                    .filter(|(k, x)| {
                        let ok = |s: &str| {
                            (1..=20).contains(&s.len())
                                && s.chars().all(|c| c.is_ascii_alphanumeric())
                        };
                        ok(k) && x.as_str().is_some_and(ok)
                    })
                    .take(20)
                    .map(|(k, x)| (k.clone(), x.clone()))
                    .collect(),
            ),
            None => Value::Null,
        },
        // Overview → At a glance: { order: [card …], hidden: [card …], size: { card: 1–4 } }
        "ovLayout" => ov_layout(value),
        "benchLayout" => {
            let l = crate::timers::bench_layout_of(value);
            let mut o = json!({ "horiz": l.horiz, "size": (l.size * 10.0).round() / 10.0 });
            if let Some((x, y)) = l.at {
                o["x"] = json!(x);
                o["y"] = json!(y);
            }
            o
        }
        "buffAt" | "alertAt" => {
            crate::banner::spot_of(value).map_or(Value::Null, |(x, y)| json!({ "x": x, "y": y }))
        }
        "showcase" => showcase(value),
        "highlights" => highlights(value),
        "champPool" => match value.as_array() {
            Some(a) => Value::Array(
                a.iter()
                    .filter_map(as_num)
                    .filter(|n| n.fract() == 0.0 && *n > 0.0 && *n < 3000.0)
                    .take(40)
                    .map(|n| json!(n as i64))
                    .collect(),
            ),
            None => Value::Null,
        },
        "uiScale" => pick(&["80", "90", "100", "110", "125", "150"], "100"),
        "theme" => pick(&["system", "light", "dark"], "dark"),
        "buildsSpan" => pick(&crate::builds::SPANS, "90"),
        "benchVs" => pick(&crate::bench::VS, crate::bench::VS[0]),
        k if crate::overlay::look_list(k).is_some() => {
            let list = crate::overlay::look_list(k).unwrap_or(&[""]);
            pick(list, list[0])
        }
        // what the others see of you in League (backup.rs streamer_me)
        "cannonTime" => pick(&crate::waves::TIMES, crate::waves::TIMES[0]),
        "cannonUntil" => pick(&crate::waves::UNTIL, crate::waves::UNTIL[0]),
        "cannonMin" => {
            let (least, most, first) = crate::waves::MINUTES;
            json!(as_num(value).map_or(first, |n| (n.round() as i64).clamp(least, most)))
        }
        "streamerMe" => pick(&["off", "name", "all"], "off"),
        "layout" => pick(&["tiles", "compact", "list"], "tiles"),
        // MB for other players' games (5 GB unless chosen; there is no "unlimited" any more – an
        // old "0" becomes 5 GB)
        "othersLimit" => pick(&["500", "1000", "2000", "5000"], "5000"),
        // Live: the traits up to this tier on the cards (1 key, 2 more, 3 all)
        "tagTier" => pick(&["1", "2", "3"], "2"),
        "seenVersion" => json!(s
            .chars()
            .filter(|c| c.is_ascii_digit() || *c == '.')
            .take(16)
            .collect::<String>()),
        "sort" => pick(
            &["level", "rank", "flex", "played", "name", "custom"],
            "level",
        ),
        "lane" => pick(&["top", "jungle", "mid", "adc", "support"], "top"),
        "lang" => json!(if value.is_string() && LANGS.contains(&s.as_str()) {
            s.as_str()
        } else {
            "en"
        }),
        _ if def.is_boolean() => json!(truthy(Some(value))),
        _ => return None,
    })
}

/// What "Reset everything to default" leaves as it is: the language, what was already shown or asked,
/// and what isn't a setting but made or picked elsewhere in the app (the champion pool, the Overview's
/// cards and showcase, the accounts' order …).
const NOT_RESET: [&str; 12] = [
    "lang",
    "askedStart",
    "seenVersion",
    "champPool",
    "lane",
    "laneChosen",
    "uiTabs",
    "buildStyle",
    "showcase",
    "ovLayout",
    "sort",
    "layout",
];
/// The settings that aren't at their default, each with the default. The highlights are switched off,
/// their rules (the user's own) stay.
pub fn to_reset(cur: &Obj) -> Vec<(String, Value)> {
    defaults()
        .into_iter()
        .filter(|(k, _)| !NOT_RESET.contains(&k.as_str()))
        .map(|(k, v)| match cur.get(&k) {
            Some(h) if k == "highlights" && h.is_object() => {
                let mut h = h.clone();
                h["on"] = json!(false);
                (k, h)
            }
            _ => (k, v),
        })
        .filter(|(k, v)| cur.get(k) != Some(v))
        .collect()
}

/// "tabGold" (until 1.4.7 one pick for all the gold on the Tab overlay) becomes the pick of each of the
/// three places, where none is there yet. The teams' difference went with the teams' gold until 1.4.8:
/// it keeps that pick.
pub fn split_tab_gold(o: &mut Obj) {
    if let Some(v) = o.remove("tabGold") {
        for k in ["tabGoldTeam", "tabGoldRow", "tabGoldSide"] {
            o.entry(k).or_insert_with(|| v.clone());
        }
    }
    if let Some(v) = o.get("tabGoldTeam").cloned() {
        o.entry("tabGoldDiff").or_insert(v);
    }
}

/// Imported settings onto the current ones; machine-specific ones (start with Windows) stay.
pub fn merge_settings(target: &mut Obj, incoming: &Value) {
    let Some(inc) = incoming.as_object() else {
        return;
    };
    let mut inc = inc.clone();
    split_tab_gold(&mut inc);
    for (k, v) in &inc {
        if k == "autostart" || (k == "lang" && !v.as_str().is_some_and(|l| LANGS.contains(&l))) {
            continue;
        }
        if let Some(x) = clean_setting(k, v) {
            target.insert(k.clone(), x);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn highlights_are_cleaned() {
        let v = clean_setting(
            "highlights",
            &json!({ "on": true, "rules": [
                { "id": "penta", "on": true, "name": " Pentakill
 ", "all": [{ "k": "multi", "v": 9 }, { "k": "multi", "v": 2 }, { "k": "evil", "v": 1 }] },
                { "id": "../x", "on": "yes", "name": 5, "all": [{ "k": "score", "v": 9.04 }, { "k": "k", "v": "x" }] },
                { "id": "penta", "all": [] }
            ], "done": [{ "id": "7012345678", "at": 5, "rule": "Pentakill", "champ": 222 }, { "id": "x1" }, { "id": "7012345678" }] }),
        )
        .unwrap();
        assert_eq!(v["on"], true);
        let r = v["rules"].as_array().unwrap();
        assert_eq!(r.len(), 2, "the second \"penta\" is dropped");
        assert_eq!(r[0]["name"], "Pentakill");
        assert_eq!(r[0]["all"], json!([{ "k": "multi", "v": 5.0 }]));
        assert_eq!(r[1]["id"], "r1");
        assert_eq!(r[1]["on"], false);
        assert_eq!(r[1]["all"], json!([{ "k": "score", "v": 9.0 }]));
        assert_eq!(v["done"].as_array().unwrap().len(), 1);
        assert_eq!(clean_setting("highlights", &json!("x")), Some(Value::Null));
    }

    #[test]
    fn everything_back_to_default() {
        let mut cur = defaults();
        assert!(to_reset(&cur).is_empty());
        let rules =
            json!([{ "id": "r1", "on": true, "name": "x", "all": [{ "k": "k", "v": 9.0 }] }]);
        for (k, v) in [
            ("autostart", json!(true)),
            ("uiScale", json!("125")),
            ("buffFree", json!("none")),
            ("buffAt", json!({ "x": 0.5, "y": 0.5 })),
            ("alertAt", json!({ "x": 0.5, "y": 0.5 })),
            (
                "highlights",
                json!({ "on": true, "rules": rules, "done": [] }),
            ),
            // these stay
            ("lang", json!("de")),
            ("champPool", json!([103])),
            ("sort", json!("custom")),
            ("seenVersion", json!("1.4.7")),
            ("split", json!({ "n": 3 })),
        ] {
            cur.insert(k.into(), v);
        }
        for (k, v) in to_reset(&cur) {
            cur.insert(k, v);
        }
        let d = defaults();
        for k in ["autostart", "uiScale", "buffFree", "buffAt", "alertAt"] {
            assert_eq!(cur[k], d[k], "{k}");
        }
        assert_eq!(
            cur["highlights"],
            json!({ "on": false, "rules": rules, "done": [] })
        );
        assert_eq!(cur["lang"], "de");
        assert_eq!(cur["champPool"], json!([103]));
        assert_eq!(cur["sort"], "custom");
        assert_eq!(cur["seenVersion"], "1.4.7");
        assert_eq!(cur["split"]["n"], 3);
        assert!(to_reset(&cur).is_empty());
    }

    #[test]
    fn at_a_glance_layout_keeps_known_cards_only() {
        let v = clean_setting(
            "ovLayout",
            &json!({ "order": ["form", "x", "figs", "form", 3], "hidden": ["map", "<b>"], "size": { "form": 2, "figs": 9, "evil": 1 }, "more": 1 }),
        )
        .unwrap();
        assert_eq!(
            v,
            json!({ "order": ["form", "figs"], "hidden": ["map"], "size": { "form": 2 } })
        );
        assert_eq!(clean_setting("ovLayout", &json!(null)), Some(Value::Null));
        assert_eq!(clean_setting("autoLoad", &json!(0)), Some(json!(false)));
        // the showcase: known kinds, each item once, picture paths of the game data only
        let v = clean_setting(
            "showcase",
            &json!({ "size": 7, "items": [{ "k": "skin", "id": 103001, "n": "Ahri", "p": "/lol-game-data/assets/a.jpg" },
                { "k": "skin", "id": 103001 }, { "k": "x", "id": 1 }, { "k": "ward", "id": 3, "p": "https://evil" }, { "k": "icon", "id": 29 }] }),
        )
        .unwrap();
        assert_eq!(
            v,
            json!({ "size": 2, "items": [{ "k": "skin", "id": 103001, "n": "Ahri", "p": "/lol-game-data/assets/a.jpg" },
                { "k": "ward", "id": 3, "n": "", "p": "" }, { "k": "icon", "id": 29, "n": "", "p": "" }] })
        );
        assert_eq!(clean_setting("showcase", &json!(null)), Some(Value::Null));
        // gone: appear offline (Riot's policies)
        assert_eq!(clean_setting("appearOffline", &json!(true)), None);
    }
    #[test]
    fn validated() {
        assert_eq!(clean_setting("autoPlay", &json!("yes")), Some(json!(true)));
        assert_eq!(clean_setting("uiScale", &json!("999")), Some(json!("100")));
        assert_eq!(clean_setting("lang", &json!("xx")), Some(json!("en")));
        let l = |v: &[&str]| lang_for(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(l(&["de-DE", "en-US"]), "de");
        assert_eq!(l(&["nl-NL", "pt-BR"]), "pt");
        assert_eq!(l(&["zh-Hans-CN"]), "zh");
        assert_eq!(l(&["nl-NL"]), "en");
        assert_eq!(l(&[]), "en");
        assert_eq!(clean_setting("theme", &json!("pink")), Some(json!("dark")));
        // the Tab overlay's looks: one of the list, else the default
        assert_eq!(
            clean_setting("tabDiff", &json!("medal")),
            Some(json!("medal"))
        );
        assert_eq!(clean_setting("tabRow", &json!("x")), Some(json!("pill")));
        assert_eq!(clean_setting("tabColors", &json!("bo")), Some(json!("bo")));
        assert_eq!(clean_setting("tabSize", &json!("300")), Some(json!("100")));
        assert_eq!(clean_setting("tabCoin", &json!(false)), Some(json!(false)));
        // … and the Baron banner's
        assert_eq!(
            clean_setting("buffTab", &json!("small")),
            Some(json!("small"))
        );
        assert_eq!(clean_setting("buffForm", &json!(1)), Some(json!("ringin")));
        assert_eq!(
            clean_setting("buildsSpan", &json!("patch")),
            Some(json!("patch"))
        );
        assert_eq!(
            clean_setting("buildsSpan", &json!("365")),
            Some(json!("90"))
        );
        assert_eq!(
            clean_setting(
                "buildStyle",
                &json!({ "77": "ap", "x": "ap", "5": "magic" })
            ),
            Some(json!({ "77": "ap" }))
        );
        assert_eq!(clean_setting("lockHash", &json!("x")), None);
        assert_eq!(clean_setting("__proto__", &json!({})), None);
        assert_eq!(
            clean_setting("champPool", &json!([1, "2", -1, 5000, 1.5])),
            Some(json!([1, 2]))
        );
        assert_eq!(
            clean_setting(
                "tile",
                &json!({ "icon": false, "bad key": true, "x": "str" })
            ),
            Some(json!({ "icon": false }))
        );
        assert_eq!(
            clean_setting(
                "uiTabs",
                &json!({ "dash": "mast", "bad key": "x", "live": "a b", "n": 1 })
            ),
            Some(json!({ "dash": "mast" }))
        );
        let mut t = json!({ "autostart": true, "lang": "de" })
            .as_object()
            .unwrap()
            .clone();
        merge_settings(
            &mut t,
            &json!({ "autostart": false, "lang": "xx", "autoAccept": 1, "tabGold": "level", "tabGoldSide": "items" }),
        );
        // the old single pick of the Tab overlay's gold: for each place without one of its own
        assert_eq!(
            [&t["tabGoldTeam"], &t["tabGoldRow"], &t["tabGoldSide"]],
            ["level", "level", "items"]
        );
        // the teams' difference keeps the teams' pick it went with until 1.4.8
        assert_eq!(t["tabGoldDiff"], "level");
        assert!(!t.contains_key("tabGold"));
        assert_eq!(t["autostart"], true);
        assert_eq!(t["lang"], "de");
        assert_eq!(t["autoAccept"], true);
    }
}
