//! The computer's sound: the phone's system decoder, then its low-latency
//! audio output.
use crate::{
    client::AudioSink,
    sound::{CHANNELS, Decoder, PacketDecoder, Queue, RATE},
};
use ndk::{
    audio::{
        AudioCallbackResult, AudioContentType, AudioDirection, AudioFormat, AudioPerformanceMode,
        AudioSharingMode, AudioStream, AudioStreamBuilder, AudioUsage,
    },
    media::{
        media_codec::{
            DequeuedInputBufferResult, DequeuedOutputBufferInfoResult, MediaCodec,
            MediaCodecDirection,
        },
        media_format::MediaFormat,
    },
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

const MIME: &str = "audio/opus";

/// The system's decoder for the stream's packets.
pub struct SystemDecoder {
    codec: MediaCodec,
    pts: u64,
}

impl SystemDecoder {
    pub fn open() -> Result<Self, String> {
        let codec = MediaCodec::from_decoder_type(MIME).ok_or("no sound decoder")?;
        let mut format = MediaFormat::new();
        format.set_str("mime", MIME);
        format.set_i32("sample-rate", RATE as i32);
        format.set_i32("channel-count", CHANNELS as i32);
        // The stream's identification header: version 1, two channels, no
        // samples to skip at the start, 48 kHz, no gain, one stream.
        let mut head = b"OpusHead".to_vec();
        head.push(1);
        head.push(CHANNELS as u8);
        head.extend_from_slice(&0u16.to_le_bytes());
        head.extend_from_slice(&RATE.to_le_bytes());
        head.extend_from_slice(&0i16.to_le_bytes());
        head.push(0);
        format.set_buffer("csd-0", &head);
        // No delay to skip and the usual 80 ms to settle after a seek, in
        // nanoseconds.
        format.set_buffer("csd-1", &0u64.to_le_bytes());
        format.set_buffer("csd-2", &80_000_000u64.to_le_bytes());
        codec
            .configure(&format, None, MediaCodecDirection::Decoder)
            .map_err(|e| format!("sound decoder: {e:?}"))?;
        codec.start().map_err(|e| format!("sound decoder: {e:?}"))?;
        Ok(Self { codec, pts: 0 })
    }
}

impl PacketDecoder for SystemDecoder {
    fn decode(&mut self, packet: &[u8], out: &mut [i16], fec: bool) -> Result<usize, String> {
        // The system decoder hides a loss by itself.
        if fec {
            return Err("no correction data".into());
        }
        match self
            .codec
            .dequeue_input_buffer(Duration::from_millis(5))
            .map_err(|e| format!("{e:?}"))?
        {
            DequeuedInputBufferResult::Buffer(mut buffer) => {
                let room = buffer.buffer_mut();
                if room.len() < packet.len() {
                    return Err("packet too large".into());
                }
                // SAFETY: `room` holds at least `packet.len()` bytes.
                unsafe {
                    std::ptr::copy_nonoverlapping(
                        packet.as_ptr(),
                        room.as_mut_ptr().cast::<u8>(),
                        packet.len(),
                    );
                }
                self.codec
                    .queue_input_buffer(buffer, 0, packet.len(), self.pts, 0)
                    .map_err(|e| format!("{e:?}"))?;
                self.pts += 10_000;
            }
            DequeuedInputBufferResult::TryAgainLater => return Err("decoder busy".into()),
        }
        let mut written = 0;
        let mut wait = Duration::from_millis(5);
        loop {
            match self
                .codec
                .dequeue_output_buffer(wait)
                .map_err(|e| format!("{e:?}"))?
            {
                DequeuedOutputBufferInfoResult::Buffer(buffer) => {
                    let info = *buffer.info();
                    let bytes = buffer.buffer();
                    let start = info.offset().max(0) as usize;
                    let end = (start + info.size().max(0) as usize).min(bytes.len());
                    for pair in bytes[start.min(end)..end].chunks_exact(2) {
                        if written == out.len() {
                            break;
                        }
                        out[written] = i16::from_le_bytes([pair[0], pair[1]]);
                        written += 1;
                    }
                    let _ = self.codec.release_output_buffer(buffer, false);
                    wait = Duration::ZERO;
                }
                DequeuedOutputBufferInfoResult::OutputFormatChanged
                | DequeuedOutputBufferInfoResult::OutputBuffersChanged => {}
                DequeuedOutputBufferInfoResult::TryAgainLater => break,
            }
        }
        Ok(written / CHANNELS)
    }
}

impl Drop for SystemDecoder {
    fn drop(&mut self) {
        let _ = self.codec.stop();
    }
}

pub struct PhoneSound {
    decoder: Decoder<SystemDecoder>,
    stream: Option<AudioStream>,
    /// The output went away (headphones unplugged, another device chosen):
    /// it is opened again with the next packet.
    lost: Arc<AtomicBool>,
}

fn open_stream(queue: Queue, lost: Arc<AtomicBool>) -> Result<AudioStream, String> {
    let stream = AudioStreamBuilder::new()
        .map_err(|e| e.to_string())?
        .direction(AudioDirection::Output)
        .format(AudioFormat::PCM_I16)
        .channel_count(CHANNELS as i32)
        .sample_rate(RATE as i32)
        .performance_mode(AudioPerformanceMode::LowLatency)
        .sharing_mode(AudioSharingMode::Shared)
        .usage(AudioUsage::Game)
        .content_type(AudioContentType::Music)
        .data_callback(Box::new(move |_, data, frames| {
            // SAFETY: the output asks for `frames` frames of interleaved
            // 16-bit samples in the format it was opened with.
            let out = unsafe {
                std::slice::from_raw_parts_mut(data.cast::<i16>(), frames as usize * CHANNELS)
            };
            queue.fill(out);
            AudioCallbackResult::Continue
        }))
        .error_callback(Box::new(move |_, _| lost.store(true, Ordering::Release)))
        .open_stream()
        .map_err(|e| e.to_string())?;
    stream.request_start().map_err(|e| e.to_string())?;
    Ok(stream)
}

impl PhoneSound {
    pub fn open() -> Result<Box<dyn AudioSink>, String> {
        let decoder = Decoder::new(SystemDecoder::open()?);
        let lost = Arc::new(AtomicBool::new(false));
        let stream = open_stream(decoder.queue.clone(), lost.clone())?;
        Ok(Box::new(Self {
            decoder,
            stream: Some(stream),
            lost,
        }))
    }
}

impl AudioSink for PhoneSound {
    fn packet(&mut self, data: &[u8], contiguous: bool) -> (u64, u64) {
        if self.lost.swap(false, Ordering::AcqRel) {
            self.stream = None;
            self.stream = open_stream(self.decoder.queue.clone(), self.lost.clone()).ok();
        }
        self.decoder.packet(data, contiguous);
        (self.decoder.played, self.decoder.dropped)
    }
}

impl Drop for PhoneSound {
    fn drop(&mut self) {
        if let Some(stream) = &self.stream {
            let _ = stream.request_stop();
        }
    }
}
