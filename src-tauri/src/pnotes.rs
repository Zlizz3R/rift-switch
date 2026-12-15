//! Your own notes on other players ("toxic", "great jungler", anything): written on the player page
//! or a Live card, shown wherever you meet that player again (Live, the lobby, champion select).
//! Only on this PC, never sent anywhere: `player-notes.json` in the data folder, by puuid – a
//! player who changes their Riot ID keeps the note.

use super::*;

const MAX_TEXT: usize = 500;

/// A note as it is kept: { t: text, tone: "good" | "bad" | "", at, n: "Name#TAG" when written }.
/// None = no note left (empty text and no tone): the note goes.
pub(crate) fn clean_note(v: &Value, now: i64) -> Option<Value> {
    let text: String = v
        .get("t")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .take(MAX_TEXT)
        .collect();
    let tone = match v.get("tone").and_then(Value::as_str) {
        Some("good") => "good",
        Some("bad") => "bad",
        _ => "",
    };
    if text.is_empty() && tone.is_empty() {
        return None;
    }
    let name: String = v
        .get("n")
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .take(40)
        .collect();
    Some(json!({ "t": text, "tone": tone, "at": now, "n": name }))
}

/// A puuid as the client sends them – nothing else becomes a key.
pub(crate) fn is_player_id(id: &str) -> bool {
    (8..=100).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

static NOTES: Mutex<Option<serde_json::Map<String, Value>>> = Mutex::new(None);

fn file() -> PathBuf {
    data().join("player-notes.json")
}
fn with_notes<R>(f: impl FnOnce(&mut serde_json::Map<String, Value>) -> R) -> R {
    let mut g = NOTES.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(|| {
        store::read_kept::<serde_json::Map<String, Value>>(&file())
            .unwrap_or_else(|e| {
                log_error("player-notes", &e);
                None
            })
            .unwrap_or_default()
    });
    f(m)
}

/// Every note at once (a few KB): the window keeps them and shows them wherever a player appears.
pub(crate) fn all() -> Value {
    with_notes(|m| Value::Object(m.clone()))
}

/// Writes, changes or (empty) removes the note on a player; the notes as they are now.
pub(crate) fn set(id: &str, note: &Value) -> Value {
    if !is_player_id(id) {
        return all();
    }
    let text = with_notes(|m| {
        match clean_note(note, now_ms()) {
            Some(n) => m.insert(id.to_string(), n),
            None => m.remove(id),
        };
        serde_json::to_vec(m).unwrap_or_default()
    });
    if let Err(e) = store::write_atomic(&file(), &text) {
        log_error("player-notes", &e.to_string());
    }
    all()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_are_cleaned() {
        let n = clean_note(
            &json!({ "t": "  flames in chat\u{0007}\nbut good jungler ", "tone": "bad", "n": "Some One#EUW" }),
            5,
        )
        .unwrap();
        assert_eq!(
            n,
            json!({ "t": "flames in chat\nbut good jungler", "tone": "bad", "at": 5, "n": "Some One#EUW" })
        );
        assert_eq!(
            clean_note(&json!({ "t": "  ", "tone": "x" }), 5),
            None,
            "nothing left: the note goes"
        );
        assert_eq!(
            clean_note(&json!({ "t": "", "tone": "good" }), 5).unwrap()["tone"],
            "good",
            "a mark alone is a note"
        );
        assert_eq!(
            clean_note(&json!({ "t": "x".repeat(900) }), 5).unwrap()["t"]
                .as_str()
                .unwrap()
                .len(),
            MAX_TEXT
        );
        assert!(is_player_id("0b7d3f0e-1c2a-4b7e-9d3a-111111111111"));
        assert!(!is_player_id("../../x"));
        assert!(!is_player_id(""));
    }
}
