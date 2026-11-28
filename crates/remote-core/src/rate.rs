//! How much video to send: a ladder of picture sizes and frame rates chosen
//! from the network's bandwidth estimate, and when to send a keyframe.
use std::time::{Duration, Instant};

/// One step of the ladder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rung {
    /// Picture height; the width follows the screen's shape.
    pub height: u32,
    pub fps: u32,
    pub min_bps: u32,
    pub max_bps: u32,
}

pub const LADDER: [Rung; 3] = [
    Rung {
        height: 1080,
        fps: 60,
        min_bps: 8_000_000,
        max_bps: 15_000_000,
    },
    Rung {
        height: 720,
        fps: 60,
        min_bps: 4_000_000,
        max_bps: 6_000_000,
    },
    Rung {
        height: 720,
        fps: 30,
        min_bps: 1_500_000,
        max_bps: 4_000_000,
    },
];

/// The share of the estimate the video may use; the rest is for audio,
/// retransmissions and the data channel.
pub const VIDEO_SHARE: f32 = 0.85;
/// A better rung is taken only after the estimate allowed it this long.
pub const UP_AFTER: Duration = Duration::from_secs(3);
/// And only with this much room above its minimum.
pub const UP_MARGIN: f32 = 1.15;
/// The bitrate grows by at most this factor per second within a rung.
pub const GROWTH_PER_SECOND: f32 = 1.25;

/// The most the host allows and the client wants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub max_height: u32,
    pub max_fps: u32,
    pub max_bps: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_height: 1080,
            max_fps: 60,
            max_bps: 15_000_000,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub height: u32,
    pub fps: u32,
    pub bitrate_bps: u32,
}

pub struct RateControl {
    limits: Limits,
    rung: usize,
    bitrate: u32,
    /// Since when the estimate has allowed the rung above.
    better_since: Option<Instant>,
    last_growth: Instant,
    /// An estimate has arrived; the first one sets the bitrate directly.
    estimated: bool,
}

impl RateControl {
    /// Starts on the best rung the limits allow, at its minimum bitrate,
    /// until the first estimate says more.
    pub fn new(limits: Limits, now: Instant) -> Self {
        let mut control = Self {
            limits,
            rung: 0,
            bitrate: 0,
            better_since: None,
            last_growth: now,
            estimated: false,
        };
        let best = control.allowed().next();
        control.rung = best.unwrap_or(LADDER.len() - 1);
        control.bitrate = control.clamp(LADDER[control.rung].min_bps);
        control
    }

    /// The rungs the limits allow, best first.
    fn allowed(&self) -> impl Iterator<Item = usize> + '_ {
        (0..LADDER.len()).filter(|&i| {
            LADDER[i].height <= self.limits.max_height.max(LADDER[LADDER.len() - 1].height)
                && LADDER[i].fps <= self.limits.max_fps.max(LADDER[LADDER.len() - 1].fps)
        })
    }

    fn rung_fps(&self, rung: usize) -> u32 {
        LADDER[rung].fps.min(self.limits.max_fps.max(1))
    }

    fn rung_height(&self, rung: usize) -> u32 {
        LADDER[rung].height.min(self.limits.max_height.max(1))
    }

    fn clamp(&self, bps: u32) -> u32 {
        let rung = LADDER[self.rung];
        let max = rung.max_bps.min(self.limits.max_bps).max(1);
        bps.clamp(rung.min_bps.min(max), max)
    }

    pub fn target(&self) -> Target {
        Target {
            height: self.rung_height(self.rung),
            fps: self.rung_fps(self.rung),
            bitrate_bps: self.bitrate,
        }
    }

    pub fn set_limits(&mut self, limits: Limits, now: Instant) {
        self.limits = limits;
        if !self.allowed().any(|i| i == self.rung) {
            let best = self.allowed().next();
            self.rung = best.unwrap_or(LADDER.len() - 1);
            self.better_since = None;
            self.last_growth = now;
        }
        self.bitrate = self.clamp(self.bitrate);
    }

    /// A new bandwidth estimate, in bits per second.
    pub fn estimate(&mut self, estimate_bps: u64, now: Instant) -> Target {
        let usable = (estimate_bps as f32 * VIDEO_SHARE).min(u32::MAX as f32) as u32;
        let allowed: Vec<usize> = self.allowed().collect();
        let lowest = *allowed.last().unwrap_or(&(LADDER.len() - 1));
        // The best rung the estimate pays for now.
        let fits = allowed
            .iter()
            .copied()
            .find(|&i| LADDER[i].min_bps <= usable)
            .unwrap_or(lowest);
        if fits > self.rung {
            self.estimated = true;
            // Worse: at once.
            self.rung = fits;
            self.better_since = None;
            self.bitrate = self.clamp(usable);
            self.last_growth = now;
            return self.target();
        }
        // Better: after the estimate held long enough with room to spare.
        let better = allowed
            .iter()
            .copied()
            .rev()
            .find(|&i| i < self.rung && LADDER[i].min_bps as f32 * UP_MARGIN <= usable as f32);
        match better {
            Some(next) => {
                let since = *self.better_since.get_or_insert(now);
                if now.duration_since(since) >= UP_AFTER {
                    self.rung = next;
                    self.better_since = None;
                    self.bitrate = self.clamp(LADDER[next].min_bps);
                    self.last_growth = now;
                    return self.target();
                }
            }
            None => self.better_since = None,
        }
        // Within the rung: down at once, up a little at a time.
        let wanted = self.clamp(usable);
        if !std::mem::replace(&mut self.estimated, true) || wanted <= self.bitrate {
            self.bitrate = wanted;
            self.last_growth = now;
        } else {
            let elapsed = now.duration_since(self.last_growth).as_secs_f32().min(1.0);
            let ceiling = self.bitrate as f32 * (1.0 + (GROWTH_PER_SECOND - 1.0) * elapsed);
            let grown = (wanted as f32).min(ceiling) as u32;
            if grown > self.bitrate {
                self.bitrate = self.clamp(grown);
                self.last_growth = now;
            }
        }
        self.target()
    }
}

/// When the encoder has to make a keyframe: when the client asks (no more
/// often than [`KeyframePolicy::min_gap`]) and every
/// [`KeyframePolicy::period`] in any case.
pub struct KeyframePolicy {
    pub min_gap: Duration,
    pub period: Duration,
    last: Option<Instant>,
    asked: bool,
}

impl Default for KeyframePolicy {
    fn default() -> Self {
        Self::new(Duration::from_millis(400), Duration::from_secs(10))
    }
}

impl KeyframePolicy {
    pub fn new(min_gap: Duration, period: Duration) -> Self {
        Self {
            min_gap,
            period,
            last: None,
            asked: false,
        }
    }

    /// The client lost a picture.
    pub fn request(&mut self) {
        self.asked = true;
    }

    /// Whether the next frame, encoded at `now`, has to be a keyframe.
    pub fn due(&self, now: Instant) -> bool {
        let Some(last) = self.last else {
            return true;
        };
        let since = now.duration_since(last);
        since >= self.period || (self.asked && since >= self.min_gap)
    }

    /// A keyframe went out at `now`, asked for or not.
    pub fn sent(&mut self, now: Instant) {
        self.last = Some(now);
        self.asked = false;
    }

    /// Whether a request waits for the gap to pass.
    pub fn pending(&self) -> bool {
        self.asked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MBPS: u64 = 1_000_000;

    #[test]
    fn starts_at_the_best_allowed_rung() {
        let now = Instant::now();
        let control = RateControl::new(Limits::default(), now);
        assert_eq!(
            control.target(),
            Target {
                height: 1080,
                fps: 60,
                bitrate_bps: 8_000_000
            }
        );
        let small = RateControl::new(
            Limits {
                max_height: 720,
                max_fps: 60,
                max_bps: 5_000_000,
            },
            now,
        );
        assert_eq!(
            small.target(),
            Target {
                height: 720,
                fps: 60,
                bitrate_bps: 4_000_000
            }
        );
    }

    #[test]
    fn a_poor_estimate_steps_down_at_once() {
        let t0 = Instant::now();
        let mut control = RateControl::new(Limits::default(), t0);
        let target = control.estimate(5 * MBPS, t0 + Duration::from_millis(100));
        assert_eq!((target.height, target.fps), (720, 60));
        assert_eq!(target.bitrate_bps, 4_250_000);
        let target = control.estimate(2 * MBPS, t0 + Duration::from_millis(200));
        assert_eq!((target.height, target.fps), (720, 30));
        // Below the lowest rung the minimum stays.
        let target = control.estimate(MBPS / 2, t0 + Duration::from_millis(300));
        assert_eq!(target.bitrate_bps, 1_500_000);
    }

    #[test]
    fn a_good_estimate_steps_up_only_after_it_held() {
        let t0 = Instant::now();
        let mut control = RateControl::new(Limits::default(), t0);
        control.estimate(2 * MBPS, t0);
        assert_eq!(control.target().fps, 30);
        let mut t = t0;
        for _ in 0..29 {
            t += Duration::from_millis(100);
            control.estimate(20 * MBPS, t);
        }
        assert_eq!(control.target().fps, 30, "too early");
        t += Duration::from_millis(250);
        control.estimate(20 * MBPS, t);
        assert_eq!((control.target().height, control.target().fps), (720, 60));
        // One rung at a time, each after its own wait.
        for _ in 0..31 {
            t += Duration::from_millis(100);
            control.estimate(20 * MBPS, t);
        }
        assert_eq!(control.target().height, 1080);
        // A dip in between restarts the wait.
        let mut control = RateControl::new(Limits::default(), t0);
        control.estimate(2 * MBPS, t0);
        control.estimate(20 * MBPS, t0 + Duration::from_secs(1));
        control.estimate(4 * MBPS, t0 + Duration::from_secs(2));
        control.estimate(20 * MBPS, t0 + Duration::from_secs(3));
        control.estimate(20 * MBPS, t0 + Duration::from_millis(5500));
        assert_eq!(control.target().fps, 30);
    }

    #[test]
    fn the_bitrate_grows_gradually_and_falls_at_once() {
        let t0 = Instant::now();
        let mut control = RateControl::new(Limits::default(), t0);
        control.estimate(10 * MBPS, t0);
        assert_eq!(control.target().bitrate_bps, 8_500_000);
        control.estimate(30 * MBPS, t0 + Duration::from_secs(1));
        assert_eq!(control.target().bitrate_bps, 10_625_000);
        control.estimate(30 * MBPS, t0 + Duration::from_secs(5));
        assert_eq!(control.target().bitrate_bps, 13_281_250);
        control.estimate(30 * MBPS, t0 + Duration::from_secs(6));
        assert_eq!(control.target().bitrate_bps, 15_000_000);
        control.estimate(11 * MBPS, t0 + Duration::from_millis(6100));
        assert_eq!(control.target().bitrate_bps, 9_350_000);
    }

    #[test]
    fn limits_cap_the_ladder() {
        let t0 = Instant::now();
        let limits = Limits {
            max_height: 1080,
            max_fps: 30,
            max_bps: 3_000_000,
        };
        let mut control = RateControl::new(limits, t0);
        assert_eq!(control.target().fps, 30);
        control.estimate(100 * MBPS, t0 + Duration::from_secs(10));
        assert!(control.target().bitrate_bps <= 3_000_000);
        control.set_limits(Limits::default(), t0 + Duration::from_secs(11));
        assert_eq!(control.target().fps, 30);
        control.set_limits(
            Limits {
                max_height: 480,
                max_fps: 24,
                max_bps: 15_000_000,
            },
            t0 + Duration::from_secs(12),
        );
        assert_eq!((control.target().height, control.target().fps), (480, 24));
    }

    #[test]
    fn keyframes_on_request_keep_their_gap() {
        let t0 = Instant::now();
        let mut policy = KeyframePolicy::default();
        assert!(policy.due(t0), "the first frame");
        policy.sent(t0);
        assert!(!policy.due(t0 + Duration::from_millis(10)));
        policy.request();
        assert!(!policy.due(t0 + Duration::from_millis(399)));
        assert!(policy.pending());
        assert!(policy.due(t0 + Duration::from_millis(400)));
        policy.sent(t0 + Duration::from_millis(400));
        assert!(!policy.pending());
        assert!(!policy.due(t0 + Duration::from_secs(5)));
        assert!(policy.due(t0 + Duration::from_millis(10_400)), "the period");
    }
}
