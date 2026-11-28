//! Android's sound for remote play: 48 kHz stereo in packets of 10 ms,
//! compressed for speech and music at a low delay, with in-band forward
//! error correction so that one lost packet is rebuilt from the next.
use remote_core::codec::CodecError;

pub const RATE: u32 = 48_000;
pub const CHANNELS: usize = 2;
/// Samples per channel in one packet: 10 ms.
pub const FRAME: usize = 480;
/// The bitrate of the stream.
pub const BITRATE: i32 = 96_000;
/// The loss the encoder prepares for, percent.
pub const EXPECTED_LOSS: i32 = 10;

fn error(what: &str, e: opus::Error) -> CodecError {
    CodecError(format!("{what}: {e}"))
}

/// Interleaved 16-bit stereo samples in, one packet per 10 ms out.
pub struct AudioEncoder {
    inner: opus::Encoder,
    pending: Vec<i16>,
    packet: Vec<u8>,
}

impl AudioEncoder {
    pub fn new() -> Result<Self, CodecError> {
        let mut inner =
            opus::Encoder::new(RATE, opus::Channels::Stereo, opus::Application::LowDelay)
                .map_err(|e| error("audio encoder", e))?;
        inner
            .set_bitrate(opus::Bitrate::Bits(BITRATE))
            .map_err(|e| error("audio bitrate", e))?;
        inner
            .set_inband_fec(true)
            .map_err(|e| error("audio error correction", e))?;
        inner
            .set_packet_loss_perc(EXPECTED_LOSS)
            .map_err(|e| error("audio expected loss", e))?;
        Ok(Self {
            inner,
            pending: Vec::with_capacity(FRAME * CHANNELS * 4),
            packet: vec![0; 4000],
        })
    }

    /// Adds samples; returns the packets they completed.
    pub fn push(&mut self, samples: &[i16]) -> Result<Vec<Vec<u8>>, CodecError> {
        self.pending.extend_from_slice(samples);
        let mut packets = vec![];
        let size = FRAME * CHANNELS;
        let mut start = 0;
        while self.pending.len() - start >= size {
            let n = self
                .inner
                .encode(&self.pending[start..start + size], &mut self.packet)
                .map_err(|e| error("audio encoding", e))?;
            packets.push(self.packet[..n].to_vec());
            start += size;
        }
        self.pending.drain(..start);
        Ok(packets)
    }
}

/// One packet in, its 10 ms of interleaved stereo out.
pub struct AudioDecoder {
    inner: opus::Decoder,
    out: Vec<i16>,
}

impl AudioDecoder {
    pub fn new() -> Result<Self, CodecError> {
        Ok(Self {
            inner: opus::Decoder::new(RATE, opus::Channels::Stereo)
                .map_err(|e| error("audio decoder", e))?,
            out: vec![0; FRAME * CHANNELS * 12],
        })
    }

    /// Decodes `packet`. With `lost_before`, the packet before it went
    /// missing: it is rebuilt first from the correction data this one
    /// carries, so the sound has no hole.
    pub fn decode(&mut self, packet: &[u8], lost_before: bool) -> Result<Vec<i16>, CodecError> {
        let mut samples = vec![];
        if lost_before {
            let n = self
                .inner
                .decode(packet, &mut self.out[..FRAME * CHANNELS], true)
                .map_err(|e| error("audio recovery", e))?;
            samples.extend_from_slice(&self.out[..n * CHANNELS]);
        }
        let n = self
            .inner
            .decode(packet, &mut self.out, false)
            .map_err(|e| error("audio decoding", e))?;
        samples.extend_from_slice(&self.out[..n * CHANNELS]);
        Ok(samples)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 440 Hz tone, interleaved stereo.
    fn tone(samples: usize, offset: usize) -> Vec<i16> {
        (0..samples)
            .flat_map(|i| {
                let t = (i + offset) as f32 / RATE as f32;
                let v = ((t * 440.0 * std::f32::consts::TAU).sin() * 8000.0) as i16;
                [v, v]
            })
            .collect()
    }

    fn energy(samples: &[i16]) -> f64 {
        samples.iter().map(|&s| (s as f64).powi(2)).sum::<f64>() / samples.len().max(1) as f64
    }

    #[test]
    fn ten_millisecond_packets_come_back_as_sound() {
        let mut encoder = AudioEncoder::new().unwrap();
        let mut decoder = AudioDecoder::new().unwrap();
        // 25 ms of sound make two packets and leave 5 ms waiting.
        let packets = encoder.push(&tone(1200, 0)).unwrap();
        assert_eq!(packets.len(), 2);
        let packets = encoder.push(&tone(48_000, 1200)).unwrap();
        assert_eq!(packets.len(), 100);
        let mut out = vec![];
        for packet in &packets {
            let samples = decoder.decode(packet, false).unwrap();
            assert_eq!(samples.len(), FRAME * CHANNELS);
            out.extend(samples);
        }
        // About 96 kbit/s.
        let bytes: usize = packets.iter().map(Vec::len).sum();
        assert!((8_000..16_000).contains(&bytes), "{bytes} bytes for 1 s");
        // The tone is there after the start-up of the codec.
        let original = energy(&tone(48_000, 0));
        let decoded = energy(&out[out.len() / 2..]);
        assert!(
            decoded > original * 0.5 && decoded < original * 1.5,
            "{decoded} vs {original}"
        );
    }

    #[test]
    fn a_lost_packet_is_rebuilt_from_the_next() {
        let mut encoder = AudioEncoder::new().unwrap();
        let mut decoder = AudioDecoder::new().unwrap();
        let packets = encoder.push(&tone(48_000, 0)).unwrap();
        let mut out = vec![];
        for (i, packet) in packets.iter().enumerate() {
            if i == 50 {
                continue;
            }
            out.extend(decoder.decode(packet, i == 51).unwrap());
        }
        // Nothing is missing: the lost 10 ms were rebuilt.
        assert_eq!(out.len(), 100 * FRAME * CHANNELS);
        let rebuilt = &out[50 * FRAME * CHANNELS..51 * FRAME * CHANNELS];
        assert!(energy(rebuilt) > energy(&tone(FRAME, 0)) * 0.2);
    }
}
