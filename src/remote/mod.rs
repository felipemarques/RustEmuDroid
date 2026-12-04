//! Remote play: this computer shares its Android screen with paired devices
//! on the local network (the host), and shows another computer's Android
//! (the client). The host runs on a thread of its own with a single-threaded
//! async runtime; the panel talks to it through [`RemoteHost`].
pub(crate) mod cli;
pub(crate) mod client;
pub(crate) mod devices;
mod encode;
pub(crate) mod engine;
mod inject;
#[cfg(test)]
mod integration_test;
pub(crate) mod server;
mod sound;
mod source;

pub(crate) use engine::EngineLink;
pub(crate) use source::PanelFrames;

use devices::Device;
use remote_core::{codec::EncoderChoice, rate::Limits, stats::SessionStats};
use std::{
    net::{IpAddr, SocketAddr},
    path::PathBuf,
    sync::{Arc, Mutex},
    thread,
    time::{Instant, SystemTime},
};
use tokio::sync::mpsc;

/// The port the host listens on unless the settings say otherwise.
pub(crate) const DEFAULT_PORT: u16 = 47800;

#[derive(Clone, Debug)]
pub(crate) struct HostOptions {
    /// 0 lets the system choose.
    pub port: u16,
    pub limits: Limits,
    pub encoder: EncoderChoice,
    /// Android's sound goes to the clients too.
    pub audio: bool,
    /// The name clients show for this host.
    pub name: String,
    /// The addresses to listen on; empty: every private network address of
    /// this computer.
    pub bind: Vec<IpAddr>,
    /// The graphics card whose encoder to use (part of its name); none: the
    /// system's first. The engine's card is the natural choice. Pictures
    /// from the panel's window use the encoder of the card that shows it.
    pub adapter: Option<String>,
    /// Where the panel shows Android, when the host runs in the panel.
    pub panel: Option<PanelWatch>,
    /// The frames the panel receives, when the host runs in the panel.
    pub panel_frames: Option<Arc<PanelFrames>>,
    /// Tests: the media sessions drop outgoing packets as this says.
    #[cfg(test)]
    pub loss: Option<remote_core::session::Loss>,
}

impl HostOptions {
    pub(crate) fn new(name: String) -> Self {
        Self {
            port: DEFAULT_PORT,
            limits: Limits::default(),
            encoder: EncoderChoice::Auto,
            audio: true,
            name,
            bind: vec![],
            adapter: None,
            panel: None,
            panel_frames: None,
            #[cfg(test)]
            loss: None,
        }
    }
}

/// Where the panel shows Android's picture right now, for the sessions that
/// take their pictures from the window (Windows).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PanelView {
    /// The client's top-level window.
    pub window: isize,
    /// The picture in the window's client area: left, top, right, bottom in
    /// physical pixels.
    pub rect: [i32; 4],
    /// The engine's quarter turns of the picture shown.
    pub rotation: i32,
    /// The client draws its own windows, dialogs, menus, tooltips or bars
    /// over the picture. They stay on this computer: a paired device never
    /// controls the client, so it gets Android's picture from elsewhere
    /// meanwhile and touches what it sees.
    pub covered: bool,
    /// When the client's own windows last left the picture; none: not since
    /// the panel started showing it.
    pub cleared: Option<Instant>,
}

/// The window's picture goes back to the sessions only once the client's
/// own windows have been off the picture this long: a tooltip that comes
/// and goes does not switch the stream back and forth, and a picture taken
/// while one was still shown never leaves.
#[cfg(any(windows, test))]
pub(crate) const COVER_CLEAR: std::time::Duration = std::time::Duration::from_millis(500);

impl PanelView {
    /// This view, shown at `now` after `previous`: notes when the client's
    /// own windows left the picture.
    pub(crate) fn after(mut self, previous: Option<&PanelView>, now: Instant) -> Self {
        if !self.covered {
            self.cleared = match previous {
                Some(previous) if previous.covered => Some(now),
                Some(previous) => previous.cleared,
                None => None,
            };
        }
        self
    }

    /// Whether the window's picture shows Android only at `now`, with no
    /// window of the client's own over it.
    #[cfg(any(windows, test))]
    pub(crate) fn android_only(&self, now: Instant) -> bool {
        !self.covered
            && self
                .cleared
                .is_none_or(|at| now.saturating_duration_since(at) >= COVER_CLEAR)
    }
}

/// The panel's latest [`PanelView`]; `None` while the panel does not show
/// Android's picture.
pub(crate) type PanelWatch = Arc<Mutex<Option<PanelView>>>;

/// Puts what the panel showed in this frame into `watch`.
pub(crate) fn publish_view(watch: &PanelWatch, view: Option<PanelView>, now: Instant) {
    let mut shared = watch.lock().unwrap();
    let view = view.map(|view| view.after(shared.as_ref(), now));
    if *shared != view {
        *shared = view;
    }
}

/// What the panel shows about the host.
#[derive(Clone, Debug, Default)]
pub(crate) struct HostStatus {
    /// Listening on these; empty while starting or after a failure.
    pub listening: Vec<SocketAddr>,
    /// This host's certificate, grouped for reading.
    pub fingerprint: String,
    pub pairing: Option<PairingStatus>,
    pub sessions: Vec<SessionStatus>,
    pub devices: Vec<Device>,
    /// Why sharing could not start, or the last thing that failed.
    pub error: Option<String>,
    /// The host has stopped.
    pub stopped: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct PairingStatus {
    pub link: String,
    pub expires: SystemTime,
}

#[derive(Clone, Debug)]
pub(crate) struct SessionStatus {
    pub id: u64,
    pub name: String,
    pub address: SocketAddr,
    pub can_control: bool,
    /// The six digits both screens show.
    pub safety_number: String,
    /// The device paired in this session.
    pub newly_paired: bool,
    pub stats: SessionStats,
    pub started: Instant,
}

pub(crate) enum HostCommand {
    OpenPairing,
    ClosePairing,
    Revoke(String),
    SetCanControl(String, bool),
    Disconnect(u64),
    /// The control file of the games and the game in front.
    Scheme {
        controls: String,
        package: Option<String>,
    },
    Stop,
}

/// Sharing, while it is on. Dropping it stops the server and closes every
/// session.
pub(crate) struct RemoteHost {
    commands: mpsc::UnboundedSender<HostCommand>,
    status: Arc<Mutex<HostStatus>>,
    thread: Option<thread::JoinHandle<()>>,
}

impl RemoteHost {
    /// Starts sharing the engine of `engine`. `directory` is `<state>/remote`.
    pub(crate) fn start(
        engine: EngineLink,
        directory: PathBuf,
        options: HostOptions,
        repaint: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        let adapter = options.adapter.clone();
        let open: encode::OpenEncoder = Arc::new(move |choice, config| {
            remote_codec::open_encoder_on(choice, config, adapter.as_deref())
        });
        Self::start_with(engine, directory, options, repaint, open)
    }

    pub(crate) fn start_with(
        engine: EngineLink,
        directory: PathBuf,
        options: HostOptions,
        repaint: Arc<dyn Fn() + Send + Sync>,
        open: encode::OpenEncoder,
    ) -> Self {
        let (commands, receiver) = mpsc::unbounded_channel();
        let status = Arc::new(Mutex::new(HostStatus::default()));
        let shared_status = status.clone();
        let thread = thread::Builder::new()
            .name("remote host".into())
            .spawn(move || {
                let fail = |error: String| {
                    let mut status = shared_status.lock().unwrap();
                    status.error = Some(error);
                    status.stopped = true;
                };
                let runtime = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => runtime,
                    Err(error) => return fail(error.to_string()),
                };
                runtime.block_on(async {
                    let identity = match devices::identity(&directory, &options.name) {
                        Ok(identity) => identity,
                        Err(error) => return fail(error.to_string()),
                    };
                    let listeners = match server::listen(&options).await {
                        Ok(listeners) => listeners,
                        Err(error) => return fail(error),
                    };
                    let devices = devices::Devices::load(&directory);
                    let mut host = match server::Host::new(
                        identity,
                        devices,
                        options,
                        engine,
                        open,
                        shared_status.clone(),
                        repaint.clone(),
                    ) {
                        Ok(host) => host,
                        Err(error) => return fail(error),
                    };
                    host.listening = listeners
                        .iter()
                        .filter_map(|l| l.local_addr().ok())
                        .collect();
                    let host = Arc::new(Mutex::new(host));
                    server::run(host, listeners, receiver).await;
                });
                let mut status = shared_status.lock().unwrap();
                status.stopped = true;
                status.listening.clear();
                status.sessions.clear();
                drop(status);
                repaint();
            })
            .ok();
        Self {
            commands,
            status,
            thread,
        }
    }

    pub(crate) fn status(&self) -> HostStatus {
        self.status.lock().unwrap().clone()
    }

    pub(crate) fn send(&self, command: HostCommand) {
        let _ = self.commands.send(command);
    }
}

impl Drop for RemoteHost {
    fn drop(&mut self) {
        let _ = self.commands.send(HostCommand::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The name of this computer, for the other side's screen.
pub(crate) fn computer_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .filter(|name| !name.trim().is_empty())
        .or_else(|| {
            std::fs::read_to_string("/etc/hostname")
                .ok()
                .map(|name| name.trim().to_owned())
                .filter(|name| !name.is_empty())
        })
        .unwrap_or_else(|| "RustEmuDroid".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(covered: bool) -> PanelView {
        PanelView {
            window: 1,
            rect: [0, 0, 1600, 900],
            rotation: 0,
            covered,
            cleared: None,
        }
    }

    #[test]
    fn the_window_picture_comes_back_only_after_the_client_windows_stay_away() {
        let watch = PanelWatch::default();
        let start = Instant::now();
        let at = |ms| start + std::time::Duration::from_millis(ms);
        publish_view(&watch, Some(view(false)), at(0));
        let shown = |ms| watch.lock().unwrap().unwrap().android_only(at(ms));
        assert!(shown(0), "never covered: the window at once");
        // A window of the client opens over the picture: off at once.
        publish_view(&watch, Some(view(true)), at(100));
        assert!(!shown(100));
        // Still open, with no frame drawn for a long time.
        assert!(!shown(5_000));
        // It closes; the window's picture waits for the clear time.
        publish_view(&watch, Some(view(false)), at(6_000));
        assert!(!shown(6_000));
        assert!(!shown(6_000 + COVER_CLEAR.as_millis() as u64 - 1));
        // A tooltip blinks before the time is up: it starts again.
        publish_view(&watch, Some(view(true)), at(6_300));
        publish_view(&watch, Some(view(false)), at(6_350));
        publish_view(&watch, Some(view(false)), at(6_500));
        assert!(!shown(6_700));
        assert!(shown(6_350 + COVER_CLEAR.as_millis() as u64));
        // The panel stops showing Android, then shows it again.
        publish_view(&watch, None, at(8_000));
        assert!(watch.lock().unwrap().is_none());
        publish_view(&watch, Some(view(false)), at(8_100));
        assert!(shown(8_100));
    }
}
