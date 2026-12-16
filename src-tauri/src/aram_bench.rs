//! ARAM's bench and League's own waits on it, kept as League's client keeps them (its champion
//! select, rcp-fe-lol-champ-select, read 2026-12-11):
//! - after the player's own swap no bench champion can be taken for `CHAMPION_BENCH_SWAP_COOLDOWN_MS`
//!   (3 s; the shade turning over the whole bench);
//! - a bench place that shows another champion than before keeps it for
//!   `CHAMPION_BENCH_ALLY_SWAP_COOLDOWN_MS` (3 s) – unless it is the champion the player has just
//!   rerolled away (they may take it back at once; patch 14.13's "reroll-to-bench cooldown").
//!
//! Both are the client's alone: the server took a swap from Rift Switch at once (user 2026-12-11:
//! "with Rift Switch I can switch instantly – is that allowed?"). Rift Switch keeps to them: a click
//! takes the champion at once or, during a wait, not at all. It never swaps by itself once the wait is
//! over – one click, one swap (user 2026-12-14; a timed click would be the app playing for them).
use super::*;

/// Both waits: 3 seconds
pub const WAIT_MS: i64 = 3000;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Bench {
    /// the champion select (its game id): a new one starts afresh
    game: i64,
    /// the bench as last seen, place by place, and since when each place shows its champion (ms)
    places: Vec<i64>,
    since: Vec<i64>,
    /// the own champion as last seen
    mine: i64,
    /// the champion the player rerolled away, and when
    rerolled: (i64, i64),
    /// the player's last swap (in League or here)
    swap_at: i64,
}

static STATE: std::sync::Mutex<Option<Bench>> = std::sync::Mutex::new(None);

impl Bench {
    /// The session as seen at `now`: the game, the own champion and the bench.
    fn seen(&mut self, now: i64, game: i64, mine: i64, bench: &[i64]) {
        if game != self.game {
            *self = Bench {
                game,
                ..Bench::default()
            };
        }
        // the own champion changed: taken from the bench – a swap (League waits after it); else
        // rerolled (or traded): the one given away may come back at once
        if mine != self.mine && mine > 0 && self.mine > 0 {
            if self.places.contains(&mine) {
                self.swap_at = self.swap_at.max(now);
            } else {
                self.rerolled = (self.mine, now);
            }
        }
        let since = bench
            .iter()
            .enumerate()
            .map(|(i, &id)| {
                if self.places.get(i) == Some(&id) {
                    return self.since[i];
                }
                // another champion in this place: it waits – the own rerolled one not
                let own = id == self.rerolled.0 && now - self.rerolled.1 <= WAIT_MS;
                if own {
                    0
                } else {
                    now
                }
            })
            .collect();
        self.places = bench.to_vec();
        self.since = since;
        self.mine = mine;
    }

    /// How long a champion on the bench still waits at `now` (ms, 0: it can be taken); None: it
    /// isn't on the bench.
    fn wait(&self, now: i64, id: i64) -> Option<i64> {
        let i = self.places.iter().position(|&x| x == id)?;
        let until = (self.swap_at + WAIT_MS).max(self.since[i] + WAIT_MS);
        Some((until - now).max(0))
    }
}

/// The bench's champions of a champion select session, place by place.
pub(crate) fn bench_of(s: &Value) -> Vec<i64> {
    s["benchChampions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|b| b["championId"].as_i64())
        .filter(|id| *id > 0)
        .collect()
}

/// How long each of these bench champions still waits now (ms, 0: it can be taken) – Live shades
/// them as League does.
pub(crate) fn waits(bench: &[i64]) -> Vec<i64> {
    let now = now_ms();
    with_state(|b| {
        bench
            .iter()
            .map(|&id| b.wait(now, id).unwrap_or(0))
            .collect()
    })
}

fn with_state<T>(f: impl FnOnce(&mut Bench) -> T) -> T {
    let mut g = STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    f(g.get_or_insert_with(Bench::default))
}

/// A champion select session seen (League's event or a read): the bench's waits follow it.
pub(crate) fn seen(s: &Value) {
    let game = s["gameId"].as_i64().unwrap_or(0);
    let (mine, bench) = (crate::tray::cs_champion(s), bench_of(s));
    with_state(|b| b.seen(now_ms(), game, mine, &bench));
}

/// The player's own swap went out (it worked or not): League waits after it.
pub(crate) fn swapped() {
    with_state(|b| b.swap_at = b.swap_at.max(now_ms()));
}

/// Takes a champion from the bench as a click in League would: the bench read afresh, then swapped –
/// or not, while League itself would still keep it ({ ok: false, wait: ms }). Nothing is done later.
pub(crate) async fn swap(id: i64) -> Value {
    let no = json!({ "ok": false });
    let Some(s) = riot::lcu("/lol-champ-select/v1/session", 3000, "GET").await else {
        return no;
    };
    seen(&s);
    match with_state(|b| b.wait(now_ms(), id)) {
        None => no,
        Some(0) => {
            let ok = riot::lcu_json(
                &format!("/lol-champ-select/v1/session/bench/swap/{id}"),
                "POST",
                &json!({}),
            )
            .await
            .is_some();
            swapped();
            json!({ "ok": ok })
        }
        Some(ms) => json!({ "ok": false, "wait": ms }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_champion_new_on_the_bench_waits_3_seconds() {
        let mut b = Bench::default();
        b.seen(1000, 7, 10, &[20, 30]);
        // first seen: both wait, as in League (a place showing a champion it didn't before)
        assert_eq!(b.wait(1000, 20), Some(3000));
        assert_eq!(b.wait(4000, 30), Some(0));
        // a teammate rerolls: their champion comes onto the bench, waits 3 s from then
        b.seen(10_000, 7, 10, &[20, 30, 40]);
        assert_eq!(b.wait(10_000, 20), Some(0));
        assert_eq!(b.wait(11_000, 40), Some(2000));
        assert_eq!(b.wait(13_000, 40), Some(0));
        assert_eq!(b.wait(13_000, 99), None);
        // 20 taken by a teammate: the places after it show other champions – they wait again
        b.seen(20_000, 7, 10, &[30, 40]);
        assert_eq!(b.wait(20_500, 30), Some(2500));
    }

    #[test]
    fn after_the_own_swap_the_whole_bench_waits() {
        let mut b = Bench::default();
        b.seen(0, 7, 10, &[20, 30]);
        // the player takes 20 (here or in League): 10 onto the bench, everything waits 3 s
        b.seen(5000, 7, 20, &[10, 30]);
        assert_eq!(b.wait(6000, 30), Some(2000));
        assert_eq!(b.wait(6000, 10), Some(2000));
        assert_eq!(b.wait(8000, 30), Some(0));
        // a swap sent from here counts from its answer
        b.swap_at = 9000;
        assert_eq!(b.wait(9500, 30), Some(2500));
    }

    #[test]
    fn the_own_rerolled_champion_comes_back_at_once() {
        let mut b = Bench::default();
        b.seen(0, 7, 10, &[20]);
        // rerolled: 10 onto the bench, the new champion 55 from nowhere – 10 may come back now
        b.seen(5000, 7, 55, &[20, 10]);
        assert_eq!(b.wait(5000, 10), Some(0));
        // a teammate's rerolled champion still waits
        b.seen(9000, 7, 55, &[20, 10, 66]);
        assert_eq!(b.wait(9000, 66), Some(3000));
        // a new champion select starts afresh
        b.seen(20_000, 8, 0, &[1]);
        assert_eq!(b.wait(20_000, 1), Some(3000));
        assert_eq!(b.mine, 0);
    }

    #[test]
    fn the_bench_of_a_session() {
        let s = json!({ "benchChampions": [{ "championId": 5 }, { "championId": 0 }, { "championId": 9 }] });
        assert_eq!(bench_of(&s), vec![5, 9]);
    }
}
