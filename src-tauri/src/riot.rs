//! Everything that touches the Riot Client / League Client on this PC.
//! An account's sign-in is a snapshot of the Riot Client's "stay signed in" session
//! (the files in %LOCALAPPDATA%\Riot Games\Riot Client\Data).

use crate::accounts::{num_of, Obj};
use base64::{
    engine::general_purpose::{STANDARD as B64, URL_SAFE_NO_PAD as B64_URL},
    Engine,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const PROCESSES: [&str; 10] = [
    "League of Legends.exe",
    "LeagueClient.exe",
    "LeagueClientUx.exe",
    "LeagueClientUxRender.exe",
    "LeagueCrashHandler64.exe",
    "RiotClientServices.exe",
    "Riot Client.exe",
    "RiotClientUx.exe",
    "RiotClientUxRender.exe",
    "RiotClientCrashHandler.exe",
];

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}
fn local() -> PathBuf {
    PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default())
}
fn rc_data() -> PathBuf {
    local().join("Riot Games").join("Riot Client").join("Data")
}
pub fn rc_dir() -> PathBuf {
    local().join("Riot Games").join("Riot Client")
}

// ---------- installs ----------

fn installs() -> Value {
    static C: Mutex<Option<(Instant, Value)>> = Mutex::new(None);
    let mut c = C.lock().unwrap();
    if let Some((at, v)) = &*c {
        if at.elapsed() < Duration::from_secs(60) {
            return v.clone();
        }
    }
    let v = std::fs::read_to_string(r"C:\ProgramData\Riot Games\RiotClientInstalls.json")
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(json!({}));
    *c = Some((Instant::now(), v.clone()));
    v
}
/// For the diagnostics file: where the Riot Client and League are and whether they exist.
pub fn install_report() -> Vec<(String, String, bool)> {
    let exe = riot_client_exe();
    let (live, pbe) = league_dirs();
    let mut v = vec![(
        "Riot Client".to_string(),
        exe.clone(),
        Path::new(&exe).exists(),
    )];
    v.push(("League".into(), live.clone(), Path::new(&live).exists()));
    if let Some(p) = pbe {
        v.push(("League PBE".into(), p.clone(), Path::new(&p).exists()));
    }
    v
}
fn riot_client_exe() -> String {
    let j = installs();
    let exe = j
        .get("rc_live")
        .or(j.get("rc_default"))
        .and_then(Value::as_str)
        .unwrap_or("C:/Riot Games/Riot Client/RiotClientServices.exe");
    exe.replace('/', "\\")
}
/// The League install folders that exist (live first).
pub fn league_dir_list() -> Vec<String> {
    let (live, pbe) = league_dirs();
    std::iter::once(live).chain(pbe).collect()
}
/// League install folders: live and (if installed) PBE.
fn league_dirs() -> (String, Option<String>) {
    let j = installs();
    let keys: Vec<String> = j
        .get("associated_client")
        .and_then(Value::as_object)
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default();
    let ends = |d: &str, s: &str| d.trim_end_matches('/').to_lowercase().ends_with(s);
    let live = keys
        .iter()
        .find(|d| ends(d, "league of legends"))
        .cloned()
        .unwrap_or_else(|| "C:/Riot Games/League of Legends/".into());
    let pbe = keys
        .iter()
        .find(|d| ends(d, "league of legends (pbe)"))
        .cloned();
    (live.replace('/', "\\"), pbe.map(|d| d.replace('/', "\\")))
}

// ---------- local Riot APIs ----------

#[derive(Clone, Debug, PartialEq)]
pub struct Lock {
    pub port: String,
    pub password: String,
}
fn read_lock(file: &Path) -> Option<Lock> {
    let t = std::fs::read_to_string(file).ok()?;
    let p: Vec<&str> = t.split(':').collect();
    (p.len() >= 4 && !p[2].is_empty() && !p[3].is_empty()).then(|| Lock {
        port: p[2].into(),
        password: p[3].trim().into(),
    })
}

/// Test copies with RS_NO_RIOT set never talk to the Riot Client or League (safe while you play).
pub fn offline_test() -> bool {
    std::env::var_os("RS_DATA").is_some() && std::env::var_os("RS_NO_RIOT").is_some()
}

static PATCHLINE: Mutex<&str> = Mutex::new("live");
/// The running League client: live or PBE. A lockfile can be left behind by a crash, so the newer one wins.
pub fn lockfile() -> Option<Lock> {
    if offline_test() {
        return None;
    }
    let (live, pbe) = league_dirs();
    let mut best: Option<(std::time::SystemTime, Lock, &str)> = None;
    for (dir, pl) in [(Some(live), "live"), (pbe, "pbe")] {
        let Some(dir) = dir else { continue };
        let f = Path::new(&dir).join("lockfile");
        let Ok(t) = std::fs::metadata(&f).and_then(|m| m.modified()) else {
            continue;
        };
        if let Some(lf) = read_lock(&f) {
            if best.as_ref().is_none_or(|b| t > b.0) {
                best = Some((t, lf, pl));
            }
        }
    }
    let (_, lf, pl) = best?;
    *PATCHLINE.lock().unwrap() = pl;
    Some(lf)
}
pub fn patchline() -> &'static str {
    *PATCHLINE.lock().unwrap()
}
fn rc_lock() -> Option<Lock> {
    if offline_test() {
        return None;
    }
    read_lock(&rc_dir().join("Config").join("lockfile"))
}

fn local_client() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| {
        reqwest::Client::builder()
            .danger_accept_invalid_certs(true) // the clients use their own self-signed certificate
            .pool_max_idle_per_host(4)
            .pool_idle_timeout(Duration::from_secs(30))
            .build()
            .expect("http client")
    })
}
pub fn web_client() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) RiftSwitch")
            .pool_idle_timeout(Duration::from_secs(20))
            .build()
            .expect("http client")
    })
}

pub struct Raw {
    pub up: bool,
    pub status: u16,
    pub body: Option<Value>,
}

async fn api_raw(lf: &Lock, path: &str, timeout_ms: u64, method: &str) -> Raw {
    let url = format!("https://127.0.0.1:{}{}", lf.port, path);
    let m = reqwest::Method::from_bytes(method.as_bytes()).unwrap_or(reqwest::Method::GET);
    let req = local_client()
        .request(m, url)
        .basic_auth("riot", Some(&lf.password))
        .timeout(Duration::from_millis(timeout_ms));
    match req.send().await {
        Err(_) => Raw {
            up: false,
            status: 0,
            body: None,
        },
        Ok(res) => {
            let status = res.status().as_u16();
            match res.bytes().await {
                Ok(b) => Raw {
                    up: true,
                    status,
                    body: if b.is_empty() {
                        None
                    } else {
                        Some(serde_json::from_slice(&b).unwrap_or(Value::Bool(true)))
                    },
                },
                Err(_) => Raw {
                    up: true,
                    status: 0,
                    body: None,
                },
            }
        }
    }
}
/// One request; None on any error or non-2xx; Some(true) for an empty answer.
async fn api(lf: &Lock, path: &str, timeout_ms: u64, method: &str) -> Option<Value> {
    let r = api_raw(lf, path, timeout_ms, method).await;
    (r.up && (200..300).contains(&r.status)).then(|| r.body.unwrap_or(Value::Bool(true)))
}

/// League Client API (LCU)
pub async fn lcu(path: &str, timeout_ms: u64, method: &str) -> Option<Value> {
    let lf = lockfile()?;
    api(&lf, path, timeout_ms, method).await
}
/// A GET that tells a refusal from a busy client: Ok(answer); Err(true) = the client answered "no"
/// (an error status – the game isn't there); Err(false) = no answer in time (busy, or League closed).
pub async fn lcu_try(path: &str, timeout_ms: u64) -> Result<Value, bool> {
    let Some(lf) = lockfile() else {
        return Err(false);
    };
    let r = api_raw(&lf, path, timeout_ms, "GET").await;
    if r.up && (200..300).contains(&r.status) {
        Ok(r.body.unwrap_or(Value::Bool(true)))
    } else {
        Err(r.up && r.status >= 400)
    }
}

/// League's own game option "Hide player names" (Interface; the game shows champion names instead –
/// what streamers use). Stored per account by the client. None: League isn't open.
pub async fn hide_names() -> Option<bool> {
    let s = lcu("/lol-game-settings/v1/game-settings", 4000, "GET").await?;
    s["HUD"]["HidePlayerNames"].as_bool()
}
/// League's own anonymity for the others ("Hide my name" / "Hide my everything", League's settings →
/// General → System; Riot keeps it per account): "off" | "name" | "all". The client stores it as
/// { anonymityEnabled, nameOnlyAnonymityEnabled }: name = both on, everything = the first alone.
pub fn anonymity_level(v: &Value) -> &'static str {
    match (
        v["anonymityEnabled"].as_bool() == Some(true),
        v["nameOnlyAnonymityEnabled"].as_bool() == Some(true),
    ) {
        (true, true) => "name",
        (true, false) => "all",
        _ => "off",
    }
}
pub async fn anonymity() -> Option<&'static str> {
    get("/lol-summoner-profiles/v1/get-privacy-view")
        .await
        .filter(Value::is_object)
        .map(|v| anonymity_level(&v))
}
pub async fn set_anonymity(level: &str) -> bool {
    let body =
        json!({ "anonymityEnabled": level != "off", "nameOnlyAnonymityEnabled": level == "name" });
    lcu_json("/lol-summoner-profiles/v1/pco/privacy", "POST", &body)
        .await
        .is_some()
}
pub async fn set_hide_names(on: bool) -> bool {
    lcu_json(
        "/lol-game-settings/v1/game-settings",
        "PATCH",
        &json!({ "HUD": { "HidePlayerNames": on } }),
    )
    .await
    .is_some()
}
pub async fn get(path: &str) -> Option<Value> {
    lcu(path, 4000, "GET").await
}
/// A League Client API request with a JSON body; None on any error or non-2xx.
pub async fn lcu_json(path: &str, method: &str, body: &Value) -> Option<Value> {
    lcu_json_try(path, method, body).await.ok()
}
/// The same, telling a refusal from a busy client, as `lcu_try`: Err(true) = the client answered "no",
/// Err(false) = no answer in time (busy, or League closed).
pub async fn lcu_json_try(path: &str, method: &str, body: &Value) -> Result<Value, bool> {
    let Some(lf) = lockfile() else {
        return Err(false);
    };
    let url = format!("https://127.0.0.1:{}{}", lf.port, path);
    let m = reqwest::Method::from_bytes(method.as_bytes()).unwrap_or(reqwest::Method::POST);
    let res = local_client()
        .request(m, url)
        .basic_auth("riot", Some(&lf.password))
        .timeout(Duration::from_millis(5000))
        .header("Content-Type", "application/json")
        .body(body.to_string())
        .send()
        .await
        .map_err(|_| false)?;
    if !res.status().is_success() {
        return Err(res.status().as_u16() >= 400);
    }
    let b = res.bytes().await.map_err(|_| false)?;
    Ok(serde_json::from_slice(&b).unwrap_or(Value::Bool(true)))
}

/// League's friend list: the friends, and the requests open (sent by you, waiting for you). None:
/// League isn't open.
#[derive(Debug, Default, PartialEq)]
pub struct Friends {
    pub friends: Vec<String>,
    pub sent: Vec<String>,
    pub waiting: Vec<String>,
}
fn friends_of(friends: &Value, requests: &Value) -> Friends {
    let ids = |v: &Value, way: Option<&str>| -> Vec<String> {
        v.as_array()
            .into_iter()
            .flatten()
            .filter(|f| way.is_none_or(|w| f["direction"] == w))
            .filter_map(|f| f["puuid"].as_str())
            .filter(|p| !p.is_empty())
            .map(str::to_string)
            .collect()
    };
    Friends {
        friends: ids(friends, None),
        sent: ids(requests, Some("out")),
        waiting: ids(requests, Some("in")),
    }
}
const REQUESTS: &str = "/lol-chat/v2/friend-requests";
pub async fn friends() -> Option<Friends> {
    let list = get("/lol-chat/v1/friends").await.filter(Value::is_array)?;
    Some(friends_of(
        &list,
        &get(REQUESTS).await.unwrap_or(Value::Null),
    ))
}
/// A friend request to a player, as League's own button after a game sends it – only on a click (user
/// 2026-12-12). One who asked already is accepted, as League's own tick does. → { ok, now: "asked" |
/// "friends" } or { ok: false, why: "noClient" | "refused" } (the list full, blocked …).
pub async fn friend_add(puuid: &str) -> Value {
    let Some(f) = friends().await else {
        return json!({ "ok": false, "why": "noClient" });
    };
    let has = |v: &[String]| v.iter().any(|p| p == puuid);
    if has(&f.friends) {
        return json!({ "ok": true, "now": "friends" });
    }
    if has(&f.sent) {
        return json!({ "ok": true, "now": "asked" });
    }
    let (sent, now) = if has(&f.waiting) {
        let path = format!("{REQUESTS}/{}", enc(puuid));
        let yes = json!({ "direction": "both" });
        (lcu_json_try(&path, "PUT", &yes).await, "friends")
    } else {
        let ask = json!({ "direction": "out", "puuid": puuid });
        (lcu_json_try(REQUESTS, "POST", &ask).await, "asked")
    };
    match sent {
        Ok(_) => json!({ "ok": true, "now": now }),
        Err(refused) => {
            crate::log_error("friends", "League didn't take the friend request");
            json!({ "ok": false, "why": if refused { "refused" } else { "noClient" } })
        }
    }
}

/// Champion select: the own pick – the champion set on the own open pick action and locked in, as a
/// click on its card in League does (ARAM's offered champions). false: no open pick of one's own.
pub async fn pick_champion(champ: i64) -> bool {
    let Some(cs) = lcu("/lol-champ-select/v1/session", 3000, "GET").await else {
        return false;
    };
    let me = &cs["localPlayerCellId"];
    let act = cs["actions"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|a| a.as_array().into_iter().flatten())
        .filter(|a| a["actorCellId"] == *me && a["type"] == "pick" && a["completed"] != true)
        .max_by_key(|a| a["isInProgress"] == true)
        .and_then(|a| a["id"].as_i64());
    let Some(act) = act else {
        crate::log_error("pick", "no open pick action of one's own");
        return false;
    };
    // as League's card does it: the champion and "completed" in one go
    let ok = lcu_json(
        &format!("/lol-champ-select/v1/session/actions/{act}"),
        "PATCH",
        &json!({ "championId": champ, "completed": true }),
    )
    .await
    .is_some();
    if !ok {
        crate::log_error("pick", "League didn't take the champion");
    }
    ok
}

// ---------- replays ----------

/// A replay through the League client, as its own match history does it: the client must know the
/// game first (create), then it tells its state – "download", "downloading" (with progress),
/// "watch", "incompatible" (an older patch), "missingOrExpired", … – and can download or play it.
/// Only a game of the server League runs on, and only from the current patch.
/// action: "state" | "download" | "watch" → { state, progress } (state "noClient" without League)
pub async fn replay(game_id: u64, action: &str) -> Value {
    if lockfile().is_none() {
        return json!({ "state": "noClient" });
    }
    let btn = json!({ "componentType": "replay-button_match-history" });
    match action {
        "download" => {
            let _ = lcu_json(
                &format!("/lol-replays/v1/rofls/{game_id}/download/graceful"),
                "POST",
                &btn,
            )
            .await;
        }
        "watch" => {
            let ok = lcu_json(
                &format!("/lol-replays/v1/rofls/{game_id}/watch"),
                "POST",
                &btn,
            )
            .await;
            return json!({ "state": "watch", "started": ok.is_some() });
        }
        _ => {
            let body = json!({ "gameId": game_id, "gameType": "", "queueId": 0, "gameEnd": 0 });
            let _ = lcu_json(
                &format!("/lol-replays/v2/metadata/{game_id}/create"),
                "POST",
                &body,
            )
            .await;
        }
    }
    let enabled = get("/lol-replays/v1/configuration")
        .await
        .is_none_or(|c| c["isReplaysEnabled"].as_bool() != Some(false));
    if !enabled {
        return json!({ "state": "disabled" });
    }
    match get(&format!("/lol-replays/v1/metadata/{game_id}")).await {
        Some(m) => replay_state(&m),
        None => json!({ "state": "missingOrExpired" }),
    }
}
/// A folder set in League's settings (In-Game → Replays): "replays" or "highlights" – None while
/// League is closed.
pub async fn league_folder(kind: &str) -> Option<String> {
    let path = match kind {
        "highlights" => "/lol-highlights/v1/highlights-folder-path",
        _ => "/lol-replays/v1/rofls/path",
    };
    get(path)
        .await
        .and_then(|v| v.as_str().map(|p| p.replace('/', "\\")))
        .filter(|p| !p.is_empty())
}
/// League's default for one of them (Documents\League of Legends\Replays or …\Highlights).
pub fn league_folder_default(kind: &str) -> Option<String> {
    let home = std::env::var("USERPROFILE").ok()?;
    let sub = if kind == "highlights" {
        "Highlights"
    } else {
        "Replays"
    };
    Some(format!(r"{home}\Documents\League of Legends\{sub}"))
}
/// The install folder of the League League runs from (live, or the PBE while that is open).
pub fn league_dir() -> String {
    let (live, pbe) = league_dirs();
    match pbe {
        Some(p) if patchline() == "pbe" => p,
        _ => live,
    }
}
/// The game's Replay API (port 2999, only while a replay plays and only with `EnableReplayApi=1`
/// in game.cfg): /replay/playback, /replay/render, /replay/recording. GET without a body, POST
/// with one; None on any error or non-2xx.
pub async fn replay_api(path: &str, body: Option<&Value>) -> Option<Value> {
    if offline_test() {
        return None;
    }
    let url = format!("https://127.0.0.1:2999{path}");
    let req = match body {
        Some(b) => local_client()
            .post(url)
            .header("Content-Type", "application/json")
            .body(b.to_string()),
        None => local_client().get(url),
    };
    let res = req.timeout(Duration::from_millis(3000)).send().await.ok()?;
    if !res.status().is_success() {
        return None;
    }
    let b = res.bytes().await.ok()?;
    Some(serde_json::from_slice(&b).unwrap_or(Value::Bool(true)))
}
/// Ends the game window (League of Legends.exe) – only for a replay Rift Switch played itself.
pub async fn close_game_window() {
    taskkill(&["League of Legends.exe".into()]).await;
}
// ---------- the removed "appear offline" ----------

/// Online again in League's chat – only to undo "appear offline" (removed in 1.3.2: Riot's
/// policies allow no way into the chat) for whoever had it switched on.
pub async fn chat_online() -> bool {
    lcu_json("/lol-chat/v1/me", "PUT", &json!({ "availability": "chat" }))
        .await
        .is_some()
}

// ---------- a random skin in champion select ----------

/// An owned skin: (id, name, its owned chromas as (id, name)).
pub type Skin = (i64, String, Vec<(i64, String)>);

/// The owned skins of the champion picked in champion select (the client's skin carousel), each
/// with its owned chromas: [(id, name, [(chroma id, chroma name)])]. The base skin only when there
/// is nothing else.
pub fn owned_skins(carousel: &Value) -> Vec<Skin> {
    let owned = |s: &Value| s["unlocked"] == true && s["disabled"] != true;
    let all: Vec<(Skin, bool)> = carousel
        .as_array()
        .into_iter()
        .flatten()
        .filter(|s| owned(s))
        .filter_map(|s| {
            let id = s["id"].as_i64()?;
            let chromas = s["childSkins"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|c| owned(c))
                .filter_map(|c| {
                    Some((
                        c["id"].as_i64()?,
                        c["name"].as_str().unwrap_or("").to_string(),
                    ))
                })
                .collect();
            let base = s["isBase"] == true || id % 1000 == 0;
            Some((
                (id, s["name"].as_str().unwrap_or("").to_string(), chromas),
                base,
            ))
        })
        .collect();
    let skins: Vec<Skin> = all.iter().filter(|s| !s.1).map(|s| s.0.clone()).collect();
    if skins.is_empty() {
        all.into_iter().map(|s| s.0).collect()
    } else {
        skins
    }
}
/// One of them by two random numbers (0..1): the skin, then the skin itself or one of its chromas.
/// → (id to select, skin name, chroma name or "")
pub fn pick_skin(skins: &[Skin], r1: f64, r2: f64) -> Option<(i64, String, String)> {
    let at = |n: usize, r: f64| ((r.clamp(0.0, 0.999_999) * n as f64) as usize).min(n - 1);
    let (id, name, chromas) = skins.get(at(skins.len().max(1), r1))?;
    // the skin without a chroma counts as one choice next to its chromas
    let k = at(chromas.len() + 1, r2);
    Some(match k {
        0 => (*id, name.clone(), String::new()),
        _ => (chromas[k - 1].0, name.clone(), chromas[k - 1].1.clone()),
    })
}
/// Picks and selects a random owned skin (and chroma) for the champion in champion select.
/// → { ok, skin, chroma } or { ok: false, why: "noChamp" | "noSkins" | "failed" }
pub async fn random_skin() -> Value {
    let Some(list) = get("/lol-champ-select/v1/skin-carousel-skins").await else {
        return json!({ "ok": false, "why": "noChamp" });
    };
    if list.as_array().is_none_or(|a| a.is_empty()) {
        return json!({ "ok": false, "why": "noChamp" });
    }
    let skins = owned_skins(&list);
    // only the base skin (no other skin, no chroma): nothing to pick from
    let only_base = skins.len() == 1 && skins[0].0 % 1000 == 0 && skins[0].2.is_empty();
    if skins.is_empty() || only_base {
        return json!({ "ok": false, "why": "noSkins" });
    }
    let (r1, r2) = (rand::random::<f64>(), rand::random::<f64>());
    let Some((id, skin, chroma)) = pick_skin(&skins, r1, r2) else {
        return json!({ "ok": false, "why": "noSkins" });
    };
    let ok = lcu_json(
        "/lol-champ-select/v1/session/my-selection",
        "PATCH",
        &json!({ "selectedSkinId": id }),
    )
    .await
    .is_some();
    if ok {
        json!({ "ok": true, "skin": skin, "chroma": chroma })
    } else {
        json!({ "ok": false, "why": "failed" })
    }
}

// ---------- the League client's language ----------

/// The languages League offers (when its settings don't list them).
pub const CLIENT_LOCALES: [&str; 22] = [
    "en_US", "en_GB", "de_DE", "es_ES", "es_MX", "fr_FR", "it_IT", "pl_PL", "ro_RO", "el_GR",
    "cs_CZ", "hu_HU", "pt_BR", "ru_RU", "tr_TR", "ja_JP", "ko_KR", "zh_TW", "vi_VN", "th_TH",
    "ar_AE", "en_AU",
];
/// The two files that hold League's language: the client's own settings and the Riot Client's
/// settings for League (it writes the first one from the second when it starts League).
fn locale_files() -> Vec<PathBuf> {
    let (live, _) = league_dirs();
    let data = std::env::var_os("PROGRAMDATA")
        .map_or_else(|| PathBuf::from(r"C:\ProgramData"), PathBuf::from);
    vec![
        PathBuf::from(live).join("Config").join("LeagueClientSettings.yaml"),
        data.join(r"Riot Games\Metadata\league_of_legends.live\league_of_legends.live.product_settings.yaml"),
    ]
}
/// The value of every `locale: "…"` line (only the key `locale`, not `default_locale`).
pub fn yaml_locale(text: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let v = l
            .trim_start()
            .strip_prefix("locale:")?
            .trim()
            .trim_matches('"');
        (!v.is_empty()).then(|| v.to_string())
    })
}
/// The text with every `locale: "…"` line set to `loc` (indentation and line ends kept), or None
/// when there is no such line.
pub fn set_yaml_locale(text: &str, loc: &str) -> Option<String> {
    let mut hit = false;
    let out: Vec<String> = text
        .split_inclusive('\n')
        .map(|l| {
            let body = l.trim_end_matches(['\r', '\n']);
            let ind = &body[..body.len() - body.trim_start().len()];
            if body.trim_start().starts_with("locale:") {
                hit = true;
                format!("{ind}locale: \"{loc}\"{}", &l[body.len()..])
            } else {
                l.to_string()
            }
        })
        .collect();
    hit.then(|| out.concat())
}
/// `available_locales` of the Riot Client's settings: [ "de_DE", … ] on one line, or a block list
/// ("- de_DE" lines below it).
pub fn available_locales(text: &str) -> Vec<String> {
    let clean = |x: &str| x.trim().trim_matches('"').trim_matches('\'').to_string();
    let ok = |x: &String| x.len() == 5 && x.as_bytes()[2] == b'_';
    let mut lines = text.lines();
    let Some(head) = lines.find(|l| l.trim_start().starts_with("available_locales:")) else {
        return vec![];
    };
    if let Some((_, rest)) = head.split_once('[') {
        let inner = rest.split_once(']').map_or(rest, |x| x.0);
        return inner.split(',').map(clean).filter(ok).collect();
    }
    lines
        .map(str::trim_start)
        .take_while(|l| l.starts_with('-'))
        .map(|l| clean(&l[1..]))
        .filter(ok)
        .collect()
}
/// The languages League has here (from the Riot Client's list, else the known ones) and the one set now.
pub fn client_language() -> Value {
    let files = locale_files();
    let cur = files.iter().find_map(|f| {
        std::fs::read_to_string(f)
            .ok()
            .as_deref()
            .and_then(yaml_locale)
    });
    let listed = std::fs::read_to_string(&files[1])
        .map(|t| available_locales(&t))
        .unwrap_or_default();
    let mut list: Vec<String> = if listed.is_empty() {
        CLIENT_LOCALES.iter().map(|s| s.to_string()).collect()
    } else {
        listed
    };
    // the language set now is always a choice (else the list would show another one as chosen)
    if let Some(c) = &cur {
        if !list.contains(c) {
            list.push(c.clone());
        }
    }
    json!({ "current": cur, "list": list, "found": files.iter().any(|f| f.exists()) })
}
/// Sets League's language (League must be closed: it writes its settings back when it quits).
/// → { ok } or { ok: false, why: "leagueOpen" | "notFound" | "invalid" | "failed" }
pub fn set_client_language(loc: &str, league_open: bool) -> Value {
    let valid = loc.len() == 5
        && loc.as_bytes()[2] == b'_'
        && loc.chars().all(|c| c.is_ascii_alphabetic() || c == '_');
    if !valid {
        return json!({ "ok": false, "why": "invalid" });
    }
    if league_open {
        return json!({ "ok": false, "why": "leagueOpen" });
    }
    // every file's new text first – nothing is written unless all of them can be changed
    let mut todo: Vec<(PathBuf, String)> = vec![];
    for f in locale_files() {
        let Ok(t) = std::fs::read_to_string(&f) else {
            continue;
        };
        if let Some(new) = set_yaml_locale(&t, loc) {
            todo.push((f, new));
        }
    }
    if todo.is_empty() {
        return json!({ "ok": false, "why": "notFound" });
    }
    // the Riot Client's settings first: it writes League's own file from them when League starts
    todo.reverse();
    for (f, new) in &todo {
        if crate::store::write_atomic(f, new.as_bytes()).is_err() {
            return json!({ "ok": false, "why": "failed" });
        }
    }
    json!({ "ok": true })
}

/// The client's replay metadata in short: { state, progress (0–100) }.
pub fn replay_state(m: &Value) -> Value {
    let state = m["state"].as_str().unwrap_or("checking");
    let p = m["downloadProgress"].as_f64().unwrap_or(0.0);
    // older clients report 0–1, newer 0–100
    let progress = if p > 0.0 && p < 1.0 && state == "downloading" {
        p * 100.0
    } else {
        p
    };
    json!({ "state": state, "progress": progress.clamp(0.0, 100.0).round() })
}
fn enc(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

// ---------- ranks ----------

const KNOWN_TIERS: [&str; 10] = [
    "IRON",
    "BRONZE",
    "SILVER",
    "GOLD",
    "PLATINUM",
    "EMERALD",
    "DIAMOND",
    "MASTER",
    "GRANDMASTER",
    "CHALLENGER",
];

/// own: data of the signed-in account. For other accounts the client only reports wins
/// (losses come back as 0), so win/loss is marked unknown there.
pub fn pick_queue(stats: &Value, q: &str, own: bool) -> Value {
    let x = &stats["queueMap"][q];
    let tier = x.get("tier").and_then(Value::as_str).unwrap_or("");
    if tier.is_empty() || tier == "NONE" || tier == "NA" {
        return Value::Null;
    }
    let (wins, losses) = (num_of(x.get("wins")), num_of(x.get("losses")));
    // tiers Riot uses as a placeholder before placements (e.g. 'SALT' in Classic 5v5) count as unranked
    if !KNOWN_TIERS.contains(&tier) && wins + losses == 0.0 {
        return Value::Null;
    }
    let wl = own || !(losses == 0.0 && wins > 0.0);
    let mut o = json!({ "tier": tier, "division": x.get("division"), "lp": x.get("leaguePoints"), "wins": x.get("wins"), "losses": x.get("losses"), "wl": wl });
    // the highest rank this season, and where the last season ended (the client's own numbers)
    let rank_of = |t: &str, d: &str| {
        let tier = x.get(t).and_then(Value::as_str).unwrap_or("");
        KNOWN_TIERS.contains(&tier).then(
            || json!({ "tier": tier, "division": x.get(d).and_then(Value::as_str).unwrap_or("") }),
        )
    };
    if let Some(p) = rank_of("highestTier", "highestDivision") {
        o["peak"] = p;
    }
    if let Some(p) = rank_of("previousSeasonEndTier", "previousSeasonEndDivision") {
        o["lastSeason"] = p;
    }
    // the highest rank of the last season (the client tells nothing older than that)
    if let Some(p) = rank_of("previousSeasonHighestTier", "previousSeasonHighestDivision") {
        o["lastSeasonPeak"] = p;
    }
    o
}

/// The queues still in their placement games: { solo: { left, of } … } (only after at least one
/// of them – before that the queue is plain unranked), Null when none.
pub fn placing_of(stats: &Value) -> Value {
    let mut q = Obj::new();
    for (k, key) in [
        ("solo", "RANKED_SOLO_5x5"),
        ("flex", "RANKED_FLEX_SR"),
        ("r5", "RANKED_PREMADE_5x5"),
        ("classic", "JADE_RANKED_SOLO_5x5"),
    ] {
        let x = &stats["queueMap"][key];
        let n = |f: &str| {
            x[f].as_i64()
                .or_else(|| x[f].as_str().and_then(|s| s.parse().ok()))
                .unwrap_or(0)
        };
        let (left, of) = (
            n("provisionalGamesRemaining"),
            n("provisionalGameThreshold"),
        );
        if left > 0 && of > left && x["isProvisional"] != false {
            q.insert(k.into(), json!({ "left": left, "of": of }));
        }
    }
    if q.is_empty() {
        Value::Null
    } else {
        Value::Object(q)
    }
}

/// Riot's own decay counter (signed-in account only, Solo/Duo and Flex).
pub fn decay_of(stats: &Value, now: i64) -> Value {
    let mut q = Obj::new();
    for (k, key) in [("solo", "RANKED_SOLO_5x5"), ("flex", "RANKED_FLEX_SR")] {
        let d = &stats["queueMap"][key]["warnings"]["daysUntilDecay"];
        let n = d
            .as_f64()
            .or_else(|| d.as_str().and_then(|s| s.parse().ok()));
        if let Some(n) = n.filter(|n| *n >= 0.0) {
            q.insert(k.into(), json!(n));
        }
    }
    if q.is_empty() {
        Value::Null
    } else {
        json!({ "q": q, "at": now })
    }
}

pub async fn ranked_for(puuid: &str, own: bool) -> Option<Obj> {
    let s = get(&format!("/lol-ranked/v1/ranked-stats/{}", enc(puuid))).await?;
    let mut o = Obj::new();
    if own {
        o.insert("decay".into(), decay_of(&s, now_ms()));
    }
    o.insert("solo".into(), pick_queue(&s, "RANKED_SOLO_5x5", own));
    o.insert("flex".into(), pick_queue(&s, "RANKED_FLEX_SR", own));
    o.insert("r5".into(), pick_queue(&s, "RANKED_PREMADE_5x5", own));
    o.insert(
        "classic".into(),
        pick_queue(&s, "JADE_RANKED_SOLO_5x5", own),
    );
    o.insert("placing".into(), placing_of(&s));
    Some(o)
}

pub async fn region() -> String {
    get("/riotclient/region-locale")
        .await
        .and_then(|r| r["region"].as_str().map(crate::regions::canonical))
        .unwrap_or_default()
}

pub async fn current_account() -> Option<Obj> {
    let me = get("/lol-summoner/v1/current-summoner").await?;
    let puuid = me.get("puuid")?.as_str()?.to_string();
    let region = region().await;
    let ranked = ranked_for(&puuid, true).await;
    let name = me
        .get("gameName")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .or(me.get("displayName").and_then(Value::as_str))
        .unwrap_or("");
    let mut o = json!({
        "puuid": puuid, "summonerId": me.get("summonerId"), "gameName": name,
        "tagLine": me.get("tagLine").and_then(Value::as_str).unwrap_or(""),
        "iconId": me.get("profileIconId"), "level": me.get("summonerLevel"), "region": region,
    })
    .as_object()
    .unwrap()
    .clone();
    o.extend(ranked.unwrap_or_default());
    Some(o)
}

pub async fn summoner_by_puuid(puuid: &str) -> Option<Value> {
    get(&format!("/lol-summoner/v2/summoners/puuid/{}", enc(puuid)))
        .await
        .filter(Value::is_object)
}

/// Name#Tag -> account data without logging in (needs League open on an account of the same region).
pub async fn lookup_riot_id(game_name: &str, tag: &str) -> Option<Obj> {
    let hit = get(&format!(
        "/lol-summoner/v1/alias/lookup?gameName={}&tagLine={}",
        enc(game_name),
        enc(tag)
    ))
    .await?;
    let puuid = hit.get("puuid")?.as_str()?.to_string();
    let s = summoner_by_puuid(&puuid).await;
    let r = ranked_for(&puuid, false).await;
    let region = region().await;
    let sv = |k: &str| {
        s.as_ref()
            .and_then(|s| s.get(k))
            .and_then(Value::as_str)
            .filter(|x| !x.is_empty())
            .map(String::from)
    };
    let mut o = json!({ "puuid": puuid, "gameName": sv("gameName").unwrap_or(game_name.into()), "tagLine": sv("tagLine").unwrap_or(tag.into()) })
        .as_object().unwrap().clone();
    if let Some(s) = &s {
        o.insert("iconId".into(), s["profileIconId"].clone());
        o.insert("level".into(), s["summonerLevel"].clone());
    }
    o.insert("region".into(), json!(region));
    o.extend(r.unwrap_or_default());
    Some(o)
}

/// Owned champions (ids), owned skins ([id, name, picture]) and the shards / permanents in the loot
/// ([kind, id, count, name, picture]: "c" champion shard, "C" champion permanent, "s" skin shard,
/// "S" skin permanent). The picture is the client's tilePath (shown via CommunityDragon).
///
/// Only the parts the client really answered are in the result: right after a login the
/// inventory often isn't loaded yet – an empty or failed part must not replace a good one
/// (main.rs merges the parts into the stored collection).
pub fn collection_of(champs: &Value, skins: &Value, loot: &Value) -> Value {
    let owned = |x: &&Value| x["ownership"]["owned"] == true;
    let mut out = json!({ "at": now_ms() });
    let champs: Vec<Value> = champs
        .as_array()
        .map(|c| {
            c.iter()
                .filter(owned)
                .filter(|x| real_champ(x))
                .map(|x| x["id"].clone())
                .collect()
        })
        .unwrap_or_default();
    // nobody owns no champion at all: an empty list means "not loaded yet"
    if !champs.is_empty() {
        out["champs"] = json!(champs);
    }
    if let Some(s) = skins.as_array().filter(|s| !s.is_empty()) {
        let list: Vec<Value> = s
            .iter()
            .filter(owned)
            .filter(|x| real_skin(x))
            .map(|x| json!([x["id"], x["name"], x["tilePath"].as_str().unwrap_or("")]))
            .collect();
        out["skins"] = json!(list);
    }
    let Some(loot) = loot.as_array() else {
        return out;
    };
    let shards: Vec<Value> = Some(loot)
        .map(|l| {
            l.iter()
                .filter_map(|x| {
                    let kind = match x["type"].as_str()? {
                        "CHAMPION_RENTAL" => "c",
                        "CHAMPION" => "C",
                        "SKIN_RENTAL" => "s",
                        "SKIN" => "S",
                        _ => return None,
                    };
                    let n = x["count"].as_i64().unwrap_or(0);
                    if n <= 0 {
                        return None;
                    }
                    let name = [&x["itemDesc"], &x["localizedName"]]
                        .into_iter()
                        .find_map(|v| v.as_str().filter(|s| !s.is_empty()))
                        .unwrap_or("");
                    let tile = x["tilePath"].as_str().unwrap_or("");
                    Some(json!([kind, x["storeItemId"], n, name, tile]))
                })
                .collect()
        })
        .unwrap_or_default();
    out["shards"] = json!(shards);
    out
}
/// What else the account owns, as counts: ward skins, chromas, summoner icons, emotes, finishers
/// (inventory types WARD_SKIN, CHAMPION_SKIN, SUMMONER_ICON, EMOTE, NEXUS_FINISHER) and rune pages.
/// A chroma is an owned CHAMPION_SKIN item that isn't one of the owned skins (the client lists
/// both under that type). Only what the client really answered is in it; nothing at all: None.
pub fn counts_of(inv: &Value, perks: &Value, skins: &Value) -> Option<Value> {
    let mut out = Obj::new();
    if let Some(items) = inv.as_array().filter(|l| !l.is_empty()) {
        let owned = |ty: &str| -> Vec<&Value> {
            items
                .iter()
                .filter(|x| x["inventoryType"] == ty && x["owned"] == true)
                .collect()
        };
        for (key, ty) in [
            ("ward", "WARD_SKIN"),
            ("icon", "SUMMONER_ICON"),
            ("emote", "EMOTE"),
            ("finisher", "NEXUS_FINISHER"),
        ] {
            out.insert(key.into(), json!(owned(ty).len()));
        }
        let skin_ids: HashSet<i64> = skins
            .as_array()
            .map(|s| {
                s.iter()
                    .filter(|x| x["ownership"]["owned"] == true)
                    .filter_map(|x| x["id"].as_i64())
                    .collect()
            })
            .unwrap_or_default();
        if !skin_ids.is_empty() {
            let chromas = owned("CHAMPION_SKIN")
                .into_iter()
                .filter_map(|x| x["itemId"].as_i64())
                .filter(|id| !skin_ids.contains(id))
                .count();
            out.insert("chroma".into(), json!(chromas));
        }
    }
    if let Some(n) = perks["ownedPageCount"].as_i64() {
        out.insert("runes".into(), json!(n));
    }
    (!out.is_empty()).then(|| Value::Object(out))
}

// ---------- rarities (the client's game data) ----------

/// Rarity of skins, chromas, ward skins and icons, from the client's own game data. Riot's ladder:
/// 0 none, 1 Rare, 2 Epic, 3 Legendary, 4 Mythic, 5 Ultimate, 6 Exalted, 7 Transcendent – skins name
/// it ("kEpic"), the others give the number (checked against the skins, 25.11.2026).
#[derive(Default)]
pub struct GameData {
    pub patchline: String,
    pub at: i64,
    pub skin: HashMap<i64, u8>,
    pub skin_info: HashMap<i64, (String, String)>,
    /// skins no longer sold ("isLegacy") – a mark of its own, apart from the rarity
    pub skin_legacy: HashSet<i64>,
    pub chroma: HashMap<i64, u8>,
    pub ward: HashMap<i64, u8>,
    pub icon: HashMap<i64, u8>,
    /// name and picture of ward skins and emotes (the Overview's showcase)
    pub ward_info: HashMap<i64, (String, String)>,
    pub emote_info: HashMap<i64, (String, String)>,
}
pub fn rarity_of_name(s: &str) -> u8 {
    match s {
        "kRare" => 1,
        "kEpic" => 2,
        "kLegendary" => 3,
        "kMythic" => 4,
        "kUltimate" => 5,
        "kExalted" => 6,
        "kTranscendent" => 7,
        _ => 0,
    }
}
fn rarity_num(v: &Value) -> u8 {
    let list = v["rarities"].as_array();
    let pick = list
        .and_then(|l| l.iter().find(|r| r["region"] == "riot").or(l.first()))
        .and_then(|r| r["rarity"].as_u64())
        .unwrap_or(0);
    pick.min(7) as u8
}
/// skins.json / ward-skins.json / summoner-icons.json / summoner-emotes.json → the maps
pub fn game_data_of(skins: &Value, wards: &Value, icons: &Value, emotes: &Value) -> GameData {
    let mut g = GameData::default();
    let list: Vec<&Value> = match skins {
        Value::Object(o) => o.values().collect(),
        Value::Array(a) => a.iter().collect(),
        _ => vec![],
    };
    for s in list {
        let Some(id) = s["id"].as_i64() else { continue };
        if s["isBase"] != true {
            g.skin
                .insert(id, rarity_of_name(s["rarity"].as_str().unwrap_or("")));
            if s["isLegacy"] == true {
                g.skin_legacy.insert(id);
            }
            g.skin_info.insert(
                id,
                (
                    s["name"].as_str().unwrap_or("").to_string(),
                    s["tilePath"].as_str().unwrap_or("").to_string(),
                ),
            );
        }
        for c in s["chromas"].as_array().into_iter().flatten() {
            if let Some(cid) = c["id"].as_i64() {
                g.chroma.insert(cid, rarity_num(c));
            }
        }
    }
    for w in wards.as_array().into_iter().flatten() {
        if let Some(id) = w["id"].as_i64() {
            g.ward.insert(id, rarity_num(w));
            let path = w["wardImagePath"].as_str().unwrap_or("");
            if !path.is_empty() {
                g.ward_info.insert(
                    id,
                    (
                        w["name"].as_str().unwrap_or("").to_string(),
                        path.to_string(),
                    ),
                );
            }
        }
    }
    for e in emotes.as_array().into_iter().flatten() {
        let (Some(id), Some(path)) = (e["id"].as_i64(), e["inventoryIcon"].as_str()) else {
            continue;
        };
        if id > 0 && !path.is_empty() {
            g.emote_info.insert(
                id,
                (
                    e["name"].as_str().unwrap_or("").to_string(),
                    path.to_string(),
                ),
            );
        }
    }
    for i in icons.as_array().into_iter().flatten() {
        if let Some(id) = i["id"].as_i64() {
            g.icon.insert(id, rarity_num(i));
        }
    }
    g
}
static GAME_DATA: Mutex<Option<std::sync::Arc<GameData>>> = Mutex::new(None);
/// No window (only the tray): the game data (about 1 MB, and a big skins.json to parse) is let go
/// and not read – the collection's rarities keep their last count until the window is open again.
static TRAY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn set_tray(on: bool) {
    let was = TRAY.swap(on, std::sync::atomic::Ordering::Relaxed);
    if on && !was {
        *GAME_DATA.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}
/// The game data of the running client (once per patchline, again after 12 hours).
pub async fn game_data() -> Option<std::sync::Arc<GameData>> {
    if TRAY.load(std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    let pl = patchline().to_string();
    if let Some(g) = GAME_DATA.lock().unwrap().clone() {
        if g.patchline == pl && now_ms() - g.at < 12 * 3600 * 1000 {
            return Some(g);
        }
    }
    let (s, w, i, e) = tokio::join!(
        lcu("/lol-game-data/assets/v1/skins.json", 15000, "GET"),
        lcu("/lol-game-data/assets/v1/ward-skins.json", 10000, "GET"),
        lcu("/lol-game-data/assets/v1/summoner-icons.json", 15000, "GET"),
        lcu(
            "/lol-game-data/assets/v1/summoner-emotes.json",
            10000,
            "GET"
        ),
    );
    let s = s?;
    let mut g = game_data_of(
        &s,
        w.as_ref().unwrap_or(&Value::Null),
        i.as_ref().unwrap_or(&Value::Null),
        e.as_ref().unwrap_or(&Value::Null),
    );
    if g.skin.is_empty() {
        return None;
    }
    g.patchline = pl;
    g.at = now_ms();
    let g = std::sync::Arc::new(g);
    *GAME_DATA.lock().unwrap() = Some(g.clone());
    Some(g)
}
/// Owned items by rarity: { skin: [8], chroma: [8], ward: [8], icon: [8] } (index = rarity).
/// skins: the owned skin ids of skins-minimal when there are any – the same skins the collection
/// counts (on PBE the inventory lists many more as owned); else the inventory's.
pub fn rarities_of(inv: &Value, g: &GameData, skins: &[i64]) -> Value {
    let mut out = Obj::new();
    let items = inv.as_array().map(|a| a.as_slice()).unwrap_or(&[]);
    let owned = |ty: &str| -> Vec<i64> {
        items
            .iter()
            .filter(|x| x["inventoryType"] == ty && x["owned"] == true)
            .filter_map(|x| x["itemId"].as_i64())
            .collect()
    };
    let count = |ids: &[i64], map: &HashMap<i64, u8>| -> Option<Value> {
        let mut n = [0u32; 8];
        let mut any = false;
        for id in ids {
            if let Some(r) = map.get(id) {
                n[*r as usize] += 1;
                any = true;
            }
        }
        any.then(|| json!(n))
    };
    let all_skins = owned("CHAMPION_SKIN");
    let skin_ids = if skins.is_empty() {
        all_skins.clone()
    } else {
        skins.to_vec()
    };
    let legacy = skin_ids
        .iter()
        .filter(|id| g.skin_legacy.contains(id))
        .count();
    if skin_ids.iter().any(|id| g.skin.contains_key(id)) {
        out.insert("skinLegacy".into(), json!(legacy));
    }
    for (k, ids, map) in [
        ("skin", &skin_ids, &g.skin),
        ("chroma", &all_skins, &g.chroma),
        ("ward", &owned("WARD_SKIN"), &g.ward),
        ("icon", &owned("SUMMONER_ICON"), &g.icon),
    ] {
        if let Some(v) = count(ids, map) {
            out.insert(k.into(), v);
        }
    }
    Value::Object(out)
}

/// The collection's skins ([id, name, picture]) get [rarity, legacy 0/1, the year they were got]
/// added – the showcase's filters. The year from the inventory's purchase date (0: unknown).
pub fn skin_meta(skins: &mut Value, inv: &Value, g: &GameData) {
    let got: HashMap<i64, i64> = inv
        .as_array()
        .into_iter()
        .flatten()
        .filter(|x| x["inventoryType"] == "CHAMPION_SKIN")
        .filter_map(|x| {
            let id = x["itemId"].as_i64()?;
            let y = x["purchaseDate"].as_str()?.get(0..4)?.parse::<i64>().ok()?;
            Some((id, y))
        })
        .collect();
    for e in skins.as_array_mut().into_iter().flatten() {
        let Some(a) = e.as_array_mut() else { continue };
        let Some(id) = a.first().and_then(Value::as_i64) else {
            continue;
        };
        a.truncate(3);
        while a.len() < 3 {
            a.push(json!(""));
        }
        a.push(json!(g.skin.get(&id).copied().unwrap_or(0)));
        a.push(json!(u8::from(g.skin_legacy.contains(&id))));
        a.push(json!(got.get(&id).copied().unwrap_or(0)));
    }
}

/// What the Overview's showcase can show: the owned summoner icons (ids – their picture is known by
/// the id), ward skins and emotes ([id, name, picture], from the client's game data; without it
/// only the icons). Each list only when the inventory has any.
pub fn showcase_items_of(inv: &Value, g: Option<&GameData>) -> Obj {
    let items = inv.as_array().map(|a| a.as_slice()).unwrap_or(&[]);
    let owned = |ty: &str| -> Vec<i64> {
        let mut ids: Vec<i64> = items
            .iter()
            .filter(|x| x["inventoryType"] == ty && x["owned"] == true)
            .filter_map(|x| x["itemId"].as_i64())
            .collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    };
    let mut out = Obj::new();
    let icons = owned("SUMMONER_ICON");
    if !icons.is_empty() {
        out.insert("icons".into(), json!(icons));
    }
    if let Some(g) = g {
        for (key, ty, info) in [
            ("wards", "WARD_SKIN", &g.ward_info),
            ("emotes", "EMOTE", &g.emote_info),
        ] {
            let list: Vec<Value> = owned(ty)
                .into_iter()
                .filter_map(|id| info.get(&id).map(|(n, t)| json!([id, n, t])))
                .collect();
            if !list.is_empty() {
                out.insert(key.into(), json!(list));
            }
        }
    }
    out
}

/// Since when the account exists ("2010-10-23"): Riot names no date, but the oldest champion, skin or
/// icon it got is from the first days. None: the inventory isn't there yet.
pub fn since_of(inv: &Value) -> Option<String> {
    inv.as_array()
        .into_iter()
        .flatten()
        .filter(|x| x["owned"] == true)
        .filter_map(|x| x["purchaseDate"].as_str())
        .filter_map(|d| d.get(0..8))
        // League came out in 2009; anything before is a placeholder
        .filter(|d| d.bytes().all(|b| b.is_ascii_digit()) && *d >= "20090101")
        .min()
        .map(|d| format!("{}-{}-{}", &d[0..4], &d[4..6], &d[6..8]))
}

/// The owned champions (ids) of the inventory – the second source when champions-minimal is empty.
pub fn champs_of_inventory(inv: &Value) -> Vec<Value> {
    let mut ids: Vec<i64> = inv
        .as_array()
        .into_iter()
        .flatten()
        .filter(|x| x["inventoryType"] == "CHAMPION" && x["owned"] == true)
        .filter_map(|x| x["itemId"].as_i64())
        .filter(|id| *id > 0 && *id < 10_000)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids.into_iter().map(|i| json!(i)).collect()
}

/// The client's mastery list -> { at, champs: { "<champion id>": [points, level] } }.
/// An empty list means "not loaded yet" (every account that played has points): None.
pub fn mastery_of(list: &[Value]) -> Option<Value> {
    let champs: Obj = list
        .iter()
        .filter(|x| {
            let id = num_of(x.get("championId"));
            id > 0.0 && id < 10_000.0
        })
        .map(|x| {
            (
                (num_of(x.get("championId")) as i64).to_string(),
                json!([
                    num_of(x.get("championPoints")) as i64,
                    num_of(x.get("championLevel")) as i64
                ]),
            )
        })
        .collect();
    (!champs.is_empty()).then(|| json!({ "at": now_ms(), "champs": champs }))
}

/// Real champions only: the client also lists copies for special modes (ids from 60000 on).
fn real_champ(x: &Value) -> bool {
    let id = num_of(x.get("id"));
    id > 0.0 && id < 10_000.0
}
/// Real skins only (not the base skin, not the copies of special-mode champions: id = champion * 1000 + n).
fn real_skin(x: &Value) -> bool {
    x["isBase"] != true && num_of(x.get("id")) < 10_000_000.0
}

/// The inventory types counted on the collection page, in one request.
const INVENTORY_COUNTED: &str = "/lol-inventory/v1/inventory?inventoryTypes=%5B%22WARD_SKIN%22,%22CHAMPION_SKIN%22,%22SUMMONER_ICON%22,%22EMOTE%22,%22NEXUS_FINISHER%22,%22CHAMPION%22%5D";

/// Everything only the signed-in account can see about itself ("_coll": the collection, which
/// main.rs keeps outside the profile).
pub async fn profile_data(me: &Obj) -> Obj {
    let mut p_coll: Option<Value> = None;
    let sid = me
        .get("summonerId")
        .map(|v| v.to_string())
        .unwrap_or_default();
    let (u_champs, u_skins) = (
        format!("/lol-champions/v1/inventories/{sid}/champions-minimal"),
        format!("/lol-champions/v1/inventories/{sid}/skins-minimal"),
    );
    let (wallet, honor, mastery, score, champs, skins, loot, inv, perks) = tokio::join!(
        get("/lol-inventory/v1/wallet?currencyTypes=%5B%22RP%22,%22lol_blue_essence%22%5D"),
        get("/lol-honor-v2/v1/profile"),
        lcu(
            "/lol-champion-mastery/v1/local-player/champion-mastery",
            6000,
            "GET"
        ),
        get("/lol-champion-mastery/v1/local-player/champion-mastery-score"),
        lcu(&u_champs, 6000, "GET"),
        lcu(&u_skins, 6000, "GET"),
        lcu("/lol-loot/v1/player-loot", 6000, "GET"),
        lcu(INVENTORY_COUNTED, 8000, "GET"),
        get("/lol-perks/v1/inventory"),
    );
    // what the account owns, for the collection page (kept apart from the profile: it's long)
    if champs.is_some() || skins.is_some() || loot.is_some() {
        p_coll = Some(collection_of(
            champs.as_ref().unwrap_or(&Value::Null),
            skins.as_ref().unwrap_or(&Value::Null),
            loot.as_ref().unwrap_or(&Value::Null),
        ));
    }
    // right after a login champions-minimal is sometimes still empty: the inventory knows them too
    let inv_champs = champs_of_inventory(inv.as_ref().unwrap_or(&Value::Null));
    if !inv_champs.is_empty() {
        let c = p_coll.get_or_insert_with(|| json!({ "at": now_ms() }));
        if c.get("champs").is_none() {
            c["champs"] = json!(inv_champs);
        }
    }
    if let Some(d) = since_of(inv.as_ref().unwrap_or(&Value::Null)) {
        p_coll.get_or_insert_with(|| json!({}))["since"] = json!(d);
    }
    let gd_now = game_data().await;
    let show = showcase_items_of(inv.as_ref().unwrap_or(&Value::Null), gd_now.as_deref());
    if !show.is_empty() {
        let c = p_coll.get_or_insert_with(|| json!({ "at": now_ms() }));
        for (k, v) in show {
            c[k.as_str()] = v;
        }
    }
    let mut counts = counts_of(
        inv.as_ref().unwrap_or(&Value::Null),
        perks.as_ref().unwrap_or(&Value::Null),
        skins.as_ref().unwrap_or(&Value::Null),
    );
    // by rarity, from the client's game data; and the skins list when skins-minimal was empty
    if let (Some(inv), Some(gd)) = (
        inv.as_ref()
            .filter(|i| i.as_array().is_some_and(|a| !a.is_empty())),
        gd_now,
    ) {
        if let Some(c) = counts.as_mut().and_then(Value::as_object_mut) {
            let owned_skins: Vec<i64> = skins
                .as_ref()
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter(|x| x["ownership"]["owned"] == true && real_skin(x))
                .filter_map(|x| x["id"].as_i64())
                .collect();
            c.insert("rar".into(), rarities_of(inv, &gd, &owned_skins));
        }
        let c = p_coll.get_or_insert_with(|| json!({ "at": now_ms() }));
        if c.get("skins").is_none() {
            let list: Vec<Value> = inv
                .as_array()
                .into_iter()
                .flatten()
                .filter(|x| x["inventoryType"] == "CHAMPION_SKIN" && x["owned"] == true)
                .filter_map(|x| x["itemId"].as_i64())
                .filter_map(|id| gd.skin_info.get(&id).map(|(n, t)| json!([id, n, t])))
                .collect();
            if !list.is_empty() {
                c["skins"] = json!(list);
            }
        }
        if let Some(sk) = c.get_mut("skins") {
            skin_meta(sk, inv, &gd);
        }
    }
    if let Some(n) = counts {
        p_coll.get_or_insert_with(|| json!({}))["counts"] = n;
    }
    let mut p = Obj::new();
    p.insert("at".into(), json!(now_ms()));
    if let Some(w) = wallet.filter(Value::is_object) {
        p.insert("be".into(), w["lol_blue_essence"].clone());
        p.insert("rp".into(), w["RP"].clone());
    }
    if let Some(h) = honor.filter(Value::is_object) {
        p.insert("honor".into(), h["honorLevel"].clone());
    }
    if let Some(s) = score.filter(Value::is_number) {
        p.insert("masteryScore".into(), s);
    }
    if let Some(Value::Array(m)) = mastery {
        // every champion's points and level, kept on the account ("mast") for the mastery page
        if let Some(mast) = mastery_of(&m) {
            p.insert("_mast".into(), mast);
        }
        p.insert("masteryChamps".into(), json!(m.len()));
        let mut m = m;
        m.sort_by(|a, b| {
            num_of(b.get("championPoints")).total_cmp(&num_of(a.get("championPoints")))
        });
        p.insert("topMastery".into(), Value::Array(m.iter().take(3).map(|x| json!({ "id": x["championId"], "level": x["championLevel"], "points": x["championPoints"] })).collect()));
    }
    if let Some(Value::Array(c)) = champs {
        let real: Vec<&Value> = c.iter().filter(|x| real_champ(x)).collect();
        p.insert(
            "champs".into(),
            json!(real
                .iter()
                .filter(|x| x["ownership"]["owned"] == true)
                .count()),
        );
        p.insert("champsTotal".into(), json!(real.len()));
    }
    if let Some(Value::Array(s)) = skins {
        p.insert(
            "skins".into(),
            json!(s
                .iter()
                .filter(|x| real_skin(x) && x["ownership"]["owned"] == true)
                .count()),
        );
    }
    // what waits in the loot: chests, keys, key fragments, and what runs out (the tile warns)
    if let Some(l) = loot.as_ref().filter(|l| l.is_array()) {
        p.insert("loot".into(), loot_todo(l));
    }
    if let Some(c) = p_coll {
        p.insert("_coll".into(), c);
    }
    p
}

/// The loot's to-dos: unopened chests, keys and key fragments, and every item that runs out
/// ([name, until ms, count] – event tokens and the like; items without an end have expiryTime -1).
pub fn loot_todo(loot: &Value) -> Value {
    let (mut chests, mut keys, mut frags) = (0, 0, 0);
    let mut exp: Vec<Value> = Vec::new();
    for x in loot.as_array().into_iter().flatten() {
        let n = x["count"].as_i64().unwrap_or(0);
        if n <= 0 {
            continue;
        }
        let id = x["lootId"].as_str().unwrap_or("");
        match (x["type"].as_str().unwrap_or(""), id) {
            ("CHEST", _) if !id.contains("generic") => chests += n,
            (_, "MATERIAL_key") => keys += n,
            (_, "MATERIAL_key_fragment") => frags += n,
            _ => {}
        }
        // an end in seconds or in ms
        let until = match x["expiryTime"].as_i64().unwrap_or(-1) {
            e if e <= 0 => continue,
            e if e < 100_000_000_000 => e * 1000,
            e => e,
        };
        let name = [&x["localizedName"], &x["itemDesc"], &x["lootName"]]
            .into_iter()
            .find_map(|v| v.as_str().filter(|s| !s.is_empty()))
            .unwrap_or(id);
        exp.push(json!([name, until, n]));
    }
    exp.sort_by_key(|e| e[1].as_i64().unwrap_or(0));
    json!({ "chests": chests, "keys": keys, "frags": frags, "exp": exp })
}

/// Only real penalties: LeaverBuster, bans, suspensions, lockouts, dodge timers, the low
/// priority queue. Everything else Riot puts in the same list (level, champions, lobby, a game
/// running, "Unknown", "GameVersionMissing" …) is not one.
pub fn is_penalty(code: &str) -> bool {
    const WORDS: [&str; 9] = [
        "leaver",
        "ban",
        "suspension",
        "lockout",
        "dodge",
        "penalty",
        "timed",
        "lowpriority",
        "ranked_restricted",
    ];
    let c = code.to_lowercase();
    WORDS.iter().any(|w| c.contains(w))
}
/// Answers the client gives while it can't really check (a game running, client still loading):
/// such a check says nothing about the account and must not replace the last good one.
pub fn is_transient(code: &str) -> bool {
    matches!(code, "Unknown" | "PlayerInGameRestriction") || code.starts_with("GameVersion")
}
/// Every penalty in Riot's queue check, across all queues, once per kind:
/// [{ code, until (ms, 0 = no end given), args }]
pub fn penalties_of(list: &[Value]) -> Vec<Value> {
    let mut out: Vec<Value> = vec![];
    for r in list
        .iter()
        .flat_map(|q| q["restrictions"].as_array().into_iter().flatten())
    {
        let code = r["restrictionCode"].as_str().unwrap_or("");
        if !is_penalty(code) {
            continue;
        }
        let until = r["expiredTimestamp"].as_i64().unwrap_or(0);
        match out.iter_mut().find(|p| p["code"] == code) {
            Some(p) => {
                if until > p["until"].as_i64().unwrap_or(0) {
                    p["until"] = json!(until);
                }
            }
            None => out.push(json!({ "code": code, "until": until, "args": if r["restrictionArgs"].is_object() { r["restrictionArgs"].clone() } else { json!({}) } })),
        }
    }
    out
}

/// The low priority queue as the profile's restriction view tells it (also without queueing):
/// "QUEUE_DELAY" with the wait per game (ms) and the games still to play. → (seconds per game,
/// games left); (0, None) = no such restriction. None when the client doesn't answer.
pub async fn restriction_view() -> Option<(i64, Option<i64>)> {
    let v = get("/lol-summoner-profiles/v1/get-restriction-view").await?;
    v.get("restrictions")?;
    Some(low_prio_of_restrictions(&v))
}
pub fn low_prio_of_restrictions(v: &Value) -> (i64, Option<i64>) {
    let Some(r) = v["restrictions"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|r| r["restrictionType"] == "QUEUE_DELAY")
    else {
        return (0, None);
    };
    let secs = (num_of(r.get("restrictionsMillis")) / 1000.0) as i64;
    let games: i64 = r["expirationData"]["redemptions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|x| {
            x["redemptionEventType"]
                .as_str()
                .is_some_and(|t| t.contains("GAME"))
        })
        .map(|x| num_of(x.get("redemptionCountRemaining")) as i64)
        .sum();
    (secs, (games > 0).then_some(games))
}

/// LeaverBuster messages the client keeps for the signed-in account (e.g. a low priority queue for
/// the next game, already before you queue). Their exact form isn't documented: only entries whose
/// type speaks of a penalty are taken.
/// The ranked notifications of the signed-in account: the LP of its recent games as the end screen
/// showed them (accounts::lp_note_of reads them). The list and the one of the last game.
pub async fn lp_notifications() -> Vec<Value> {
    let (list, cur) = tokio::join!(
        get("/lol-ranked/v1/notifications"),
        get("/lol-ranked/v1/current-lp-change-notification")
    );
    let mut out = match list {
        Some(Value::Array(l)) => l,
        _ => vec![],
    };
    if let Some(c) = cur.filter(Value::is_object) {
        out.push(c);
    }
    out
}
pub async fn leaver_notices() -> Vec<Value> {
    let Some(Value::Array(list)) = get("/lol-leaver-buster/v1/notifications").await else {
        return vec![];
    };
    leaver_notices_of(&list)
}
pub fn leaver_notices_of(list: &[Value]) -> Vec<Value> {
    let mut out: Vec<Value> = vec![];
    for n in list {
        let ty = n["type"]
            .as_str()
            .or(n["notificationType"].as_str())
            .unwrap_or("");
        let low = ty.to_lowercase();
        if ![
            "prio", "queue", "leaver", "lock", "tainted", "punish", "penalty",
        ]
        .iter()
        .any(|w| low.contains(w))
        {
            continue;
        }
        let code = format!(
            "LeaverBuster{}",
            ty.chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .collect::<String>()
        );
        if !out.iter().any(|p| p["code"] == code) {
            // games still under the penalty ("punishedGamesRemaining" and the like)
            let games = n.as_object().and_then(|o| {
                o.iter()
                    .find(|(k, v)| {
                        k.to_lowercase().contains("games") && v.as_i64().is_some_and(|g| g > 0)
                    })
                    .and_then(|(_, v)| v.as_i64())
            });
            out.push(match games {
                Some(g) => json!({ "code": code, "until": 0, "games": g }),
                None => json!({ "code": code, "until": 0 }),
            });
        }
    }
    out
}

/// Waiting times the client gives when you try to queue: the low priority queue (LeaverBuster,
/// "wait N minutes before you can queue") and lockouts such as the dodge timer.
/// -> [{ code, until }] (until = now + the seconds left)
pub fn queue_waits(search: &Value, now: i64, me: &str) -> Vec<Value> {
    let mut out = vec![];
    let lp = &search["lowPriorityData"];
    let secs = lp["penaltyTimeRemaining"].as_f64().unwrap_or(0.0);
    if secs > 0.0 && low_prio_mine(search, me) {
        out.push(json!({ "code": "LowPriorityQueue", "until": now + (secs * 1000.0) as i64, "total": lp["penaltyTime"].as_f64().unwrap_or(0.0) as i64 }));
    }
    for e in search["errors"].as_array().into_iter().flatten() {
        let secs = e["penaltyTimeRemaining"].as_f64().unwrap_or(0.0);
        if secs > 0.0 && names_me(&e["penalizedSummonerId"], me) {
            out.push(json!({ "code": e["errorType"].as_str().unwrap_or("QueueLockout"), "until": now + (secs * 1000.0) as i64 }));
        }
    }
    out
}
/// The wait per game of a low priority queue (seconds), 0 = none. It stays in the search for the
/// whole queue, also after this game's wait has run out. The party waits for one member's low
/// priority: only the account the search names counts (recorded 2026-12-10: a party member's wait
/// was put on the signed-in account).
pub fn low_prio_secs(search: &Value, me: &str) -> i64 {
    if !low_prio_mine(search, me) {
        return 0;
    }
    search["lowPriorityData"]["penaltyTime"]
        .as_f64()
        .unwrap_or(0.0) as i64
}
/// The search's low priority is the signed-in account's: it names it, or names nobody (alone).
fn low_prio_mine(search: &Value, me: &str) -> bool {
    match search["lowPriorityData"]["penalizedSummonerIds"].as_array() {
        Some(l) if !l.is_empty() => l.iter().any(|v| names_me(v, me)),
        _ => true,
    }
}
/// A summoner id (number or text) that is the signed-in one; none given counts as the own.
fn names_me(v: &Value, me: &str) -> bool {
    let id = match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => return true,
    };
    id.is_empty() || me.is_empty() || id == me
}
/// -> (waits, low priority seconds per game; None = no search running)
pub async fn queue_wait_now() -> (Vec<Value>, Option<i64>) {
    let (search, me) = tokio::join!(
        lcu("/lol-matchmaking/v1/search", 2000, "GET"),
        lcu("/lol-summoner/v1/current-summoner", 2000, "GET"),
    );
    let me = me.map(|m| match &m["summonerId"] {
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        _ => String::new(),
    });
    let me = me.unwrap_or_default();
    match search {
        Some(s) if s.is_object() => (queue_waits(&s, now_ms(), &me), Some(low_prio_secs(&s, &me))),
        _ => (vec![], None),
    }
}

/// Riot's own answer whether the signed-in account may queue ranked, plus every penalty in it.
pub async fn ranked_eligibility() -> Option<(Value, Vec<Value>)> {
    let list = lcu("/lol-lobby/v2/eligibility/self", 5000, "POST").await?;
    let list = list.as_array()?;
    let codes = list
        .iter()
        .flat_map(|q| q["restrictions"].as_array().into_iter().flatten())
        .filter_map(|r| r["restrictionCode"].as_str());
    if codes.clone().any(is_transient) {
        return None;
    }
    let one = |id: i64| -> Value {
        let Some(q) = list.iter().find(|x| x["queueId"].as_i64() == Some(id)) else {
            return Value::Null;
        };
        // "Team…" reasons are about the current lobby, not the account
        let reasons: Vec<Value> = q["restrictions"].as_array().into_iter().flatten()
            .filter(|r| !r["restrictionCode"].as_str().unwrap_or("").starts_with("Team"))
            .map(|r| json!({ "code": r["restrictionCode"], "args": if r["restrictionArgs"].is_null() { json!({}) } else { r["restrictionArgs"].clone() },
                "until": if r["expiredTimestamp"].is_null() { json!(0) } else { r["expiredTimestamp"].clone() } }))
            .collect();
        json!({ "ok": q["eligible"] == true || reasons.is_empty(), "reasons": reasons })
    };
    Some((
        json!({ "at": now_ms(), "solo": one(420), "flex": one(440), "r5": one(710), "classic": one(4310) }),
        penalties_of(list),
    ))
}

pub async fn accept_ready_check() -> bool {
    let Some(rc) = lcu("/lol-matchmaking/v1/ready-check", 2000, "GET").await else {
        return false;
    };
    if rc["state"] != "InProgress" || rc["playerResponse"] != "None" {
        return false;
    }
    lcu("/lol-matchmaking/v1/ready-check/accept", 3000, "POST")
        .await
        .is_some()
}

/// Seconds the running game has been on, from the game's own Live Client Data API (port 2999).
/// None while there is no game window answering yet (loading screen) or no game at all.
pub async fn live_game_time() -> Option<f64> {
    if offline_test() {
        return None;
    }
    let r = local_client()
        .get("https://127.0.0.1:2999/liveclientdata/gamestats")
        .timeout(Duration::from_millis(800))
        .send()
        .await
        .ok()?;
    if !r.status().is_success() {
        return None;
    }
    let t = r.text().await.ok()?;
    serde_json::from_str::<Value>(&t).ok()?["gameTime"].as_f64()
}
/// One answer of the game's Live Client Data API (port 2999), None while no game answers.
/// Answers are kept 400 ms: several overlays ask for the same within a moment, the game answers once.
pub async fn live_client(path: &str) -> Option<Value> {
    use std::sync::Mutex;
    static KEPT: Mutex<Option<std::collections::HashMap<String, (i64, Value)>>> = Mutex::new(None);
    if offline_test() {
        return None;
    }
    if let Some((at, v)) = KEPT
        .lock()
        .ok()?
        .get_or_insert_with(Default::default)
        .get(path)
    {
        if crate::now_ms() - at < 400 {
            return Some(v.clone());
        }
    }
    let v = live_client_now(path).await?;
    KEPT.lock()
        .ok()?
        .get_or_insert_with(Default::default)
        .insert(path.to_string(), (crate::now_ms(), v.clone()));
    Some(v)
}

async fn live_client_now(path: &str) -> Option<Value> {
    let r = local_client()
        .get(format!("https://127.0.0.1:2999{path}"))
        .timeout(Duration::from_millis(800))
        .send()
        .await
        .ok()?;
    if !r.status().is_success() {
        return None;
    }
    let text = r.text().await.ok()?;
    crate::perf::timed("game answers", || serde_json::from_str(&text).ok())
}
/// A player's name in the game's answers: the Riot ID ("Name#TAG"), on older games the summoner name.
pub fn player_id(p: &Value) -> Option<&str> {
    p["riotId"].as_str().or(p["summonerName"].as_str())
}

/// The own player in the game's player list ("/liveclientdata/playerlist"): team, champion, items,
/// whether dead.
pub async fn live_me() -> Option<Value> {
    let me = live_client("/liveclientdata/activeplayername").await?;
    let me = me.as_str()?;
    live_client("/liveclientdata/playerlist")
        .await?
        .as_array()?
        .iter()
        .find(|p| player_id(p) == Some(me))
        .cloned()
}

/// The game has really started – past the loading screen: the game's own "GameStart" event (the
/// loading screen already answers with a game time). Without the events: a game time past a minute.
pub async fn live_game_started() -> bool {
    if offline_test() {
        return false;
    }
    let ev = async {
        let r = local_client()
            .get("https://127.0.0.1:2999/liveclientdata/eventdata")
            .timeout(Duration::from_millis(800))
            .send()
            .await
            .ok()?;
        if !r.status().is_success() {
            return None;
        }
        serde_json::from_str::<Value>(&r.text().await.ok()?).ok()
    }
    .await;
    if let Some(list) = ev.as_ref().and_then(|v| v["Events"].as_array()) {
        return game_start_in(list);
    }
    live_game_time().await.is_some_and(|t| t > 60.0)
}
/// A "GameStart" among the game's events – or any later one (should a list come without its beginning).
pub fn game_start_in(events: &[Value]) -> bool {
    events
        .iter()
        .any(|e| e["EventName"] == "GameStart" || e["EventTime"].as_f64().is_some_and(|t| t > 20.0))
}
/// Another player's mastery: { "<champion id>": points } (the client tells it for any player).
pub async fn mastery_points_of(puuid: &str) -> Option<Value> {
    let list = lcu(
        &format!("/lol-champion-mastery/v1/{puuid}/champion-mastery"),
        6000,
        "GET",
    )
    .await?;
    let m: crate::accounts::Obj = list
        .as_array()?
        .iter()
        .filter_map(|x| {
            let id = x["championId"].as_i64().filter(|i| *i > 0 && *i < 10_000)?;
            Some((id.to_string(), x["championPoints"].clone()))
        })
        .collect();
    Some(Value::Object(m))
}

pub async fn gameflow_phase() -> Option<String> {
    lcu("/lol-gameflow/v1/gameflow-phase", 2000, "GET")
        .await
        .and_then(|v| v.as_str().map(String::from))
}

/// Leave lobby / queue before switching: otherwise the old lobby often "sticks".
pub async fn leave_lobby() -> bool {
    let phase = gameflow_phase().await.unwrap_or_default();
    if !["Lobby", "Matchmaking", "ReadyCheck"].contains(&phase.as_str()) {
        return false;
    }
    if phase != "Lobby" {
        lcu("/lol-lobby/v2/lobby/matchmaking/search", 3000, "DELETE").await;
    }
    lcu("/lol-lobby/v2/lobby", 3000, "DELETE").await;
    true
}

// ---------- match history ----------

const NORMAL_SR_QUEUES: [i64; 4] = [400, 430, 480, 490];
const RANKED_QUEUE_IDS: [i64; 4] = [420, 440, 710, 4310];

pub struct HistorySummary {
    pub last_played: Option<i64>,
    pub list: Vec<Value>,
    pub ranked: Vec<Value>,
    pub normals: Value,
}

/// The match list -> last played, ranked games, normal-games count.
pub fn summarize_games(games: &[Value], now: i64) -> HistorySummary {
    let q = |g: &Value| g["queueId"].as_i64().unwrap_or(0);
    let key = |id: i64| match id {
        420 => Some("solo"),
        440 => Some("flex"),
        710 => Some("r5"),
        4310 => Some("classic"),
        _ => None,
    };
    let ranked = games
        .iter()
        .filter(|g| key(q(g)).is_some())
        .map(|g| {
            let p = &g["participants"][0];
            json!({ "id": g["gameId"], "t": g["gameCreation"], "q": key(q(g)),
                "win": p["stats"]["win"] == true, "champ": p["championId"] })
        })
        .collect();
    HistorySummary {
        last_played: games
            .iter()
            .map(|g| g["gameCreation"].as_i64().unwrap_or(0))
            .max(),
        list: games
            .iter()
            .map(|g| json!({ "id": g["gameId"], "t": g["gameCreation"], "q": g["queueId"] }))
            .collect(),
        ranked,
        normals: json!({
            "count": games.iter().filter(|g| NORMAL_SR_QUEUES.contains(&q(g))).count(),
            "hasRanked": games.iter().any(|g| RANKED_QUEUE_IDS.contains(&q(g))),
            "sample": games.len(), "at": now,
        }),
    }
}
async fn match_page(puuid: &str, beg: usize, end: usize, timeout: u64) -> Option<Vec<Value>> {
    let mh = lcu(
        &format!(
            "/lol-match-history/v1/products/lol/{}/matches?begIndex={beg}&endIndex={end}",
            enc(puuid)
        ),
        timeout,
        "GET",
    )
    .await?;
    mh["games"]["games"].as_array().cloned()
}
/// The League client hands out one page per player and client session: the FIRST request decides
/// its size (later ones get the same answer, whatever range they ask for – checked 25.11.2026 and
/// 27.11.2026). At most 200 games come back (0–199; asking for more still gives 200). The first time
/// it takes about 1.5 s for 20 games, 4 s for 50, 8.6 s for 100, 12 s for 200 – and the client
/// reads ONE list at a time: four asked at once come after 12, 25, 38 and 50 s, and every game asked
/// meanwhile waits for the list (measured 27.11.2026 with tools/lcu-speed.js). So the own accounts
/// ask for all 200 at once; Live asks for fewer during a game (SCOUT_LIST_IN_GAME in main.rs).
pub const HISTORY_MAX: usize = 200;
pub async fn history_summary(puuid: &str) -> Option<HistorySummary> {
    Some(summarize_games(
        &match_page(puuid, 0, HISTORY_MAX - 1, 30_000).await?,
        now_ms(),
    ))
}
/// A player's whole match list as the client sends it (each game with that player's own numbers):
/// the 200 newest (see HISTORY_MAX).
pub async fn match_games(puuid: &str) -> Option<Vec<Value>> {
    match_games_n(puuid, HISTORY_MAX).await
}
/// The n newest (n ≤ 200; see HISTORY_MAX – whatever is asked first stays the size for this player
/// until League restarts). A long timeout: the client reads one list after the other.
pub async fn match_games_n(puuid: &str, n: usize) -> Option<Vec<Value>> {
    match_page(puuid, 0, n.clamp(1, HISTORY_MAX) - 1, 60_000).await
}
/// A player's match list -> [{ id, t, q }] (see HISTORY_MAX: the first request per client session
/// sets how many games every later one gets).
pub async fn match_list(puuid: &str, beg: usize, end: usize) -> Option<Vec<Value>> {
    let g = match_page(puuid, beg, end, if end - beg > 50 { 30_000 } else { 8000 }).await?;
    Some(
        g.iter()
            .map(|g| json!({ "id": g["gameId"], "t": g["gameCreation"], "q": g["queueId"] }))
            .collect(),
    )
}

// ---------- session files ----------

fn read_dir(dir: &Path, base: &Path, out: &mut BTreeMap<String, String>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            read_dir(&p, base, out);
        } else if let Ok(b) = std::fs::read(&p) {
            let rel = p
                .strip_prefix(base)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('/', "\\");
            out.insert(rel, B64.encode(b));
        }
    }
}
pub fn capture_session() -> Option<String> {
    let mut files = BTreeMap::new();
    read_dir(&rc_data(), &rc_data(), &mut files);
    (!files.is_empty()).then(|| json!({ "v": 1, "files": files }).to_string())
}

/// The sign-in lying in the Riot Client's Data folder right now – told by the files alone, so it
/// also works while the Riot Client is closed.
pub struct SignIn {
    pub json: String,
    /// a "Stay signed in" login: the client signs in with it by itself
    pub remembered: bool,
    /// the account it belongs to (None: the files don't say)
    pub owner: Option<String>,
}
pub fn sign_in_here() -> Option<SignIn> {
    let json = capture_session()?;
    Some(SignIn {
        remembered: session_persisted(&json),
        owner: session_owner(&json),
        json,
    })
}

/// The Riot Client's private settings inside a captured session.
fn private_settings(json: &str) -> Option<String> {
    let v = serde_json::from_str::<Value>(json).ok()?;
    let b = B64
        .decode(v["files"]["RiotGamesPrivateSettings.yaml"].as_str()?)
        .ok()?;
    Some(String::from_utf8_lossy(&b).into_owned())
}
/// One value of a YAML text by the path of its keys – nested blocks as the Riot Client writes them
/// (no lists, no values over several lines).
fn yaml_at<'a>(text: &'a str, path: &[&str]) -> Option<&'a str> {
    let mut open: Vec<(usize, &str)> = vec![];
    for line in text.lines() {
        let body = line.trim_start();
        let indent = line.len() - body.len();
        let Some((key, value)) = body.split_once(':') else {
            continue;
        };
        while open.last().is_some_and(|o| o.0 >= indent) {
            open.pop();
        }
        open.push((indent, key.trim_matches('"')));
        if open.iter().map(|o| o.1).eq(path.iter().copied()) {
            return Some(value.trim().trim_matches('"'));
        }
    }
    None
}
/// Since November 2026 the Riot Client keeps its sign-in here (before: riot-login → persist).
const SIGN_IN: [&str; 3] = ["psl", "authorization", "riot-client"];
fn sign_in_value<'a>(yaml: &'a str, key: &str) -> Option<&'a str> {
    let [a, b, c] = SIGN_IN;
    yaml_at(yaml, &[a, b, c, key]).filter(|v| !v.is_empty() && *v != "null" && *v != "~")
}
/// Whose sign-in a captured session is: the account id in its id token (the token also says it after
/// it ran out – the refresh token next to it is what signs in again).
pub fn session_owner(json: &str) -> Option<String> {
    let y = private_settings(json)?;
    let payload = sign_in_value(&y, "id_token")?.split('.').nth(1)?;
    let claims: Value = serde_json::from_slice(&B64_URL.decode(payload).ok()?).ok()?;
    claims["sub"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(String::from)
}

/// Does a captured session hold a remembered ("Stay signed in") login?
pub fn session_persisted(json: &str) -> bool {
    let Some(y) = private_settings(json) else {
        return false;
    };
    sign_in_value(&y, "refresh_token").is_some() || old_login_persisted(&y)
}
/// The same for Riot Clients before November 2026.
fn old_login_persisted(y: &str) -> bool {
    let Some(i) = y.find("riot-login:") else {
        return false;
    };
    let rest = &y[i + "riot-login:".len()..];
    let ws_len = rest.len() - rest.trim_start().len();
    let ws = &rest[..ws_len];
    // a line break followed by indentation, then "persist:"
    if !ws.trim_end_matches([' ', '\t']).contains('\n') || ws.ends_with('\n') {
        return false;
    }
    let Some(after) = rest[ws_len..].strip_prefix("persist:") else {
        return false;
    };
    let val = after.split_whitespace().next().unwrap_or("");
    !val.is_empty() && val != "null"
}

pub fn clear_session() {
    clear_dir(&rc_data());
}
fn clear_dir(d: &Path) {
    let _ = std::fs::remove_dir_all(d);
    let _ = std::fs::create_dir_all(d);
}
/// Puts a saved sign-in back into the Riot Client's Data folder. false: it couldn't (unreadable
/// snapshot, a file locked or not written) – the folder is emptied then, never left half-mixed.
pub fn restore_session(json: &str) -> bool {
    restore_session_into(&rc_data(), json)
}
fn restore_session_into(data: &Path, json: &str) -> bool {
    let Ok(v) = serde_json::from_str::<Value>(json) else {
        return false;
    };
    clear_dir(data);
    let mut ok = true;
    for (rel, b64) in v["files"].as_object().into_iter().flatten() {
        // only plain relative paths inside the Data folder (no "..", no drive or root)
        let rel_path = PathBuf::from(rel.replace('/', "\\"));
        if rel_path.as_os_str().is_empty()
            || !rel_path
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
        {
            continue;
        }
        let full = data.join(rel_path);
        let written = match (full.parent(), b64.as_str().and_then(|s| B64.decode(s).ok())) {
            (Some(dir), Some(b)) => {
                std::fs::create_dir_all(dir).is_ok() && std::fs::write(&full, b).is_ok()
            }
            _ => false,
        };
        ok &= written;
    }
    // the file that holds the remembered login must be there
    ok &= data.join("RiotGamesPrivateSettings.yaml").exists();
    if !ok {
        clear_dir(data);
    }
    ok
}
/// Is the Riot Client where the app would start it from?
pub fn riot_client_found() -> bool {
    Path::new(&riot_client_exe()).exists()
}

// ---------- processes ----------

/// Names of running Riot/League processes (one cheap system snapshot, no tasklist.exe).
pub fn running_riot_processes() -> Vec<String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    let mut out = vec![];
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        let mut e = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok {
            let len = e
                .szExeFile
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(e.szExeFile.len());
            let name = String::from_utf16_lossy(&e.szExeFile[..len]);
            if PROCESSES.iter().any(|p| p.eq_ignore_ascii_case(&name)) {
                out.push(name);
            }
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    out
}
pub fn league_running() -> bool {
    running_riot_processes().iter().any(|n| {
        n.eq_ignore_ascii_case("LeagueClient.exe") || n.eq_ignore_ascii_case("LeagueClientUx.exe")
    })
}

async fn taskkill(names: &[String]) {
    let mut cmd = tokio::process::Command::new("taskkill");
    cmd.args(["/F", "/T"]);
    for n in names {
        cmd.args(["/IM", n]);
    }
    cmd.creation_flags(CREATE_NO_WINDOW)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let _ = cmd.status().await;
}
/// Asks League and the Riot Client to quit by themselves. Only then does the Riot Client log out of
/// the chat – simply ended, the account stays online for its friends for minutes, next to the new one.
async fn quit_clients() {
    const QUIT: &str = "/process-control/v1/process/quit";
    let client_there = || {
        running_riot_processes()
            .iter()
            .any(|n| n.eq_ignore_ascii_case("RiotClientServices.exe"))
    };
    if !client_there() {
        return;
    }
    if league_running() {
        lcu(QUIT, 2000, "POST").await;
    }
    let start = Instant::now();
    let (mut asked, mut answered) = (false, start);
    loop {
        // asked again until it says yes (it may be busy with League's end)
        let r = if asked {
            rc_api("/process-control/v1/process", "GET").await
        } else {
            rc_api(QUIT, "POST").await
        };
        if r.up {
            answered = Instant::now();
            asked |= (200..300).contains(&r.status);
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
        if crate::ops::quit_over(
            client_there(),
            start.elapsed().as_millis() as i64,
            answered.elapsed().as_millis() as i64,
        ) {
            return;
        }
    }
}
/// Ends the Riot Client and League (only ever on the user's switch / tool click): asked first, and
/// what is still there after that is ended. A game that hangs on its way out can't be ended by
/// anyone (Vanguard guards it): Vanguard's service is restarted then, and the game goes by itself.
pub async fn close_clients() -> bool {
    quit_clients().await;
    let start = Instant::now();
    let mut vanguard = false;
    while start.elapsed() < Duration::from_secs(40) {
        let mut running = running_riot_processes();
        if running.is_empty() {
            return true;
        }
        let only_game = running
            .iter()
            .all(|n| n.eq_ignore_ascii_case("League of Legends.exe"));
        if only_game && !vanguard && start.elapsed() > Duration::from_secs(3) {
            vanguard = true;
            crate::log_error(
                "close",
                "the game could not be ended (hung on its way out) – Vanguard's service restarted",
            );
            restart_vanguard().await;
            continue;
        }
        running.sort();
        running.dedup();
        taskkill(&running).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        // with Vanguard restarted the game takes a while; only that one is waited for (20 s at most)
        if vanguard && only_game && start.elapsed() > Duration::from_secs(25) {
            break;
        }
    }
    false
}

/// League showed a Vanguard error at the last look (watcher.rs): the app offers to fix it.
static VANGUARD_BAD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn vanguard_bad() -> bool {
    VANGUARD_BAD.load(std::sync::atomic::Ordering::SeqCst)
}
/// true when it changed
pub fn set_vanguard_bad(bad: bool) -> bool {
    VANGUARD_BAD.swap(bad, std::sync::atomic::Ordering::SeqCst) != bad
}

/// Only League closed, the Riot Client stays (and signed in): asked first, ended after 15 s.
pub async fn quit_league() {
    lcu("/process-control/v1/process/quit", 3000, "POST").await;
    for _ in 0..30 {
        if !league_running() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    close_league_only().await;
}

/// League says Vanguard is not working ("VAN" errors, e.g. 193: it can't talk to Vanguard).
pub async fn vanguard_error() -> bool {
    lcu("/lol-vanguard/v1/session", 2000, "GET")
        .await
        .is_some_and(|v| v["state"] == "ERROR")
}

/// Riot Vanguard's service in Windows (vgc – its driver vgk stays as it is) stopped and started
/// again. Its rights let every user do that (`sc sdshow vgc`: start and stop for everyone; the Riot
/// Client starts it the same way). It cures VAN 193 without restarting the PC: a game that hung on
/// its way out (one thread left, asleep; ended by nobody) kept Vanguard from talking to every League
/// after it – with the service restarted the game went and the next League connected (tried on the
/// user's PC 2026-12-11).
pub async fn restart_vanguard() -> bool {
    tauri::async_runtime::spawn_blocking(vgc_restart)
        .await
        .unwrap_or(false)
}

fn vgc_restart() -> bool {
    use windows::core::w;
    use windows::Win32::System::Services::{
        CloseServiceHandle, ControlService, OpenSCManagerW, OpenServiceW, QueryServiceStatus,
        StartServiceW, SC_HANDLE, SC_MANAGER_CONNECT, SERVICE_CONTROL_STOP, SERVICE_QUERY_STATUS,
        SERVICE_RUNNING, SERVICE_START, SERVICE_STATUS, SERVICE_STATUS_CURRENT_STATE, SERVICE_STOP,
        SERVICE_STOPPED,
    };
    // SAFETY: plain service calls with handles closed before returning
    unsafe {
        let Ok(scm) = OpenSCManagerW(None, None, SC_MANAGER_CONNECT) else {
            return false;
        };
        let Ok(svc) = OpenServiceW(
            scm,
            w!("vgc"),
            SERVICE_START | SERVICE_STOP | SERVICE_QUERY_STATUS,
        ) else {
            let _ = CloseServiceHandle(scm);
            return false;
        };
        let wait = |svc: SC_HANDLE, want: SERVICE_STATUS_CURRENT_STATE| {
            for _ in 0..60 {
                let mut s = SERVICE_STATUS::default();
                if QueryServiceStatus(svc, &mut s).is_ok() && s.dwCurrentState == want {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(250));
            }
            false
        };
        let mut s = SERVICE_STATUS::default();
        let _ = ControlService(svc, SERVICE_CONTROL_STOP, &mut s);
        let stopped = wait(svc, SERVICE_STOPPED);
        let started = StartServiceW(svc, None).is_ok() && wait(svc, SERVICE_RUNNING);
        let _ = CloseServiceHandle(svc);
        let _ = CloseServiceHandle(scm);
        stopped && started
    }
}
/// Ends only League (LeagueClient*); the Riot Client and its sign-in stay.
pub async fn close_league_only() {
    taskkill(&["LeagueClient.exe".into(), "LeagueClientUx.exe".into()]).await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
}
/// Brings up the Riot Client window (started without arguments it just shows itself).
pub fn show_riot_client() {
    use std::os::windows::process::CommandExt;
    // as Explorer's child: the Riot Client and League stand apart from Rift Switch in Task Manager
    if crate::winsys::spawn_outside(std::path::Path::new(&riot_client_exe()), &[]) {
        return;
    }
    let _ = std::process::Command::new(riot_client_exe())
        .creation_flags(0x0000_0008 | 0x0000_0200)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}
/// Starts the Riot Client with League; false when it couldn't be started (not installed, moved).
pub fn launch_league(pl: &str) -> bool {
    use std::os::windows::process::CommandExt;
    let pl = if pl == "pbe" { "pbe" } else { "live" };
    let line = format!("--launch-patchline={pl}");
    if crate::winsys::spawn_outside(
        std::path::Path::new(&riot_client_exe()),
        &["--launch-product=league_of_legends", &line],
    ) {
        return true;
    }
    std::process::Command::new(riot_client_exe())
        .args([
            "--launch-product=league_of_legends",
            &format!("--launch-patchline={pl}"),
        ])
        .creation_flags(0x0000_0008 | 0x0000_0200) // detached, own process group
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .is_ok()
}

// ---------- Riot Client API ----------

/// Platform id of the Riot Client's account ("EUW1", "PBE1" …) -> short region.
/// The same key the League client uses (EUN1 -> EUNE, LA2 -> LA2), see regions.rs.
pub fn platform_region(p: &str) -> String {
    crate::regions::canonical(p)
}
pub struct RcAccount {
    pub region: String,
}
pub async fn rc_account() -> Option<RcAccount> {
    let lf = rc_lock()?;
    let u = api(&lf, "/riot-client-auth/v1/userinfo", 3000, "GET").await?;
    let lol = u.get("lol").filter(|l| l.is_object())?;
    let pid = lol["cpid"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or(lol["pid"].as_str())
        .unwrap_or("");
    Some(RcAccount {
        region: platform_region(pid),
    })
}
async fn rc_api(path: &str, method: &str) -> Raw {
    match rc_lock() {
        Some(lf) => api_raw(&lf, path, 3000, method).await,
        None => Raw {
            up: false,
            status: 0,
            body: None,
        },
    }
}
/// The Riot Client is downloading or installing an update (League's or its own).
pub async fn updating() -> bool {
    let r = rc_api("/patch-proxy/v1/active-updates", "GET").await;
    r.up && r.status == 200
        && r.body
            .as_ref()
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty())
}
/// League's patchline in the Riot Client: can it start (up to date), or is it updating / waiting
/// for an update – then with the progress in percent. None when the Riot Client doesn't tell.
pub struct PatchState {
    pub ready: bool,
    pub pct: Option<f64>,
}
pub async fn patch_state(pl: &str) -> Option<PatchState> {
    let r = rc_api(
        &format!(
            "/patch-proxy/v2/patch-states/products/league_of_legends/patchlines/{}",
            if pl == "pbe" { "pbe" } else { "live" }
        ),
        "GET",
    )
    .await;
    if !r.up || r.status != 200 {
        return None;
    }
    let b = r.body?;
    Some(patch_state_of(&b))
}
/// The answer of patch-states → ready only when "UpToDate" and launchable.
pub fn patch_state_of(b: &Value) -> PatchState {
    let state = b["state"].as_str().unwrap_or("");
    let ready = b["launchable"] != false && (state.is_empty() || state == "UpToDate");
    let pct = b["progress"]["overallProgress"]
        .as_f64()
        .filter(|p| *p > 0.0 && *p < 100.0);
    PatchState { ready, pct }
}
/// The "Play" button of the Riot Client (live or PBE).
pub async fn press_play(pl: &str) -> bool {
    let r = rc_api(
        &format!(
            "/product-launcher/v1/products/league_of_legends/patchlines/{}",
            if pl == "pbe" { "pbe" } else { "live" }
        ),
        "POST",
    )
    .await;
    r.up && (200..300).contains(&r.status)
}
pub struct LoginState {
    pub up: bool,
    pub subject: Option<String>,
}
pub async fn rc_login_state() -> LoginState {
    let r = rc_api("/rso-auth/v1/authorization", "GET").await;
    let subject = if r.status == 200 {
        r.body.and_then(|b| b["subject"].as_str().map(String::from))
    } else {
        None
    };
    LoginState { up: r.up, subject }
}

// ---------- PowerShell helpers (login typing, PBE dialog) ----------

static SCRIPTS: OnceLock<PathBuf> = OnceLock::new();
pub fn set_scripts_dir(p: PathBuf) {
    let _ = SCRIPTS.set(p);
}
async fn run_script(name: &str, stdin: Option<String>, timeout: Duration) -> String {
    use tokio::io::AsyncWriteExt;
    let Some(dir) = SCRIPTS.get() else {
        return "error".into();
    };
    let mut cmd = tokio::process::Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-File",
    ])
    .arg(dir.join(name))
    .creation_flags(CREATE_NO_WINDOW)
    .stdin(std::process::Stdio::piped())
    .stdout(std::process::Stdio::piped())
    .stderr(std::process::Stdio::null())
    .kill_on_drop(true);
    // the scripts' test switches (another target window, a picture instead of the screen) only in a
    // test copy (RS_DATA): a leftover variable must never send a typed login elsewhere
    if std::env::var_os("RS_DATA").is_none() {
        for k in [
            "RS_AUTOFILL_TARGET",
            "RS_AUTOFILL_IMAGE",
            "RS_AUTOFILL_PROBE",
        ] {
            cmd.env_remove(k);
        }
    }
    let Ok(mut child) = cmd.spawn() else {
        return "error".into();
    };
    if let Some(mut si) = child.stdin.take() {
        let _ = si.write_all(stdin.unwrap_or_default().as_bytes()).await;
    }
    match tokio::time::timeout(timeout, child.wait_with_output()).await {
        Ok(Ok(o)) => String::from_utf8_lossy(&o.stdout)
            .trim()
            .lines()
            .last()
            .unwrap_or("error")
            .trim()
            .to_string(),
        _ => "error".into(),
    }
}
/// Types username + password into the Riot Client login window (the password goes in via stdin,
/// never on the command line). since: only type into a Riot Client started after this moment.
pub async fn autofill(u: &str, p: &str, since: Option<i64>) -> String {
    run_script(
        "autofill.ps1",
        Some(ascii_json(&json!({ "u": u, "p": p, "since": since }))),
        Duration::from_secs(90),
    )
    .await
}
/// JSON with every non-ASCII character as \uXXXX: PowerShell 5 reads stdin in the console's
/// code page, so "ü" or "€" in a password would otherwise arrive garbled.
pub fn ascii_json(v: &Value) -> String {
    let mut out = String::new();
    for c in v.to_string().chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            let mut b = [0u16; 2];
            for u in c.encode_utf16(&mut b) {
                out.push_str(&format!("\\u{:04x}", u));
            }
        }
    }
    out
}
/// Closes the Riot Client's "can't play with your PBE account" dialog.
pub async fn dismiss_pbe_dialog() -> String {
    run_script("rcmodal.ps1", None, Duration::from_secs(15)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friends_and_open_requests() {
        let list = json!([{ "puuid": "a", "gameName": "A" }, { "puuid": "" }, {}]);
        let req =
            json!([{ "puuid": "b", "direction": "out" }, { "puuid": "c", "direction": "in" }]);
        let one = |p: &str| vec![p.to_string()];
        assert_eq!(
            friends_of(&list, &req),
            Friends {
                friends: one("a"),
                sent: one("b"),
                waiting: one("c"),
            }
        );
        assert_eq!(friends_of(&json!([]), &Value::Null), Friends::default());
    }

    #[test]
    fn loot_to_dos_and_what_runs_out() {
        let loot = json!([
            { "type": "CHEST", "lootId": "CHEST_champion_mastery", "count": 2, "expiryTime": -1 },
            { "type": "MATERIAL", "lootId": "MATERIAL_key", "count": 1, "expiryTime": -1 },
            { "type": "MATERIAL", "lootId": "MATERIAL_key_fragment", "count": 2, "expiryTime": -1 },
            { "type": "CURRENCY", "lootId": "CURRENCY_event", "localizedName": "Event tokens", "count": 340, "expiryTime": 1_800_000_000_000_i64 },
            { "type": "CURRENCY", "lootId": "CURRENCY_old", "localizedName": "", "itemDesc": "Old pass", "count": 5, "expiryTime": 1_790_000_000 },
            { "type": "CURRENCY", "lootId": "CURRENCY_none", "count": 0, "expiryTime": 1_800_000_000_000_i64 },
            { "type": "CURRENCY", "lootId": "CURRENCY_RP", "count": 4548, "expiryTime": -1 },
        ]);
        let t = loot_todo(&loot);
        assert_eq!(
            (
                t["chests"].as_i64(),
                t["keys"].as_i64(),
                t["frags"].as_i64()
            ),
            (Some(2), Some(1), Some(2))
        );
        // soonest first; seconds read as seconds
        assert_eq!(
            t["exp"],
            json!([
                ["Old pass", 1_790_000_000_000_i64, 5],
                ["Event tokens", 1_800_000_000_000_i64, 340]
            ])
        );
    }

    #[test]
    fn random_skin_from_owned_skins_and_chromas() {
        let carousel = json!([
            { "id": 103000, "name": "Ahri", "unlocked": true, "isBase": true, "childSkins": [] },
            { "id": 103001, "name": "Dynasty Ahri", "unlocked": false, "childSkins": [] },
            { "id": 103015, "name": "K/DA Ahri", "unlocked": true, "childSkins": [
                { "id": 103101, "name": "Ruby", "unlocked": true },
                { "id": 103102, "name": "Pearl", "unlocked": false } ] },
            { "id": 103016, "name": "Elderwood Ahri", "unlocked": true, "disabled": true, "childSkins": [] },
            { "id": 103027, "name": "Arcade Ahri", "unlocked": true }
        ]);
        let skins = owned_skins(&carousel);
        // not owned, disabled and the base skin are left out; only owned chromas
        assert_eq!(
            skins.iter().map(|s| s.0).collect::<Vec<_>>(),
            vec![103015, 103027]
        );
        assert_eq!(skins[0].2, vec![(103101, "Ruby".to_string())]);
        // first skin, without a chroma / with its chroma; the last skin
        assert_eq!(
            pick_skin(&skins, 0.0, 0.2),
            Some((103015, "K/DA Ahri".into(), String::new()))
        );
        assert_eq!(
            pick_skin(&skins, 0.1, 0.9),
            Some((103101, "K/DA Ahri".into(), "Ruby".into()))
        );
        assert_eq!(pick_skin(&skins, 1.0, 0.0).unwrap().0, 103027);
        // only the base skin owned: it stays the one choice
        let base = owned_skins(
            &json!([{ "id": 1000, "name": "Annie", "unlocked": true, "isBase": true }]),
        );
        assert_eq!(base.len(), 1);
        assert_eq!(pick_skin(&[], 0.5, 0.5), None);
    }

    #[test]
    fn client_language_in_the_yaml_files() {
        let client =
            "install:\r\n    globals:\r\n        locale: \"en_US\"\r\n        region: \"EUW\"\r\n";
        assert_eq!(yaml_locale(client).as_deref(), Some("en_US"));
        let out = set_yaml_locale(client, "de_DE").unwrap();
        assert_eq!(
            out,
            "install:\r\n    globals:\r\n        locale: \"de_DE\"\r\n        region: \"EUW\"\r\n"
        );
        // the Riot Client's file: default_locale stays, locale changes
        let product = "locale_data:\n    available_locales: [\"de_DE\", \"en_US\"]\n    default_locale: \"en_US\"\nsettings:\n    locale: \"en_US\"\n";
        let out = set_yaml_locale(product, "fr_FR").unwrap();
        assert!(
            out.contains("default_locale: \"en_US\"") && out.contains("    locale: \"fr_FR\"\n")
        );
        assert_eq!(set_yaml_locale("other: 1\n", "de_DE"), None);
        // the list of languages: one line or a block list
        assert_eq!(
            available_locales("x:\n    available_locales: [\"de_DE\", \"en_US\"]\n"),
            vec!["de_DE", "en_US"]
        );
        let block = "locale_data:\n    available_locales:\n    - de_DE\n    - \"en_US\"\n    default_locale: en_US\n";
        assert_eq!(available_locales(block), vec!["de_DE", "en_US"]);
        assert!(available_locales("nothing: 1").is_empty());
        assert!(!set_client_language("de-DE", false)["ok"].as_bool().unwrap());
        assert_eq!(set_client_language("de_DE", true)["why"], "leagueOpen");
    }

    #[test]
    fn anonymity_levels_as_the_client_keeps_them() {
        let l = |a, n| {
            anonymity_level(&json!({ "anonymityEnabled": a, "nameOnlyAnonymityEnabled": n }))
        };
        assert_eq!(l(false, false), "off");
        assert_eq!(l(true, true), "name");
        assert_eq!(l(true, false), "all");
        assert_eq!(anonymity_level(&json!({})), "off");
    }
    #[test]
    fn replay_state_in_short() {
        let s = |v: Value| replay_state(&v);
        assert_eq!(
            s(json!({ "state": "watch", "downloadProgress": 100 })),
            json!({ "state": "watch", "progress": 100.0 })
        );
        assert_eq!(
            s(json!({ "state": "downloading", "downloadProgress": 0.42 })),
            json!({ "state": "downloading", "progress": 42.0 })
        );
        // a newer client's 1 % stays 1 % (only a fraction below 1 is 0–1)
        assert_eq!(
            s(json!({ "state": "downloading", "downloadProgress": 1 })),
            json!({ "state": "downloading", "progress": 1.0 })
        );
        assert_eq!(
            s(json!({ "state": "downloading", "downloadProgress": 57 })),
            json!({ "state": "downloading", "progress": 57.0 })
        );
        assert_eq!(
            s(json!({})),
            json!({ "state": "checking", "progress": 0.0 })
        );
    }

    #[test]
    fn session_restore_only_inside_the_data_folder() {
        let base = std::env::temp_dir().join(format!("rs-restore-{}", std::process::id()));
        let data = base.join("Data");
        let enc = |s: &str| B64.encode(s);
        // ".." and absolute paths never leave the folder; the key file is there: ok
        let snap = json!({ "files": {
            "RiotGamesPrivateSettings.yaml": enc("remember: true"), "Sub/x.txt": enc("x"),
            "../evil.txt": enc("no"), "C:\\evil.txt": enc("no"), "\\evil.txt": enc("no"), "Sub/../../evil2.txt": enc("no") } });
        assert!(restore_session_into(&data, &snap.to_string()));
        assert!(data.join("Sub").join("x.txt").exists());
        assert!(!base.join("evil.txt").exists() && !base.join("evil2.txt").exists());
        // no key file, or not even a snapshot: false, and nothing half-written stays
        assert!(!restore_session_into(
            &data,
            &json!({ "files": { "Sub/x.txt": enc("x") } }).to_string()
        ));
        assert!(std::fs::read_dir(&data).unwrap().next().is_none());
        assert!(!restore_session_into(&data, "not json"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn other_accounts_losses_unknown() {
        let s = json!({ "queueMap": { "RANKED_SOLO_5x5": { "tier": "GOLD", "division": "I", "leaguePoints": 50, "wins": 10, "losses": 0 } } });
        assert_eq!(pick_queue(&s, "RANKED_SOLO_5x5", false)["wl"], false);
        assert_eq!(pick_queue(&s, "RANKED_SOLO_5x5", true)["wl"], true);
        let peak = json!({ "queueMap": { "RANKED_SOLO_5x5": { "tier": "GOLD", "division": "II", "leaguePoints": 5, "wins": 1, "losses": 1,
            "highestTier": "PLATINUM", "highestDivision": "IV", "previousSeasonEndTier": "SILVER", "previousSeasonEndDivision": "I" } } });
        let p = pick_queue(&peak, "RANKED_SOLO_5x5", true);
        assert_eq!(p["peak"], json!({ "tier": "PLATINUM", "division": "IV" }));
        assert_eq!(
            p["lastSeason"],
            json!({ "tier": "SILVER", "division": "I" })
        );
        assert!(pick_queue(&s, "RANKED_FLEX_SR", false).is_null());
        let salt = json!({ "queueMap": { "JADE_RANKED_SOLO_5x5": { "tier": "SALT", "division": "IV", "wins": 0, "losses": 0 } } });
        assert!(pick_queue(&salt, "JADE_RANKED_SOLO_5x5", true).is_null());
    }
    #[test]
    fn game_start_event() {
        assert!(!game_start_in(&[]));
        assert!(game_start_in(&[
            json!({ "EventID": 0, "EventName": "GameStart", "EventTime": 0.03 })
        ]));
        assert!(!game_start_in(&[json!({ "EventName": "MinionsSpawning" })]));
    }
    #[test]
    fn placements_counted() {
        // two of five played: 3 left; none played (5 left) or done (0 left): no placement
        let s = json!({ "queueMap": {
            "RANKED_SOLO_5x5": { "tier": "", "division": "NA", "isProvisional": true, "provisionalGamesRemaining": 3, "provisionalGameThreshold": 5 },
            "RANKED_FLEX_SR": { "tier": "", "isProvisional": true, "provisionalGamesRemaining": 5, "provisionalGameThreshold": 5 },
            "RANKED_PREMADE_5x5": { "tier": "GOLD", "isProvisional": false, "provisionalGamesRemaining": 0, "provisionalGameThreshold": 5 } } });
        assert_eq!(placing_of(&s), json!({ "solo": { "left": 3, "of": 5 } }));
        assert!(placing_of(&json!({ "queueMap": {} })).is_null());
    }
    #[test]
    fn decay_both_queues() {
        let s = json!({ "queueMap": { "RANKED_SOLO_5x5": { "warnings": { "daysUntilDecay": 12, "displayDecayWarning": false } },
                                       "RANKED_FLEX_SR": { "warnings": { "daysUntilDecay": 28 } } } });
        assert_eq!(
            decay_of(&s, 5),
            json!({ "q": { "solo": 12.0, "flex": 28.0 }, "at": 5 })
        );
        assert!(decay_of(&json!({}), 5).is_null());
    }
    #[test]
    fn summary() {
        let games = vec![
            json!({ "gameId": 1, "gameCreation": 100, "queueId": 420, "participants": [{ "championId": 7, "stats": { "win": true } }] }),
            json!({ "gameId": 2, "gameCreation": 200, "queueId": 400 }),
        ];
        let s = summarize_games(&games, 9);
        assert_eq!(s.last_played, Some(200));
        assert_eq!(s.ranked[0]["q"], "solo");
        assert_eq!(s.normals["count"], 1);
        assert_eq!(s.normals["hasRanked"], true);
    }
    #[test]
    fn stay_signed_in() {
        let mk = |y: &str| {
            json!({ "files": { "RiotGamesPrivateSettings.yaml": B64.encode(y) } }).to_string()
        };
        assert!(session_persisted(&mk(
            "riot-login:\r\n    persist:\r\n        region: \"EUW\""
        )));
        assert!(!session_persisted(&mk("riot-login:\n    persist: null\n")));
        assert!(!session_persisted(&mk("other: 1")));
        assert!(session_persisted(&mk("riot-login:\n  persist: abc\n")));
        // the format since November 2026
        let psl = |id: &str, refresh: &str| {
            mk(&format!(
                "psl:\n    authorization:\n        riot-client:\n            claims: []\n            id_token: {id}\n            is_dpop_bound: false\n            refresh_token: {refresh}\n            scopes:\n                - \"openid\"\nrso-authenticator:\n    tdid:\n        name: \"tdid\"\n        value: \"x.y.z\"\n"
            ))
        };
        assert!(session_persisted(&psl("\"a.b.c\"", "\"abc..def\"")));
        assert!(!session_persisted(&psl("\"a.b.c\"", "null")));
        assert!(!session_persisted(&psl("\"a.b.c\"", "\"\"")));
        // signed out: only the device's own cookie is left
        assert!(!session_persisted(&mk(
            "psl:\n    authorization:\n        riot-client: null\nrso-authenticator:\n    tdid:\n        value: \"x\"\n"
        )));
        // the same key somewhere else is no sign-in
        assert!(!session_persisted(&mk(
            "psl:\n    authorization:\n        other:\n            refresh_token: \"abc\"\n"
        )));

        // whose sign-in it is
        let token = |claims: Value| format!("\"h.{}.s\"", B64_URL.encode(claims.to_string()));
        let of = |claims: Value| session_owner(&psl(&token(claims), "\"abc\""));
        assert_eq!(
            of(json!({ "sub": "p-1", "acct": { "game_name": "Ä" } })).as_deref(),
            Some("p-1")
        );
        assert_eq!(of(json!({ "sub": "" })), None);
        assert_eq!(of(json!({ "acct": {} })), None);
        assert_eq!(session_owner(&psl("\"no-token\"", "\"abc\"")), None);
        assert_eq!(session_owner(&psl("null", "\"abc\"")), None);
        assert_eq!(session_owner(&mk("riot-login:\n  persist: abc\n")), None);
        assert_eq!(session_owner("not json"), None);
    }
    #[test]
    fn passwords_with_umlauts_reach_powershell() {
        let s = ascii_json(&json!({ "p": "Müller€😀" }));
        assert!(s.is_ascii());
        assert_eq!(serde_json::from_str::<Value>(&s).unwrap()["p"], "Müller€😀");
    }
    #[test]
    fn penalties() {
        let elig = vec![
            json!({ "queueId": 420, "restrictions": [{ "restrictionCode": "PlayerMinLevelRestriction" }, { "restrictionCode": "PlayerTimedRestriction", "expiredTimestamp": 500 }] }),
            json!({ "queueId": 400, "restrictions": [{ "restrictionCode": "PlayerTimedRestriction", "expiredTimestamp": 900 }, { "restrictionCode": "TeamSizeRestriction" }] }),
        ];
        let p = penalties_of(&elig);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0]["code"], "PlayerTimedRestriction");
        assert_eq!(p[0]["until"], 900);
        let s = json!({ "lowPriorityData": { "penaltyTime": 300.0, "penaltyTimeRemaining": 120.5 }, "errors": [{ "errorType": "QUEUE_DODGER", "penaltyTimeRemaining": 60 }] });
        let w = queue_waits(&s, 1000, "7");
        assert_eq!(
            w[0],
            json!({ "code": "LowPriorityQueue", "until": 121_500, "total": 300 })
        );
        assert_eq!(w[1], json!({ "code": "QUEUE_DODGER", "until": 61_000 }));
        assert!(queue_waits(
            &json!({ "lowPriorityData": { "penaltyTimeRemaining": 0 } }),
            1,
            "7"
        )
        .is_empty());
        assert_eq!(low_prio_secs(&s, "7"), 300);
        assert_eq!(
            low_prio_secs(&json!({ "searchState": "Searching" }), "7"),
            0
        );
        // a party member's low priority (and dodge timer) is not the signed-in account's
        let party = json!({ "lowPriorityData": { "penaltyTime": 60.0, "penaltyTimeRemaining": 42.0, "penalizedSummonerIds": [8] },
            "errors": [{ "errorType": "QUEUE_DODGER", "penaltyTimeRemaining": 60, "penalizedSummonerId": 8 }] });
        assert_eq!(low_prio_secs(&party, "7"), 0);
        assert!(queue_waits(&party, 1, "7").is_empty());
        assert_eq!(low_prio_secs(&party, "8"), 60);
        assert_eq!(queue_waits(&party, 1, "8").len(), 2);
        let n = leaver_notices_of(&[
            json!({ "type": "PunishedGamesRemaining", "punishedGamesRemaining": 2 }),
            json!({ "type": "Reminder" }),
        ]);
        assert_eq!(n.len(), 1);
        assert_eq!(n[0]["games"], 2);
        // not penalties: what the client says while a game runs or it can't check
        for c in [
            "Unknown",
            "GameVersionMissing",
            "PlayerInGameRestriction",
            "PlayerMinLevelRestriction",
            "TeamSizeRestriction",
            "QueueDisabled",
        ] {
            assert!(!is_penalty(c), "{c}");
        }
        for c in [
            "PlayerTimedRestriction",
            "PlayerLeaverBustedRestriction",
            "PlayerBannedRestriction",
            "PlayerRankedSuspensionRestriction",
            "QUEUE_DODGER",
            "LowPriorityQueue",
        ] {
            assert!(is_penalty(c), "{c}");
        }
        assert!(
            is_transient("GameVersionMissing")
                && is_transient("Unknown")
                && !is_transient("PlayerTimedRestriction")
        );
    }
    #[test]
    fn regions() {
        assert_eq!(platform_region("PBE1"), "PBE");
        assert_eq!(platform_region("euw1"), "EUW");
        assert_eq!(platform_region("EUN1"), "EUNE");
        assert_eq!(platform_region("LA2"), "LA2");
        assert_eq!(platform_region(""), "");
    }

    #[test]
    fn collection_owned_and_loot() {
        let c = collection_of(
            &json!([{ "id": 103, "ownership": { "owned": true } }, { "id": 1, "ownership": { "owned": false } }, { "id": -1, "ownership": { "owned": true } }]),
            &json!([{ "id": 103000, "isBase": true, "name": "Ahri", "ownership": { "owned": true } },
                    { "id": 103001, "isBase": false, "name": "Dynasty Ahri", "tilePath": "/t/1.jpg", "ownership": { "owned": true } },
                    { "id": 103002, "isBase": false, "name": "Midnight Ahri", "ownership": { "owned": false } }]),
            &json!([{ "type": "CHAMPION_RENTAL", "storeItemId": 22, "count": 2, "itemDesc": "Ashe" },
                    { "type": "SKIN_RENTAL", "storeItemId": 103015, "count": 1, "itemDesc": "Arcade Ahri" },
                    { "type": "CURRENCY", "storeItemId": 0, "count": 500 },
                    { "type": "CHAMPION", "storeItemId": 1, "count": 0, "itemDesc": "Annie" }]),
        );
        assert_eq!(c["champs"], json!([103]));
        let empty = collection_of(
            &json!({ "errorCode": "RPC_ERROR" }),
            &json!([]),
            &Value::Null,
        );
        assert!(
            empty.get("champs").is_none()
                && empty.get("skins").is_none()
                && empty.get("shards").is_none()
        );
        let modes = collection_of(
            &json!([{ "id": 60083, "ownership": { "owned": true } }, { "id": 83, "ownership": { "owned": true } }]),
            &json!([{ "id": 60083001, "name": "Undertaker Yorick", "ownership": { "owned": true } },
                    { "id": 83001, "name": "Undertaker Yorick", "ownership": { "owned": true } }]),
            &json!([]),
        );
        assert_eq!(modes["champs"], json!([83]));
        assert_eq!(modes["skins"].as_array().unwrap().len(), 1);
        assert_eq!(c["skins"], json!([[103001, "Dynasty Ahri", "/t/1.jpg"]]));
        assert_eq!(
            c["shards"],
            json!([
                ["c", 22, 2, "Ashe", ""],
                ["s", 103015, 1, "Arcade Ahri", ""]
            ])
        );
    }

    #[test]
    fn counts_from_the_inventory() {
        let it = |ty: &str, id: i64, owned: bool| json!({ "inventoryType": ty, "itemId": id, "owned": owned });
        let inv = json!([
            it("WARD_SKIN", 0, false),
            it("WARD_SKIN", 3, true),
            it("WARD_SKIN", 4, true),
            it("SUMMONER_ICON", 29, true),
            it("EMOTE", 4096, true),
            it("NEXUS_FINISHER", 6, true),
            // a skin and two chromas of it, one not owned
            it("CHAMPION_SKIN", 103001, true),
            it("CHAMPION_SKIN", 103002, true),
            it("CHAMPION_SKIN", 103003, false),
        ]);
        let skins = json!([{ "id": 103000, "isBase": true, "ownership": { "owned": true } },
                           { "id": 103001, "ownership": { "owned": true } }]);
        let c = counts_of(&inv, &json!({ "ownedPageCount": 21 }), &skins).unwrap();
        assert_eq!(
            c,
            json!({ "ward": 2, "icon": 1, "emote": 1, "finisher": 1, "chroma": 1, "runes": 21 })
        );
        // skins not loaded: no chroma count (rather none than a wrong one); nothing answered: None
        let c = counts_of(&inv, &Value::Null, &json!([])).unwrap();
        assert!(c.get("chroma").is_none() && c.get("runes").is_none() && c["ward"] == 2);
        assert_eq!(
            counts_of(&json!([]), &json!({ "errorCode": "x" }), &Value::Null),
            None
        );
    }

    #[test]
    fn showcase_items_owned_with_name_and_picture() {
        let inv = json!([
            { "inventoryType": "SUMMONER_ICON", "itemId": 29, "owned": true },
            { "inventoryType": "SUMMONER_ICON", "itemId": 7, "owned": true },
            { "inventoryType": "SUMMONER_ICON", "itemId": 8, "owned": false },
            { "inventoryType": "WARD_SKIN", "itemId": 3, "owned": true },
            { "inventoryType": "WARD_SKIN", "itemId": 99, "owned": true },
            { "inventoryType": "EMOTE", "itemId": 4096, "owned": true }
        ]);
        let g = game_data_of(
            &json!([]),
            &json!([{ "id": 3, "name": "Poro Ward", "wardImagePath": "/lol-game-data/assets/w3.png" }]),
            &Value::Null,
            &json!([{ "id": 4096, "name": "Thumbs up", "inventoryIcon": "/lol-game-data/assets/e.png" }, { "id": 0, "inventoryIcon": "" }]),
        );
        let o = showcase_items_of(&inv, Some(&g));
        assert_eq!(o["icons"], json!([7, 29]));
        // a ward the game data doesn't know is left out
        assert_eq!(
            o["wards"],
            json!([[3, "Poro Ward", "/lol-game-data/assets/w3.png"]])
        );
        assert_eq!(
            o["emotes"],
            json!([[4096, "Thumbs up", "/lol-game-data/assets/e.png"]])
        );
        // without game data: only the icons; nothing owned: nothing
        let o = showcase_items_of(&inv, None);
        assert!(o.contains_key("icons") && !o.contains_key("wards"));
        assert!(showcase_items_of(&Value::Null, Some(&g)).is_empty());
    }

    #[test]
    fn champions_from_the_inventory() {
        let inv = json!([
            { "inventoryType": "CHAMPION", "itemId": 266, "owned": true },
            { "inventoryType": "CHAMPION", "itemId": 1, "owned": false },
            { "inventoryType": "CHAMPION", "itemId": 60083, "owned": true },
            { "inventoryType": "EMOTE", "itemId": 5, "owned": true },
            { "inventoryType": "CHAMPION", "itemId": 103, "owned": true }
        ]);
        assert_eq!(champs_of_inventory(&inv), vec![json!(103), json!(266)]);
        assert!(champs_of_inventory(&Value::Null).is_empty());
    }

    #[test]
    fn patch_state_waits_for_updates() {
        let up = patch_state_of(
            &json!({ "state": "UpToDate", "launchable": true, "progress": { "overallProgress": 0.0 } }),
        );
        assert!(up.ready && up.pct.is_none());
        let busy = patch_state_of(
            &json!({ "state": "Updating", "launchable": false, "progress": { "overallProgress": 41.5 } }),
        );
        assert!(!busy.ready);
        assert_eq!(busy.pct, Some(41.5));
        // waiting for an update the user has to start: not ready either
        assert!(!patch_state_of(&json!({ "state": "OutOfDate", "launchable": false })).ready);
        assert!(
            !patch_state_of(&json!({ "state": "CheckingForUpdate", "launchable": true })).ready
        );
    }

    #[test]
    fn low_priority_from_the_restriction_view() {
        let v = json!({ "restrictions": [{ "expirationData": { "expirationMillis": 0, "redemptions": [
            { "redemptionCountRemaining": 1, "redemptionCountRequired": 1, "redemptionEventType": "MATCHMADE_GAME_PLAYED" }] },
            "restrictionReason": "AWAY_FROM_KEYBOARD", "restrictionType": "QUEUE_DELAY", "restrictionsMillis": 60000 }] });
        assert_eq!(low_prio_of_restrictions(&v), (60, Some(1)));
        assert_eq!(
            low_prio_of_restrictions(&json!({ "restrictions": [] })),
            (0, None)
        );
    }

    #[test]
    fn rarities_by_kind() {
        let skins = json!({
            "1000": { "id": 1000, "isBase": true, "rarity": "kNoRarity" },
            "1001": { "id": 1001, "isBase": false, "rarity": "kEpic", "name": "Goth Annie", "tilePath": "/t.jpg",
                      "chromas": [{ "id": 1014, "rarities": [{ "region": "riot", "rarity": 2 }] }] },
            "1002": { "id": 1002, "isBase": false, "rarity": "kTranscendent", "name": "X" }
        });
        let wards = json!([{ "id": 5, "rarities": [{ "region": "riot", "rarity": 4 }] }, { "id": 6, "rarities": [] }]);
        let icons = json!([{ "id": 29, "rarities": [{ "region": "TENCENT", "rarity": 1 }, { "region": "riot", "rarity": 6 }] }]);
        let g = game_data_of(&skins, &wards, &icons, &Value::Null);
        assert!(!g.skin.contains_key(&1000)); // base skins aren't owned skins
        let it = |ty: &str, id: i64| json!({ "inventoryType": ty, "itemId": id, "owned": true });
        let inv = json!([
            it("CHAMPION_SKIN", 1001),
            it("CHAMPION_SKIN", 1002),
            it("CHAMPION_SKIN", 1014),
            it("WARD_SKIN", 5),
            it("WARD_SKIN", 6),
            it("SUMMONER_ICON", 29)
        ]);
        let r = rarities_of(&inv, &g, &[]);
        assert_eq!(r["skin"], json!([0, 0, 1, 0, 0, 0, 0, 1]));
        assert_eq!(r["chroma"], json!([0, 0, 1, 0, 0, 0, 0, 0]));
        assert_eq!(r["ward"], json!([1, 0, 0, 0, 1, 0, 0, 0]));
        assert_eq!(r["icon"], json!([0, 0, 0, 0, 0, 0, 1, 0])); // the "riot" entry counts
        assert_eq!(rarity_of_name("kExalted"), 6);
        // with the collection's own skin list: only those skins count
        assert_eq!(
            rarities_of(&inv, &g, &[1001])["skin"],
            json!([0, 0, 1, 0, 0, 0, 0, 0])
        );
        assert_eq!(r["skinLegacy"], json!(0));
    }

    #[test]
    fn since_the_oldest_thing_owned() {
        let it = |d: &str, owned: bool| json!({ "itemId": 1, "owned": owned, "purchaseDate": d });
        let inv = json!([
            it("20190312T101010.000Z", true),
            it("20101023T120000.000Z", true),
            it("20100101T120000.000Z", false),
            it("19700101T000000.000Z", true),
            it("", true),
            { "itemId": 2, "owned": true }
        ]);
        assert_eq!(since_of(&inv).as_deref(), Some("2010-10-23"));
        assert_eq!(since_of(&json!([it("", true)])), None);
        assert_eq!(since_of(&Value::Null), None);
    }
    #[test]
    fn legacy_skins_and_the_year_they_were_got() {
        let skins = json!([
            { "id": 1001, "isBase": false, "rarity": "kEpic", "isLegacy": true, "name": "Goth Annie" },
            { "id": 1002, "isBase": false, "rarity": "kRare", "name": "Victorious Annie" }
        ]);
        let g = game_data_of(&skins, &Value::Null, &Value::Null, &Value::Null);
        let inv = json!([
            { "inventoryType": "CHAMPION_SKIN", "itemId": 1001, "owned": true, "purchaseDate": "20190312T101010.000Z" },
            { "inventoryType": "CHAMPION_SKIN", "itemId": 1002, "owned": true, "purchaseDate": "" }
        ]);
        assert_eq!(rarities_of(&inv, &g, &[])["skinLegacy"], json!(1));
        let mut list = json!([
            [1001, "Goth Annie", "/t.jpg"],
            [1002, "Victorious Annie", "/v.jpg", 9]
        ]);
        skin_meta(&mut list, &inv, &g);
        assert_eq!(list[0], json!([1001, "Goth Annie", "/t.jpg", 2, 1, 2019]));
        // read again: replaced, not added twice; no purchase date: year 0
        skin_meta(&mut list, &inv, &g);
        assert_eq!(
            list[1],
            json!([1002, "Victorious Annie", "/v.jpg", 1, 0, 0])
        );
    }
}
