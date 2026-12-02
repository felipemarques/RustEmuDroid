//! The host's server: listens only on this computer's private network
//! addresses (never on all interfaces) and only while sharing is on, admits
//! paired devices or a new one that brings the pairing secret, and runs one
//! media session per admitted device.
use super::{
    HostCommand, HostOptions, HostStatus, PairingStatus, SessionStatus,
    devices::Devices,
    encode::{self, Controls, OpenEncoder, Pictures, Report},
    engine::EngineLink,
    inject::{self, Contacts},
    sound,
    source::{self, Latest},
};
use remote_core::{
    clock::unix_us,
    identity::{Identity, safety_number},
    pairing::PairingWindow,
    proto::{
        self, Body, Bye, Hello, Message, PROTOCOL, Pong, Refused, RefusedReason, Scheme, Sdp,
        Signal, SignalBody, Stats, Welcome,
    },
    rate::{Limits, RateControl, Target},
    session::{Command, Session, SessionEvent, Socket},
    signaling::{self, HostConnection, TlsAcceptor},
    stats::SessionStats,
};
use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::{mpsc, watch},
};

/// Sessions at once.
pub(super) const MAX_SESSIONS: usize = 4;
/// Time a client has for each step of the signaling.
const STEP: Duration = Duration::from_secs(10);

/// Whether `ip` belongs to a private network: IPv4 10/8, 172.16/12 and
/// 192.168/16, IPv6 unique local addresses (fc00::/7).
pub(crate) fn is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private(),
        IpAddr::V6(v6) => (v6.segments()[0] & 0xfe00) == 0xfc00,
    }
}

/// This computer's private network addresses.
pub(crate) fn private_addresses() -> Vec<IpAddr> {
    let mut addresses: Vec<IpAddr> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|interface| !interface.is_loopback())
        .map(|interface| interface.ip())
        .filter(|ip| is_private(*ip))
        .collect();
    addresses.sort();
    addresses.dedup();
    // The address of the interface the system routes the rest of the world
    // through comes first: the pairing link carries it, and virtual
    // adapters of local virtual machines are not the home network. Asking
    // for the route of a documentation address sends nothing.
    if let Ok(primary) = remote_core::session::local_address_towards("192.0.2.1:9".parse().unwrap())
        && let Some(index) = addresses.iter().position(|ip| *ip == primary.ip())
    {
        let primary = addresses.remove(index);
        addresses.insert(0, primary);
    }
    addresses
}

/// What one session shares with the server.
struct Live {
    control: mpsc::UnboundedSender<Control>,
    status: Arc<Mutex<SessionStatus>>,
    device_id: String,
}

enum Control {
    Disconnect,
    Revoked,
    CanControl(bool),
    Scheme(Scheme),
}

pub(super) struct Host {
    pub identity: Identity,
    pub tls: TlsAcceptor,
    pub devices: Devices,
    pub window: Option<PairingWindow>,
    pub options: HostOptions,
    pub engine: EngineLink,
    pub open: OpenEncoder,
    pub listening: Vec<SocketAddr>,
    pub scheme: Scheme,
    sessions: HashMap<u64, Live>,
    next_id: u64,
    /// The device file as last read.
    devices_modified: Option<SystemTime>,
    pub status: Arc<Mutex<HostStatus>>,
    pub repaint: Arc<dyn Fn() + Send + Sync>,
}

type Shared = Arc<Mutex<Host>>;

impl Host {
    pub(super) fn new(
        identity: Identity,
        devices: Devices,
        options: HostOptions,
        engine: EngineLink,
        open: OpenEncoder,
        status: Arc<Mutex<HostStatus>>,
        repaint: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<Self, String> {
        let tls = signaling::host_tls(&identity).map_err(|e| e.to_string())?;
        Ok(Self {
            identity,
            tls,
            devices,
            window: None,
            options,
            engine,
            open,
            listening: vec![],
            scheme: Scheme::default(),
            sessions: HashMap::new(),
            next_id: 1,
            devices_modified: None,
            status,
            repaint,
        })
    }

    /// Copies what the panel shows into the status.
    fn publish(&mut self) {
        // A device removed by another process (the command line) loses its
        // sessions too.
        let modified = self.devices.modified();
        if modified != self.devices_modified {
            self.devices.reload();
            self.devices_modified = modified;
            for live in self.sessions.values() {
                if !self.devices.list().iter().any(|d| d.id == live.device_id) {
                    let _ = live.control.send(Control::Revoked);
                }
            }
        }
        let now = SystemTime::now();
        if self.window.as_ref().is_some_and(|w| !w.is_open(now)) {
            self.window = None;
        }
        let pairing = self.window.as_ref().and_then(|window| {
            let address = *self.listening.first()?;
            Some(PairingStatus {
                link: window.link(address, self.identity.fingerprint()).to_url(),
                expires: window.expires_at(),
            })
        });
        let mut sessions: Vec<SessionStatus> = self
            .sessions
            .values()
            .map(|live| live.status.lock().unwrap().clone())
            .collect();
        sessions.sort_by_key(|s| s.id);
        {
            let mut status = self.status.lock().unwrap();
            status.listening = self.listening.clone();
            status.fingerprint = self.identity.fingerprint().grouped();
            status.pairing = pairing;
            status.sessions = sessions;
            status.devices = self.devices.list().to_vec();
        }
        (self.repaint)();
    }
}

/// Binds the listeners: the explicit addresses of the options, or every
/// private network address of this computer.
pub(super) async fn listen(options: &HostOptions) -> Result<Vec<TcpListener>, String> {
    let addresses = if options.bind.is_empty() {
        private_addresses()
    } else {
        options.bind.clone()
    };
    if addresses.is_empty() {
        return Err("no private network address".into());
    }
    let mut errors = vec![];
    // Another instance of this computer may share on the port already: the
    // next ones are tried, and the pairing link names the one taken.
    for port in candidate_ports(options.port) {
        let mut listeners = vec![];
        errors.clear();
        for ip in &addresses {
            match TcpListener::bind(SocketAddr::new(*ip, port)).await {
                Ok(listener) => listeners.push(listener),
                Err(error) => errors.push(format!("{ip}: {error}")),
            }
        }
        if !listeners.is_empty() {
            return Ok(listeners);
        }
    }
    Err(errors.join("; "))
}

/// The port asked for, then the next 15 (none for port 0, any free port).
fn candidate_ports(port: u16) -> impl Iterator<Item = u16> {
    let extra = if port == 0 { 0 } else { 15 };
    (0..=extra).filter_map(move |offset| port.checked_add(offset))
}

#[cfg(test)]
#[test]
fn a_busy_sharing_port_falls_back_to_the_next_ones() {
    assert_eq!(candidate_ports(0).collect::<Vec<_>>(), [0]);
    let ports: Vec<_> = candidate_ports(47800).collect();
    assert_eq!(ports.len(), 16);
    assert_eq!((ports[0], ports[15]), (47800, 47815));
    assert_eq!(candidate_ports(u16::MAX).count(), 1);
}

/// Runs the server until `commands` says stop or closes.
pub(super) async fn run(
    shared: Shared,
    listeners: Vec<TcpListener>,
    mut commands: mpsc::UnboundedReceiver<HostCommand>,
) {
    let (accepted, mut incoming) = mpsc::unbounded_channel::<(TcpStream, SocketAddr)>();
    let mut accepting = vec![];
    for listener in listeners {
        let accepted = accepted.clone();
        accepting.push(tokio::spawn(async move {
            while let Ok(connection) = listener.accept().await {
                if accepted.send(connection).is_err() {
                    break;
                }
            }
        }));
    }
    drop(accepted);
    let mut tick = tokio::time::interval(Duration::from_millis(500));
    let mut connections = tokio::task::JoinSet::new();
    loop {
        tokio::select! {
            connection = incoming.recv() => {
                let Some((stream, peer)) = connection else { break };
                connections.spawn(connect(shared.clone(), stream, peer));
            }
            command = commands.recv() => {
                let Some(command) = command else { break };
                if matches!(command, HostCommand::Stop) {
                    break;
                }
                apply(&shared, command);
            }
            _ = tick.tick() => shared.lock().unwrap().publish(),
            Some(_) = connections.join_next() => {}
        }
    }
    for task in accepting {
        task.abort();
    }
    // The sessions say goodbye and let go of what their devices hold.
    for live in shared.lock().unwrap().sessions.values() {
        let _ = live.control.send(Control::Disconnect);
    }
    let _ = tokio::time::timeout(Duration::from_secs(3), async {
        while connections.join_next().await.is_some() {}
    })
    .await;
    let mut host = shared.lock().unwrap();
    host.window = None;
    host.publish();
}

fn apply(shared: &Shared, command: HostCommand) {
    let mut host = shared.lock().unwrap();
    match command {
        HostCommand::OpenPairing => host.window = Some(PairingWindow::open(SystemTime::now())),
        HostCommand::ClosePairing => host.window = None,
        HostCommand::Revoke(id) => {
            let revoked = host.devices.revoke(&id);
            if let Err(error) = revoked {
                host.status.lock().unwrap().error = Some(error.to_string());
            }
            for live in host.sessions.values().filter(|l| l.device_id == id) {
                let _ = live.control.send(Control::Revoked);
            }
        }
        HostCommand::SetCanControl(id, allowed) => {
            if let Err(error) = host.devices.set_can_control(&id, allowed) {
                host.status.lock().unwrap().error = Some(error.to_string());
            }
            for live in host.sessions.values().filter(|l| l.device_id == id) {
                let _ = live.control.send(Control::CanControl(allowed));
            }
        }
        HostCommand::Disconnect(id) => {
            if let Some(live) = host.sessions.get(&id) {
                let _ = live.control.send(Control::Disconnect);
            }
        }
        HostCommand::Scheme { controls, package } => {
            let scheme = Scheme { controls, package };
            if scheme != host.scheme {
                for live in host.sessions.values() {
                    let _ = live.control.send(Control::Scheme(scheme.clone()));
                }
                host.scheme = scheme;
            }
        }
        HostCommand::Stop => {}
    }
    host.publish();
}

async fn refuse(connection: &mut HostConnection, reason: RefusedReason) {
    let _ = connection
        .send(&Signal::new(SignalBody::Refused(Refused {
            reason: reason as i32,
        })))
        .await;
    connection.close().await;
}

/// One TCP connection, from the TLS handshake to the end of its session.
async fn connect(shared: Shared, stream: TcpStream, peer: SocketAddr) {
    let Ok(local) = stream.local_addr() else {
        return;
    };
    let tls = shared.lock().unwrap().tls.clone();
    let Ok(mut connection) = signaling::accept(&tls, stream, peer).await else {
        return;
    };
    let join = match connection.recv_within(STEP).await {
        Ok(Signal {
            body: Some(SignalBody::Join(join)),
        }) => join,
        _ => return connection.close().await,
    };
    // Admission.
    let admitted = {
        let mut host = shared.lock().unwrap();
        let host = &mut *host;
        let devices = &host.devices;
        let decision = signaling::admit(
            &join,
            connection.peer,
            |fp| devices.find(fp).is_some(),
            &mut host.window,
            SystemTime::now(),
        );
        let decision = decision.and_then(|admitted| {
            if host.sessions.len() >= MAX_SESSIONS {
                return Err(RefusedReason::Busy);
            }
            if admitted.newly_paired {
                host.devices
                    .add(&admitted.fingerprint, &join.name)
                    .map_err(|_| RefusedReason::Busy)?;
            } else {
                host.devices.seen(&admitted.fingerprint);
            }
            let device = host
                .devices
                .find(&admitted.fingerprint)
                .cloned()
                .ok_or(RefusedReason::NotPaired)?;
            let id = host.next_id;
            host.next_id += 1;
            Ok((admitted, device, id, host.identity.fingerprint()))
        });
        host.publish();
        decision
    };
    let (admitted, device, id, host_fingerprint) = match admitted {
        Ok(admitted) => admitted,
        Err(reason) => return refuse(&mut connection, reason).await,
    };
    let (host_name, options, engine, open, scheme) = {
        let host = shared.lock().unwrap();
        (
            host.options.name.clone(),
            host.options.clone(),
            host.engine.clone(),
            host.open.clone(),
            host.scheme.clone(),
        )
    };
    let welcome = Signal::new(SignalBody::Welcome(Welcome {
        device_id: device.id.clone(),
        host_name: host_name.clone(),
        can_control: device.can_control,
    }));
    if connection.send(&welcome).await.is_err() {
        return;
    }
    // The media session, on a UDP socket of the address the client reached.
    let Ok(socket) = Socket::bind(SocketAddr::new(local.ip(), 0)) else {
        return connection.close().await;
    };
    #[cfg(test)]
    let socket = match shared.lock().unwrap().options.loss.clone() {
        Some(loss) => socket.with_loss(loss),
        None => socket,
    };
    let socket = loss_bursts(socket);
    let audio = shared.lock().unwrap().options.audio;
    let Ok((mut session, offer)) = Session::offer_with(socket.local_addr(), Instant::now(), audio)
    else {
        return connection.close().await;
    };
    let offer = Signal::new(SignalBody::Offer(Sdp { sdp: offer }));
    if connection.send(&offer).await.is_err() {
        return;
    }
    let answer = match connection.recv_within(STEP).await {
        Ok(Signal {
            body: Some(SignalBody::Answer(Sdp { sdp })),
        }) => sdp,
        _ => return connection.close().await,
    };
    if session.accept_answer(&answer).is_err() {
        return connection.close().await;
    }
    let (control, control_rx) = mpsc::unbounded_channel();
    let status = Arc::new(Mutex::new(SessionStatus {
        id,
        name: device.name.clone(),
        address: peer,
        can_control: device.can_control,
        safety_number: safety_number(&host_fingerprint, &admitted.fingerprint),
        newly_paired: admitted.newly_paired,
        stats: SessionStats::default(),
        started: Instant::now(),
    }));
    {
        let mut host = shared.lock().unwrap();
        host.sessions.insert(
            id,
            Live {
                control,
                status: status.clone(),
                device_id: device.id.clone(),
            },
        );
        host.publish();
    }
    let media = Media {
        engine,
        options,
        open,
        host_name,
        status,
        can_control: device.can_control,
        scheme,
    };
    let ending = media
        .run(session, socket, &mut connection, control_rx)
        .await;
    let bye = match ending {
        Ending::Revoked => Signal::new(SignalBody::Refused(Refused {
            reason: RefusedReason::Revoked as i32,
        })),
        _ => Signal::new(SignalBody::Bye(Bye {})),
    };
    let _ = connection.send(&bye).await;
    connection.close().await;
    let mut host = shared.lock().unwrap();
    host.sessions.remove(&id);
    host.publish();
}

#[derive(Debug, PartialEq)]
enum Ending {
    /// The client left or the session broke.
    Over,
    /// The host ended it.
    Disconnected,
    Revoked,
}

struct Media {
    engine: EngineLink,
    options: HostOptions,
    open: OpenEncoder,
    host_name: String,
    status: Arc<Mutex<SessionStatus>>,
    can_control: bool,
    scheme: Scheme,
}

/// Measurements: `RUSTEMUDROID_REMOTE_LOSS_BURST=<per mille>,<burst ms>,<every
/// ms>` drops that share of the session's outgoing packets for the burst,
/// once every period. The value may also name a file with those numbers,
/// read when a session starts (no file: no loss).
fn loss_bursts(socket: Socket) -> Socket {
    let Some(mut spec) = std::env::var("RUSTEMUDROID_REMOTE_LOSS_BURST").ok() else {
        return socket;
    };
    if !spec.contains(',') {
        match std::fs::read_to_string(&spec) {
            Ok(text) => spec = text,
            Err(_) => return socket,
        }
    }
    let numbers: Vec<u64> = spec
        .split(',')
        .filter_map(|n| n.trim().parse().ok())
        .collect();
    let [per_mille, burst, every] = numbers[..] else {
        return socket;
    };
    let loss = socket.loss();
    let _ = std::thread::Builder::new()
        .name("remote loss bursts".into())
        .spawn(move || {
            // Ends with the process; the socket ignores a handle it no longer has.
            loop {
                std::thread::sleep(Duration::from_millis(every.saturating_sub(burst).max(1)));
                loss.set_per_mille(per_mille as u32);
                std::thread::sleep(Duration::from_millis(burst));
                loss.set_per_mille(0);
            }
        });
    socket
}

/// The limits the client asked for, never above the host's.
fn combined(host: Limits, client: &proto::Quality) -> Limits {
    let pick = |host: u32, client: u32| if client == 0 { host } else { host.min(client) };
    Limits {
        max_height: pick(host.max_height, client.max_height),
        max_fps: pick(host.max_fps, client.max_fps),
        max_bps: pick(host.max_bps, client.max_bitrate_kbps.saturating_mul(1000)),
    }
}

impl Media {
    async fn run(
        mut self,
        session: Session,
        socket: Socket,
        connection: &mut HostConnection,
        mut control: mpsc::UnboundedReceiver<Control>,
    ) -> Ending {
        let (commands, commands_rx) = mpsc::unbounded_channel();
        let (events_tx, mut events) = mpsc::unbounded_channel();
        let media = session.spawn(socket, commands_rx, events_tx).ok();
        if self.options.audio {
            sound::start(self.engine.clone(), commands.clone());
        }
        // Pictures.
        let natural = Arc::new(Mutex::new(None::<[u32; 2]>));
        {
            let (engine, natural) = (self.engine.clone(), natural.clone());
            tokio::spawn(async move {
                if let Ok(size) = source::natural_size(&engine).await {
                    *natural.lock().unwrap() = Some(size);
                }
            });
        }
        let latest = Arc::new(Latest::default());
        let mut rate = RateControl::new(self.options.limits, Instant::now());
        let mut target = rate.target();
        let (size, size_rx) = watch::channel(source::request_box(target.height, None));
        // The engine's stream runs only while the encoder asks for it.
        let (subscribe, subscribe_rx) = watch::channel(false);
        // Frames arrive on a thread of their own: copying them never holds
        // back the session's packets.
        {
            let (engine, latest) = (self.engine.clone(), latest.clone());
            let _ = std::thread::Builder::new()
                .name("remote frames".into())
                .spawn(move || {
                    let runtime = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build();
                    if let Ok(runtime) = runtime {
                        let _ =
                            runtime.block_on(source::run(engine, size_rx, subscribe_rx, latest));
                    }
                });
        }
        let controls = Arc::new(Controls {
            bitrate_bps: AtomicU32::new(target.bitrate_bps),
            fps: AtomicU32::new(target.fps),
            keyframe: Default::default(),
            side: AtomicU32::new(source::request_box(target.height, None)[0]),
        });
        let report = Arc::new(Mutex::new(Report::default()));
        let encoder = {
            let (latest, controls, report, commands) = (
                latest.clone(),
                controls.clone(),
                report.clone(),
                commands.clone(),
            );
            let (choice, open) = (self.options.encoder, self.open.clone());
            let pictures = Pictures {
                latest,
                subscribe,
                panel: self.options.panel.clone(),
                panel_frames: self.options.panel_frames.clone(),
                engine_box: size.clone(),
            };
            std::thread::Builder::new()
                .name("remote encoder".into())
                .spawn(move || encode::run(pictures, controls, report, commands, choice, open))
                .ok()
        };
        // Input.
        let (input, input_rx) = mpsc::unbounded_channel();
        let injector = tokio::spawn(inject::run(self.engine.clone(), input_rx));
        let mut contacts = Contacts::default();
        let mut gamepad_noted = false;
        let send = |message: Body| {
            let _ = commands.send(Command::Data(Message::new(message).to_bytes()));
        };
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        let mut last_frames = 0u64;
        let mut last_bytes = 0u64;
        let mut last_tick = Instant::now();
        let ending = loop {
            tokio::select! {
                event = events.recv() => {
                    let Some(event) = event else { break Ending::Over };
                    match event {
                        SessionEvent::Closed => break Ending::Over,
                        SessionEvent::ChannelOpen => {
                            send(Body::Hello(Hello {
                                protocol: PROTOCOL,
                                name: self.host_name.clone(),
                                can_control: self.can_control,
                            }));
                            send(Body::Scheme(self.scheme.clone()));
                        }
                        SessionEvent::Data(bytes) => {
                            let Ok(Message { body: Some(body) }) = Message::from_bytes(&bytes) else {
                                continue;
                            };
                            match body {
                                Body::Touch(touch) if self.can_control => {
                                    let natural = *natural.lock().unwrap();
                                    if let (Some(natural), Some(rotation)) = (natural, latest.rotation()) {
                                        let shown = source::natural(natural, rotation);
                                        let shown = [shown[0] as usize, shown[1] as usize];
                                        if let Some(event) = contacts.touch(&touch, shown, rotation) {
                                            let _ = input.send(event);
                                        }
                                    }
                                }
                                Body::Key(key) if self.can_control => {
                                    if let Some(event) = contacts.key(&key) {
                                        let _ = input.send(event);
                                    }
                                }
                                Body::Text(text) if self.can_control => {
                                    if let Some(event) = inject::text(&text) {
                                        let _ = input.send(event);
                                    }
                                }
                                Body::Wheel(wheel) if self.can_control => {
                                    let natural = *natural.lock().unwrap();
                                    if let (Some(natural), Some(rotation)) = (natural, latest.rotation()) {
                                        let shown = source::natural(natural, rotation);
                                        let shown = [shown[0] as usize, shown[1] as usize];
                                        for event in contacts.wheel(&wheel, shown, rotation) {
                                            let _ = input.send(event);
                                        }
                                    }
                                }
                                Body::Gamepad(_) if self.can_control => {
                                    // The desktop client maps its gamepads to
                                    // touches itself; a device that sends the
                                    // raw state is told about once.
                                    if !gamepad_noted {
                                        gamepad_noted = true;
                                        eprintln!(
                                            "remote play: {} sent gamepad input, which this computer does not apply; the device must map its gamepad to touches",
                                            self.status.lock().unwrap().name
                                        );
                                    }
                                }
                                Body::Ping(ping) => send(Body::Pong(Pong {
                                    id: ping.id,
                                    ping_sent_us: ping.sent_us,
                                    answered_us: unix_us(),
                                })),
                                Body::Quality(quality) => {
                                    rate.set_limits(combined(self.options.limits, &quality), Instant::now());
                                    self.retarget(&mut target, rate.target(), &controls, &size, *natural.lock().unwrap());
                                }
                                Body::Keyframe(_) => controls.keyframe.store(true, Ordering::Relaxed),
                                Body::Stats(stats) => {
                                    let mut status = self.status.lock().unwrap();
                                    status.stats.latency_p50_ms = (stats.latency_p50_us > 0)
                                        .then(|| stats.latency_p50_us as f32 / 1000.0);
                                    status.stats.latency_p95_ms = (stats.latency_p95_us > 0)
                                        .then(|| stats.latency_p95_us as f32 / 1000.0);
                                    if stats.rtt_us > 0 {
                                        status.stats.rtt_ms = Some(stats.rtt_us as f32 / 1000.0);
                                    }
                                }
                                _ => {}
                            }
                        }
                        SessionEvent::KeyframeRequested => controls.keyframe.store(true, Ordering::Relaxed),
                        SessionEvent::Estimate(bps) => {
                            let next = rate.estimate(bps, Instant::now());
                            self.status.lock().unwrap().stats.estimate_bps = bps;
                            self.retarget(&mut target, next, &controls, &size, *natural.lock().unwrap());
                        }
                        SessionEvent::Network { rtt, .. } => {
                            if let Some(rtt) = rtt {
                                self.status.lock().unwrap().stats.rtt_ms = Some(rtt.as_secs_f32() * 1000.0);
                            }
                        }
                        SessionEvent::Connected
                        | SessionEvent::Video(_)
                        | SessionEvent::Audio { .. } => {}
                    }
                }
                order = control.recv() => match order {
                    None | Some(Control::Disconnect) => break Ending::Disconnected,
                    Some(Control::Revoked) => break Ending::Revoked,
                    Some(Control::CanControl(allowed)) => {
                        self.can_control = allowed;
                        self.status.lock().unwrap().can_control = allowed;
                        if !allowed {
                            for event in contacts.release() {
                                let _ = input.send(event);
                            }
                        }
                        send(Body::Hello(Hello {
                            protocol: PROTOCOL,
                            name: self.host_name.clone(),
                            can_control: allowed,
                        }));
                    }
                    Some(Control::Scheme(scheme)) => {
                        send(Body::Scheme(scheme.clone()));
                        self.scheme = scheme;
                    }
                },
                signal = connection.recv() => match signal {
                    Ok(Signal { body: Some(SignalBody::Bye(_)) }) | Err(_) => break Ending::Over,
                    Ok(_) => {}
                },
                _ = tick.tick() => {
                    // Once the screen's own size is known, pictures never
                    // exceed it.
                    let request = source::request_box(target.height, *natural.lock().unwrap());
                    if controls.side.swap(request[0], Ordering::Relaxed) != request[0] {
                        size.send_if_modified(|current| {
                            let changed = *current != request;
                            *current = request;
                            changed
                        });
                    }
                    let report = report.lock().unwrap().clone();
                    let now = Instant::now();
                    let seconds = now.duration_since(last_tick).as_secs_f64().max(0.001);
                    let fps = (report.frames - last_frames) as f64 / seconds;
                    let bps = (report.bytes - last_bytes) as f64 * 8.0 / seconds;
                    (last_frames, last_bytes, last_tick) = (report.frames, report.bytes, now);
                    let rtt_us = {
                        let mut status = self.status.lock().unwrap();
                        status.stats.width = report.width;
                        status.stats.height = report.height;
                        status.stats.fps = fps as f32;
                        status.stats.bitrate_bps = bps as u64;
                        status.stats.encoder = report.encoder.clone();
                        report.source.clone_into(&mut status.stats.source);
                        status.stats.keyframes = report.keyframes;
                        status.stats.rtt_ms.map_or(0, |ms| (ms * 1000.0) as u32)
                    };
                    send(Body::Stats(Stats {
                        width: report.width,
                        height: report.height,
                        fps_centi: (fps * 100.0) as u32,
                        bitrate_kbps: (bps / 1000.0) as u32,
                        encoder: report.encoder,
                        latency_p50_us: 0,
                        latency_p95_us: 0,
                        rtt_us,
                    }));
                }
            }
        };
        // Let go of everything the device holds, then stop the pieces.
        for event in contacts.release() {
            let _ = input.send(event);
        }
        drop(input);
        let _ = tokio::time::timeout(Duration::from_secs(2), injector).await;
        latest.close();
        // Ends the frame thread.
        drop(size);
        let _ = commands.send(Command::Close);
        if let Some(media) = media {
            let _ = tokio::time::timeout(
                Duration::from_secs(2),
                tokio::task::spawn_blocking(move || media.join()),
            )
            .await;
        }
        if let Some(encoder) = encoder {
            let _ = tokio::task::spawn_blocking(move || encoder.join()).await;
        }
        ending
    }

    /// Applies a new target of the rate control.
    fn retarget(
        &self,
        current: &mut Target,
        next: Target,
        controls: &Controls,
        size: &watch::Sender<[u32; 2]>,
        natural: Option<[u32; 2]>,
    ) {
        controls
            .bitrate_bps
            .store(next.bitrate_bps, Ordering::Relaxed);
        controls.fps.store(next.fps, Ordering::Relaxed);
        if next.height != current.height {
            let request = source::request_box(next.height, natural);
            controls.side.store(request[0], Ordering::Relaxed);
            let _ = size.send(request);
        }
        *current = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_private_addresses_count() {
        for ip in [
            "10.0.0.5",
            "172.20.1.1",
            "192.168.1.50",
            "fd00::1",
            "fc12::9",
        ] {
            assert!(is_private(ip.parse().unwrap()), "{ip}");
        }
        for ip in [
            "8.8.8.8",
            "127.0.0.1",
            "0.0.0.0",
            "169.254.1.1",
            "100.64.0.1",
            "::1",
            "fe80::1",
            "2001:db8::1",
        ] {
            assert!(!is_private(ip.parse().unwrap()), "{ip}");
        }
        assert!(private_addresses().iter().all(|ip| is_private(*ip)));
    }

    #[test]
    fn the_client_can_ask_for_less_but_never_for_more() {
        let host = Limits {
            max_height: 1080,
            max_fps: 60,
            max_bps: 15_000_000,
        };
        let asked = proto::Quality {
            max_height: 720,
            max_fps: 120,
            max_bitrate_kbps: 0,
        };
        assert_eq!(
            combined(host, &asked),
            Limits {
                max_height: 720,
                max_fps: 60,
                max_bps: 15_000_000
            }
        );
    }
}
