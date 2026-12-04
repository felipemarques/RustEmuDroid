//! Android's sound for a remote device. The host keeps a `streamAudio`
//! subscription of its own (48 kHz, stereo, 16-bit) and compresses it into
//! 10 ms packets for the session's audio track; the client decodes them and
//! plays them on its default output. What makes the samples is a
//! [`SoundSource`], so another receiver can take the engine's place.
#[cfg(target_os = "linux")]
mod linux;

use super::engine::EngineLink;
use crate::{
    display::engine_rpc::{AudioFormat, AudioPacket, authorized},
    locale::Locale,
};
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

/// Why the client plays no sound; the session goes on without it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Unavailable {
    /// The sound server's playback library is not on this system.
    #[cfg_attr(
        all(windows, not(test)),
        expect(dead_code, reason = "Windows always has its output")
    )]
    NoLibrary,
    /// The sound server could not be reached or refused the stream: its
    /// own words.
    Server(String),
    /// The output stopped during the session.
    #[cfg_attr(
        all(not(target_os = "linux"), not(test)),
        expect(dead_code, reason = "only the Linux output reports it")
    )]
    Stopped(String),
    /// The sound could not be decoded.
    Decoder(String),
}

impl Unavailable {
    pub(crate) fn text(&self, locale: Locale) -> String {
        match self {
            Self::NoLibrary => locale
                .pick(
                    "Sem som: a biblioteca de reprodução do servidor de som do sistema não foi encontrada.",
                    "No sound: the system sound server's playback library was not found.",
                    "Sin sonido: no se encontró la biblioteca de reproducción del servidor de sonido del sistema.",
                )
                .into(),
            Self::Server(detail) => format!(
                "{} {detail}",
                locale.pick(
                    "Sem som: o servidor de som do sistema não abriu a saída:",
                    "No sound: the system sound server did not open the output:",
                    "Sin sonido: el servidor de sonido del sistema no abrió la salida:",
                )
            ),
            Self::Stopped(detail) => format!(
                "{} {detail}",
                locale.pick(
                    "O som parou: o servidor de som do sistema fechou a saída:",
                    "The sound stopped: the system sound server closed the output:",
                    "El sonido se detuvo: el servidor de sonido del sistema cerró la salida:",
                )
            ),
            Self::Decoder(detail) => format!(
                "{} {detail}",
                locale.pick(
                    "Sem som: o som do outro PC não pôde ser decodificado:",
                    "No sound: the other computer's sound could not be decoded:",
                    "Sin sonido: no se pudo decodificar el sonido del otro equipo:",
                )
            ),
        }
    }
}

/// The client's side: decodes packets and plays them.
pub(crate) struct Player {
    decoder: AudioDecoder,
    buffer: JitterBuffer,
    /// Packets played and dropped to keep the delay down.
    pub(crate) played: u64,
    pub(crate) dropped: u64,
    /// The network's share of the sound waiting when the last packet came.
    pub(crate) waiting_ms: f32,
    #[cfg(windows)]
    queue: std::sync::Arc<crate::audio_output::windows::Queue>,
    #[cfg(windows)]
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    #[cfg(target_os = "linux")]
    output: linux::Output,
}

impl Player {
    /// Plays on the system's default output.
    pub(crate) fn start() -> Result<Self, Unavailable> {
        let decoder = AudioDecoder::new().map_err(|e| Unavailable::Decoder(e.to_string()))?;
        #[cfg(windows)]
        {
            use std::sync::{Arc, atomic::AtomicBool};
            let queue = Arc::new(crate::audio_output::windows::Queue::default());
            let stop = Arc::new(AtomicBool::new(false));
            let (q, s) = (queue.clone(), stop.clone());
            std::thread::Builder::new()
                .name("remote sound output".into())
                .spawn(move || crate::audio_output::windows::play(String::new(), q, s, |_, _| {}))
                .map_err(|e| Unavailable::Server(e.to_string()))?;
            Ok(Self {
                decoder,
                buffer: JitterBuffer::default(),
                played: 0,
                dropped: 0,
                waiting_ms: 0.0,
                queue,
                stop,
            })
        }
        #[cfg(target_os = "linux")]
        {
            let output = linux::Output::start()?;
            Ok(Self {
                decoder,
                buffer: JitterBuffer::default(),
                played: 0,
                dropped: 0,
                waiting_ms: 0.0,
                output,
            })
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            let _ = decoder;
            Err(Unavailable::NoLibrary)
        }
    }

    pub(crate) fn play(&mut self, packet: &[u8], contiguous: bool) {
        self.buffer.arrived(std::time::Instant::now());
        // The decoder sees every packet, so that its state stays right.
        let Ok(samples) = self.decoder.decode(packet, !contiguous) else {
            return;
        };
        // What waits for the network, on top of the output's own reserve.
        #[cfg(windows)]
        let waiting_ms = {
            // The output keeps its start-up reserve in the same queue.
            let device_ms =
                crate::audio_output::windows::PRIME_FRAMES as f32 * 1000.0 / RATE as f32;
            (self.queue.len() / CHANNELS) as f32 * 1000.0 / RATE as f32 - device_ms
        };
        // The sound server holds the output's reserve; the queue is the rest.
        #[cfg(target_os = "linux")]
        let waiting_ms = self.output.waiting_ms();
        #[cfg(not(any(windows, target_os = "linux")))]
        let waiting_ms = 0.0;
        self.waiting_ms = waiting_ms;
        if self.buffer.too_much(waiting_ms) {
            self.dropped += 1;
            return;
        }
        self.played += 1;
        #[cfg(windows)]
        {
            let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
            self.queue.push(&bytes);
        }
        #[cfg(target_os = "linux")]
        self.output.push(&samples);
        #[cfg(not(any(windows, target_os = "linux")))]
        let _ = samples;
    }

    /// Why the output stopped during the session, if it did.
    pub(crate) fn failure(&self) -> Option<Unavailable> {
        #[cfg(target_os = "linux")]
        return self.output.failure();
        #[cfg(not(target_os = "linux"))]
        None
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

    #[test]
    fn why_there_is_no_sound_is_said_in_every_language() {
        for reason in [
            Unavailable::NoLibrary,
            Unavailable::Server("Connection refused".into()),
            Unavailable::Stopped("Connection terminated".into()),
            Unavailable::Decoder("bad".into()),
        ] {
            let texts = Locale::ALL.map(|l| reason.text(l));
            assert!(texts[0] != texts[1] && texts[1] != texts[2] && texts[0] != texts[2]);
        }
        assert!(
            Unavailable::Server("Connection refused".into())
                .text(Locale::EnUs)
                .ends_with("Connection refused")
        );
    }
}
