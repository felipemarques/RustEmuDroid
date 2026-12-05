//! APK files dropped on the window are installed in this window's Android.
//!
//! While files are dragged over the window, a layer says what dropping them
//! does. Dropped `.apk` files wait in a queue and are installed one after
//! the other, each in a thread of its own, through the ADB serial of this
//! window's Android (never another instance's), once Android is ready; a
//! window without Android starts it. A notice at the bottom shows each file:
//! waiting, installing, installed with a button that opens the app, or why
//! Android refused it.
//!
//! Bundles of several APKs (`.xapk`, `.apks`, `.apkm`) are refused with a
//! message: installing them needs the right split APKs chosen for this
//! Android and, for some, game data copied to Android's storage, which a
//! plain installation of every file inside does not do.
//!
//! Where the system gives no dropped files to the window (a Linux Wayland
//! session), nothing happens on a drop and the **Install APK** button stays
//! the way to install.

use super::{ERROR, Launcher, MINT, MUTED, PANEL, apk_install, theme};
use crate::ui::i18n::Locale;
use eframe::egui::{self, RichText, vec2};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};

#[cfg(test)]
mod tests;

/// How long the notice stays once nothing is left to do.
const NOTICE_TIME: Duration = Duration::from_secs(20);

/// What a dropped file is, by its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Apk,
    /// Several APKs in one archive.
    Bundle,
    Other,
}

pub(super) fn kind(path: &Path) -> Kind {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    match extension.as_deref() {
        Some("apk") => Kind::Apk,
        Some("xapk" | "apks" | "apkm") => Kind::Bundle,
        _ => Kind::Other,
    }
}

/// Where this window's Android is, for the queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Android {
    /// On screen with Home prepared: APKs can be installed.
    Ready,
    /// Starting: the queue waits.
    Starting,
    /// Off or shutting down: what waits is given up.
    Off,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum State {
    Waiting,
    Installing,
    Installed {
        /// The package the APK declares, when it could be read and it has
        /// an activity a launcher opens.
        package: Option<String>,
    },
    Opening,
    Opened,
    Failed(String),
}

/// One dropped file and what became of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Entry {
    /// The file's name, as shown.
    pub name: String,
    pub path: PathBuf,
    pub state: State,
}

/// What the worker found.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Installed {
        package: Option<String>,
    },
    Failed(String),
    /// Android refused an APK with 32-bit code only, and this image runs
    /// 64-bit apps only: the window offers the Android 11 profile.
    ThirtyTwoBit {
        abis: Vec<String>,
    },
}

/// The files of the current drops and the queue.
#[derive(Default)]
pub(super) struct ApkDrop {
    pub(super) entries: Vec<Entry>,
    /// Indexes of [`Self::entries`] waiting for Android, in order.
    queue: VecDeque<usize>,
    /// The entry being installed and its worker's answer.
    running: Option<(usize, Receiver<Outcome>)>,
    /// The entry being opened and Android's answer.
    opening: Option<(usize, Receiver<Result<(), String>>)>,
    /// When there was last something to do.
    idle_since: Option<Instant>,
}

impl ApkDrop {
    /// Adds dropped files: APKs join the queue, the others get the reason
    /// they are not installed. Returns how many APKs joined.
    pub(super) fn add(&mut self, paths: impl IntoIterator<Item = PathBuf>, l: Locale) -> usize {
        if !self.busy() {
            // A new drop after the last one ended starts a fresh list.
            self.entries.clear();
        }
        self.idle_since = None;
        let mut added = 0;
        for path in paths {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.to_string_lossy().into_owned());
            let state = match kind(&path) {
                Kind::Apk => {
                    self.queue.push_back(self.entries.len());
                    added += 1;
                    State::Waiting
                }
                Kind::Bundle => State::Failed(text::bundle(l).to_owned()),
                Kind::Other => State::Failed(text::only_apk(l).to_owned()),
            };
            self.entries.push(Entry { name, path, state });
        }
        added
    }

    /// Something is waiting, being installed or being opened.
    pub(super) fn busy(&self) -> bool {
        !self.queue.is_empty() || self.running.is_some() || self.opening.is_some()
    }

    /// The next APK to install, once Android is ready and nothing else is
    /// being installed. With Android off, every waiting APK is given up.
    pub(super) fn next(&mut self, android: Android, l: Locale) -> Option<(usize, PathBuf)> {
        if self.running.is_some() {
            return None;
        }
        match android {
            Android::Ready => {
                let index = self.queue.pop_front()?;
                let entry = &mut self.entries[index];
                entry.state = State::Installing;
                Some((index, entry.path.clone()))
            }
            Android::Starting => None,
            Android::Off => {
                for index in self.queue.drain(..) {
                    self.entries[index].state = State::Failed(text::android_off(l).to_owned());
                }
                None
            }
        }
    }

    pub(super) fn started(&mut self, index: usize, answer: Receiver<Outcome>) {
        self.running = Some((index, answer));
    }

    /// The worker's answer, once it is there.
    fn take_outcome(&mut self) -> Option<(usize, Outcome)> {
        let (index, answer) = self.running.as_ref()?;
        let outcome = match answer.try_recv() {
            Ok(outcome) => outcome,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => Outcome::Failed(String::new()),
        };
        let index = *index;
        self.running = None;
        Some((index, outcome))
    }

    pub(super) fn finish(&mut self, index: usize, outcome: &Outcome, l: Locale) {
        let Some(entry) = self.entries.get_mut(index) else {
            return;
        };
        entry.state = match outcome {
            Outcome::Installed { package } => State::Installed {
                package: package.clone(),
            },
            Outcome::Failed(reason) if reason.is_empty() => {
                State::Failed(text::interrupted(l).to_owned())
            }
            Outcome::Failed(reason) => State::Failed(reason.clone()),
            Outcome::ThirtyTwoBit { abis } => {
                State::Failed(crate::controls::thirty_two_bit_message(abis, l))
            }
        };
    }

    fn poll_opening(&mut self) {
        let Some((index, answer)) = &self.opening else {
            return;
        };
        let state = match answer.try_recv() {
            Ok(Ok(())) => State::Opened,
            Ok(Err(error)) => State::Failed(error),
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => State::Failed(String::new()),
        };
        let index = *index;
        self.opening = None;
        if let Some(entry) = self.entries.get_mut(index) {
            entry.state = state;
        }
    }

    /// Clears the notice and gives up what waits.
    fn dismiss(&mut self) {
        self.queue.clear();
        self.entries
            .retain(|entry| matches!(entry.state, State::Installing | State::Opening));
        if self.entries.is_empty() {
            self.idle_since = None;
        }
    }

    /// The notice goes away [`NOTICE_TIME`] after the last thing to do.
    fn expire(&mut self, ctx: &egui::Context, hovered: bool) {
        if self.busy() || self.entries.is_empty() || hovered {
            self.idle_since = None;
            return;
        }
        let since = *self.idle_since.get_or_insert_with(Instant::now);
        let left = NOTICE_TIME.saturating_sub(since.elapsed());
        if left.is_zero() {
            self.entries.clear();
            self.idle_since = None;
        } else {
            ctx.request_repaint_after(left);
        }
    }
}

/// Installs `apk` in the Android behind `link`, which must still be the
/// virtual device at `avd`.
pub(super) fn install_one(link: &apk_install::Link, avd: &Path, apk: &Path, l: Locale) -> Outcome {
    if !apk.is_file() {
        return Outcome::Failed(text::unreadable(l).to_owned());
    }
    if !apk_install::same_session(link, avd) {
        return Outcome::Failed(text::session_changed(l).to_owned());
    }
    let package = apk_install::package_of(apk);
    let reply = apk_install::install(link, apk);
    let answer = apk_install::install_reply(&reply);
    if answer == apk_install::InstallReply::NoMatchingAbis
        && let Some(abis) = crate::controls::thirty_two_bit_abis(apk, &reply)
    {
        // Asked only now: what this profile's Android runs.
        let abilist32 = apk_install::adb(link, ["shell", "getprop", "ro.product.cpu.abilist32"])
            .unwrap_or_default();
        if !crate::controls::runs_32_bit_apps(&abilist32) {
            return Outcome::ThirtyTwoBit { abis };
        }
    }
    match apk_install::reason(&answer, l) {
        None => Outcome::Installed {
            // Offered to open only when Android has something to open.
            package: package.filter(|package| apk_install::has_launcher(link, package)),
        },
        Some(reason) => Outcome::Failed(reason),
    }
}

/// What the user did in the notice.
enum Click {
    Open(usize),
    Close,
}

impl Launcher {
    /// Where this window's Android is, for dropped APKs.
    fn android_for_drop(&self) -> Android {
        if self.closing || self.stopping() {
            Android::Off
        } else if self.playing && self.home_ready && self.controls.is_some() {
            Android::Ready
        } else if self.play || self.playing || self.task.is_some() {
            Android::Starting
        } else {
            Android::Off
        }
    }

    /// The ADB serial and the virtual device of this window's Android.
    fn drop_target(&self) -> Option<(apk_install::Link, PathBuf)> {
        let controls = self.controls.as_ref()?;
        let (adb, serial) = controls.adb_target();
        Some((apk_install::Link { adb, serial }, controls.avd().to_owned()))
    }

    /// Files dragged over and dropped on the window, the queue and the
    /// notice. Called once a frame, after the window's own content.
    pub(super) fn apk_drop_frame(&mut self, ctx: &egui::Context) {
        let l = self.config.locale;
        let (hovered, dropped): (Vec<PathBuf>, Vec<PathBuf>) = ctx.input(|i| {
            (
                i.raw
                    .hovered_files
                    .iter()
                    .filter_map(|file| file.path.clone())
                    .collect(),
                i.raw
                    .dropped_files
                    .iter()
                    .filter_map(|file| file.path.clone())
                    .collect(),
            )
        });
        if !dropped.is_empty() && !self.closing {
            let added = self.apk_drop.add(dropped, l);
            // Android starts if it is off; the APKs wait for it.
            if added > 0 && !self.playing && !self.play && self.task.is_none() {
                self.start(false);
            }
        }
        self.poll_apk_drop(ctx);
        let mut hovered_notice = false;
        // While files are dragged over the window, the layer alone says
        // what a drop does.
        let click = if !hovered.is_empty() && !self.closing {
            self.show_drop_layer(ctx, &hovered);
            None
        } else {
            self.show_drop_notice(ctx, &mut hovered_notice)
        };
        match click {
            Some(Click::Open(index)) => self.open_dropped(index, ctx),
            Some(Click::Close) => self.apk_drop.dismiss(),
            None => {}
        }
        self.apk_drop.expire(ctx, hovered_notice);
    }

    fn poll_apk_drop(&mut self, ctx: &egui::Context) {
        let l = self.config.locale;
        self.apk_drop.poll_opening();
        if let Some((index, outcome)) = self.apk_drop.take_outcome() {
            self.apk_drop.finish(index, &outcome, l);
            if let Outcome::ThirtyTwoBit { abis } = outcome
                && let Some(entry) = self.apk_drop.entries.get(index)
            {
                self.offer_thirty_two_bit(entry.path.clone(), abis);
            }
        }
        let android = self.android_for_drop();
        if let Some((index, apk)) = self.apk_drop.next(android, l) {
            match self.drop_target() {
                Some((link, avd)) => {
                    let (tx, rx) = mpsc::channel();
                    let ctx = ctx.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(install_one(&link, &avd, &apk, l));
                        ctx.request_repaint();
                    });
                    self.apk_drop.started(index, rx);
                }
                None => self.apk_drop.finish(
                    index,
                    &Outcome::Failed(text::android_off(l).to_owned()),
                    l,
                ),
            }
        }
        if self.apk_drop.busy() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    pub(super) fn open_dropped(&mut self, index: usize, ctx: &egui::Context) {
        let l = self.config.locale;
        if self.apk_drop.opening.is_some() || self.android_for_drop() != Android::Ready {
            return;
        }
        let Some((link, _)) = self.drop_target() else {
            return;
        };
        let Some(entry) = self.apk_drop.entries.get_mut(index) else {
            return;
        };
        let State::Installed {
            package: Some(package),
        } = &entry.state
        else {
            return;
        };
        let package = package.clone();
        entry.state = State::Opening;
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(apk_install::open(&link, &package, l));
            ctx.request_repaint();
        });
        self.apk_drop.opening = Some((index, rx));
    }

    /// The layer over the whole window while files are dragged over it.
    fn show_drop_layer(&self, ctx: &egui::Context, hovered: &[PathBuf]) {
        let l = self.config.locale;
        let kinds: Vec<Kind> = hovered.iter().map(|path| kind(path)).collect();
        let (title, detail) = if kinds.contains(&Kind::Apk) {
            let detail = match self.android_for_drop() {
                Android::Ready => text::installs_here(l),
                Android::Starting => text::installs_when_ready(l),
                Android::Off => text::starts_android(l),
            };
            (text::drop_to_install(l), detail)
        } else if kinds.contains(&Kind::Bundle) {
            (text::cannot_install(l), text::bundle(l))
        } else {
            (text::cannot_install(l), text::only_apk(l))
        };
        let rect = ctx.content_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("apk-drop-layer"),
        ));
        painter.rect_filled(rect, 0., egui::Color32::from_black_alpha(205));
        let accent = theme::accent();
        painter.rect_stroke(
            rect.shrink(14.),
            theme::corner(14),
            egui::Stroke::new(3_f32, accent),
            egui::StrokeKind::Inside,
        );
        let center = rect.center();
        painter.text(
            center - vec2(0., 16.),
            egui::Align2::CENTER_CENTER,
            title,
            theme::strong(ctx, 26.),
            theme::TEXT,
        );
        painter.text(
            center + vec2(0., 20.),
            egui::Align2::CENTER_CENTER,
            detail,
            egui::FontId::proportional(15.),
            theme::TEXT_SOFT,
        );
    }

    /// The notice of the dropped files. `hovered`: the pointer is on it.
    fn show_drop_notice(&self, ctx: &egui::Context, hovered: &mut bool) -> Option<Click> {
        let drop = &self.apk_drop;
        if drop.entries.is_empty() {
            return None;
        }
        let l = self.config.locale;
        let can_open = self.android_for_drop() == Android::Ready && drop.opening.is_none();
        let total = drop.entries.len();
        let mut click = None;
        let response = egui::Area::new("apk-drop-notice".into())
            .anchor(egui::Align2::CENTER_BOTTOM, vec2(-23., -18.))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style())
                    .fill(PANEL)
                    .corner_radius(theme::corner(10))
                    .show(ui, |ui| {
                        ui.set_max_width(440.);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(text::title(l))
                                    .font(theme::strong(ui.ctx(), 14.))
                                    .color(theme::TEXT),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("×").on_hover_text(text::close(l)).clicked()
                                    {
                                        click = Some(Click::Close);
                                    }
                                },
                            );
                        });
                        for (index, entry) in drop.entries.iter().enumerate() {
                            ui.add_space(4.);
                            let name = if total > 1 {
                                format!("{}/{total}  {}", index + 1, entry.name)
                            } else {
                                entry.name.clone()
                            };
                            ui.label(RichText::new(name).color(theme::TEXT_SOFT));
                            ui.horizontal_wrapped(|ui| match &entry.state {
                                State::Waiting => {
                                    let waiting = if self.android_for_drop() == Android::Ready {
                                        text::queued(l)
                                    } else {
                                        text::waiting_android(l)
                                    };
                                    ui.label(RichText::new(waiting).color(MUTED));
                                }
                                State::Installing => {
                                    ui.spinner();
                                    ui.label(RichText::new(text::installing(l)).color(MUTED));
                                }
                                State::Opening => {
                                    ui.spinner();
                                    ui.label(RichText::new(text::opening(l)).color(MUTED));
                                }
                                State::Installed { package } => {
                                    ui.label(RichText::new(text::installed(l)).color(MINT));
                                    if package.is_some()
                                        && ui
                                            .add_enabled(can_open, egui::Button::new(text::open(l)))
                                            .clicked()
                                    {
                                        click = Some(Click::Open(index));
                                    }
                                }
                                State::Opened => {
                                    ui.label(RichText::new(text::opened(l)).color(MINT));
                                }
                                State::Failed(reason) => {
                                    let reason = if reason.is_empty() {
                                        text::interrupted(l)
                                    } else {
                                        reason
                                    };
                                    ui.label(RichText::new(reason).color(ERROR));
                                }
                            });
                        }
                    });
            });
        *hovered = response.response.contains_pointer();
        click
    }
}

pub(super) mod text {
    use crate::ui::i18n::Locale;

    pub(super) fn drop_to_install(l: Locale) -> &'static str {
        l.pick(
            "Solte para instalar",
            "Drop to install",
            "Suelta para instalar",
        )
    }

    pub(super) fn cannot_install(l: Locale) -> &'static str {
        l.pick(
            "Este arquivo não pode ser instalado",
            "This file cannot be installed",
            "Este archivo no se puede instalar",
        )
    }

    pub(super) fn installs_here(l: Locale) -> &'static str {
        l.pick(
            "Os arquivos .apk são instalados no Android desta janela.",
            "The .apk files are installed in this window's Android.",
            "Los archivos .apk se instalan en el Android de esta ventana.",
        )
    }

    pub(super) fn installs_when_ready(l: Locale) -> &'static str {
        l.pick(
            "Os arquivos .apk são instalados assim que o Android estiver pronto.",
            "The .apk files are installed as soon as Android is ready.",
            "Los archivos .apk se instalan en cuanto Android esté listo.",
        )
    }

    pub(super) fn starts_android(l: Locale) -> &'static str {
        l.pick(
            "O Android desta janela inicia e os arquivos .apk são instalados nele.",
            "This window's Android starts and the .apk files are installed in it.",
            "El Android de esta ventana se inicia y los archivos .apk se instalan en él.",
        )
    }

    pub(super) fn only_apk(l: Locale) -> &'static str {
        l.pick(
            "Só arquivos .apk podem ser instalados.",
            "Only .apk files can be installed.",
            "Solo se pueden instalar archivos .apk.",
        )
    }

    pub(super) fn bundle(l: Locale) -> &'static str {
        l.pick(
            "Pacotes com vários APKs (.xapk, .apks, .apkm) ainda não são aceitos. Use o arquivo .apk do app.",
            "Bundles of several APKs (.xapk, .apks, .apkm) are not supported yet. Use the app's .apk file.",
            "Los paquetes con varios APK (.xapk, .apks, .apkm) aún no se admiten. Usa el archivo .apk de la aplicación.",
        )
    }

    pub(super) fn title(l: Locale) -> &'static str {
        l.pick("Instalar APK", "Install APK", "Instalar APK")
    }

    pub(super) fn close(l: Locale) -> &'static str {
        l.pick("Fechar", "Close", "Cerrar")
    }

    pub(super) fn queued(l: Locale) -> &'static str {
        l.pick("Na fila", "Queued", "En cola")
    }

    pub(super) fn waiting_android(l: Locale) -> &'static str {
        l.pick(
            "Esperando o Android ficar pronto",
            "Waiting for Android to be ready",
            "Esperando a que Android esté listo",
        )
    }

    pub(super) fn installing(l: Locale) -> &'static str {
        l.pick("Instalando…", "Installing…", "Instalando…")
    }

    pub(super) fn installed(l: Locale) -> &'static str {
        l.pick("Instalado", "Installed", "Instalado")
    }

    pub(super) fn open(l: Locale) -> &'static str {
        l.pick("Abrir", "Open", "Abrir")
    }

    pub(super) fn opening(l: Locale) -> &'static str {
        l.pick("Abrindo…", "Opening…", "Abriendo…")
    }

    pub(super) fn opened(l: Locale) -> &'static str {
        l.pick("Aberto", "Opened", "Abierto")
    }

    pub(super) fn android_off(l: Locale) -> &'static str {
        l.pick(
            "O Android desta janela não está ligado. Inicie-o e solte o arquivo de novo.",
            "This window's Android is not running. Start it and drop the file again.",
            "El Android de esta ventana no está en marcha. Inícialo y vuelve a soltar el archivo.",
        )
    }

    pub(super) fn unreadable(l: Locale) -> &'static str {
        l.pick(
            "Não foi possível ler o arquivo.",
            "The file could not be read.",
            "No se ha podido leer el archivo.",
        )
    }

    pub(super) fn session_changed(l: Locale) -> &'static str {
        l.pick(
            "A sessão do Android mudou.",
            "The Android session changed.",
            "La sesión de Android ha cambiado.",
        )
    }

    pub(super) fn interrupted(l: Locale) -> &'static str {
        l.pick(
            "A instalação foi interrompida.",
            "The installation was interrupted.",
            "Se ha interrumpido la instalación.",
        )
    }
}
