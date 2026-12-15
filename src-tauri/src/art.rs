//! The big pictures of the Baron and Elder banner (banner.rs) and the objective alerts (alert.rs): Riot's
//! own art, loaded once, cut to size and kept in the data folder – never in the project. Until one is
//! there the monsters' round portraits from CommunityDragon stand in (banner.js, alert.js).
use super::*;
use std::collections::HashMap;

/// One picture: where it is, the part of it that is shown (shares: left, top, width, height), the size it
/// is kept in (a banner on a 5120×1440 screen is 475 px wide, at 4K 713), and whether it has no
/// background of its own (kept as PNG then).
struct Pic {
    name: &'static str,
    url: &'static str,
    part: [f64; 4],
    size: (u32, u32),
    clear: bool,
}

const fn pic(
    name: &'static str,
    url: &'static str,
    part: [f64; 4],
    size: (u32, u32),
    clear: bool,
) -> Pic {
    Pic {
        name,
        url,
        part,
        size,
        clear,
    }
}

/// Baron, the dragon and the herald: splash art on the League wiki; the Hextech dragon and the voidgrub:
/// the game's models there; the others: Legends of Runeterra cards on Riot's own server. (Baron's and
/// the Elder's picked by the user, 2026-12-12.)
const PICS: [Pic; 10] = [
    pic(
        "baron",
        "https://wiki.leagueoflegends.com/en-us/images/Baron_Nashor_OriginalSkin.jpg",
        [0.0, 0.2044, 0.7667, 0.3911],
        (864, 248),
        false,
    ),
    pic(
        "elder",
        "https://dd.b.pvp.net/latest/set8/en_us/img/cards/08RU014T9-full.png",
        [0.0, 0.342, 0.586, 0.302],
        (960, 248),
        false,
    ),
    pic(
        "infernal",
        "https://wiki.leagueoflegends.com/en-us/images/Dragon_OriginalSkin.jpg",
        [0.0, 0.24, 1.0, 0.51],
        (868, 248),
        false,
    ),
    pic(
        "mountain",
        "https://dd.b.pvp.net/latest/set5/en_us/img/cards/05DE015-full.png",
        [0.2, 0.4, 0.58, 0.331],
        (868, 248),
        false,
    ),
    pic(
        "cloud",
        "https://dd.b.pvp.net/latest/set8/en_us/img/cards/08DE025-full.png",
        [0.2, 0.26, 0.5, 0.286],
        (868, 248),
        false,
    ),
    pic(
        "ocean",
        "https://dd.b.pvp.net/latest/set8/en_us/img/cards/08IO012-full.png",
        [0.12, 0.12, 0.8, 0.457],
        (868, 248),
        false,
    ),
    pic(
        "chemtech",
        "https://dd.b.pvp.net/latest/set8/en_us/img/cards/08PZ028-full.png",
        [0.0, 0.25, 0.56, 0.32],
        (868, 248),
        false,
    ),
    pic(
        "hextech",
        "https://wiki.leagueoflegends.com/en-us/images/Hextech_Drake_Render.png",
        [0.1, 0.33, 0.8, 0.508],
        (868, 248),
        true,
    ),
    pic(
        "herald",
        "https://wiki.leagueoflegends.com/en-us/images/Rift_Herald_OriginalSkin_TFT.jpg",
        [0.1, 0.27, 0.9, 0.433],
        (868, 248),
        false,
    ),
    pic(
        "grubs",
        "https://wiki.leagueoflegends.com/en-us/images/Voidgrub_Render.png",
        [0.0, 0.2, 1.0, 0.55],
        (307, 248),
        true,
    ),
];

/// The banner's two, and all of them (the alerts').
pub const BANNER: [&str; 2] = ["baron", "elder"];
pub fn all() -> Vec<&'static str> {
    PICS.iter().map(|p| p.name).collect()
}

/// These pictures as data: addresses { name: "data:…" } – a missing one is loaded (tried again after ten
/// minutes when that fails), one after the other.
pub async fn of(names: &[&str]) -> Value {
    /// by name: when it was tried, and what came of it
    type Kept = HashMap<&'static str, (i64, Option<String>)>;
    static KEPT: tokio::sync::Mutex<Option<Kept>> = tokio::sync::Mutex::const_new(None);
    let mut out = serde_json::Map::new();
    for p in PICS.iter().filter(|p| names.contains(&p.name)) {
        // (held for one picture at a time: the banner in a game waits for no list of alerts)
        let mut kept = KEPT.lock().await;
        let kept = kept.get_or_insert_default();
        let fresh = kept
            .get(p.name)
            .is_some_and(|(at, v)| v.is_some() || now_ms() - at < 600_000);
        if !fresh {
            kept.insert(p.name, (now_ms(), one(p).await));
        }
        if let Some((_, Some(v))) = kept.get(p.name) {
            out.insert(p.name.into(), json!(v));
        }
    }
    Value::Object(out)
}

/// One picture as a data: address: the kept file, else loaded, cut and kept.
async fn one(p: &Pic) -> Option<String> {
    let (ext, kind, magic): (_, _, &[u8]) = if p.clear {
        ("png", "png", &[0x89, b'P'])
    } else {
        ("jpg", "jpeg", &[0xff, 0xd8])
    };
    // the part in its name: a changed one is loaded anew
    let dir = data().join("art");
    let file = dir.join(format!("{}-{:.0}.{ext}", p.name, p.part[1] * 1000.0));
    let bytes = match std::fs::read(&file) {
        Ok(b) if b.starts_with(magic) => b,
        _ => {
            let b = load(p).await?;
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(&file, &b);
            b
        }
    };
    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    Some(format!("data:image/{kind};base64,{b64}"))
}

async fn load(p: &Pic) -> Option<Vec<u8>> {
    if test_mode() && std::env::var_os("RS_OFFLINE").is_some() {
        return None;
    }
    // under the app's own name: the wiki turns away programs that call themselves a browser
    let r = riot::web_client()
        .get(p.url)
        .header(
            "User-Agent",
            concat!("RiftSwitch/", env!("CARGO_PKG_VERSION")),
        )
        .timeout(std::time::Duration::from_secs(20))
        .send()
        .await
        .ok()
        .filter(|r| r.status().is_success())?;
    // a few MB at most
    if r.content_length().is_some_and(|n| n > 12_000_000) {
        return None;
    }
    let bytes = r.bytes().await.ok()?;
    let (part, size, clear) = (p.part, p.size, p.clear);
    tauri::async_runtime::spawn_blocking(move || {
        crate::screen::cut_picture(&bytes, part, size, clear)
    })
    .await
    .ok()
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_picture_once_and_its_part_inside() {
        let names = all();
        for (i, p) in PICS.iter().enumerate() {
            assert!(!names[..i].contains(&p.name), "{}", p.name);
            let [l, t, w, h] = p.part;
            assert!(l >= 0.0 && t >= 0.0 && l + w <= 1.0 && t + h <= 1.0);
            assert!(p.url.starts_with("https://"));
        }
        assert!(BANNER.iter().all(|b| names.contains(b)));
    }

    /// Loads every picture and writes it where RS_OUT says:
    /// RS_OUT=<folder> cargo test art_files -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn art_files() {
        let Some(out) = std::env::var_os("RS_OUT").map(std::path::PathBuf::from) else {
            return;
        };
        for p in &PICS {
            let b = load(p).await.unwrap_or_else(|| panic!("{}", p.name));
            let ext = if p.clear { "png" } else { "jpg" };
            std::fs::write(out.join(format!("{}.{ext}", p.name)), &b).unwrap();
            println!("{} {} KB", p.name, b.len() / 1024);
        }
    }
}
