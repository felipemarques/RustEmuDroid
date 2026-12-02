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
                "remote_host_panel window={} rect={left},{top},{right},{bottom} rotation={} covered={}",
                view.window, view.rotation, view.covered
            );
        }
        crate::remote::cli::print_host_stats(&status);
    }

    /// Once per frame, after everything over the panel is drawn: where it
    /// showed Android, and whether the client's own windows cover it.
    pub(super) fn publish_panel_view(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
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
                    covered: client_ui_over(ctx, rect),
                    cleared: None,
                })
            });
        crate::remote::publish_view(&self.remote.panel, view, Instant::now());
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

/// Whether the client draws anything of its own over the picture at `rect`
/// (physical pixels of the window's client area) in this frame: a window,
/// dialog, menu, popup or tooltip, or the window's bars laid over the
/// picture in fullscreen. What the panel draws on the picture itself (the
/// controls' key hints, the picture) is part of the play picture.
fn client_ui_over(ctx: &egui::Context, rect: [i32; 4]) -> bool {
    let scale = ctx.pixels_per_point();
    let picture = egui::Rect::from_min_max(
        egui::pos2(rect[0] as f32 / scale, rect[1] as f32 / scale),
        egui::pos2(rect[2] as f32 / scale, rect[3] as f32 / scale),
    )
    // Something that only touches the picture's edge does not cover it.
    .shrink(1.0);
    if !picture.is_positive() {
        return false;
    }
    // The panels leave less room than the picture takes: bars lie over it.
    if !ctx.available_rect().expand(1.0).contains_rect(picture) {
        return true;
    }
    let layers: Vec<egui::LayerId> = ctx.memory(|memory| {
        memory
            .layer_ids()
            .filter(|id| id.order != egui::Order::Background)
            .collect()
    });
    let transforms: Vec<_> = layers
        .iter()
        .map(|id| ctx.layer_transform_to_global(*id))
        .collect();
    ctx.graphics(|graphics| {
        layers.iter().zip(transforms).any(|(id, transform)| {
            graphics.get(*id).is_some_and(|list| {
                list.all_entries().any(|clipped| {
                    if matches!(clipped.shape, egui::Shape::Noop) {
                        return false;
                    }
                    let shown = clipped
                        .shape
                        .visual_bounding_rect()
                        .intersect(clipped.clip_rect);
                    let shown = transform.map_or(shown, |t| t * shown);
                    shown.is_positive() && shown.intersects(picture)
                })
            })
        })
    })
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether `client_ui_over` finds something of the client's own over
    /// `picture` (pixels, at one pixel per point) in a frame of a 1000×600
    /// window: the panel draws the picture and a key hint on it, then
    /// `draw` adds whatever else.
    fn covered(bars: bool, picture: [i32; 4], draw: impl Fn(&egui::Context)) -> bool {
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000., 600.),
            )),
            ..Default::default()
        };
        let mut found = false;
        // Windows know their size from the second frame on.
        for _ in 0..3 {
            let _ = ctx.run(input.clone(), |ctx| {
                if bars {
                    egui::TopBottomPanel::top("bar").show(ctx, |ui| ui.label("tools"));
                }
                egui::CentralPanel::default().show(ctx, |ui| {
                    let [left, top, right, bottom] = picture.map(|v| v as f32);
                    let rect =
                        egui::Rect::from_min_max(egui::pos2(left, top), egui::pos2(right, bottom));
                    ui.painter()
                        .rect_filled(rect, 0., egui::Color32::DARK_GREEN);
                    ui.painter()
                        .circle_filled(rect.center(), 20., egui::Color32::WHITE);
                });
                draw(ctx);
                found = client_ui_over(ctx, picture);
            });
        }
        found
    }

    #[test]
    fn only_the_client_own_windows_over_the_picture_cover_it() {
        let picture = [100, 50, 900, 500];
        // The picture with its key hint: Android's picture to share.
        assert!(!covered(false, picture, |_| {}));
        // A window or dialog over it.
        assert!(covered(false, picture, |ctx| {
            egui::Window::new("Settings")
                .fixed_pos([300., 200.])
                .show(ctx, |ui| ui.label("theme"));
        }));
        // A tooltip or menu over it.
        assert!(covered(false, picture, |ctx| {
            egui::Area::new("tip".into())
                .order(egui::Order::Tooltip)
                .fixed_pos([880., 480.])
                .show(ctx, |ui| ui.label("Settings"));
        }));
        // A window beside the picture leaves it alone.
        assert!(!covered(false, picture, |ctx| {
            egui::Area::new("beside".into())
                .order(egui::Order::Middle)
                .fixed_pos([910., 510.])
                .show(ctx, |ui| ui.label("x"));
        }));
        // Fullscreen: the bars shown over the picture cover it; with the
        // picture below them, they do not.
        assert!(covered(true, [0, 0, 1000, 600], |_| {}));
        assert!(!covered(true, [0, 60, 1000, 600], |_| {}));
    }
}
