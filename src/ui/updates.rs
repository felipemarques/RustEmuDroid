//! New versions in the windows (the Android window and the manager): the
//! question asked once, the button or line that says a version is out until
//! **Later**, the update itself (asking first when Androids are open), and
//! **What's new** once after an update. See `crate::update`.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

use eframe::egui::{self, Align, Layout, RichText};

use super::theme;
use crate::{
    instances::{self, session},
    locale::Locale,
    update::{
        self, Answer, Saved,
        checkout::{self, Checkout},
        install, text,
    },
};

/// How this program can be updated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    /// Its release is downloaded, checked and put in place.
    Release,
    /// It was built from a copy of the source code: pulled and built again.
    Checkout(Checkout),
    /// Only the release page: no release key in this build, no archive for
    /// this system, or a folder this user cannot write to.
    DownloadOnly,
}

impl Mode {
    fn detect() -> Self {
        let Ok(program) = update::program() else {
            return Self::DownloadOnly;
        };
        if let Some(checkout) = checkout::detect(&program) {
            return Self::Checkout(checkout);
        }
        let writable = program
            .parent()
            .is_some_and(|dir| tempfile::tempfile_in(dir).is_ok());
        if writable
            && install::release_key().is_some()
            && install::archive(update::CURRENT).is_some()
        {
            Self::Release
        } else {
            Self::DownloadOnly
        }
    }
}

/// What the window does for the update.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Event {
    /// Shut this window's own Android down (and stay open).
    StopOwnAndroid,
    /// Close, and start this program again from the file at this path.
    Restart(PathBuf),
}

enum Stage {
    Idle,
    /// Androids are open: the person decides.
    Ask(usize),
    /// Waiting for the Androids to close; then the update goes on, and
    /// restarts at once when `restart`.
    Waiting {
        restart: bool,
        next: Instant,
        left: usize,
    },
    Working {
        version: String,
        status: Arc<Mutex<String>>,
        done: mpsc::Receiver<Result<PathBuf, String>>,
        restart: bool,
    },
    Installed(PathBuf),
    Failed {
        version: String,
        error: String,
    },
}

pub(crate) struct Updates {
    base: PathBuf,
    /// The profile of this window's own Android.
    pub own: Option<PathBuf>,
    saved: Saved,
    next_read: Instant,
    checker: update::Checker,
    ask_now: bool,
    /// What **Check now** found.
    report: Option<Result<String, String>>,
    mode: Mode,
    stage: Stage,
    whats_new: Option<String>,
    /// The update's dialog is open.
    open: bool,
    /// Android is on screen in this window: nothing opens over it by
    /// itself. The first question and What's new wait behind the title-bar
    /// button, which opens them when clicked.
    pub quiet: bool,
    events: Vec<Event>,
    /// The window's language, for the texts of the update's thread.
    locale: Locale,
    /// Only with a test server on this computer (`RUSTEMUDROID_UPDATE_URL`).
    test: Option<TestRun>,
}

/// What waits behind the title-bar button while Android is on screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Waiting {
    Question,
    WhatsNew,
}

/// The live test of the update, against a release server on this computer:
/// `RUSTEMUDROID_UPDATE_TEST_ACCEPT=1` answers yes, updates as soon as a
/// version is out and restarts; `RUSTEMUDROID_UPDATE_TEST_SHOTS=<folder>`
/// saves a picture of the window (its own drawing, nothing else of the
/// screen) when each dialog first shows.
#[derive(Default)]
struct TestRun {
    accept: bool,
    shots: Option<PathBuf>,
    /// Pictures asked for, and those saved.
    taken: Vec<String>,
    saved: Vec<String>,
    /// The dialog on screen and since when (a picture waits until it has
    /// faded in).
    showing: Option<(String, Instant)>,
}

impl TestRun {
    fn from_environment() -> Option<Self> {
        if !update::local_test_server() {
            return None;
        }
        Some(Self {
            accept: std::env::var("RUSTEMUDROID_UPDATE_TEST_ACCEPT").is_ok_and(|v| v == "1"),
            shots: std::env::var_os("RUSTEMUDROID_UPDATE_TEST_SHOTS").map(PathBuf::from),
            taken: Vec::new(),
            saved: Vec::new(),
            showing: None,
        })
    }

    /// The dialog `name` is past its picture (or none is taken).
    fn done_with(&self, name: &str) -> bool {
        self.shots.is_none() || self.saved.iter().any(|saved| saved == name)
    }
}

impl Updates {
    pub(crate) fn new(base: PathBuf) -> Self {
        let (saved, show) = update::started(&base);
        Self {
            base,
            own: None,
            saved,
            next_read: Instant::now() + Duration::from_secs(2),
            checker: Default::default(),
            ask_now: false,
            report: None,
            mode: Mode::detect(),
            stage: Stage::Idle,
            whats_new: if show { update::whats_new() } else { None },
            open: false,
            quiet: false,
            events: Vec::new(),
            locale: Locale::default(),
            test: TestRun::from_environment(),
        }
    }

    /// Opens the update's dialog (the icon's menu asked for it).
    pub(crate) fn open(&mut self) {
        self.open = true;
    }

    /// **Look for new versions**, as saved.
    pub(crate) fn checking(&self) -> bool {
        self.saved.check == Some(true)
    }

    pub(crate) fn set_checking(&mut self, on: bool) {
        self.saved = update::change(&self.base, |saved| saved.check = Some(on)).0;
    }

    /// **Check now**.
    pub(crate) fn check_now(&mut self) {
        self.ask_now = true;
        self.report = None;
    }

    /// A line about the last **Check now**, for Settings.
    pub(crate) fn report(&self, l: Locale) -> Option<String> {
        if self.ask_now || self.checker.busy() {
            return Some(l.pick("Procurando…", "Looking…", "Buscando…").to_owned());
        }
        Some(match self.report.as_ref()? {
            Ok(version) if update::newer(version, update::CURRENT) => text::is_out(l, version),
            Ok(_) => format!(
                "RustEmuDroid {}: {}",
                update::CURRENT,
                l.pick(
                    "esta é a versão mais recente.",
                    "this is the latest version.",
                    "esta es la versión más reciente.",
                )
            ),
            Err(error) => format!(
                "{}: {error}",
                l.pick(
                    "Não foi possível procurar",
                    "Could not look",
                    "No se ha podido buscar",
                )
            ),
        })
    }

    /// The Androids of the data folder that are open; this window's own
    /// counts only while its Android runs (the window stays).
    fn androids(&self) -> Vec<PathBuf> {
        update::open_androids(&self.base)
            .into_iter()
            .filter(|root| match &self.own {
                Some(own) if instances::same_folder(root, own) => session::android_running(root),
                _ => true,
            })
            .collect()
    }

    /// Something to show: a version out (not closed with **Later**), an
    /// update under way or done, or one waiting for a restart.
    pub(crate) fn wants_attention(&self) -> bool {
        !matches!(self.stage, Stage::Idle)
            || self.saved.line().is_some()
            || self.saved.restart_pending()
            || self.waiting().is_some()
    }

    /// The question or What's new, held back while Android is on screen.
    fn waiting(&self) -> Option<Waiting> {
        if !self.quiet || self.open {
            None
        } else if self.saved.check.is_none() {
            Some(Waiting::Question)
        } else if self.whats_new.is_some() {
            Some(Waiting::WhatsNew)
        } else {
            None
        }
    }

    /// Once a frame, before the window's own panels: reads the shared file,
    /// asks when due and follows the update.
    pub(crate) fn poll(&mut self, ctx: &egui::Context) -> Vec<Event> {
        if Instant::now() >= self.next_read {
            self.saved = Saved::read(&self.base);
            self.next_read = Instant::now() + Duration::from_secs(2);
        }
        let ask_now = std::mem::take(&mut self.ask_now);
        match self.checker.tick(&self.base, ask_now) {
            Some(Answer::Asked(result)) => {
                self.report = Some(result);
                self.saved = Saved::read(&self.base);
            }
            Some(Answer::Background) => self.saved = Saved::read(&self.base),
            None => {}
        }
        if ask_now && !self.checker.busy() && self.report.is_none() {
            // Another window of the data folder was already asking.
            self.ask_now = true;
        }
        self.follow();
        self.test_frame(ctx);
        ctx.request_repaint_after(
            if self.checker.busy() || !matches!(self.stage, Stage::Idle) {
                Duration::from_millis(250)
            } else {
                Duration::from_secs(2)
            },
        );
        std::mem::take(&mut self.events)
    }

    fn follow(&mut self) {
        if let Stage::Waiting { restart, next, .. } = &self.stage {
            if Instant::now() < *next {
                return;
            }
            let restart = *restart;
            let left = self.androids().len();
            if left == 0 {
                self.start(restart);
            } else {
                self.stage = Stage::Waiting {
                    restart,
                    next: Instant::now() + Duration::from_secs(1),
                    left,
                };
            }
            return;
        }
        let Stage::Working {
            done,
            restart,
            version,
            ..
        } = &self.stage
        else {
            return;
        };
        let (restart, version) = (*restart, version.clone());
        match done.try_recv() {
            Ok(Ok(program)) => {
                let installed = version.clone();
                self.saved = update::change(&self.base, |saved| {
                    saved.installed = Some(installed);
                })
                .0;
                if restart {
                    self.events.push(Event::Restart(program.clone()));
                }
                self.stage = Stage::Installed(program);
                self.open = true;
            }
            Ok(Err(error)) => {
                self.stage = Stage::Failed { version, error };
                self.open = true;
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                self.stage = Stage::Failed {
                    version,
                    error: "the update stopped".into(),
                };
            }
        }
    }

    /// The live test's answers and pictures.
    fn test_frame(&mut self, ctx: &egui::Context) {
        let Some(test) = &mut self.test else { return };
        if let Some(dir) = &test.shots {
            let saved = &mut test.saved;
            ctx.input(|input| {
                for event in &input.raw.events {
                    if let egui::Event::Screenshot {
                        image, user_data, ..
                    } = event
                        && let Some(name) = user_data
                            .data
                            .as_ref()
                            .and_then(|data| data.downcast_ref::<String>())
                    {
                        let _ = std::fs::create_dir_all(dir);
                        let path = dir.join(format!("{name}.png"));
                        if let Err(error) = save_png(&path, image) {
                            eprintln!("RustEmuDroid: {}: {error}", path.display());
                        }
                        let suffix = format!("-{}", update::CURRENT);
                        saved.push(name.strip_suffix(&suffix).unwrap_or(name).to_owned());
                    }
                }
            });
        }
        if !test.accept {
            return;
        }
        if self.saved.check.is_none() {
            if test.done_with("question") {
                self.set_checking(true);
            }
        } else if matches!(self.stage, Stage::Idle)
            && self.saved.line().is_some()
            && self.mode != Mode::DownloadOnly
        {
            if !self.open {
                self.open = true;
            } else if test.done_with("update") {
                self.start(true);
            }
        }
    }

    /// The live test: a picture of the window as `name`, once.
    fn shot(&mut self, ctx: &egui::Context, name: &str) {
        let Some(test) = &mut self.test else { return };
        if test.shots.is_none() || test.taken.iter().any(|taken| taken == name) {
            return;
        }
        match &test.showing {
            Some((showing, since)) if showing == name => {
                if since.elapsed() < Duration::from_millis(800) {
                    return;
                }
            }
            _ => {
                test.showing = Some((name.to_owned(), Instant::now()));
                return;
            }
        }
        test.taken.push(name.to_owned());
        let name = format!("{name}-{}", update::CURRENT);
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::new(name)));
    }

    /// **Update now**: asks first when Androids are open.
    fn begin(&mut self) {
        let count = self.androids().len();
        if count > 0 {
            self.stage = Stage::Ask(count);
        } else {
            self.start(false);
        }
    }

    /// Stops every open Android of the data folder (this window's through
    /// the window itself) and updates once they are closed.
    fn stop_all(&mut self) {
        for root in self.androids() {
            match &self.own {
                Some(own) if instances::same_folder(&root, own) => {
                    self.events.push(Event::StopOwnAndroid);
                }
                _ => {
                    if let Err(error) = session::request_stop(&root) {
                        eprintln!("RustEmuDroid: {}: {error}", root.display());
                    }
                }
            }
        }
        self.wait(true);
    }

    fn wait(&mut self, restart: bool) {
        self.stage = Stage::Waiting {
            restart,
            next: Instant::now() + Duration::from_secs(1),
            left: self.androids().len(),
        };
    }

    /// The update on a thread of its own.
    fn start(&mut self, restart: bool) {
        let Some(version) = self.saved.available().map(str::to_owned) else {
            self.stage = Stage::Idle;
            return;
        };
        let program = match update::program() {
            Ok(program) => program,
            Err(error) => {
                self.stage = Stage::Failed {
                    version,
                    error: error.to_string(),
                };
                return;
            }
        };
        let status = Arc::new(Mutex::new(String::new()));
        let (send, done) = mpsc::channel();
        let mode = self.mode.clone();
        let shown = status.clone();
        let l = self.locale;
        let wanted = version.clone();
        std::thread::spawn(move || {
            let say = |line: String| {
                if let Ok(mut status) = shown.lock() {
                    *status = line;
                }
            };
            let result = match mode {
                Mode::Release => install::install(&wanted, &program, |step| {
                    say(step_text(step, l));
                }),
                Mode::Checkout(checkout) => checkout::update(&checkout, &program, l, |progress| {
                    say(match progress {
                        checkout::Progress::Pulling => l
                            .pick(
                                "Atualizando a cópia do código (git pull)…",
                                "Updating the copy of the source code (git pull)…",
                                "Actualizando la copia del código (git pull)…",
                            )
                            .to_owned(),
                        checkout::Progress::Building(line) => format!(
                            "{} {line}",
                            l.pick("Compilando:", "Building:", "Compilando:")
                        ),
                    })
                })
                .map(|()| program),
                Mode::DownloadOnly => Err("download only".into()),
            };
            let _ = send.send(result);
        });
        self.stage = Stage::Working {
            version,
            status,
            done,
            restart,
        };
        self.open = true;
    }

    /// The button in the Android window's title bar.
    pub(crate) fn pill(&mut self, ui: &mut egui::Ui, l: Locale) {
        self.locale = l;
        if !self.wants_attention() {
            return;
        }
        let label = match &self.stage {
            Stage::Idle if self.waiting() == Some(Waiting::Question) => l
                .pick("Atualizações?", "Updates?", "¿Actualizaciones?")
                .to_owned(),
            Stage::Idle if self.waiting() == Some(Waiting::WhatsNew) => {
                l.pick("Novidades", "What's new", "Novedades").to_owned()
            }
            Stage::Working { .. } | Stage::Waiting { .. } | Stage::Ask(_) => l
                .pick("Atualizando…", "Updating…", "Actualizando…")
                .to_owned(),
            Stage::Installed(_) => l
                .pick(
                    "Reiniciar para atualizar",
                    "Restart to update",
                    "Reiniciar para actualizar",
                )
                .to_owned(),
            Stage::Failed { .. } => l
                .pick(
                    "Atualização falhou",
                    "Update failed",
                    "La actualización falló",
                )
                .to_owned(),
            Stage::Idle if self.saved.restart_pending() => l
                .pick(
                    "Reiniciar para atualizar",
                    "Restart to update",
                    "Reiniciar para actualizar",
                )
                .to_owned(),
            Stage::Idle => format!(
                "{} {}",
                l.pick("Nova versão", "New version", "Nueva versión"),
                self.saved.line().unwrap_or_default()
            ),
        };
        let button = egui::Button::new(RichText::new(label).size(12.).color(theme::ACCENT_INK))
            .fill(theme::accent())
            .corner_radius(11.)
            .min_size(egui::vec2(0., 22.));
        let response = ui.add(button);
        let tip = match self.waiting() {
            Some(Waiting::Question) => l
                .pick(
                    "Procurar versões novas?",
                    "Look for new versions?",
                    "¿Buscar versiones nuevas?",
                )
                .to_owned(),
            Some(Waiting::WhatsNew) => format!(
                "{} {}",
                l.pick(
                    "Novidades da versão",
                    "What's new in",
                    "Novedades de la versión"
                ),
                update::CURRENT
            ),
            None => self
                .saved
                .line()
                .map(|version| text::is_out(l, version))
                .unwrap_or_default(),
        };
        if response.on_hover_text(tip).clicked() {
            self.open = true;
        }
    }

    /// The line under the manager's title bar.
    pub(crate) fn line(&mut self, ctx: &egui::Context, l: Locale) {
        self.locale = l;
        if !self.wants_attention() {
            return;
        }
        egui::TopBottomPanel::top("update-line")
            .exact_height(46.)
            .frame(
                egui::Frame::NONE
                    .fill(theme::SURFACE)
                    .inner_margin(egui::Margin::symmetric(16, 0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    theme::form(ui);
                    let (message, _) = self.summary(l);
                    ui.label(RichText::new(message).size(13.).color(theme::TEXT));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        self.buttons(ui, l, true);
                    });
                });
            });
    }

    /// What the line and the dialog say, and its details.
    fn summary(&self, l: Locale) -> (String, Option<String>) {
        let version = self.saved.available().unwrap_or_default().to_owned();
        match &self.stage {
            Stage::Idle if self.saved.restart_pending() => (
                text::installed(l, self.saved.installed.as_deref().unwrap_or_default()),
                None,
            ),
            Stage::Idle => (
                text::is_out(l, &version),
                Some(match &self.mode {
                    Mode::Release => l
                        .pick(
                            "O RustEmuDroid baixa a versão do GitHub, confere a assinatura dela e a põe no lugar desta. Os Androids, apps e configurações ficam como estão; a versão atual fica guardada ao lado.",
                            "RustEmuDroid downloads it from GitHub, checks its signature and puts it in place of this version. Your Androids, apps and settings stay as they are; this version is kept beside it.",
                            "RustEmuDroid la descarga de GitHub, comprueba su firma y la pone en lugar de esta versión. Tus Android, apps y ajustes se quedan como están; la versión actual se guarda al lado.",
                        )
                        .to_owned(),
                    Mode::Checkout(checkout) => format!(
                        "{} {}. {}",
                        l.pick(
                            "Este RustEmuDroid roda de uma cópia do código em",
                            "This RustEmuDroid runs from a copy of the source code in",
                            "Este RustEmuDroid se ejecuta desde una copia del código en",
                        ),
                        checkout.root.display(),
                        l.pick(
                            "Atualizar faz git pull --ff-only e compila de novo, como o atalho dela; só quando a cópia não tem mudanças suas.",
                            "Updating runs git pull --ff-only and builds it again, as its shortcut does; only when the copy has no changes of yours.",
                            "Actualizar ejecuta git pull --ff-only y la compila de nuevo, como su acceso directo; solo cuando la copia no tiene cambios tuyos.",
                        )
                    ),
                    Mode::DownloadOnly => l
                        .pick(
                            "Baixe a versão nova na página dela e ponha-a no lugar desta.",
                            "Download the new version from its page and put it in place of this one.",
                            "Descarga la versión nueva desde su página y ponla en lugar de esta.",
                        )
                        .to_owned(),
                }),
            ),
            Stage::Ask(count) => (
                format!(
                    "{count} {}",
                    l.pick(
                        "Android(s) abertos. A atualização reinicia o RustEmuDroid.",
                        "Android(s) open. The update restarts RustEmuDroid.",
                        "Android(s) abiertos. La actualización reinicia RustEmuDroid.",
                    )
                ),
                None,
            ),
            Stage::Waiting { left, restart, .. } => (
                if *restart {
                    l.pick(
                        "Parando os Androids…",
                        "Stopping the Androids…",
                        "Deteniendo los Android…",
                    )
                    .to_owned()
                } else {
                    format!(
                        "{} {left} {}",
                        l.pick(
                            "A atualização espera",
                            "The update waits for",
                            "La actualización espera a que se cierren",
                        ),
                        l.pick(
                            "Android(s) fecharem.",
                            "Android(s) to close.",
                            "Android(s).",
                        )
                    )
                },
                None,
            ),
            Stage::Working {
                version, status, ..
            } => (
                format!(
                    "{} RustEmuDroid {version}…",
                    l.pick("Instalando o", "Installing", "Instalando")
                ),
                status.lock().ok().map(|status| status.clone()),
            ),
            Stage::Installed(_) => (
                text::installed(l, self.saved.installed.as_deref().unwrap_or(&version)),
                None,
            ),
            Stage::Failed { version, error } => (
                format!(
                    "{} RustEmuDroid {version}. {}",
                    l.pick(
                        "Não foi possível instalar o",
                        "Could not install",
                        "No se ha podido instalar",
                    ),
                    l.pick(
                        "Nada mudou nesta versão.",
                        "Nothing changed in this version.",
                        "No ha cambiado nada en esta versión.",
                    )
                ),
                Some(error.clone()),
            ),
        }
    }

    /// The buttons of the line (`compact`) and of the dialog.
    fn buttons(&mut self, ui: &mut egui::Ui, l: Locale, compact: bool) {
        let version = self.saved.available().map(str::to_owned);
        let download = |version: &str| {
            if let Err(error) = update::open_page(&update::release_page(version)) {
                eprintln!("RustEmuDroid: {error}");
            }
        };
        match &self.stage {
            Stage::Idle if self.saved.restart_pending() => {
                if theme::primary(ui, true, restart_label(l)).clicked() {
                    self.restart();
                }
            }
            Stage::Idle => {
                let Some(version) = version else { return };
                if compact {
                    if ui
                        .add(theme::button(l.pick("Depois", "Later", "Más tarde")))
                        .clicked()
                    {
                        self.later(&version);
                    }
                    if theme::primary(ui, true, &text::update_to(l, &version)).clicked() {
                        self.open = true;
                    }
                    return;
                }
                if ui
                    .add(theme::button(l.pick("Depois", "Later", "Más tarde")))
                    .clicked()
                {
                    self.later(&version);
                    self.open = false;
                }
                if ui
                    .add(theme::button(l.pick(
                        "O que há de novo",
                        "What's in it",
                        "Qué trae",
                    )))
                    .clicked()
                {
                    download(&version);
                }
                if self.mode == Mode::DownloadOnly {
                    if theme::primary(ui, true, l.pick("Baixar", "Download", "Descargar")).clicked()
                    {
                        download(&version);
                        self.open = false;
                    }
                } else if theme::primary(
                    ui,
                    true,
                    l.pick("Atualizar agora", "Update now", "Actualizar ahora"),
                )
                .clicked()
                {
                    self.begin();
                }
            }
            Stage::Ask(_) => {
                if ui
                    .add(theme::button(l.pick("Cancelar", "Cancel", "Cancelar")))
                    .clicked()
                {
                    self.stage = Stage::Idle;
                }
                if ui
                    .add(theme::button(l.pick(
                        "Atualizar quando fecharem",
                        "Update when they close",
                        "Actualizar cuando se cierren",
                    )))
                    .clicked()
                {
                    self.wait(false);
                }
                if theme::primary(
                    ui,
                    true,
                    l.pick(
                        "Parar todos e atualizar",
                        "Stop all and update",
                        "Detener todos y actualizar",
                    ),
                )
                .clicked()
                {
                    self.stop_all();
                }
            }
            Stage::Waiting { .. } => {
                if ui
                    .add(theme::button(l.pick("Cancelar", "Cancel", "Cancelar")))
                    .clicked()
                {
                    self.stage = Stage::Idle;
                }
            }
            Stage::Working { .. } => {
                ui.add(egui::Spinner::new());
            }
            Stage::Installed(program) => {
                let program = program.clone();
                if !compact
                    && ui
                        .add(theme::button(l.pick("Depois", "Later", "Más tarde")))
                        .clicked()
                {
                    self.open = false;
                }
                if theme::primary(ui, true, restart_label(l)).clicked() {
                    self.events.push(Event::Restart(program));
                }
            }
            Stage::Failed { version, .. } => {
                let version = version.clone();
                if ui
                    .add(theme::button(l.pick("Fechar", "Close", "Cerrar")))
                    .clicked()
                {
                    self.stage = Stage::Idle;
                    self.open = false;
                }
                if theme::primary(ui, true, l.pick("Baixar", "Download", "Descargar")).clicked() {
                    download(&version);
                }
            }
        }
    }

    fn later(&mut self, version: &str) {
        let version = version.to_owned();
        self.saved = update::change(&self.base, |saved| saved.later = Some(version)).0;
    }

    fn restart(&mut self) {
        match update::program() {
            Ok(program) => self.events.push(Event::Restart(program)),
            Err(error) => eprintln!("RustEmuDroid: {error}"),
        }
    }

    /// The dialogs: the question asked once, **What's new** and the update.
    /// `free` says that no other dialog of the window is open.
    pub(crate) fn dialogs(&mut self, ctx: &egui::Context, l: Locale, free: bool) {
        self.locale = l;
        if !free {
            return;
        }
        if self.waiting().is_some() {
            // Behind the title-bar button until clicked.
        } else if self.saved.check.is_none() {
            self.question(ctx, l);
            self.shot(ctx, "question");
        } else if self.whats_new.is_some() {
            self.show_whats_new(ctx, l);
            self.shot(ctx, "whats-new");
        } else if self.open {
            if !self.wants_attention() {
                self.open = false;
                return;
            }
            self.dialog(ctx, l);
            let name = match self.stage {
                Stage::Idle => "update",
                Stage::Ask(_) => "ask",
                Stage::Waiting { .. } => "waiting",
                Stage::Working { .. } => "working",
                Stage::Installed(_) => "installed",
                Stage::Failed { .. } => "failed",
            };
            self.shot(ctx, name);
        }
    }

    fn question(&mut self, ctx: &egui::Context, l: Locale) {
        let mut answer = None;
        egui::Modal::new("update-question".into())
            .frame(theme::dialog_frame(24))
            .show(ctx, |ui| {
                theme::form(ui);
                ui.set_max_width(460.);
                ui.label(theme::heading(
                    ui,
                    l.pick(
                        "Procurar versões novas?",
                        "Look for new versions?",
                        "¿Buscar versiones nuevas?",
                    ),
                    20.,
                ));
                ui.add_space(6.);
                ui.add(
                    egui::Label::new(l.pick(
                        "O RustEmuDroid pode avisar quando sair uma versão nova e instalá-la com um clique.",
                        "RustEmuDroid can tell you when a new version is out, and install it with one click.",
                        "RustEmuDroid puede avisarte cuando salga una versión nueva e instalarla con un clic.",
                    ))
                    .wrap(),
                );
                ui.add_space(4.);
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "{} {}",
                            text::privacy(l),
                            l.pick(
                                "Dá para mudar em Configurações → Sistema.",
                                "You can change this in Settings → System.",
                                "Puedes cambiarlo en Configuración → Sistema.",
                            )
                        ))
                        .size(13.)
                        .color(theme::TEXT_MUTED),
                    )
                    .wrap(),
                );
                ui.add_space(12.);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::primary(
                        ui,
                        true,
                        l.pick("Sim, procurar", "Yes, look for them", "Sí, buscar"),
                    )
                    .clicked()
                    {
                        answer = Some(true);
                    }
                    if ui.add(theme::button(l.pick("Não", "No", "No"))).clicked() {
                        answer = Some(false);
                    }
                });
            });
        if let Some(on) = answer {
            self.set_checking(on);
        }
    }

    fn show_whats_new(&mut self, ctx: &egui::Context, l: Locale) {
        let Some(notes) = &self.whats_new else { return };
        let mut close = false;
        let response = egui::Modal::new("update-whats-new".into())
            .frame(theme::dialog_frame(24))
            .show(ctx, |ui| {
                theme::form(ui);
                let width = (ctx.content_rect().width() - 80.).clamp(300., 640.);
                ui.set_width(width);
                ui.label(theme::heading(
                    ui,
                    &format!(
                        "{} RustEmuDroid {}",
                        l.pick("Novidades do", "What's new in", "Novedades de"),
                        update::CURRENT
                    ),
                    20.,
                ));
                ui.add_space(8.);
                let height = (ctx.content_rect().height() - 220.).clamp(120., 420.);
                egui::ScrollArea::vertical()
                    .max_height(height)
                    .show(ui, |ui| notes_view(ui, notes));
                ui.add_space(12.);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::primary(ui, true, "OK").clicked() {
                        close = true;
                    }
                    if ui
                        .add(theme::button(l.pick(
                            "Notas completas",
                            "Full notes",
                            "Notas completas",
                        )))
                        .clicked()
                        && let Err(error) =
                            update::open_page(&update::release_page(update::CURRENT))
                    {
                        eprintln!("RustEmuDroid: {error}");
                    }
                });
            });
        if close || response.should_close() {
            self.whats_new = None;
        }
    }

    fn dialog(&mut self, ctx: &egui::Context, l: Locale) {
        let (message, details) = self.summary(l);
        let busy = matches!(self.stage, Stage::Working { .. } | Stage::Waiting { .. });
        let response = egui::Modal::new("update-dialog".into())
            .frame(theme::dialog_frame(24))
            .show(ctx, |ui| {
                theme::form(ui);
                ui.set_max_width(520.);
                ui.label(theme::heading(ui, &message, 18.));
                if let Some(details) = &details {
                    ui.add_space(6.);
                    ui.add(
                        egui::Label::new(RichText::new(details).size(13.).color(theme::TEXT_MUTED))
                            .wrap(),
                    );
                }
                ui.add_space(14.);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    self.buttons(ui, l, false);
                    if busy
                        && ui
                            .add(theme::button(l.pick("Esconder", "Hide", "Ocultar")))
                            .clicked()
                    {
                        self.open = false;
                    }
                });
            });
        if response.should_close() && !matches!(self.stage, Stage::Ask(_)) {
            self.open = false;
        }
    }
}

fn save_png(path: &std::path::Path, image: &egui::ColorImage) -> std::io::Result<()> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut encoder = png::Encoder::new(file, image.width() as u32, image.height() as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let rgb: Vec<u8> = image
        .pixels
        .iter()
        .flat_map(|pixel| [pixel.r(), pixel.g(), pixel.b()])
        .collect();
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(&rgb))
        .map_err(std::io::Error::other)
}

fn restart_label(l: Locale) -> &'static str {
    l.pick("Reiniciar agora", "Restart now", "Reiniciar ahora")
}

fn step_text(step: install::Step, l: Locale) -> String {
    match step {
        install::Step::Downloading { done, total } if total > 0 => format!(
            "{} {:.0} / {:.0} MB",
            l.pick("Baixando", "Downloading", "Descargando"),
            done as f64 / 1e6,
            total as f64 / 1e6
        ),
        install::Step::Downloading { done, .. } => format!(
            "{} {:.0} MB",
            l.pick("Baixando", "Downloading", "Descargando"),
            done as f64 / 1e6
        ),
        other => other.describe(l).unwrap_or_default(),
    }
}

/// The notes as the window shows them: headings, paragraphs and lists.
fn notes_view(ui: &mut egui::Ui, notes: &str) {
    for line in notes.lines() {
        if let Some(title) = line.strip_prefix("# ") {
            ui.label(RichText::new(title).size(15.).strong().color(theme::TEXT));
        } else if let Some(heading) = line.strip_prefix("## ") {
            ui.add_space(6.);
            ui.label(RichText::new(heading).size(14.).strong().color(theme::TEXT));
        } else if let Some(item) = line.strip_prefix("- ") {
            ui.horizontal_top(|ui| {
                ui.label(RichText::new("•").size(13.).color(theme::TEXT_MUTED));
                ui.add(
                    egui::Label::new(RichText::new(item).size(13.).color(theme::TEXT_SOFT)).wrap(),
                );
            });
        } else if line.trim().is_empty() {
            ui.add_space(4.);
        } else {
            ui.add(egui::Label::new(RichText::new(line).size(13.).color(theme::TEXT_SOFT)).wrap());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn updates(dir: &Path) -> Updates {
        Updates::new(dir.to_owned())
    }

    #[test]
    fn the_line_shows_a_newer_version_until_later() {
        let dir = tempfile::tempdir().unwrap();
        let mut updates = updates(dir.path());
        assert!(!updates.wants_attention());
        write_latest(dir.path(), "999.0.0");
        updates.saved = Saved::read(dir.path());
        assert!(updates.wants_attention());
        let (message, details) = updates.summary(Locale::EnUs);
        assert_eq!(message, "RustEmuDroid 999.0.0 is out");
        assert!(details.is_some());
        updates.later("999.0.0");
        assert!(!updates.wants_attention());
        // An older or equal version is no news.
        write_latest(dir.path(), update::CURRENT);
        updates.saved = Saved::read(dir.path());
        assert!(!updates.wants_attention());
    }

    #[test]
    fn a_window_counts_its_own_android_only_while_it_runs() {
        let dir = tempfile::tempdir().unwrap();
        let mut updates = updates(dir.path());
        let own = dir.path().join("profile");
        std::fs::create_dir_all(&own).unwrap();
        updates.own = Some(own.clone());
        // Its window says it is open; Android is not running.
        session::announce(&own, None, false).unwrap();
        std::fs::write(
            dir.path().join("launcher.json"),
            format!(
                "{{\"state\":{}}}",
                serde_json::to_string(&own.display().to_string()).unwrap()
            ),
        )
        .unwrap();
        assert_eq!(update::open_androids(dir.path()).len(), 1);
        assert!(updates.androids().is_empty());
        updates.own = None;
        assert_eq!(updates.androids().len(), 1);
        session::withdraw(&own);
        assert!(updates.androids().is_empty());
    }

    #[test]
    fn nothing_to_install_returns_to_idle() {
        let dir = tempfile::tempdir().unwrap();
        let mut updates = updates(dir.path());
        updates.start(false);
        assert!(matches!(updates.stage, Stage::Idle));
        updates.begin();
        assert!(matches!(updates.stage, Stage::Idle));
    }

    fn write_latest(base: &Path, version: &str) {
        update::change(base, |saved| saved.latest = Some(version.into()));
    }
}
