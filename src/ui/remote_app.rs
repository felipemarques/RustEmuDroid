//! RustEmuDroid Remote: another computer's Android in a window of its own,
//! apart from this computer's Android. The window lists the computers this
//! one is paired with and takes a pairing link; once connected it shows the
//! other computer's screen, and Disconnect brings the list back. It starts
//! no Android. `rustemudroid remote` opens it, and so do "Connect to
//! another computer" in the RustEmuDroid window, "Open RustEmuDroid Remote"
//! in the manager's tray menu and the window's own shortcut, which its
//! "Create shortcut" button makes.
use super::{
    ERROR, INK, MUTED, PANEL, chrome,
    look::Look,
    remote_connect::{self, ConnectDialog},
    settings::RemoteConfig,
    theme,
};
use crate::{
    Result,
    locale::Locale,
    remote::{
        client::{ClientOptions, ClientState, RemoteView, Target, describe_refusal},
        computer_name, devices,
    },
    toolbar::Tool,
};
use eframe::egui::{self, Align, Align2, FontId, Layout, RichText, Sense, ViewportCommand, vec2};
use remote_core::proto::Quality;
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

/// The window's title, which also finds it to bring it to the front.
pub(crate) const TITLE: &str = "RustEmuDroid Remote";
/// The name the desktop knows the window by (its entry in the Linux
/// applications menu has the same name).
const APP_ID: &str = "rustemudroid-remote";
const VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));
/// How long the reason for a session without sound shows in full; after
/// that a short note stays, with the reason on hover.
const SOUND_NOTICE: Duration = Duration::from_secs(15);
/// How often the window reads the look chosen in another window again.
const LOOK_CHECK: Duration = Duration::from_secs(2);
/// Held by the remote window of a data folder while it is open, so the tray
/// and "Connect to another computer" bring that one forward.
const LOCK: &str = "remote-window.lock";
/// The process of the window that holds [`LOCK`].
const PID: &str = "remote-window.pid";

/// Takes the data folder's remote window lock, when no other window holds it.
fn claim(base: &Path) -> Option<std::fs::File> {
    std::fs::create_dir_all(base).ok()?;
    let lock = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(base.join(LOCK))
        .ok()?;
    lock.try_lock().ok()?;
    std::fs::write(base.join(PID), std::process::id().to_string()).ok()?;
    Some(lock)
}

/// What the window takes from the data folder's settings file.
struct Saved {
    locale: Option<Locale>,
    look: Look,
    quality: Quality,
    /// `<profile>/remote`: the paired computers and their control schemes,
    /// the same the RustEmuDroid window uses.
    directory: PathBuf,
}

fn saved(base: &Path) -> Saved {
    let value: serde_json::Value = std::fs::read(base.join(crate::launcher_prefs::FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let field = |name: &str| value.get(name).cloned();
    let remote: RemoteConfig = field("remote")
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default();
    Saved {
        locale: field("locale").and_then(|value| serde_json::from_value(value).ok()),
        look: field("look")
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default(),
        quality: Quality {
            max_height: remote.max_height,
            max_fps: remote.max_fps,
            max_bitrate_kbps: remote.max_bitrate_kbps,
        },
        directory: devices::directory(&crate::remote::cli::profile(base)),
    }
}

/// Opens the window on the data folder `base`; with `link`, it connects to
/// that pairing link at once. Without one, when the folder's window is open
/// already, that window comes forward instead.
pub(crate) fn run(base: PathBuf, link: Option<String>, locale: Option<Locale>) -> Result<()> {
    let _claim = match claim(&base) {
        Some(claim) => Some(claim),
        // Opened again (its shortcut, say): the open window comes forward.
        None if link.is_none() && super::manager::tray::held(&base.join(LOCK)) => {
            show(&base, locale.unwrap_or_default(), true)?;
            return Ok(());
        }
        // With a link to connect to, a second window opens; the first stays
        // the one brought forward.
        None => None,
    };
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../assets/rustemudroid.png"))?;
    let brand = egui::ColorImage::from_rgba_unmultiplied(
        [icon.width as usize, icon.height as usize],
        &icon.rgba,
    );
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE)
            .with_app_id(APP_ID)
            .with_decorations(false)
            .with_icon(icon)
            .with_inner_size([1080.0, 680.0])
            .with_min_inner_size([480.0, 400.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    let saved = saved(&base);
    let locale = locale.or(saved.locale).unwrap_or_default();
    let shortcut = if crate::instances::cli::remote_shortcut_present(&base) {
        Shortcut::Present
    } else {
        Shortcut::Missing
    };
    eframe::run_native(
        TITLE,
        options,
        Box::new(move |creation| {
            let brand = super::install_window(creation, brand);
            Ok(Box::new(RemoteApp {
                brand,
                base,
                shortcut,
                locale,
                look: saved.look,
                connect: ConnectDialog::new(saved.directory.clone()),
                directory: saved.directory,
                quality: saved.quality,
                view: None,
                pending_link: link,
                sound_seen: None,
                next_look: Instant::now() + LOOK_CHECK,
            }))
        }),
    )?;
    Ok(())
}

/// Brings the remote window of `base` to the front (Windows), or opens one.
pub(super) fn open(base: &Path, locale: Locale) -> Result<()> {
    show(base, locale, false).map(drop)
}

/// [`open`], for a caller that knows a window it started is still
/// `starting`: then it starts no other. Returns the process started.
pub(super) fn show(
    base: &Path,
    locale: Locale,
    starting: bool,
) -> Result<Option<std::process::Child>> {
    if super::manager::tray::held(&base.join(LOCK)) {
        // Open (or coming up): only Windows lets one program raise another's.
        #[cfg(windows)]
        if let Some(window) = std::fs::read_to_string(base.join(PID))
            .ok()
            .and_then(|pid| pid.trim().parse().ok())
            .and_then(crate::instances::windows_desktop::main_window)
        {
            crate::instances::windows_desktop::bring_to_front(window);
        }
        return Ok(None);
    }
    if starting {
        return Ok(None);
    }
    let mut command = std::process::Command::new(crate::update::program()?);
    command
        .arg("--state-dir")
        .arg(base)
        .args(["--lang", locale.tag(), "remote"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: the window is the program's own, not a console.
        command.creation_flags(0x0800_0000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Not tied to the window that opened it.
        command.process_group(0);
    }
    Ok(Some(command.spawn()?))
}

/// The window's shortcuts on this data folder.
enum Shortcut {
    /// Not there, or made for another copy of the program or data folder.
    Missing,
    /// There already.
    Present,
    /// Just made: the files written.
    Made(Vec<PathBuf>),
    Failed(String),
}

struct RemoteApp {
    brand: super::brand::Brand,
    /// The data folder.
    base: PathBuf,
    shortcut: Shortcut,
    locale: Locale,
    look: Look,
    directory: PathBuf,
    quality: Quality,
    connect: ConnectDialog,
    view: Option<RemoteView>,
    /// A pairing link from the command line, to connect to at once.
    pending_link: Option<String>,
    /// When the reason for a session without sound first showed.
    sound_seen: Option<Instant>,
    /// When to read the colour chosen in Settings again.
    next_look: Instant,
}

impl RemoteApp {
    fn connect_to(&mut self, target: Target, ctx: &egui::Context) {
        let options = ClientOptions {
            directory: self.directory.clone(),
            name: computer_name(),
            quality: self.quality.clone(),
        };
        self.view = Some(RemoteView::open(target, options, ctx));
        self.sound_seen = None;
    }

    /// Back to the list, which now has the computer just paired.
    fn disconnect(&mut self, ctx: &egui::Context) {
        self.view = None;
        self.connect = ConnectDialog::new(self.directory.clone());
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
    }

    fn connect_page(&mut self, ctx: &egui::Context) {
        let locale = self.locale;
        let mut chosen = None;
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.inner_margin(24))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space((ui.available_height() * 0.08).min(48.));
                        ui.label(theme::heading(
                            ui,
                            locale.pick(
                                "Jogar no Android de outro PC",
                                "Play another computer's Android",
                                "Jugar en el Android de otro equipo",
                            ),
                            22.,
                        ));
                        ui.add_space(14.);
                        let width = ui.available_width().min(560.);
                        ui.allocate_ui(vec2(width, 0.), |ui| {
                            theme::glass(ui, 18, 20, 0.6, |ui| {
                                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                                    chosen = self.connect.body(ui, locale);
                                });
                            });
                        });
                        ui.add_space(12.);
                        self.shortcut_row(ui, locale);
                    });
                });
            });
        if let Some(target) = chosen {
            self.connect_to(target, ctx);
        }
    }

    /// "Create shortcut", or where the shortcut is once it exists.
    fn shortcut_row(&mut self, ui: &mut egui::Ui, locale: Locale) {
        let place = if cfg!(windows) {
            locale.pick(
                "Na área de trabalho e no menu Iniciar, para abrir esta janela sem abrir o Android deste PC.",
                "On the desktop and in the Start menu, to open this window without starting this computer's Android.",
                "En el escritorio y en el menú Inicio, para abrir esta ventana sin iniciar el Android de este equipo.",
            )
        } else {
            locale.pick(
                "No menu de aplicativos, para abrir esta janela sem abrir o Android deste PC.",
                "In the applications menu, to open this window without starting this computer's Android.",
                "En el menú de aplicaciones, para abrir esta ventana sin iniciar el Android de este equipo.",
            )
        };
        let created = locale.pick("Atalho criado", "Shortcut created", "Acceso directo creado");
        match &self.shortcut {
            Shortcut::Missing | Shortcut::Failed(_) => {
                let button = theme::button(locale.pick(
                    "Criar atalho",
                    "Create shortcut",
                    "Crear acceso directo",
                ))
                .small();
                if ui.add(button).on_hover_text(place).clicked() {
                    self.shortcut = match crate::instances::cli::remote_shortcut(&self.base, locale)
                    {
                        Ok(paths) => Shortcut::Made(paths),
                        Err(error) => Shortcut::Failed(error.to_string()),
                    };
                }
                if let Shortcut::Failed(error) = &self.shortcut {
                    ui.colored_label(ERROR, error);
                }
            }
            Shortcut::Present => {
                ui.label(RichText::new(created).size(12.).color(MUTED))
                    .on_hover_text(place);
            }
            Shortcut::Made(paths) => {
                ui.label(RichText::new(format!("{created}:")).size(12.).color(MUTED));
                for path in paths {
                    ui.label(
                        RichText::new(path.display().to_string())
                            .size(12.)
                            .color(MUTED),
                    );
                }
            }
        }
    }

    fn title_bar(&mut self, ctx: &egui::Context, fullscreen: bool, resizing: bool) {
        let locale = self.locale;
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let connected = self.view.is_some();
        // Over the lit page the light shows through; over Android it is opaque.
        let fill = if connected {
            theme::RAIL
        } else {
            theme::RAIL_GLASS
        };
        egui::TopBottomPanel::top("remote-title-bar")
            .exact_height(40.)
            .frame(
                egui::Frame::NONE
                    .fill(fill)
                    .stroke(egui::Stroke::new(1_f32, theme::LINE))
                    .inner_margin(egui::Margin::symmetric(5, 0)),
            )
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let caption = ui.interact(rect, ui.id().with("caption"), Sense::click_and_drag());
                if !fullscreen && !resizing {
                    if caption.double_clicked() {
                        ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
                    } else if caption.drag_started_by(egui::PointerButton::Primary) {
                        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                }
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.;
                    let (brand, _) = ui.allocate_exact_size(vec2(200., 32.), Sense::hover());
                    let painter = ui.painter();
                    let icon = egui::Rect::from_center_size(
                        brand.left_center() + vec2(18., 0.),
                        vec2(27., 27.),
                    );
                    painter.image(
                        self.brand.id(),
                        icon,
                        egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                        egui::Color32::WHITE,
                    );
                    let name = brand.left_center() + vec2(38., -6.);
                    painter.text(
                        name,
                        Align2::LEFT_CENTER,
                        TITLE,
                        theme::display(ctx, 15.),
                        INK,
                    );
                    painter.text(
                        name + vec2(0., 14.),
                        Align2::LEFT_CENTER,
                        VERSION,
                        FontId::proportional(10.),
                        MUTED,
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if Tool::Close.button(ui, locale) {
                            ctx.send_viewport_cmd(ViewportCommand::Close);
                        }
                        if !fullscreen {
                            let size = if maximized {
                                Tool::Restore
                            } else {
                                Tool::Maximize
                            };
                            if size.button(ui, locale) {
                                ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
                            }
                        }
                        if Tool::Minimize.button(ui, locale) {
                            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                        }
                        if connected && Tool::Fullscreen.button(ui, locale) {
                            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!fullscreen));
                        }
                    });
                });
            });
    }
}

impl eframe::App for RemoteApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // A colour chosen in another window of the data folder shows here too.
        if Instant::now() >= self.next_look {
            self.look = super::manager::saved_look(&self.base);
            self.next_look = Instant::now() + LOOK_CHECK;
        }
        ctx.request_repaint_after(LOOK_CHECK);
        theme::set_look(ctx, self.look);
        self.brand.follow(ctx, self.look.accent);
        if let Some(link) = self.pending_link.take() {
            match remote_connect::check_link(&link, SystemTime::now(), self.locale) {
                Ok(link) => self.connect_to(Target::Pair(link), ctx),
                Err(error) => self.connect.set_error(error),
            }
        }
        let fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        if self.view.is_some() && fullscreen_key(ctx) {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!fullscreen));
        }
        let resizing = chrome::handle_resize(ctx);
        let reveal = ctx.input(|i| i.pointer.hover_pos().is_some_and(|p| p.y < 42.));
        if self.view.is_none() {
            theme::backdrop(
                &ctx.layer_painter(egui::LayerId::background()),
                ctx.content_rect(),
            );
        }
        if !fullscreen || reveal || self.view.is_none() {
            self.title_bar(ctx, fullscreen, resizing);
        }
        match &mut self.view {
            Some(view) => {
                if show_view(ctx, view, !resizing, self.locale, &mut self.sound_seen) {
                    self.disconnect(ctx);
                }
            }
            None => self.connect_page(ctx),
        }
    }
}

/// F11 pressed in this frame (not a key repeat).
fn fullscreen_key(ctx: &egui::Context) -> bool {
    ctx.input(|i| {
        i.events.iter().any(|event| {
            matches!(
                event,
                egui::Event::Key {
                    key: crate::toolbar::FULLSCREEN_KEY,
                    pressed: true,
                    repeat: false,
                    ..
                }
            )
        })
    })
}

/// The other computer's Android with a bar above it: its name, the
/// session's state and measurements, and Disconnect. True when the person
/// asked to disconnect or close.
fn show_view(
    ctx: &egui::Context,
    view: &mut RemoteView,
    interactive: bool,
    locale: Locale,
    sound_seen: &mut Option<Instant>,
) -> bool {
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
                        if let Some(problem) = view.sound_problem() {
                            let full = problem.text(locale);
                            let seen = *sound_seen.get_or_insert_with(Instant::now);
                            let left = SOUND_NOTICE.saturating_sub(seen.elapsed());
                            let short = if left.is_zero() {
                                locale.pick("sem som", "no sound", "sin sonido").to_owned()
                            } else {
                                ctx.request_repaint_after(left);
                                full.clone()
                            };
                            ui.add(egui::Label::new(RichText::new(short).color(MUTED)).truncate())
                                .on_hover_text(full);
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
                        locale.pick("Voltar", "Back", "Volver")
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
    disconnect
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_window_of_a_data_folder_is_the_one_brought_forward() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().join("data");
        let lock = base.join(LOCK);
        assert!(!super::super::manager::tray::held(&lock));
        // Another window's process is coming up: nothing else starts.
        assert!(show(&base, Locale::EnUs, true).unwrap().is_none());
        let first = claim(&base).expect("the first window takes the folder");
        assert_eq!(
            std::fs::read_to_string(base.join(PID)).unwrap(),
            std::process::id().to_string()
        );
        assert!(super::super::manager::tray::held(&lock));
        // A second window does not take it, and a click starts no third.
        assert!(claim(&base).is_none());
        assert!(show(&base, Locale::EnUs, false).unwrap().is_none());
        drop(first);
        assert!(!super::super::manager::tray::held(&lock));
        assert!(claim(&base).is_some());
    }

    #[test]
    fn the_window_takes_the_data_folder_settings() {
        let temp = tempfile::tempdir().unwrap();
        // Without a settings file: the defaults, and the folder's own profile.
        let fresh = saved(temp.path());
        assert_eq!(fresh.locale, None);
        assert_eq!(fresh.directory, devices::directory(temp.path()));
        let defaults = RemoteConfig::default();
        assert_eq!(fresh.quality.max_fps, defaults.max_fps);
        let profile = temp.path().join("profile");
        std::fs::write(
            temp.path().join(crate::launcher_prefs::FILE),
            serde_json::to_vec(&serde_json::json!({
                "locale": "es-es",
                "state": profile,
                "remote": {"max_fps": 30, "max_height": 720},
            }))
            .unwrap(),
        )
        .unwrap();
        let chosen = saved(temp.path());
        assert_eq!(chosen.locale, Some(Locale::EsEs));
        assert_eq!(chosen.directory, devices::directory(&profile));
        assert_eq!(chosen.quality.max_fps, 30);
        assert_eq!(chosen.quality.max_height, 720);
    }
}
