//! Counters for the session details: frames and bytes per second over a
//! sliding window, and percentiles of the latency.
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

/// Events in the last [`Rate::window`], with a size each (bytes, or 1 for a
/// frame).
pub struct Rate {
    window: Duration,
    events: VecDeque<(Instant, u64)>,
    total: u64,
}

impl Rate {
    pub fn new(window: Duration) -> Self {
        Self {
            window,
            events: VecDeque::new(),
            total: 0,
        }
    }

    pub fn add(&mut self, now: Instant, amount: u64) {
        self.forget(now);
        self.events.push_back((now, amount));
        self.total += amount;
    }

    fn forget(&mut self, now: Instant) {
        while let Some(&(at, amount)) = self.events.front() {
            if now.duration_since(at) < self.window {
                break;
            }
            self.events.pop_front();
            self.total -= amount;
        }
    }

    /// The amount per second over the window ending at `now`.
    pub fn per_second(&mut self, now: Instant) -> f64 {
        self.forget(now);
        self.total as f64 / self.window.as_secs_f64()
    }

    /// The longest gap between two events in the window, or since the last
    /// one.
    pub fn longest_gap(&mut self, now: Instant) -> Option<Duration> {
        self.forget(now);
        let mut previous = self.events.front()?.0;
        let mut longest = Duration::ZERO;
        for &(at, _) in self.events.iter().skip(1) {
            longest = longest.max(at.duration_since(previous));
            previous = at;
        }
        Some(longest.max(now.duration_since(previous)))
    }
}

/// The last [`Percentiles::capacity`] samples.
pub struct Percentiles {
    capacity: usize,
    samples: VecDeque<u64>,
}

impl Percentiles {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            samples: VecDeque::new(),
        }
    }

    pub fn add(&mut self, value: u64) {
        if self.samples.len() == self.capacity {
            self.samples.pop_front();
        }
        self.samples.push_back(value);
    }

    pub fn len(&self) -> usize {
        self.samples.len()
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    /// The sample at `fraction` (0 to 1) of the sorted samples, nearest rank.
    pub fn at(&self, fraction: f64) -> Option<u64> {
        if self.samples.is_empty() {
            return None;
        }
        let mut sorted: Vec<u64> = self.samples.iter().copied().collect();
        sorted.sort_unstable();
        let rank = (fraction.clamp(0.0, 1.0) * sorted.len() as f64).ceil() as usize;
        Some(sorted[rank.saturating_sub(1).min(sorted.len() - 1)])
    }

    pub fn clear(&mut self) {
        self.samples.clear();
    }
}

/// What a session shows about itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionStats {
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    pub bitrate_bps: u64,
    /// The bandwidth estimate of the network.
    pub estimate_bps: u64,
    pub rtt_ms: Option<f32>,
    /// From the engine's timestamp to the picture on the client's screen.
    pub latency_p50_ms: Option<f32>,
    pub latency_p95_ms: Option<f32>,
    pub encoder: String,
    /// Where the pictures come from: "window" (the panel's window) or
    /// "engine" (the engine's frame stream).
    pub source: String,
    pub keyframes: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rate_counts_only_the_window() {
        let t0 = Instant::now();
        let mut fps = Rate::new(Duration::from_secs(1));
        for i in 0..60 {
            fps.add(t0 + Duration::from_millis(i * 16), 1);
        }
        assert_eq!(fps.per_second(t0 + Duration::from_millis(950)), 60.0);
        // 600 ms later, the frames of the first 600 ms are out.
        let rate = fps.per_second(t0 + Duration::from_millis(1550));
        assert!((20.0..=26.0).contains(&rate), "{rate}");
        assert_eq!(fps.per_second(t0 + Duration::from_secs(10)), 0.0);
    }

    #[test]
    fn the_longest_gap_includes_the_time_since_the_last_event() {
        let t0 = Instant::now();
        let mut frames = Rate::new(Duration::from_secs(10));
        assert_eq!(frames.longest_gap(t0), None);
        frames.add(t0, 1);
        frames.add(t0 + Duration::from_millis(100), 1);
        frames.add(t0 + Duration::from_millis(700), 1);
        assert_eq!(
            frames.longest_gap(t0 + Duration::from_millis(800)),
            Some(Duration::from_millis(600))
        );
        assert_eq!(
            frames.longest_gap(t0 + Duration::from_millis(1700)),
            Some(Duration::from_millis(1000))
        );
    }

    #[test]
    fn percentiles_by_nearest_rank() {
        let mut latency = Percentiles::new(100);
        assert_eq!(latency.at(0.5), None);
        for v in 1..=100 {
            latency.add(v);
        }
        assert_eq!(latency.at(0.5), Some(50));
        assert_eq!(latency.at(0.95), Some(95));
        assert_eq!(latency.at(1.0), Some(100));
        assert_eq!(latency.at(0.0), Some(1));
        // Older samples leave.
        for _ in 0..100 {
            latency.add(7);
        }
        assert_eq!(latency.at(0.95), Some(7));
        assert_eq!(latency.len(), 100);
    }
}
