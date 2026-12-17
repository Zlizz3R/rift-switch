//! The encoder's bit rate follows the viewer's connection.
//!
//! str0m's own bandwidth estimate paces every packet to it, and it stuck at ~2 Mbit/s even with host and viewer on
//! one PC (2026-12-17: 4 frames a second, half a second of buffer). So the packets go out as they come, and this rule
//! sets the encoder's rate from what the viewer's receiver reports say each second:
//!
//! - **Too much:** more than 4 % lost, or the round trip 120 ms above the best seen (a queue building in a router):
//!   down to 70 %, at most every 1.5 s.
//! - **Room:** under 1 % lost and the round trip near the best: 8 % + 0.2 Mbit/s up, 4 s after the last cut.
//!
//! Everyone gets the same picture, so the weakest viewer decides ([`combined`]).

use std::time::{Duration, Instant};

/// Below this the picture is mush; a connection that can't carry it gets "no direct way" instead of a slideshow.
pub const MIN_BPS: u32 = 2_000_000;
const LOSS_BAD: f32 = 0.04;
const LOSS_OK: f32 = 0.01;
const RTT_BAD: Duration = Duration::from_millis(120);
const RTT_OK: Duration = Duration::from_millis(40);
const CUT_EVERY: Duration = Duration::from_millis(1500);
const UP_AFTER: Duration = Duration::from_secs(4);

#[derive(Clone, Debug)]
pub struct Rate {
    pub bps: u32,
    max: u32,
    best_rtt: Option<Duration>,
    cut_at: Option<Instant>,
}

impl Rate {
    /// Starts at 60 % of the most, so a slow line isn't flooded in the first seconds.
    pub fn new(max_bps: u32) -> Rate {
        let max = max_bps.max(MIN_BPS);
        Rate {
            bps: (max as u64 * 6 / 10).max(MIN_BPS as u64) as u32,
            max,
            best_rtt: None,
            cut_at: None,
        }
    }

    /// One receiver report's worth: the share lost since the last one, the round trip.
    pub fn feed(&mut self, now: Instant, loss: Option<f32>, rtt: Option<Duration>) {
        if let Some(r) = rtt {
            self.best_rtt = Some(self.best_rtt.map_or(r, |b| b.min(r)));
        }
        let over = |d: Duration| match (rtt, self.best_rtt) {
            (Some(r), Some(b)) => r > b + d,
            _ => false,
        };
        let bad = loss.is_some_and(|l| l > LOSS_BAD) || over(RTT_BAD);
        let ok = loss.is_none_or(|l| l < LOSS_OK) && !over(RTT_OK);
        if bad {
            if self.cut_at.is_none_or(|t| now - t >= CUT_EVERY) {
                self.bps = ((self.bps as u64 * 7 / 10) as u32).max(MIN_BPS);
                self.cut_at = Some(now);
            }
        } else if ok && self.cut_at.is_none_or(|t| now - t >= UP_AFTER) {
            self.bps = (self.bps as u64 * 108 / 100 + 200_000).min(self.max as u64) as u32;
        }
    }
}

/// The rate for everyone: the weakest viewer's; `max` with nobody watching.
pub fn combined<'a>(rates: impl Iterator<Item = &'a Rate>, max: u32) -> u32 {
    rates.map(|r| r.bps).min().unwrap_or(max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_line() {
        let t0 = Instant::now();
        let s = |n: u64| t0 + Duration::from_secs(n);
        let ms = Duration::from_millis;
        let mut r = Rate::new(20_000_000);
        assert_eq!(r.bps, 12_000_000);
        // a clean line: up, step by step, never over the most
        for n in 0..30 {
            r.feed(s(n), Some(0.0), Some(ms(30)));
        }
        assert_eq!(r.bps, 20_000_000);
        // loss: down to 70 %, but once per 1.5 s however many reports say so
        r.feed(s(30), Some(0.1), Some(ms(30)));
        assert_eq!(r.bps, 14_000_000);
        r.feed(s(30) + ms(500), Some(0.1), Some(ms(30)));
        assert_eq!(r.bps, 14_000_000);
        r.feed(s(32), Some(0.1), Some(ms(30)));
        assert_eq!(r.bps, 9_800_000);
        // clean again: no rise for 4 s after the cut
        r.feed(s(33), Some(0.0), Some(ms(30)));
        assert_eq!(r.bps, 9_800_000);
        r.feed(s(36), Some(0.0), Some(ms(30)));
        assert_eq!(r.bps, 9_800_000 * 108 / 100 + 200_000);
        // a queue building (round trip far over the best) counts as too much without any loss
        let before = r.bps;
        r.feed(s(40), Some(0.0), Some(ms(200)));
        assert_eq!(r.bps, before * 7 / 10);
        // never under the least
        for n in 0..40 {
            r.feed(s(50 + 2 * n), Some(0.5), None);
        }
        assert_eq!(r.bps, MIN_BPS);
    }

    #[test]
    fn weakest_decides() {
        let mut a = Rate::new(20_000_000);
        let b = Rate::new(20_000_000);
        a.feed(Instant::now(), Some(0.2), None);
        assert_eq!(combined([&a, &b].into_iter(), 20_000_000), 8_400_000);
        assert_eq!(combined(std::iter::empty(), 20_000_000), 20_000_000);
    }
}
