//! The computer's sound on the phone: packets decoded into a queue that the
//! phone's audio output empties at its own pace. The queue holds only what
//! the network's jitter needs, 20 to 40 ms; more is dropped as it arrives.
//! The phone decodes with its own system decoder; the desktop tests use the
//! reference library.
use remote_core::jitter::JitterBuffer;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::Instant,
};

pub const RATE: u32 = 48_000;
pub const CHANNELS: usize = 2;
/// Samples per channel in one packet: 10 ms.
pub const FRAME: usize = 480;

/// Interleaved 16-bit stereo samples waiting for the output.
#[derive(Clone, Default)]
pub struct Queue(Arc<Mutex<VecDeque<i16>>>);

impl Queue {
    pub fn push(&self, samples: &[i16]) {
        self.0.lock().unwrap().extend(samples.iter().copied());
    }

    /// Fills `out` from the queue and silence after it; returns how many
    /// samples came from the queue.
    pub fn fill(&self, out: &mut [i16]) -> usize {
        let mut queue = self.0.lock().unwrap();
        let n = out.len().min(queue.len());
        for (slot, sample) in out.iter_mut().zip(queue.drain(..n)) {
            *slot = sample;
        }
        out[n..].fill(0);
        n
    }

    /// The sound waiting, in milliseconds.
    pub fn waiting_ms(&self) -> f32 {
        (self.0.lock().unwrap().len() / CHANNELS) as f32 * 1000.0 / RATE as f32
    }
}

/// Turns one compressed packet into interleaved 16-bit stereo samples.
pub trait PacketDecoder {
    /// Writes the packet's samples to `out` and returns how many per
    /// channel. With `fec`, the samples of the packet lost before this one,
    /// rebuilt from this one's correction data, when the decoder can.
    fn decode(&mut self, packet: &[u8], out: &mut [i16], fec: bool) -> Result<usize, String>;
}

/// The reference decoder library, for the desktop tests.
#[cfg(not(target_os = "android"))]
pub struct Reference(opus::Decoder);

#[cfg(not(target_os = "android"))]
impl Reference {
    pub fn new() -> Result<Self, String> {
        opus::Decoder::new(RATE, opus::Channels::Stereo)
            .map(Self)
            .map_err(|e| e.to_string())
    }
}

#[cfg(not(target_os = "android"))]
impl PacketDecoder for Reference {
    fn decode(&mut self, packet: &[u8], out: &mut [i16], fec: bool) -> Result<usize, String> {
        let out = if fec {
            &mut out[..FRAME * CHANNELS]
        } else {
            out
        };
        self.0.decode(packet, out, fec).map_err(|e| e.to_string())
    }
}

/// Decodes packets into a [`Queue`].
pub struct Decoder<D> {
    inner: D,
    buffer: JitterBuffer,
    out: Vec<i16>,
    pub queue: Queue,
    pub played: u64,
    pub dropped: u64,
}

impl<D: PacketDecoder> Decoder<D> {
    pub fn new(inner: D) -> Self {
        Self {
            inner,
            buffer: JitterBuffer::default(),
            out: vec![0; FRAME * CHANNELS * 12],
            queue: Queue::default(),
            played: 0,
            dropped: 0,
        }
    }

    pub fn packet(&mut self, packet: &[u8], contiguous: bool) {
        self.buffer.arrived(Instant::now());
        // After a lost packet, its sound is rebuilt from this one's
        // correction data first.
        if !contiguous
            && let Ok(n) = self.inner.decode(packet, &mut self.out, true)
            && !self.buffer.too_much(self.queue.waiting_ms())
        {
            self.queue.push(&self.out[..n * CHANNELS]);
        }
        // The decoder sees every packet, so that its state stays right.
        let Ok(n) = self.inner.decode(packet, &mut self.out, false) else {
            return;
        };
        if self.buffer.too_much(self.queue.waiting_ms()) {
            self.dropped += 1;
            return;
        }
        self.played += 1;
        self.queue.push(&self.out[..n * CHANNELS]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packets(count: usize) -> Vec<Vec<u8>> {
        let mut encoder =
            opus::Encoder::new(RATE, opus::Channels::Stereo, opus::Application::LowDelay).unwrap();
        let tone: Vec<i16> = (0..FRAME * CHANNELS)
            .map(|i| ((i as f32 * 0.05).sin() * 8000.0) as i16)
            .collect();
        (0..count)
            .map(|_| encoder.encode_vec(&tone, 4000).unwrap())
            .collect()
    }

    #[test]
    fn packets_fill_the_queue_up_to_the_buffer() {
        let mut decoder = Decoder::new(Reference::new().unwrap());
        // A burst of 20 packets at once: only the buffer's worth is kept.
        for packet in packets(20) {
            decoder.packet(&packet, true);
        }
        assert!(decoder.played >= 2, "{}", decoder.played);
        assert!(decoder.dropped > 0);
        let waiting = decoder.queue.waiting_ms();
        assert!((20.0..=50.0).contains(&waiting), "{waiting}");
        // The output takes what waits, then silence.
        let mut out = vec![1i16; FRAME * CHANNELS * 10];
        let taken = decoder.queue.fill(&mut out);
        assert!(taken > 0 && taken < out.len());
        assert!(out[taken..].iter().all(|s| *s == 0));
        assert_eq!(decoder.queue.waiting_ms(), 0.0);
    }

    #[test]
    fn a_lost_packet_is_rebuilt_from_the_next() {
        let mut decoder = Decoder::new(Reference::new().unwrap());
        let packets = packets(3);
        decoder.packet(&packets[0], true);
        let before = decoder.queue.waiting_ms();
        decoder.packet(&packets[2], false);
        // The lost packet's 10 ms and the new one's.
        assert!(decoder.queue.waiting_ms() >= before + 19.0);
    }
}
