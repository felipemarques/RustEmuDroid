//! The pictures a remote session sends: a subscription to the engine's frame
//! stream of its own, at the size the session's quality asks for. The local
//! panel's subscription is not touched. Only the newest frame is kept: the
//! encoder takes whatever is newest when it is ready for the next one.
use super::engine::EngineLink;
use crate::display::engine_rpc::{Format, StampedFrame, authorized};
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
pub(super) struct SourceFrame {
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

/// The newest frame, for the encoder thread.
#[derive(Default)]
pub(super) struct Latest {
    slot: Mutex<(Option<SourceFrame>, bool)>,
    ready: Condvar,
    /// The rotation of the newest frame, for the input.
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

    /// The engine's quarter turns in the newest frame, once there is one.
    pub(super) fn rotation(&self) -> Option<i32> {
        self.seen
            .load(Ordering::Relaxed)
            .then(|| self.rotation.load(Ordering::Relaxed))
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

/// Follows `size` (the box of [`request_box`]) and keeps `latest` filled
/// until `size` is dropped or the engine ends the stream.
pub(super) async fn run(
    engine: EngineLink,
    mut size: watch::Receiver<[u32; 2]>,
    latest: Arc<Latest>,
) -> Result<(), String> {
    let (channel, token) = engine.connect().await?;
    let mut video = Grpc::new(channel).max_decoding_message_size(64 * 1024 * 1024);
    loop {
        let [width, height] = *size.borrow_and_update();
        video.ready().await.map_err(|e| e.to_string())?;
        let mut frames = video
            .server_streaming(
                authorized(
                    Format {
                        format: 1,
                        width,
                        height,
                        ..Default::default()
                    },
                    &token,
                ),
                PathAndQuery::from_static(
                    "/android.emulation.control.EmulatorController/streamScreenshot",
                ),
                ProstCodec::<Format, StampedFrame>::default(),
            )
            .await
            .map_err(|e| e.to_string())?
            .into_inner();
        loop {
            tokio::select! {
                changed = size.changed() => {
                    if changed.is_err() {
                        return Ok(());
                    }
                    break;
                }
                message = frames.message() => {
                    let Some(frame) = message.map_err(|e| e.to_string())? else {
                        return Err("the engine ended the frame stream".into());
                    };
                    let Some(format) = frame.format else { continue };
                    let complete = (format.width as usize)
                        .checked_mul(format.height as usize)
                        .and_then(|p| p.checked_mul(4))
                        == Some(frame.pixels.len());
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
