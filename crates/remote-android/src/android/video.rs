//! The phone's hardware H.264 decoder, drawing each picture straight onto
//! the app's surface: no copy of the pixels passes through the app.
use crate::{
    client::{Shared, VideoSink},
    h264,
};
use ndk::{
    media::{
        media_codec::{
            DequeuedInputBufferResult, DequeuedOutputBufferInfoResult, MediaCodec,
            MediaCodecDirection,
        },
        media_format::MediaFormat,
    },
    native_window::NativeWindow,
};
use remote_core::proto::FrameStamp;
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

/// The app's surface; replaced when Android gives the app a new one.
#[derive(Default)]
pub struct SurfaceSlot {
    window: Mutex<Option<NativeWindow>>,
    generation: AtomicU64,
}

impl SurfaceSlot {
    pub fn set(&self, window: Option<NativeWindow>) {
        *self.window.lock().unwrap() = window;
        self.generation.fetch_add(1, Ordering::AcqRel);
    }

    fn current(&self) -> (u64, Option<NativeWindow>) {
        let window = self.window.lock().unwrap().clone();
        (self.generation.load(Ordering::Acquire), window)
    }
}

const MIME: &str = "video/avc";
/// The time given to the decoder for a free input buffer, per try.
const INPUT_WAIT: Duration = Duration::from_millis(4);
const INPUT_TRIES: u32 = 8;
/// The time given to the decoder to finish a picture just handed to it.
const OUTPUT_WAIT: Duration = Duration::from_millis(6);
/// A picture's presentation time: its number times this, microseconds.
const PTS_STEP: u64 = 16_667;

struct Codec {
    codec: MediaCodec,
    sps: Vec<u8>,
}

/// What became of a picture handed to the decoder.
enum Input {
    Queued,
    /// No input buffer was free.
    Busy,
    Failed(String),
}

pub struct HardwareVideo {
    surface: Arc<SurfaceSlot>,
    shared: Arc<Mutex<Shared>>,
    codec: Option<Codec>,
    generation: u64,
    /// The decoder was dropped: it needs a keyframe again.
    reset: bool,
    next_pts: u64,
    /// The stamps of the pictures inside the decoder, by presentation time.
    stamps: VecDeque<(u64, Option<FrameStamp>)>,
}

impl HardwareVideo {
    pub fn new(surface: Arc<SurfaceSlot>, shared: Arc<Mutex<Shared>>) -> Self {
        Self {
            surface,
            shared,
            codec: None,
            generation: u64::MAX,
            reset: false,
            next_pts: 0,
            stamps: VecDeque::new(),
        }
    }

    /// Notices a new or removed surface: the decoder draws only on the
    /// surface it was made with.
    fn follow_surface(&mut self) -> Option<NativeWindow> {
        let (generation, window) = self.surface.current();
        if generation != self.generation {
            self.generation = generation;
            if self.codec.take().is_some() || window.is_some() {
                self.reset = true;
            }
            self.stamps.clear();
        }
        window
    }

    fn open(&mut self, window: &NativeWindow, sps: Vec<u8>, pps: &[u8]) -> Result<(), String> {
        self.codec = None;
        let codec = MediaCodec::from_decoder_type(MIME).ok_or("no H.264 decoder")?;
        let (width, height) = h264::picture_size(&sps).unwrap_or((1920, 1080));
        let mut format = MediaFormat::new();
        format.set_str("mime", MIME);
        format.set_i32("width", width as i32);
        format.set_i32("height", height as i32);
        format.set_buffer("csd-0", &sps);
        format.set_buffer("csd-1", pps);
        // Each picture leaves as soon as it is decoded (Android 11 and later
        // read this), and the decoder works at real-time priority.
        format.set_i32("low-latency", 1);
        format.set_i32("priority", 0);
        codec
            .configure(&format, Some(window), MediaCodecDirection::Decoder)
            .map_err(|e| format!("decoder configuration: {e:?}"))?;
        codec.start().map_err(|e| format!("decoder start: {e:?}"))?;
        {
            let mut shared = self.shared.lock().unwrap();
            shared.decoder = "hardware".into();
            shared.width = width;
            shared.height = height;
        }
        self.codec = Some(Codec { codec, sps });
        self.stamps.clear();
        Ok(())
    }

    /// Shows every picture the decoder has finished, waiting at most `wait`
    /// for the first.
    fn drain(&mut self, mut wait: Duration) {
        let Some(Codec { codec, .. }) = &self.codec else {
            return;
        };
        let mut failed = false;
        loop {
            let next = codec.dequeue_output_buffer(wait);
            wait = Duration::ZERO;
            match next {
                Ok(DequeuedOutputBufferInfoResult::Buffer(buffer)) => {
                    let pts = buffer.info().presentation_time_us() as u64;
                    let stamp = loop {
                        match self.stamps.front() {
                            Some((at, _)) if *at < pts => {
                                self.stamps.pop_front();
                            }
                            Some((at, stamp)) if *at == pts => {
                                let stamp = *stamp;
                                self.stamps.pop_front();
                                break stamp;
                            }
                            _ => break None,
                        }
                    };
                    if codec.release_output_buffer(buffer, true).is_err() {
                        failed = true;
                        break;
                    }
                    self.shared.lock().unwrap().shown(stamp.as_ref());
                }
                Ok(DequeuedOutputBufferInfoResult::OutputFormatChanged) => {
                    let format = codec.output_format();
                    let crop = ["crop-left", "crop-top", "crop-right", "crop-bottom"]
                        .map(|key| format.i32(key));
                    let size = match crop {
                        [Some(l), Some(t), Some(r), Some(b)] => Some((r - l + 1, b - t + 1)),
                        _ => format.i32("width").zip(format.i32("height")),
                    };
                    if let Some((width, height)) = size
                        && width > 0
                        && height > 0
                    {
                        let mut shared = self.shared.lock().unwrap();
                        shared.width = width as u32;
                        shared.height = height as u32;
                    }
                }
                Ok(DequeuedOutputBufferInfoResult::OutputBuffersChanged) => {}
                Ok(DequeuedOutputBufferInfoResult::TryAgainLater) => break,
                Err(_) => {
                    failed = true;
                    break;
                }
            }
        }
        if failed {
            self.codec = None;
            self.reset = true;
        }
    }
}

impl VideoSink for HardwareVideo {
    fn frame(
        &mut self,
        data: &[u8],
        keyframe: bool,
        stamp: Option<FrameStamp>,
    ) -> Result<(), String> {
        let Some(window) = self.follow_surface() else {
            // Nothing to draw on: the picture waits for the next keyframe.
            return Ok(());
        };
        if keyframe && let Some((sps, pps)) = h264::parameter_sets(data) {
            let same = self.codec.as_ref().is_some_and(|c| c.sps == sps);
            if !same {
                self.open(&window, sps, &pps)?;
            }
        }
        if self.codec.is_none() {
            self.reset = true;
            return Ok(());
        }
        let pts = self.next_pts;
        self.next_pts += PTS_STEP;
        let mut queued = false;
        for _ in 0..INPUT_TRIES {
            let outcome = {
                let Some(Codec { codec, .. }) = &self.codec else {
                    break;
                };
                match codec.dequeue_input_buffer(INPUT_WAIT) {
                    Ok(DequeuedInputBufferResult::Buffer(mut buffer)) => {
                        let room = buffer.buffer_mut();
                        if room.len() < data.len() {
                            Input::Failed("the picture does not fit the decoder's buffer".into())
                        } else {
                            // SAFETY: `room` has at least `data.len()` bytes,
                            // and bytes need no initialisation to be written.
                            unsafe {
                                std::ptr::copy_nonoverlapping(
                                    data.as_ptr(),
                                    room.as_mut_ptr().cast::<u8>(),
                                    data.len(),
                                );
                            }
                            match codec.queue_input_buffer(buffer, 0, data.len(), pts, 0) {
                                Ok(()) => Input::Queued,
                                Err(e) => Input::Failed(format!("decoder input: {e:?}")),
                            }
                        }
                    }
                    Ok(DequeuedInputBufferResult::TryAgainLater) => Input::Busy,
                    Err(e) => Input::Failed(format!("decoder input: {e:?}")),
                }
            };
            match outcome {
                Input::Queued => {
                    queued = true;
                    break;
                }
                Input::Busy => self.drain(Duration::ZERO),
                Input::Failed(error) => {
                    self.codec = None;
                    self.reset = true;
                    return Err(error);
                }
            }
        }
        if !queued {
            return Err("the decoder takes no more pictures".into());
        }
        self.stamps.push_back((pts, stamp));
        while self.stamps.len() > 64 {
            self.stamps.pop_front();
        }
        // The picture usually leaves the decoder within a few milliseconds:
        // waiting for it here shows it without the idle loop's delay.
        self.drain(OUTPUT_WAIT);
        Ok(())
    }

    fn idle(&mut self) {
        self.follow_surface();
        self.drain(Duration::ZERO);
    }

    fn wants_keyframe(&mut self) -> bool {
        self.follow_surface();
        std::mem::take(&mut self.reset)
    }
}
