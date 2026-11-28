//! The pictures a remote session sends when it can not take them from the
//! panel's window (see `encode`): a subscription to the engine's frame stream
//! of its own, at the size the session's quality asks for, only while the
//! session needs it. The pixels come through a shared memory region where
//! the engine supports it, else inside the messages. The local panel's
//! subscription is not touched. Only the newest frame is kept: the encoder
//! takes whatever is newest when it is ready for the next one.
use super::engine::EngineLink;
use crate::display::{
    engine_rpc::{Format, StampedFrame, Transport, authorized},
    shared_frames::{self, SharedFrames},
};
use prost::bytes::Bytes;
use remote_core::clock::unix_us;
use std::{
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicI32, Ordering},
    },
    time::Duration,
};
use tokio::sync::watch;
use tonic::{client::Grpc, codec::ProstCodec, codegen::http::uri::PathAndQuery};

/// One frame from the engine.
#[derive(Clone)]
pub(crate) struct SourceFrame {
    pub width: u32,
    pub height: u32,
    /// The engine's quarter turns.
    pub rotation: i32,
    pub pixels: Bytes,
    pub timestamp_us: u64,
    pub seq: u32,
    /// The host's Unix microseconds when the frame arrived.
    pub received_us: u64,
}

/// The frames the panel receives itself (when it copies the engine's frames),
/// for the sessions while the window gives no picture: then they need no
/// subscription of their own. Every session sees every frame.
#[derive(Default)]
pub(crate) struct PanelFrames {
    /// The number of the newest frame, the frame, and when it came.
    slot: Mutex<(u64, Option<SourceFrame>, Option<std::time::Instant>)>,
    ready: Condvar,
}

impl std::fmt::Debug for PanelFrames {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PanelFrames")
            .field("frames", &self.slot.lock().unwrap().0)
            .finish()
    }
}

/// Panel frames count as coming while the last one is at most this old.
const PANEL_FRAMES_FRESH: Duration = Duration::from_secs(3);

impl PanelFrames {
    /// A frame the panel received.
    pub(crate) fn offer(&self, format: Option<&Format>, pixels: &Bytes) {
        let Some(format) = format else { return };
        let complete = (format.width as usize)
            .checked_mul(format.height as usize)
            .and_then(|p| p.checked_mul(4))
            == Some(pixels.len());
        if !complete || format.width == 0 {
            return;
        }
        let now = unix_us();
        let mut slot = self.slot.lock().unwrap();
        slot.0 += 1;
        slot.1 = Some(SourceFrame {
            width: format.width,
            height: format.height,
            rotation: format.rotation.as_ref().map_or(0, |r| r.value),
            pixels: pixels.clone(),
            timestamp_us: now,
            seq: slot.0 as u32,
            received_us: now,
        });
        slot.2 = Some(std::time::Instant::now());
        drop(slot);
        self.ready.notify_all();
    }

    /// Whether the panel receives frames now.
    pub(super) fn flowing(&self) -> bool {
        self.slot
            .lock()
            .unwrap()
            .2
            .is_some_and(|at| at.elapsed() < PANEL_FRAMES_FRESH)
    }

    /// A frame newer than number `seen`, waiting at most `limit`.
    pub(super) fn newer(&self, seen: &mut u64, limit: Duration) -> Option<SourceFrame> {
        let mut slot = self.slot.lock().unwrap();
        if slot.0 == *seen {
            slot = self.ready.wait_timeout(slot, limit).unwrap().0;
        }
        if slot.0 == *seen {
            return None;
        }
        *seen = slot.0;
        slot.1.clone()
    }
}

/// The newest frame, for the encoder thread.
#[derive(Default)]
pub(super) struct Latest {
    slot: Mutex<(Option<SourceFrame>, bool)>,
    ready: Condvar,
    /// The rotation of the newest frame (or of the panel's picture), for the
    /// input.
    rotation: AtomicI32,
    /// A frame has arrived.
    seen: AtomicBool,
}

impl Latest {
    /// Replaces whatever frame was waiting.
    pub(super) fn put(&self, frame: SourceFrame) {
        self.rotation.store(frame.rotation, Ordering::Relaxed);
        self.seen.store(true, Ordering::Relaxed);
        self.slot.lock().unwrap().0 = Some(frame);
        self.ready.notify_one();
    }

    /// The engine's quarter turns as the panel shows them, for pictures
    /// that do not come through here.
    pub(super) fn set_rotation(&self, rotation: i32) {
        self.rotation.store(rotation, Ordering::Relaxed);
        self.seen.store(true, Ordering::Relaxed);
    }

    /// The engine's quarter turns in the newest frame, once there is one.
    pub(super) fn rotation(&self) -> Option<i32> {
        self.seen
            .load(Ordering::Relaxed)
            .then(|| self.rotation.load(Ordering::Relaxed))
    }

    /// Forgets the frame waiting, which may be old.
    pub(super) fn clear(&self) {
        self.slot.lock().unwrap().0 = None;
    }

    /// Wakes the encoder for good.
    pub(super) fn close(&self) {
        self.slot.lock().unwrap().1 = true;
        self.ready.notify_all();
    }

    /// The next frame, waiting at most `limit`; `Err` once closed.
    pub(super) fn take(&self, limit: Duration) -> Result<Option<SourceFrame>, ()> {
        let mut slot = self.slot.lock().unwrap();
        if slot.1 {
            return Err(());
        }
        if slot.0.is_none() {
            slot = self.ready.wait_timeout(slot, limit).unwrap().0;
        }
        if slot.1 {
            return Err(());
        }
        Ok(slot.0.take())
    }
}

/// The box the engine fits the picture into for a target `height` (the
/// short side): a square whose side is the long side of a 16:9 picture of
/// that height, never more than the screen's own long side.
pub(super) fn request_box(height: u32, native: Option<[u32; 2]>) -> [u32; 2] {
    let long = height.saturating_mul(16) / 9;
    let long = native.map_or(long, |[w, h]| long.min(w.max(h)));
    [long, long]
}

/// The screen in its natural position (rotation 0), in pixels: one
/// full-size picture tells it, turned back by its rotation.
pub(super) async fn natural_size(engine: &EngineLink) -> Result<[u32; 2], String> {
    let (channel, token) = engine.connect().await?;
    let mut client = Grpc::new(channel).max_decoding_message_size(256 * 1024 * 1024);
    let mut last = String::new();
    for _ in 0..20 {
        client.ready().await.map_err(|e| e.to_string())?;
        let reply: Result<tonic::Response<StampedFrame>, _> = client
            .unary(
                authorized(
                    Format {
                        format: 1,
                        ..Default::default()
                    },
                    &token,
                ),
                PathAndQuery::from_static(
                    "/android.emulation.control.EmulatorController/getScreenshot",
                ),
                ProstCodec::default(),
            )
            .await;
        match reply.map(|r| r.into_inner().format) {
            Ok(Some(format)) if format.width > 0 && format.height > 0 => {
                let rotation = format.rotation.map_or(0, |r| r.value);
                return Ok(natural([format.width, format.height], rotation));
            }
            Ok(_) => last = "no picture".into(),
            // The screen may be off for a moment.
            Err(status) => last = status.message().to_owned(),
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    Err(last)
}

/// A picture of `size` shown at `rotation`, turned back to rotation 0.
pub(super) fn natural(size: [u32; 2], rotation: i32) -> [u32; 2] {
    if rotation % 2 != 0 {
        [size[1], size[0]]
    } else {
        size
    }
}

/// A region that shows no sign of the engine's writes after this many
/// announced frames over at least this long is given up for good.
const UNWRITTEN_SPAN: Duration = Duration::from_secs(2);
/// So is a region without a picture this long after the first frame was
/// announced through it (a still screen announces few frames).
const FIRST_PICTURE: Duration = Duration::from_secs(3);

/// Follows `size` (the box of [`request_box`]) and keeps `latest` filled
/// while `active` says so, until either is dropped or the engine ends the
/// stream.
pub(super) async fn run(
    engine: EngineLink,
    mut size: watch::Receiver<[u32; 2]>,
    mut active: watch::Receiver<bool>,
    latest: Arc<Latest>,
) -> Result<(), String> {
    let (channel, token) = engine.connect().await?;
    let mut video = Grpc::new(channel).max_decoding_message_size(64 * 1024 * 1024);
    // Cleared for good once the engine leaves a region alone.
    let mut shared = shared_frames::DEFAULT;
    loop {
        if !*active.borrow_and_update() {
            tokio::select! {
                changed = active.changed() => if changed.is_err() { return Ok(()) },
                changed = size.changed() => if changed.is_err() { return Ok(()) },
            }
            continue;
        }
        let [width, height] = *size.borrow_and_update();
        // The engine fits the picture into the box, so a region of the box
        // holds every frame.
        let mut region = shared
            .then(|| SharedFrames::create(width as usize * height as usize * 4).ok())
            .flatten();
        video.ready().await.map_err(|e| e.to_string())?;
        // Set by the first frame announced through the region.
        let mut give_up_at: Option<tokio::time::Instant> = None;
        let stream = video
            .server_streaming(
                authorized(
                    Format {
                        format: 1,
                        width,
                        height,
                        transport: region.as_ref().map(|region| Transport {
                            channel: shared_frames::MMAP,
                            handle: region.handle().to_owned(),
                        }),
                        ..Default::default()
                    },
                    &token,
                ),
                PathAndQuery::from_static(
                    "/android.emulation.control.EmulatorController/streamScreenshot",
                ),
                ProstCodec::<Format, StampedFrame>::default(),
            )
            .await;
        let mut frames = match stream {
            Ok(stream) => stream.into_inner(),
            // The engine may refuse the region: the same request again,
            // inside the messages.
            Err(_) if region.is_some() => {
                shared = false;
                continue;
            }
            Err(status) => return Err(status.to_string()),
        };
        loop {
            tokio::select! {
                changed = size.changed() => {
                    if changed.is_err() {
                        return Ok(());
                    }
                    break;
                }
                changed = active.changed() => {
                    if changed.is_err() {
                        return Ok(());
                    }
                    break;
                }
                () = tokio::time::sleep_until(give_up_at.unwrap_or_else(tokio::time::Instant::now)),
                    if give_up_at.is_some() =>
                {
                    // The same request again, inside the messages.
                    shared = false;
                    break;
                }
                message = frames.message() => {
                    let mut frame = match message {
                        Ok(Some(frame)) => frame,
                        Ok(None) => return Err("the engine ended the frame stream".into()),
                        Err(_) if region.as_ref().is_some_and(|r| !r.written()) => {
                            shared = false;
                            break;
                        }
                        Err(status) => return Err(status.to_string()),
                    };
                    let Some(format) = frame.format.clone() else { continue };
                    let len = (format.width as usize)
                        .checked_mul(format.height as usize)
                        .and_then(|p| p.checked_mul(4));
                    let mapped = format
                        .transport
                        .as_ref()
                        .is_some_and(|t| t.channel == shared_frames::MMAP);
                    if let (Some(shared_region), true, true, Some(len)) =
                        (region.as_mut(), mapped, frame.pixels.is_empty(), len)
                    {
                        if !shared_region.written() && give_up_at.is_none() {
                            give_up_at = Some(tokio::time::Instant::now() + FIRST_PICTURE);
                        }
                        match shared_region.copy(len) {
                            Ok(pixels) => frame.pixels = pixels,
                            Err(_) => {
                                // The same request again, inside the messages.
                                shared = false;
                                break;
                            }
                        }
                        if shared_region.ignored(shared_frames::UNWRITTEN_FRAMES, UNWRITTEN_SPAN) {
                            shared = false;
                            break;
                        }
                        if !shared_region.written() {
                            continue;
                        }
                        give_up_at = None;
                    }
                    let complete = len == Some(frame.pixels.len());
                    if !complete || format.width == 0 {
                        continue;
                    }
                    let received_us = unix_us();
                    latest.put(SourceFrame {
                        width: format.width,
                        height: format.height,
                        rotation: format.rotation.map_or(0, |r| r.value),
                        pixels: frame.pixels,
                        // An engine without timestamps: the arrival stands in.
                        timestamp_us: if frame.timestamp_us == 0 {
                            received_us
                        } else {
                            frame.timestamp_us
                        },
                        seq: frame.seq,
                        received_us,
                    });
                }
            }
        }
        drop(frames);
        region.take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(n: u32) -> SourceFrame {
        SourceFrame {
            width: 2,
            height: 2,
            rotation: 0,
            pixels: Bytes::from(vec![0; 16]),
            timestamp_us: n as u64,
            seq: n,
            received_us: 0,
        }
    }

    #[test]
    fn the_newest_frame_wins() {
        let latest = Latest::default();
        latest.put(frame(1));
        latest.put(frame(2));
        let taken = latest.take(Duration::ZERO).unwrap().unwrap();
        assert_eq!(taken.seq, 2);
        assert!(latest.take(Duration::from_millis(1)).unwrap().is_none());
        latest.close();
        assert!(latest.take(Duration::from_secs(1)).is_err());
    }

    #[test]
    fn every_session_sees_the_panels_newest_complete_frame() {
        let frames = PanelFrames::default();
        assert!(!frames.flowing());
        let format = |width, height| Format {
            format: 1,
            width,
            height,
            ..Default::default()
        };
        // Pixels that do not fill the picture are not a frame.
        frames.offer(Some(&format(2, 2)), &Bytes::from(vec![0; 15]));
        assert!(!frames.flowing());
        frames.offer(Some(&format(2, 2)), &Bytes::from(vec![1; 16]));
        frames.offer(Some(&format(2, 1)), &Bytes::from(vec![2; 8]));
        assert!(frames.flowing());
        let (mut first, mut second) = (0, 0);
        let taken = frames.newer(&mut first, Duration::ZERO).unwrap();
        assert_eq!((taken.width, taken.height, taken.pixels[0]), (2, 1, 2));
        assert!(frames.newer(&mut first, Duration::from_millis(1)).is_none());
        assert_eq!(
            frames.newer(&mut second, Duration::ZERO).unwrap().pixels[0],
            2
        );
    }

    #[test]
    fn odd_rotations_swap_the_sides() {
        assert_eq!(natural([1600, 900], 0), [1600, 900]);
        assert_eq!(natural([1600, 900], 1), [900, 1600]);
        assert_eq!(natural([1600, 900], 2), [1600, 900]);
        assert_eq!(natural([1600, 900], 3), [900, 1600]);
    }

    #[test]
    fn the_box_follows_the_short_side_and_never_grows_the_screen() {
        assert_eq!(request_box(720, Some([1600, 900])), [1280, 1280]);
        assert_eq!(request_box(1080, Some([1600, 900])), [1600, 1600]);
        assert_eq!(request_box(720, Some([1080, 1920])), [1280, 1280]);
        assert_eq!(request_box(1080, None), [1920, 1920]);
    }
}
