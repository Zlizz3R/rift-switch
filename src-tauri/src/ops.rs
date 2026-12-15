//! What the window's buttons do to the account list – categories, order, penalties – and a few
//! small decisions of the background part, as plain functions (tested below; main.rs only calls them
//! and saves).

use crate::accounts::{str_of, truthy, Obj};
use crate::store::State;
use serde_json::{json, Value};

// ---------- categories ----------

/// New category at the end; an empty name becomes `default_name`. Returns its id.
pub fn cat_add(st: &mut State, name: &str, default_name: &str, id: &str) -> String {
    let name: String = name.trim().chars().take(32).collect();
    let name = if name.is_empty() {
        default_name.to_string()
    } else {
        name
    };
    st.categories.push(
        json!({ "id": id, "name": name, "collapsed": false })
            .as_object()
            .unwrap()
            .clone(),
    );
    id.to_string()
}
/// false = unknown category or empty name (nothing changed)
pub fn cat_rename(st: &mut State, id: &str, name: &str) -> bool {
    let n: String = name.trim().chars().take(32).collect();
    if n.is_empty() {
        return false;
    }
    match st.categories.iter_mut().find(|x| str_of(x, "id") == id) {
        Some(c) => {
            c.insert("name".into(), json!(n));
            true
        }
        None => false,
    }
}
pub fn cat_toggle(st: &mut State, id: &str) -> bool {
    match st.categories.iter_mut().find(|x| str_of(x, "id") == id) {
        Some(c) => {
            let v = !truthy(c.get("collapsed"));
            c.insert("collapsed".into(), json!(v));
            true
        }
        None => false,
    }
}
/// One place up (dir < 0) or down; false at either end.
pub fn cat_move(st: &mut State, id: &str, dir: f64) -> bool {
    let Some(i) = st.categories.iter().position(|x| str_of(x, "id") == id) else {
        return false;
    };
    let j = if dir < 0.0 {
        i.checked_sub(1)
    } else {
        Some(i + 1)
    };
    match j.filter(|j| *j < st.categories.len()) {
        Some(j) => {
            st.categories.swap(i, j);
            true
        }
        None => false,
    }
}
/// The category goes; its accounts stay, without a category.
pub fn cat_del(st: &mut State, id: &str) {
    st.categories.retain(|x| str_of(x, "id") != id);
    for a in &mut st.accounts {
        if str_of(a, "category") == id {
            a.remove("category");
        }
    }
}

/// New order of the tiles: `list` is [{ puuid, category }] ("arrange", drag & drop / "move to") or
/// [puuid] ("reorder"). Unknown ids and repeats are ignored, accounts missing from the list keep
/// their place at the end, a category that doesn't exist means none.
pub fn arrange(st: &mut State, list: &[Value], with_categories: bool) {
    let mut next: Vec<Obj> = vec![];
    for item in list {
        let (id, cat) = if with_categories {
            (
                item["puuid"].as_str().unwrap_or(""),
                item["category"].as_str(),
            )
        } else {
            (item.as_str().unwrap_or(""), None)
        };
        if next.iter().any(|a| str_of(a, "puuid") == id) {
            continue;
        }
        let Some(mut acc) = st.account(id).cloned() else {
            continue;
        };
        if with_categories {
            match cat
                .filter(|k| !k.is_empty() && st.categories.iter().any(|x| str_of(x, "id") == *k))
            {
                Some(k) => {
                    acc.insert("category".into(), json!(k));
                }
                None => {
                    acc.remove("category");
                }
            }
        }
        next.push(acc);
    }
    for a in &st.accounts {
        if !next
            .iter()
            .any(|x| str_of(x, "puuid") == str_of(a, "puuid"))
        {
            next.push(a.clone());
        }
    }
    st.accounts = next;
}

// ---------- penalties ----------

/// An account's known penalties (from its own last login): kept until they run out.
pub fn set_penalties(a: &mut Obj, list: Vec<Value>, now: i64) {
    let list: Vec<Value> = list
        .into_iter()
        .filter(|p| p["until"].as_i64().is_none_or(|u| u == 0 || u > now))
        .collect();
    if list.is_empty() {
        a.remove("penalties");
    } else {
        a.insert("penalties".into(), json!({ "at": now, "list": list }));
    }
}

/// The low priority queue of an account, kept until it is really over (not only this game's wait):
/// lowPrio = { games?, perGame? (seconds), at }.
/// `queue`: what a running search says (Some(0) = searching without it -> over).
/// `notice_games`: games left from the LeaverBuster notices (Some(None) = notices read, none left).
pub fn set_low_prio(
    a: &mut Obj,
    queue: Option<i64>,
    notice_games: Option<Option<i64>>,
    now: i64,
) -> bool {
    let before = a.get("lowPrio").cloned();
    let mut lp = before
        .clone()
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    match queue {
        Some(0) => {
            lp.clear();
        }
        Some(s) => {
            lp.insert("perGame".into(), json!(s));
        }
        None => {}
    }
    match notice_games {
        Some(Some(g)) => {
            lp.insert("games".into(), json!(g));
        }
        // the notices said nothing more: over, if they were what told us
        Some(None) if lp.contains_key("games") => {
            lp.clear();
        }
        _ => {}
    }
    if lp.is_empty() {
        a.remove("lowPrio");
    } else {
        lp.insert("at".into(), json!(now));
        a.insert("lowPrio".into(), Value::Object(lp));
    }
    let after = a.get("lowPrio");
    before.as_ref().map(|v| {
        let mut v = v.clone();
        v.as_object_mut().map(|o| o.remove("at"));
        v
    }) != after.map(|v| {
        let mut v = v.clone();
        v.as_object_mut().map(|o| o.remove("at"));
        v
    })
}

// ---------- logging in ----------

/// The wanted account is already the one the Riot Client signs in with by itself: its files stay
/// untouched, only the client is started. `remembered` / `owner`: what the Data folder holds and whose
/// it is; `active`: the account the app saw last – only counts when the folder doesn't say.
pub fn keep_sign_in(
    want: &str,
    remembered: bool,
    owner: Option<&str>,
    active: Option<&str>,
) -> bool {
    remembered && owner.or(active) == Some(want)
}
/// For which account the sign-in in the Data folder is saved before another one replaces it: the one
/// it names itself, else the one the Riot Client is signed in to. Never a guess – a copy saved for the
/// wrong account would log in the wrong one.
pub fn sign_in_of<'a>(
    remembered: bool,
    owner: Option<&'a str>,
    signed_in: Option<&'a str>,
) -> Option<&'a str> {
    owner.or(signed_in).filter(|_| remembered)
}
/// Kept the files, but the client came up as another account: log in the normal way after all.
pub fn kept_wrong(kept: Option<&str>, signed_in: &str) -> bool {
    kept.is_some_and(|k| k != signed_in)
}
/// How long the Riot Client must stay signed out until the password is typed (ms). With a sign-in of
/// its own it needs a while (about 5 s on a fast PC) – a login typed over it would ask for a new code.
pub fn settle_ms(signs_in_alone: bool, old_copy: bool) -> i64 {
    match (signs_in_alone, old_copy) {
        (true, _) => 12_000,
        (false, true) => 4_000,
        (false, false) => 1_500,
    }
}

/// Asked to quit, the Riot Client has had its time: it is gone, hasn't answered for 2 s (it logs out of
/// the chat within a second after its last answer, its background part may stay), or 8 s are over (ms).
pub fn quit_over(there: bool, waited: i64, silent: i64) -> bool {
    !there || silent >= 2_000 || waited >= 8_000
}

/// Since when the account exists ("2010-10-23"), from its stored collection: the day read at a login;
/// until then the year of its oldest skin – only up to 2015, a later first skin says little about the age.
pub fn account_since(coll: Option<&Value>) -> Option<String> {
    let coll = coll?;
    if let Some(d) = coll["since"].as_str() {
        return Some(d.to_string());
    }
    coll["skins"]
        .as_array()?
        .iter()
        .filter_map(|s| s.get(5)?.as_i64())
        .filter(|y| *y >= 2009)
        .min()
        .filter(|y| *y <= 2015)
        .map(|y| format!("{y}-07")) // the middle of that year; no day: only the year is known
}

// ---------- small decisions ----------

/// How long until the next look at League (ms). Fast while the window is open or something waits
/// (a login, an add, a queue for auto-accept, a waiting time); in the tray 15 s, 60 s once the
/// client's events are connected (they wake the app up when something happens).
pub fn poll_ms(waiting: bool, queue: bool, window_open: bool, events: bool) -> u64 {
    if waiting || queue || window_open {
        if events && !waiting {
            10_000
        } else {
            4_000
        }
    } else if events {
        60_000
    } else {
        15_000
    }
}

/// op.gg multi-search for up to 5 Riot IDs; None without any.
pub fn opgg_multi_url(region: &str, ids: &[Value]) -> Option<String> {
    let list: Vec<String> = ids
        .iter()
        .take(5)
        .map(|x| {
            x.as_str()
                .unwrap_or("")
                .chars()
                .filter(|c| c.is_alphanumeric() || " #_.-".contains(*c))
                .collect::<String>()
        })
        .filter(|s| !s.is_empty())
        .collect();
    if list.is_empty() {
        return None;
    }
    let reg = crate::regions::web(region);
    let q: String = list
        .join(",")
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    Some(format!("https://op.gg/multisearch/{reg}?summoners={q}"))
}

/// The ranked split from League's `/lol-seasons/v1/season/product/LOL`: when it started and ends,
/// and which split of the year it is ({ start, end, n, of }); None when the client says nothing usable.
pub fn split_of(v: &Value) -> Option<Value> {
    let end = v.get("seasonEnd")?.as_i64().filter(|e| *e > 0)?;
    let start = v.get("seasonStart").and_then(Value::as_i64).unwrap_or(0);
    let m = v.get("metadata");
    let n = m
        .and_then(|m| m.get("currentSplit"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let of = m
        .and_then(|m| m.get("totalSplit"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    Some(serde_json::json!({ "start": start, "end": end, "n": n, "of": of }))
}

/// Links the window may open: the stats sites and the support page, nothing else.
pub fn allowed_url(u: &str) -> bool {
    [
        "op.gg/",
        "u.gg/",
        "leagueofgraphs.com/",
        "porofessor.gg/",
        "mobalytics.gg/",
        "buymeacoffee.com/",
        // the champ select helper's link to a matchup (opened by a click, never read by the app)
        "counterstats.net/",
        "lolalytics.com/",
        // Tools › Patch notes: Riot's list of them
        "leagueoflegends.com/",
    ]
    .iter()
    .any(|d| u.starts_with(&format!("https://{d}")) || u.starts_with(&format!("https://www.{d}")))
}

// ---------- diagnostics ----------

/// The error-log line of a panic: thread, place and message on one line.
pub fn panic_line(thread: &str, at: &str, msg: &str) -> String {
    let msg = msg.replace(['\r', '\n'], " ");
    format!("thread '{thread}' at {at}: {}", msg.trim())
}
/// One line of the error log made safe to share: the user folder, account ids (UUIDs),
/// Riot IDs (Name#TAG) and e-mail addresses are replaced.
pub fn redact(line: &str, home: &str) -> String {
    let mut s = line.to_string();
    if home.chars().count() > 3 {
        // ignoring case, character by character on the original text: lowercasing can change a
        // character's length ("İ"), so places in a lowercased copy would cut the original wrongly
        let same = |a: char, b: char| a == b || a.to_lowercase().eq(b.to_lowercase());
        let at = |rest: &str| -> Option<usize> {
            let mut it = rest.char_indices();
            for h in home.chars() {
                let (_, c) = it.next()?;
                if !same(c, h) {
                    return None;
                }
            }
            Some(it.next().map_or(rest.len(), |(i, _)| i))
        };
        let mut out = String::new();
        let mut i = 0;
        while i < s.len() {
            if let Some(n) = at(&s[i..]) {
                out.push_str("%USERPROFILE%");
                i += n;
            } else {
                let c = s[i..].chars().next().unwrap_or(' ');
                out.push(c);
                i += c.len_utf8();
            }
        }
        s = out;
    }
    s.split_inclusive(|c: char| c.is_whitespace() || "()[]{}\",'".contains(c))
        .map(|tok| {
            let end = tok
                .rfind(|c: char| !(c.is_whitespace() || "()[]{}\",'".contains(c)))
                .map_or(0, |i| i + tok[i..].chars().next().map_or(1, char::len_utf8));
            let (w, rest) = tok.split_at(end);
            let w2 = if is_uuid(w) {
                "<id>".to_string()
            } else if w.contains('@') && w.contains('.') {
                "<e-mail>".to_string()
            } else if let Some((n, t)) = w.split_once('#') {
                if !n.is_empty()
                    && (2..=5).contains(&t.chars().count())
                    && t.chars().all(char::is_alphanumeric)
                {
                    "<riot-id>".to_string()
                } else {
                    w.to_string()
                }
            } else {
                w.to_string()
            };
            w2 + rest
        })
        .collect()
}
fn is_uuid(w: &str) -> bool {
    let w = w.strip_prefix("new-").unwrap_or(w);
    w.len() == 36
        && w.chars().enumerate().all(|(i, c)| {
            if [8, 13, 18, 23].contains(&i) {
                c == '-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}

// ---------- rank goal ----------

/// A rank goal from the window: { tier, division } up to Master (Grandmaster and Challenger have
/// no fixed LP line). None = not a valid goal (the goal is removed).
pub fn goal_of(v: &Value) -> Option<Value> {
    const TIERS: [&str; 8] = [
        "IRON", "BRONZE", "SILVER", "GOLD", "PLATINUM", "EMERALD", "DIAMOND", "MASTER",
    ];
    let tier = v.get("tier")?.as_str()?;
    if !TIERS.contains(&tier) {
        return None;
    }
    if tier == "MASTER" {
        return Some(json!({ "tier": tier }));
    }
    let div = v.get("division").and_then(Value::as_str).unwrap_or("IV");
    ["I", "II", "III", "IV"]
        .contains(&div)
        .then(|| json!({ "tier": tier, "division": div }))
}

// ---------- past seasons, entered by hand ----------

/// Earlier seasons the user typed in or pasted: [{ season, queue, tier, division, lp, elo, wins, losses }],
/// cleaned (unknown values dropped, at most 40). Kept apart from anything read from games.
pub fn seasons_of(v: &Value) -> Vec<Value> {
    const TIERS: [&str; 10] = [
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
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let season: String = e["season"]
                .as_str()?
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || " -./".contains(*c))
                .take(12)
                .collect();
            if season.trim().is_empty() {
                return None;
            }
            let queue = match e["queue"].as_str().unwrap_or("solo") {
                "flex" => "flex",
                _ => "solo",
            };
            let tier = e["tier"].as_str().filter(|t| TIERS.contains(t)).unwrap_or("");
            let div = e["division"]
                .as_str()
                .filter(|d| ["I", "II", "III", "IV", "V"].contains(d) && !tier.is_empty())
                .unwrap_or("");
            let n = |k: &str| e[k].as_i64().filter(|n| (0..=5000).contains(n));
            let (lp, elo, w, l) = (n("lp"), n("elo"), n("wins"), n("losses"));
            if tier.is_empty() && lp.is_none() && elo.is_none() && w.is_none() && l.is_none() {
                return None;
            }
            Some(json!({ "season": season.trim(), "queue": queue, "tier": tier, "division": div, "lp": lp, "elo": elo, "wins": w, "losses": l }))
        })
        .take(40)
        .collect()
}

// ---------- mastery ----------

/// One line of an account's mastery history: the champions whose points changed since the last
/// reading ({ at, c: { "<id>": points } }). The first reading keeps every champion (the baseline).
/// None = nothing changed (no line is written).
pub fn mastery_changes(old: Option<&Value>, new: &Value) -> Option<Value> {
    let champs = new.get("champs")?.as_object()?;
    let before = old.and_then(|o| o.get("champs")).and_then(Value::as_object);
    let pts = |v: &Value| v.get(0).and_then(Value::as_i64).unwrap_or(0);
    let c: Obj = champs
        .iter()
        .filter(|(id, v)| {
            before
                .and_then(|b| b.get(*id))
                .is_none_or(|o| pts(o) != pts(v))
        })
        .map(|(id, v)| (id.clone(), json!(pts(v))))
        .collect();
    (!c.is_empty()).then(|| json!({ "at": new["at"], "c": c }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::normalize;

    #[test]
    fn panic_line_is_one_line() {
        assert_eq!(
            panic_line("main", "src/x.rs:4", "bad\nthing\r\n"),
            "thread 'main' at src/x.rs:4: bad thing"
        );
    }

    #[test]
    fn mastery_history_keeps_only_changes() {
        let a = json!({ "at": 1, "champs": { "420": [1000, 5], "74": [200, 1] } });
        let first = mastery_changes(None, &a).unwrap();
        assert_eq!(first, json!({ "at": 1, "c": { "420": 1000, "74": 200 } }));
        let same = json!({ "at": 2, "champs": { "420": [1000, 5], "74": [200, 1] } });
        assert!(mastery_changes(Some(&a), &same).is_none());
        let b = json!({ "at": 3, "champs": { "420": [1900, 6], "74": [200, 1], "1": [50, 1] } });
        assert_eq!(
            mastery_changes(Some(&a), &b).unwrap(),
            json!({ "at": 3, "c": { "420": 1900, "1": 50 } })
        );
        assert!(mastery_changes(Some(&a), &json!({})).is_none());
    }

    fn st() -> State {
        normalize(json!({
            "accounts": [{ "puuid": "a" }, { "puuid": "b", "category": "c1" }, { "puuid": "c" }],
            "categories": [{ "id": "c1", "name": "One" }, { "id": "c2", "name": "Two" }] }))
    }
    fn order(s: &State) -> Vec<String> {
        s.accounts
            .iter()
            .map(|a| str_of(a, "puuid").to_string())
            .collect()
    }

    #[test]
    fn categories() {
        let mut s = st();
        assert_eq!(cat_add(&mut s, "   ", "New category", "c3"), "c3");
        assert_eq!(s.categories[2]["name"], "New category");
        cat_add(&mut s, &"x".repeat(50), "N", "c4");
        assert_eq!(s.categories[3]["name"].as_str().unwrap().len(), 32);
        assert!(cat_rename(&mut s, "c1", " Mains "));
        assert_eq!(s.categories[0]["name"], "Mains");
        assert!(!cat_rename(&mut s, "c1", "  "));
        assert!(!cat_rename(&mut s, "nope", "x"));
        assert!(cat_toggle(&mut s, "c2"));
        assert_eq!(s.categories[1]["collapsed"], true);
        assert!(cat_toggle(&mut s, "c2"));
        assert_eq!(s.categories[1]["collapsed"], false);
        assert!(!cat_move(&mut s, "c1", -1.0), "first can't go up");
        assert!(cat_move(&mut s, "c1", 1.0));
        assert_eq!(s.categories[1]["id"], "c1");
        assert!(!cat_move(&mut s, "c4", 1.0), "last can't go down");
        cat_del(&mut s, "c1");
        assert!(s.categories.iter().all(|c| c["id"] != "c1"));
        assert!(
            s.accounts[1].get("category").is_none(),
            "its accounts stay, without category"
        );
        assert_eq!(s.accounts.len(), 3);
    }

    #[test]
    fn drag_and_drop_order() {
        let mut s = st();
        arrange(
            &mut s,
            &[
                json!({ "puuid": "c", "category": "c2" }),
                json!({ "puuid": "a" }),
                json!({ "puuid": "c" }),
                json!({ "puuid": "zz" }),
            ],
            true,
        );
        assert_eq!(
            order(&s),
            ["c", "a", "b"],
            "repeats and unknown ids ignored, the rest keeps its place"
        );
        assert_eq!(s.accounts[0]["category"], "c2");
        assert!(s.accounts[1].get("category").is_none());
        arrange(&mut s, &[json!({ "puuid": "a", "category": "gone" })], true);
        assert!(
            s.account("a").unwrap().get("category").is_none(),
            "a category that doesn't exist = none"
        );
        arrange(&mut s, &[json!("b"), json!("a")], false);
        assert_eq!(order(&s), ["b", "a", "c"]);
        assert_eq!(
            s.account("b").unwrap()["category"],
            "c1",
            "reorder keeps categories"
        );
    }

    #[test]
    fn penalties_run_out() {
        let mut a = Obj::new();
        set_penalties(
            &mut a,
            vec![
                json!({ "code": "A", "until": 50 }),
                json!({ "code": "B", "until": 0 }),
                json!({ "code": "C", "until": 500 }),
            ],
            100,
        );
        let codes: Vec<&str> = a["penalties"]["list"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["code"].as_str().unwrap())
            .collect();
        assert_eq!(codes, ["B", "C"], "run out = gone, no end = kept");
        set_penalties(&mut a, vec![json!({ "code": "A", "until": 50 })], 100);
        assert!(a.get("penalties").is_none());
    }

    #[test]
    fn the_right_sign_in_stays() {
        // the files name the wanted account: kept, whatever the app saw last
        assert!(keep_sign_in("a", true, Some("a"), None));
        assert!(keep_sign_in("a", true, Some("a"), Some("b")));
        // another account's (the app saw "a" last, then someone logged in by hand as "b")
        assert!(!keep_sign_in("a", true, Some("b"), Some("a")));
        // without "Stay signed in" nothing would sign in by itself
        assert!(!keep_sign_in("a", false, Some("a"), Some("a")));
        // files that don't say whose they are: the account seen last
        assert!(keep_sign_in("a", true, None, Some("a")));
        assert!(!keep_sign_in("a", true, None, Some("b")));
        assert!(!keep_sign_in("a", true, None, None));
        // … and if that was wrong, the normal login follows
        assert!(kept_wrong(Some("a"), "b"));
        assert!(!kept_wrong(Some("a"), "a"));
        assert!(!kept_wrong(None, "b"));
    }
    #[test]
    fn whose_sign_in_is_saved() {
        // Riot closed: the files say it
        assert_eq!(sign_in_of(true, Some("b"), None), Some("b"));
        // they win over the client's answer (it is the files that are saved)
        assert_eq!(sign_in_of(true, Some("b"), Some("a")), Some("b"));
        assert_eq!(sign_in_of(true, None, Some("a")), Some("a"));
        // unknown or nothing remembered: no copy
        assert_eq!(sign_in_of(true, None, None), None);
        assert_eq!(sign_in_of(false, Some("b"), Some("b")), None);
        assert!(settle_ms(true, false) > settle_ms(false, true));
        assert!(settle_ms(false, true) > settle_ms(false, false));
    }
    #[test]
    fn the_riot_client_gets_time_to_log_out() {
        assert!(quit_over(false, 300, 0), "gone: go on at once");
        assert!(!quit_over(true, 1_500, 0), "still answers");
        assert!(
            !quit_over(true, 2_500, 1_200),
            "just went quiet: logging out"
        );
        assert!(quit_over(true, 3_500, 2_100), "quiet long enough");
        assert!(quit_over(true, 8_000, 0), "never forever");
    }
    #[test]
    fn the_age_of_an_account() {
        let skin = |y: i64| json!([1001, "Goth Annie", "/t.jpg", 2, 1, y]);
        let of = |c: Value| account_since(Some(&c));
        assert_eq!(
            of(json!({ "since": "2012-04-19", "skins": [skin(2011)] })).as_deref(),
            Some("2012-04-19")
        );
        assert_eq!(
            of(json!({ "skins": [skin(0), skin(2014), skin(2010)] })).as_deref(),
            Some("2010-07")
        );
        // a first skin in 2026 can be on an old account
        assert_eq!(of(json!({ "skins": [skin(2026)] })), None);
        assert_eq!(of(json!({ "skins": [[1, "x", "/y"]] })), None);
        assert_eq!(account_since(None), None);
    }
    #[test]
    fn polling_pace() {
        assert_eq!(
            poll_ms(false, false, false, false),
            15_000,
            "tray, no events"
        );
        assert_eq!(
            poll_ms(false, false, false, true),
            60_000,
            "tray, events wake it"
        );
        assert_eq!(poll_ms(false, false, true, true), 10_000, "window open");
        assert_eq!(poll_ms(true, false, true, true), 4_000, "a login waits");
        assert_eq!(
            poll_ms(false, true, false, false),
            4_000,
            "queue with auto-accept"
        );
    }

    #[test]
    fn links() {
        assert_eq!(
            opgg_multi_url("EUW", &[json!("A b#EUW"), json!("<x>#1")]).unwrap(),
            "https://op.gg/multisearch/euw?summoners=A%20b%23EUW%2Cx%231"
        );
        assert_eq!(
            opgg_multi_url("", &[json!("A#1")]).unwrap(),
            "https://op.gg/multisearch/euw?summoners=A%231"
        );
        assert!(opgg_multi_url("euw", &[]).is_none());
        // the client's names of LAN and OCE are not op.gg's
        assert!(opgg_multi_url("LA1", &[json!("A#1")])
            .unwrap()
            .contains("/multisearch/lan?"));
        assert!(opgg_multi_url("OC1", &[json!("A#1")])
            .unwrap()
            .contains("/multisearch/oce?"));
        assert_eq!(
            opgg_multi_url(
                "na1",
                &(0..9).map(|i| json!(format!("P{i}#1"))).collect::<Vec<_>>()
            )
            .unwrap()
            .matches("%2C")
            .count(),
            4,
            "5 at most"
        );
        assert!(allowed_url("https://www.op.gg/summoners/euw/A-1"));
        // what the client said in December 2026: split 3 of 3, ends on 6 January 2027
        let s = json!({ "act": true, "metadata": { "currentSplit": 3, "totalSplit": 3, "year": 0 },
                        "seasonEnd": 1799279940000i64, "seasonId": 23, "seasonStart": 1785322800000i64 });
        assert_eq!(
            split_of(&s),
            Some(json!({ "start": 1785322800000i64, "end": 1799279940000i64, "n": 3, "of": 3 }))
        );
        assert_eq!(split_of(&json!({ "seasonEnd": 0 })), None);
        assert_eq!(split_of(&json!({})), None);
        assert!(allowed_url("https://buymeacoffee.com/zlizz3r"));
        assert!(allowed_url(
            "https://www.leagueoflegends.com/de-de/news/tags/patch-notes/"
        ));
        assert!(!allowed_url("https://leagueoflegends.com.evil.com/"));
        assert!(!allowed_url("https://op.gg.evil.com/"));
        assert!(!allowed_url("http://op.gg/"));
        assert!(!allowed_url("file:///C:/Windows"));
    }
    #[test]
    fn low_prio_stays_until_over() {
        let mut a = Obj::new();
        assert!(set_low_prio(&mut a, Some(60), None, 1));
        assert_eq!(a["lowPrio"]["perGame"], 60);
        // between games (no search): kept
        assert!(!set_low_prio(&mut a, None, None, 2));
        assert!(a.contains_key("lowPrio"));
        assert!(set_low_prio(&mut a, None, Some(Some(2)), 3));
        assert_eq!(a["lowPrio"]["games"], 2);
        // the notices drop it: over
        assert!(set_low_prio(&mut a, None, Some(None), 4));
        assert!(!a.contains_key("lowPrio"));
        // a search without it: over
        set_low_prio(&mut a, Some(60), None, 5);
        assert!(set_low_prio(&mut a, Some(0), None, 6));
        assert!(!a.contains_key("lowPrio"));
    }

    #[test]
    fn goals_only_real_ranks() {
        assert_eq!(
            goal_of(&json!({ "tier": "DIAMOND" })),
            Some(json!({ "tier": "DIAMOND", "division": "IV" }))
        );
        assert_eq!(
            goal_of(&json!({ "tier": "GOLD", "division": "II" })),
            Some(json!({ "tier": "GOLD", "division": "II" }))
        );
        assert_eq!(
            goal_of(&json!({ "tier": "MASTER", "division": "I" })),
            Some(json!({ "tier": "MASTER" }))
        );
        assert_eq!(goal_of(&json!({ "tier": "CHALLENGER" })), None);
        assert_eq!(goal_of(&json!({ "tier": "GOLD", "division": "V" })), None);
        assert_eq!(goal_of(&Value::Null), None);
    }

    #[test]
    fn diagnostics_hide_personal_bits() {
        let l = r"1 login: signed in as another account than picked (Foo Bar#EUW / Baz#1234) C:\Users\Max\AppData x@y.de 00000001-1111-1111-1111-111111111111";
        assert_eq!(
            redact(l, r"C:\Users\Max"),
            r"1 login: signed in as another account than picked (Foo <riot-id> / <riot-id>) %USERPROFILE%\AppData <e-mail> <id>"
        );
        assert_eq!(redact("level#2 fine", ""), "level#2 fine");
        // characters whose lowercase is longer (İ) or not ASCII (ü): no wrong cut, no panic
        assert_eq!(
            redact(r"İİ c:\users\müller\x", r"C:\Users\Müller"),
            r"İİ %USERPROFILE%\x"
        );
        assert_eq!(
            redact(r"C:\USERS\İLKER\a C:\Users\İlker", r"C:\Users\İlker"),
            r"%USERPROFILE%\a %USERPROFILE%"
        );
    }

    #[test]
    fn seasons_entered_by_hand_are_cleaned() {
        let list = seasons_of(&json!([
            { "season": "2023", "queue": "solo", "tier": "GOLD", "division": "II", "wins": 54, "losses": 50 },
            { "season": "S2024-1<script>", "queue": "flex", "tier": "WOOD", "wins": 10 },
            { "season": "", "tier": "GOLD" },
            { "season": "2022", "tier": "nope" },
            { "season": "2021", "queue": "x", "tier": "MASTER", "division": "I", "wins": -3, "losses": 9999 }
        ]));
        assert_eq!(list.len(), 3);
        assert_eq!(list[0]["division"], "II");
        assert_eq!(
            list[1],
            json!({ "season": "S2024-1scrip", "queue": "flex", "tier": "", "division": "", "lp": null, "elo": null, "wins": 10, "losses": null })
        );
        assert_eq!(list[2]["queue"], "solo");
        // old seasons had a fifth division; LP as op.gg shows them
        let old = seasons_of(
            &json!([{ "season": "S7", "tier": "DIAMOND", "division": "V", "lp": 20 }, { "season": "S9", "lp": 9000 }, { "season": "S1", "elo": 998, "wins": 1, "losses": 1 }]),
        );
        assert_eq!(old.len(), 2);
        assert_eq!(old[1]["elo"], 998);
        assert_eq!(
            (old[0]["division"].as_str(), old[0]["lp"].as_i64()),
            (Some("V"), Some(20))
        );
        assert!(list[2]["wins"].is_null() && list[2]["losses"].is_null());
        assert_eq!(seasons_of(&json!("x")).len(), 0);
    }
}
