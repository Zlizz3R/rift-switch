//! What the window asks for: every channel of the one `call` command.

use super::*;

/// A setting takes a (cleaned) value, with what hangs on it.
fn put_setting(k: &str, v: Value) {
    let v_on = v == json!(true);
    with(|c| c.st.settings.insert(k.into(), v));
    if k == "uiScale" {
        apply_scale();
    }
    if k == "tabCoin" || crate::overlay::look_list(k).is_some() {
        crate::overlay::restyle();
    }
    if k == "statsAuto" {
        crate::itemsets::set_stats_auto(v_on);
    }
    // an auto-import switched on in champion select starts at once
    if matches!(k, "runesAuto" | "spellsAuto" | "statsAuto")
        && with(|c| c.live.phase.as_deref() == Some("ChampSelect"))
    {
        tauri::async_runtime::spawn(crate::itemsets::champ_select_watch());
    }
    if k == "autostart" {
        apply_autostart();
    }
    if k == "streamSound" {
        crate::stream::set_sound(v_on);
    }
    if k == "streamerGame" {
        if let Some(id) = with(|c| c.live.puuid.clone()) {
            tauri::async_runtime::spawn(async move { streamer_game(&id, true).await });
        }
    }
    if k == "streamerMe" {
        if let Some(id) = with(|c| c.live.puuid.clone()) {
            tauri::async_runtime::spawn(async move { streamer_me(&id, true).await });
        }
    }
}
/// After a change: an overlay switched on during a game comes at once (each one starts only on a phase).
fn settings_changed() {
    if let Some(p) = with(|c| c.live.phase.clone()) {
        crate::overlay::on_phase(&p);
    }
    save();
}

pub(crate) async fn dispatch(ch: &str, args: Vec<Value>) -> Value {
    let a = |i: usize| args.get(i).cloned().unwrap_or(Value::Null);
    let s = |i: usize| {
        args.get(i)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    match ch {
        "get-state" => {
            let pending = with(|c| {
                c.last_pushed = 0;
                c.after_load_switch.take()
            });
            if let Some(id) = pending {
                tauri::async_runtime::spawn(async move {
                    sleep(300).await;
                    emit("tray-switch", json!(id));
                });
            }
            with(|c| snapshot(c))
        }
        "unlock" => {
            let _one = UNLOCKING.lock().await;
            let fails = with(|c| c.unlock_fails);
            sleep((400 * fails as u64).min(5000)).await; // slows down guessing
            let (lock, pass) = (with(|c| c.st.lock.clone()), s(0));
            let ok = tokio::task::spawn_blocking(move || {
                let ok = secrets::lock_matches(lock.as_ref(), Some(&pass));
                let key = lock
                    .as_ref()
                    .filter(|_| ok)
                    .and_then(|l| l["ksalt"].as_str())
                    .and_then(|ks| secrets::login_key(&pass, ks));
                (ok, key)
            })
            .await
            .unwrap_or((false, None));
            let (ok, key) = ok;
            with(|c| {
                if ok {
                    c.unlock_fails = 0;
                    c.locked = false;
                    c.last_pushed = 0;
                    if key.is_some() {
                        c.login_key = key;
                    }
                } else {
                    c.unlock_fails += 1;
                }
            });
            if ok {
                check_creds(); // sealed logins are readable again
                push();
                update_tray();
            }
            json!(ok)
        }
        "lock" => {
            let (what, pass, old) = (s(0), a(1), a(2));
            match what.as_str() {
                "now" => {
                    lock_now();
                    json!(true)
                }
                "set" => {
                    let Some(p) = pass
                        .as_str()
                        .filter(|p| p.chars().count() >= 4)
                        .map(String::from)
                    else {
                        return json!(false);
                    };
                    let lock = with(|c| c.st.lock.clone());
                    let sealed = with(|c| sealed_on(c));
                    let made = tokio::task::spawn_blocking(move || {
                        if lock.is_some() && !secrets::lock_matches(lock.as_ref(), old.as_str()) {
                            None
                        } else {
                            let mut l = secrets::make_lock(&p);
                            let ks = secrets::new_key_salt();
                            let key = secrets::login_key(&p, &ks);
                            l["ksalt"] = json!(ks);
                            if sealed {
                                l["sealLogins"] = json!(true);
                            }
                            Some((l, key))
                        }
                    })
                    .await
                    .ok()
                    .flatten();
                    match made {
                        Some((l, key)) => {
                            let logins = all_creds(); // read with the old key
                            let before = with(|c| {
                                let b = (c.st.lock.clone(), c.login_key);
                                c.st.lock = Some(l);
                                c.login_key = key;
                                b
                            });
                            if sealed && !rewrite_creds(&logins) {
                                // the logins stay sealed with the old password: so does the lock
                                with(|c| (c.st.lock, c.login_key) = before);
                                return json!(false);
                            }
                            save();
                            json!(true)
                        }
                        None => json!(false),
                    }
                }
                "off" => {
                    let lock = with(|c| c.st.lock.clone());
                    let ok = lock.is_none()
                        || tokio::task::spawn_blocking(move || {
                            secrets::lock_matches(lock.as_ref(), pass.as_str())
                        })
                        .await
                        .unwrap_or(false);
                    if ok {
                        let logins = all_creds();
                        let before = with(|c| c.st.lock.take());
                        if !rewrite_creds(&logins) {
                            with(|c| c.st.lock = before); // logins still sealed: the lock stays
                            return json!(false);
                        }
                        with(|c| c.login_key = None);
                        save();
                    }
                    json!(ok)
                }
                // logins additionally sealed with the app password: on / off (asks the password)
                "seal" | "unseal" => {
                    let Some(l) = with(|c| c.st.lock.clone()) else {
                        return json!(false);
                    };
                    let p = pass.as_str().unwrap_or("").to_string();
                    let l2 = l.clone();
                    let key = tokio::task::spawn_blocking(move || {
                        if !secrets::lock_matches(Some(&l2), Some(&p)) {
                            return None;
                        }
                        let ks = l2["ksalt"]
                            .as_str()
                            .map(String::from)
                            .unwrap_or_else(secrets::new_key_salt);
                        secrets::login_key(&p, &ks).map(|k| (k, ks))
                    })
                    .await
                    .ok()
                    .flatten();
                    let Some((key, ks)) = key else {
                        return json!(false);
                    };
                    let logins = all_creds();
                    let before = with(|c| {
                        let b = (c.st.lock.clone(), c.login_key);
                        c.login_key = Some(key);
                        if let Some(lock) = c.st.lock.as_mut() {
                            lock["ksalt"] = json!(ks);
                            lock["sealLogins"] = json!(what == "seal");
                        }
                        b
                    });
                    let ok = rewrite_creds(&logins);
                    if !ok {
                        with(|c| (c.st.lock, c.login_key) = before);
                    }
                    save();
                    json!(ok)
                }
                _ => json!(false),
            }
        }
        // a saved password, shown in the login details: only after Windows confirms it's you
        // (or with the app password where Windows Hello isn't set up)
        "reveal-pass" => {
            let id = s(0);
            if !is_id(&id) {
                return json!({ "ok": false });
            }
            match confirm_owner(a(1).as_str(), "reveal.why").await {
                Some(true) => {}
                Some(false) => return json!({ "ok": false }),
                None => return json!({ "ok": false, "noHello": true }),
            }
            match load_cred(&id) {
                Some((_, p)) => json!({ "ok": true, "p": p }),
                None => json!({ "ok": false }),
            }
        }
        "get-history" => with(|c| {
            c.st.account(&s(0))
                .and_then(|a| a.get("history").cloned())
                .unwrap_or(json!([]))
        }),
        // the overview page: LP history and ranked games of every real account at once
        "dashboard" => with(|c| {
            let list: Vec<Value> =
                c.st.accounts
                    .iter()
                    .filter(|a| !truthy(a.get("placeholder")))
                    .map(|a| {
                        json!({ "puuid": str_of(a, "puuid"),
                        "history": a.get("history").cloned().unwrap_or(json!([])),
                        "games": a.get("rankedGames").cloned().unwrap_or(json!([])),
                        "lp": a.get("lpGames").cloned().unwrap_or(json!({})) })
                    })
                    .collect();
            Value::Array(list)
        }),
        // the collection page: what every account owns (as of its last login)
        "collections" => with(|c| {
            let list: Vec<Value> =
                c.st.accounts
                    .iter()
                    .filter(|a| a.get("coll").is_some_and(Value::is_object))
                    .map(|a| {
                        let mut x = a["coll"].clone();
                        x["puuid"] = json!(str_of(a, "puuid"));
                        x
                    })
                    .collect();
            Value::Array(list)
        }),
        // the mastery page: every champion's points per account (as of its last reading)
        "masteries" => with(|c| {
            let list: Vec<Value> =
                c.st.accounts
                    .iter()
                    .filter(|a| a.get("mast").is_some_and(Value::is_object))
                    .map(|a| {
                        let mut x = a["mast"].clone();
                        x["puuid"] = json!(str_of(a, "puuid"));
                        if let Some(d) = ops::account_since(a.get("coll")) {
                            x["since"] = json!(d);
                        }
                        x
                    })
                    .collect();
            Value::Array(list)
        }),
        // the readings of each account's mastery (for the play time estimate): { puuid: [lines] }
        "mastery-history" => {
            let ids: Vec<String> = with(|c| {
                c.st.accounts
                    .iter()
                    .filter(|a| a.get("mast").is_some())
                    .map(|a| str_of(a, "puuid").to_string())
                    .collect()
            });
            Value::Object(
                ids.into_iter()
                    .map(|id| {
                        let h = read_mastery(&id);
                        (id, Value::Array(h))
                    })
                    .collect(),
            )
        }
        // a rank goal per account and queue: Solo/Duo in "goal", the others in "goals"
        "goal" => {
            let goal = ops::goal_of(&a(1));
            let q = s(2);
            if with(|c| {
                c.st.account_mut(&s(0))
                    .map(|a| {
                        if q.is_empty() || q == "solo" {
                            match goal {
                                Some(g) => a.insert("goal".into(), g),
                                None => a.remove("goal"),
                            };
                        } else if RANK_QUEUES.contains(&q.as_str()) {
                            let gs = a.entry("goals").or_insert_with(|| json!({}));
                            if !gs.is_object() {
                                *gs = json!({});
                            }
                            let gs = gs.as_object_mut().unwrap();
                            match goal {
                                Some(g) => gs.insert(q.clone(), g),
                                None => gs.remove(&q),
                            };
                        }
                    })
                    .is_some()
            }) {
                save();
            }
            Value::Null
        }
        // earlier seasons entered by hand (kept apart, marked as such)
        "seasons-set" => {
            let list = ops::seasons_of(&a(1));
            let ok = with(|c| {
                c.st.account_mut(&s(0))
                    .map(|a| {
                        if list.is_empty() {
                            a.remove("seasonsManual");
                        } else {
                            a.insert("seasonsManual".into(), json!(list));
                        }
                    })
                    .is_some()
            });
            if ok {
                save();
                push();
            }
            json!({ "ok": ok })
        }
        "ranked-games" => with(|c| {
            c.st.account(&s(0))
                .and_then(|a| a.get("rankedGames").cloned())
                .unwrap_or(json!([]))
        }),
        "switch" => with_busy(switch_to(s(0), true)).await,
        "add-new" => with_busy(do_add_new(a(0))).await,
        "add-saved" => do_add_saved(a(0)).await,
        "add-current" => {
            with_busy(async {
                with(|c| c.gen += 1);
                let Some(cur) = riot::current_account().await else {
                    return err_key("m.notLoggedIn");
                };
                let id = str_of(&cur, "puuid").to_string();
                upsert(cur);
                with(|c| c.st.active = Some(id.clone()));
                let stored = store_session(&id).await;
                save();
                if stored {
                    json!({ "ok": true, "puuid": id })
                } else {
                    err_key("m.noSessionFound")
                }
            })
            .await
        }
        "cancel-add" => {
            with(|c| {
                c.pending_add = false;
                c.pending_cred = None;
                c.login_token += 1;
                c.login = Value::Null;
            });
            push();
            Value::Null
        }
        "fix-mismatch" => {
            let (phase, rc) = with(|c| (c.live.phase.clone(), c.live.rc.clone()));
            if phase.as_deref().is_some_and(|p| RISKY_PHASES.contains(&p)) {
                return json!({ "ok": false, "risky": true });
            }
            let Some(rc) = rc else {
                return json!({ "ok": false });
            };
            let pl = with(|c| pl_of(c.st.account(&rc)));
            with_busy(async move {
                riot::close_league_only().await;
                tauri::async_runtime::spawn(auto_play(pl));
                json!({ "ok": true })
            })
            .await
        }
        "show-riot-client" => {
            riot::show_riot_client();
            Value::Null
        }
        "dismiss-login" => {
            with(|c| c.login_token += 1);
            set_login(Value::Null);
            Value::Null
        }
        "cancel-switch" => {
            with(|c| {
                c.login_token += 1;
                c.play_token += 1;
                c.login = Value::Null;
            });
            sw_clear();
            Value::Null
        }
        // the password never goes back to the window – only the username, for the edit form
        "get-cred-user" => {
            let id = s(0);
            json!(if is_id(&id) {
                load_cred(&id).map(|c| c.0).unwrap_or_default()
            } else {
                String::new()
            })
        }
        "set-cred" => do_set_cred(s(0), a(1)).await,
        "del-cred" => {
            let id = s(0);
            if is_id(&id) {
                let _ = std::fs::remove_file(cred_file(&id));
                with(|c| {
                    if let Some(a) = c.st.account_mut(&id) {
                        a.insert("hasCred".into(), json!(false));
                    }
                });
                save();
            }
            Value::Null
        }
        "remove" => {
            let id = s(0);
            if is_id(&id) {
                with(|c| {
                    c.gen += 1;
                    c.st.accounts.retain(|a| str_of(a, "puuid") != id);
                    c.mh.forget(&id);
                    if c.st.active.as_deref() == Some(id.as_str()) {
                        c.st.active = None;
                    }
                });
                let _ = std::fs::remove_file(session_file(&id));
                let _ = std::fs::remove_file(cred_file(&id));
                let _ = std::fs::remove_file(mastery_file(&id));
                gamecfg::forget(&id);
                itemsets::forget(&id);
                save();
            }
            Value::Null
        }
        "note" => {
            let note: String = match a(1) {
                Value::String(x) => x,
                Value::Null => String::new(),
                v => v.to_string(),
            }
            .chars()
            .take(24)
            .collect();
            if with(|c| {
                c.st.account_mut(&s(0))
                    .map(|a| a.insert("note".into(), json!(note)))
                    .is_some()
            }) {
                save();
            }
            Value::Null
        }
        "cat-add" => {
            let def = tr("cat.new", &[]);
            let id = format!("c{}", &uuid4()[..8]);
            let name = a(0).as_str().unwrap_or("").to_string();
            with(|c| ops::cat_add(&mut c.st, &name, &def, &id));
            save();
            json!(id)
        }
        "cat-rename" => {
            if with(|c| ops::cat_rename(&mut c.st, &s(0), &s(1))) {
                save()
            } else {
                push()
            }
            Value::Null
        }
        "cat-toggle" => {
            if with(|c| ops::cat_toggle(&mut c.st, &s(0))) {
                save();
            }
            Value::Null
        }
        "cat-move" => {
            if with(|c| ops::cat_move(&mut c.st, &s(0), num_of(args.get(1)))) {
                save();
            }
            Value::Null
        }
        "cat-del" => {
            with(|c| ops::cat_del(&mut c.st, &s(0)));
            save();
            Value::Null
        }
        // new order (+ category with "arrange") of every tile: drag & drop, "move to"
        "arrange" | "reorder" => {
            let Some(list) = a(0).as_array().cloned() else {
                return Value::Null;
            };
            with(|c| {
                c.gen += 1;
                ops::arrange(&mut c.st, &list, ch == "arrange");
            });
            save();
            Value::Null
        }
        "live" => live::snapshot(data()).await,
        // Live: the enemies' summoner spells; a click starts (or takes away) a cooldown
        "foe-spells" => crate::spells::state().await,
        // the enemies' running cooldowns as a line for the team chat (copied by the window)
        "foe-spell" => {
            let n = |i: usize| a(i).as_u64().unwrap_or(99) as usize;
            crate::spells::used(n(0), n(1), a(2).as_bool().unwrap_or(true)).await
        }
        "champions" => live::champions(data()).await,
        "champ-damage" => {
            let ids: Vec<i64> = a(0)
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_i64)
                .take(20)
                .collect();
            live::damage_types(data(), &ids).await
        }
        // a game's replay: its state, download it, or watch it (League plays it)
        "replay" => match s(0).parse::<u64>() {
            Ok(id) if !game_on() => riot::replay(id, &s(1)).await,
            Ok(_) => json!({ "state": "inGame" }),
            Err(_) => json!({ "state": "missingOrExpired" }),
        },
        // where the League client keeps its replays (Settings → Highlights): opened in Explorer
        // League's replay and highlights folders (its settings, In-Game → Replays): the paths, or
        // one of them opened ("replays" / "highlights")
        "league-folders" => json!({
            "replays": league_folder("replays").await,
            "highlights": league_folder("highlights").await,
        }),
        "replay-folder" => {
            let kind = if s(0) == "highlights" {
                "highlights"
            } else {
                "replays"
            };
            // League makes its Highlights folder only with the first recording: made here if missing
            let p = league_folder(kind).await;
            json!({ "ok": p.is_some_and(|p| std::fs::create_dir_all(&p).is_ok() && open_path(&p)) })
        }
        // champion select: a random owned skin of the picked champion, maybe in one of its chromas
        "random-skin" => riot::random_skin().await,
        // League's own language: which ones there are and which is set; set one (League closed)
        "client-language" => riot::client_language(),
        "client-language-set" => riot::set_client_language(&s(0), riot::league_running()),
        // a saved login on the clipboard (kept out of the clipboard history, cleared after 30 s):
        // the name as it is, the password only after Windows Hello (or the app password)
        "copy-login" => copy_login(&s(0), &s(1), a(2).as_str()).await,
        // any other text the window copies (a Riot ID, Live's line for the team chat): by Windows itself
        "copy-text" => {
            let text = s(0);
            let seq = tokio::task::spawn_blocking(move || crate::winsys::copy_text(&text, false))
                .await
                .ok()
                .flatten();
            if seq.is_none() {
                // (the copy for the chat "did nothing" in a game, user 2026-12-16)
                log_error("copy", "the clipboard could not be opened or set");
            }
            json!(seq.is_some())
        }
        "tool" => with_busy(do_tool(s(0))).await,
        // Tools › Stream: the game to friends, straight from this PC (stream.rs)
        "stream-start" => crate::stream::start().await,
        "stream-stop" => crate::stream::stop().await,
        "stream-state" => crate::stream::state(),
        "stream-kick" => crate::stream::kick(num_of(args.first()) as u32),
        "stream-me" => crate::stream::me(&s(0)).await,
        "watch" => crate::stream::open_watch(&s(0)),
        "open-multi" => {
            // op.gg multisearch for up to 5 Riot IDs (Clash opponents, picked tiles)
            if let Some(url) =
                ops::opgg_multi_url(&s(0), a(1).as_array().map(Vec::as_slice).unwrap_or(&[]))
            {
                open_path(&url);
            }
            Value::Null
        }
        // the collection page: read the signed-in account's profile and collection now
        // "Load" (collection, mastery, panel, overview): everything for the signed-in account at
        // once; a second press while it runs just shows the same progress
        "load-all" => {
            if let Some(why) = load_start() {
                return json!({ "ok": false, "why": why });
            }
            push();
            load_all().await
        }
        "refresh" => {
            if with(|c| c.ticking || c.busy) {
                return json!({ "ok": false, "busy": true });
            }
            with(|c| c.last_rank_sweep = 0);
            tick().await;
            push();
            json!({ "ok": true })
        }
        // the page's list: [id, time, queue, owners…] of every game – it asks only for games it lacks
        "matches" => {
            let f = a(0);
            let accs: Vec<String> = with(|c| {
                c.st.accounts
                    .iter()
                    .map(|a| str_of(a, "puuid").to_string())
                    .collect()
            });
            let puuid = f["puuid"].as_str().filter(|p| is_id(p)).map(String::from);
            // "" / null = every queue; else one or several groups, comma separated
            let queue = f["queue"]
                .as_str()
                .filter(|q| {
                    !q.is_empty()
                        && q.split(',')
                            .all(|k| matches::QUEUE_GROUPS.iter().any(|(g, _)| *g == k))
                })
                .map(String::from);
            with(|c| {
                json!({ "index": c.mh.index_list(&accs, puuid.as_deref(), queue.as_deref()), "waiting": c.mh.missing().len(),
                "clientUp": c.live.client_up })
            })
        }
        // up to 500 games by id, read from disk outside the lock
        "matches-get" => {
            let ids: Vec<String> = a(0)
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .take(500)
                .map(String::from)
                .collect();
            json!(read_own_games(ids).await)
        }
        // every own account's games in short (time, length, queue, champion, win, remake)
        "own-games" => {
            let (ids, owners) = with(|c| {
                let accs: Vec<String> =
                    c.st.accounts
                        .iter()
                        .map(|a| str_of(a, "puuid").to_string())
                        .collect();
                let ids: Vec<String> =
                    c.mh.index_list(&accs, None, None)
                        .iter()
                        .filter_map(|r| r[0].as_str().map(String::from))
                        .collect();
                (
                    ids,
                    accs.into_iter()
                        .collect::<std::collections::HashSet<String>>(),
                )
            });
            Value::Object(matches::own_rows(&read_own_games(ids).await, &owners))
        }
        "mh-assets" => live::game_assets(data()).await,
        // who was in a party, per game: read by the match history, told by Live
        "parties" => parties::all(),
        "party-keep" => {
            parties::keep(a(0).as_i64().unwrap_or(0), &a(1));
            json!({ "ok": true })
        }
        "mh-storage" => with(|c| json!({ "bytes": c.mh.size(), "games": c.mh.count() })),
        // other players' games (Live): size, delete, and what is known of up to ten of them
        "others-storage" => others(|o| json!({ "bytes": o.size(), "games": o.count() })),
        "others-clear" => {
            others(|o| o.clear());
            scout(|s| {
                s.listed.clear();
                s.mastery.clear();
                s.failed.clear();
            });
            json!({ "ok": true })
        }
        // the players of this game: each one's game ids and mastery, and the games the window doesn't
        // hold yet (arg 1: the keys "k" of the games it has) – not up to 10 MB again at every refresh
        // the player page: this player from now on (what is known comes at once, the rest follows
        // with "player-changed"); arg 1: the keys "k" of the games the window holds
        "player-games" => {
            let p = s(0);
            if p.is_empty() || p.len() > 80 {
                return Value::Null;
            }
            let fresh = look(|l| {
                let fresh = l.puuid != p;
                if fresh {
                    *l = Look {
                        puuid: p.clone(),
                        ..Default::default()
                    };
                }
                fresh
            });
            if fresh {
                LOOK_KICK.notify_one();
            }
            let have: std::collections::HashSet<String> = a(1)
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect();
            let (ids, games) = others(|o| o.games_of(&p, &have));
            let mut info = look(|l| l.info.clone());
            if info.is_none() && !riot::offline_test() {
                info = live::player_info(&p).await;
                look(|l| {
                    if l.puuid == p && info.is_some() {
                        l.info = info.clone();
                    }
                });
            }
            json!({ "ids": ids, "games": games, "info": info, "mastery": look(|l| l.mastery.clone()), "progress": look_snapshot(&p) })
        }
        // "Try again" on the player page: the list once more if it didn't come, the games given up
        // asked again, at once
        "player-retry" => {
            let p = s(0);
            look(|l| {
                if l.puuid == p {
                    if !l.listed {
                        l.listed_at = 0;
                    }
                    l.failed.clear();
                }
            });
            LOOK_KICK.notify_one();
            soon_tick(0);
            Value::Null
        }
        // the search for the player page: "Name#Tag" (without a tag: the server's own, like EUW) →
        // { puuid, gameName, tagLine, region, … } or null – through the client, like adding an account
        // the lane table for the champ select helper (lanes.rs); null before the first build
        // a rune page of the builds into League (a click in the Live page)
        "runes-import" => {
            let rp: Vec<i64> = a(2)
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_i64)
                .collect();
            builds::import_page(
                &s(0),
                a(1).as_i64().unwrap_or(0),
                &rp,
                a(3).as_i64().unwrap_or(0),
            )
            .await
        }
        // the builds of one champion on one position (builds.rs; built with the lane table)
        "builds" => {
            if now_ms() - lanes::built_at(data()) > lanes::STALE_MS {
                lanes_rebuild();
            }
            tauri::async_runtime::spawn(builds::refresh_remote(data().to_path_buf()));
            // a third argument: the enemy of the Matchup tab
            let mut out = builds::of_vs(data(), a(0).as_i64().unwrap_or(0), &s(1), a(2).as_i64());
            if out.is_object() {
                out["statsAuto"] = json!(crate::itemsets::stats_auto());
            }
            out
        }
        // the champ select helper: the pool's official counts against the enemy on the lane
        // (args: position, enemy, [champions])
        "builds-mu" => {
            let champs: Vec<i64> = a(2)
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_i64)
                .collect();
            builds::matchups(data(), &s(0), a(1).as_i64().unwrap_or(0), &champs)
        }
        // ARAM and Mayhem: every champion's win rate there (the official counts) – Live's team and bench
        "champ-rates" => {
            tauri::async_runtime::spawn(builds::refresh_remote(data().to_path_buf()));
            builds::rates(data(), &s(0))
        }
        // ARAM: a champion from the bench taken (League swaps the own one onto the bench) – at once or
        // not at all (aram_bench.rs)
        "bench-swap" => {
            let id = a(0).as_i64().unwrap_or(0);
            if id > 0 {
                crate::aram_bench::swap(id).await
            } else {
                json!({ "ok": false })
            }
        }
        // ARAM: one of the offered champions picked (a click on its card in Live)
        "cs-pick" => {
            let id = a(0).as_i64().unwrap_or(0);
            json!({ "ok": id > 0 && riot::pick_champion(id).await })
        }
        // ARAM: a teammate asked to trade champions (the trade id League lists for that cell)
        "trade" => {
            let id = a(0).as_i64().unwrap_or(0);
            let ok = id > 0
                && riot::lcu_json(
                    &format!("/lol-champ-select/v1/session/trades/{id}/request"),
                    "POST",
                    &json!({}),
                )
                .await
                .is_some();
            json!({ "ok": ok })
        }
        // ARAM: Mayhem: a champion's augment tiers (how often taken, no win rates – augtiers.rs)
        "aug-tiers" => crate::augtiers::of(data(), a(0).as_i64().unwrap_or(0)).await,
        "lane-stats" => {
            let t = lanes::read(data());
            if now_ms() - t["at"].as_i64().unwrap_or(0) > lanes::STALE_MS {
                lanes_rebuild();
            }
            t
        }
        // League's friends and the requests sent: no button at them (friends.js)
        "friends" => match riot::friends().await {
            Some(f) => json!({ "friends": f.friends, "asked": f.sent }),
            None => Value::Null,
        },
        // a friend request to another player: a click on the button at their name
        "friend-add" => {
            let id = s(0);
            if id.is_empty() || id.len() > 100 || riot::offline_test() {
                return json!({ "ok": false, "why": "refused" });
            }
            riot::friend_add(&id).await
        }
        "find-player" => {
            let q = s(0);
            let q = q.trim();
            if q.is_empty() || q.len() > 60 || riot::offline_test() {
                return Value::Null;
            }
            let (gn, tl) = match q.rsplit_once('#') {
                Some((g, t)) => (g.trim().to_string(), t.trim().to_string()),
                None => (q.to_string(), riot::region().await),
            };
            if gn.is_empty() || tl.is_empty() {
                return Value::Null;
            }
            riot::lookup_riot_id(&gn, &tl)
                .await
                .map(Value::Object)
                .unwrap_or(Value::Null)
        }
        "scout-games" => {
            let ids: Vec<String> = a(0)
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|p| is_id(p))
                .take(10)
                .map(String::from)
                .collect();
            let have: std::collections::HashSet<String> = a(1)
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect();
            let mast = scout(|s| s.mastery.clone());
            let mut games: Vec<Value> = vec![];
            let mut seen = std::collections::HashSet::new();
            let out: Obj = others(|o| {
                ids.iter()
                    .map(|p| {
                        let (list, new) = o.games_of(p, &have);
                        for g in new {
                            if seen.insert(g["k"].as_str().unwrap_or("").to_string()) {
                                games.push(g);
                            }
                        }
                        (p.clone(), json!({ "ids": list, "mastery": mast.get(p) }))
                    })
                    .collect()
            });
            json!({ "players": out, "games": games, "progress": scout_snapshot() })
        }
        "mh-clear" => {
            with(|c| {
                c.mh.clear();
                c.failed_games.clear();
            });
            emit("matches-changed", Value::Null);
            json!({ "ok": true })
        }
        // ranks of the players in the shown games: cached ones right away, missing ones fetched
        "player-ranks" => {
            // [{ region, ids }]: the players of games on each server. The running client can only
            // tell ranks of its own server – asking it about others gives empty answers.
            let is_puuid =
                |p: &&str| p.len() == 36 && p.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
            let (up, reg) = with(|c| {
                let reg = c
                    .live
                    .puuid
                    .as_deref()
                    .and_then(|p| c.st.account(p))
                    .map(|a| str_of(a, "region").to_uppercase())
                    .unwrap_or_default();
                (c.live.client_up, reg)
            });
            let mut all: Vec<String> = vec![];
            let mut here: Vec<String> = vec![];
            for g in a(0).as_array().into_iter().flatten() {
                let greg = g["region"].as_str().unwrap_or("").to_uppercase();
                let ids: Vec<String> = g["ids"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .filter(is_puuid)
                    .take(500)
                    .map(String::from)
                    .collect();
                if !reg.is_empty() && (greg.is_empty() || greg == reg) {
                    here.extend(ids.iter().cloned());
                }
                all.extend(ids);
            }
            let todo = with(|c| {
                if up && !reg.is_empty() && !c.fetching_ranks {
                    c.mh.stale_ranks(&here, now_ms(), &reg)
                } else {
                    vec![]
                }
            });
            let mut pending = 0;
            if !todo.is_empty() {
                with(|c| c.fetching_ranks = true);
                for part in todo.chunks(4).take(8) {
                    let res = futures_util::future::join_all(
                        part.iter().map(|p| riot::ranked_for(p, false)),
                    )
                    .await;
                    with(|c| {
                        for (p, r) in part.iter().zip(res) {
                            if let Some(r) = r {
                                c.mh.set_rank(p, &r, now_ms(), &reg);
                            }
                        }
                    });
                }
                pending = with(|c| {
                    c.mh.ranks_done(now_ms());
                    c.fetching_ranks = false;
                    c.mh.stale_ranks(&here, now_ms(), &reg).len()
                });
            }
            with(|c| json!({ "ranks": c.mh.ranks_for(&all), "pending": pending }))
        }
        "update" => {
            if s(0) == "install" {
                if updater::install_now() {
                    quit();
                }
            } else {
                let cb: std::sync::Arc<dyn Fn() + Send + Sync> = std::sync::Arc::new(push);
                tauri::async_runtime::spawn(updater::check(cb));
            }
            Value::Null
        }
        "win" => {
            match s(0).as_str() {
                "min" => {
                    if let Some(w) = window() {
                        let _ = w.minimize();
                    }
                }
                // the button next to it: the whole screen and back (like a browser's); says which it is now
                "max" => {
                    if let Some(w) = window() {
                        let on = w.is_maximized().unwrap_or(false);
                        let _ = if on { w.unmaximize() } else { w.maximize() };
                        return json!({ "max": !on });
                    }
                }
                "is-max" => {
                    let on = window()
                        .and_then(|w| w.is_maximized().ok())
                        .unwrap_or(false);
                    return json!({ "max": on });
                }
                "tray" => {
                    let first = with(|c| {
                        let seen = c.st.set_bool("trayHintShown");
                        if !seen {
                            c.st.settings.insert("trayHintShown".into(), json!(true));
                        }
                        !seen
                    });
                    if first && !test_mode() {
                        save();
                        return json!({ "hint": true }); // the window shows the hint, then asks again
                    }
                    to_tray();
                }
                "quit" | "close" => quit(),
                _ => {}
            }
            Value::Null
        }
        "open-external" => {
            let u = s(0);
            if ops::allowed_url(&u) {
                open_path(&u);
            }
            Value::Null
        }
        // the benchmarks' block in their window, measured by their page (timers.rs drags it)
        "bench-box" => {
            let n = |i: usize| a(i).as_f64().unwrap_or(0.0).clamp(0.0, 1.0);
            crate::timers::set_bench_box([n(0), n(1), n(2), n(3)]);
            Value::Null
        }
        // … and the objective alert in its
        "alert-box" => {
            let n = |i: usize| a(i).as_f64().unwrap_or(0.0).clamp(0.0, 1.0);
            crate::timers::set_alert_box([n(0), n(1), n(2), n(3)]);
            Value::Null
        }
        "set-setting" => {
            let k = s(0);
            if let Some(v) = settings::clean_setting(&k, &a(1)) {
                put_setting(&k, v);
                settings_changed();
            }
            Value::Null
        }
        // Settings: "Reset everything to default"
        "settings-reset" => {
            for (k, v) in with(|c| settings::to_reset(&c.st.settings)) {
                put_setting(&k, v);
            }
            settings_changed();
            push();
            Value::Null
        }
        // your own notes on other players (only on this PC)
        "pnotes" => pnotes::all(),
        "pnote-set" => pnotes::set(&s(0), &a(1)),
        // the game settings of every account (Tools): profiles, backups, the profile at sign-in
        "gs" => gamecfg::command(&s(0), args.get(1..).unwrap_or(&[])).await,
        "is" => itemsets::command(&s(0), args.get(1..).unwrap_or(&[])).await,
        // a downloaded replay cut to a clip (Settings → Highlights; clip.rs)
        "clip" => clip::command(&args).await,
        "data-export" => do_export(a(0), a(1)).await,
        // the match notification needs Windows notifications on (the settings say so if they aren't)
        "toasts-enabled" => json!(winsys::toasts_enabled()),
        // the Baron and Elder banner's pictures, for its preview in Settings
        "banner-art" => crate::art::of(&crate::art::BANNER).await,
        // … and the objective alerts', with their names [English, German]
        "alert-art" => json!({ "art": crate::art::of(&crate::art::all()).await }),
        "diagnostics" => do_diagnostics().await,
        "data-import" => do_import(a(0)).await,
        "check-import-pass" => {
            let Some(d) = with(|c| c.import_file.clone()).and_then(|f| read_import(&f)) else {
                return json!(false);
            };
            let p = s(0);
            json!(
                tokio::task::spawn_blocking(move || secrets::open(&d["secrets"], &p).is_some())
                    .await
                    .unwrap_or(false)
            )
        }
        _ => Value::Null,
    }
}

pub(crate) fn lock_now() {
    let locked = with(|c| {
        if c.st.lock.is_none() {
            return false;
        }
        c.locked = true;
        c.last_pushed = 0;
        true
    });
    if locked {
        push();
        update_tray();
    }
}

/// One of League's folders (replays / highlights): from League while it is open – remembered in
/// `league-folders.json` for when it is closed – else League's default.
pub(crate) async fn league_folder(kind: &str) -> Option<String> {
    let file = data().join("league-folders.json");
    let mut known: serde_json::Map<String, Value> = std::fs::read(&file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    if let Some(p) = riot::league_folder(kind).await {
        if known.get(kind).and_then(Value::as_str) != Some(p.as_str()) {
            known.insert(kind.into(), json!(p));
            let _ = store::write_atomic(&file, &serde_json::to_vec(&known).unwrap_or_default());
        }
        return Some(p);
    }
    known
        .get(kind)
        .and_then(Value::as_str)
        .map(String::from)
        .or_else(|| riot::league_folder_default(kind))
}
