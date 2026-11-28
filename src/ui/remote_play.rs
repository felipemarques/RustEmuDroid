//! Remote play in the launcher: sharing this Android (the host window and
//! the server behind it) and showing another computer's Android (the client
//! view), with the pieces of the panel that lead there.
use super::{ERROR, Launcher, MUTED, PANEL, remote_connect::ConnectDialog, remote_panel, theme};
use crate::remote::{
    EngineLink, HostCommand, RemoteHost,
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
                                .color(theme::ACCENT),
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
