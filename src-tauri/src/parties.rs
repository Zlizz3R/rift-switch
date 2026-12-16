//! Who was in a party with whom, per game (`matches/parties.json`: game id → [[puuid, …], …]) – for
//! the match history. Riot's data doesn't tell it: Live's cards work it out while the game runs (the
//! own lobby, the others by their earlier games – ui/live-more.js) and hand it over; the own lobby is
//! kept from here too, when no window is open.
use super::*;
use std::sync::atomic::{AtomicI64, Ordering::SeqCst};
use std::sync::Mutex;

/// At most this many games are kept, the oldest go first (one a game played with the app – years of
/// games; the file is read whole and copied for the match history, review 2026-12-16).
const MAX_GAMES: usize = 3000;

/// The file's content once read.
static KEPT: Mutex<Option<Obj>> = Mutex::new(None);

fn file() -> std::path::PathBuf {
    data().join("matches").join("parties.json")
}

/// Every game's parties.
pub fn all() -> Value {
    let mut k = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    Value::Object(k.get_or_insert_with(read).clone())
}
fn read() -> Obj {
    match store::read_kept::<Obj>(&file()) {
        Ok(o) => o.unwrap_or_default(),
        Err(e) => {
            log_error("parties", &e);
            Obj::new()
        }
    }
}

/// Only sound groups: two to five different players each, four groups at most.
fn clean(groups: &Value) -> Vec<Vec<String>> {
    groups
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|g| {
            let mut ids: Vec<String> = vec![];
            for p in g.as_array()?.iter().filter_map(Value::as_str) {
                if !p.is_empty() && p.len() <= 100 && !ids.iter().any(|x| x == p) {
                    ids.push(p.to_string());
                }
            }
            (2..=5).contains(&ids.len()).then_some(ids)
        })
        .take(4)
        .collect()
}

/// What Live found for a game. Found again with less (earlier games not loaded yet), it doesn't
/// shrink: more players in parties win.
fn better(old: Option<&Value>, new: &[Vec<String>]) -> bool {
    let had: usize = old.map_or(0, |o| clean(o).iter().map(Vec::len).sum());
    new.iter().map(Vec::len).sum::<usize>() > had
}

pub fn keep(game: i64, groups: &Value) {
    let new = clean(groups);
    if game <= 0 || new.is_empty() {
        return;
    }
    let mut k = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let all = k.get_or_insert_with(read);
    let id = game.to_string();
    if !better(all.get(&id), &new) {
        return;
    }
    all.insert(id, json!(new));
    trim(all, MAX_GAMES);
    let f = file();
    if let Some(dir) = f.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = store::write_atomic(&f, Value::Object(all.clone()).to_string().as_bytes()) {
        log_error("parties", &e.to_string());
    }
}

/// The oldest games (the first kept) taken out down to `max`.
fn trim(all: &mut Obj, max: usize) {
    while all.len() > max {
        let Some(first) = all.keys().next().cloned() else {
            break;
        };
        all.shift_remove(&first);
    }
}

/// The own lobby of the game that is on, once a lobby (the watcher calls it while a game runs).
pub async fn keep_lobby() {
    // when the lobby that was kept was last seen: the same friends in the next game are another one
    static DONE: AtomicI64 = AtomicI64::new(0);
    let lobby = live::party();
    let seen = live::party_seen();
    if lobby.len() < 2 || DONE.load(SeqCst) == seen {
        return;
    }
    let Some(s) = riot::lcu("/lol-gameflow/v1/session", 3000, "GET").await else {
        return;
    };
    let Some(id) = s["gameData"]["gameId"].as_i64().filter(|x| *x > 0) else {
        return;
    };
    keep(id, &json!([lobby]));
    DONE.store(seen, SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_sound_parties_are_kept() {
        assert_eq!(
            clean(&json!([["a", "b", "b"], ["c"], "x", ["d", "", "e"]])),
            [["a", "b"], ["d", "e"]]
        );
        assert!(clean(&json!(null)).is_empty());
        let two = vec![vec!["a".to_string(), "b".to_string()]];
        assert!(better(None, &two));
        assert!(!better(Some(&json!([["a", "b"]])), &two));
        assert!(!better(Some(&json!([["a", "b"], ["c", "d"]])), &two));
        assert!(better(Some(&json!([])), &two));
    }

    #[test]
    fn the_oldest_parties_go_first() {
        let mut all = Obj::new();
        for id in ["9", "3", "7"] {
            all.insert(id.into(), json!([["a", "b"]]));
        }
        // found again with more: stays where it was
        all.insert("9".into(), json!([["a", "b", "c"]]));
        trim(&mut all, 2);
        assert_eq!(all.keys().collect::<Vec<_>>(), ["3", "7"]);
    }
}
