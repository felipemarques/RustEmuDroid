//! Remote play in the launcher: sharing this Android (the host window and
//! the server behind it) and showing another computer's Android (the client
//! view), with the pieces of the panel that lead there.
use super::{ERROR, Launcher, MUTED, PANEL, remote_connect::ConnectDialog, remote_panel, theme};
use crate::remote::{
    EngineLink, HostCommand, PanelView, PanelWatch, RemoteHost,
    client::{ClientOptions, ClientState, RemoteView, Target, describe_refusal},
    computer_name,
};
use eframe::egui::{self, RichText};
use remote_core::proto::Quality;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

/// The remote play state of the launcher.
#[derive(Default)]
pub(super) struct RemoteUi {
    /// The engine of the Android that runs here, once its display is open.
    pub engine: Option<EngineLink>,
    pub host: Option<RemoteHost>,
    pub panel_open: bool,
    qr: remote_panel::QrCache,
    pub connect: Option<ConnectDialog>,
    pub view: Option<RemoteView>,
    scheme: SchemeWatch,
    /// Sharing starts by itself once Android is ready (a setting).
    pub share_when_ready: bool,
    /// A pairing link given on the command line, to connect to at once.
    pub pending_link: Option<String>,
    /// Where the panel shows Android, for the sessions that send the
    /// window's picture.
    pub panel: PanelWatch,
    /// The frames the panel receives, for the sessions while the window
    /// gives no picture.
    pub frames: Arc<crate::remote::PanelFrames>,
    /// Measurements: when the host's lines were printed last.
    stats_printed: Option<Instant>,
}

/// Sends the host's control schemes and the game in front to the sessions
/// when they change.
#[derive(Default)]
struct SchemeWatch {
    checked: Option<Instant>,
    package: Option<String>,
    modified: Option<SystemTime>,
}

impl RemoteUi {
    /// Android here stopped: sharing ends with it.
    pub(super) fn engine_gone(&mut self) {
        self.engine = None;
        self.host = None;
        self.scheme = SchemeWatch::default();
    }
}

fn directory(state: &str) -> PathBuf {
    crate::remote::devices::directory(Path::new(state.trim()))
}

impl Launcher {
    fn start_sharing(&mut self, ctx: &egui::Context) {
        let Some(engine) = self.remote.engine.clone() else {
            return;
        };
        let mut options = self.config.remote.host_options(computer_name());
        // The encoder of the card the engine renders on.
        options.adapter = Some(self.config.hardware.adapter.clone()).filter(|a| !a.is_empty());
        options.panel = Some(self.remote.panel.clone());
        options.panel_frames = Some(self.remote.frames.clone());
        let repaint = {
            let ctx = ctx.clone();
            Arc::new(move || ctx.request_repaint()) as Arc<dyn Fn() + Send + Sync>
        };
        self.remote.scheme = SchemeWatch::default();
        self.remote.host = Some(RemoteHost::start(
            engine,
            directory(&self.config.state),
            options,
            repaint,
        ));
    }

    /// Measurements (`RUSTEMUDROID_REMOTE_STATS`): the host's address and
    /// certificate once, then a line per session every second.
    fn print_host_stats(&mut self, ctx: &egui::Context) {
        let Some(host) = &self.remote.host else {
            self.remote.stats_printed = None;
            return;
        };
        if std::env::var_os("RUSTEMUDROID_REMOTE_STATS").is_none() {
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(250));
        if self
            .remote
            .stats_printed
            .is_some_and(|at| at.elapsed() < Duration::from_secs(1))
        {
            return;
        }
        let status = host.status();
        if status.listening.is_empty() {
            return;
        }
        if self.remote.stats_printed.is_none() {
            let addresses: Vec<String> = status.listening.iter().map(|a| a.to_string()).collect();
            println!(
                "remote_host listening={} fingerprint={}",
                addresses.join(","),
                status.fingerprint.replace(' ', "")
            );
        }
        self.remote.stats_printed = Some(Instant::now());
        if let Some(view) = *self.remote.panel.lock().unwrap() {
            let [left, top, right, bottom] = view.rect;
            println!(
                "remote_host_panel window={} rect={left},{top},{right},{bottom} rotation={}",
                view.window, view.rotation
            );
        }
        crate::remote::cli::print_host_stats(&status);
    }

    /// Once per frame, after the panel is drawn: where it showed Android.
    pub(super) fn publish_panel_view(&mut self, frame: &eframe::Frame) {
        let sharing = self.remote.host.is_some();
        let tap = sharing.then(|| self.remote.frames.clone());
        if let Some(display) = &mut self.display {
            display.set_frame_tap(tap);
        }
        let rect = self.display.as_mut().and_then(|d| d.take_shown_rect());
        let rotation = self.display.as_ref().map_or(0, |d| d.rotation());
        // Another computer's Android over the panel is not this one's.
        let view = rect
            .filter(|_| self.remote.view.is_none())
            .and_then(|rect| {
                Some(PanelView {
                    window: window_handle(frame)?,
                    rect,
                    rotation,
                })
            });
        let mut shared = self.remote.panel.lock().unwrap();
        if *shared != view {
            *shared = view;
        }
    }

    /// Once per frame: the remote windows and what keeps the host current.
    pub(super) fn remote_frame(&mut self, ctx: &egui::Context) {
        let locale = self.config.locale;
        if let Some(link) = self.remote.pending_link.take() {
            match super::remote_connect::check_link(&link, SystemTime::now(), locale) {
                Ok(link) => self.connect_remote(Target::Pair(link), ctx),
                Err(error) => {
                    self.status = error;
                    self.failed = true;
                }
            }
        }
        if std::mem::take(&mut self.remote.share_when_ready)
            && self.remote.host.is_none()
            && self.remote.engine.is_some()
        {
            self.start_sharing(ctx);
        }
        self.watch_scheme(ctx);
        self.print_host_stats(ctx);
        if self.remote.panel_open {
            let mut open = true;
            let actions = remote_panel::show(
                ctx,
                &mut open,
                self.remote.host.as_ref(),
                self.remote.engine.is_some(),
                &mut self.remote.qr,
                locale,
            );
            self.remote.panel_open = open;
            for action in actions {
                match action {
                    remote_panel::PanelAction::StartSharing => self.start_sharing(ctx),
                    remote_panel::PanelAction::StopSharing => self.remote.host = None,
                    remote_panel::PanelAction::Host(command) => {
                        if let Some(host) = &self.remote.host {
                            host.send(command);
                        }
                    }
                    remote_panel::PanelAction::OpenConnect => self.open_remote_connect(),
                    remote_panel::PanelAction::OpenHelp => {
                        self.open_help(super::help::HelpTab::Remote)
                    }
                }
            }
        }
        if let Some(dialog) = &mut self.remote.connect {
            let mut open = true;
            let chosen = dialog.show(ctx, &mut open, locale);
            if let Some(target) = chosen {
                self.connect_remote(target, ctx);
                open = false;
            }
            if !open {
                self.remote.connect = None;
            }
        }
    }

    pub(super) fn open_remote_connect(&mut self) {
        self.remote.connect = Some(ConnectDialog::new(directory(&self.config.state)));
    }

    pub(super) fn connect_remote(&mut self, target: Target, ctx: &egui::Context) {
        let remote = &self.config.remote;
        let options = ClientOptions {
            directory: directory(&self.config.state),
            name: computer_name(),
            quality: Quality {
                max_height: remote.max_height,
                max_fps: remote.max_fps,
                max_bitrate_kbps: remote.max_bitrate_kbps,
            },
        };
        self.remote.view = Some(RemoteView::open(target, options, ctx));
    }

    fn watch_scheme(&mut self, ctx: &egui::Context) {
        let (Some(host), Some(EngineLink::Avd { avd, .. })) =
            (&self.remote.host, &self.remote.engine)
        else {
            return;
        };
        let watch = &mut self.remote.scheme;
        if watch
            .checked
            .is_some_and(|at| at.elapsed() < Duration::from_secs(2))
        {
            return;
        }
        watch.checked = Some(Instant::now());
        let file = avd.join("touch-maps.json");
        let modified = std::fs::metadata(&file).and_then(|m| m.modified()).ok();
        let package = self
            .controls
            .as_mut()
            .and_then(|controls| controls.foreground_package(ctx).map(str::to_owned));
        if modified == watch.modified && package == watch.package {
            return;
        }
        let controls = std::fs::read_to_string(&file).unwrap_or_default();
        watch.modified = modified;
        watch.package.clone_from(&package);
        host.send(HostCommand::Scheme { controls, package });
    }

    /// The other computer's Android in the panel, while connected; true when
    /// it took the panel.
    pub(super) fn show_remote_view(&mut self, ctx: &egui::Context, interactive: bool) -> bool {
        let locale = self.config.locale;
        let Some(view) = &mut self.remote.view else {
            return false;
        };
        let state = view.state();
        let mut disconnect = false;
        egui::TopBottomPanel::top("remote-view-bar")
            .frame(egui::Frame::new().fill(PANEL).inner_margin(6))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let name = view.host_name();
                    let title = if name.is_empty() {
                        locale.pick("Conectando…", "Connecting…", "Conectando…").to_owned()
                    } else {
                        name
                    };
                    ui.label(RichText::new(title).strong());
                    match &state {
                        ClientState::Connecting => {
                            ui.spinner();
                        }
                        ClientState::Connected => {
                            let stats = view.stats();
                            let mut line = format!("{}×{} · {:.0} FPS", stats.width, stats.height, stats.fps);
                            if let Some(p50) = stats.latency_p50_ms {
                                line.push_str(&format!(
                                    " · {} {p50:.0} ms",
                                    locale.pick("atraso", "latency", "latencia")
                                ));
                            }
                            if let Some(rtt) = stats.rtt_ms {
                                line.push_str(&format!(" · RTT {rtt:.1} ms"));
                            }
                            ui.label(RichText::new(line).color(MUTED));
                            if !view.can_control() {
                                ui.label(RichText::new(locale.pick("só assistindo", "watching only", "solo mirando")).color(MUTED));
                            }
                        }
                        ClientState::Refused(reason) => {
                            ui.colored_label(ERROR, describe_refusal(*reason, locale));
                        }
                        ClientState::Failed(error) => {
                            ui.colored_label(
                                ERROR,
                                format!(
                                    "{} {error}",
                                    locale.pick("A conexão falhou:", "The connection failed:", "La conexión falló:")
                                ),
                            );
                        }
                        ClientState::Closed => {
                            ui.label(locale.pick("O PC encerrou a sessão.", "The computer ended the session.", "El equipo cerró la sesión."));
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let label = if matches!(state, ClientState::Connecting | ClientState::Connected) {
                            locale.pick("Desconectar", "Disconnect", "Desconectar")
                        } else {
                            locale.pick("Fechar", "Close", "Cerrar")
                        };
                        if ui.add(theme::button(label)).clicked() {
                            disconnect = true;
                        }
                        let safety = view.safety_number();
                        if !safety.is_empty() && matches!(view.target, Target::Pair(_)) {
                            ui.label(
                                RichText::new(format!(
                                    "{} {safety}",
                                    locale.pick("Número de segurança:", "Safety number:", "Número de seguridad:")
                                ))
                                .strong()
                                .color(theme::accent_text()),
                            )
                            .on_hover_text(locale.pick(
                                "O PC mostra os mesmos 6 dígitos ao lado deste aparelho. Se forem outros, desconecte.",
                                "The computer shows the same 6 digits next to this device. If they differ, disconnect.",
                                "El equipo muestra los mismos 6 dígitos junto a este dispositivo. Si son otros, desconecta.",
                            ));
                        }
                    });
                });
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(egui::Color32::BLACK))
            .show(ctx, |ui| {
                if matches!(state, ClientState::Connected | ClientState::Connecting) {
                    view.show(ui, interactive, locale);
                }
            });
        if disconnect {
            self.remote.view = None;
        }
        true
    }
}

/// The client's top-level window.
#[cfg(windows)]
fn window_handle(frame: &eframe::Frame) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match frame.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
        _ => None,
    }
}

#[cfg(not(windows))]
fn window_handle(_: &eframe::Frame) -> Option<isize> {
    None
}
