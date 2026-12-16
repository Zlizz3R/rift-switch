//! "Live" data: lobby, champion select, the running game, Clash opponents; the champion list,
//! item/rune icons (CommunityDragon, cached a day) and matchup win rates for the helper.
//! Only asked while the window shows the Live page.

use crate::riot::{self, get, lcu, now_ms, web_client};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

#[derive(Clone, Default)]
struct Ref {
    puuid: String,
    summoner_id: String,
    position: String,
    champion_id: Value,
}

static PLAYERS: Mutex<Option<HashMap<String, (i64, Value)>>> = Mutex::new(None);

/// Riot ID + Solo/Duo + Flex of a player (by puuid or summoner id), cached 5 minutes.
async fn player(r: Ref) -> Option<Value> {
    let key = if r.puuid.is_empty() {
        format!("s{}", r.summoner_id)
    } else {
        r.puuid.clone()
    };
    let cached = PLAYERS
        .lock()
        .unwrap()
        .get_or_insert_with(HashMap::new)
        .get(&key)
        .cloned();
    let mut p = match cached {
        Some((at, p)) if now_ms() - at < 300_000 => p,
        _ => {
            let s = if !r.puuid.is_empty() {
                riot::summoner_by_puuid(&r.puuid).await
            } else {
                get(&format!("/lol-summoner/v1/summoners/{}", r.summoner_id)).await
            }?;
            let puuid = s["puuid"].as_str().filter(|x| !x.is_empty())?.to_string();
            // the client busy (the scout reads the players' games while the loading screen is up):
            // no ranks this time – kept only when they came, else asked again next time (a whole
            // loading screen without ranks, user 2026-12-11)
            let rk = riot::ranked_for(&puuid, false).await;
            let got = rk.is_some();
            let rk = rk.unwrap_or_default();
            let name = s["gameName"]
                .as_str()
                .filter(|x| !x.is_empty())
                .or(s["displayName"].as_str())
                .unwrap_or("");
            let p = json!({ "puuid": puuid, "gameName": name, "tagLine": s["tagLine"].as_str().unwrap_or(""),
                "iconId": s["profileIconId"], "level": s["summonerLevel"], "solo": rk.get("solo"), "flex": rk.get("flex"), "ranksKnown": got });
            // without ranks: kept 20 s (not asked on every look while the client is slow)
            let at = if got { now_ms() } else { now_ms() - 280_000 };
            let mut cache = PLAYERS.lock().unwrap();
            let c = cache.get_or_insert_with(HashMap::new);
            if c.len() > 300 {
                c.retain(|_, (at, _)| now_ms() - *at < 300_000); // bounded: expired players go
            }
            c.insert(key, (at, p.clone()));
            p
        }
    };
    p["position"] = json!(r.position);
    p["summonerId"] = json!(r.summoner_id);
    p["championId"] = if r.champion_id.is_null() {
        json!(0)
    } else {
        r.champion_id
    };
    Some(p)
}
/// One player by puuid (the player page): Riot ID, icon, level, Solo/Duo and Flex (cached 5 minutes).
pub async fn player_info(puuid: &str) -> Option<Value> {
    player(Ref {
        puuid: puuid.to_string(),
        ..Default::default()
    })
    .await
}
async fn players(refs: Vec<Ref>) -> Vec<Value> {
    futures_util::future::join_all(refs.into_iter().map(player))
        .await
        .into_iter()
        .flatten()
        .collect()
}
/// A card the game keeps quiet about: champion and position only (never looked up).
fn hidden_card(champion: &Value, position: &str) -> Value {
    json!({ "hidden": true, "championId": champion, "position": position })
}
/// The players of a team in the game: every one gets a card. One the client won't name (streamer
/// mode: its lookup comes back empty) gets the hidden card instead of none – ten cards, not nine.
async fn team_cards(refs: Vec<Ref>) -> Vec<Value> {
    let keep: Vec<(Value, String)> = refs
        .iter()
        .map(|r| (r.champion_id.clone(), r.position.clone()))
        .collect();
    let got = futures_util::future::join_all(refs.into_iter().map(player)).await;
    got.into_iter()
        .zip(keep)
        .map(|(p, (c, pos))| {
            p.unwrap_or_else(|| {
                let mut card = hidden_card(&c, &pos);
                // no answer – streamer mode or a busy client: worth asking again (loadranks.rs)
                card["unanswered"] = json!(true);
                card
            })
        })
        .collect()
}
fn sv(v: &Value, k: &str) -> String {
    match &v[k] {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}
/// A team's cards none of whose named players is among the running game's (`names`: "name#tag",
/// lower case) – the client's list is an old one. Cards without a name (hidden) say nothing; a game
/// whose list isn't known yet keeps them all.
fn not_in_game(team: &[Value], names: &[String]) -> bool {
    let named: Vec<String> = team
        .iter()
        .filter_map(|c| {
            let n = c["gameName"].as_str().filter(|n| !n.is_empty())?;
            Some(format!("{n}#{}", c["tagLine"].as_str().unwrap_or("")).to_lowercase())
        })
        .collect();
    !names.is_empty() && !named.is_empty() && !named.iter().any(|n| names.contains(n))
}
/// A player the client leaves out of its team list (streamer mode on the enemy side: nine cards
/// instead of ten) still has his champion among the game's champion selections: a champion that is
/// on neither team goes to the team that is short of players, as a hidden card. Only when exactly
/// one team is short – otherwise the side isn't known.
fn fill_missing(one: &mut Vec<Value>, two: &mut Vec<Value>, picks: &Value) {
    let used: std::collections::HashSet<i64> = one
        .iter()
        .chain(two.iter())
        .filter_map(|p| p["championId"].as_i64())
        .collect();
    let mut left: Vec<i64> = Vec::new();
    for c in picks
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p["championId"].as_i64())
    {
        if c > 0 && !used.contains(&c) && !left.contains(&c) {
            left.push(c);
        }
    }
    let short = match one.len().cmp(&two.len()) {
        std::cmp::Ordering::Less => one,
        std::cmp::Ordering::Greater => two,
        std::cmp::Ordering::Equal => return,
    };
    for c in left {
        short.push(hidden_card(&json!(c), ""));
    }
}
/// A champion select cell of a player who can be looked up. Riot's policies: no product may
/// identify or analyse players the game deliberately hides – a hidden cell (nameVisibilityType
/// HIDDEN, or no id: its obfuscated ids are never used) shows only its champion and position.
fn has_id(v: &Value) -> bool {
    if sv(v, "nameVisibilityType").eq_ignore_ascii_case("hidden") {
        return false;
    }
    let sid = sv(v, "summonerId");
    !sv(v, "puuid").is_empty() || (!sid.is_empty() && sid != "0")
}
/// The own champion of the champ select: locked (or hovered in the own turn), else the hover of the
/// own pick action, else the pre-pick – so the links have it before the lock-in
fn my_champ(cs: &Value, me: &Value) -> Value {
    let cell = &cs["localPlayerCellId"];
    let hover = cs["actions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a.as_array())
        .flatten()
        .filter(|a| &a["actorCellId"] == cell && a["type"] == "pick")
        .map(|a| a["championId"].clone())
        .find(|c| c.as_f64().is_some_and(|x| x != 0.0))
        .unwrap_or(json!(0));
    or_zero(
        &me["championId"],
        &or_zero(&hover, &me["championPickIntent"]),
    )
}

fn or_zero(a: &Value, b: &Value) -> Value {
    if a.as_f64().is_some_and(|x| x != 0.0) {
        a.clone()
    } else if b.as_f64().is_some_and(|x| x != 0.0) {
        b.clone()
    } else {
        json!(0)
    }
}

/// The members of the own lobby when it was last seen (when, puuids): they are a party in the game
/// that follows – the client shows no parties once the game has started.
static PARTY: Mutex<(i64, Vec<String>)> = Mutex::new((0, Vec::new()));
/// A lobby is a party for this long after it was last seen (queue, champion select, a long game).
const PARTY_AGE: i64 = 3 * 3600 * 1000;
fn note_party(lb: &Value) {
    let ids: Vec<String> = lb["members"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| {
            m["puuid"]
                .as_str()
                .filter(|p| !p.is_empty())
                .map(String::from)
        })
        .collect();
    *PARTY.lock().unwrap_or_else(|e| e.into_inner()) = (now_ms(), ids);
}
/// Read the own lobby (called while in the lobby or the queue, also without the window).
pub async fn watch_party() {
    if let Some(lb) = lcu("/lol-lobby/v2/lobby", 3000, "GET").await {
        note_party(&lb);
    }
}
/// When the own lobby was last seen (ms).
pub fn party_seen() -> i64 {
    PARTY.lock().unwrap_or_else(|e| e.into_inner()).0
}
/// The own party of the game being played: the last lobby's members, if more than one and recent.
pub fn party() -> Vec<String> {
    let p = PARTY.lock().unwrap_or_else(|e| e.into_inner());
    party_of(&p, now_ms())
}
fn party_of(p: &(i64, Vec<String>), now: i64) -> Vec<String> {
    if p.1.len() > 1 && now - p.0 < PARTY_AGE {
        p.1.clone()
    } else {
        vec![]
    }
}

async fn lobby() -> Option<Value> {
    let lb = lcu("/lol-lobby/v2/lobby", 3000, "GET").await?;
    note_party(&lb);
    let members = lb["members"].as_array()?;
    let refs = members
        .iter()
        .map(|m| Ref {
            puuid: sv(m, "puuid"),
            summoner_id: sv(m, "summonerId"),
            position: sv(m, "firstPositionPreference"),
            ..Default::default()
        })
        .collect();
    let queue = lb["gameConfig"]["queueId"].as_i64().unwrap_or(0);
    let (mut members, elig, search) = tokio::join!(
        players(refs),
        lcu("/lol-lobby/v2/eligibility/party", 3000, "POST"),
        lcu("/lol-matchmaking/v1/search", 2000, "GET"),
    );
    // whose penalty it is: the client names the summoner of each restriction of the party
    let pens = member_penalties(elig.as_ref(), search.as_ref(), queue, now_ms());
    for m in members.iter_mut() {
        if let Some(l) = pens.get(m["summonerId"].as_str().unwrap_or("")) {
            m["penalties"] = json!(l);
        }
    }
    Some(json!({ "queueId": lb["gameConfig"]["queueId"], "members": members }))
}

/// The penalties of the lobby's members by summoner id: the party's eligibility for this queue
/// (each restriction names its summoners) and a running queue's waits (low priority, lockouts).
fn member_penalties(
    elig: Option<&Value>,
    search: Option<&Value>,
    queue: i64,
    now: i64,
) -> HashMap<String, Vec<Value>> {
    let mut out: HashMap<String, Vec<Value>> = HashMap::new();
    let ids = |v: &Value| -> Vec<String> {
        let mut l: Vec<String> = v["summonerIds"]
            .as_array()
            .into_iter()
            .flatten()
            .map(id_of)
            .filter(|s| !s.is_empty())
            .collect();
        if let Some(s) = v["summonerIdsString"].as_str() {
            l.extend(
                s.split(',')
                    .map(|x| x.trim().to_string())
                    .filter(|x| !x.is_empty()),
            );
        }
        l.sort();
        l.dedup();
        l
    };
    let mut add = |id: String, p: Value| {
        let l = out.entry(id).or_default();
        if !l.iter().any(|x| x["code"] == p["code"]) {
            l.push(p);
        }
    };
    let q = elig
        .and_then(Value::as_array)
        .and_then(|l| l.iter().find(|x| x["queueId"].as_i64() == Some(queue)));
    for r in q
        .map(|q| &q["restrictions"])
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let code = r["restrictionCode"].as_str().unwrap_or("");
        if !riot::is_penalty(code) {
            continue;
        }
        let until = r["expiredTimestamp"].as_i64().unwrap_or(0);
        for id in ids(r) {
            add(
                id,
                json!({ "code": code, "args": if r["restrictionArgs"].is_null() { json!({}) } else { r["restrictionArgs"].clone() }, "until": until }),
            );
        }
    }
    if let Some(s) = search {
        let lp = &s["lowPriorityData"];
        let secs = lp["penaltyTimeRemaining"].as_f64().unwrap_or(0.0);
        for id in lp["penalizedSummonerIds"]
            .as_array()
            .into_iter()
            .flatten()
            .map(id_of)
        {
            add(
                id,
                json!({ "code": "LowPriorityQueue", "until": if secs > 0.0 { now + (secs * 1000.0) as i64 } else { 0 }, "low": lp["penaltyTime"].as_f64().unwrap_or(0.0) as i64 }),
            );
        }
        for e in s["errors"].as_array().into_iter().flatten() {
            let secs = e["penaltyTimeRemaining"].as_f64().unwrap_or(0.0);
            let id = id_of(&e["penalizedSummonerId"]);
            if secs > 0.0 && !id.is_empty() {
                add(
                    id,
                    json!({ "code": e["errorType"].as_str().unwrap_or("QueueLockout"), "until": now + (secs * 1000.0) as i64 }),
                );
            }
        }
    }
    out
}
fn id_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

/// The offered champions in the order League shows their cards (its champ select page,
/// rcp-fe-lol-champ-select 16.24): a random ("bravery") card goes last; of three the last is the
/// "lucky card" and stands in the middle (the first slides left, the second right). The random card
/// itself is left out (no champion to show).
fn card_order(mut ids: Vec<i64>) -> Vec<i64> {
    if let Some(i) = ids.iter().position(|id| *id <= 0) {
        let b = ids.remove(i);
        ids.push(b);
    }
    if ids.len() == 3 {
        ids.swap(1, 2);
    }
    ids.retain(|id| *id > 0);
    ids
}

async fn champ_select() -> Option<Value> {
    let cs = lcu("/lol-champ-select/v1/session", 3000, "GET").await?;
    let my = cs["myTeam"].as_array()?;
    let me = my
        .iter()
        .find(|c| c["cellId"] == cs["localPlayerCellId"])
        .cloned()
        .unwrap_or(json!({}));
    let refs: Vec<Ref> = my
        .iter()
        .filter(|c| has_id(c))
        .map(|c| Ref {
            puuid: sv(c, "puuid"),
            summoner_id: sv(c, "summonerId"),
            position: sv(c, "assignedPosition"),
            champion_id: or_zero(&c["championId"], &c["championPickIntent"]),
        })
        .collect();
    // the players, the mode and League's offered champions at the same time (one after the other
    // they took seconds while the client was busy)
    let picked = cs["actions"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|a| a.as_array().into_iter().flatten())
        .any(|a| {
            a["actorCellId"] == cs["localPlayerCellId"]
                && a["type"] == "pick"
                && a["completed"] == true
        });
    let subset_on = cs["allowSubsetChampionPicks"] == true && !picked;
    let (allies, (mode, no_runes), subset) = tokio::join!(players(refs), game_kind(), async {
        if subset_on {
            lcu(
                "/lol-lobby-team-builder/champ-select/v1/subset-champion-list",
                3000,
                "GET",
            )
            .await
        } else {
            None
        }
    });
    let enemies: Vec<Value> = cs["theirTeam"].as_array().into_iter().flatten()
        .map(|c| json!({ "championId": or_zero(&c["championId"], &c["championPickIntent"]), "position": sv(c, "assignedPosition") })).collect();
    let hidden = my.len() > allies.len();
    // ARAM: a trade a teammate can be asked for (its id; League lists one per cell)
    let trade_of = |cell: &Value| {
        cs["trades"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|t| t["cellId"] == *cell && t["state"] == "AVAILABLE")
            .and_then(|t| t["id"].as_i64())
    };
    // every cell of the own team, also the ones whose names are hidden: champion and position
    let team: Vec<Value> = my.iter()
        .map(|c| json!({ "championId": or_zero(&c["championId"], &c["championPickIntent"]), "position": sv(c, "assignedPosition"), "me": c["cellId"] == cs["localPlayerCellId"], "trade": trade_of(&c["cellId"]) })).collect();
    // ARAM: the champions on the bench
    crate::aram_bench::seen(&cs);
    let bench = crate::aram_bench::bench_of(&cs);
    let mine = my_champ(&cs, &me);
    // ARAM: League offers two or three champions to pick from ("subset" picks) until the own pick is
    // locked in – that list (the user saw no cards while picking, 2026-12-11); else, before the own
    // champion is there, the pickable ones (in other modes every owned champion: left out)
    let subset: Vec<i64> = card_order(
        subset
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(Value::as_i64)
            .collect(),
    );
    let offer: Vec<i64> = if !subset.is_empty() {
        subset
    } else if mode.as_deref() == Some("aram") && mine.as_i64().unwrap_or(0) == 0 {
        lcu("/lol-champ-select/v1/pickable-champion-ids", 3000, "GET")
            .await
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(Value::as_i64)
            .filter(|id| *id > 0)
            .collect()
    } else {
        vec![]
    };
    let offer = if offer.len() <= 6 { offer } else { vec![] };
    Some(
        json!({ "myPosition": sv(&me, "assignedPosition"), "myChampion": mine, "offer": offer, "mode": mode, "noRunes": no_runes,
        "allies": allies, "team": team, "enemies": enemies, "hiddenNames": hidden,
        "game": cs["gameId"], "benchWait": crate::aram_bench::waits(&bench), "bench": bench, "benchOn": cs["benchEnabled"].as_bool().unwrap_or(false),
        "spells": [me["spell1Id"].as_i64().unwrap_or(0), me["spell2Id"].as_i64().unwrap_or(0)] }),
    )
}

/// Where the game being set up or played is, for the builds: "sr" (Summoner's Rift – normal, ranked,
/// Swiftplay, Practice Tool, custom), "aram" (Howling Abyss), "other" (Arena and the rest); None when
/// League doesn't say – and whether the mode has no rune pages (ARAM: Mayhem).
pub async fn game_kind() -> (Option<String>, bool) {
    let Some(s) = lcu("/lol-gameflow/v1/session", 3000, "GET").await else {
        return (None, false);
    };
    (map_kind(&s).map(str::to_string), no_runes(&s))
}
/// The lobby, champion select or game is Swiftplay: its shop sells some items under numbers of their
/// own (itemsets.rs `swiftplay_ids`).
pub async fn swiftplay_now() -> bool {
    lcu("/lol-gameflow/v1/session", 3000, "GET")
        .await
        .is_some_and(|s| is_swiftplay(&s))
}
pub fn is_swiftplay(s: &Value) -> bool {
    let mode = s["map"]["gameMode"]
        .as_str()
        .or(s["gameData"]["queue"]["gameMode"].as_str())
        .unwrap_or("");
    mode.eq_ignore_ascii_case("SWIFTPLAY") || s["gameData"]["queue"]["id"].as_i64() == Some(480)
}
/// Modes without rune pages: ARAM: Mayhem ("KIWI") – augments instead.
pub fn no_runes(s: &Value) -> bool {
    let mode = s["map"]["gameMode"]
        .as_str()
        .or(s["gameData"]["queue"]["gameMode"].as_str())
        .unwrap_or("");
    mode.eq_ignore_ascii_case("KIWI")
}
pub fn map_kind(s: &Value) -> Option<&'static str> {
    let id = s["map"]["id"]
        .as_i64()
        .or(s["gameData"]["queue"]["mapId"].as_i64())
        .filter(|m| *m > 0)?;
    Some(match id {
        11 => "sr",
        12 => "aram",
        _ => "other",
    })
}

/// Both teams of the running game (names are visible once the game has started).
pub(crate) async fn in_game() -> Option<Value> {
    let s = lcu("/lol-gameflow/v1/session", 3000, "GET").await?;
    let gd = &s["gameData"];
    let team = |t: &Value| -> Vec<Ref> {
        t.as_array()
            .into_iter()
            .flatten()
            .filter(|p| has_id(p))
            .map(|p| Ref {
                puuid: sv(p, "puuid"),
                summoner_id: sv(p, "summonerId"),
                position: sv(p, "selectedPosition"),
                champion_id: p["championId"].clone(),
            })
            .collect()
    };
    if !gd["teamOne"].is_array() || !gd["teamTwo"].is_array() {
        return None;
    }
    let (mut one, mut two, playing) = tokio::join!(
        team_cards(team(&gd["teamOne"])),
        team_cards(team(&gd["teamTwo"])),
        riot::live_client("/liveclientdata/playerlist")
    );
    // a player the game hides (streamer mode): a card with the champion and position only – never
    // looked up (Riot's policies)
    let hidden = |t: &Value| -> Vec<Value> {
        t.as_array()
            .into_iter()
            .flatten()
            .filter(|p| !has_id(p))
            .map(|p| hidden_card(&p["championId"], &sv(p, "selectedPosition")))
            .collect()
    };
    one.extend(hidden(&gd["teamOne"]));
    two.extend(hidden(&gd["teamTwo"]));
    fill_missing(&mut one, &mut two, &gd["playerChampionSelections"]);
    // League kept the last game's enemies in a custom game played alone (user 2026-12-16: five cards
    // of the game before, under the own one): a team none of whose players is in the running game goes
    if let Some(list) = playing.as_ref().and_then(Value::as_array) {
        let names: Vec<String> = list
            .iter()
            .filter_map(riot::player_id)
            .map(str::to_lowercase)
            .collect();
        for t in [&mut one, &mut two] {
            if not_in_game(t, &names) {
                t.clear();
            }
        }
    }
    Some(
        json!({ "queueId": gd["queue"]["id"], "gameId": gd["gameId"], "mode": map_kind(&s), "teamOne": one, "teamTwo": two, "party": party() }),
    )
}

static CLASH: Mutex<Option<(i64, Value)>> = Mutex::new(None);
static CLASH_BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Clash never holds the page up: the last answer right away (nothing the first time), a fresh
/// one is fetched in the background once a minute – the next poll shows it.
async fn clash() -> Value {
    use std::sync::atomic::Ordering;
    let last = CLASH.lock().unwrap().clone();
    let fresh = last.as_ref().is_some_and(|(at, _)| now_ms() - at < 60_000);
    if !fresh && !CLASH_BUSY.swap(true, Ordering::SeqCst) {
        tauri::async_runtime::spawn(async {
            let v = clash_fresh().await.unwrap_or(Value::Null);
            *CLASH.lock().unwrap() = Some((now_ms(), v));
            CLASH_BUSY.store(false, Ordering::SeqCst);
        });
    }
    last.map(|(_, v)| v).unwrap_or(Value::Null)
}
async fn clash_fresh() -> Option<Value> {
    let sum = lcu("/lol-clash/v1/tournament-summary", 3000, "GET").await?;
    let t = sum.as_array()?.first()?.clone();
    let (bracket, roster) = (sv(&t, "bracketId"), sv(&t, "rosterId"));
    if bracket.is_empty() || roster.is_empty() {
        return None;
    }
    let state = t["state"].clone();
    let Some(br) = lcu(&format!("/lol-clash/v1/bracket/{bracket}"), 4000, "GET")
        .await
        .filter(|b| b["matches"].is_array())
    else {
        return Some(json!({ "state": state, "opponents": [] }));
    };
    let mine = br["matches"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| sv(m, "rosterId1") == roster || sv(m, "rosterId2") == roster)
        .find(|m| m["status"] != "COMPLETE")
        .cloned();
    let Some(mine) = mine else {
        return Some(json!({ "state": state, "opponents": [] }));
    };
    let opp = if sv(&mine, "rosterId1") == roster {
        sv(&mine, "rosterId2")
    } else {
        sv(&mine, "rosterId1")
    };
    if opp.is_empty() {
        return Some(json!({ "state": state, "round": mine["round"], "opponents": [] }));
    }
    let ro = lcu(&format!("/lol-clash/v1/roster/{opp}"), 4000, "GET")
        .await
        .unwrap_or(json!({}));
    let refs = ro["members"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|m| Ref {
            summoner_id: sv(m, "summonerId"),
            position: sv(m, "position"),
            ..Default::default()
        })
        .collect();
    Some(
        json!({ "state": state, "round": mine["round"], "teamName": ro["name"].as_str().unwrap_or(""), "teamTag": ro["shortName"].as_str().unwrap_or(""),
        "opponents": players(refs).await }),
    )
}

// ---------- the game that just ended: the end-of-game numbers ----------
// The client has the end-of-game block (/lol-end-of-game/v1/eog-stats-block) as soon as its end
// screen opens – while the players still honor each other, long before the match history lists the
// game. Live shows the game from it at once (a short form of the stored game: the ten players, K/D/A,
// CS, gold, damage, vision, items); the stored game replaces it when it comes.
const POST_PHASES: [&str; 3] = ["WaitingForStats", "PreEndOfGame", "EndOfGame"];
/// (when read, the game) of the last end-of-game block
static EOG: Mutex<Option<(i64, Value)>> = Mutex::new(None);
/// A number of the block's stats: Riot's old stat names (CHAMPIONS_KILLED …), any of the given keys
fn eog_stat(s: &Value, keys: &[&str]) -> i64 {
    keys.iter()
        .find_map(|k| s.get(*k).filter(|v| !v.is_null()))
        .map(|v| crate::accounts::num_of(Some(v)) as i64)
        .unwrap_or(0)
}
/// The queue of a block: its own id, else its name (the common ones), else the game session's
fn eog_queue(b: &Value, session_q: i64) -> i64 {
    if let Some(q) = b["queueId"].as_i64().filter(|q| *q > 0) {
        return q;
    }
    match b["queueType"].as_str().unwrap_or("") {
        "RANKED_SOLO_5x5" => 420,
        "RANKED_FLEX_SR" => 440,
        "ARAM_UNRANKED_5x5" => 450,
        _ => session_q,
    }
}
/// The end-of-game block → a game in the stored games' form (with "eog": true), or None
pub fn eog_game(b: &Value, session_q: i64, now: i64) -> Option<Value> {
    let id = b["gameId"].as_i64().filter(|x| *x > 0)?;
    let dur = crate::accounts::num_of(b.get("gameLength")) as i64;
    let mut players = vec![];
    for tm in b["teams"].as_array()? {
        let team = tm["teamId"].as_i64().unwrap_or(0);
        let win = tm["isWinningTeam"] == true;
        for p in tm["players"].as_array().into_iter().flatten() {
            let s = &p["stats"];
            let st = |k: &[&str]| eog_stat(s, k);
            let mut items: Vec<i64> = p["items"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|x| x.as_i64().unwrap_or(0))
                .take(7)
                .collect();
            items.resize(7, 0);
            let aug: Vec<i64> = (1..=6)
                .map(|i| st(&[&format!("PLAYER_AUGMENT_{i}"), &format!("playerAugment{i}")]))
                .filter(|n| *n > 0)
                .collect();
            let name = p["riotIdGameName"]
                .as_str()
                .filter(|x| !x.is_empty())
                .or(p["gameName"].as_str())
                .or(p["summonerName"].as_str())
                .unwrap_or("");
            let mut o = json!({
                "puuid": p["puuid"].as_str().unwrap_or(""), "name": name,
                "tag": p["riotIdTagLine"].as_str().or(p["tagLine"].as_str()).unwrap_or(""),
                "team": p["teamId"].as_i64().unwrap_or(team), "champ": p["championId"].as_i64().unwrap_or(0),
                "lvl": st(&["LEVEL", "level"]).max(p["championLevel"].as_i64().unwrap_or(0)),
                "k": st(&["CHAMPIONS_KILLED", "kills"]), "d": st(&["NUM_DEATHS", "deaths"]), "a": st(&["ASSISTS", "assists"]),
                "cs": st(&["MINIONS_KILLED", "totalMinionsKilled"]) + st(&["NEUTRAL_MINIONS_KILLED", "neutralMinionsKilled"]),
                "gold": st(&["GOLD_EARNED", "goldEarned"]), "dmg": st(&["TOTAL_DAMAGE_DEALT_TO_CHAMPIONS", "totalDamageDealtToChampions"]),
                "vis": st(&["VISION_SCORE", "visionScore"]), "items": items,
                "spells": [p["spell1Id"].as_i64().unwrap_or(0), p["spell2Id"].as_i64().unwrap_or(0)],
                "keystone": st(&["PERK0", "perk0"]), "sub": st(&["PERK_SUB_STYLE", "perkSubStyle"]),
                "win": win, "multi": st(&["LARGEST_MULTI_KILL", "largestMultiKill"]),
            });
            // Riot's server-side position (the stored games' "pos" is the timeline's old guess)
            let pos = match p["detectedTeamPosition"].as_str().unwrap_or("") {
                "TOP" => "top",
                "JUNGLE" => "jungle",
                "MIDDLE" => "mid",
                "BOTTOM" => "bot",
                "UTILITY" => "support",
                _ => "",
            };
            if !pos.is_empty() {
                o["pos"] = json!(pos);
            }
            // every figure the details and the columns show (mitigated, healing, objectives, crowd
            // control, wards …) – the block has them under the match details' names, so the overview
            // after the game is whole at once, not only when the match history has the game
            let x = crate::matches::extra(s);
            if x.as_object().is_some_and(|m| !m.is_empty()) {
                o["x"] = x;
            } else {
                let taken = st(&["TOTAL_DAMAGE_TAKEN", "totalDamageTaken"]);
                if taken > 0 {
                    o["x"] = json!({ "taken": taken });
                }
            }
            if !aug.is_empty() {
                o["aug"] = json!(aug);
            }
            // Arena: the placing of the player's team (1–6; the block's two "teams" mean nothing there)
            let place = st(&["PLAYER_SUBTEAM_PLACEMENT", "subteamPlacement"]);
            if place > 0 {
                o["place"] = json!(place);
            }
            let rq = st(&["ROLE_BOUND_ITEM", "roleBoundItem"]);
            if rq > 0 {
                o["rq"] = json!(rq);
            }
            players.push(o);
        }
    }
    if players.len() < 2 {
        return None;
    }
    Some(
        json!({ "id": id.to_string(), "t": now - dur * 1000, "dur": dur, "q": eog_queue(b, session_q),
        "mode": b["gameMode"].as_str().unwrap_or(""), "remake": dur > 0 && dur < 300, "players": players, "eog": true }),
    )
}
/// A new end-of-game block (the client's event, or read in an end phase): kept as the game; the raw
/// block also goes to eog-last.json in the data folder (to check the conversion against it).
pub fn set_eog(b: &Value, session_q: i64, data_dir: &Path) {
    let Some(g) = eog_game(b, session_q, now_ms()) else {
        return;
    };
    let mut last = EOG.lock().unwrap();
    if last.as_ref().is_some_and(|(_, x)| x["id"] == g["id"]) {
        return;
    }
    *last = Some((now_ms(), g));
    let _ = std::fs::write(data_dir.join("eog-last.json"), b.to_string());
}
/// The last game from its end-of-game block (12 hours at most)
pub fn last_eog() -> Value {
    EOG.lock()
        .unwrap()
        .as_ref()
        .filter(|(at, _)| now_ms() - at < 12 * 3600 * 1000)
        .map(|(_, g)| g.clone())
        .unwrap_or(Value::Null)
}
/// The queue of the game session (it stays through the end screens)
async fn session_queue() -> i64 {
    lcu("/lol-gameflow/v1/session", 2000, "GET")
        .await
        .and_then(|s| s["gameData"]["queue"]["id"].as_i64())
        .unwrap_or(0)
}
/// In an end phase without the block yet: read it (the event may have come before the window)
pub async fn read_eog(data_dir: &Path) {
    if let Some(b) = lcu("/lol-end-of-game/v1/eog-stats-block", 2500, "GET").await {
        if b["gameId"].as_i64().is_some_and(|x| x > 0) {
            set_eog(&b, session_queue().await, data_dir);
        }
    }
}
pub async fn eog_event(b: Value, data_dir: std::path::PathBuf) {
    if b["gameId"].as_i64().is_some_and(|x| x > 0) {
        set_eog(&b, session_queue().await, &data_dir);
    }
}

/// Everything for the Live view in one go.
pub async fn snapshot(data_dir: &Path) -> Value {
    let Some(phase) = riot::gameflow_phase().await else {
        return json!({ "clientUp": false });
    };
    let p = phase.as_str();
    let (reg, me, lb, cs, cl, ig) = tokio::join!(
        lcu("/riotclient/region-locale", 2000, "GET"),
        get("/lol-summoner/v1/current-summoner"),
        async {
            if ["Lobby", "Matchmaking", "ReadyCheck"].contains(&p) {
                lobby().await
            } else {
                None
            }
        },
        async {
            if p == "ChampSelect" {
                champ_select().await
            } else {
                None
            }
        },
        clash(),
        async {
            if ["GameStart", "InProgress", "Reconnect"].contains(&p) {
                in_game().await
            } else {
                None
            }
        },
    );
    let me = me.map(|m| m["puuid"].clone()).unwrap_or(Value::Null);
    // the end screens: the game that just ended, from its end-of-game numbers
    if POST_PHASES.contains(&p) {
        let have = EOG
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|(at, _)| now_ms() - at < 15 * 60_000);
        if !have {
            read_eog(data_dir).await;
        }
    }
    json!({ "clientUp": true, "phase": phase, "region": reg.map(|r| r["region"].clone()).unwrap_or(json!("")),
        "lobby": lb, "champSelect": cs, "clash": cl, "inGame": ig, "me": me, "eog": last_eog() })
}

// ---------- CommunityDragon (cached a day) ----------

async fn web_text(url: &str, timeout_s: u64) -> Option<(u16, String)> {
    let r = web_client()
        .get(url)
        .timeout(Duration::from_secs(timeout_s))
        .send()
        .await
        .ok()?;
    let st = r.status().as_u16();
    Some((st, r.text().await.ok()?))
}
async fn web_json(url: &str, timeout_s: u64) -> Option<Value> {
    let (st, t) = web_text(url, timeout_s).await?;
    if st != 200 {
        None
    } else {
        serde_json::from_str(&t).ok()
    }
}
fn cached(file: &Path, check: impl Fn(&Value) -> bool) -> Option<Value> {
    let c: Value = serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()?;
    (now_ms() - c["at"].as_i64().unwrap_or(0) < 86_400_000 && check(&c)).then_some(c)
}

/// Each champion's damage type from CommunityDragon ("kPhysical" / "kMagic" / "kMixed"), only for
/// the champions asked for (at most 10 new ones a call), kept on disk – it hardly ever changes.
pub async fn damage_types(data_dir: &Path, ids: &[i64]) -> Value {
    let file = data_dir.join("champion-damage.json");
    let mut known: crate::accounts::Obj = std::fs::read_to_string(&file)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let missing: Vec<i64> = ids
        .iter()
        .copied()
        .filter(|i| *i > 0 && *i < 10_000 && !known.contains_key(&i.to_string()))
        .take(10)
        .collect();
    let got = futures_util::future::join_all(missing.iter().map(|id| async move {
        let url = format!("https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/champions/{id}.json");
        let t = web_json(&url, 6).await.and_then(|v| v["tacticalInfo"]["damageType"].as_str().map(String::from));
        (*id, t)
    }))
    .await;
    let mut changed = false;
    for (id, t) in got {
        if let Some(t) = t {
            known.insert(id.to_string(), json!(t));
            changed = true;
        }
    }
    if changed {
        let _ = std::fs::write(&file, Value::Object(known.clone()).to_string());
    }
    Value::Object(
        ids.iter()
            .filter_map(|i| {
                known
                    .get(&i.to_string())
                    .map(|t| (i.to_string(), t.clone()))
            })
            .collect(),
    )
}

/// Each champion's ultimate cooldowns by rank (s, CommunityDragon), for the champions asked for (at
/// most 10 new ones a call), kept on disk a day: patches change them. None for an ultimate without
/// three ranks (Udyr, Jayce …), whose rank the level does not tell.
pub async fn ult_cooldowns(data_dir: &Path, ids: &[i64]) -> HashMap<i64, Vec<f64>> {
    let file = data_dir.join("ult-cooldowns.json");
    let old: Value = std::fs::read_to_string(&file)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    let fresh = now_ms() - old["at"].as_i64().unwrap_or(0) < DAY;
    let at = if fresh {
        old["at"].as_i64().unwrap_or(0)
    } else {
        now_ms()
    };
    let mut known: crate::accounts::Obj = match &old["c"] {
        Value::Object(o) if fresh => o.clone(),
        _ => Default::default(),
    };
    let missing: Vec<i64> = ids
        .iter()
        .copied()
        .filter(|i| *i > 0 && *i < 10_000 && !known.contains_key(&i.to_string()))
        .take(10)
        .collect();
    let got = futures_util::future::join_all(missing.iter().map(|id| async move {
        let url = format!("{GAME_DATA}v1/champions/{id}.json");
        (*id, web_json(&url, 6).await.map(|v| ult_cds_of(&v)))
    }))
    .await;
    if got.iter().any(|g| g.1.is_some()) {
        for (id, cds) in got {
            if let Some(c) = cds {
                known.insert(id.to_string(), json!(c));
            }
        }
        let _ = std::fs::write(&file, json!({ "at": at, "c": known }).to_string());
    }
    ids.iter()
        .filter_map(|i| {
            let c: Vec<f64> = known
                .get(&i.to_string())?
                .as_array()?
                .iter()
                .filter_map(Value::as_f64)
                .collect();
            (c.len() == 3).then_some((*i, c))
        })
        .collect()
}

/// The ultimate's cooldowns by rank in a champion's CommunityDragon file; empty without three ranks.
pub fn ult_cds_of(champ: &Value) -> Vec<f64> {
    let Some(r) = champ["spells"]
        .as_array()
        .and_then(|l| l.iter().find(|s| s["spellKey"] == "r"))
    else {
        return vec![];
    };
    let cds: Vec<f64> = r["cooldownCoefficients"]
        .as_array()
        .into_iter()
        .flatten()
        .take(3)
        .filter_map(Value::as_f64)
        .collect();
    if r["maxLevel"].as_i64() != Some(3) || cds.len() < 3 || cds.iter().any(|c| *c <= 0.0) {
        return vec![];
    }
    cds
}

/// (when last tried, when got and the table) – a failed fetch is tried again after a minute
type Haste = (i64, Option<(i64, std::sync::Arc<HashMap<i64, f64>>)>);
static HASTE: Mutex<Haste> = Mutex::new((0, None));

/// Each item's haste for an ultimate: the "Ability Haste" of its stats and the "Ultimate Ability
/// Haste" its passive gives (CommunityDragon's items, kept a day in memory).
pub async fn ult_haste() -> Option<std::sync::Arc<HashMap<i64, f64>>> {
    {
        let mut h = HASTE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, t)) = &h.1 {
            if now_ms() - at < DAY {
                return Some(t.clone());
            }
        }
        if now_ms() - h.0 < 60_000 {
            return h.1.as_ref().map(|x| x.1.clone());
        }
        h.0 = now_ms();
    }
    let list = web_json(&format!("{GAME_DATA}v1/items.json"), 10).await?;
    let t = std::sync::Arc::new(ult_haste_of(&list));
    if t.is_empty() {
        return None;
    }
    HASTE.lock().unwrap_or_else(|e| e.into_inner()).1 = Some((now_ms(), t.clone()));
    Some(t)
}

/// items.json → each item's haste for an ultimate (only items with some).
pub fn ult_haste_of(list: &Value) -> HashMap<i64, f64> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| {
            let h = haste_in(i["description"].as_str()?);
            (h > 0.0).then_some((i["id"].as_i64()?, h))
        })
        .collect()
}

/// "<stats><attention> 20</attention> Ability Haste<br>…</stats>…Gain 30 Ultimate Ability Haste."
fn haste_in(desc: &str) -> f64 {
    let stats = desc
        .split_once("<stats>")
        .map_or("", |(_, s)| s.split("</stats>").next().unwrap_or(""));
    let num = |s: &str| s.trim().parse::<f64>().ok();
    let plain: f64 = stats
        .split("<attention>")
        .skip(1)
        .filter_map(|part| {
            let (n, rest) = part.split_once("</attention>")?;
            rest.trim_start()
                .starts_with("Ability Haste")
                .then(|| num(n))?
        })
        .sum();
    let ult: f64 = desc
        .split("Gain ")
        .skip(1)
        .filter_map(|part| {
            let (n, rest) = part.split_once(' ')?;
            (rest.starts_with("Ultimate Ability Haste") || rest.starts_with("Ultimate Haste"))
                .then(|| num(n))?
        })
        .sum();
    plain + ult
}

const DAY: i64 = 86_400_000;
static CHAMPS: Mutex<Option<Value>> = Mutex::new(None);
/// When the list in memory is looked at again (ms): the app runs for days in the tray, and a new
/// champion came only with its next start (review 2026-12-12).
static CHAMPS_NEXT: Mutex<i64> = Mutex::new(0);
pub async fn champions(data_dir: &Path) -> Value {
    if let Some(c) = CHAMPS.lock().unwrap().clone() {
        if due(&CHAMPS_NEXT) {
            let dir = data_dir.to_path_buf();
            tauri::async_runtime::spawn(async move {
                fetch_champions(&dir).await;
            });
        }
        return c;
    }
    *CHAMPS_NEXT.lock().unwrap() = now_ms() + DAY;
    let file = data_dir.join("champions.json");
    // a list from before the classes (augment tiers by class): fetched again
    if let Some(c) = cached(&file, |c| {
        c["list"]
            .as_array()
            .is_some_and(|l| !l.is_empty() && l[0]["roles"].is_array())
    }) {
        *CHAMPS.lock().unwrap() = Some(c["list"].clone());
        return c["list"].clone();
    }
    // older than a day: use it now, fetch the new one in the background (new champions appear
    // a few seconds later instead of the page waiting for the download)
    let old = std::fs::read_to_string(&file)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .map(|c| c["list"].clone())
        .filter(|l| l.as_array().is_some_and(|l| !l.is_empty()));
    if let Some(old) = old {
        *CHAMPS.lock().unwrap() = Some(old.clone());
        let dir = data_dir.to_path_buf();
        // a good download replaces the list (memory + file); a failed one keeps the old list
        tauri::async_runtime::spawn(async move {
            fetch_champions(&dir).await;
        });
        return old;
    }
    fetch_champions(data_dir).await
}
/// Is it time again? Then the next time is a day from now.
fn due(next: &Mutex<i64>) -> bool {
    let mut n = next.lock().unwrap();
    let yes = now_ms() >= *n;
    if yes {
        *n = now_ms() + DAY;
    }
    yes
}
async fn fetch_champions(data_dir: &Path) -> Value {
    let file = data_dir.join("champions.json");
    let url = "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1/champion-summary.json";
    let mut list: Vec<Value> = vec![];
    if let Some(Value::Array(all)) = web_json(url, 6).await {
        let mut seen = std::collections::HashSet::new();
        for c in all {
            let id = c["id"].as_i64().unwrap_or(0);
            let name = c["name"].as_str().unwrap_or("").to_string();
            if id > 0 && id < 3000 && seen.insert(name.clone()) {
                list.push(
                    json!({ "id": id, "name": name, "alias": c["alias"], "roles": c["roles"] }),
                );
            }
        }
    }
    if !list.is_empty() {
        list.sort_by(|a, b| {
            a["name"]
                .as_str()
                .unwrap_or("")
                .to_lowercase()
                .cmp(&b["name"].as_str().unwrap_or("").to_lowercase())
        });
        let _ = std::fs::write(&file, json!({ "at": now_ms(), "list": list }).to_string());
        *CHAMPS.lock().unwrap() = Some(json!(list));
    }
    json!(list)
}

const GAME_DATA: &str =
    "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/";
fn asset_url(p: &str) -> String {
    let lower = p.to_lowercase();
    format!(
        "{GAME_DATA}{}",
        lower
            .strip_prefix("/lol-game-data/assets/")
            .unwrap_or(&lower)
    )
}
/// cherry-augments.json (Arena and ARAM: Mayhem) → { id: [icon, name, rarity] } – rarity as the
/// game names it without the "k" (Silver, Gold, Prismatic)
pub fn augments_of(list: Option<&Value>) -> Value {
    Value::Object(
        list.and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|x| {
                let icon = x["augmentSmallIconPath"]
                    .as_str()
                    .filter(|s| !s.is_empty())?;
                let rarity = x["rarity"]
                    .as_str()
                    .unwrap_or("")
                    .trim_start_matches('k')
                    .to_lowercase();
                Some((
                    x["id"].as_i64()?.to_string(),
                    json!([asset_url(icon), x["nameTRA"], rarity]),
                ))
            })
            .collect(),
    )
}
/// What an item is for the builds (builds.rs): "b" boots from tier 2 on, "l" a finished item (it
/// builds into nothing, costs 2000 gold or more, can be bought, no consumable), "c" a component (it still
/// builds into something; no boots, potions or support quest items, and nothing for 2000 gold or more: what
/// turns into another item by itself is finished – the effective gold, overlay.rs), "" the rest.
pub fn item_kind(x: &Value) -> &'static str {
    let cats: Vec<&str> = x["categories"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let price = x["priceTotal"].as_i64().unwrap_or(0);
    if cats.contains(&"Boots") && price >= 600 {
        return "b";
    }
    let into = x["to"].as_array().is_some_and(|t| !t.is_empty());
    let special = x["requiredChampion"]
        .as_str()
        .is_some_and(|s| !s.is_empty())
        || x["inStore"] == false
        || cats.contains(&"Consumable");
    if !into && !special && price >= 2000 {
        "l"
    } else if into
        && (1..2000).contains(&price)
        && !["Boots", "Consumable", "GoldPer"]
            .iter()
            .any(|c| cats.contains(c))
    {
        "c"
    } else {
        ""
    }
}
/// The rune trees: id -> [icon, name, the four rows (keystones first), the three rows of stat shards].
fn styles_of(v: Option<&Value>) -> Value {
    let rows = |s: &Value, stat: bool| -> Vec<Value> {
        s["slots"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|x| (x["type"] == "kStatMod") == stat)
            .map(|x| x["perks"].clone())
            .collect()
    };
    Value::Object(
        v.and_then(|v| v["styles"].as_array())
            .into_iter()
            .flatten()
            .filter_map(|s| {
                Some((
                    s["id"].as_i64()?.to_string(),
                    json!([
                        asset_url(s["iconPath"].as_str()?),
                        s["name"],
                        rows(s, false),
                        rows(s, true)
                    ]),
                ))
            })
            .collect(),
    )
}
static ASSETS: Mutex<Option<Value>> = Mutex::new(None);
static ASSETS_FAILED: Mutex<i64> = Mutex::new(0);
pub async fn game_assets(data_dir: &Path) -> Value {
    let file = data_dir.join("assets.json");
    let mut kept = ASSETS.lock().unwrap().clone();
    if kept.is_none() {
        // (a cache without the augments is from before they were shown, one before "v": 3 has no item
        // kinds, prices or rune trees, one before 4 no spell cooldowns, one before 5 no components, one
        // before 6 no champion-only items: read again)
        kept = std::fs::read_to_string(&file)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .filter(|c| {
                c["items"].as_object().is_some_and(|o| !o.is_empty())
                    && c.get("augments").is_some()
                    && c["v"] == 6
            });
        ASSETS.lock().unwrap().clone_from(&kept);
    }
    // older than a day: used now, the new one comes in the background (before, a day-old file counted
    // for nothing: a game begun offline had no item prices – review 2026-12-12)
    if let Some(a) = kept {
        if now_ms() - a["at"].as_i64().unwrap_or(0) > DAY
            && now_ms() - *ASSETS_FAILED.lock().unwrap() > 300_000
        {
            // (marks the try, so only one runs)
            *ASSETS_FAILED.lock().unwrap() = now_ms();
            tauri::async_runtime::spawn(async move {
                fetch_assets(&file).await;
            });
        }
        return a;
    }
    // offline: don't ask the internet again on every page refresh, only every 5 minutes
    if now_ms() - *ASSETS_FAILED.lock().unwrap() >= 300_000 {
        if let Some(a) = fetch_assets(&file).await {
            return a;
        }
    }
    json!({ "items": {}, "spells": {}, "perks": {}, "styles": {}, "augments": {} })
}
/// The lists from CommunityDragon, kept in the file; None when they can't be had.
async fn fetch_assets(file: &Path) -> Option<Value> {
    let f = |n: &str| format!("{GAME_DATA}v1/{n}");
    let (u1, u2, u3, u4, u5) = (
        f("items.json"),
        f("summoner-spells.json"),
        f("perks.json"),
        f("perkstyles.json"),
        f("cherry-augments.json"),
    );
    let (items, spells, perks, styles, augs) = tokio::join!(
        web_json(&u1, 10),
        web_json(&u2, 10),
        web_json(&u3, 10),
        web_json(&u4, 10),
        web_json(&u5, 10)
    );
    let map = |list: Option<&Value>| -> Value {
        Value::Object(
            list.and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|x| {
                    Some((
                        x["id"].as_i64()?.to_string(),
                        json!([asset_url(x["iconPath"].as_str()?), x["name"]]),
                    ))
                })
                .collect(),
        )
    };
    // items: [icon, name, kind, price, own] – "b" boots (from tier 2 on), "l" a finished item (builds into
    // nothing, 2000 gold or more), "c" a component, "" anything else (builds.rs sorts the stored inventories
    // with it); own: only one champion has it (Kalista's spear, Gangplank's upgrades – never in an item set)
    let items_map = Value::Object(
        items
            .as_ref()
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|x| {
                Some((
                    x["id"].as_i64()?.to_string(),
                    json!([
                        asset_url(x["iconPath"].as_str()?),
                        x["name"],
                        item_kind(x),
                        x["priceTotal"].as_i64().unwrap_or(0),
                        x["requiredChampion"]
                            .as_str()
                            .is_some_and(|s| !s.is_empty())
                    ]),
                ))
            })
            .collect(),
    );
    // summoner spells: [icon, name, cooldown] (Live counts the enemies' down)
    let spells_map = Value::Object(
        spells
            .as_ref()
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|x| {
                Some((
                    x["id"].as_i64()?.to_string(),
                    json!([asset_url(x["iconPath"].as_str()?), x["name"], x["cooldown"]]),
                ))
            })
            .collect(),
    );
    let out = json!({ "v": 6, "at": now_ms(), "items": items_map, "spells": spells_map, "perks": map(perks.as_ref()),
        "styles": styles_of(styles.as_ref()), "augments": augments_of(augs.as_ref()) });
    if out["items"].as_object().is_none_or(|o| o.is_empty()) {
        *ASSETS_FAILED.lock().unwrap() = now_ms();
        return None; // offline: try again later
    }
    let _ = std::fs::write(file, out.to_string());
    *ASSETS.lock().unwrap() = Some(out.clone());
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_team_not_in_the_running_game_is_an_old_one() {
        let card = |n: &str| json!({ "gameName": n, "tagLine": "EUW" });
        let names = vec!["me#euw".to_string(), "bot#".to_string()];
        // the last game's enemies: none of them plays
        assert!(not_in_game(&[card("Old"), card("Other")], &names));
        // one of them plays: the team is this game's
        assert!(!not_in_game(&[card("Old"), card("Me")], &names));
        // hidden cards only, no list yet, an empty team: kept
        assert!(!not_in_game(&[json!({ "hidden": true })], &names));
        assert!(!not_in_game(&[card("Old")], &[]));
        assert!(!not_in_game(&[], &names));
    }
    #[test]
    fn ultimate_cooldowns_and_haste_from_communitydragon() {
        let champ = serde_json::json!({ "spells": [
            { "spellKey": "q", "maxLevel": 5, "cooldownCoefficients": [9, 8, 7, 6, 5, 0] },
            { "spellKey": "r", "maxLevel": 3, "cooldownCoefficients": [120, 100, 80, 6, 6, 6] } ] });
        assert_eq!(super::ult_cds_of(&champ), vec![120.0, 100.0, 80.0]);
        let four = serde_json::json!({ "spells": [
            { "spellKey": "r", "maxLevel": 4, "cooldownCoefficients": [20, 18, 16, 14, 0, 0] } ] });
        assert!(super::ult_cds_of(&four).is_empty());
        let items = serde_json::json!([
            { "id": 3071, "description": "<mainText><stats><attention>45</attention> Attack Damage<br><attention>20</attention> Ability Haste</stats><br><passive>Carve</passive></mainText>" },
            { "id": 3118, "description": "<mainText><stats><attention> 90</attention> Ability Power<br><attention> 15</attention> Ability Haste</stats><br><br><passive>Scorn</passive><br>Gain 20 Ultimate Ability Haste.</mainText>" },
            { "id": 2512, "description": "<mainText><stats><attention> 45%</attention> Attack Speed</stats><br><passive>Night Vigil</passive><br>Gain 30 Ultimate Ability Haste.</mainText>" },
            { "id": 3089, "description": "<mainText><stats><attention>130</attention> Ability Power</stats></mainText>" } ]);
        let h = super::ult_haste_of(&items);
        assert_eq!(h.get(&3071), Some(&20.0));
        assert_eq!(h.get(&3118), Some(&35.0));
        assert_eq!(h.get(&2512), Some(&30.0));
        assert_eq!(h.get(&3089), None);
    }

    /// The offered champions as League lays out their cards: of three the third in the middle
    /// (Nidalee, Locke, Tryndamere in League – listed Nidalee, Tryndamere, Locke; user 2026-12-11)
    #[test]
    fn offered_cards_in_leagues_order() {
        use super::card_order;
        assert_eq!(card_order(vec![76, 23, 950]), vec![76, 950, 23]);
        assert_eq!(card_order(vec![79, 876]), vec![79, 876]);
        // a random card goes last (and is not shown): the other two keep their places
        assert_eq!(card_order(vec![-3, 79, 876]), vec![79, 876]);
        assert_eq!(card_order(vec![79, -3, 876]), vec![79, 876]);
        assert!(card_order(vec![]).is_empty());
    }
    #[test]
    fn the_map_decides_the_builds_practice_tool_is_summoners_rift() {
        use serde_json::json;
        let s = |map: i64, mode: &str| json!({ "map": { "id": map }, "gameData": { "queue": { "mapId": map, "gameMode": mode } } });
        assert_eq!(super::map_kind(&s(11, "PRACTICETOOL")), Some("sr"));
        assert_eq!(super::map_kind(&s(11, "CLASSIC")), Some("sr"));
        assert_eq!(super::map_kind(&s(12, "ARAM")), Some("aram"));
        assert_eq!(super::map_kind(&s(30, "CHERRY")), Some("other"));
        assert_eq!(super::map_kind(&json!({})), None);
        // ARAM: Mayhem is ARAM for the builds, without rune pages
        assert_eq!(super::map_kind(&s(12, "KIWI")), Some("aram"));
        assert!(super::no_runes(&s(12, "KIWI")));
        assert!(!super::no_runes(&s(12, "ARAM")) && !super::no_runes(&s(11, "CLASSIC")));
    }

    #[test]
    fn components_finished_items_and_boots() {
        use serde_json::json;
        let kind = |price: i64, to: &[i64], cats: &[&str]| {
            super::item_kind(
                &json!({ "priceTotal": price, "to": to, "categories": cats, "inStore": true }),
            )
        };
        // Serrated Dirk, Tear, Needlessly Large Rod
        assert_eq!(kind(1000, &[6697], &["Damage"]), "c");
        assert_eq!(kind(400, &[3003], &["Mana"]), "c");
        assert_eq!(kind(1200, &[3157], &["SpellDamage"]), "c");
        // Trinity Force; Whispering Circlet turns into its next form by itself
        assert_eq!(kind(3333, &[], &["Damage"]), "l");
        assert_eq!(kind(2250, &[2530], &["Health"]), "");
        // boots before and after the upgrade, a refillable potion, the support item, Doran's Blade
        assert_eq!(kind(300, &[3006], &["Boots"]), "");
        assert_eq!(kind(1100, &[3172], &["Boots"]), "b");
        assert_eq!(kind(150, &[2033], &["Consumable"]), "");
        assert_eq!(kind(400, &[3869], &["GoldPer"]), "");
        assert_eq!(kind(450, &[], &["Damage", "Lane"]), "");
    }

    #[test]
    fn rune_trees_with_their_rows_and_shards() {
        use serde_json::json;
        let v = json!({ "styles": [{ "id": 8400, "name": "Resolve", "iconPath": "/lol-game-data/assets/v1/perk-images/styles/7204_resolve.png",
            "slots": [{ "type": "kKeyStone", "perks": [8437, 8439] }, { "type": "kMixedRegularSplashable", "perks": [8446] },
                { "type": "kStatMod", "perks": [5008, 5005] }] }] });
        let s = super::styles_of(Some(&v));
        assert_eq!(s["8400"][1], "Resolve");
        assert_eq!(s["8400"][2], json!([[8437, 8439], [8446]]));
        assert_eq!(s["8400"][3], json!([[5008, 5005]]));
    }

    #[test]
    fn a_player_left_out_of_the_teams_gets_a_hidden_card() {
        use serde_json::json;
        let card = |c: i64| json!({ "championId": c, "puuid": format!("p{c}") });
        let mut one: Vec<_> = [1, 2, 3, 4, 5].map(card).to_vec();
        let mut two: Vec<_> = [6, 7, 8, 9].map(card).to_vec();
        let picks = json!([1, 2, 3, 4, 5, 6, 7, 8, 9, 10].map(|c| json!({ "championId": c })));
        super::fill_missing(&mut one, &mut two, &picks);
        assert_eq!(two.len(), 5);
        assert_eq!(two[4]["hidden"], true);
        assert_eq!(two[4]["championId"], 10);
        // both short: the side isn't known – nothing added
        let mut a: Vec<_> = [1, 2, 3, 4].map(card).to_vec();
        let mut b: Vec<_> = [6, 7, 8, 9].map(card).to_vec();
        super::fill_missing(&mut a, &mut b, &picks);
        assert_eq!((a.len(), b.len()), (4, 4));
    }
    #[test]
    fn own_champion_before_the_lock_in() {
        use serde_json::json;
        let cs = |acts: serde_json::Value| json!({ "localPlayerCellId": 2, "actions": acts });
        // only the pre-pick
        let me = json!({ "cellId": 2, "championId": 0, "championPickIntent": 86 });
        assert_eq!(super::my_champ(&cs(json!([])), &me), 86);
        // hovered in the own pick turn: that one, not the pre-pick (bans and others' picks don't count)
        let acts = json!([[{ "actorCellId": 2, "type": "ban", "championId": 7 }],
            [{ "actorCellId": 1, "type": "pick", "championId": 9 }, { "actorCellId": 2, "type": "pick", "championId": 24 }]]);
        assert_eq!(super::my_champ(&cs(acts.clone()), &me), 24);
        // locked
        let me = json!({ "cellId": 2, "championId": 122, "championPickIntent": 86 });
        assert_eq!(super::my_champ(&cs(acts), &me), 122);
        assert_eq!(super::my_champ(&cs(json!(null)), &json!({})), 0);
    }

    #[test]
    fn end_of_game_block_becomes_a_game() {
        use serde_json::json;
        let pl = |i: i64, team: i64| {
            json!({ "puuid": format!("p{i}"), "riotIdGameName": format!("N{i}"), "riotIdTagLine": "EUW", "championId": 100 + i,
            "detectedTeamPosition": (["TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY"][(i % 5) as usize]),
            "teamId": team, "spell1Id": 4, "spell2Id": 14, "items": [3031, 0, 0, 0, 0, 0, 3340],
            "stats": { "CHAMPIONS_KILLED": i, "NUM_DEATHS": 2, "ASSISTS": 3, "MINIONS_KILLED": 150, "NEUTRAL_MINIONS_KILLED": 10, "GOLD_EARNED": 9000 + i,
                "TOTAL_DAMAGE_DEALT_TO_CHAMPIONS": 20000 + i, "TOTAL_DAMAGE_TAKEN": 15000, "VISION_SCORE": 20, "LEVEL": 16, "PERK0": 8112, "PERK_SUB_STYLE": 8300,
                "PLAYER_AUGMENT_1": if i == 0 { 1390 } else { 0 } } })
        };
        let b = json!({ "gameId": 77, "gameLength": 1800, "gameMode": "CLASSIC", "queueType": "RANKED_SOLO_5x5",
            "teams": [{ "teamId": 100, "isWinningTeam": true, "players": (0..5).map(|i| pl(i, 100)).collect::<Vec<_>>() },
                      { "teamId": 200, "isWinningTeam": false, "players": (5..10).map(|i| pl(i, 200)).collect::<Vec<_>>() }] });
        let g = super::eog_game(&b, 0, 10_000_000).unwrap();
        assert_eq!(g["id"], "77");
        assert_eq!(g["q"], 420);
        assert_eq!(g["t"], 10_000_000 - 1_800_000);
        assert_eq!(g["eog"], true);
        assert_eq!(g["players"][2]["pos"], "mid");
        assert_eq!(g["players"][9]["pos"], "support");
        let p = &g["players"][3];
        assert_eq!(
            (
                p["k"].as_i64(),
                p["d"].as_i64(),
                p["a"].as_i64(),
                p["cs"].as_i64()
            ),
            (Some(3), Some(2), Some(3), Some(160))
        );
        assert_eq!(
            (
                p["gold"].as_i64(),
                p["dmg"].as_i64(),
                p["x"]["taken"].as_i64()
            ),
            (Some(9003), Some(20003), Some(15000))
        );
        assert_eq!(p["name"], "N3");
        assert_eq!(p["items"], json!([3031, 0, 0, 0, 0, 0, 3340]));
        assert_eq!(p["win"], true);
        assert_eq!(g["players"][7]["win"], false);
        assert_eq!(g["players"][0]["aug"], json!([1390]));
        // the block's match-details names: every figure of the columns at once
        let mut b3 = b.clone();
        b3["teams"][0]["players"][1]["stats"]["damageSelfMitigated"] = json!(5000);
        b3["teams"][0]["players"][1]["stats"]["totalDamageTaken"] = json!(15000);
        b3["teams"][0]["players"][1]["stats"]["timeCCingOthers"] = json!(12);
        b3["teams"][0]["players"][1]["stats"]["roleBoundItem"] = json!(1209);
        assert_eq!(
            super::eog_game(&b3, 0, 0).unwrap()["players"][1]["rq"],
            1209
        );
        let x = &super::eog_game(&b3, 0, 0).unwrap()["players"][1]["x"];
        assert_eq!(
            (x["mitig"].as_i64(), x["cc"].as_i64(), x["taken"].as_i64()),
            (Some(5000), Some(12), Some(15000))
        );
        // the session's queue when the block names none the app knows
        let mut b2 = b.clone();
        b2["queueType"] = json!("SOMETHING_NEW");
        assert_eq!(super::eog_game(&b2, 1700, 0).unwrap()["q"], 1700);
        assert!(super::eog_game(&json!({ "gameId": 0 }), 0, 0).is_none());
    }
    #[test]
    fn augments_with_icon_name_and_rarity() {
        let a = super::augments_of(Some(&serde_json::json!([
            { "id": 1390, "nameTRA": "Phenomenal Evil", "rarity": "kGold", "augmentSmallIconPath": "/lol-game-data/assets/ASSETS/UX/Kiwi/Augments/Icons/ARAM_PhenomenalEvil_small.png" },
            { "id": 5, "nameTRA": "No icon", "augmentSmallIconPath": "" }
        ])));
        assert_eq!(a["1390"][1], "Phenomenal Evil");
        assert_eq!(a["1390"][2], "gold");
        assert!(a["1390"][0]
            .as_str()
            .unwrap()
            .ends_with("assets/ux/kiwi/augments/icons/aram_phenomenalevil_small.png"));
        assert!(a.get("5").is_none());
    }
    #[test]
    fn lobby_penalties_name_their_player() {
        let elig = serde_json::json!([
            { "queueId": 440, "restrictions": [{ "restrictionCode": "QueueLockout", "summonerIds": [9] }] },
            { "queueId": 420, "restrictions": [
                { "restrictionCode": "QueueDodger", "summonerIds": [7], "expiredTimestamp": 5000, "restrictionArgs": { "x": 1 } },
                { "restrictionCode": "TeamSizeRestriction", "summonerIds": [7, 8] },
                { "restrictionCode": "LeaverBusted", "summonerIdsString": "8, 7" } ] }
        ]);
        let search = serde_json::json!({ "lowPriorityData": { "penalizedSummonerIds": [8], "penaltyTime": 60, "penaltyTimeRemaining": 30 },
            "errors": [{ "errorType": "QUEUE_DODGER", "penaltyTimeRemaining": 10, "penalizedSummonerId": 7 }] });
        let p = super::member_penalties(Some(&elig), Some(&search), 420, 1000);
        let codes = |id: &str| {
            p.get(id)
                .map(|l| {
                    l.iter()
                        .map(|x| x["code"].as_str().unwrap().to_string())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        };
        assert_eq!(
            codes("7"),
            vec!["QueueDodger", "LeaverBusted", "QUEUE_DODGER"]
        );
        assert_eq!(codes("8"), vec!["LeaverBusted", "LowPriorityQueue"]);
        // another queue's restriction and a team-size one are no penalty of anyone here
        assert!(codes("9").is_empty());
        assert_eq!(p["8"][1]["until"], 31_000);
        assert_eq!(p["8"][1]["low"], 60);
        assert_eq!(p["7"][0]["until"], 5000);
        assert!(super::member_penalties(None, None, 420, 0).is_empty());
    }

    #[test]
    fn lobby_party_only_with_others_and_recent() {
        let now = 10 * 3600 * 1000;
        let two = (now - 1000, vec!["a".to_string(), "b".to_string()]);
        assert_eq!(super::party_of(&two, now), vec!["a", "b"]);
        // alone in the lobby: no party
        assert!(super::party_of(&(now, vec!["a".to_string()]), now).is_empty());
        // seen too long ago
        assert!(super::party_of(&(now - super::PARTY_AGE - 1, two.1.clone()), now).is_empty());
        let lb =
            serde_json::json!({ "members": [{ "puuid": "x" }, { "puuid": "" }, { "puuid": "y" }] });
        super::note_party(&lb);
        assert_eq!(super::party(), vec!["x", "y"]);
    }
}
