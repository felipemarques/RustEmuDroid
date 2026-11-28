//! The encoder thread of a session: takes the newest frame, compresses it,
//! stamps it and hands it to the media session. A frame that arrives while
//! the encoder is busy replaces the one waiting, so a slow encoder lowers
//! the frame rate instead of adding delay.
use super::source::{Latest, SourceFrame};
use remote_core::{
    clock::unix_us,
    codec::{EncodedFrame, Encoder, EncoderChoice, EncoderConfig, RawFrame},
    proto::FrameStamp,
    rate::KeyframePolicy,
    session::Command,
    stamp,
};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::mpsc;

/// What the session changes while the thread runs.
#[derive(Default)]
pub(super) struct Controls {
    pub bitrate_bps: AtomicU32,
    pub fps: AtomicU32,
    pub keyframe: AtomicBool,
}

/// What the thread reports.
#[derive(Clone, Debug, Default)]
pub(super) struct Report {
    pub width: u32,
    pub height: u32,
    pub encoder: String,
    pub frames: u64,
    pub bytes: u64,
    pub keyframes: u64,
    /// Time spent in the encoder for the last frame.
    pub last_encode: Duration,
    pub error: Option<String>,
}

/// Opens an encoder for a stream.
pub(crate) type OpenEncoder = Arc<
    dyn Fn(EncoderChoice, EncoderConfig) -> Result<Box<dyn Encoder>, remote_core::codec::CodecError>
        + Send
        + Sync,
>;

/// Runs until `latest` is closed or the session's command channel is gone.
pub(super) fn run(
    latest: Arc<Latest>,
    controls: Arc<Controls>,
    report: Arc<Mutex<Report>>,
    session: mpsc::UnboundedSender<Command>,
    choice: EncoderChoice,
    open: OpenEncoder,
) {
    let mut encoder: Option<(Box<dyn Encoder>, [u32; 2], u32)> = None;
    let mut policy = KeyframePolicy::default();
    let mut last_frame: Option<Instant> = None;
    loop {
        let frame = match latest.take(Duration::from_millis(200)) {
            Err(()) => return,
            Ok(None) => {
                if session.is_closed() {
                    return;
                }
                continue;
            }
            Ok(Some(frame)) => frame,
        };
        if controls.keyframe.swap(false, Ordering::Relaxed) {
            policy.request();
        }
        let fps = controls.fps.load(Ordering::Relaxed).clamp(1, 240);
        let now = Instant::now();
        // Frames faster than the target rate are skipped (with a little room
        // for the engine's jitter).
        if let Some(last) = last_frame
            && now.duration_since(last) < Duration::from_secs_f64(0.85 / fps as f64)
            && !policy.pending()
        {
            continue;
        }
        let bitrate = controls.bitrate_bps.load(Ordering::Relaxed).max(100_000);
        let size = [frame.width, frame.height];
        if encoder
            .as_ref()
            .is_none_or(|(_, s, f)| *s != size || *f != fps)
        {
            let config = EncoderConfig {
                width: frame.width,
                height: frame.height,
                fps,
                bitrate_bps: bitrate,
                keyframe_interval: policy.period,
            };
            match open(choice, config) {
                Ok(opened) => {
                    let mut report = report.lock().unwrap();
                    report.encoder = opened.describe();
                    report.width = frame.width;
                    report.height = frame.height;
                    report.error = None;
                    encoder = Some((opened, size, fps));
                    // A new stream starts with a keyframe.
                    policy = KeyframePolicy::default();
                }
                Err(error) => {
                    report.lock().unwrap().error = Some(error.to_string());
                    std::thread::sleep(Duration::from_millis(500));
                    continue;
                }
            }
        }
        let (encoder, _, _) = encoder.as_mut().unwrap();
        let _ = encoder.set_bitrate(bitrate);
        let keyframe = policy.due(now);
        let started = Instant::now();
        let raw = RawFrame {
            width: frame.width,
            height: frame.height,
            rgba: &frame.pixels,
            timestamp_us: frame.timestamp_us,
        };
        let encoded = match encoder.encode(&raw, keyframe) {
            Ok(encoded) => encoded,
            Err(error) => {
                report.lock().unwrap().error = Some(error.to_string());
                continue;
            }
        };
        last_frame = Some(now);
        let spent = started.elapsed();
        for unit in encoded {
            if unit.keyframe {
                policy.sent(Instant::now());
            }
            let mut report = report.lock().unwrap();
            report.frames += 1;
            report.bytes += unit.data.len() as u64;
            report.keyframes += unit.keyframe as u64;
            report.last_encode = spent;
            drop(report);
            if session.send(stamped(unit, &frame)).is_err() {
                return;
            }
        }
    }
}

/// The 90 kHz RTP time of an engine timestamp.
pub(super) fn rtp_time(timestamp_us: u64) -> u64 {
    timestamp_us.wrapping_mul(9) / 100
}

fn stamped(unit: EncodedFrame, frame: &SourceFrame) -> Command {
    // The frame the unit carries; normally the one just given.
    let timestamp_us = if unit.timestamp_us != 0 {
        unit.timestamp_us
    } else {
        frame.timestamp_us
    };
    let rtp = rtp_time(timestamp_us);
    let stamp = FrameStamp {
        rtp_ts: rtp as u32,
        timestamp_us,
        seq: frame.seq,
        received_us: frame.received_us,
        sent_us: unix_us(),
        keyframe: unit.keyframe,
    };
    Command::Video {
        data: stamp::insert(&unit.data, &stamp),
        rtp_time: rtp,
        captured: Instant::now(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use prost::bytes::Bytes;
    use remote_core::codec::CodecError;

    /// An encoder that writes the frame's first byte into a fake slice.
    struct Counting;

    impl Encoder for Counting {
        fn encode(
            &mut self,
            frame: &RawFrame,
            keyframe: bool,
        ) -> Result<Vec<EncodedFrame>, CodecError> {
            Ok(vec![EncodedFrame {
                data: vec![
                    0,
                    0,
                    0,
                    1,
                    if keyframe { 0x65 } else { 0x41 },
                    frame.rgba[0] | 1,
                ],
                keyframe,
                timestamp_us: frame.timestamp_us,
            }])
        }
        fn set_bitrate(&mut self, _: u32) -> Result<(), CodecError> {
            Ok(())
        }
        fn describe(&self) -> String {
            "test".into()
        }
        fn is_hardware(&self) -> bool {
            false
        }
    }

    fn open(_: EncoderChoice, _: EncoderConfig) -> Result<Box<dyn Encoder>, CodecError> {
        Ok(Box::new(Counting))
    }

    fn frame(n: u8, timestamp_us: u64) -> SourceFrame {
        SourceFrame {
            width: 2,
            height: 2,
            rotation: 0,
            pixels: Bytes::from(vec![n; 16]),
            timestamp_us,
            seq: n as u32,
            received_us: timestamp_us + 1000,
        }
    }

    #[test]
    fn frames_are_stamped_and_the_first_is_a_keyframe() {
        let latest = Arc::new(Latest::default());
        let controls = Arc::new(Controls::default());
        controls.fps.store(60, Ordering::Relaxed);
        controls.bitrate_bps.store(1_000_000, Ordering::Relaxed);
        let report = Arc::new(Mutex::new(Report::default()));
        let (tx, mut rx) = mpsc::unbounded_channel();
        let thread = {
            let (latest, controls, report) = (latest.clone(), controls.clone(), report.clone());
            std::thread::spawn(move || {
                run(
                    latest,
                    controls,
                    report,
                    tx,
                    EncoderChoice::Auto,
                    Arc::new(open),
                )
            })
        };
        latest.put(frame(3, 1_000_000));
        let Some(Command::Video { data, rtp_time, .. }) = rx.blocking_recv() else {
            panic!()
        };
        assert_eq!(rtp_time, 90_000);
        let stamp = stamp::find(&data).unwrap();
        assert!(stamp.keyframe);
        assert_eq!((stamp.timestamp_us, stamp.seq), (1_000_000, 3));
        assert_eq!(stamp.received_us, 1_001_000);
        assert!(remote_core::codec::is_keyframe(&data));
        std::thread::sleep(Duration::from_millis(20));
        latest.put(frame(4, 1_016_000));
        let Some(Command::Video { data, .. }) = rx.blocking_recv() else {
            panic!()
        };
        assert!(!stamp::find(&data).unwrap().keyframe);
        // Asked for: the next frame is a keyframe once the gap allows.
        controls.keyframe.store(true, Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(420));
        latest.put(frame(5, 1_500_000));
        let Some(Command::Video { data, .. }) = rx.blocking_recv() else {
            panic!()
        };
        assert!(stamp::find(&data).unwrap().keyframe);
        assert_eq!(report.lock().unwrap().keyframes, 2);
        assert_eq!(report.lock().unwrap().encoder, "test");
        latest.close();
        thread.join().unwrap();
    }
}
