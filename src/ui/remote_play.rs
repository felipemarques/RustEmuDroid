//! Remote play in the launcher: sharing this Android (the host window and
//! the server behind it), with the pieces of the panel that lead there.
//! Another computer's Android shows in a window of its own, the remote
//! window ([`super::remote_app`]).
use super::{Launcher, remote_panel};
use crate::remote::{EngineLink, HostCommand, PanelView, PanelWatch, RemoteHost, computer_name};
use eframe::egui;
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
    scheme: SchemeWatch,
    /// Sharing starts by itself once Android is ready (a setting).
    pub share_when_ready: bool,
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
    /// Whether the controls were on when last sent.
    on: Option<bool>,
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
        let view = rect.and_then(|rect| {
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
    }

    /// "Connect to another computer": the remote window, in front if it is
    /// open already.
    pub(super) fn open_remote_connect(&mut self) {
        let Some(base) = self.prefs_file.parent().map(Path::to_owned) else {
            return;
        };
        if let Err(error) = super::remote_app::open(&base, self.config.locale) {
            self.status = error.to_string();
            self.failed = true;
        }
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
        // Controls turned off here are off for the sessions too.
        let on = self
            .display
            .as_ref()
            .is_none_or(|display| display.mapping.controls_on());
        if modified == watch.modified && package == watch.package && watch.on == Some(on) {
            return;
        }
        watch.modified = modified;
        watch.package.clone_from(&package);
        watch.on = Some(on);
        host.send(HostCommand::Scheme {
            controls: shared_controls(&file, on),
            package,
        });
    }
}

/// The control file the sessions get: empty while the controls are off, so
/// that a device passes keys to Android as they are, as this computer does.
fn shared_controls(file: &Path, on: bool) -> String {
    if on {
        std::fs::read_to_string(file).unwrap_or_default()
    } else {
        String::new()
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
    fn controls_turned_off_are_not_shared() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("touch-maps.json");
        assert_eq!(shared_controls(&file, true), "");
        std::fs::write(&file, "{\"game\": {}}").unwrap();
        assert_eq!(shared_controls(&file, true), "{\"game\": {}}");
        assert_eq!(shared_controls(&file, false), "");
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
