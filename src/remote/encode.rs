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
//!   compositor to the encoder. The client's own windows, dialogs, menus and
//!   tooltips stay on this computer: while one is over the picture (and for
//!   [`super::COVER_CLEAR`] after), the pictures come from the sources below,
//!   at the size the window's had, so the remote device sees and touches
//!   Android only. The controls' key hints are part of the play picture and
//!   stay.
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
    /// The box the engine fits its frames into (see `source::request_box`).
    #[cfg_attr(
        not(windows),
        expect(dead_code, reason = "only the Windows window capture holds the box")
    )]
    pub engine_box: watch::Sender<[u32; 2]>,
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
#[cfg(windows)]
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
    // While the client's own windows cover the panel's: the size its
    // pictures have, which the other sources keep.
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut hold: Option<[u32; 2]> = None;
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
                    if hold.take().is_some() {
                        release_box(&pictures.engine_box, &controls);
                    }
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
                window::Step::Covered(size) => {
                    // Before the engine's stream starts: its frames come at
                    // the size the window's pictures have.
                    if hold != Some(size) {
                        hold = Some(size);
                        hold_box(&pictures.engine_box, size);
                    }
                }
                window::Step::Unavailable => {
                    if hold.take().is_some() {
                        release_box(&pictures.engine_box, &controls);
                    }
                }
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
            // Kept while the client's windows cover the panel's: the stream
            // goes back to the window with a keyframe and without waiting
            // for a new encoder.
            #[cfg(windows)]
            if hold.is_none() {
                window.forget_encoder();
            }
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
        let frame = match hold {
            Some(size) => held(frame, size),
            None => frame,
        };
        // Under the client's windows the window's encoder, still open, takes
        // these frames: opening another took 0.3 to 0.7 s on the test PC,
        // a freeze the remote device would see at every switch.
        #[cfg(windows)]
        if hold.is_some() {
            match window.encode_frame(&frame, &controls, &mut pacing, now) {
                Some(Ok(encoded)) => {
                    let spent = now.elapsed();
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
                    continue;
                }
                Some(Err(error)) => {
                    window.forget_encoder();
                    report.lock().unwrap().error = Some(error.to_string());
                }
                None => {}
            }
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
                    // The card may have no encoder left while the window's
                    // is kept: that one goes first.
                    #[cfg(windows)]
                    if window.forget_encoder() {
                        continue;
                    }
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
#[cfg(any(windows, test))]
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

/// Asks the engine for frames of `size` (the box it fits them into).
#[cfg_attr(not(windows), allow(dead_code))]
fn hold_box(engine_box: &watch::Sender<[u32; 2]>, size: [u32; 2]) {
    let side = size[0].max(size[1]);
    engine_box.send_if_modified(|current| {
        let changed = *current != [side, side];
        *current = [side, side];
        changed
    });
}

/// Gives the engine's box back to the session's quality.
#[cfg_attr(not(windows), allow(dead_code))]
fn release_box(engine_box: &watch::Sender<[u32; 2]>, controls: &Controls) {
    let side = controls.side.load(Ordering::Relaxed);
    if side > 0 {
        hold_box(engine_box, [side, side]);
    }
}

/// `frame` at `size`, the size the window's pictures had, when it shows the
/// same picture at another size (a size the engine rounded otherwise, or the
/// panel's own frames); a turned picture stays as it is.
fn held(frame: SourceFrame, size: [u32; 2]) -> SourceFrame {
    let [width, height] = [frame.width, frame.height];
    if [width, height] == size || width == 0 || height == 0 || size[0] == 0 || size[1] == 0 {
        return frame;
    }
    let ratio = |w: u32, h: u32| w as f64 / h as f64;
    if (ratio(width, height) / ratio(size[0], size[1]) - 1.0).abs() > 0.02 {
        return frame;
    }
    SourceFrame {
        width: size[0],
        height: size[1],
        pixels: resize(&frame.pixels, [width, height], size).into(),
        ..frame
    }
}

/// RGBA pixels of `from` scaled to `to`, bilinear.
fn resize(rgba: &[u8], from: [u32; 2], to: [u32; 2]) -> Vec<u8> {
    let [fw, fh] = [from[0] as usize, from[1] as usize];
    let [tw, th] = [to[0] as usize, to[1] as usize];
    let mut out = vec![0u8; tw * th * 4];
    // Where each target column or row samples the source: the two source
    // pixels and the weight of the second, in 256ths.
    let positions = |target: usize, source: usize| -> Vec<(usize, usize, u32)> {
        let scale = source as f64 / target as f64;
        (0..target)
            .map(|t| {
                let at = ((t as f64 + 0.5) * scale - 0.5).clamp(0.0, (source - 1) as f64);
                let low = at.floor() as usize;
                let high = (low + 1).min(source - 1);
                (low, high, ((at - low as f64) * 256.0) as u32)
            })
            .collect()
    };
    let mix = |a: u32, b: u32, w: u32| (a * (256 - w) + b * w) >> 8;
    let columns = positions(tw, fw);
    for (y, (top, bottom, wy)) in positions(th, fh).into_iter().enumerate() {
        let top = &rgba[top * fw * 4..(top + 1) * fw * 4];
        let bottom = &rgba[bottom * fw * 4..(bottom + 1) * fw * 4];
        let line = &mut out[y * tw * 4..(y + 1) * tw * 4];
        for (pixel, &(left, right, wx)) in line.chunks_exact_mut(4).zip(&columns) {
            for (c, value) in pixel.iter_mut().enumerate() {
                let sample = |row: &[u8], x: usize| row[x * 4 + c] as u32;
                let upper = mix(sample(top, left), sample(top, right), wx);
                let lower = mix(sample(bottom, left), sample(bottom, right), wx);
                *value = mix(upper, lower, wy) as u8;
            }
        }
    }
    out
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
        /// The client's own windows cover the panel's picture, whose
        /// pictures would be sent at this size: the engine's stream is used.
        Covered([u32; 2]),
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

    /// `timestamp_us`, or just after `last` when it is not later: the
    /// encoder's pictures keep their order whatever their source.
    fn next_time(last: &mut u64, timestamp_us: u64) -> u64 {
        *last = timestamp_us.max(*last + 1);
        *last
    }

    /// Why the window's pictures were not sent lately.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Away {
        /// They are.
        No,
        /// The client's own windows covered the panel's picture.
        Covered,
        /// Anything else (no picture in the panel, a minimised window, a
        /// failure).
        Other,
    }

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
        /// Until the window gives a new picture: why the stream comes from
        /// elsewhere.
        away: Away,
        /// The stream came from elsewhere since the window's last picture:
        /// the next one is a keyframe.
        resumed: bool,
        /// The encoder took frames of another source since the window's
        /// last picture.
        lent: bool,
        /// The time of the last picture given to the encoder.
        last_time: u64,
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
                away: Away::No,
                resumed: false,
                lent: false,
                last_time: 0,
            }
        }

        /// The next stream from the window starts with a new encoder;
        /// whether there was one.
        pub(super) fn forget_encoder(&mut self) -> bool {
            self.encoder.take().is_some()
        }

        fn give_up(&mut self, report: &Mutex<Report>, error: String) -> Step {
            report.lock().unwrap().error = Some(error);
            self.capture = None;
            self.encoder = None;
            self.retry_at = Some(Instant::now() + RETRY);
            self.away = Away::Other;
            self.resumed = true;
            Step::Unavailable
        }

        /// The window's pictures are not sent now (`step` says why). Those
        /// that came meanwhile may show the client's own windows, or be old
        /// by the time the window is used again: they are let go, and the
        /// window counts as giving pictures again only once a new one comes.
        fn away(&mut self, step: Step) -> Step {
            if let Some((capture, _, _)) = &mut self.capture {
                let _ = capture.next(Duration::ZERO);
            }
            self.away = match step {
                Step::Covered(_) => Away::Covered,
                _ => Away::Other,
            };
            self.resumed = true;
            step
        }

        /// Encodes `frame`, of another source, with the window's encoder
        /// when one of its size is open (none: there is none); the first
        /// after the window's own pictures is a keyframe.
        pub(super) fn encode_frame(
            &mut self,
            frame: &SourceFrame,
            controls: &Controls,
            pacing: &mut Pacing,
            now: Instant,
        ) -> Option<Result<Vec<EncodedFrame>, remote_core::codec::CodecError>> {
            let fps = target_fps(controls);
            let (encoder, size, open_fps, current) = self.encoder.as_mut()?;
            if *size != [frame.width, frame.height] || *open_fps != fps {
                return None;
            }
            let bitrate = target_bitrate(controls);
            let encoder: &mut dyn Encoder = match encoder {
                Gpu::Surface(encoder) => encoder,
                Gpu::Memory(encoder) => encoder.as_mut(),
            };
            if *current != bitrate && encoder.set_bitrate(bitrate).is_ok() {
                *current = bitrate;
            }
            if !std::mem::replace(&mut self.lent, true) {
                pacing.policy = KeyframePolicy::default();
            }
            let keyframe = pacing.policy.due(now);
            let timestamp_us = next_time(&mut self.last_time, frame.timestamp_us);
            let encoded = encoder.encode(
                &RawFrame {
                    width: frame.width,
                    height: frame.height,
                    rgba: &frame.pixels,
                    timestamp_us,
                },
                keyframe,
            );
            if encoded.is_ok() {
                pacing.sent(controls, now);
            }
            Some(encoded)
        }

        /// The size the window's pictures of `view` are sent at.
        fn size(view: &PanelView, controls: &Controls) -> [u32; 2] {
            let [left, top, right, bottom] = view.rect;
            let size = [(right - left).max(0) as u32, (bottom - top).max(0) as u32];
            fit(size, controls.side.load(Ordering::Relaxed))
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
                return self.away(Step::Unavailable);
            };
            latest.set_rotation(view.rotation);
            if !view.android_only(Instant::now()) {
                return self.away(Step::Covered(Self::size(&view, controls)));
            }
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
                return self.away(Step::Unavailable);
            }
            let picture = match capture.next(Duration::from_millis(50)) {
                Ok(Some(picture)) => picture,
                Ok(None) => {
                    if !self.pictured && started.elapsed() > FIRST_PICTURE {
                        return self.give_up(report, "the window gave no picture".into());
                    }
                    // Back from elsewhere, a still window may give no new
                    // picture for a while: the other source goes on, at the
                    // window's size after the client's windows covered it.
                    return match self.away {
                        Away::No if self.pictured => Step::Working,
                        Away::Covered => Step::Covered(Self::size(&view, controls)),
                        _ => Step::Unavailable,
                    };
                }
                Err(error) => return self.give_up(report, error.to_string()),
            };
            // The client's windows may have come over the picture while it
            // was awaited: then it is not sent.
            let view = match *panel.lock().unwrap() {
                Some(view) if view.android_only(Instant::now()) => view,
                Some(view) => {
                    drop(picture);
                    return self.away(Step::Covered(Self::size(&view, controls)));
                }
                None => {
                    drop(picture);
                    return self.away(Step::Unavailable);
                }
            };
            self.pictured = true;
            self.away = Away::No;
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
            if std::mem::take(&mut self.resumed) {
                pacing.policy = KeyframePolicy::default();
            }
            self.lent = false;
            let keyframe = pacing.policy.due(now);
            let started = Instant::now();
            let timestamp_us = next_time(&mut self.last_time, picture.time_us);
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
                        engine_box: watch::channel([0, 0]).0,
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
    fn under_the_client_windows_other_frames_keep_the_window_size() {
        // The panel's own frames, larger than the window's pictures were:
        // scaled to their size, colours kept.
        let mut big = frame(7, 1);
        big.width = 1600;
        big.height = 900;
        big.pixels = Bytes::from(
            (0..1600 * 900)
                .flat_map(|i| {
                    if i % 1600 < 800 {
                        [255, 0, 0, 255]
                    } else {
                        [0, 0, 255, 255]
                    }
                })
                .collect::<Vec<u8>>(),
        );
        let scaled = held(big.clone(), [1280, 720]);
        assert_eq!((scaled.width, scaled.height), (1280, 720));
        assert_eq!(scaled.pixels.len(), 1280 * 720 * 4);
        assert_eq!((scaled.seq, scaled.timestamp_us), (7, 1));
        let at = |x: usize, y: usize| &scaled.pixels[(y * 1280 + x) * 4..][..4];
        assert_eq!(at(10, 10), [255, 0, 0, 255]);
        assert_eq!(at(1270, 700), [0, 0, 255, 255]);
        // The same size, or a turned picture: as they are.
        assert_eq!(held(big.clone(), [1600, 900]).width, 1600);
        let turned = held(big, [720, 1280]);
        assert_eq!((turned.width, turned.height), (1600, 900));
    }

    #[test]
    fn the_engine_box_follows_the_window_size_and_goes_back() {
        let (engine_box, mut boxes) = watch::channel([1280, 1280]);
        let controls = Controls::default();
        controls.side.store(1280, Ordering::Relaxed);
        hold_box(&engine_box, [960, 540]);
        assert_eq!(*boxes.borrow_and_update(), [960, 960]);
        // A turned picture fits the same box: the engine's stream goes on.
        hold_box(&engine_box, [540, 960]);
        assert!(!boxes.has_changed().unwrap());
        release_box(&engine_box, &controls);
        assert_eq!(*boxes.borrow_and_update(), [1280, 1280]);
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
