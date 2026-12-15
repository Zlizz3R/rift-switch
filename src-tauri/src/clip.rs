//! Clips (Settings → Highlights → "Cut clip"): a replay the League client downloaded, cut to a
//! short video of the moment – ui/highlights.js picks the seconds (the player's longest kill chain
//! from the stored timeline). League does the filming itself: the replay is started, the game's
//! Replay API (port 2999) follows the player's champion and records from the first to the last
//! second as .webm into League's Highlights folder (where League's own Highlights tab lists it).
//! Rift Switch names the file ("Rift Switch – Penta Kill – Jinx – 2026-12-06.webm") and closes
//! the replay again. The .rofl keeps its name: League's "Watch" needs `EUW1-<gameId>.rofl`.
//!
//! The Replay API needs `EnableReplayApi=1` in League's Config\game.cfg ([General]); it is put
//! there the first time (a read-only game.cfg stays read-only). Never while a game runs or a
//! replay plays already; one clip at a time. Progress: the event "clip"
//! { id, step: loading | recording | saving | done | failed, pct, file, why }.

use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Instant, SystemTime};

static BUSY: AtomicBool = AtomicBool::new(false);
/// The longest clip, in seconds
const MAX_LEN: f64 = 90.0;
/// How long the replay may take to load
const LOAD_SECS: u64 = 240;

/// game.cfg with the Replay API switched on – None when it already is.
pub(crate) fn with_replay_api(cfg: &str) -> Option<String> {
    let nl = if cfg.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = cfg.lines().map(String::from).collect();
    let mut in_general = false;
    let mut general_at = None;
    let mut found = None;
    for (i, l) in lines.iter().enumerate() {
        let t = l.trim();
        if t.starts_with('[') {
            in_general = t.eq_ignore_ascii_case("[General]");
            if in_general && general_at.is_none() {
                general_at = Some(i);
            }
            continue;
        }
        if let Some((k, v)) = t.split_once('=') {
            if in_general && k.trim().eq_ignore_ascii_case("EnableReplayApi") {
                if v.trim() == "1" {
                    return None;
                }
                found = Some(i);
                break;
            }
        }
    }
    let line = "EnableReplayApi=1".to_string();
    match (found, general_at) {
        (Some(i), _) => lines[i] = line,
        (None, Some(i)) => lines.insert(i + 1, line),
        (None, None) => {
            lines.insert(0, "[General]".into());
            lines.insert(1, line);
        }
    }
    let mut out = lines.join(nl);
    if cfg.ends_with('\n') || cfg.is_empty() {
        out.push_str(nl);
    }
    Some(out)
}

/// A part of a file name: without what Windows refuses (and without trailing dots or spaces).
fn name_part(s: &str) -> String {
    let s: String = s
        .chars()
        .filter(|c| !c.is_control() && !r#"<>:"/\|?*"#.contains(*c))
        .take(60)
        .collect();
    s.trim().trim_end_matches(['.', ' ']).to_string()
}
/// "Rift Switch – Penta Kill – Jinx – 2026-12-06.webm" (empty parts left out)
pub(crate) fn clip_name(rule: &str, champ: &str, date: &str) -> String {
    let parts: Vec<String> = ["Rift Switch", rule, champ, date]
        .iter()
        .map(|p| name_part(p))
        .filter(|p| !p.is_empty())
        .collect();
    format!("{}.webm", parts.join(" – "))
}
/// The name in this folder that isn't taken yet: "… (2).webm", "… (3).webm" …
pub(crate) fn free_path(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let stem = name.strip_suffix(".webm").unwrap_or(name);
    (2..1000)
        .map(|n| dir.join(format!("{stem} ({n}).webm")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}
/// The newest .webm in this folder written since `since` (the clip League saved under a name of its own).
pub(crate) fn newest_webm(dir: &Path, since: SystemTime) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            let webm = p
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("webm"));
            let t = e.metadata().ok()?.modified().ok()?;
            (webm && p.is_file() && t >= since).then_some((t, p))
        })
        .max_by_key(|(t, _)| *t)
        .map(|(_, p)| p)
}

/// The Replay API switched on in game.cfg (a read-only file is made writable for that and read-only again).
fn enable_api() -> Result<(), &'static str> {
    let f = Path::new(&riot::league_dir())
        .join("Config")
        .join("game.cfg");
    let Ok(cfg) = std::fs::read_to_string(&f) else {
        return Err("cfg");
    };
    let Some(new) = with_replay_api(&cfg) else {
        return Ok(());
    };
    let mut perm = std::fs::metadata(&f).map_err(|_| "cfg")?.permissions();
    let locked = perm.readonly();
    if locked {
        #[allow(clippy::permissions_set_readonly_false)]
        perm.set_readonly(false);
        std::fs::set_permissions(&f, perm.clone()).map_err(|_| "cfg")?;
    }
    let ok = std::fs::write(&f, new.as_bytes()).is_ok();
    if locked {
        perm.set_readonly(true);
        let _ = std::fs::set_permissions(&f, perm);
    }
    ok.then_some(()).ok_or("cfg")
}

async fn replay_playing() -> bool {
    riot::get("/lol-replays/v1/configuration")
        .await
        .is_some_and(|c| c["isPlayingReplay"].as_bool() == Some(true))
        || riot::gameflow_phase().await.as_deref() == Some("WatchInProgress")
}
/// Why a clip can't be cut now (None: it can)
async fn blocked() -> Option<&'static str> {
    if riot::lockfile().is_none() {
        return Some("noClient");
    }
    let phase = riot::gameflow_phase().await.unwrap_or_default();
    if game_on() || crate::watcher::RISKY_PHASES.contains(&phase.as_str()) {
        return Some("inGame");
    }
    if replay_playing().await {
        return Some("replayOn");
    }
    None
}
/// The replay window closed again – only while it is a replay, never a game.
async fn close_replay() {
    if game_on() {
        return;
    }
    let phase = riot::gameflow_phase().await.unwrap_or_default();
    if crate::watcher::IN_GAME.contains(&phase.as_str()) {
        return;
    }
    if replay_playing().await {
        riot::close_game_window().await;
    }
}

struct Job {
    id: u64,
    start: f64,
    end: f64,
    /// names the champion may go by in the replay (the camera follows the first one it knows)
    follow: Vec<String>,
    file: PathBuf,
}

fn step(id: u64, step: &str, pct: f64) {
    emit(
        "clip",
        json!({ "id": id.to_string(), "step": step, "pct": pct.clamp(0.0, 100.0).round() }),
    );
}

/// The camera on the player's champion; the replay's own controls and timeline hidden.
/// Returns what to set back afterwards.
async fn set_camera(follow: &[String]) -> Value {
    const KEYS: [&str; 2] = ["interfaceTimeline", "interfaceReplay"];
    let before = riot::replay_api("/replay/render", None).await;
    for name in follow.iter().filter(|n| !n.is_empty()) {
        let body = json!({ "selectionName": name, "cameraAttached": true });
        if riot::replay_api("/replay/render", Some(&body))
            .await
            .is_none()
        {
            continue;
        }
        tokio::time::sleep(Duration::from_millis(400)).await;
        let now = riot::replay_api("/replay/render", None).await;
        let picked = now
            .as_ref()
            .and_then(|r| r["selectionName"].as_str())
            .unwrap_or("");
        if picked.eq_ignore_ascii_case(name) || now.is_none() {
            break;
        }
    }
    let _ = riot::replay_api(
        "/replay/render",
        Some(&json!({ "interfaceTimeline": false, "interfaceReplay": false })),
    )
    .await;
    let mut back = serde_json::Map::new();
    for k in KEYS {
        back.insert(
            k.into(),
            before
                .as_ref()
                .and_then(|b| b[k].as_bool())
                .map_or(Value::Bool(true), Value::Bool),
        );
    }
    Value::Object(back)
}

async fn film(job: &Job) -> Result<(), &'static str> {
    let id = job.id;
    step(id, "loading", 0.0);
    enable_api()?;
    let r = riot::replay(id, "watch").await;
    if r["started"].as_bool() != Some(true) {
        return Err("watchFailed");
    }
    // the replay answers once it is past its loading screen
    let deadline = Instant::now() + Duration::from_secs(LOAD_SECS);
    loop {
        if game_on() {
            return Err("inGame");
        }
        if let Some(p) = riot::replay_api("/replay/playback", None).await {
            if p["length"].as_f64().is_some_and(|l| l > 0.0) {
                if p["length"].as_f64().is_some_and(|l| l < job.start) {
                    return Err("tooShort");
                }
                break;
            }
        }
        if Instant::now() > deadline {
            return Err("noApi");
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    tokio::time::sleep(Duration::from_secs(2)).await;
    let back = set_camera(&job.follow).await;
    let _ = riot::replay_api(
        "/replay/playback",
        Some(&json!({ "time": job.start, "paused": false, "speed": 1.0 })),
    )
    .await;
    // the jump done
    for _ in 0..30 {
        let seeking = riot::replay_api("/replay/playback", None)
            .await
            .is_some_and(|p| p["seeking"].as_bool() == Some(true));
        if !seeking {
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    let rec = json!({
        "recording": true, "codec": "webm", "startTime": job.start, "endTime": job.end,
        "framesPerSecond": 60, "enforceFrameRate": true, "replaySpeed": 1.0, "lossless": false,
        "path": job.file.to_string_lossy(),
    });
    if riot::replay_api("/replay/recording", Some(&rec))
        .await
        .is_none()
    {
        return Err("recordFailed");
    }
    step(id, "recording", 0.0);
    let len = job.end - job.start;
    let until = Instant::now() + Duration::from_secs_f64(len * 4.0 + 120.0);
    let (mut was_on, mut misses) = (false, 0);
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        if game_on() {
            return Err("inGame");
        }
        match riot::replay_api("/replay/recording", None).await {
            Some(r) => {
                misses = 0;
                let on = r["recording"].as_bool() == Some(true);
                let cur = r["currentTime"].as_f64().unwrap_or(job.start);
                step(id, "recording", (cur - job.start) / len * 100.0);
                if on {
                    was_on = true;
                } else if was_on || cur >= job.end {
                    break;
                }
            }
            None => {
                misses += 1;
                if misses > 8 {
                    return Err("closed");
                }
            }
        }
        if Instant::now() > until {
            let _ =
                riot::replay_api("/replay/recording", Some(&json!({ "recording": false }))).await;
            return Err("recordTimeout");
        }
    }
    let _ = riot::replay_api("/replay/render", Some(&back)).await;
    Ok(())
}

/// The clip under its name: League may have written it under a name of its own (or into a folder
/// of that name) – then it is found and renamed. Waits for League to let go of the file.
async fn settle_file(file: &Path, since: SystemTime) -> Result<PathBuf, &'static str> {
    let dir = file.parent().unwrap_or(Path::new("."));
    for _ in 0..15 {
        tokio::time::sleep(Duration::from_secs(1)).await;
        if file.is_file() {
            return Ok(file.to_path_buf());
        }
        let found = if file.is_dir() {
            newest_webm(file, since)
        } else {
            newest_webm(dir, since)
        };
        let Some(found) = found else { continue };
        if file.is_dir() {
            let to = free_path(dir, "Rift Switch – clip.webm");
            if std::fs::rename(&found, &to).is_err() {
                continue;
            }
            let _ = std::fs::remove_dir(file);
            if std::fs::rename(&to, file).is_ok() {
                return Ok(file.to_path_buf());
            }
            return Ok(to);
        }
        if std::fs::rename(&found, file).is_ok() {
            return Ok(file.to_path_buf());
        }
    }
    Err("noFile")
}

async fn run(job: Job) -> Value {
    let since = SystemTime::now() - Duration::from_secs(2);
    let filmed = film(&job).await;
    let res = match filmed {
        Ok(()) => {
            step(job.id, "saving", 100.0);
            settle_file(&job.file, since).await
        }
        Err(e) => Err(e),
    };
    close_replay().await;
    let out = match res {
        Ok(f) => json!({
            "id": job.id.to_string(), "step": "done",
            "file": f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
        }),
        Err(why) => json!({ "id": job.id.to_string(), "step": "failed", "why": why }),
    };
    emit("clip", out.clone());
    out
}

/// "clip": [gameId, start s, end s, rule, champion, date, [names to follow]] → { ok, why }; the
/// work goes on in the background (events "clip").
pub(crate) async fn command(args: &[Value]) -> Value {
    let s = |i: usize| args.get(i).and_then(Value::as_str).unwrap_or("");
    let f = |i: usize| args.get(i).and_then(Value::as_f64);
    let Ok(id) = s(0).parse::<u64>() else {
        return json!({ "ok": false, "why": "noReplay" });
    };
    let (Some(start), Some(end)) = (f(1), f(2)) else {
        return json!({ "ok": false, "why": "noKills" });
    };
    let start = start.max(0.0);
    let end = end.min(start + MAX_LEN);
    if end <= start {
        return json!({ "ok": false, "why": "noKills" });
    }
    if BUSY.swap(true, Ordering::SeqCst) {
        return json!({ "ok": false, "why": "busy" });
    }
    let fail = |why: &str| {
        BUSY.store(false, Ordering::SeqCst);
        json!({ "ok": false, "why": why })
    };
    if let Some(why) = blocked().await {
        return fail(why);
    }
    if riot::replay(id, "state").await["state"] != "watch" {
        return fail("noReplay");
    }
    let Some(dir) = league_folder("highlights").await else {
        return fail("noFolder");
    };
    let dir = PathBuf::from(dir);
    if std::fs::create_dir_all(&dir).is_err() {
        return fail("noFolder");
    }
    let follow: Vec<String> = args
        .get(6)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|n| n.chars().take(40).collect())
        .take(4)
        .collect();
    let file = free_path(&dir, &clip_name(s(3), s(4), s(5)));
    let job = Job {
        id,
        start,
        end,
        follow,
        file,
    };
    tauri::async_runtime::spawn(async move {
        run(job).await;
        BUSY.store(false, Ordering::SeqCst);
    });
    json!({ "ok": true })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_replay_api_goes_into_general_once() {
        let cfg = "[General]\r\nWindowMode=2\r\n\r\n[Replay]\r\nEnableReplayApi=1\r\n";
        let out = with_replay_api(cfg).unwrap();
        assert_eq!(
            out,
            "[General]\r\nEnableReplayApi=1\r\nWindowMode=2\r\n\r\n[Replay]\r\nEnableReplayApi=1\r\n"
        );
        assert_eq!(with_replay_api(&out), None);
        assert_eq!(
            with_replay_api("[General]\nenablereplayapi = 0\n").unwrap(),
            "[General]\nEnableReplayApi=1\n"
        );
        assert_eq!(
            with_replay_api("[HUD]\nX=1").unwrap(),
            "[General]\nEnableReplayApi=1\n[HUD]\nX=1"
        );
    }

    #[test]
    fn clip_names_are_readable_and_safe() {
        assert_eq!(
            clip_name("Penta Kill", "Jinx", "2026-12-06"),
            "Rift Switch – Penta Kill – Jinx – 2026-12-06.webm"
        );
        assert_eq!(
            clip_name("K/D: 15/2?", "Kai'Sa", "2026-12-06"),
            "Rift Switch – KD 152 – Kai'Sa – 2026-12-06.webm"
        );
        assert_eq!(
            clip_name("", " ", "2026-12-06"),
            "Rift Switch – 2026-12-06.webm"
        );
    }

    #[test]
    fn a_taken_name_gets_a_number() {
        let dir = std::env::temp_dir().join(format!("rs-clip-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let name = "Rift Switch – Test.webm";
        assert_eq!(free_path(&dir, name), dir.join(name));
        std::fs::write(dir.join(name), b"x").unwrap();
        assert_eq!(
            free_path(&dir, name),
            dir.join("Rift Switch – Test (2).webm")
        );
        assert_eq!(
            newest_webm(&dir, SystemTime::now() - Duration::from_secs(60)),
            Some(dir.join(name))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
