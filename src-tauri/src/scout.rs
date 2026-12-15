//! Live's scouting of the other players of the current game, and the player page.

use super::*;

// ---------- scouting: the other players of the current game (Live) ----------
// Their match lists first (stage A, kept 30 minutes: the newest games, each with that player's own
// numbers – stored as "lite" games), then the details + timeline of their newest 50 ranked games
// (stages B + C) – all into a store of their own (matches-others). The client reads ONE match list at
// a time and holds every other match history request meanwhile (riot.rs HISTORY_MAX), so: one list
// per round, the enemies first (the own team was mostly read in champion select), each list asked
// until it comes (a list that didn't come is asked again, never given up after one try); in champion
// select the 200 newest, once the game is loading only SCOUT_LIST_IN_GAME (50: ~4 s instead of 12 s
// per player). Then always PAR_FAST games on their way (when one comes, the next starts – no waiting
// for the slowest of a round), the players in turn: everyone's newest game first, then everyone's
// second … – so every card has something within seconds. The same pace while the game runs: the
// client itself is the limit then (~2.5 s per game instead of 40 ms in the lobby, measured
// 27.11.2026), more at once wouldn't be faster. A game counts as failed only when the client says
// no; no answer in time means busy – a short pause, BACK_OFF, and it is asked again. Goes on while
// the window is in the tray as long as a game is on (champion select to the end screen); never in a
// test copy that mustn't talk to Riot. Every round goes into scout.log (the times, what was refused,
// when all was there).
pub(crate) const PAR_FAST: usize = 12;
pub(crate) const BACK_OFF: i64 = 3000;
/// match list length per player once the game loads (champion select and the player page: 200)
pub(crate) const SCOUT_LIST_IN_GAME: usize = 50;
/// a match list that didn't come is asked again this often (then the card stays without games)
pub(crate) const LIST_TRIES: u8 = 4;
/// at most this many games per round (rounds stay short: a new phase or game is noticed)
pub(crate) const ROUND_MAX: usize = 60;
/// The phases Live loads in: champion select, the game, its end.
pub(crate) const SCOUT_PHASES: [&str; 7] = [
    "ChampSelect",
    "GameStart",
    "InProgress",
    "Reconnect",
    "WaitingForStats",
    "PreEndOfGame",
    "EndOfGame",
];
pub(crate) fn scout_phase_on() -> bool {
    with(|c| {
        c.live
            .phase
            .as_deref()
            .is_some_and(|p| SCOUT_PHASES.contains(&p))
    })
}
/// The lane table (lanes.rs): built again in a thread of its own from both stores – one at a time.
/// Once per data folder (marker matches/raw-filled-3): the own stored games get from the raw archive
/// what they were stored without – the role quest's item ("rq": the window then knows those games'
/// positions for certain), the Key Numbers' later figures (time alive and dead, shields, steals),
/// the whole rune page and the patch (builds.rs).
pub(crate) fn rq_backfill() {
    let dir = data().join("matches");
    // "-2": since 30.11.2026 also the towers and inhibitors, "-3": since 07.12.2026 the rune pages and
    // the patch (a further run fills only what is missing)
    let mark = dir.join("raw-filled-3");
    if mark.exists() || with(|c| c.read_only) {
        return;
    }
    std::thread::spawn(move || {
        let found = matches::from_raw(&dir);
        let n = if found.is_empty() {
            0
        } else {
            with(|c| c.mh.fill_from_raw(&found))
        };
        // the marker says how many games got it
        let _ = std::fs::write(&mark, format!("{n} games\n"));
        if n > 0 {
            lanes_rebuild();
            emit("matches-changed", json!({ "reload": true }));
        }
    });
}
pub(crate) static LANES_BUSY: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
pub(crate) fn lanes_rebuild() {
    use std::sync::atomic::Ordering;
    if LANES_BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    let dir = data().to_path_buf();
    std::thread::spawn(move || {
        let kinds = builds::kinds(&dir);
        let (t, b) = lanes::build_all(
            &[dir.join("matches"), dir.join("matches-others")],
            now_ms(),
            kinds,
        );
        if let Err(e) = store::write_atomic(&dir.join("lanes.json"), t.to_string().as_bytes()) {
            log_error("lanes", &e.to_string());
        }
        if let Err(e) = store::write_atomic(&dir.join("builds.json"), b.to_string().as_bytes()) {
            log_error("builds", &e.to_string());
        }
        LANES_BUSY.store(false, Ordering::SeqCst);
    });
}
/// Other players' games: loaded when Live needs them, let go when the window goes to the tray.
pub(crate) static OTHERS: Mutex<Option<matches::Matches>> = Mutex::new(None);
pub(crate) fn others<R>(f: impl FnOnce(&mut matches::Matches) -> R) -> R {
    let mut m = OTHERS.lock().unwrap_or_else(|e| e.into_inner());
    f(m.get_or_insert_with(|| {
        let dir = DATA
            .get()
            .cloned()
            .unwrap_or_default()
            .join("matches-others");
        matches::Matches::load_others(dir)
    }))
}
/// The window went to the tray: Live's memory goes (the index of other players' games, what was
/// noted about the players of the last game).
pub(crate) fn live_memory_free() {
    *OTHERS.lock().unwrap_or_else(|e| e.into_inner()) = None;
    scout(|s| *s = Scout::default());
    *LOOK.lock().unwrap_or_else(|e| e.into_inner()) = None;
    winsys::give_back_memory();
}
/// The storage limit of other players' games in bytes (Settings → Data; 5 GB unless set lower or
/// higher – there is no "unlimited")
pub(crate) fn others_limit() -> u64 {
    let mb = with(|c| {
        c.st.settings
            .get("othersLimit")
            .and_then(Value::as_str)
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0)
    });
    (if mb == 0 { 5000 } else { mb }) * 1_000_000
}
#[derive(Default)]
pub(crate) struct Scout {
    pub(crate) pruned_at: i64,
    pub(crate) targets: Vec<String>,
    /// per player of this game: when the match list was read, the mastery (cleared with a new game)
    pub(crate) listed: HashMap<String, i64>,
    pub(crate) mastery: HashMap<String, Value>,
    /// per player: lists that didn't come (tries, not again before)
    pub(crate) list_failed: HashMap<String, (u8, i64)>,
    /// game ids that couldn't be read (twice = given up)
    pub(crate) failed: HashMap<String, u8>,
    pub(crate) running: bool,
    // no round before this (the client refused much of the last one)
    pub(crate) pause_until: i64,
    /// when the players of this game came (scout.log counts from here), whether "all there" is logged
    pub(crate) started_at: i64,
    pub(crate) done_logged: bool,
}
pub(crate) static SCOUT: Mutex<Option<Scout>> = Mutex::new(None);
pub(crate) fn scout<R>(f: impl FnOnce(&mut Scout) -> R) -> R {
    f(SCOUT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(Scout::default))
}
/// Live's progress: per player (stored, noted) games, the totals, whether the game runs. Sent with
/// "scout-changed" and the answer of "scout-games" – not with the state, so a round doesn't send
/// (and the window doesn't redraw) everything.
pub(crate) fn scout_snapshot() -> Value {
    let (targets, running, listed) = scout(|s| {
        let l = s
            .targets
            .iter()
            .filter(|p| s.listed.contains_key(*p))
            .count();
        (s.targets.clone(), s.running, l)
    });
    if targets.is_empty() {
        return Value::Null;
    }
    let per: Obj = others(|o| {
        targets
            .iter()
            .map(|p| {
                let (d, n) = o.progress(p);
                (p.clone(), json!([d, n, o.timeline_done(p).0]))
            })
            .collect()
    });
    let (done, total, tl) = per.values().fold((0, 0, 0), |(a, b, c), v| {
        (
            a + v[0].as_u64().unwrap_or(0),
            b + v[1].as_u64().unwrap_or(0),
            c + v[2].as_u64().unwrap_or(0),
        )
    });
    // tl: games with their timeline too (the second pass)
    json!({ "players": per, "done": done, "total": total, "tl": tl, "running": running, "listed": listed, "of": targets.len() })
}
/// Own games by id, read from disk outside the lock; once more with fresh places when a rewrite
/// (removed account, shrinking) moved the lines in between.
pub(crate) async fn read_own_games(ids: Vec<String>) -> Vec<Value> {
    let mut got = vec![];
    for _ in 0..2 {
        let (file, entries) = with(|c| (c.mh.games_file(), c.mh.entries(&ids)));
        let n = entries.len();
        got = tokio::task::spawn_blocking(move || matches::read_entries(&file, &entries))
            .await
            .unwrap_or_default();
        if got.len() == n {
            break;
        }
    }
    got
}
/// Wakes the scouting loop at once (the player page opened another player).
pub(crate) static LOOK_KICK: tokio::sync::Notify = tokio::sync::Notify::const_new();
pub(crate) async fn scout_loop() {
    loop {
        tokio::select! {
            _ = sleep(1500) => {}
            _ = LOOK_KICK.notified() => {}
        }
        if riot::offline_test() {
            continue;
        }
        // in the tray: only while a game is on (Live's cards are ready when the window opens);
        // afterwards what Live kept in memory goes again
        if !win_shown() && !scout_phase_on() {
            if window().is_none() && OTHERS.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
                live_memory_free();
            }
            continue;
        }
        // other players' games are kept 90 days: the older ones go, once an hour
        let now = now_ms();
        if scout(|s| now - s.pruned_at > 3_600_000) {
            scout(|s| s.pruned_at = now);
            others(|o| o.prune_old(now));
        }
        // a round that did something: the next one right away (until there is nothing left)
        loop {
            if scout_round().await {
                emit("scout-changed", scout_snapshot());
            } else if look_round().await {
                let p = look(|l| l.puuid.clone());
                emit(
                    "player-changed",
                    json!({ "puuid": p, "progress": look_snapshot(&p) }),
                );
            } else {
                break;
            }
            if !win_shown() && !scout_phase_on() {
                break;
            }
            sleep(40).await;
        }
    }
}
pub(crate) fn puuids_of(list: &[&Value]) -> Vec<String> {
    list.iter()
        .flat_map(|t| t.as_array().into_iter().flatten())
        .filter_map(|p| p["puuid"].as_str())
        .filter(|p| !p.is_empty())
        .map(String::from)
        .collect()
}
/// One step of the plan; true when something changed.
pub(crate) async fn scout_round() -> bool {
    let phase = with(|c| c.live.phase.clone()).unwrap_or_default();
    let own: std::collections::HashSet<String> = with(|c| {
        c.st.accounts
            .iter()
            .map(|a| str_of(a, "puuid").to_string())
            .collect()
    });
    if now_ms() < scout(|s| s.pause_until) {
        return false;
    }
    let par = PAR_FAST;
    let (mut targets, list_len) = match phase.as_str() {
        "ChampSelect" => {
            scout(|s| s.running = false);
            let Some(cs) = riot::lcu("/lol-champ-select/v1/session", 3000, "GET").await else {
                return false;
            };
            (puuids_of(&[&cs["myTeam"]]), riot::HISTORY_MAX)
        }
        "GameStart" | "InProgress" | "Reconnect" => {
            // the loading screen's ranks first (loadranks.rs): the client is theirs until they came
            if crate::loadranks::ranks_first() {
                return false;
            }
            let running = scout(|s| s.running);
            // not in the loading screen: there League still answers at full speed
            if !running && riot::live_game_started().await {
                scout(|s| s.running = true);
                scout_log("the game runs (past the loading screen)");
                return true;
            }
            let Some(gs) = riot::lcu("/lol-gameflow/v1/session", 3000, "GET").await else {
                return false;
            };
            let gd = &gs["gameData"];
            // the enemies first: the own team's lists mostly came in champion select
            let one = puuids_of(&[&gd["teamOne"]]);
            let two = puuids_of(&[&gd["teamTwo"]]);
            let mine_one = one.iter().any(|p| own.contains(p));
            let (enemies, allies) = if mine_one { (two, one) } else { (one, two) };
            (
                enemies.into_iter().chain(allies).collect(),
                SCOUT_LIST_IN_GAME,
            )
        }
        "WaitingForStats" | "PreEndOfGame" | "EndOfGame" => {
            scout(|s| s.running = false);
            (scout(|s| s.targets.clone()), riot::HISTORY_MAX)
        }
        _ => {
            scout(|s| s.running = false);
            return false;
        }
    };
    targets.retain(|p| !own.contains(p));
    let mut seen = std::collections::HashSet::new();
    targets.retain(|p| seen.insert(p.clone()));
    if targets.is_empty() {
        return false;
    }
    let new_targets = scout(|s| {
        let ch = s.targets != targets;
        if ch {
            // another game: what was noted about players no longer in it goes
            s.listed.retain(|p, _| targets.contains(p));
            s.mastery.retain(|p, _| targets.contains(p));
            s.list_failed.retain(|p, _| targets.contains(p));
            s.failed.clear();
            s.targets = targets.clone();
            s.started_at = now_ms();
            s.done_logged = false;
        }
        ch
    });
    if new_targets {
        scout_log(&format!(
            "{} players ({phase}), window {}",
            targets.len(),
            if win_shown() { "open" } else { "in the tray" }
        ));
    }
    // stage A: match lists (and mastery) of everyone first – one list per round (the client reads
    // them one after the other anyway; a new phase is noticed between two lists)
    let now = now_ms();
    let next: Option<(String, usize)> = scout(|s| {
        let need: Vec<&String> = targets
            .iter()
            .filter(|p| s.listed.get(*p).is_none_or(|t| now - t > 1_800_000))
            .collect();
        let waiting = need.len();
        need.into_iter()
            .find(|p| s.list_failed.get(*p).is_none_or(|(_, at)| now >= *at))
            .map(|p| (p.clone(), waiting))
    });
    if let Some((p, waiting)) = next {
        let t0 = std::time::Instant::now();
        let (list, mast) = tokio::join!(
            riot::match_games_n(&p, list_len),
            riot::mastery_points_of(&p)
        );
        let n_games = list.as_ref().map_or(0, Vec::len);
        let tries = scout(|s| s.list_failed.get(&p).map_or(0, |f| f.0)) + 1;
        scout_log(&format!(
            "match list {}: {} in {} ms ({n_games} games, asked {list_len}{}) · lists left {}",
            targets.iter().position(|x| *x == p).map_or(0, |i| i + 1),
            if list.is_some() { "ok" } else { "no answer" },
            t0.elapsed().as_millis(),
            if tries > 1 {
                format!(", try {tries}")
            } else {
                String::new()
            },
            waiting - usize::from(list.is_some())
        ));
        if let Some(l) = &list {
            store_list(&p, l);
        }
        scout(|s| {
            if let Some(m) = mast {
                s.mastery.insert(p.clone(), m);
            }
            if list.is_some() || tries >= LIST_TRIES {
                s.listed.insert(p.clone(), now);
                s.list_failed.remove(&p);
            } else {
                // again a little later (the others first)
                s.list_failed
                    .insert(p.clone(), (tries, now_ms() + 2000 * i64::from(tries)));
            }
        });
        return true;
    }
    // stage B: their games' details – the players in turn, newest first; always `par` on their way;
    // stage C: then the timelines of the same games (the cards have every figure meanwhile)
    let failed = scout(|s| s.failed.clone());
    let ok_id = |id: &String| failed.get(id).copied().unwrap_or(0) < 2;
    let (details, timelines) = others(|o| (o.missing_for(&targets), o.timelines_for(&targets)));
    let details: Vec<String> = details.into_iter().filter(ok_id).collect();
    let timelines: Vec<String> = timelines.into_iter().filter(ok_id).collect();
    let stage_c = details.is_empty();
    let all = if stage_c { timelines } else { details };
    if all.is_empty() {
        if !scout(|s| std::mem::replace(&mut s.done_logged, true)) {
            let (done, total, tl) = others(|o| {
                targets.iter().fold((0, 0, 0), |(a, b, c), p| {
                    let (d, n) = o.progress(p);
                    (a + d, b + n, c + o.timeline_done(p).0)
                })
            });
            scout_log(&format!(
                "all there: {done} of {total} games with details, {tl} with their timeline"
            ));
        }
        return new_targets;
    }
    let left = all.len();
    let ids: Vec<String> = all.into_iter().take(ROUND_MAX).collect();
    let asked = ids.len();
    let t0 = std::time::Instant::now();
    use futures_util::StreamExt;
    let mut jobs = futures_util::stream::iter(ids.into_iter().map(|id| async move {
        let r = into_others_timed(&id, stage_c).await;
        (id, r)
    }))
    .buffer_unordered(par);
    let (mut ok, mut own, mut refused, mut busy, mut run) =
        (0usize, 0usize, 0usize, 0usize, 0usize);
    let (mut g_ms, mut tl_ms, mut g_max, mut tl_max, mut n_timed) = (0u64, 0u64, 0u64, 0u64, 0u64);
    let mut last_emit = now_ms();
    while let Some((id, r)) = jobs.next().await {
        match r {
            Ok((g, tl)) => {
                ok += 1;
                run = 0;
                if g == 0 && tl == 0 {
                    own += 1;
                } else {
                    n_timed += 1;
                    (g_ms, tl_ms) = (g_ms + g, tl_ms + tl);
                    (g_max, tl_max) = (g_max.max(g), tl_max.max(tl));
                }
            }
            // the client said no: twice and the game is given up
            Err(true) => {
                refused += 1;
                run += 1;
                scout(|s| *s.failed.entry(id).or_insert(0) += 1);
            }
            // no answer in time: busy – asked again later
            Err(false) => {
                busy += 1;
                run += 1;
            }
        }
        // a new phase, the window gone without a game, the client refusing: the next round decides
        let phase_now = with(|c| c.live.phase.clone()).unwrap_or_default();
        if phase_now != phase || (!win_shown() && !scout_phase_on()) || run >= par / 2 {
            break;
        }
        if now_ms() - last_emit > 400 {
            last_emit = now_ms();
            emit("scout-changed", scout_snapshot());
        }
    }
    drop(jobs);
    let limit = others_limit();
    others(|o| o.prune_to(limit));
    let avg = |sum: u64| sum.checked_div(n_timed).unwrap_or(0);
    scout_log(&format!(
        "{}: {ok}/{asked} in {} ms (par {par}{}), {own} from own history · details avg {} max {g_max} ms · timelines avg {} max {tl_max} ms · refused {refused} · no answer {busy} · left {}",
        if stage_c { "timelines" } else { "details" },
        t0.elapsed().as_millis(),
        if scout(|s| s.running) { ", game runs" } else { "" },
        avg(g_ms),
        avg(tl_ms),
        left.saturating_sub(ok)
    ));
    if run >= par / 2 {
        scout(|s| s.pause_until = now_ms() + BACK_OFF);
        scout_log(&format!("pause {BACK_OFF} ms: {run} in a row didn't come"));
    }
    true
}

/// A player's match list (the 200 newest, each with that player's own numbers) into the others'
/// store: noted for the player, each game as a lite game until its details come.
pub(crate) fn store_list(p: &str, l: &[Value]) {
    let short: Vec<Value> = l
        .iter()
        .map(|g| json!({ "id": g["gameId"], "t": g["gameCreation"], "q": g["queueId"] }))
        .collect();
    others(|o| {
        o.note(p, &short);
        for g in l.iter().filter_map(matches::lite) {
            o.insert_lite(&g);
        }
    });
}
// ---------- the player page: any player, looked at on their own ----------
// Like Live's scouting, for one player: the match list (200 newest, lite) with mastery and ranks
// first, then the details of every one of them (all queues), 4 at a time. Only when Live has nothing to
// do and no game is on; the same store (matches-others) and the same limits.
#[derive(Default)]
pub(crate) struct Look {
    pub(crate) puuid: String,
    pub(crate) listed_at: i64,
    pub(crate) listed: bool,
    pub(crate) info: Option<Value>,
    pub(crate) mastery: Option<Value>,
    pub(crate) failed: HashMap<String, u8>,
}
pub(crate) static LOOK: Mutex<Option<Look>> = Mutex::new(None);
pub(crate) fn look<R>(f: impl FnOnce(&mut Look) -> R) -> R {
    f(LOOK
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(Look::default))
}
/// The player page's progress: whether the list is read, (games with details, games that get them).
pub(crate) fn look_snapshot(p: &str) -> Value {
    let listed = look(|l| l.puuid == p && l.listed);
    let (done, total, tl) = others(|o| {
        let (d, n) = o.progress_all(p);
        (d, n, o.timeline_done(p).1)
    });
    json!({ "listed": listed, "done": done, "total": total, "tl": tl })
}
/// One step for the player page; true when something changed.
pub(crate) async fn look_round() -> bool {
    let (p, listed_at) = look(|l| (l.puuid.clone(), l.listed_at));
    // Live goes first (champion select, a game); nothing in the tray
    let champ_select = || with(|c| c.live.phase.as_deref() == Some("ChampSelect"));
    if p.is_empty() || game_on() || champ_select() || !win_shown() || with(|c| c.st.has(&p)) {
        return false;
    }
    let now = now_ms();
    if now - listed_at > 1_800_000 {
        let (l, m, info) = tokio::join!(
            riot::match_games(&p),
            riot::mastery_points_of(&p),
            live::player_info(&p)
        );
        let ok = l.is_some();
        if let Some(l) = &l {
            store_list(&p, l);
        }
        look(|x| {
            if x.puuid == p {
                // not read (League closed …): again in 15 s
                x.listed_at = if ok { now } else { now - 1_800_000 + 15_000 };
                x.listed |= ok;
                if m.is_some() {
                    x.mastery = m;
                }
                if info.is_some() {
                    x.info = info;
                }
            }
        });
        return ok;
    }
    // first every game's details (the page has every figure soon), then their timelines
    let failed = look(|l| l.failed.clone());
    let ok_id = |id: &String| failed.get(id).copied().unwrap_or(0) < 2;
    let (details, timelines) = others(|o| (o.missing_all(&p), o.timelines_all(&p)));
    let details: Vec<String> = details.into_iter().filter(ok_id).collect();
    let full = details.is_empty();
    let ids: Vec<String> = if full {
        timelines.into_iter().filter(ok_id).collect()
    } else {
        details
    };
    if ids.is_empty() {
        return false;
    }
    // always PAR_FAST games on their way: when one comes, the next starts (no waiting for the
    // slowest of a round); progress to the window now and then. Stops for another player, a game,
    // Live's own work, or when the client keeps refusing (the loop tries again after a pause).
    use futures_util::StreamExt;
    let mut jobs = futures_util::stream::iter(ids.into_iter().map(|id| async move {
        let ok = fetch_one_into_others(&id, full).await;
        (id, ok)
    }))
    .buffer_unordered(PAR_FAST);
    let (mut last_emit, mut refused) = (now_ms(), 0usize);
    while let Some((id, ok)) = jobs.next().await {
        match ok {
            Ok(()) => refused = 0,
            Err(no) => {
                refused += 1;
                if no {
                    look(|l| *l.failed.entry(id).or_insert(0) += 1);
                }
            }
        }
        let stop = look(|l| l.puuid != p) || game_on() || champ_select() || !win_shown();
        if stop || refused >= PAR_FAST / 2 {
            break;
        }
        if now_ms() - last_emit > 400 {
            last_emit = now_ms();
            emit(
                "player-changed",
                json!({ "puuid": p, "progress": look_snapshot(&p) }),
            );
        }
    }
    let limit = others_limit();
    others(|o| o.prune_to(limit));
    if refused >= PAR_FAST / 2 {
        sleep(BACK_OFF as u64).await;
    }
    true
}
/// One game into the others' store – from the own match history if it is there ((0, 0) ms), else
/// from the client: `full` false = the details alone (DETAILS_ONLY, the first pass), true = details
/// and timeline (the full game replaces the details). Ok: the ms the details and the timeline took;
/// Err(true): the client said no; Err(false): no answer in time (busy – asked again later).
pub(crate) async fn into_others_timed(id: &str, full: bool) -> Result<(u64, u64), bool> {
    if with(|c| c.mh.has(id)) {
        let ids = [id.to_string()];
        let games = with(|c| matches::read_entries(&c.mh.games_file(), &c.mh.entries(&ids)));
        others(|o| {
            for g in &games {
                o.insert(g);
            }
        });
        return if games.is_empty() {
            Err(true)
        } else {
            Ok((0, 0))
        };
    }
    if !full {
        let t = std::time::Instant::now();
        let g = riot::lcu_try(&format!("/lol-match-history/v1/games/{id}"), 20_000).await?;
        let ms = t.elapsed().as_millis() as u64;
        let mut c = matches::compact(&g).ok_or(true)?;
        c["v"] = json!(matches::DETAILS_ONLY);
        others(|o| o.insert(&c));
        return Ok((ms.max(1), 0));
    }
    let (g, g_ms, tl_ms, refused, tl_busy) = fetch_game_full(id.to_string()).await;
    if tl_busy {
        // the details stay; the timeline is asked again
        return Err(false);
    }
    let Some((g, _, _)) = g else {
        return Err(refused);
    };
    others(|o| o.insert(&g));
    Ok((g_ms.max(1), tl_ms))
}
/// One game into the others' store, the details only when `full` is false. Err(true): the client
/// said no; Err(false): no answer in time.
pub(crate) async fn fetch_one_into_others(id: &str, full: bool) -> Result<(), bool> {
    into_others_timed(id, full).await.map(|_| ())
}
