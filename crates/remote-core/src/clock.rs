//! The offset between the client's clock and the host's, from ping and pong
//! pairs: the pair with the shortest round trip is the one whose halves are
//! most likely equal, so its estimate wins.
use std::collections::VecDeque;

/// Pairs kept; older ones fall out so that a drifting clock is followed.
pub const WINDOW: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Sample {
    rtt_us: u64,
    /// Host clock minus local clock, microseconds.
    offset_us: i64,
}

#[derive(Default)]
pub struct ClockOffset {
    samples: VecDeque<Sample>,
}

impl ClockOffset {
    /// A pong arrived: the ping left at `sent_us` and came back at
    /// `received_us` (local clock); the other side answered at
    /// `answered_us` (its clock). A pong that came back before it left is
    /// ignored.
    pub fn add(&mut self, sent_us: u64, answered_us: u64, received_us: u64) {
        let Some(rtt_us) = received_us.checked_sub(sent_us) else {
            return;
        };
        let midpoint = sent_us as i128 + rtt_us as i128 / 2;
        let offset_us = (answered_us as i128 - midpoint) as i64;
        if self.samples.len() == WINDOW {
            self.samples.pop_front();
        }
        self.samples.push_back(Sample { rtt_us, offset_us });
    }

    fn best(&self) -> Option<Sample> {
        self.samples.iter().copied().min_by_key(|s| s.rtt_us)
    }

    /// Host clock minus local clock.
    pub fn offset_us(&self) -> Option<i64> {
        self.best().map(|s| s.offset_us)
    }

    /// The shortest round trip of the window.
    pub fn min_rtt_us(&self) -> Option<u64> {
        self.best().map(|s| s.rtt_us)
    }

    /// The round trip of the newest pair.
    pub fn last_rtt_us(&self) -> Option<u64> {
        self.samples.back().map(|s| s.rtt_us)
    }

    /// A local time in the other side's clock.
    pub fn to_remote(&self, local_us: u64) -> Option<u64> {
        let offset = self.offset_us()?;
        u64::try_from(local_us as i128 + offset as i128).ok()
    }
}

/// Microseconds since the Unix epoch.
pub fn unix_us() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_micros() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symmetric_trips_give_the_exact_offset() {
        let mut clock = ClockOffset::default();
        // The host is 5 s ahead; 1 ms each way.
        clock.add(1_000_000, 6_001_000, 1_002_000);
        assert_eq!(clock.offset_us(), Some(5_000_000));
        assert_eq!(clock.to_remote(2_000_000), Some(7_000_000));
        assert_eq!(clock.min_rtt_us(), Some(2_000));
    }

    #[test]
    fn the_fastest_trip_wins_over_a_slow_lopsided_one() {
        let mut clock = ClockOffset::default();
        // A pong delayed 40 ms on its way back skews its own estimate...
        clock.add(0, 5_001_000, 42_000);
        // ...but a quick pair is believed instead.
        clock.add(100_000, 5_101_000, 102_000);
        clock.add(200_000, 5_230_000, 260_000);
        assert_eq!(clock.offset_us(), Some(5_000_000));
        assert_eq!(clock.last_rtt_us(), Some(60_000));
    }

    #[test]
    fn a_host_behind_gives_a_negative_offset() {
        let mut clock = ClockOffset::default();
        clock.add(10_000_000, 3_000_500, 10_001_000);
        assert_eq!(clock.offset_us(), Some(-7_000_000));
        assert_eq!(clock.to_remote(1_000), None);
    }

    #[test]
    fn old_pairs_leave_the_window() {
        let mut clock = ClockOffset::default();
        clock.add(0, 1_000, 0);
        for i in 0..WINDOW as u64 {
            let t = 1_000_000 * (i + 1);
            clock.add(t, t + 2_000 + 500, t + 1_000);
        }
        assert_eq!(clock.offset_us(), Some(2_000));
    }

    #[test]
    fn a_pong_from_the_future_is_ignored() {
        let mut clock = ClockOffset::default();
        clock.add(10, 0, 5);
        assert_eq!(clock.offset_us(), None);
    }
}
