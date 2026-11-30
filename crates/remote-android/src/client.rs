//! The connection to a computer: pairing or a paired computer's
//! certificate, the signaling, the media session, and the picture and sound
//! handed to the phone's decoders. The network runs on a thread of its own;
//! the picture is decoded on another, in order.
use crate::store::{self, SavedHost};
use remote_core::{
    clock::{ClockOffset, unix_us},
    identity::{Fingerprint, safety_number},
    pairing::PairLink,
    proto::{
        self, Body, FrameStamp, Hello, Join, Message, PROTOCOL, Ping, Quality, RefusedReason, Sdp,
        Signal, SignalBody, Stats,
    },
    session::{Command, Session, SessionEvent, Socket, local_address_towards},
    signaling, stamp,
    stats::{Percentiles, Rate},
};
use serde::Serialize;
use std::{
    net::SocketAddr,
    path::PathBuf,
    sync::{Arc, Mutex, mpsc as std_mpsc},
    thread,
    time::{Duration, Instant},
};
use tokio::sync::mpsc;

/// Where to connect.
#[derive(Clone, Debug)]
pub enum Target {
    /// A pairing link: the first connection to that computer.
    Pair(PairLink),
    /// A computer this phone is paired with.
    Saved {
        address: SocketAddr,
        fingerprint: Fingerprint,
    },
}

impl Target {
    fn address(&self) -> SocketAddr {
        match self {
            Self::Pair(link) => link.address,
            Self::Saved { address, .. } => *address,
        }
    }

    fn fingerprint(&self) -> Fingerprint {
        match self {
            Self::Pair(link) => link.fingerprint,
            Self::Saved { fingerprint, .. } => *fingerprint,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Connecting,
    Connected,
    Refused(RefusedReason),
    Failed(String),
    /// The computer ended the session.
    Closed,
}

/// What the connection's threads and the app share.
pub struct Shared {
    pub state: State,
    pub host_name: String,
    pub can_control: bool,
    pub safety_number: String,
    /// The picture as the decoder gives it.
    pub width: u32,
    pub height: u32,
    /// The decoder in use.
    pub decoder: String,
    pub host_encoder: String,
    pub keyframes: u64,
    /// Pictures lost and repaired by a keyframe, and how long the last
    /// repair took from the first broken picture.
    pub repairs: u64,
    pub last_repair: Option<Duration>,
    pub audio_played: u64,
    pub audio_dropped: u64,
    /// Host clock minus this clock.
    pub offset_us: Option<i64>,
    pub rtt_ms: Option<f32>,
    pub fps: f32,
    pub bitrate_bps: u64,
    pub longest_gap: Option<Duration>,
    /// Pictures shown with their latency known.
    pub measured: u64,
    latency: Percentiles,
    frames: Rate,
    bits: Rate,
}

impl Default for Shared {
    fn default() -> Self {
        Self {
            state: State::Connecting,
            host_name: String::new(),
            can_control: false,
            safety_number: String::new(),
            width: 0,
            height: 0,
            decoder: String::new(),
            host_encoder: String::new(),
            keyframes: 0,
            repairs: 0,
            last_repair: None,
            audio_played: 0,
            audio_dropped: 0,
            offset_us: None,
            rtt_ms: None,
            fps: 0.0,
            bitrate_bps: 0,
            longest_gap: None,
            measured: 0,
            latency: Percentiles::new(600),
            frames: Rate::new(Duration::from_secs(10)),
            bits: Rate::new(Duration::from_secs(1)),
        }
    }
}

impl Shared {
    /// A picture went to the screen: counts it and, with its stamp, its
    /// latency from the engine's timestamp.
    pub fn shown(&mut self, stamp: Option<&FrameStamp>) {
        self.frames.add(Instant::now(), 1);
        let (Some(stamp), Some(offset)) = (stamp, self.offset_us) else {
            return;
        };
        let now = (unix_us() as i128 + offset as i128).max(0) as u64;
        let Some(latency) = now.checked_sub(stamp.timestamp_us) else {
            return;
        };
        // A clock that has not settled yet gives nonsense.
        if latency < 10_000_000 {
            self.latency.add(latency);
            self.measured += 1;
        }
    }

    pub fn latency_ms(&self, fraction: f64) -> Option<f32> {
        self.latency.at(fraction).map(|us| us as f32 / 1000.0)
    }
}

/// What the app reads now and then, as JSON.
#[derive(Serialize)]
pub struct Status<'a> {
    pub state: &'a str,
    /// Why the computer refused: `not_paired`, `pairing_failed`,
    /// `too_many_attempts`, `protocol`, `busy` or `revoked`.
    pub reason: Option<&'a str>,
    pub error: Option<&'a str>,
    pub host_name: &'a str,
    pub can_control: bool,
    pub safety_number: &'a str,
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    pub kbps: u64,
    pub latency_p50_ms: Option<f32>,
    pub latency_p95_ms: Option<f32>,
    pub rtt_ms: Option<f32>,
    pub longest_gap_ms: Option<u128>,
    pub keyframes: u64,
    pub repairs: u64,
    pub audio_played: u64,
    pub audio_dropped: u64,
    pub decoder: &'a str,
    pub host_encoder: &'a str,
}

pub fn reason_code(reason: RefusedReason) -> &'static str {
    match reason {
        RefusedReason::NotPaired => "not_paired",
        RefusedReason::PairingFailed => "pairing_failed",
        RefusedReason::TooManyAttempts => "too_many_attempts",
        RefusedReason::Protocol => "protocol",
        RefusedReason::Busy => "busy",
        RefusedReason::Revoked => "revoked",
    }
}

impl Shared {
    pub fn status_json(&self) -> String {
        let (state, reason, error) = match &self.state {
            State::Connecting => ("connecting", None, None),
            State::Connected => ("connected", None, None),
            State::Refused(reason) => ("refused", Some(reason_code(*reason)), None),
            State::Failed(error) => ("failed", None, Some(error.as_str())),
            State::Closed => ("closed", None, None),
        };
        serde_json::to_string(&Status {
            state,
            reason,
            error,
            host_name: &self.host_name,
            can_control: self.can_control,
            safety_number: &self.safety_number,
            width: self.width,
            height: self.height,
            fps: self.fps,
            kbps: self.bitrate_bps / 1000,
            latency_p50_ms: self.latency_ms(0.5),
            latency_p95_ms: self.latency_ms(0.95),
            rtt_ms: self.rtt_ms,
            longest_gap_ms: self.longest_gap.map(|gap| gap.as_millis()),
            keyframes: self.keyframes,
            repairs: self.repairs,
            audio_played: self.audio_played,
            audio_dropped: self.audio_dropped,
            decoder: &self.decoder,
            host_encoder: &self.host_encoder,
        })
        .unwrap_or_default()
    }
}

/// Shows compressed pictures: the phone's hardware decoder drawing on the
/// app's surface. Made and used on the decoding thread.
pub trait VideoSink {
    /// One access unit in Annex B form, `keyframe` when it starts a new
    /// sequence. An error makes the client ask for a keyframe.
    fn frame(
        &mut self,
        data: &[u8],
        keyframe: bool,
        stamp: Option<FrameStamp>,
    ) -> Result<(), String>;
    /// Nothing new arrived: hand out what is decoded.
    fn idle(&mut self);
    /// The decoder was reset (for instance the surface came back) and needs
    /// a keyframe before it can show anything.
    fn wants_keyframe(&mut self) -> bool;
}

/// Plays compressed sound packets.
pub trait AudioSink {
    /// One 10 ms packet; `contiguous` is false after a lost one. Returns the
    /// packets played and dropped so far.
    fn packet(&mut self, data: &[u8], contiguous: bool) -> (u64, u64);
}

pub type OpenVideo = Box<dyn FnOnce(Arc<Mutex<Shared>>) -> Box<dyn VideoSink> + Send>;
pub type OpenAudio = Box<dyn FnOnce() -> Result<Box<dyn AudioSink>, String> + Send>;

#[derive(Clone)]
pub struct Options {
    /// The app's private folder.
    pub directory: PathBuf,
    pub name: String,
    pub quality: Quality,
}

enum ClientCommand {
    Send(Body),
    Close,
}

/// A connection to a computer. Dropping it ends the session.
pub struct Client {
    commands: mpsc::UnboundedSender<ClientCommand>,
    pub shared: Arc<Mutex<Shared>>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Client {
    pub fn connect(
        target: Target,
        options: Options,
        open_video: OpenVideo,
        open_audio: OpenAudio,
    ) -> Self {
        let (commands, receiver) = mpsc::unbounded_channel();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let thread = {
            let shared = shared.clone();
            thread::Builder::new()
                .name("remote client".into())
                .spawn(move || {
                    let result = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .map_err(|e| e.to_string())
                        .and_then(|runtime| {
                            runtime.block_on(run(
                                target,
                                options,
                                shared.clone(),
                                receiver,
                                open_video,
                                open_audio,
                            ))
                        });
                    let mut shared = shared.lock().unwrap();
                    match result {
                        Err(error) => shared.state = State::Failed(error),
                        Ok(()) if shared.state == State::Connected => shared.state = State::Closed,
                        Ok(()) => {}
                    }
                })
                .ok()
        };
        Self {
            commands,
            shared,
            thread,
        }
    }

    /// Sends a message; input is dropped while the computer does not let
    /// this phone control Android.
    pub fn send(&self, body: Body) {
        let _ = self.commands.send(ClientCommand::Send(body));
    }

    pub fn status_json(&self) -> String {
        self.shared.lock().unwrap().status_json()
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.commands.send(ClientCommand::Close);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Time the computer has for each step of the signaling.
const STEP: Duration = Duration::from_secs(10);

fn refused(shared: &Mutex<Shared>, reason: i32) {
    shared.lock().unwrap().state =
        State::Refused(RefusedReason::try_from(reason).unwrap_or(RefusedReason::NotPaired));
}

async fn run(
    target: Target,
    options: Options,
    shared: Arc<Mutex<Shared>>,
    mut commands: mpsc::UnboundedReceiver<ClientCommand>,
    open_video: OpenVideo,
    open_audio: OpenAudio,
) -> Result<(), String> {
    let identity = store::identity(&options.directory, &options.name).map_err(|e| e.to_string())?;
    let address = target.address();
    let host = target.fingerprint();
    let mut connection = signaling::connect(&identity, address, host)
        .await
        .map_err(|e| e.to_string())?;
    let secret = match &target {
        Target::Pair(link) => Some(link.secret.to_vec()),
        Target::Saved { .. } => None,
    };
    connection
        .send(&Signal::new(SignalBody::Join(Join {
            protocol: PROTOCOL,
            name: options.name.clone(),
            secret,
        })))
        .await
        .map_err(|e| e.to_string())?;
    let welcome = match connection.recv_within(STEP).await {
        Ok(Signal {
            body: Some(SignalBody::Welcome(welcome)),
        }) => welcome,
        Ok(Signal {
            body: Some(SignalBody::Refused(refusal)),
        }) => {
            refused(&shared, refusal.reason);
            return Ok(());
        }
        Ok(_) => return Err("the computer sent something unexpected".into()),
        Err(error) => return Err(error.to_string()),
    };
    let host_name = store::clean_name(&welcome.host_name);
    let _ = store::save_host(
        &options.directory,
        SavedHost {
            name: host_name.clone(),
            address: address.to_string(),
            fingerprint: host.to_hex(),
            last_used: store::unix_now(),
        },
    );
    {
        let mut shared = shared.lock().unwrap();
        shared.host_name = host_name;
        shared.can_control = welcome.can_control;
        shared.safety_number = safety_number(&host, &identity.fingerprint());
    }
    let offer = match connection.recv_within(STEP).await {
        Ok(Signal {
            body: Some(SignalBody::Offer(Sdp { sdp })),
        }) => sdp,
        Ok(_) => return Err("the computer sent no offer".into()),
        Err(error) => return Err(error.to_string()),
    };
    let local = local_address_towards(address).map_err(|e| e.to_string())?;
    let socket = Socket::bind(local).map_err(|e| e.to_string())?;
    let (session, answer) =
        Session::answer(socket.local_addr(), &offer, Instant::now()).map_err(|e| e.to_string())?;
    connection
        .send(&Signal::new(SignalBody::Answer(Sdp { sdp: answer })))
        .await
        .map_err(|e| e.to_string())?;
    let (session_commands, session_rx) = mpsc::unbounded_channel();
    let (events_tx, mut events) = mpsc::unbounded_channel();
    let media = session
        .spawn(socket, session_rx, events_tx)
        .map_err(|e| e.to_string())?;
    let (frames, frames_rx) = std_mpsc::channel::<Incoming>();
    let decoder = {
        let (shared, keyframes) = (shared.clone(), session_commands.clone());
        thread::Builder::new()
            .name("remote decoder".into())
            .spawn(move || decode(frames_rx, shared, keyframes, open_video))
            .map_err(|e| e.to_string())?
    };
    let send = |body: Body| {
        let _ = session_commands.send(Command::Data(Message::new(body).to_bytes()));
    };
    let mut clock = ClockOffset::default();
    let mut ping = tokio::time::interval(Duration::from_millis(250));
    let mut report = tokio::time::interval(Duration::from_secs(1));
    let mut next_ping = 0u64;
    let mut open_audio = Some(open_audio);
    let mut audio: Option<Box<dyn AudioSink>> = None;
    let mut media_ended = false;
    let outcome = loop {
        tokio::select! {
            event = events.recv() => {
                let Some(event) = event else { break Ok(()) };
                match event {
                    SessionEvent::Closed => {
                        media_ended = true;
                        break Ok(());
                    }
                    SessionEvent::Connected => shared.lock().unwrap().state = State::Connected,
                    SessionEvent::ChannelOpen => {
                        send(Body::Hello(Hello {
                            protocol: PROTOCOL,
                            name: options.name.clone(),
                            can_control: false,
                        }));
                        send(Body::Quality(options.quality.clone()));
                    }
                    SessionEvent::Video(frame) => {
                        shared.lock().unwrap().bits.add(Instant::now(), frame.data.len() as u64 * 8);
                        if frames.send(Incoming { data: frame.data, contiguous: frame.contiguous }).is_err() {
                            break Err("the decoder stopped".into());
                        }
                    }
                    SessionEvent::Audio { data, contiguous } => {
                        if let Some(open) = open_audio.take() {
                            audio = open().ok();
                        }
                        if let Some(audio) = &mut audio {
                            let (played, dropped) = audio.packet(&data, contiguous);
                            let mut shared = shared.lock().unwrap();
                            shared.audio_played = played;
                            shared.audio_dropped = dropped;
                        }
                    }
                    SessionEvent::Data(bytes) => {
                        let Ok(Message { body: Some(body) }) = Message::from_bytes(&bytes) else { continue };
                        match body {
                            Body::Hello(hello) => shared.lock().unwrap().can_control = hello.can_control,
                            Body::Pong(pong) => {
                                clock.add(pong.ping_sent_us, pong.answered_us, unix_us());
                                let mut shared = shared.lock().unwrap();
                                shared.offset_us = clock.offset_us();
                                shared.rtt_ms = clock.last_rtt_us().map(|us| us as f32 / 1000.0);
                            }
                            Body::Ping(ping) => send(Body::Pong(proto::Pong {
                                id: ping.id,
                                ping_sent_us: ping.sent_us,
                                answered_us: unix_us(),
                            })),
                            Body::Stats(stats) => shared.lock().unwrap().host_encoder = stats.encoder,
                            _ => {}
                        }
                    }
                    SessionEvent::Network { .. } | SessionEvent::KeyframeRequested | SessionEvent::Estimate(_) => {}
                }
            }
            command = commands.recv() => match command {
                None | Some(ClientCommand::Close) => break Ok(()),
                Some(ClientCommand::Send(body)) => {
                    let allowed = shared.lock().unwrap().can_control
                        || !matches!(body, Body::Touch(_) | Body::Key(_) | Body::Text(_) | Body::Wheel(_) | Body::Gamepad(_));
                    if allowed {
                        send(body);
                    }
                }
            },
            signal = connection.recv() => match signal {
                Ok(Signal { body: Some(SignalBody::Refused(refusal)) }) => {
                    refused(&shared, refusal.reason);
                    break Ok(());
                }
                Ok(Signal { body: Some(SignalBody::Bye(_)) }) | Err(_) => {
                    shared.lock().unwrap().state = State::Closed;
                    break Ok(());
                }
                Ok(_) => {}
            },
            _ = ping.tick() => {
                next_ping += 1;
                send(Body::Ping(Ping { id: next_ping, sent_us: unix_us() }));
            }
            _ = report.tick() => {
                let stats = {
                    let mut shared = shared.lock().unwrap();
                    let now = Instant::now();
                    shared.fps = shared.frames.per_second(now) as f32;
                    shared.bitrate_bps = shared.bits.per_second(now) as u64;
                    shared.longest_gap = shared.frames.longest_gap(now);
                    Stats {
                        width: shared.width,
                        height: shared.height,
                        fps_centi: (shared.fps * 100.0) as u32,
                        bitrate_kbps: (shared.bitrate_bps / 1000) as u32,
                        encoder: String::new(),
                        latency_p50_us: shared.latency.at(0.5).unwrap_or(0) as u32,
                        latency_p95_us: shared.latency.at(0.95).unwrap_or(0) as u32,
                        rtt_us: clock.last_rtt_us().unwrap_or(0) as u32,
                    }
                };
                send(Body::Stats(stats));
            }
        }
    };
    // The media session ended first: the computer tells why on the
    // signaling channel (goodbye, or this phone was removed).
    if media_ended && shared.lock().unwrap().state == State::Connected {
        match connection.recv_within(Duration::from_millis(1500)).await {
            Ok(Signal {
                body: Some(SignalBody::Refused(refusal)),
            }) => refused(&shared, refusal.reason),
            _ => shared.lock().unwrap().state = State::Closed,
        }
    }
    let _ = connection
        .send(&Signal::new(SignalBody::Bye(proto::Bye {})))
        .await;
    connection.close().await;
    let _ = session_commands.send(Command::Close);
    let _ = tokio::time::timeout(
        Duration::from_secs(2),
        tokio::task::spawn_blocking(move || media.join()),
    )
    .await;
    drop(frames);
    let _ = tokio::task::spawn_blocking(move || decoder.join()).await;
    outcome
}

/// A compressed picture on its way to the decoding thread.
struct Incoming {
    data: Vec<u8>,
    contiguous: bool,
}

/// How often the decoder is asked for finished pictures while nothing new
/// arrives.
const IDLE: Duration = Duration::from_millis(3);
/// The least time between two keyframe requests.
const ASK_GAP: Duration = Duration::from_millis(400);

fn decode(
    frames: std_mpsc::Receiver<Incoming>,
    shared: Arc<Mutex<Shared>>,
    session: mpsc::UnboundedSender<Command>,
    open: OpenVideo,
) {
    let mut sink = open(shared.clone());
    // After a loss, pictures are dropped until a keyframe repairs them.
    let mut broken = false;
    let mut broken_since = None::<Instant>;
    let mut asked = None::<Instant>;
    loop {
        let frame = match frames.recv_timeout(IDLE) {
            Ok(frame) => frame,
            Err(std_mpsc::RecvTimeoutError::Timeout) => {
                sink.idle();
                if sink.wants_keyframe() {
                    broken = true;
                }
                if broken && asked.is_none_or(|at| at.elapsed() > ASK_GAP) {
                    let _ = session.send(Command::RequestKeyframe);
                    asked = Some(Instant::now());
                }
                continue;
            }
            Err(std_mpsc::RecvTimeoutError::Disconnected) => break,
        };
        let keyframe = remote_core::codec::is_keyframe(&frame.data);
        if sink.wants_keyframe() || (!frame.contiguous && !keyframe) {
            broken = true;
        }
        if broken && broken_since.is_none() {
            broken_since = Some(Instant::now());
        }
        if keyframe {
            broken = false;
            if let Some(since) = broken_since.take() {
                let mut shared = shared.lock().unwrap();
                shared.repairs += 1;
                shared.last_repair = Some(since.elapsed());
            }
        }
        if broken {
            if asked.is_none_or(|at| at.elapsed() > ASK_GAP) {
                let _ = session.send(Command::RequestKeyframe);
                asked = Some(Instant::now());
            }
            continue;
        }
        if keyframe {
            shared.lock().unwrap().keyframes += 1;
        }
        let stamp = stamp::find(&frame.data);
        if sink.frame(&frame.data, keyframe, stamp).is_err() {
            broken = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_says_what_the_app_shows() {
        let mut shared = Shared::default();
        let status: serde_json::Value = serde_json::from_str(&shared.status_json()).unwrap();
        assert_eq!(status["state"], "connecting");
        assert!(status["reason"].is_null());
        shared.state = State::Refused(RefusedReason::Revoked);
        shared.host_name = "Living room".into();
        let status: serde_json::Value = serde_json::from_str(&shared.status_json()).unwrap();
        assert_eq!(status["state"], "refused");
        assert_eq!(status["reason"], "revoked");
        assert_eq!(status["host_name"], "Living room");
        shared.state = State::Failed("no route".into());
        let status: serde_json::Value = serde_json::from_str(&shared.status_json()).unwrap();
        assert_eq!(status["error"], "no route");
    }

    #[test]
    fn a_shown_picture_counts_its_latency_once_the_clock_is_known() {
        let mut shared = Shared::default();
        let stamp = FrameStamp {
            timestamp_us: unix_us() - 30_000,
            ..Default::default()
        };
        shared.shown(Some(&stamp));
        assert_eq!(shared.measured, 0);
        shared.offset_us = Some(0);
        shared.shown(Some(&stamp));
        assert_eq!(shared.measured, 1);
        let latency = shared.latency_ms(0.5).unwrap();
        assert!((30.0..1000.0).contains(&latency), "{latency}");
        // A stamp from a clock far away is not a latency.
        shared.shown(Some(&FrameStamp {
            timestamp_us: 1,
            ..Default::default()
        }));
        assert_eq!(shared.measured, 1);
    }

    #[test]
    fn refusals_have_codes_for_the_app() {
        for (reason, code) in [
            (RefusedReason::NotPaired, "not_paired"),
            (RefusedReason::PairingFailed, "pairing_failed"),
            (RefusedReason::TooManyAttempts, "too_many_attempts"),
            (RefusedReason::Protocol, "protocol"),
            (RefusedReason::Busy, "busy"),
            (RefusedReason::Revoked, "revoked"),
        ] {
            assert_eq!(reason_code(reason), code);
        }
    }
}
