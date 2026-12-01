//! The encoder thread of a session: takes the newest picture, compresses it,
//! stamps it and hands it to the media session. A picture that arrives while
//! the encoder is busy replaces the one waiting, so a slow encoder lowers
//! the frame rate instead of adding delay.
//!
//! Where the pictures come from:
//!
//! - On Windows, while the panel shows Android in a window that is not
//!   minimised, from that window as the compositor shows it (`window`): the
//!   remote device sees what the person at the computer sees, the engine does
//!   no work for it, and the picture stays on the graphics card from the
//!   compositor to the encoder.
//! - Otherwise from the frames the panel receives itself, while it copies
//!   the engine's frames (`source::PanelFrames`): still no work for the
//!   engine.
//! - Otherwise from the engine's frame stream (`source`), which runs only
//!   while it is needed.
use super::{
    PanelWatch,
    source::{Latest, PanelFrames, SourceFrame},
};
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
use tokio::sync::{mpsc, watch};

/// What the session changes while the thread runs.
#[derive(Default)]
pub(super) struct Controls {
    pub bitrate_bps: AtomicU32,
    pub fps: AtomicU32,
    pub keyframe: AtomicBool,
    /// The longest side a picture from the window may have (0: as shown).
    pub side: AtomicU32,
}

/// What the thread reports.
#[derive(Clone, Debug, Default)]
pub(super) struct Report {
    pub width: u32,
    pub height: u32,
    pub encoder: String,
    /// Where the pictures come from: "window" or "engine".
    pub source: &'static str,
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

/// Where the thread gets its pictures.
pub(super) struct Pictures {
    /// The engine's frames, while `subscribe` says so.
    pub latest: Arc<Latest>,
    pub subscribe: watch::Sender<bool>,
    /// The panel's window, when the host runs in the panel.
    pub panel: Option<PanelWatch>,
    /// The frames the panel receives, when the host runs in the panel.
    pub panel_frames: Option<Arc<PanelFrames>>,
}

/// A picture this much before its turn still counts as on time.
const EARLY: Duration = Duration::from_millis(2);

/// The pace of the stream and its keyframes, whatever the source.
///
/// The turns of the pictures follow a clock of the target rate, not the
/// time since the last picture: pictures that come faster than the target
/// (a 100 Hz screen, for 60 per second) are thinned to the target rate on
/// average, where a minimum gap between pictures would keep every second
/// one only.
struct Pacing {
    policy: KeyframePolicy,
    /// When the next picture is due.
    next: Option<Instant>,
}

impl Pacing {
    fn new() -> Self {
        Self {
            policy: KeyframePolicy::default(),
            next: None,
        }
    }

    /// Whether a picture arriving `now` is sent: one before its turn is
    /// skipped, unless a keyframe is waiting.
    fn due(&mut self, controls: &Controls, now: Instant) -> bool {
        if controls.keyframe.swap(false, Ordering::Relaxed) {
            self.policy.request();
        }
        self.policy.pending() || self.next.is_none_or(|next| now + EARLY >= next)
    }

    /// A picture arriving `now` was sent: the next turn is one interval
    /// after this one, or after `now` less half an interval when the
    /// pictures fell behind (no burst to catch up).
    fn sent(&mut self, controls: &Controls, now: Instant) {
        let interval = Duration::from_secs_f64(1.0 / target_fps(controls) as f64);
        let behind = now.checked_sub(interval / 2).unwrap_or(now);
        let base = self.next.map_or(now, |next| next.max(behind));
        self.next = Some(base + interval);
    }
}

/// How often the compositor copies the panel's window for a session: a
/// quarter faster than the stream's frame rate, and no faster, so that a
/// game drawing at 140 FPS costs the compositor 75 copies a second instead
/// of 140. A tenth faster left the pacing without a new picture too often
/// (54 to 58 FPS instead of 58 to 59 on the test PC); the game's own frame
/// rate did not tell the three settings apart beyond the boot-to-boot
/// spread. Measurements can set it in microseconds with
/// `RUSTEMUDROID_REMOTE_CAPTURE_US`.
fn capture_interval(controls: &Controls) -> Duration {
    if let Some(us) = std::env::var("RUSTEMUDROID_REMOTE_CAPTURE_US")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
    {
        return Duration::from_micros(us);
    }
    Duration::from_secs_f64(1.0 / (target_fps(controls) as f64 * 1.25))
}

fn target_fps(controls: &Controls) -> u32 {
    controls.fps.load(Ordering::Relaxed).clamp(1, 240)
}

fn target_bitrate(controls: &Controls) -> u32 {
    controls.bitrate_bps.load(Ordering::Relaxed).max(100_000)
}

/// The picture's numbers in its stamp.
#[derive(Clone, Copy)]
struct Origin {
    timestamp_us: u64,
    seq: u32,
    received_us: u64,
}

impl From<&SourceFrame> for Origin {
    fn from(frame: &SourceFrame) -> Self {
        Self {
            timestamp_us: frame.timestamp_us,
            seq: frame.seq,
            received_us: frame.received_us,
        }
    }
}

/// Hands what the encoder gave to the session; false once it is gone.
fn deliver(
    encoded: Vec<EncodedFrame>,
    origin: Origin,
    spent: Duration,
    pacing: &mut Pacing,
    report: &Mutex<Report>,
    session: &mpsc::UnboundedSender<Command>,
) -> bool {
    for unit in encoded {
        if unit.keyframe {
            pacing.policy.sent(Instant::now());
        }
        let mut report = report.lock().unwrap();
        report.frames += 1;
        report.bytes += unit.data.len() as u64;
        report.keyframes += unit.keyframe as u64;
        report.last_encode = spent;
        drop(report);
        if session.send(stamped(unit, origin)).is_err() {
            return false;
        }
    }
    true
}

/// Runs until the engine's frames are closed or the session's command
/// channel is gone.
pub(super) fn run(
    pictures: Pictures,
    controls: Arc<Controls>,
    report: Arc<Mutex<Report>>,
    session: mpsc::UnboundedSender<Command>,
    choice: EncoderChoice,
    open: OpenEncoder,
) {
    let latest = pictures.latest.clone();
    let mut encoder: Option<(Box<dyn Encoder>, [u32; 2], u32, u32)> = None;
    let mut pacing = Pacing::new();
    #[cfg(windows)]
    let mut window = window::WindowPath::new(choice);
    // Where the last pictures came from.
    let mut from_window = false;
    let mut source_said = false;
    let mut from_panel = false;
    let mut panel_seen = 0u64;
    loop {
        #[cfg(windows)]
        if let Some(panel) = &pictures.panel {
            match window.step(
                panel,
                &latest,
                &controls,
                &report,
                &session,
                &mut pacing,
                &open,
            ) {
                window::Step::Ended => return,
                window::Step::Working => {
                    if !from_window {
                        from_window = true;
                        source_said = true;
                        let _ = pictures.subscribe.send(false);
                        report.lock().unwrap().source = "window";
                        // The engine's stream starts again with a keyframe.
                        encoder = None;
                    }
                    continue;
                }
                window::Step::Unavailable => {}
            }
        }
        let panel_frames = pictures
            .panel_frames
            .as_ref()
            .filter(|frames| frames.flowing());
        if from_window || !source_said || panel_frames.is_some() != from_panel {
            // A frame of the engine's stream from before it was paused is old.
            if from_window || from_panel {
                latest.clear();
            }
            from_window = false;
            source_said = true;
            from_panel = panel_frames.is_some();
            let _ = pictures.subscribe.send(!from_panel);
            report.lock().unwrap().source = if from_panel { "panel" } else { "engine" };
            #[cfg(windows)]
            window.forget_encoder();
        }
        // With a window to go back to, it is looked at again soon.
        let wait = if pictures.panel.is_some() {
            Duration::from_millis(100)
        } else {
            Duration::from_millis(200)
        };
        let taken = match panel_frames {
            Some(frames) => Ok(frames.newer(&mut panel_seen, wait)),
            None => latest.take(wait),
        };
        let frame = match taken {
            Err(()) => return,
            Ok(None) => {
                if session.is_closed() {
                    return;
                }
                continue;
            }
            Ok(Some(frame)) => frame,
        };
        if from_panel {
            latest.set_rotation(frame.rotation);
        }
        let now = Instant::now();
        if !pacing.due(&controls, now) {
            continue;
        }
        let fps = target_fps(&controls);
        let bitrate = target_bitrate(&controls);
        let size = [frame.width, frame.height];
        if encoder
            .as_ref()
            .is_none_or(|(_, s, f, _)| *s != size || *f != fps)
        {
            let config = EncoderConfig {
                width: frame.width,
                height: frame.height,
                fps,
                bitrate_bps: bitrate,
                keyframe_interval: pacing.policy.period,
            };
            match open(choice, config) {
                Ok(opened) => {
                    let mut report = report.lock().unwrap();
                    report.encoder = opened.describe();
                    report.width = frame.width;
                    report.height = frame.height;
                    report.error = None;
                    encoder = Some((opened, size, fps, bitrate));
                    // A new stream starts with a keyframe.
                    pacing.policy = KeyframePolicy::default();
                }
                Err(error) => {
                    report.lock().unwrap().error = Some(error.to_string());
                    std::thread::sleep(Duration::from_millis(500));
                    continue;
                }
            }
        }
        let (encoder, _, _, current) = encoder.as_mut().unwrap();
        // Only a change goes to the encoder.
        if *current != bitrate && encoder.set_bitrate(bitrate).is_ok() {
            *current = bitrate;
        }
        let keyframe = pacing.policy.due(now);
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
        pacing.sent(&controls, now);
        let spent = started.elapsed();
        if !deliver(
            encoded,
            Origin::from(&frame),
            spent,
            &mut pacing,
            &report,
            &session,
        ) {
            return;
        }
    }
}

/// The size a picture of `size` is sent at: its longest side at most `side`
/// (0: no limit), both sides even and at least 16.
pub(super) fn fit(size: [u32; 2], side: u32) -> [u32; 2] {
    let long = size[0].max(size[1]).max(1);
    let scale = if side > 0 && long > side {
        side as f64 / long as f64
    } else {
        1.0
    };
    let even = |v: u32| ((v as f64 * scale).round() as u32).max(16) & !1;
    [even(size[0]), even(size[1])]
}

#[cfg(windows)]
mod window {
    //! Pictures from the panel's window, scaled and converted on the
    //! graphics card. The encoder of the card that shows the window takes
    //! them as textures; another encoder gets them through memory.
    use super::*;
    use crate::remote::PanelView;
    use remote_codec::{HardwareEncoder, capture::WindowCapture};

    pub(super) enum Step {
        /// The window gives pictures (or a picture was skipped).
        Working,
        /// No pictures from the window now: the engine's stream is used.
        Unavailable,
        /// The session is over.
        Ended,
    }

    enum Gpu {
        Surface(HardwareEncoder),
        Memory(Box<dyn Encoder>),
    }

    impl Gpu {
        fn describe(&self) -> String {
            match self {
                Self::Surface(encoder) => encoder.describe(),
                Self::Memory(encoder) => encoder.describe(),
            }
        }
    }

    /// A window that gave no picture this long after its capture started is
    /// taken for one that can not be captured, and tried again later.
    const FIRST_PICTURE: Duration = Duration::from_secs(2);
    const RETRY: Duration = Duration::from_secs(5);

    pub(super) struct WindowPath {
        choice: EncoderChoice,
        capture: Option<(WindowCapture, isize, Instant)>,
        /// Since a picture came from the current capture.
        pictured: bool,
        encoder: Option<(Gpu, [u32; 2], u32, u32)>,
        /// The encoder of the window's card takes textures.
        surfaces: bool,
        retry_at: Option<Instant>,
        seq: u32,
    }

    impl WindowPath {
        pub(super) fn new(choice: EncoderChoice) -> Self {
            Self {
                choice,
                capture: None,
                pictured: false,
                encoder: None,
                surfaces: choice != EncoderChoice::Software,
                retry_at: None,
                seq: 0,
            }
        }

        /// The next stream from the window starts with a new encoder.
        pub(super) fn forget_encoder(&mut self) {
            self.encoder = None;
        }

        fn give_up(&mut self, report: &Mutex<Report>, error: String) -> Step {
            report.lock().unwrap().error = Some(error);
            self.capture = None;
            self.encoder = None;
            self.retry_at = Some(Instant::now() + RETRY);
            Step::Unavailable
        }

        #[allow(clippy::too_many_arguments)]
        pub(super) fn step(
            &mut self,
            panel: &PanelWatch,
            latest: &Latest,
            controls: &Controls,
            report: &Mutex<Report>,
            session: &mpsc::UnboundedSender<Command>,
            pacing: &mut Pacing,
            open: &OpenEncoder,
        ) -> Step {
            if session.is_closed() {
                return Step::Ended;
            }
            let view: Option<PanelView> = *panel.lock().unwrap();
            let Some(view) = view else {
                return Step::Unavailable;
            };
            if self.retry_at.is_some_and(|at| Instant::now() < at) {
                return Step::Unavailable;
            }
            if self
                .capture
                .as_ref()
                .is_none_or(|(_, w, _)| *w != view.window)
            {
                self.encoder = None;
                match WindowCapture::start(view.window, capture_interval(controls)) {
                    Ok(capture) => {
                        self.capture = Some((capture, view.window, Instant::now()));
                        self.pictured = false;
                        self.retry_at = None;
                    }
                    Err(error) => return self.give_up(report, error.to_string()),
                }
            }
            let (capture, _, started) = self.capture.as_mut().unwrap();
            if capture.minimised() {
                return Step::Unavailable;
            }
            latest.set_rotation(view.rotation);
            let picture = match capture.next(Duration::from_millis(50)) {
                Ok(Some(picture)) => picture,
                Ok(None) => {
                    if !self.pictured && started.elapsed() > FIRST_PICTURE {
                        return self.give_up(report, "the window gave no picture".into());
                    }
                    return if self.pictured {
                        Step::Working
                    } else {
                        Step::Unavailable
                    };
                }
                Err(error) => return self.give_up(report, error.to_string()),
            };
            self.pictured = true;
            let received_us = unix_us();
            let now = Instant::now();
            if !pacing.due(controls, now) {
                return Step::Working;
            }
            // The panel's picture inside the window's.
            let origin = capture.client_origin().unwrap_or([0, 0]);
            let left = (view.rect[0] + origin[0]).max(0) as u32;
            let top = (view.rect[1] + origin[1]).max(0) as u32;
            let right = ((view.rect[2] + origin[0]).max(0) as u32).min(picture.content[0]);
            let bottom = ((view.rect[3] + origin[1]).max(0) as u32).min(picture.content[1]);
            if right < left + 16 || bottom < top + 16 {
                return Step::Unavailable;
            }
            let crop = [left, top, right - left, bottom - top];
            let size = fit([crop[2], crop[3]], controls.side.load(Ordering::Relaxed));
            let fps = target_fps(controls);
            let bitrate = target_bitrate(controls);
            if self
                .encoder
                .as_ref()
                .is_none_or(|(_, s, f, _)| *s != size || *f != fps)
            {
                self.encoder = None;
                let config = EncoderConfig {
                    width: size[0],
                    height: size[1],
                    fps,
                    bitrate_bps: bitrate,
                    keyframe_interval: pacing.policy.period,
                };
                let mut opened = None;
                if self.surfaces {
                    match HardwareEncoder::on_device(config, capture.device()) {
                        Ok(encoder) => opened = Some(Gpu::Surface(encoder)),
                        // Pictures go through memory from now on, to an
                        // encoder on another card or the software one.
                        Err(_) => self.surfaces = false,
                    }
                }
                if opened.is_none() {
                    match open(self.choice, config) {
                        Ok(encoder) => opened = Some(Gpu::Memory(encoder)),
                        Err(error) => return self.give_up(report, error.to_string()),
                    }
                }
                let opened = opened.unwrap();
                {
                    let mut report = report.lock().unwrap();
                    report.encoder = opened.describe();
                    report.width = size[0];
                    report.height = size[1];
                    report.error = None;
                }
                self.encoder = Some((opened, size, fps, bitrate));
                pacing.policy = KeyframePolicy::default();
            }
            let (encoder, _, _, current) = self.encoder.as_mut().unwrap();
            if *current != bitrate {
                let changed = match encoder {
                    Gpu::Surface(encoder) => encoder.set_bitrate(bitrate),
                    Gpu::Memory(encoder) => encoder.set_bitrate(bitrate),
                };
                if changed.is_ok() {
                    *current = bitrate;
                }
            }
            let keyframe = pacing.policy.due(now);
            let started = Instant::now();
            let timestamp_us = picture.time_us;
            let encoded = match encoder {
                Gpu::Surface(encoder) => {
                    let texture = match encoder.surface() {
                        Ok(Some(texture)) => texture,
                        // Every texture is still in the encoder: skipped.
                        Ok(None) => return Step::Working,
                        Err(error) => {
                            self.encoder = None;
                            self.surfaces = false;
                            report.lock().unwrap().error = Some(error.to_string());
                            return Step::Working;
                        }
                    };
                    if let Err(error) = capture.scale(&picture, crop, &texture) {
                        return self.give_up(report, error.to_string());
                    }
                    drop(picture);
                    encoder.encode_surface(texture, timestamp_us, keyframe)
                }
                Gpu::Memory(encoder) => {
                    let rgba = match capture.read(&picture, crop, size) {
                        Ok(rgba) => rgba,
                        Err(error) => return self.give_up(report, error.to_string()),
                    };
                    drop(picture);
                    encoder.encode(
                        &RawFrame {
                            width: size[0],
                            height: size[1],
                            rgba: &rgba,
                            timestamp_us,
                        },
                        keyframe,
                    )
                }
            };
            let encoded = match encoded {
                Ok(encoded) => encoded,
                Err(error) => {
                    self.encoder = None;
                    report.lock().unwrap().error = Some(error.to_string());
                    return Step::Working;
                }
            };
            pacing.sent(controls, now);
            self.seq = self.seq.wrapping_add(1);
            let origin = Origin {
                timestamp_us,
                seq: self.seq,
                received_us,
            };
            if !deliver(encoded, origin, started.elapsed(), pacing, report, session) {
                return Step::Ended;
            }
            Step::Working
        }
    }
}

/// The 90 kHz RTP time of an engine timestamp.
pub(super) fn rtp_time(timestamp_us: u64) -> u64 {
    timestamp_us.wrapping_mul(9) / 100
}

fn stamped(unit: EncodedFrame, origin: Origin) -> Command {
    // The picture the unit carries; normally the one just given.
    let timestamp_us = if unit.timestamp_us != 0 {
        unit.timestamp_us
    } else {
        origin.timestamp_us
    };
    let rtp = rtp_time(timestamp_us);
    let stamp = FrameStamp {
        rtp_ts: rtp as u32,
        timestamp_us,
        seq: origin.seq,
        received_us: origin.received_us,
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
            let (subscribe, subscribed) = watch::channel(false);
            std::thread::spawn(move || {
                let _subscribed = subscribed;
                run(
                    Pictures {
                        latest,
                        subscribe,
                        panel: None,
                        panel_frames: None,
                    },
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
        assert_eq!(report.lock().unwrap().source, "engine");
        latest.close();
        thread.join().unwrap();
    }

    #[test]
    fn pictures_every_10_ms_are_thinned_to_60_per_second() {
        let controls = Controls::default();
        controls.fps.store(60, Ordering::Relaxed);
        let mut pacing = Pacing::new();
        pacing.policy.sent(Instant::now());
        let start = Instant::now();
        let mut sent = 0;
        for n in 0..1000 {
            let now = start + Duration::from_millis(10 * n);
            if pacing.due(&controls, now) {
                pacing.sent(&controls, now);
                sent += 1;
            }
        }
        // 10 s of pictures at 100 per second.
        assert!((590..=610).contains(&sent), "{sent}");
        // After a pause, no burst: half an interval of slack, then the
        // pictures wait their turns again.
        let later = start + Duration::from_secs(20);
        assert!(pacing.due(&controls, later));
        pacing.sent(&controls, later);
        let soon = later + Duration::from_millis(10);
        assert!(pacing.due(&controls, soon));
        pacing.sent(&controls, soon);
        assert!(!pacing.due(&controls, later + Duration::from_millis(20)));
    }

    #[test]
    fn a_picture_is_sent_within_the_side_with_even_sides() {
        assert_eq!(fit([1600, 900], 1280), [1280, 720]);
        assert_eq!(fit([1601, 901], 0), [1600, 900]);
        assert_eq!(fit([900, 1600], 1280), [720, 1280]);
        // Never larger than shown.
        assert_eq!(fit([800, 450], 1920), [800, 450]);
        assert_eq!(fit([4, 4], 0), [16, 16]);
    }
}
