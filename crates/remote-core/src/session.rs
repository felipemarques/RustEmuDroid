//! The media session between a host and a client: one H.264 video track
//! from the host and one reliable data channel both ways, over one UDP
//! socket on each side, encrypted with DTLS-SRTP. The offer and the answer
//! travel on the signaling channel; this module only makes and reads them
//! and runs the session.
use crate::proto::CHANNEL;
use std::{
    collections::VecDeque,
    fmt, io,
    net::SocketAddr,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};
use str0m::{
    Candidate, Event, IceConnectionState, Input, Output, Rtc, RtcError,
    bwe::{Bitrate, BweKind},
    change::{SdpAnswer, SdpOffer, SdpPendingOffer},
    channel::ChannelId,
    format::Codec,
    media::{Direction, KeyframeRequestKind, MediaKind, MediaTime, Mid},
    net::{Protocol, Receive},
};
use tokio::{net::UdpSocket, sync::mpsc};

/// The bandwidth estimate a session starts from.
pub const INITIAL_ESTIMATE_BPS: u64 = 8_000_000;
/// What the host would like to send at most; the estimator probes up to it.
pub const DESIRED_BPS: u64 = 20_000_000;
/// A session with no packet from the other side for this long is over.
pub const SILENCE_LIMIT: Duration = Duration::from_secs(10);
/// Socket buffers big enough for a keyframe burst.
const SOCKET_BUFFER: usize = 4 << 20;
/// While a session runs, the system's timers tick every millisecond instead
/// of their default (about 16 ms on Windows): the pacer sends the packets of
/// a frame spread over a few milliseconds, and coarse timers would hold each
/// step back by a whole tick.
struct FineTimers;

impl FineTimers {
    fn start() -> Self {
        #[cfg(windows)]
        unsafe {
            windows_sys::Win32::Media::timeBeginPeriod(1);
        }
        Self
    }
}

impl Drop for FineTimers {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            windows_sys::Win32::Media::timeEndPeriod(1);
        }
    }
}

/// A wait shorter than this is not slept but yielded: no timer is that fine.
const SHORTEST_SLEEP: Duration = Duration::from_micros(500);

/// After the data channel refused a message, the next try waits this long.
const CHANNEL_RETRY: Duration = Duration::from_millis(5);

#[derive(Debug)]
pub enum SessionError {
    Sdp(String),
    Rtc(String),
    Io(io::Error),
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sdp(e) => write!(f, "session description: {e}"),
            Self::Rtc(e) => write!(f, "media session: {e}"),
            Self::Io(e) => write!(f, "network: {e}"),
        }
    }
}

impl std::error::Error for SessionError {}

impl From<RtcError> for SessionError {
    fn from(e: RtcError) -> Self {
        Self::Rtc(e.to_string())
    }
}

impl From<io::Error> for SessionError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

/// What the application asks of a running session.
pub enum Command {
    /// Host: one H.264 access unit in Annex B form. `rtp_time` is in the
    /// 90 kHz clock of the track.
    Video {
        data: Vec<u8>,
        rtp_time: u64,
        captured: Instant,
    },
    /// Host: one compressed sound packet of the audio track, `rtp_time` in
    /// its 48 kHz clock. Ignored when the session has no audio track.
    Audio {
        data: Vec<u8>,
        rtp_time: u64,
    },
    /// A message on the data channel; held until the channel opens.
    Data(Vec<u8>),
    /// Client: ask the host for a keyframe.
    RequestKeyframe,
    Close,
}

/// A frame of video as the client receives it.
#[derive(Clone, Debug)]
pub struct VideoFrame {
    pub data: Vec<u8>,
    /// The low 32 bits of the RTP timestamp.
    pub rtp_ts: u32,
    pub received: Instant,
    /// False when packets before this frame were lost for good.
    pub contiguous: bool,
}

/// What a running session tells the application.
#[derive(Debug)]
pub enum SessionEvent {
    /// The media path is up (ICE and DTLS done).
    Connected,
    /// The data channel is open; data sent from now on is delivered.
    ChannelOpen,
    Video(VideoFrame),
    /// Client: one sound packet; `contiguous` is false after a lost one.
    Audio {
        data: Vec<u8>,
        contiguous: bool,
    },
    Data(Vec<u8>),
    /// Host: the client lost a picture.
    KeyframeRequested,
    /// Host: the bandwidth estimate, bits per second.
    Estimate(u64),
    /// Round trip and loss reported by the other side.
    Network {
        rtt: Option<Duration>,
        loss: Option<f32>,
    },
    Closed,
}

/// Packets the socket drops on purpose, for tests: a share of the outgoing
/// datagrams, in thousandths.
#[derive(Clone, Debug, Default)]
pub struct Loss(Arc<AtomicU32>);

impl Loss {
    pub fn set_per_mille(&self, per_mille: u32) {
        self.0.store(per_mille.min(1000), Ordering::Relaxed);
    }
    fn per_mille(&self) -> u32 {
        self.0.load(Ordering::Relaxed)
    }
}

/// The session's UDP socket. It joins the async runtime that runs the
/// session ([`Session::run`]), which may be another than the one it was
/// bound in.
pub struct Socket {
    bound: Option<std::net::UdpSocket>,
    udp: Option<UdpSocket>,
    local: SocketAddr,
    loss: Loss,
    random: u64,
}

impl Socket {
    /// Binds `address` (port 0 for any) with large buffers.
    pub fn bind(address: SocketAddr) -> io::Result<Self> {
        let domain = socket2::Domain::for_address(address);
        let socket = socket2::Socket::new(domain, socket2::Type::DGRAM, None)?;
        let _ = socket.set_send_buffer_size(SOCKET_BUFFER);
        let _ = socket.set_recv_buffer_size(SOCKET_BUFFER);
        socket.set_nonblocking(true)?;
        socket.bind(&address.into())?;
        let bound: std::net::UdpSocket = socket.into();
        let local = bound.local_addr()?;
        Ok(Self {
            bound: Some(bound),
            udp: None,
            local,
            loss: Loss::default(),
            random: 0x9e37_79b9_7f4a_7c15 ^ local.port() as u64,
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local
    }

    /// The handle that makes this socket drop outgoing packets.
    pub fn loss(&self) -> Loss {
        self.loss.clone()
    }

    /// Drops outgoing packets as `loss` says.
    pub fn with_loss(mut self, loss: Loss) -> Self {
        self.loss = loss;
        self
    }

    fn dropped(&mut self) -> bool {
        let per_mille = self.loss.per_mille();
        if per_mille == 0 {
            return false;
        }
        // xorshift64
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        (self.random % 1000) < per_mille as u64
    }

    fn send(&mut self, contents: &[u8], destination: SocketAddr) {
        if self.dropped() {
            return;
        }
        // A full buffer drops the datagram, as the network would.
        if let Some(udp) = &self.udp {
            let _ = udp.try_send_to(contents, destination);
        }
    }
}

/// The address the client's socket should use to reach `host`: the local
/// address the system picks for that route, with port 0.
pub fn local_address_towards(host: SocketAddr) -> io::Result<SocketAddr> {
    let any: SocketAddr = if host.is_ipv4() {
        "0.0.0.0:0".parse().unwrap()
    } else {
        "[::]:0".parse().unwrap()
    };
    let probe = std::net::UdpSocket::bind(any)?;
    probe.connect(host)?;
    let mut local = probe.local_addr()?;
    local.set_port(0);
    Ok(local)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Host,
    Client,
}

/// A session, set up but not yet running.
pub struct Session {
    rtc: Rtc,
    role: Role,
    mid: Option<Mid>,
    audio_mid: Option<Mid>,
    channel: Option<ChannelId>,
    pending: Option<SdpPendingOffer>,
}

fn rtc(role: Role, now: Instant) -> Rtc {
    let config = Rtc::builder()
        .set_crypto_provider(Arc::new(str0m::crypto::from_feature_flags()))
        .clear_codecs()
        .enable_h264(true)
        .enable_opus(true, false)
        .set_stats_interval(Some(Duration::from_secs(1)));
    match role {
        Role::Host => config
            .enable_bwe(Some(Bitrate::bps(INITIAL_ESTIMATE_BPS)))
            .build(now),
        Role::Client => config.build(now),
    }
}

fn candidate(local: SocketAddr) -> Result<Candidate, SessionError> {
    Candidate::host(local, "udp").map_err(|e| SessionError::Sdp(e.to_string()))
}

impl Session {
    /// Host: a session on the socket bound at `local`, and its offer.
    pub fn offer(local: SocketAddr, now: Instant) -> Result<(Self, String), SessionError> {
        Self::offer_with(local, now, false)
    }

    /// Host: like [`Session::offer`], with an audio track when `audio`.
    pub fn offer_with(
        local: SocketAddr,
        now: Instant,
        audio: bool,
    ) -> Result<(Self, String), SessionError> {
        let mut rtc = rtc(Role::Host, now);
        rtc.add_local_candidate(candidate(local)?);
        rtc.bwe().set_bitrate(
            Bitrate::bps(INITIAL_ESTIMATE_BPS / 4),
            Bitrate::bps(DESIRED_BPS),
        );
        let mut change = rtc.sdp_api();
        let mid = change.add_media(MediaKind::Video, Direction::SendOnly, None, None, None);
        let audio_mid = audio
            .then(|| change.add_media(MediaKind::Audio, Direction::SendOnly, None, None, None));
        let channel = change.add_channel(CHANNEL.into());
        let (offer, pending) = change
            .apply()
            .ok_or_else(|| SessionError::Sdp("nothing to offer".into()))?;
        Ok((
            Self {
                rtc,
                role: Role::Host,
                mid: Some(mid),
                audio_mid,
                channel: Some(channel),
                pending: Some(pending),
            },
            offer.to_sdp_string(),
        ))
    }

    /// Host: the client's answer.
    pub fn accept_answer(&mut self, answer: &str) -> Result<(), SessionError> {
        let answer =
            SdpAnswer::from_sdp_string(answer).map_err(|e| SessionError::Sdp(e.to_string()))?;
        let pending = self
            .pending
            .take()
            .ok_or_else(|| SessionError::Sdp("no offer is waiting".into()))?;
        self.rtc.sdp_api().accept_answer(pending, answer)?;
        Ok(())
    }

    /// Client: a session on the socket bound at `local` that answers `offer`.
    pub fn answer(
        local: SocketAddr,
        offer: &str,
        now: Instant,
    ) -> Result<(Self, String), SessionError> {
        let offer =
            SdpOffer::from_sdp_string(offer).map_err(|e| SessionError::Sdp(e.to_string()))?;
        let mut rtc = rtc(Role::Client, now);
        rtc.add_local_candidate(candidate(local)?);
        let answer = rtc.sdp_api().accept_offer(offer)?;
        Ok((
            Self {
                rtc,
                role: Role::Client,
                mid: None,
                audio_mid: None,
                channel: None,
                pending: None,
            },
            answer.to_sdp_string(),
        ))
    }

    /// Runs the session until either side closes it, the other side falls
    /// silent for [`SILENCE_LIMIT`] or `commands` is dropped. Every change
    /// to the session is followed by handing out all it has to say, as the
    /// media library requires.
    pub async fn run(
        mut self,
        mut socket: Socket,
        mut commands: mpsc::UnboundedReceiver<Command>,
        events: mpsc::UnboundedSender<SessionEvent>,
    ) -> Result<(), SessionError> {
        let _timers = FineTimers::start();
        if let Some(bound) = socket.bound.take() {
            socket.udp = Some(UdpSocket::from_std(bound)?);
        }
        let mut buffer = vec![0u8; 2048];
        let mut state = RunState {
            queued: VecDeque::new(),
            channel_open: false,
            connected: false,
            retry_at: None,
        };
        let mut last_heard = Instant::now();
        let mut pt = None;
        let result = loop {
            let timeout = match self.drain(&mut socket, &events, &mut state) {
                Ok(Some(timeout)) => timeout,
                Ok(None) => break Ok(()),
                Err(e) => break Err(e),
            };
            if state.channel_open
                && !state.queued.is_empty()
                && state.retry_at.is_none_or(|at| Instant::now() >= at)
            {
                if let Some(mut channel) = self.channel.and_then(|id| self.rtc.channel(id)) {
                    let data = state.queued.pop_front().unwrap();
                    if channel.write(true, &data)? {
                        state.retry_at = None;
                    } else {
                        state.queued.push_front(data);
                        state.retry_at = Some(Instant::now() + CHANNEL_RETRY);
                    }
                }
                continue;
            }
            if last_heard.elapsed() > SILENCE_LIMIT {
                break Ok(());
            }
            let mut deadline = timeout;
            if let Some(at) = state.retry_at.filter(|_| !state.queued.is_empty()) {
                deadline = deadline.min(at);
            }
            let wait = deadline
                .saturating_duration_since(Instant::now())
                .min(Duration::from_millis(500));
            let command = tokio::select! {
                received = socket.udp.as_ref().unwrap().recv_from(&mut buffer) => {
                    // A port that is not listening (yet) answers with an
                    // error on some systems; that is no reason to stop.
                    let Ok((n, source)) = received else { continue };
                    last_heard = Instant::now();
                    let Ok(contents) = buffer[..n].try_into() else { continue };
                    let input = Input::Receive(
                        Instant::now(),
                        Receive {
                            proto: Protocol::Udp,
                            source,
                            destination: socket.local,
                            contents,
                        },
                    );
                    if self.rtc.accepts(&input) {
                        self.rtc.handle_input(input)?;
                    }
                    continue;
                }
                command = commands.recv() => command,
                () = async {
                    if wait < SHORTEST_SLEEP {
                        tokio::task::yield_now().await;
                    } else {
                        tokio::time::sleep(wait).await;
                    }
                } => {
                    self.rtc.handle_input(Input::Timeout(Instant::now()))?;
                    continue;
                }
            };
            match command {
                None | Some(Command::Close) => {
                    // Tells the other side (RTCP goodbye, SCTP shutdown and
                    // DTLS close) before going quiet.
                    let _ = self.rtc.close();
                    let deadline = Instant::now() + Duration::from_millis(200);
                    while self.rtc.is_alive() && Instant::now() < deadline {
                        if !matches!(self.drain(&mut socket, &events, &mut state), Ok(Some(_))) {
                            break;
                        }
                        let _ = self.rtc.handle_input(Input::Timeout(Instant::now()));
                    }
                    break Ok(());
                }
                Some(Command::Data(data)) => {
                    if !state.queued.is_empty() || !state.channel_open {
                        state.queued.push_back(data);
                        continue;
                    }
                    if let Some(mut channel) = self.channel.and_then(|id| self.rtc.channel(id))
                        && !channel.write(true, &data)?
                    {
                        state.queued.push_back(data);
                        state.retry_at = Some(Instant::now() + CHANNEL_RETRY);
                    }
                }
                Some(Command::Video {
                    data,
                    rtp_time,
                    captured,
                }) => {
                    let Some(mid) = self.mid.filter(|_| state.connected) else {
                        continue;
                    };
                    let pt = *pt.get_or_insert_with(|| {
                        self.rtc
                            .codec_config()
                            .find(|p| p.spec().codec == Codec::H264)
                            .map(|p| p.pt())
                    });
                    if let (Some(pt), Some(writer)) = (pt, self.rtc.writer(mid)) {
                        // A frame the pacer can not take is dropped; the
                        // client asks for a keyframe when it misses it.
                        let _ = writer.write(pt, captured, MediaTime::from_90khz(rtp_time), data);
                    }
                }
                Some(Command::Audio { data, rtp_time }) => {
                    let Some(mid) = self.audio_mid.filter(|_| state.connected) else {
                        continue;
                    };
                    let opus = self
                        .rtc
                        .codec_config()
                        .find(|p| p.spec().codec == Codec::Opus)
                        .map(|p| p.pt());
                    if let (Some(pt), Some(writer)) = (opus, self.rtc.writer(mid)) {
                        let _ = writer.write(
                            pt,
                            Instant::now(),
                            MediaTime::new(rtp_time, str0m::media::Frequency::FORTY_EIGHT_KHZ),
                            data,
                        );
                    }
                }
                Some(Command::RequestKeyframe) => {
                    if let Some(mut writer) = self.mid.and_then(|mid| self.rtc.writer(mid))
                        && writer.is_request_keyframe_possible(KeyframeRequestKind::Pli)
                    {
                        writer.request_keyframe(None, KeyframeRequestKind::Pli)?;
                    }
                }
            }
        };
        let _ = events.send(SessionEvent::Closed);
        result
    }

    /// Runs the session on a thread of its own with its own runtime, so that
    /// its packets and timers never wait behind other work.
    pub fn spawn(
        self,
        socket: Socket,
        commands: mpsc::UnboundedReceiver<Command>,
        events: mpsc::UnboundedSender<SessionEvent>,
    ) -> io::Result<std::thread::JoinHandle<Result<(), SessionError>>> {
        std::thread::Builder::new()
            .name("remote media".into())
            .spawn(move || {
                tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()?
                    .block_on(self.run(socket, commands, events))
            })
    }

    /// Hands out everything the session has to say; `None` once it is over.
    fn drain(
        &mut self,
        socket: &mut Socket,
        events: &mpsc::UnboundedSender<SessionEvent>,
        state: &mut RunState,
    ) -> Result<Option<Instant>, SessionError> {
        loop {
            if !self.rtc.is_alive() {
                return Ok(None);
            }
            match self.rtc.poll_output()? {
                Output::Timeout(timeout) => return Ok(Some(timeout)),
                Output::Transmit(transmit) => socket.send(&transmit.contents, transmit.destination),
                Output::Event(event) => {
                    let event = match event {
                        Event::Connected => {
                            state.connected = true;
                            SessionEvent::Connected
                        }
                        Event::IceConnectionStateChange(IceConnectionState::Disconnected) => {
                            return Ok(None);
                        }
                        Event::MediaAdded(added) => {
                            if self.role == Role::Client {
                                match added.kind {
                                    MediaKind::Video => self.mid = Some(added.mid),
                                    MediaKind::Audio => self.audio_mid = Some(added.mid),
                                }
                            }
                            continue;
                        }
                        Event::ChannelOpen(id, label) => {
                            if label != CHANNEL {
                                continue;
                            }
                            self.channel = Some(id);
                            state.channel_open = true;
                            SessionEvent::ChannelOpen
                        }
                        Event::ChannelClose(id) if Some(id) == self.channel => return Ok(None),
                        Event::ChannelData(data) if Some(data.id) == self.channel => {
                            SessionEvent::Data(data.data)
                        }
                        Event::ChannelBufferedAmountLow(_) => {
                            state.retry_at = None;
                            continue;
                        }
                        Event::MediaData(media) if Some(media.mid) == self.audio_mid => {
                            SessionEvent::Audio {
                                data: media.data.to_vec(),
                                contiguous: media.contiguous,
                            }
                        }
                        Event::MediaData(media) => {
                            if !media.contiguous
                                && let Some(mut writer) = self.rtc.writer(media.mid)
                                && writer.is_request_keyframe_possible(KeyframeRequestKind::Pli)
                            {
                                writer.request_keyframe(None, KeyframeRequestKind::Pli)?;
                            }
                            SessionEvent::Video(VideoFrame {
                                data: media.data.to_vec(),
                                rtp_ts: media.time.numer() as u32,
                                received: media.network_time,
                                contiguous: media.contiguous,
                            })
                        }
                        Event::KeyframeRequest(_) => SessionEvent::KeyframeRequested,
                        Event::EgressBitrateEstimate(
                            BweKind::Twcc { estimate, .. } | BweKind::Remb { estimate, .. },
                        ) => SessionEvent::Estimate(estimate.as_u64()),
                        Event::MediaEgressStats(stats) => SessionEvent::Network {
                            rtt: stats.rtt,
                            loss: stats.loss,
                        },
                        Event::PeerStats(stats) if self.role == Role::Client => {
                            SessionEvent::Network {
                                rtt: stats.rtt,
                                loss: stats.ingress_loss_fraction,
                            }
                        }
                        _ => continue,
                    };
                    let _ = events.send(event);
                }
            }
        }
    }
}

struct RunState {
    /// Data channel messages that wait for the channel.
    queued: VecDeque<Vec<u8>>,
    channel_open: bool,
    connected: bool,
    /// The channel refused a message; try again then.
    retry_at: Option<Instant>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::is_keyframe;

    fn loopback() -> SocketAddr {
        "127.0.0.1:0".parse().unwrap()
    }

    /// A host and a client on loopback sockets, running.
    struct Pair {
        host: mpsc::UnboundedSender<Command>,
        host_events: mpsc::UnboundedReceiver<SessionEvent>,
        client: mpsc::UnboundedSender<Command>,
        client_events: mpsc::UnboundedReceiver<SessionEvent>,
        loss: Loss,
    }

    async fn pair() -> Pair {
        pair_with(false).await
    }

    async fn pair_with(audio: bool) -> Pair {
        let host_socket = Socket::bind(loopback()).unwrap();
        let client_socket = Socket::bind(loopback()).unwrap();
        let loss = host_socket.loss();
        let now = Instant::now();
        let (mut host, offer) = Session::offer_with(host_socket.local_addr(), now, audio).unwrap();
        let (client, answer) = Session::answer(client_socket.local_addr(), &offer, now).unwrap();
        host.accept_answer(&answer).unwrap();
        let (host_tx, host_rx) = mpsc::unbounded_channel();
        let (host_events_tx, host_events) = mpsc::unbounded_channel();
        let (client_tx, client_rx) = mpsc::unbounded_channel();
        let (client_events_tx, client_events) = mpsc::unbounded_channel();
        tokio::spawn(host.run(host_socket, host_rx, host_events_tx));
        tokio::spawn(client.run(client_socket, client_rx, client_events_tx));
        Pair {
            host: host_tx,
            host_events,
            client: client_tx,
            client_events,
            loss,
        }
    }

    async fn until<T>(
        events: &mut mpsc::UnboundedReceiver<SessionEvent>,
        mut wanted: impl FnMut(SessionEvent) -> Option<T>,
    ) -> T {
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                if let Some(found) = wanted(events.recv().await.expect("session ended")) {
                    return found;
                }
            }
        })
        .await
        .expect("timed out")
    }

    /// A stand-in access unit: SPS, PPS and an IDR slice, or one P slice.
    fn unit(n: u32, key: bool, size: usize) -> Vec<u8> {
        let mut data = vec![];
        if key {
            data.extend([0, 0, 0, 1, 0x67, 0x42, 0xc0, 0x1f]);
            data.extend([0, 0, 0, 1, 0x68, 0xce, 0x3c, 0x80]);
        }
        data.extend([0, 0, 0, 1, if key { 0x65 } else { 0x41 }, 0x88]);
        data.extend(n.to_be_bytes().map(|b| b | 1));
        data.resize(data.len() + size, 0x5a);
        data
    }

    #[tokio::test]
    async fn video_and_data_cross_loopback_udp() {
        let mut p = pair().await;
        until(&mut p.host_events, |e| {
            matches!(e, SessionEvent::ChannelOpen).then_some(())
        })
        .await;
        p.client
            .send(Command::Data(b"hello host".to_vec()))
            .unwrap();
        let data = until(&mut p.host_events, |e| match e {
            SessionEvent::Data(d) => Some(d),
            _ => None,
        })
        .await;
        assert_eq!(data, b"hello host");
        for n in 0..20u32 {
            p.host
                .send(Command::Video {
                    data: unit(n, n == 0, 20_000),
                    rtp_time: n as u64 * 1500,
                    captured: Instant::now(),
                })
                .unwrap();
            tokio::time::sleep(Duration::from_millis(16)).await;
        }
        p.host
            .send(Command::Data(b"hello client".to_vec()))
            .unwrap();
        let mut frames = vec![];
        let mut data = None;
        tokio::time::timeout(Duration::from_secs(10), async {
            while frames.len() < 20 || data.is_none() {
                match p.client_events.recv().await.expect("session ended") {
                    SessionEvent::Video(frame) => frames.push(frame),
                    SessionEvent::Data(d) => data = Some(d),
                    _ => {}
                }
            }
        })
        .await
        .expect("timed out");
        assert_eq!(data.as_deref(), Some(&b"hello client"[..]));
        assert!(is_keyframe(&frames[0].data));
        assert_eq!(frames[0].data, unit(0, true, 20_000));
        assert_eq!(frames[19].data, unit(19, false, 20_000));
        assert_eq!(frames[19].rtp_ts.wrapping_sub(frames[0].rtp_ts), 19 * 1500);
        assert!(frames.iter().all(|f| f.contiguous));
        p.host.send(Command::Close).unwrap();
        until(&mut p.client_events, |e| {
            matches!(e, SessionEvent::Closed).then_some(())
        })
        .await;
    }

    #[tokio::test]
    async fn sound_packets_reach_the_client_in_order() {
        let mut p = pair_with(true).await;
        until(&mut p.host_events, |e| {
            matches!(e, SessionEvent::Connected).then_some(())
        })
        .await;
        for n in 0..30u64 {
            p.host
                .send(Command::Audio {
                    data: vec![n as u8 | 0x80; 120],
                    rtp_time: n * 480,
                })
                .unwrap();
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let mut got = vec![];
        tokio::time::timeout(Duration::from_secs(10), async {
            while got.len() < 30 {
                if let Some(SessionEvent::Audio { data, .. }) = p.client_events.recv().await {
                    got.push(data[0] & 0x7f);
                }
            }
        })
        .await
        .expect("timed out");
        assert_eq!(got, (0..30).collect::<Vec<u8>>());
    }

    #[tokio::test]
    async fn a_keyframe_request_reaches_the_host() {
        let mut p = pair().await;
        until(&mut p.host_events, |e| {
            matches!(e, SessionEvent::Connected).then_some(())
        })
        .await;
        p.host
            .send(Command::Video {
                data: unit(0, true, 100),
                rtp_time: 0,
                captured: Instant::now(),
            })
            .unwrap();
        until(&mut p.client_events, |e| {
            matches!(e, SessionEvent::Video(_)).then_some(())
        })
        .await;
        p.client.send(Command::RequestKeyframe).unwrap();
        until(&mut p.host_events, |e| {
            matches!(e, SessionEvent::KeyframeRequested).then_some(())
        })
        .await;
    }

    #[tokio::test]
    async fn frames_keep_coming_through_loss_and_a_lost_picture_asks_for_a_keyframe() {
        let mut p = pair().await;
        until(&mut p.host_events, |e| {
            matches!(e, SessionEvent::Connected).then_some(())
        })
        .await;
        let mut keyframe_requests = 0;
        let mut received = 0;
        let mut broken = 0;
        for n in 0..180u32 {
            // 10 % loss throughout, and everything lost for 300 ms.
            p.loss
                .set_per_mille(if (60..80).contains(&n) { 1000 } else { 100 });
            p.host
                .send(Command::Video {
                    // Small enough for what the estimate allows under loss.
                    data: unit(n, n == 0, 3_000),
                    rtp_time: n as u64 * 1500,
                    captured: Instant::now(),
                })
                .unwrap();
            tokio::time::sleep(Duration::from_millis(16)).await;
            while let Ok(e) = p.client_events.try_recv() {
                if let SessionEvent::Video(frame) = e {
                    received += 1;
                    broken += !frame.contiguous as u32;
                }
            }
            while let Ok(e) = p.host_events.try_recv() {
                keyframe_requests += matches!(e, SessionEvent::KeyframeRequested) as u32;
            }
        }
        assert!(received > 60, "{received} frames got through");
        assert!(broken > 0, "the burst lost nothing");
        assert!(
            keyframe_requests > 0,
            "the client never asked for a keyframe ({broken} broken frames)"
        );
    }

    #[test]
    fn the_route_to_loopback_starts_on_loopback() {
        let local = local_address_towards("127.0.0.1:9".parse().unwrap()).unwrap();
        assert_eq!(local, "127.0.0.1:0".parse::<SocketAddr>().unwrap());
    }
}
