//! Android's sound for a remote device. The host keeps a `streamAudio`
//! subscription of its own (48 kHz, stereo, 16-bit) and compresses it into
//! 10 ms packets for the session's audio track; the client decodes them and
//! plays them on its default output. What makes the samples is a
//! [`SoundSource`], so another receiver can take the engine's place.
use super::engine::EngineLink;
use crate::display::engine_rpc::{AudioFormat, AudioPacket, authorized};
use remote_codec::audio::{AudioDecoder, AudioEncoder, CHANNELS, FRAME, RATE};
use remote_core::{jitter::JitterBuffer, session::Command};
use std::time::Duration;
use tokio::sync::mpsc;
use tonic::{client::Grpc, codec::ProstCodec, codegen::http::uri::PathAndQuery};

/// Where the host's sound comes from: interleaved 16-bit stereo at 48 kHz.
#[allow(async_fn_in_trait)]
pub(super) trait SoundSource {
    /// The next samples; `None` when the source has ended.
    async fn next(&mut self) -> Option<Vec<i16>>;
}

/// The engine's `streamAudio`.
pub(super) struct EngineSound {
    stream: tonic::Streaming<AudioPacket>,
}

impl EngineSound {
    pub(super) async fn open(engine: &EngineLink) -> Result<Self, String> {
        let (channel, token) = engine.connect().await?;
        let mut client = Grpc::new(channel);
        client.ready().await.map_err(|e| e.to_string())?;
        let request = AudioFormat {
            sampling_rate: RATE as u64,
            channels: (CHANNELS == 2) as i32,
            format: 1,
        };
        let stream = client
            .server_streaming(
                authorized(request, &token),
                PathAndQuery::from_static(
                    "/android.emulation.control.EmulatorController/streamAudio",
                ),
                ProstCodec::<AudioFormat, AudioPacket>::default(),
            )
            .await
            .map_err(|e| e.to_string())?
            .into_inner();
        Ok(Self { stream })
    }
}

impl SoundSource for EngineSound {
    async fn next(&mut self) -> Option<Vec<i16>> {
        let packet = self.stream.message().await.ok()??;
        Some(samples(&packet.audio))
    }
}

fn samples(bytes: &[u8]) -> Vec<i16> {
    bytes
        .chunks_exact(2)
        .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
        .collect()
}

/// Compresses the source into the session's audio track until either ends.
pub(super) async fn send(
    mut source: impl SoundSource,
    session: mpsc::UnboundedSender<Command>,
) -> Result<(), String> {
    let mut encoder = AudioEncoder::new().map_err(|e| e.to_string())?;
    let mut rtp_time = 0u64;
    loop {
        // The engine sends nothing while Android is silent: look now and
        // then whether the session is still there.
        let samples = match tokio::time::timeout(Duration::from_millis(500), source.next()).await {
            Err(_) if session.is_closed() => return Ok(()),
            Err(_) => continue,
            Ok(None) => break,
            Ok(Some(samples)) => samples,
        };
        for packet in encoder.push(&samples).map_err(|e| e.to_string())? {
            if session
                .send(Command::Audio {
                    data: packet,
                    rtp_time,
                })
                .is_err()
            {
                return Ok(());
            }
            rtp_time += FRAME as u64;
        }
    }
    Ok(())
}

/// Runs [`send`] for the engine's sound on a thread of its own, trying
/// again while the engine is there.
pub(super) fn start(engine: EngineLink, session: mpsc::UnboundedSender<Command>) {
    let _ = std::thread::Builder::new()
        .name("remote sound".into())
        .spawn(move || {
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            runtime.block_on(async {
                while !session.is_closed() {
                    if let Ok(source) = EngineSound::open(&engine).await {
                        let _ = send(source, session.clone()).await;
                    }
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
            });
        });
}

/// The client's side: decodes packets and plays them.
pub(crate) struct Player {
    decoder: AudioDecoder,
    buffer: JitterBuffer,
    /// Packets played and dropped to keep the delay down.
    pub(crate) played: u64,
    pub(crate) dropped: u64,
    #[cfg(windows)]
    queue: std::sync::Arc<crate::audio_output::windows::Queue>,
    #[cfg(windows)]
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl Player {
    /// Plays on the system's default output (Windows; elsewhere the sound
    /// is decoded and dropped for now).
    pub(crate) fn start() -> Result<Self, String> {
        let decoder = AudioDecoder::new().map_err(|e| e.to_string())?;
        #[cfg(windows)]
        {
            use std::sync::{Arc, atomic::AtomicBool};
            let queue = Arc::new(crate::audio_output::windows::Queue::default());
            let stop = Arc::new(AtomicBool::new(false));
            let (q, s) = (queue.clone(), stop.clone());
            std::thread::Builder::new()
                .name("remote sound output".into())
                .spawn(move || crate::audio_output::windows::play(String::new(), q, s, |_, _| {}))
                .map_err(|e| e.to_string())?;
            Ok(Self {
                decoder,
                buffer: JitterBuffer::default(),
                played: 0,
                dropped: 0,
                queue,
                stop,
            })
        }
        #[cfg(not(windows))]
        Ok(Self {
            decoder,
            buffer: JitterBuffer::default(),
            played: 0,
            dropped: 0,
        })
    }

    pub(crate) fn play(&mut self, packet: &[u8], contiguous: bool) {
        self.buffer.arrived(std::time::Instant::now());
        // The decoder sees every packet, so that its state stays right.
        let Ok(samples) = self.decoder.decode(packet, !contiguous) else {
            return;
        };
        #[cfg(windows)]
        {
            // The output keeps its own start-up reserve; the network's
            // share comes on top of it.
            let device_ms =
                crate::audio_output::windows::PRIME_FRAMES as f32 * 1000.0 / RATE as f32;
            let waiting_ms = (self.queue.len() / CHANNELS) as f32 * 1000.0 / RATE as f32;
            if self.buffer.too_much(waiting_ms - device_ms) {
                self.dropped += 1;
                return;
            }
            self.played += 1;
            let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
            self.queue.push(&bytes);
        }
        #[cfg(not(windows))]
        let _ = samples;
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        #[cfg(windows)]
        self.stop.store(true, std::sync::atomic::Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ten 20 ms blocks of a tone, then the end.
    struct Tone(u32);

    impl SoundSource for Tone {
        async fn next(&mut self) -> Option<Vec<i16>> {
            if self.0 == 10 {
                return None;
            }
            self.0 += 1;
            Some(vec![1000; 960 * CHANNELS])
        }
    }

    #[tokio::test]
    async fn the_source_becomes_10_ms_packets_with_their_time() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        send(Tone(0), tx).await.unwrap();
        let mut times = vec![];
        while let Ok(Command::Audio { data, rtp_time }) = rx.try_recv() {
            assert!(!data.is_empty());
            times.push(rtp_time);
        }
        assert_eq!(times.len(), 20);
        assert_eq!(times[1] - times[0], FRAME as u64);
        let mut decoder = AudioDecoder::new().unwrap();
        let _ = decoder.decode(&[0xfc, 0xff, 0xfe], false);
        assert_eq!(samples(&[1, 0, 0xff, 0xff]), vec![1, -1]);
    }
}
