//! The desktop client: connects to a host, shows its Android screen and
//! sends the person's touches and keys, mapped with the host's control
//! schemes. [`RemoteClient`] does the network and the decoding on a thread
//! of its own; [`RemoteView`] draws it in the panel.
use super::devices::{self, SavedHost};
use crate::{
    display::{key_name, mapping::Mapping},
    locale::Locale,
};
use eframe::egui::{self, ColorImage, Key, Pos2, Rect, TextureHandle, TextureOptions, Vec2};
use remote_core::{
    clock::{ClockOffset, unix_us},
    codec::{DecodedFrame, Decoder},
    identity::{Fingerprint, safety_number},
    pairing::PairLink,
    proto::{
        self, Body, Contact, FrameStamp, Hello, Join, KeyEvent, Message, PROTOCOL, Ping, Quality,
        RefusedReason, Scheme, Sdp, Signal, SignalBody, Stats,
    },
    session::{Command, Session, SessionEvent, Socket, local_address_towards},
    signaling, stamp,
    stats::{Percentiles, Rate},
};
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
pub(crate) enum Target {
    /// A pairing link: the first connection of this device to that host.
    Pair(PairLink),
    /// A host this device is paired with.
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
pub(crate) enum ClientState {
    Connecting,
    Connected,
    Refused(RefusedReason),
    Failed(String),
    /// The host ended the session.
    Closed,
}

/// The newest decoded picture.
pub(crate) struct Picture {
    pub frame: DecodedFrame,
    pub stamp: Option<FrameStamp>,
    /// This computer's Unix microseconds when it was decoded.
    pub decoded_us: u64,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ClientStats {
    pub fps: f32,
    pub bitrate_bps: u64,
    pub rtt_ms: Option<f32>,
    pub latency_p50_ms: Option<f32>,
    pub latency_p95_ms: Option<f32>,
    /// Frames shown with their latency known, over the session.
    pub measured: u64,
    /// The longest time without a new picture in the last 10 s.
    pub longest_gap: Option<Duration>,
    pub width: u32,
    pub height: u32,
    pub host_encoder: String,
}

/// What the client thread and the panel share.
pub(crate) struct Shared {
    pub state: ClientState,
    pub picture: Option<Picture>,
    /// The picture changed since the panel last took it.
    pub fresh: bool,
    pub host_name: String,
    pub can_control: bool,
    pub scheme: Option<Scheme>,
    pub safety_number: String,
    pub stats: ClientStats,
    /// Sound packets played, and dropped to keep the delay down.
    pub audio_played: u64,
    pub audio_dropped: u64,
    /// Keyframes decoded, and when the last one was.
    pub keyframes: u64,
    /// Pictures lost and repaired by a keyframe: how often, and how long the
    /// last repair took from the first broken picture.
    pub repairs: u64,
    pub last_repair: Option<Duration>,
    pub last_keyframe: Option<Instant>,
    /// Host clock minus this clock.
    pub offset_us: Option<i64>,
    /// Measurements: where the picture was drawn last, in physical pixels
    /// of the window's client area.
    pub shown_rect: Option<[i32; 4]>,
    latency: Percentiles,
    /// The stages of the latency: engine to host, the host's encoding and
    /// sending, the network and decoding, decoding to the screen.
    stages: [Percentiles; 4],
    frames: Rate,
    bits: Rate,
}

impl Shared {
    fn new() -> Self {
        Self {
            state: ClientState::Connecting,
            picture: None,
            fresh: false,
            host_name: String::new(),
            can_control: false,
            scheme: None,
            safety_number: String::new(),
            stats: ClientStats::default(),
            audio_played: 0,
            audio_dropped: 0,
            keyframes: 0,
            repairs: 0,
            last_repair: None,
            last_keyframe: None,
            offset_us: None,
            shown_rect: None,
            latency: Percentiles::new(600),
            stages: std::array::from_fn(|_| Percentiles::new(600)),
            frames: Rate::new(Duration::from_secs(10)),
            bits: Rate::new(Duration::from_secs(1)),
        }
    }

    /// The picture with `stamp`, decoded at `decoded_us`, is on the screen
    /// now: its latency from the engine's timestamp, in microseconds.
    pub(crate) fn presented(&mut self, stamp: &FrameStamp, decoded_us: u64) -> Option<u64> {
        let offset = self.offset_us?;
        let on_host = |local: u64| (local as i128 + offset as i128).max(0) as u64;
        let now = on_host(unix_us());
        let latency = now.checked_sub(stamp.timestamp_us)?;
        // A clock that has not settled yet gives nonsense; such values are dropped.
        if latency > 10_000_000 {
            return None;
        }
        self.latency.add(latency);
        let decoded = on_host(decoded_us);
        let stages = [
            stamp.received_us.saturating_sub(stamp.timestamp_us),
            stamp.sent_us.saturating_sub(stamp.received_us),
            decoded.saturating_sub(stamp.sent_us),
            now.saturating_sub(decoded),
        ];
        for (stage, value) in self.stages.iter_mut().zip(stages) {
            stage.add(value);
        }
        self.stats.measured += 1;
        Some(latency)
    }

    /// The medians of the latency's stages, milliseconds.
    pub(crate) fn stage_medians(&self) -> [f32; 4] {
        std::array::from_fn(|i| self.stages[i].at(0.5).unwrap_or(0) as f32 / 1000.0)
    }
}

enum ClientCommand {
    Send(Body),
    /// Asked for by the tests; the session asks by itself after a loss.
    #[cfg_attr(not(test), allow(dead_code))]
    Keyframe,
    Close,
}

pub(crate) type OpenDecoder = fn() -> Result<Box<dyn Decoder>, remote_core::codec::CodecError>;

/// A connection to a host.
pub(crate) struct RemoteClient {
    commands: mpsc::UnboundedSender<ClientCommand>,
    pub(crate) shared: Arc<Mutex<Shared>>,
    thread: Option<thread::JoinHandle<()>>,
}

#[derive(Clone)]
pub(crate) struct ClientOptions {
    /// `<state>/remote`.
    pub directory: PathBuf,
    pub name: String,
    pub quality: Quality,
}

impl RemoteClient {
    pub(crate) fn connect(
        target: Target,
        options: ClientOptions,
        repaint: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self::connect_with(target, options, repaint, remote_codec::open_decoder)
    }

    pub(crate) fn connect_with(
        target: Target,
        options: ClientOptions,
        repaint: Arc<dyn Fn() + Send + Sync>,
        open: OpenDecoder,
    ) -> Self {
        let (commands, receiver) = mpsc::unbounded_channel();
        let shared = Arc::new(Mutex::new(Shared::new()));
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
                                repaint.clone(),
                                open,
                            ))
                        });
                    let mut shared = shared.lock().unwrap();
                    match result {
                        Err(error) => shared.state = ClientState::Failed(error),
                        Ok(()) if shared.state == ClientState::Connected => {
                            shared.state = ClientState::Closed
                        }
                        Ok(()) => {}
                    }
                    drop(shared);
                    repaint();
                })
                .ok()
        };
        Self {
            commands,
            shared,
            thread,
        }
    }

    pub(crate) fn send(&self, body: Body) {
        let _ = self.commands.send(ClientCommand::Send(body));
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn request_keyframe(&self) {
        let _ = self.commands.send(ClientCommand::Keyframe);
    }

    pub(crate) fn state(&self) -> ClientState {
        self.shared.lock().unwrap().state.clone()
    }
}

impl Drop for RemoteClient {
    fn drop(&mut self) {
        let _ = self.commands.send(ClientCommand::Close);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

const STEP: Duration = Duration::from_secs(10);

async fn run(
    target: Target,
    options: ClientOptions,
    shared: Arc<Mutex<Shared>>,
    mut commands: mpsc::UnboundedReceiver<ClientCommand>,
    repaint: Arc<dyn Fn() + Send + Sync>,
    open: OpenDecoder,
) -> Result<(), String> {
    let identity =
        devices::identity(&options.directory, &options.name).map_err(|e| e.to_string())?;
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
            body: Some(SignalBody::Refused(refused)),
        }) => {
            let reason =
                RefusedReason::try_from(refused.reason).unwrap_or(RefusedReason::NotPaired);
            shared.lock().unwrap().state = ClientState::Refused(reason);
            return Ok(());
        }
        Ok(_) => return Err("the host sent something unexpected".into()),
        Err(error) => return Err(error.to_string()),
    };
    let _ = devices::save_host(
        &options.directory,
        SavedHost {
            name: devices::clean_name(&welcome.host_name),
            address: address.to_string(),
            fingerprint: host.to_hex(),
            last_used: devices::unix_now(),
        },
    );
    {
        let mut shared = shared.lock().unwrap();
        shared.host_name = devices::clean_name(&welcome.host_name);
        shared.can_control = welcome.can_control;
        shared.safety_number = safety_number(&host, &identity.fingerprint());
    }
    let offer = match connection.recv_within(STEP).await {
        Ok(Signal {
            body: Some(SignalBody::Offer(Sdp { sdp })),
        }) => sdp,
        Ok(_) => return Err("the host sent no offer".into()),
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
    // Decoding, in order, on a thread of its own.
    let (frames, frames_rx) = std_mpsc::channel::<Incoming>();
    let decoder = {
        let (shared, repaint, keyframes) =
            (shared.clone(), repaint.clone(), session_commands.clone());
        thread::Builder::new()
            .name("remote decoder".into())
            .spawn(move || decode(frames_rx, shared, repaint, keyframes, open))
            .map_err(|e| e.to_string())?
    };
    let send = |body: Body| {
        let _ = session_commands.send(Command::Data(Message::new(body).to_bytes()));
    };
    let mut clock = ClockOffset::default();
    let mut ping = tokio::time::interval(Duration::from_millis(250));
    let mut report = tokio::time::interval(Duration::from_secs(1));
    let mut next_ping = 0u64;
    let mut player: Option<super::sound::Player> = None;
    let mut player_failed = false;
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
                    SessionEvent::Connected => {
                        shared.lock().unwrap().state = ClientState::Connected;
                        repaint();
                    }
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
                        if player.is_none() && !player_failed {
                            player = super::sound::Player::start().ok();
                            player_failed = player.is_none();
                        }
                        if let Some(player) = &mut player {
                            player.play(&data, contiguous);
                            let mut shared = shared.lock().unwrap();
                            shared.audio_played = player.played;
                            shared.audio_dropped = player.dropped;
                        }
                    }
                    SessionEvent::Data(bytes) => {
                        let Ok(Message { body: Some(body) }) = Message::from_bytes(&bytes) else { continue };
                        match body {
                            Body::Hello(hello) => {
                                shared.lock().unwrap().can_control = hello.can_control;
                                repaint();
                            }
                            Body::Scheme(scheme) => {
                                shared.lock().unwrap().scheme = Some(scheme);
                                repaint();
                            }
                            Body::Pong(pong) => {
                                clock.add(pong.ping_sent_us, pong.answered_us, unix_us());
                                let mut shared = shared.lock().unwrap();
                                shared.offset_us = clock.offset_us();
                                shared.stats.rtt_ms = clock.last_rtt_us().map(|us| us as f32 / 1000.0);
                            }
                            Body::Ping(ping) => send(Body::Pong(proto::Pong {
                                id: ping.id,
                                ping_sent_us: ping.sent_us,
                                answered_us: unix_us(),
                            })),
                            Body::Stats(stats) => {
                                let mut shared = shared.lock().unwrap();
                                shared.stats.width = stats.width;
                                shared.stats.height = stats.height;
                                shared.stats.host_encoder = stats.encoder;
                            }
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
                Some(ClientCommand::Keyframe) => {
                    let _ = session_commands.send(Command::RequestKeyframe);
                }
            },
            signal = connection.recv() => match signal {
                Ok(Signal { body: Some(SignalBody::Refused(refused)) }) => {
                    let reason = RefusedReason::try_from(refused.reason).unwrap_or(RefusedReason::NotPaired);
                    shared.lock().unwrap().state = ClientState::Refused(reason);
                    break Ok(());
                }
                Ok(Signal { body: Some(SignalBody::Bye(_)) }) | Err(_) => {
                    shared.lock().unwrap().state = ClientState::Closed;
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
                    shared.stats.fps = (shared.frames.per_second(now)) as f32;
                    shared.stats.bitrate_bps = shared.bits.per_second(now) as u64;
                    shared.stats.longest_gap = shared.frames.longest_gap(now);
                    shared.stats.latency_p50_ms = shared.latency.at(0.5).map(|us| us as f32 / 1000.0);
                    shared.stats.latency_p95_ms = shared.latency.at(0.95).map(|us| us as f32 / 1000.0);
                    if std::env::var_os("RUSTEMUDROID_REMOTE_STATS").is_some() {
                        print_stats(&shared);
                    }
                    Stats {
                        width: shared.stats.width,
                        height: shared.stats.height,
                        fps_centi: (shared.stats.fps * 100.0) as u32,
                        bitrate_kbps: (shared.stats.bitrate_bps / 1000) as u32,
                        encoder: String::new(),
                        latency_p50_us: shared.latency.at(0.5).unwrap_or(0) as u32,
                        latency_p95_us: shared.latency.at(0.95).unwrap_or(0) as u32,
                        rtt_us: clock.last_rtt_us().unwrap_or(0) as u32,
                    }
                };
                send(Body::Stats(stats));
                repaint();
            }
        }
    };
    // The media session ended first: the host tells why on the signaling
    // channel (goodbye, or the device was removed).
    if media_ended && shared.lock().unwrap().state == ClientState::Connected {
        match connection.recv_within(Duration::from_millis(1500)).await {
            Ok(Signal {
                body: Some(SignalBody::Refused(refused)),
            }) => {
                let reason =
                    RefusedReason::try_from(refused.reason).unwrap_or(RefusedReason::NotPaired);
                shared.lock().unwrap().state = ClientState::Refused(reason);
            }
            _ => shared.lock().unwrap().state = ClientState::Closed,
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

/// One line per second for measurements.
fn print_stats(shared: &Shared) {
    let [grab, encode, transit, display] = shared.stage_medians();
    let stats = &shared.stats;
    println!(
        "remote_client fps={:.1} kbps={} p50_ms={:.1} p95_ms={:.1} gap_ms={} measured={} \
         grab_ms={grab:.1} encode_ms={encode:.1} transit_ms={transit:.1} display_ms={display:.1} \
         rtt_ms={:.2} size={}x{} keyframes={} repairs={} repair_ms={} audio_played={} audio_dropped={} \
         rect={}",
        stats.fps,
        stats.bitrate_bps / 1000,
        stats.latency_p50_ms.unwrap_or(0.0),
        stats.latency_p95_ms.unwrap_or(0.0),
        stats.longest_gap.map_or(0, |gap| gap.as_millis()),
        stats.measured,
        stats.rtt_ms.unwrap_or(0.0),
        stats.width,
        stats.height,
        shared.keyframes,
        shared.repairs,
        shared.last_repair.map_or(0, |d| d.as_millis()),
        shared.audio_played,
        shared.audio_dropped,
        shared
            .shown_rect
            .map_or("none".to_owned(), |[l, t, r, b]| format!("{l},{t},{r},{b}")),
    );
}

/// A compressed frame on its way to the decoder thread.
struct Incoming {
    data: Vec<u8>,
    contiguous: bool,
}

fn decode(
    frames: std_mpsc::Receiver<Incoming>,
    shared: Arc<Mutex<Shared>>,
    repaint: Arc<dyn Fn() + Send + Sync>,
    session: mpsc::UnboundedSender<Command>,
    open: OpenDecoder,
) {
    let mut decoder = match open() {
        Ok(decoder) => decoder,
        Err(error) => {
            shared.lock().unwrap().state = ClientState::Failed(error.to_string());
            repaint();
            return;
        }
    };
    // After a loss, frames are dropped until a keyframe repairs the picture.
    let mut broken = false;
    let mut broken_since = None::<Instant>;
    let mut asked = None::<Instant>;
    // Measurements: the decoded picture is written there now and then.
    let snapshot = std::env::var_os("RUSTEMUDROID_REMOTE_SNAPSHOT").map(PathBuf::from);
    // Measurements: frames are counted and timed but not decoded, so that a
    // client on the host's own computer costs it what a phone would.
    let discard = std::env::var_os("RUSTEMUDROID_REMOTE_DISCARD").is_some();
    let mut decoded = 0u64;
    while let Ok(frame) = frames.recv() {
        let keyframe = remote_core::codec::is_keyframe(&frame.data);
        if !frame.contiguous && !keyframe {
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
            if asked.is_none_or(|at| at.elapsed() > Duration::from_millis(400)) {
                let _ = session.send(Command::RequestKeyframe);
                asked = Some(Instant::now());
            }
            continue;
        }
        let stamp = stamp::find(&frame.data);
        if discard {
            let mut shared = shared.lock().unwrap();
            shared.frames.add(Instant::now(), 1);
            if keyframe {
                shared.keyframes += 1;
            }
            if let Some(stamp) = stamp {
                shared.presented(&stamp, unix_us());
            }
            continue;
        }
        match decoder.decode(&frame.data) {
            Ok(Some(picture)) => {
                decoded += 1;
                if let Some(path) = &snapshot
                    && decoded % 300 == 60
                {
                    write_snapshot(path, &picture);
                }
                let mut shared = shared.lock().unwrap();
                shared.frames.add(Instant::now(), 1);
                if keyframe {
                    shared.keyframes += 1;
                    shared.last_keyframe = Some(Instant::now());
                }
                shared.picture = Some(Picture {
                    frame: picture,
                    stamp,
                    decoded_us: unix_us(),
                });
                shared.fresh = true;
                drop(shared);
                repaint();
            }
            Ok(None) => {}
            Err(_) => {
                broken = true;
            }
        }
    }
}

/// Measurements: a decoded picture as a PNG file, replaced in one step.
fn write_snapshot(path: &std::path::Path, picture: &DecodedFrame) {
    let partial = path.with_extension("partial");
    let written = std::fs::File::create(&partial).ok().and_then(|file| {
        let mut encoder =
            png::Encoder::new(std::io::BufWriter::new(file), picture.width, picture.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&picture.rgba).ok()
    });
    if written.is_some() {
        let _ = std::fs::rename(&partial, path);
    }
}

/// The client in the panel.
pub(crate) struct RemoteView {
    client: RemoteClient,
    texture: Option<TextureHandle>,
    size: [usize; 2],
    mapping: Mapping,
    /// Where the host's control file is kept for the mapping.
    scheme_file: PathBuf,
    scheme: Option<Scheme>,
    /// The primary button holds this contact.
    pointer: Option<[f32; 2]>,
    held: Vec<String>,
    pub(crate) target: Target,
}

/// The contact id of the mouse when no control takes it.
const POINTER: u32 = 0;

impl RemoteView {
    pub(crate) fn open(target: Target, options: ClientOptions, ctx: &egui::Context) -> Self {
        let scheme_file = options
            .directory
            .join("schemes")
            .join(format!("{}.json", target.fingerprint().short_id()));
        let repaint = {
            let ctx = ctx.clone();
            Arc::new(move || ctx.request_repaint()) as Arc<dyn Fn() + Send + Sync>
        };
        Self {
            client: RemoteClient::connect(target.clone(), options, repaint),
            texture: None,
            size: [1, 1],
            mapping: Mapping::default(),
            scheme_file,
            scheme: None,
            pointer: None,
            held: vec![],
            target,
        }
    }

    pub(crate) fn state(&self) -> ClientState {
        self.client.state()
    }

    pub(crate) fn host_name(&self) -> String {
        self.client.shared.lock().unwrap().host_name.clone()
    }

    pub(crate) fn safety_number(&self) -> String {
        self.client.shared.lock().unwrap().safety_number.clone()
    }

    pub(crate) fn stats(&self) -> ClientStats {
        self.client.shared.lock().unwrap().stats.clone()
    }

    pub(crate) fn can_control(&self) -> bool {
        self.client.shared.lock().unwrap().can_control
    }

    fn take_picture(&mut self, ctx: &egui::Context) {
        let (picture, scheme) = {
            let mut shared = self.client.shared.lock().unwrap();
            let fresh = std::mem::take(&mut shared.fresh);
            let picture = fresh
                .then(|| {
                    shared.picture.as_ref().map(|p| {
                        (
                            p.frame.width as usize,
                            p.frame.height as usize,
                            p.frame.rgba.clone(),
                            p.stamp,
                            p.decoded_us,
                        )
                    })
                })
                .flatten();
            (picture, shared.scheme.clone())
        };
        if scheme != self.scheme
            && let Some(scheme) = &scheme
        {
            self.release();
            if !scheme.controls.is_empty()
                && devices::write_private(&self.scheme_file, scheme.controls.as_bytes()).is_ok()
            {
                self.mapping.load(self.scheme_file.clone());
            }
            self.mapping.select(scheme.package.as_deref());
            self.scheme = Some(scheme.clone());
        }
        let Some((width, height, rgba, stamp, decoded_us)) = picture else {
            return;
        };
        if rgba.len() != width * height * 4 || width == 0 {
            return;
        }
        let image = ColorImage::from_rgba_unmultiplied([width, height], &rgba);
        match &mut self.texture {
            Some(texture) => texture.set(image, TextureOptions::LINEAR),
            None => {
                self.texture = Some(ctx.load_texture("remote", image, TextureOptions::LINEAR));
            }
        }
        self.size = [width, height];
        if let Some(stamp) = stamp {
            self.client
                .shared
                .lock()
                .unwrap()
                .presented(&stamp, decoded_us);
        }
    }

    fn release(&mut self) {
        let mut contacts: Vec<Contact> = self.mapping.release().into_iter().map(contact).collect();
        if let Some(pos) = self.pointer.take() {
            contacts.push(Contact {
                id: POINTER,
                x: pos[0],
                y: pos[1],
                down: false,
            });
        }
        if !contacts.is_empty() {
            self.client.send(Body::Touch(proto::Touch { contacts }));
        }
        for key in std::mem::take(&mut self.held) {
            self.key(&key, KeyEvent::Up);
        }
    }

    fn key(&self, name: &str, event: KeyEvent) {
        self.client.send(Body::Key(proto::Key {
            key: name.to_owned(),
            event: event as i32,
        }));
    }

    /// Draws the host's screen into `ui`; `interactive` lets input through.
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, interactive: bool, locale: Locale) {
        self.take_picture(ui.ctx());
        let Some(texture) = &self.texture else {
            ui.centered_and_justified(|ui| {
                ui.spinner();
            });
            return;
        };
        let size = Vec2::new(self.size[0] as f32, self.size[1] as f32);
        let outer = ui.available_rect_before_wrap();
        let scale = (outer.width() / size.x).min(outer.height() / size.y);
        let rect = Rect::from_center_size(outer.center(), size * scale);
        ui.painter().image(
            texture.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            egui::Color32::WHITE,
        );
        {
            let scale = ui.ctx().pixels_per_point();
            let px = |v: f32| (v * scale).round() as i32;
            self.client.shared.lock().unwrap().shown_rect = Some([
                px(rect.left()),
                px(rect.top()),
                px(rect.right()),
                px(rect.bottom()),
            ]);
        }
        let (events, modifiers, focused) = ui.input(|i| (i.events.clone(), i.modifiers, i.focused));
        if !interactive || !focused || !self.can_control() {
            self.release();
            return;
        }
        let contacts: Vec<Contact> = self
            .mapping
            .frame(ui, rect, &events, modifiers, locale)
            .into_iter()
            .map(contact)
            .collect();
        let mut touches = contacts;
        for (key, pressed) in [
            ("Shift", modifiers.shift),
            ("Control", modifiers.ctrl),
            ("Alt", modifiers.alt),
        ] {
            let pressed = pressed && !self.mapping.captures_input(key);
            let held = self.held.iter().position(|k| k == key);
            if pressed && held.is_none() {
                self.key(key, KeyEvent::Down);
                self.held.push(key.into());
            } else if !pressed && let Some(i) = held {
                self.key(key, KeyEvent::Up);
                self.held.swap_remove(i);
            }
        }
        let normalized = |pos: Pos2| {
            [
                ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0),
                ((pos.y - rect.top()) / rect.height()).clamp(0.0, 1.0),
            ]
        };
        for event in &events {
            match event {
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    ..
                } if !self.mapping.captures_pointer(egui::PointerButton::Primary) => {
                    if *pressed && rect.contains(*pos) {
                        let point = normalized(*pos);
                        self.pointer = Some(point);
                        touches.push(Contact {
                            id: POINTER,
                            x: point[0],
                            y: point[1],
                            down: true,
                        });
                    } else if !*pressed && let Some(point) = self.pointer.take() {
                        touches.push(Contact {
                            id: POINTER,
                            x: point[0],
                            y: point[1],
                            down: false,
                        });
                    }
                }
                egui::Event::PointerMoved(pos) if self.pointer.is_some() => {
                    let point = normalized(*pos);
                    if Some(point) != self.pointer {
                        self.pointer = Some(point);
                        touches.push(Contact {
                            id: POINTER,
                            x: point[0],
                            y: point[1],
                            down: true,
                        });
                    }
                }
                egui::Event::PointerGone => {
                    if let Some(point) = self.pointer.take() {
                        touches.push(Contact {
                            id: POINTER,
                            x: point[0],
                            y: point[1],
                            down: false,
                        });
                    }
                }
                egui::Event::MouseWheel {
                    unit,
                    delta,
                    modifiers,
                } if !modifiers.any()
                    && self.pointer.is_none()
                    && !self.mapping.owns_wheel(*delta) =>
                {
                    let Some(pos) = ui
                        .input(|i| i.pointer.hover_pos())
                        .filter(|p| rect.contains(*p))
                    else {
                        continue;
                    };
                    // Fractions of the picture; a wheel turned away from the
                    // person shows what is above.
                    let fraction = |delta: f32, side: f32| match unit {
                        egui::MouseWheelUnit::Line => delta * 0.12,
                        egui::MouseWheelUnit::Point => delta / side.max(1.0),
                        egui::MouseWheelUnit::Page => delta,
                    };
                    let point = normalized(pos);
                    self.client.send(Body::Wheel(proto::Wheel {
                        dx: -fraction(delta.x, rect.width()),
                        dy: -fraction(delta.y, rect.height()),
                        x: point[0],
                        y: point[1],
                    }));
                }
                egui::Event::Key {
                    key,
                    pressed,
                    repeat: false,
                    ..
                } if !self.mapping.captures(*key) && *key != Key::F11 => {
                    if let Some(name) = key_name(*key) {
                        if *pressed {
                            if !self.held.contains(&name) {
                                self.key(&name, KeyEvent::Down);
                                self.held.push(name);
                            }
                        } else if let Some(i) = self.held.iter().position(|k| *k == name) {
                            self.held.swap_remove(i);
                            self.key(&name, KeyEvent::Up);
                        }
                    }
                }
                _ => {}
            }
        }
        // Distinct fingers of one moment travel together; a second phase of
        // the same finger starts a new message.
        let mut batch: Vec<Contact> = vec![];
        for contact in touches {
            if batch.iter().any(|c| c.id == contact.id) {
                self.client.send(Body::Touch(proto::Touch {
                    contacts: std::mem::take(&mut batch),
                }));
            }
            batch.push(contact);
        }
        if !batch.is_empty() {
            self.client
                .send(Body::Touch(proto::Touch { contacts: batch }));
        }
    }
}

impl Drop for RemoteView {
    fn drop(&mut self) {
        self.release();
    }
}

fn contact(contact: crate::display::mapping::Contact) -> Contact {
    Contact {
        id: (contact.id.max(0) as u32).min(super::inject::MAX_CONTACT),
        x: contact.pos[0],
        y: contact.pos[1],
        down: contact.down,
    }
}

/// Text for a refusal, in the person's language.
pub(crate) fn describe_refusal(reason: RefusedReason, locale: Locale) -> &'static str {
    match reason {
        RefusedReason::NotPaired => locale.pick(
            "Este aparelho não está pareado com esse PC. Gere um novo link de pareamento no PC.",
            "This device is not paired with that computer. Make a new pairing link on the computer.",
            "Este dispositivo no está emparejado con ese equipo. Genera un nuevo enlace de emparejamiento en el equipo.",
        ),
        RefusedReason::PairingFailed => locale.pick(
            "O link de pareamento já foi usado, expirou ou está errado.",
            "The pairing link was already used, has expired or is wrong.",
            "El enlace de emparejamiento ya se usó, caducó o no es correcto.",
        ),
        RefusedReason::TooManyAttempts => locale.pick(
            "Tentativas demais: o PC fechou o pareamento. Gere um novo link.",
            "Too many attempts: the computer closed pairing. Make a new link.",
            "Demasiados intentos: el equipo cerró el emparejamiento. Genera un nuevo enlace.",
        ),
        RefusedReason::Protocol => locale.pick(
            "O PC usa outra versão do RustEmuDroid. Atualize os dois.",
            "The computer runs another version of RustEmuDroid. Update both.",
            "El equipo usa otra versión de RustEmuDroid. Actualiza ambos.",
        ),
        RefusedReason::Busy => locale.pick(
            "O PC já está com o número máximo de sessões.",
            "The computer already has the most sessions it takes.",
            "El equipo ya tiene el número máximo de sesiones.",
        ),
        RefusedReason::Revoked => locale.pick(
            "O PC removeu este aparelho da lista de aparelhos pareados.",
            "The computer removed this device from its paired devices.",
            "El equipo quitó este dispositivo de su lista de dispositivos emparejados.",
        ),
    }
}
