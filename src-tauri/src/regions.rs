//! League's servers under every name they go by: the region the League client names ("EUNE",
//! "LA1", "OC1" – the key Rift Switch stores), the platform id the Riot Client names ("EUN1",
//! "LA1", "OC1") and the web short name the stats sites use ("eune", "lan", "oce").
//!
//! The table below knows every server of 2026. A server that comes later is still found: League's
//! own `system.yaml` lists every region of its install with all three names (`region_data`), and
//! that list is read once and goes first – nobody needs an account on each server to keep this
//! right.

use serde_json::{json, Value};
use std::sync::OnceLock;

#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    /// what the League client calls it (`/riotclient/region-locale`), stored on every account
    pub key: String,
    /// the Riot Client's platform id (EUW1, EUN1 …); u.gg uses it in lower case
    pub platform: String,
    /// the short name of op.gg, Porofessor, League of Graphs, Mobalytics (euw, eune, lan …)
    pub web: String,
}

const KNOWN: [(&str, &str, &str); 18] = [
    ("BR", "BR1", "br"),
    ("EUNE", "EUN1", "eune"),
    ("EUW", "EUW1", "euw"),
    ("JP", "JP1", "jp"),
    ("KR", "KR", "kr"),
    ("LA1", "LA1", "lan"),
    ("LA2", "LA2", "las"),
    ("ME1", "ME1", "me"),
    ("NA", "NA1", "na"),
    ("OC1", "OC1", "oce"),
    ("RU", "RU", "ru"),
    ("TR", "TR1", "tr"),
    ("SG2", "SG2", "sg"),
    ("PH2", "PH2", "ph"),
    ("TH2", "TH2", "th"),
    ("TW2", "TW2", "tw"),
    ("VN2", "VN2", "vn"),
    ("PBE", "PBE1", "pbe"),
];

/// `region_data` of a League `system.yaml`: every region with its platform id and web name.
/// A plain line reader (two-space keys under `region_data:`) – no YAML library for 20 lines.
pub fn parse_system_yaml(text: &str) -> Vec<Region> {
    let mut out: Vec<Region> = vec![];
    let mut inside = false;
    let mut cur: Option<Region> = None;
    let push = |r: Option<Region>, out: &mut Vec<Region>| {
        if let Some(r) =
            r.filter(|r| !r.platform.is_empty() && !r.web.is_empty() && r.key != "TEST")
        {
            out.push(r);
        }
    };
    for line in text.lines() {
        let indent = line.len() - line.trim_start().len();
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if indent == 0 {
            if inside {
                push(cur.take(), &mut out);
            }
            inside = t == "region_data:";
            continue;
        }
        if !inside {
            continue;
        }
        if indent == 2 && t.ends_with(':') {
            push(cur.take(), &mut out);
            let key = t
                .trim_end_matches(':')
                .trim_matches(['"', '\''])
                .to_uppercase();
            cur = Some(Region {
                key,
                platform: String::new(),
                web: String::new(),
            });
            continue;
        }
        let Some(r) = cur.as_mut() else { continue };
        let val = |k: &str| {
            t.strip_prefix(k)
                .and_then(|v| v.strip_prefix(':'))
                .map(|v| v.trim().trim_matches(['"', '\'']).to_string())
        };
        if let Some(v) = val("rso_platform_id") {
            r.platform = v.to_uppercase();
        } else if let Some(v) = val("web_region") {
            r.web = v.to_lowercase();
        }
    }
    if inside {
        push(cur.take(), &mut out);
    }
    out
}

static FOUND: OnceLock<Vec<Region>> = OnceLock::new();
/// Read once at start: the regions of the League installs on this PC (live and PBE).
pub fn load_installed(dirs: &[String]) {
    let mut found = vec![];
    for d in dirs {
        if let Ok(t) = std::fs::read_to_string(std::path::Path::new(d).join("system.yaml")) {
            for r in parse_system_yaml(&t) {
                if !found.iter().any(|x: &Region| x.key == r.key) {
                    found.push(r);
                }
            }
        }
    }
    let _ = FOUND.set(found);
}

/// Every region: those of the installs first, then the table.
pub fn all() -> Vec<Region> {
    let mut out: Vec<Region> = FOUND.get().cloned().unwrap_or_default();
    for (k, p, w) in KNOWN {
        if !out.iter().any(|r| r.key == k) {
            out.push(Region {
                key: k.into(),
                platform: p.into(),
                web: w.into(),
            });
        }
    }
    out
}

/// Any name of a region -> its region. Also the old short forms Rift Switch stored before
/// (the platform id without its digits: "EUN", "OC", "SG") when only one region fits.
pub fn find(code: &str) -> Option<Region> {
    let c = code.trim().to_uppercase();
    if c.is_empty() {
        return None;
    }
    let all = all();
    let hit = all
        .iter()
        .find(|r| r.key == c || r.platform == c || r.web.to_uppercase() == c);
    if let Some(r) = hit {
        return Some(r.clone());
    }
    let bare = |s: &str| s.trim_end_matches(|x: char| x.is_ascii_digit()).to_string();
    let mut fits = all
        .iter()
        .filter(|r| bare(&r.platform) == c || bare(&r.key) == c);
    match (fits.next(), fits.next()) {
        (Some(r), None) => Some(r.clone()),
        _ => None,
    }
}

/// The key Rift Switch stores ("EUN1" / "eune" / "EUN" -> "EUNE"); unknown stays as it is (upper case).
pub fn canonical(code: &str) -> String {
    find(code).map_or_else(|| code.trim().to_uppercase(), |r| r.key)
}

/// The stats sites' short name ("LA1" -> "lan"); unknown: the code in lower case, empty: euw.
pub fn web(code: &str) -> String {
    match find(code) {
        Some(r) => r.web,
        None if code.trim().is_empty() => "euw".into(),
        None => code
            .trim()
            .to_lowercase()
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .collect(),
    }
}

/// For the window: { key: { web, platform, label } } – what the tiles show and the links use.
pub fn to_json() -> Value {
    let mut m = serde_json::Map::new();
    for r in all() {
        m.insert(
            r.key.clone(),
            json!({ "web": r.web, "platform": r.platform.to_lowercase(), "label": r.web.to_uppercase() }),
        );
    }
    Value::Object(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_finds_its_region() {
        assert_eq!(canonical("EUN1"), "EUNE");
        assert_eq!(canonical("eune"), "EUNE");
        assert_eq!(canonical("EUN"), "EUNE"); // stored by older versions
        assert_eq!(canonical("LA2"), "LA2");
        assert_eq!(canonical("las"), "LA2");
        assert_eq!(canonical("LA"), "LA"); // LAN or LAS – can't tell
        assert_eq!(canonical("OC"), "OC1");
        assert_eq!(canonical("oce"), "OC1");
        assert_eq!(canonical("SG2"), "SG2");
        assert_eq!(canonical("SG"), "SG2");
        assert_eq!(canonical("ME1"), "ME1");
        assert_eq!(canonical("PBE1"), "PBE");
        assert_eq!(canonical("NA1"), "NA");
        assert_eq!(canonical("XY9"), "XY9");
        assert_eq!(web("LA1"), "lan");
        assert_eq!(web("OC1"), "oce");
        assert_eq!(web("TW2"), "tw");
        assert_eq!(web("EUW"), "euw");
        assert_eq!(web(""), "euw");
    }

    #[test]
    fn system_yaml() {
        let y = "app:\n  x: 1\ndefault_region: NA\nregion_data:\n  EUNE:\n    available_locales:\n      - de_DE\n    rso_platform_id: EUN1\n    servers:\n      chat: x\n    web_region: eune\n  ZZ1:\n    rso_platform_id: ZZ1\n    web_region: zz\n  TEST:\n    rso_platform_id: NA1\n    web_region: na\nriotclient:\n  y: 2\n";
        let r = parse_system_yaml(y);
        assert_eq!(
            r,
            vec![
                Region {
                    key: "EUNE".into(),
                    platform: "EUN1".into(),
                    web: "eune".into()
                },
                Region {
                    key: "ZZ1".into(),
                    platform: "ZZ1".into(),
                    web: "zz".into()
                },
            ]
        );
    }
}
