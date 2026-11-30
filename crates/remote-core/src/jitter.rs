//! The client's sound buffer: how much sound waits for the network.
use std::time::Instant;

/// How much sound the client keeps waiting for the network, on top of the
/// output's own start-up reserve: enough to ride out the jitter, from 20 to
/// 40 ms. The jitter is the running average of
/// how much the gaps between packets differ from their 10 ms (as RFC 3550
/// estimates it); the target is twice that, within the bounds. When more than
/// the target plus one packet waits, an arriving packet is dropped, so a
/// burst after a stall does not leave the sound late for good.
pub struct JitterBuffer {
    last: Option<Instant>,
    jitter_ms: f32,
}

pub const MIN_BUFFER_MS: f32 = 20.0;
pub const MAX_BUFFER_MS: f32 = 40.0;
const PACKET_MS: f32 = 10.0;

impl Default for JitterBuffer {
    fn default() -> Self {
        Self {
            last: None,
            jitter_ms: 0.0,
        }
    }
}

impl JitterBuffer {
    /// A packet arrived at `now`.
    pub fn arrived(&mut self, now: Instant) {
        if let Some(last) = self.last {
            let gap = now.duration_since(last).as_secs_f32() * 1000.0;
            let deviation = (gap - PACKET_MS).abs();
            self.jitter_ms += (deviation - self.jitter_ms) / 16.0;
        }
        self.last = Some(now);
    }

    pub fn target_ms(&self) -> f32 {
        (self.jitter_ms * 2.0).clamp(MIN_BUFFER_MS, MAX_BUFFER_MS)
    }

    /// Whether a packet arriving with `waiting_ms` of sound queued is one
    /// too many.
    pub fn too_much(&self, waiting_ms: f32) -> bool {
        waiting_ms > self.target_ms() + PACKET_MS
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn the_buffer_follows_the_jitter_within_its_bounds() {
        let t0 = Instant::now();
        let mut steady = JitterBuffer::default();
        for i in 0..100 {
            steady.arrived(t0 + Duration::from_millis(i * 10));
        }
        assert_eq!(steady.target_ms(), MIN_BUFFER_MS);
        assert!(!steady.too_much(25.0));
        assert!(steady.too_much(31.0));
        // Packets in pairs, 20 ms apart: 10 ms of jitter, 20 ms of buffer.
        let mut bursty = JitterBuffer::default();
        for i in 0..200u64 {
            bursty.arrived(t0 + Duration::from_millis((i / 2) * 20));
        }
        assert!((MIN_BUFFER_MS..=MAX_BUFFER_MS).contains(&bursty.target_ms()));
        // A very rough network never asks for more than the most.
        let mut rough = JitterBuffer::default();
        for i in 0..100u64 {
            rough.arrived(t0 + Duration::from_millis((i / 10) * 200));
        }
        assert_eq!(rough.target_ms(), MAX_BUFFER_MS);
        assert!(!rough.too_much(45.0));
        assert!(rough.too_much(55.0));
    }
}
