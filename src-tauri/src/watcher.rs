//! The watcher: keeps tiles fresh while League is open – ranks, profile, collection, Load.

use super::*;

// ---------- watcher: keeps tiles fresh while League is open ----------

pub(crate) fn stale_in(c: &Core, my_gen: u64) -> bool {
    c.busy || c.gen != my_gen
}

pub(crate) async fn tick() {
    // no window: the heavy caches go (game data); back as soon as it opens
    riot::set_tray(!win_shown());
    let my_gen = {
        let mut c = core();
        if c.busy || c.ticking {
            return;
        }
        c.ticking = true;
        c.gen
    };
    tick_inner(my_gen).await;
    with(|c| c.ticking = false);
}

pub(crate) fn merge_history(id: &str, hs: &riot::HistorySummary, own: bool) {
    with(|c| {
        if let Some(a) = c.st.account_mut(id) {
            if let Some(lp) = hs.last_played {
                a.insert("lastPlayed".into(), json!(lp));
            }
            accounts::merge_ranked_games(a, &hs.ranked);
            // normal games only matter while the account has no rank yet (own account: always)
            if own || !RANK_QUEUES.iter().any(|k| truthy(a.get(*k))) {
                let n = accounts::best_normals(a.get("normals"), &hs.normals);
                a.insert("normals".into(), n);
            }
        }
        c.mh.note(id, &hs.list);
    });
}

pub(crate) const IN_GAME: [&str; 3] = ["GameStart", "InProgress", "Reconnect"];
/// From a game (or its end screens) to the end screen or out of it: the game is over.
pub(crate) fn after_game(was: Option<&str>, now: &str) -> bool {
    const PLAYED: [&str; 6] = [
        "GameStart",
        "InProgress",
        "Reconnect",
        "WaitingForStats",
        "PreEndOfGame",
        "EndOfGame",
    ];
    was.is_some_and(|w| PLAYED.contains(&w))
        && matches!(now, "EndOfGame" | "Lobby" | "None" | "Matchmaking")
}
/// A game is on (loading screen or running) – the phase comes from the client's events the moment
/// it changes (else from the last tick): long request loops stop as soon as a game starts.
pub(crate) fn game_on() -> bool {
    with(|c| {
        c.live
            .phase
            .as_deref()
            .is_some_and(|p| IN_GAME.contains(&p))
    })
}
/// League must not be closed now (champion select or a game)
pub(crate) const RISKY_PHASES: [&str; 5] = [
    "ChampSelect",
    "GameStart",
    "InProgress",
    "Reconnect",
    "ReadyCheck",
];

/// Does League show a Vanguard error (VAN 193 …)? Asked every 10 s while it is open and no game
/// runs: the app offers to fix it (login.rs "fixVanguard").
async fn vanguard_check() {
    static ASKED: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
    let now = now_ms();
    if now - ASKED.load(std::sync::atomic::Ordering::Relaxed) < 10_000 {
        return;
    }
    ASKED.store(now, std::sync::atomic::Ordering::Relaxed);
    if riot::set_vanguard_bad(riot::vanguard_error().await) {
        push();
    }
}

pub(crate) async fn tick_inner(my_gen: u64) {
    let stale = || with(|c| c.busy || c.gen != my_gen);
    if let Some(tx) = EVENTS.get() {
        events::connect(riot::lockfile(), tx.clone());
    }
    // While a game runs, the League client is asked one single thing (the phase) – nothing that
    // could cost a frame. Ranks, history and the other accounts follow when the game is over.
    let first = riot::gameflow_phase().await;
    // League is open but didn't answer in time (busy – a long match list …): not "closed" at once;
    // only after a few ticks in a row (the player page said "League isn't open" while it was)
    {
        static MISSES: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
        use std::sync::atomic::Ordering;
        if first.is_none() && riot::lockfile().is_some() && with(|c| c.live.client_up) {
            if MISSES.fetch_add(1, Ordering::SeqCst) < 3 {
                return;
            }
        } else {
            MISSES.store(0, Ordering::SeqCst);
        }
    }
    if let Some(p) = first.as_deref().filter(|p| IN_GAME.contains(p)) {
        // also right after the app started (account not known yet): it is learnt after the game
        let changed = with(|c| {
            if stale_in(c, my_gen) {
                return None;
            }
            let ch = c.live.phase.as_deref() != Some(p);
            c.live.phase = Some(p.to_string());
            c.live.client_up = true;
            Some(ch)
        });
        if changed == Some(true) {
            push();
        }
        // the app started while a game runs: the Tab overlay comes too (once; on_phase checks)
        if changed.is_some() {
            crate::overlay::on_phase(p);
        }
        return;
    }
    let cur = if first.is_some() {
        riot::current_account().await
    } else {
        None
    };
    let (phase, rc) = if cur.is_some() {
        tokio::join!(riot::gameflow_phase(), async {
            riot::rc_login_state().await.subject
        })
    } else {
        (None, None)
    };
    if stale() {
        return;
    }
    let cur_id = cur.as_ref().map(|c| str_of(c, "puuid").to_string());
    if phase.as_deref() == Some("ReadyCheck")
        && with(|c| c.live.phase.as_deref() != Some("ReadyCheck"))
    {
        match_found();
    }
    let (new_puuid, changed) = with(|c| {
        let np = cur_id != c.live.puuid;
        let ch = np || phase != c.live.phase || rc != c.live.rc;
        // champion select seen here first (its event comes later or not at all): the builds'
        // automatic imports start from here too (the event's own start then finds one running)
        if phase.as_deref() == Some("ChampSelect") && c.live.phase.as_deref() != Some("ChampSelect")
        {
            tauri::async_runtime::spawn(crate::itemsets::champ_select_watch());
        }
        let waits = if cur_id == c.live.puuid {
            std::mem::take(&mut c.live.waits)
        } else {
            vec![]
        };
        c.live = Live {
            puuid: cur_id.clone(),
            phase: phase.clone(),
            client_up: cur.is_some(),
            waits,
            rc: rc.clone(),
        };
        (np, ch)
    });
    let Some(cur) = cur else {
        if riot::set_vanguard_bad(false) || changed {
            push();
        }
        return;
    };
    vanguard_check().await;
    let id = cur_id.unwrap();
    undo_offline().await;
    streamer_game(&id, false).await;
    streamer_me(&id, false).await;
    split_check().await;
    let now = now_ms();
    // first login of an account that was only saved so far; and: is it the one that was picked?
    let wrong = with(|c| {
        let e = c.expecting.take()?;
        let want = c.st.account(&e).cloned()?;
        let got = format!("{}#{}", str_of(&cur, "gameName"), str_of(&cur, "tagLine"));
        let want_name = format!("{}#{}", str_of(&want, "gameName"), str_of(&want, "tagLine"));
        let differs = if is_placeholder(&e) {
            // a saved login with a Riot ID: the login belongs to another account
            truthy(want.get("tagLine")) && !want_name.eq_ignore_ascii_case(&got)
        } else {
            e != id
        };
        if is_placeholder(&e) {
            resolve_placeholder(c, &e, &id);
        }
        differs.then_some((got, want_name))
    });
    if let Some((got, want)) = wrong {
        // no names in the log (it goes into diagnostics files)
        log_error("login", "signed in as another account than picked");
        emit(
            "toast",
            json!({ "key": "login.wrong", "vars": { "got": got, "want": want }, "err": true }),
        );
    }
    let (known, pending_add) = with(|c| (c.st.has(&id), c.pending_add));
    // an account of the app's only: a friend signing in on this PC keeps their game settings and item
    // sets (review 2026-12-12)
    if new_puuid && (known || pending_add) {
        // its original game settings are kept the first time, its profile goes on (gamecfg.rs);
        tauri::async_runtime::spawn(gamecfg::on_sign_in(id.clone()));
        // and the shared item sets (itemsets.rs)
        tauri::async_runtime::spawn(itemsets::on_sign_in(id.clone()));
    }
    if known || pending_add {
        upsert(cur.clone());
        with(|c| c.st.active = Some(id.clone()));
        if new_puuid {
            with(|c| c.no_persist = None);
            auto_load_ask(&id);
        }
        let skip = with(|c| c.no_persist.as_deref() == Some(id.as_str()));
        if pending_add || new_puuid || (!skip && !session_file(&id).exists()) {
            store_session(&id).await;
        }
        if let Some((u, p)) = with(|c| {
            if c.pending_add {
                c.pending_cred.clone()
            } else {
                None
            }
        }) {
            if !store_cred(&id, &u, &p) {
                emit("toast", json!("m.credSaveFailed"));
            }
        }
        // profile details of the signed-in account, every 5 minutes – every 30 seconds while the
        // collection is incomplete (right after a login the client often hasn't loaded it yet)
        let incomplete = with(|c| {
            c.st.account(&id).is_some_and(|a| {
                let coll = a.get("coll");
                coll.and_then(|x| x.get("champs")).is_none()
                    || coll.and_then(|x| x.get("skins")).is_none()
            })
        });
        let every = if incomplete { 30_000 } else { 300_000 };
        if new_puuid || with(|c| now - c.last_profile_at > every) {
            with(|c| c.last_profile_at = now);
            let (p, hs, elig, notices, rview, lps) = tokio::join!(
                riot::profile_data(&cur),
                riot::history_summary(&id),
                riot::ranked_eligibility(),
                riot::leaver_notices(),
                riot::restriction_view(),
                riot::lp_notifications()
            );
            if stale() {
                return;
            }
            let mast_line = with(|c| {
                let mut line = None;
                if let Some(a) = c.st.account_mut(&id) {
                    // the LP of its games from League's end screens (missed events too)
                    accounts::note_lp(a, &lps, now);
                    let mut prof = a
                        .get("profile")
                        .and_then(Value::as_object)
                        .cloned()
                        .unwrap_or_default();
                    let mut p = p;
                    // part by part: what the client couldn't tell yet keeps its last good answer
                    if let Some(Value::Object(new)) = p.remove("_coll") {
                        let c = a.entry("coll").or_insert_with(|| json!({}));
                        if !c.is_object() {
                            *c = json!({});
                        }
                        let c = c.as_object_mut().unwrap();
                        let good = new.contains_key("champs") || new.contains_key("skins");
                        for (k, v) in new {
                            // the older date stays (right after a login the inventory may be incomplete)
                            if k == "since"
                                && c.get("since")
                                    .and_then(Value::as_str)
                                    .is_some_and(|had| v.as_str().is_none_or(|n| had <= n))
                            {
                                continue;
                            }
                            // the counts too: a number the client didn't tell keeps the last one
                            if let (Value::Object(add), Some(Value::Object(had))) =
                                (&v, c.get_mut("counts").filter(|_| k == "counts"))
                            {
                                had.extend(add.clone());
                            } else if k != "at" || good {
                                c.insert(k, v);
                            }
                        }
                    }
                    // every champion's mastery; what changed goes to the account's mastery history
                    if let Some(new) = p.remove("_mast") {
                        line = ops::mastery_changes(a.get("mast"), &new);
                        a.insert("mast".into(), new);
                    }
                    prof.extend(p);
                    a.insert("profile".into(), Value::Object(prof));
                    // the low priority queue: the restriction view tells it best (wait per game and
                    // games left, also without queueing); else the LeaverBuster notices
                    match rview {
                        Some((secs, games)) => {
                            ops::set_low_prio(a, Some(secs), Some(games), now);
                        }
                        None => {
                            let games = notices.iter().find_map(|n| n["games"].as_i64());
                            ops::set_low_prio(a, None, Some(games), now);
                        }
                    }
                    if let Some((check, mut pens)) = elig {
                        a.insert("rankedCheck".into(), check);
                        // the low priority queue has its own mark (games / wait per game)
                        pens.extend(notices.into_iter().filter(|n| n["games"].is_null()));
                        ops::set_penalties(a, pens, now);
                    }
                }
                line
            });
            if let Some(line) = mast_line {
                append_mastery(&id, &line);
            }
            load_step("mast", 0, 0);
            if let Some(hs) = hs {
                merge_history(&id, &hs, true);
            }
        }
        with(|c| {
            c.pending_add = false;
            c.pending_cred = None;
            if !c.login.is_null() {
                c.login_token += 1;
                c.login = Value::Null;
            }
        });
        save();
    } else if changed {
        push();
    }

    // lobby / queue: the low priority queue or a dodge timer shows up here
    if matches!(phase.as_deref(), Some("Lobby" | "Matchmaking")) {
        // who is in the own lobby: a party in the game that follows (Live)
        live::watch_party().await;
        let (waits, low) = riot::queue_wait_now().await;
        let changed = with(|c| {
            let lp =
                c.st.account_mut(&id)
                    .is_some_and(|a| ops::set_low_prio(a, low, None, now));
            let ch = c.live.waits != waits || lp;
            if ch {
                c.live.waits = waits.clone();
                if let Some(a) = c.st.account_mut(&id) {
                    let mut list: Vec<Value> = a
                        .get("penalties")
                        .and_then(|p| p["list"].as_array().cloned())
                        .unwrap_or_default();
                    list.retain(|p| !waits.iter().any(|w| w["code"] == p["code"]));
                    list.extend(waits.iter().cloned());
                    ops::set_penalties(a, list, now);
                }
            }
            ch
        });
        if changed {
            save();
        }
    } else if with(|c| !c.live.waits.is_empty()) {
        with(|c| c.live.waits.clear());
        push();
    }

    if phase.as_deref().is_some_and(|p| IN_GAME.contains(&p)) {
        parties::keep_lobby().await;
    }

    // the other saved accounts of the same region: every 2 minutes, 5 when hidden
    let every = if win_shown() { 120_000 } else { 300_000 };
    let due = with(|c| {
        now - c.last_rank_sweep > every || c.st.accounts.iter().any(|a| truthy(a.get("needsInfo")))
    });
    if due {
        with(|c| c.last_rank_sweep = now);
        let region = str_of(&cur, "region").to_string();
        let list: Vec<Obj> = with(|c| c.st.accounts.clone());
        let n = list.len();
        for (i, a) in list.into_iter().enumerate() {
            if stale() || game_on() {
                return;
            }
            load_step("ranks", i, n);
            let aid = str_of(&a, "puuid").to_string();
            with(|c| {
                if let Some(x) = c.st.account_mut(&aid) {
                    x.remove("needsInfo");
                }
            });
            if truthy(a.get("placeholder")) {
                if !truthy(a.get("tagLine")) {
                    continue;
                }
                if let Some(hit) =
                    riot::lookup_riot_id(str_of(&a, "gameName"), str_of(&a, "tagLine")).await
                {
                    if !stale() && with(|c| c.st.has(&aid)) {
                        let hid = str_of(&hit, "puuid").to_string();
                        with(|c| resolve_placeholder(c, &aid, &hid));
                        mark_quick(&hid);
                        upsert(hit);
                    }
                }
                continue;
            }
            let ar = str_of(&a, "region");
            if aid == id || (!ar.is_empty() && ar != region) {
                continue;
            }
            let r = riot::ranked_for(&aid, false).await;
            let s = riot::summoner_by_puuid(&aid).await;
            if stale() || !with(|c| c.st.has(&aid)) {
                continue;
            }
            if r.is_some() || s.is_some() {
                let mut u = obj(json!({ "puuid": aid }));
                u.extend(r.unwrap_or_default());
                if let Some(s) = s {
                    u.insert("iconId".into(), s["profileIconId"].clone());
                    u.insert("level".into(), s["summonerLevel"].clone());
                    let gn = s["gameName"]
                        .as_str()
                        .filter(|x| !x.is_empty())
                        .unwrap_or(str_of(&a, "gameName"));
                    let tl = s["tagLine"]
                        .as_str()
                        .filter(|x| !x.is_empty())
                        .unwrap_or(str_of(&a, "tagLine"));
                    u.insert("gameName".into(), json!(gn));
                    u.insert("tagLine".into(), json!(tl));
                }
                upsert(u);
            }
            let due = with(|c| now_ms() - c.history_at.get(&aid).copied().unwrap_or(0) > 1_800_000);
            if let Some(hs) = if due {
                riot::history_summary(&aid).await
            } else {
                None
            } {
                with(|c| c.history_at.insert(aid.clone(), now_ms()));
                merge_history(&aid, &hs, false);
            }
        }
        save();
    }
    if !stale() && !game_on() && !with(|c| c.mh.missing().is_empty()) {
        let got = fill_games(if win_shown() { 8 } else { 3 }).await;
        if got > 0 && win_shown() {
            emit("matches-changed", Value::Null);
        }
    }
    // older Summoner's Rift games get their positions – only while the window is open
    if !stale() && !game_on() && win_shown() {
        let ids: Vec<String> = with(|c| {
            let failed = &c.failed_games;
            c.mh.outdated(64)
                .into_iter()
                .filter(|id| failed.get(id).copied().unwrap_or(0) < 2)
                .take(4)
                .collect()
        });
        if !ids.is_empty() && fetch_games(ids).await > 0 {
            emit("matches-changed", Value::Null);
        }
    }
}

/// The steps of "Load", in order (the window names them).
pub(crate) const LOAD_STEPS: [&str; 5] = ["coll", "mast", "ranks", "lists", "games"];
/// "Load" reached a step (only while it runs; the tick calls this too).
pub(crate) fn load_step(step: &str, done: usize, total: usize) {
    let moved = with(|c| {
        if !c.loading.is_object() {
            return false;
        }
        let n = LOAD_STEPS.iter().position(|s| *s == step).unwrap_or(0) + 1;
        c.loading["step"] = json!(step);
        c.loading["n"] = json!(n);
        c.loading["done"] = json!(done);
        c.loading["total"] = json!(total);
        true
    });
    if moved {
        push();
    }
}

/// "Load": everything the client has for the signed-in account at once – collection and mastery
/// (the profile), ranks of every account, then the new games. Every Load button shows this one run.
pub(crate) async fn load_all() -> Value {
    let before = with(|c| c.mh.count());
    // the profile and the rank sweep run in the next tick; one that is running now may have read
    // before this: wait for it (up to 20 s), then tick
    with(|c| {
        c.last_profile_at = 0;
        c.last_rank_sweep = 0;
    });
    load_step("coll", 0, 0);
    for _ in 0..200 {
        if !with(|c| c.ticking) {
            break;
        }
        sleep(100).await;
    }
    tick().await;
    // right after a login the client may not have its champion list yet: read again (a few times)
    for _ in 0..4 {
        let has = with(|c| {
            c.live
                .puuid
                .clone()
                .and_then(|p| {
                    c.st.account(&p)
                        .map(|a| a.get("coll").and_then(|x| x.get("champs")).is_some())
                })
                .unwrap_or(true)
        });
        if has {
            break;
        }
        sleep(2500).await;
        with(|c| c.last_profile_at = 0);
        tick().await;
    }
    let in_game = || {
        with(|c| {
            !c.live.client_up
                || c.live
                    .phase
                    .as_deref()
                    .is_some_and(|p| IN_GAME.contains(&p))
        })
    };
    // every account's match list on this server: the 200 newest games the client hands out (paging
    // doesn't work – it answers every later request with the first page, see riot::HISTORY_MAX)
    let (accs, region) = with(|c| {
        let region = c
            .live
            .puuid
            .clone()
            .and_then(|p| c.st.account(&p).map(|a| str_of(a, "region").to_string()))
            .unwrap_or_default();
        (c.st.accounts.clone(), region)
    });
    let accs: Vec<String> = accs
        .iter()
        .filter(|a| {
            let r = str_of(a, "region");
            !truthy(a.get("placeholder")) && (region.is_empty() || r.is_empty() || r == region)
        })
        .map(|a| str_of(a, "puuid").to_string())
        .collect();
    for (i, id) in accs.iter().enumerate() {
        load_step("lists", i, accs.len());
        if in_game() {
            break;
        }
        if let Some(list) = riot::match_list(id, 0, riot::HISTORY_MAX - 1).await {
            with(|c| c.mh.note(id, &list));
        }
    }
    // then the details of every game missing them, and of games stored in an older format
    let todo: Vec<String> = with(|c| {
        let failed = &c.failed_games;
        let mut ids = c.mh.missing();
        ids.extend(c.mh.outdated(usize::MAX));
        ids.dedup();
        ids.into_iter()
            .filter(|id| failed.get(id).copied().unwrap_or(0) < 2)
            .collect()
    });
    let total = todo.len();
    load_step("games", 0, total);
    for (i, chunk) in todo.chunks(4).enumerate() {
        if in_game() {
            break;
        }
        fetch_games(chunk.to_vec()).await;
        load_step("games", ((i + 1) * 4).min(total), total);
        if i % 5 == 4 {
            emit("matches-changed", Value::Null);
        }
    }
    if total > 0 {
        emit("matches-changed", Value::Null);
    }
    let r = with(|c| {
        let me = c.live.puuid.clone().unwrap_or_default();
        let a = c.st.account(&me);
        let len = |k: &str, sub: &str| {
            a.and_then(|a| a.get(k))
                .and_then(|x| x.get(sub))
                .map(|x| match x {
                    Value::Array(v) => v.len(),
                    Value::Object(o) => o.len(),
                    _ => 0,
                })
                .unwrap_or(0)
        };
        let r = json!({ "ok": true, "puuid": me, "champs": len("coll", "champs"), "skins": len("coll", "skins"),
            "mastery": len("mast", "champs"), "games": c.mh.count().saturating_sub(before) });
        c.loading = Value::Null;
        r
    });
    push();
    lanes_rebuild();
    r
}

pub(crate) async fn fill_games(max: usize) -> usize {
    let ids: Vec<String> = with(|c| {
        let failed = &c.failed_games;
        c.mh.missing()
            .into_iter()
            .filter(|id| failed.get(id).copied().unwrap_or(0) < 2)
            .take(max)
            .collect()
    });
    fetch_games(ids).await
}
/// One game from the client: its details, compacted, with the parts of its timeline we keep –
/// and the client's raw answers (details, timeline) for the own games' archive.
pub(crate) async fn fetch_game(id: String) -> Option<(Value, Value, Option<Value>)> {
    fetch_game_full(id).await.0
}
pub(crate) type Fetched = Option<(Value, Value, Option<Value>)>;
/// fetch_game, plus how long the details and the timeline took (ms) – for the scout log – whether
/// the client really said no to the game (an error status), and whether the timeline didn't come in
/// time. No answer in time is no "no": during a game the client answers slowly and reads match lists
/// one at a time, everything else waits meanwhile.
pub(crate) async fn fetch_game_full(id: String) -> (Fetched, u64, u64, bool, bool) {
    // the game and its timeline at the same time (the timeline is only used when the game came)
    let timed = |path: String| async move {
        let t = std::time::Instant::now();
        let r = riot::lcu_try(&path, 20_000).await;
        (r, t.elapsed().as_millis() as u64)
    };
    let ((g, g_ms), (tl, tl_ms)) = tokio::join!(
        timed(format!("/lol-match-history/v1/games/{id}")),
        timed(format!("/lol-match-history/v1/game-timelines/{id}"))
    );
    let tl_busy = tl == Err(false);
    let g = match g {
        Ok(g) => g,
        Err(refused) => return (None, g_ms, tl_ms, refused, tl_busy),
    };
    let Some(mut c) = matches::compact(&g) else {
        return (None, g_ms, tl_ms, true, tl_busy);
    };
    let pids = matches::participant_ids(&g);
    let tl = tl.ok();
    if let Some(tl) = &tl {
        matches::add_timeline(&mut c, tl, &pids);
    }
    (Some((c, g, tl)), g_ms, tl_ms, false, tl_busy)
}
/// The own games: one after the other, stopping when a game starts (Live's scouting has its own pace).
pub(crate) async fn fetch_games(ids: Vec<String>) -> usize {
    let mut got = 0;
    for id in ids {
        if game_on() {
            break;
        }
        match fetch_game(id.clone()).await {
            Some((c, raw, tl)) => {
                if with(|c2| {
                    let new = c2.mh.insert(&c);
                    if new {
                        c2.mh.append_raw(&id, &raw, tl.as_ref());
                    }
                    new
                }) {
                    got += 1;
                }
            }
            None => with(|c| *c.failed_games.entry(id).or_insert(0) += 1),
        }
    }
    got
}

/// When the ranked split ends (the Accounts page shows the days left): asked every 3 hours while
/// League is open and kept in the settings, so it is there with League closed too.
static SPLIT_AT: Mutex<i64> = Mutex::new(0);
async fn split_check() {
    let now = now_ms();
    {
        let mut last = SPLIT_AT.lock().unwrap_or_else(|e| e.into_inner());
        if now - *last < 3 * 3_600_000 {
            return;
        }
        *last = now;
    }
    let Some(info) = riot::get("/lol-seasons/v1/season/product/LOL")
        .await
        .and_then(|v| ops::split_of(&v))
    else {
        // asked again in a minute (League may still be starting)
        *SPLIT_AT.lock().unwrap_or_else(|e| e.into_inner()) = now - 3 * 3_600_000 + 60_000;
        return;
    };
    let changed = with(|c| {
        if c.st.settings.get("split") == Some(&info) {
            return false;
        }
        c.st.settings.insert("split".into(), info);
        true
    });
    if changed {
        save();
    }
}
