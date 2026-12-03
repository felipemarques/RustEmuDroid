//! The manager in the notification area (Windows) or the tray (Linux).
//!
//! The icon lives in a small process of its own, `manager --tray`, one per
//! data folder. It has no window: "Open the manager" starts the manager's
//! window as its own process, and closing that window ends that process
//! while the icon stays. "Open RustEmuDroid Remote" does the same for the
//! remote window. Each open of RustEmuDroid starts the icon when it is
//! not there yet.
//!
//! - `manager-tray.lock`: held by the icon's process.
//! - `manager.lock`: held by the manager's window (see `manager::run`).
//! - `manager-request`: asks the open window to come to the front, to close
//!   or to show the update.
//!
//! The icon also looks for new versions (when the person said yes, see
//! `crate::update`): a newer one puts a sign on it, says so in its tooltip and
//! menu, and in a notification once per version. After a new version was
//! installed the icon starts again from it.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

use std::{
    fs::{self, OpenOptions},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant, SystemTime},
};

use crate::{
    Result,
    instances::{
        Registry,
        session::{self, Launch, State},
    },
    locale::Locale,
};

pub(crate) const LOCK: &str = "manager-tray.lock";
const REQUEST: &str = "manager-request";
/// The instances listed in the menu; the rest are in the manager.
const LISTED: usize = 20;
/// How often the menu reads the instances again.
pub(super) const REFRESH: Duration = Duration::from_secs(2);

/// What the icon (or a second start of the manager) asks the open window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Request {
    Show,
    Quit,
    /// Come to the front with the update open.
    Update,
}

impl Request {
    fn word(self) -> &'static str {
        match self {
            Self::Show => "show",
            Self::Quit => "quit",
            Self::Update => "update",
        }
    }
}

pub(crate) fn send(base: &Path, request: Request) -> std::io::Result<()> {
    fs::write(base.join(REQUEST), format!("{}\n", request.word()))
}

/// A request made after the window started, taken once. Older ones are
/// dropped.
pub(crate) fn take(base: &Path, since: SystemTime) -> Option<Request> {
    let path = base.join(REQUEST);
    let modified = fs::metadata(&path).and_then(|m| m.modified()).ok()?;
    let text = fs::read_to_string(&path).unwrap_or_default();
    let _ = fs::remove_file(&path);
    if modified < since {
        return None;
    }
    match text.trim() {
        "show" => Some(Request::Show),
        "quit" => Some(Request::Quit),
        "update" => Some(Request::Update),
        _ => None,
    }
}

/// Another process (or another open of the file) holds this lock file.
pub(crate) fn held(path: &Path) -> bool {
    let Ok(file) = OpenOptions::new().read(true).open(path) else {
        return false;
    };
    match file.try_lock_shared() {
        Ok(()) => {
            let _ = file.unlock();
            false
        }
        Err(std::fs::TryLockError::WouldBlock) => true,
        Err(std::fs::TryLockError::Error(_)) => false,
    }
}

/// The icon of this data folder is in the tray.
pub(crate) fn running(base: &Path) -> bool {
    held(&base.join(LOCK))
}

/// The manager's window of this data folder is open.
pub(crate) fn window_open(base: &Path) -> bool {
    held(&base.join(super::LOCK))
}

/// A start of RustEmuDroid starts the icon: turned on, not there yet, and a
/// tray to show it in. Without a tray the process would stay out of reach.
pub(crate) fn auto_start(enabled: bool, running: bool, host: bool) -> bool {
    enabled && host && !running
}

/// Closing the manager's window leaves it in the tray (else it quits).
pub(crate) fn closes_to_tray(enabled: bool, running: bool) -> bool {
    enabled && running
}

/// The setting, as saved for the data folder (on unless turned off).
pub(crate) fn enabled(base: &Path) -> bool {
    Registry::saved(base).map_or(true, |registry| registry.manager.tray)
}

/// Whether this session seems to have a tray at all. The icon's process
/// checks for real and ends at once when there is none.
fn host_likely() -> bool {
    #[cfg(windows)]
    {
        windows::host()
    }
    #[cfg(target_os = "linux")]
    {
        linux::host_likely()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        false
    }
}

/// A process of this program, apart from the terminal or window that
/// started it.
fn detached(base: &Path, sdk: Option<&Path>, locale: Option<Locale>) -> Result<Command> {
    let mut command = Command::new(crate::update::program()?);
    command.arg("--state-dir").arg(base);
    if let Some(sdk) = sdk {
        command.arg("--sdk").arg(sdk);
    }
    if let Some(locale) = locale {
        command.arg("--lang").arg(locale.tag());
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: no console.
        command.creation_flags(0x0800_0000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    Ok(command)
}

/// Lets a process go and, on Linux, collects it when it ends.
fn let_go(child: std::process::Child) {
    let mut child = child;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
}

/// Starts the icon of this data folder when it should be there and is not.
pub(crate) fn ensure(base: &Path, sdk: Option<&Path>, locale: Option<Locale>) {
    if !auto_start(enabled(base), running(base), host_likely()) {
        return;
    }
    let started = detached(base, sdk, locale).and_then(|mut command| {
        command.args(["manager", "--tray"]);
        Ok(command.spawn()?)
    });
    match started {
        Ok(child) => let_go(child),
        Err(error) => eprintln!("RustEmuDroid: {error}"),
    }
}

/// One instance, as the menu shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Line {
    pub id: String,
    pub name: String,
    pub root: PathBuf,
    pub state: State,
}

/// What a menu entry does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Open,
    /// Opens the manager's window with the update.
    Update,
    /// Brings the remote window forward, or opens it.
    Remote,
    /// Starts the instance, or brings its window forward when it is open.
    Instance(String),
    StopAll,
    Quit {
        stop: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Item {
    Action {
        label: String,
        action: Option<Action>,
        /// Shown in bold: what a click on the icon does.
        default: bool,
    },
    Separator,
    Sub {
        label: String,
        items: Vec<Item>,
    },
}

fn entry(label: impl Into<String>, action: Action) -> Item {
    Item::Action {
        label: label.into(),
        action: Some(action),
        default: false,
    }
}

fn note(label: impl Into<String>) -> Item {
    Item::Action {
        label: label.into(),
        action: None,
        default: false,
    }
}

/// The instances with a window open.
pub(crate) fn open_count(lines: &[Line]) -> usize {
    lines
        .iter()
        .filter(|line| line.state != State::Stopped)
        .count()
}

/// The menu of the icon; `update` is a newer version that is out.
pub(crate) fn menu(l: Locale, lines: &[Line], update: Option<&str>) -> Vec<Item> {
    let mut items = Vec::new();
    if let Some(version) = update {
        items.push(entry(
            crate::update::text::update_to(l, version),
            Action::Update,
        ));
        items.push(Item::Separator);
    }
    items.extend([
        Item::Action {
            label: l
                .pick("Abrir o gerenciador", "Open the manager", "Abrir el gestor")
                .into(),
            action: Some(Action::Open),
            default: true,
        },
        entry(
            l.pick(
                "Abrir o RustEmuDroid Remote",
                "Open RustEmuDroid Remote",
                "Abrir RustEmuDroid Remote",
            ),
            Action::Remote,
        ),
        Item::Separator,
    ]);
    if lines.is_empty() {
        items.push(note(l.pick(
            "Nenhuma instância",
            "No instances",
            "Ninguna instancia",
        )));
    }
    for line in lines.iter().take(LISTED) {
        let label = match line.state {
            State::Stopped => format!("{} {}", l.pick("Iniciar", "Start", "Iniciar"), line.name),
            State::Starting => format!(
                "{} {} ({})",
                l.pick("Mostrar", "Show", "Mostrar"),
                line.name,
                l.pick("iniciando", "starting", "iniciándose"),
            ),
            State::Running => format!(
                "{} {} ({})",
                l.pick("Mostrar", "Show", "Mostrar"),
                line.name,
                l.pick("em execução", "running", "en ejecución"),
            ),
        };
        items.push(entry(label, Action::Instance(line.id.clone())));
    }
    if lines.len() > LISTED {
        items.push(note(format!(
            "{} {} {}",
            l.pick("… e mais", "… and", "… y"),
            lines.len() - LISTED,
            l.pick("no gerenciador", "more in the manager", "más en el gestor"),
        )));
    }
    items.push(Item::Separator);
    let open = open_count(lines);
    let stop_all = l.pick("Parar todas", "Stop all", "Detener todas");
    items.push(if open > 0 {
        entry(stop_all, Action::StopAll)
    } else {
        note(stop_all)
    });
    let quit = l.pick("Sair", "Quit", "Salir");
    // Quitting with Androids open asks first: keep them or stop them (or
    // close the menu, which cancels).
    items.push(if open == 0 {
        entry(quit, Action::Quit { stop: false })
    } else {
        Item::Sub {
            label: format!(
                "{quit} ({open} {})",
                l.pick("em execução", "running", "en ejecución")
            ),
            items: vec![
                entry(
                    l.pick(
                        "Sair e manter os Androids abertos",
                        "Quit and keep the Androids running",
                        "Salir y mantener los Android abiertos",
                    ),
                    Action::Quit { stop: false },
                ),
                entry(
                    l.pick(
                        "Parar todos os Androids e sair",
                        "Stop all the Androids and quit",
                        "Detener todos los Android y salir",
                    ),
                    Action::Quit { stop: true },
                ),
            ],
        }
    });
    items
}

/// The tooltip of the icon.
pub(crate) fn tooltip(l: Locale, lines: &[Line], update: Option<&str>) -> String {
    let mut tip = match open_count(lines) {
        0 => super::TITLE.to_owned(),
        open => format!(
            "{} · {open} {}",
            super::TITLE,
            l.pick("em execução", "running", "en ejecución")
        ),
    };
    if let Some(version) = update {
        tip = format!("{tip}\n{}", crate::update::text::is_out(l, version));
    }
    tip
}

/// Whether the icon's process goes on after an action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Flow {
    Continue,
    Exit,
}

/// What the icon knows of the data folder.
pub(crate) struct Model {
    pub base: PathBuf,
    pub sdk: Option<PathBuf>,
    /// The language asked for on the command line, else the one of Settings.
    pub asked: Option<Locale>,
    pub locale: Locale,
    pub lines: Vec<Line>,
    pub enabled: bool,
    last_open: Option<Instant>,
    /// The remote window this icon started, while it runs.
    remote: Option<Child>,
    /// A newer version that is out: the sign on the icon, its tooltip and
    /// its menu.
    pub update: Option<String>,
    /// A version to announce in a notification (once each).
    pub announce: Option<String>,
    /// A newer version was installed: the icon starts again from it.
    pub replaced: bool,
    checker: crate::update::Checker,
}

impl Model {
    pub(crate) fn new(base: PathBuf, sdk: Option<PathBuf>, asked: Option<Locale>) -> Self {
        let mut model = Self {
            base,
            sdk,
            asked,
            locale: Locale::default(),
            lines: vec![],
            enabled: true,
            last_open: None,
            remote: None,
            update: None,
            announce: None,
            replaced: false,
            checker: Default::default(),
        };
        model.refresh();
        model
    }

    /// Reads the list, each instance's state and the setting again.
    pub(crate) fn refresh(&mut self) {
        // Collects the remote window's process once it has ended.
        if let Some(child) = &mut self.remote
            && !matches!(child.try_wait(), Ok(None))
        {
            self.remote = None;
        }
        self.locale = self
            .asked
            .or_else(|| super::saved_locale(&self.base))
            .unwrap_or_default();
        let registry = Registry::saved(&self.base).unwrap_or_default();
        self.enabled = registry.manager.tray;
        self.lines = registry
            .instances
            .iter()
            .map(|instance| {
                let root = instance.root(&self.base);
                Line {
                    id: instance.id.clone(),
                    name: instance.name.clone(),
                    state: session::state(&root),
                    root,
                }
            })
            .collect();
        self.refresh_update();
    }

    /// Asks for the latest version when due, and reads what the windows of
    /// the data folder know.
    fn refresh_update(&mut self) {
        self.checker.tick(&self.base, false);
        let saved = crate::update::Saved::read(&self.base);
        self.replaced = saved.restart_pending();
        self.update = saved.available().map(str::to_owned);
        if saved.check == Some(true)
            && !self.replaced
            && let Some(version) = &self.update
            && saved.notified.as_deref() != Some(version.as_str())
        {
            let version = version.clone();
            crate::update::change(&self.base, |saved| saved.notified = Some(version.clone()));
            self.announce = Some(version);
        }
    }

    /// The notification to show, once: its title and text.
    pub(crate) fn take_announcement(&mut self) -> Option<(String, String)> {
        let version = self.announce.take()?;
        let l = self.locale;
        Some((
            crate::update::text::is_out(l, &version),
            l.pick(
                "Clique para ver e atualizar.",
                "Click to see it and update.",
                "Haz clic para verla y actualizar.",
            )
            .to_owned(),
        ))
    }

    pub(crate) fn menu(&self) -> Vec<Item> {
        menu(self.locale, &self.lines, self.update.as_deref())
    }

    pub(crate) fn tooltip(&self) -> String {
        tooltip(self.locale, &self.lines, self.update.as_deref())
    }

    pub(crate) fn perform(&mut self, action: &Action) -> Flow {
        match action {
            Action::Open => self.open_manager(false),
            Action::Update => self.open_manager(true),
            Action::Remote => self.open_remote(),
            Action::Instance(id) => self.instance(id),
            Action::StopAll => self.stop_all(),
            Action::Quit { stop } => {
                if *stop {
                    self.stop_all();
                }
                if window_open(&self.base) {
                    let _ = send(&self.base, Request::Quit);
                }
                return Flow::Exit;
            }
        }
        Flow::Continue
    }

    /// Brings the manager's window to the front, or opens it (with the
    /// update when `update`).
    fn open_manager(&mut self, update: bool) {
        // A double click is two clicks: one window is enough.
        if self
            .last_open
            .is_some_and(|at| at.elapsed() < Duration::from_millis(1500))
        {
            return;
        }
        self.last_open = Some(Instant::now());
        allow_foreground();
        if window_open(&self.base) {
            let request = if update {
                Request::Update
            } else {
                Request::Show
            };
            let _ = send(&self.base, request);
            return;
        }
        let started =
            detached(&self.base, self.sdk.as_deref(), Some(self.locale)).and_then(|mut command| {
                command.arg("manager");
                if update {
                    command.arg("--update");
                }
                Ok(command.spawn()?)
            });
        match started {
            Ok(child) => let_go(child),
            Err(error) => eprintln!("RustEmuDroid: {error}"),
        }
    }

    /// Brings the data folder's remote window to the front, or opens it, as
    /// "Connect to another computer" does. One window: while the one started
    /// from here is still coming up, a click starts no other.
    fn open_remote(&mut self) {
        self.refresh();
        allow_foreground();
        let starting = self.remote.is_some();
        match crate::ui::remote_app::show(&self.base, self.locale, starting) {
            Ok(Some(child)) => self.remote = Some(child),
            Ok(None) => {}
            Err(error) => eprintln!("RustEmuDroid Remote: {error}"),
        }
    }

    fn instance(&mut self, id: &str) {
        self.refresh();
        let Some(line) = self.lines.iter().find(|line| line.id == id) else {
            return;
        };
        allow_foreground();
        if line.state != State::Stopped {
            let _ = session::request_focus(&line.root);
            return;
        }
        let launch = Launch {
            base: self.base.clone(),
            sdk: self.sdk.clone(),
            locale: Some(self.locale),
        };
        match launch.start(id, &line.root) {
            Ok(child) => let_go(child),
            Err(error) => eprintln!("RustEmuDroid: {}: {error}", line.name),
        }
    }

    /// Asks every open instance's window to shut its Android down.
    fn stop_all(&mut self) {
        self.refresh();
        for line in &self.lines {
            if line.state != State::Stopped && session::client(&line.root).is_some() {
                let _ = session::request_stop(&line.root);
            }
        }
    }
}

/// The process that the user just clicked may hand the front to the window
/// it starts or asks to come forward.
pub(crate) fn allow_foreground() {
    #[cfg(windows)]
    windows::allow_foreground();
}

/// `manager --tray`: the icon of the data folder, until Quit, until the
/// setting is turned off, or at once when there is no tray to show it in.
pub(crate) fn run(sdk: Option<PathBuf>, base: PathBuf, locale: Option<Locale>) -> Result<()> {
    fs::create_dir_all(&base)?;
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(base.join(LOCK))?;
    // One icon per data folder.
    if lock.try_lock().is_err() {
        return Ok(());
    }
    let model = Model::new(base, sdk, locale);
    if !model.enabled {
        return Ok(());
    }
    let sdk = model.sdk.clone();
    let asked = model.asked;
    let base = model.base.clone();
    #[cfg(windows)]
    windows::run(model)?;
    #[cfg(target_os = "linux")]
    linux::run(model)?;
    #[cfg(not(any(windows, target_os = "linux")))]
    drop(model);
    drop(lock);
    // A newer version was put in place: its icon takes this one's place.
    if crate::update::Saved::read(&base).restart_pending() {
        let started = detached(&base, sdk.as_deref(), asked).and_then(|mut command| {
            command.args(["manager", "--tray"]);
            Ok(command.spawn()?)
        });
        match started {
            Ok(child) => let_go(child),
            Err(error) => eprintln!("RustEmuDroid: {error}"),
        }
    }
    Ok(())
}

/// The icon with a sign of a new version: a green dot with an arrow up in
/// its lower right corner.
pub(crate) fn badged(mut rgba: Vec<u8>, size: u32) -> Vec<u8> {
    let s = size as f32;
    let radius = s * 0.25;
    let (cx, cy) = (s - radius - 0.5, s - radius - 0.5);
    for y in 0..size {
        for x in 0..size {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let distance = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
            // A dark ring around the dot, so it shows on any background.
            let color = if distance <= radius {
                // The arrow: a triangle over a stem, in white.
                let (dx, dy) = ((px - cx) / radius, (py - cy) / radius);
                let head = dy >= -0.62 && dy <= 0.05 && dx.abs() <= (dy + 0.62) * 0.95;
                let stem = dy > 0.05 && dy <= 0.6 && dx.abs() <= 0.2;
                if head || stem {
                    [255, 255, 255, 255]
                } else {
                    [46, 170, 92, 255]
                }
            } else if distance <= radius + s / 20. + 0.6 {
                [16, 24, 20, 255]
            } else {
                continue;
            };
            let i = ((y * size + x) * 4) as usize;
            rgba[i..i + 4].copy_from_slice(&color);
        }
    }
    rgba
}

/// The icon as pixels: the app's icon, scaled down to `size`.
#[cfg_attr(windows, allow(dead_code))]
pub(crate) fn icon_rgba(size: u32) -> Option<Vec<u8>> {
    let icon =
        eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/rustemudroid.png"))
            .ok()?;
    Some(scale(&icon.rgba, icon.width, icon.height, size))
}

/// Averages the pixels that fall into each of the new ones (alpha
/// weighted), for a clean small icon from a large one.
fn scale(rgba: &[u8], width: u32, height: u32, size: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        let (y0, y1) = (
            y * height / size,
            ((y + 1) * height / size).max(y * height / size + 1),
        );
        for x in 0..size {
            let (x0, x1) = (
                x * width / size,
                ((x + 1) * width / size).max(x * width / size + 1),
            );
            let mut sum = [0u64; 4];
            for sy in y0..y1.min(height) {
                for sx in x0..x1.min(width) {
                    let i = ((sy * width + sx) * 4) as usize;
                    let alpha = rgba[i + 3] as u64;
                    for c in 0..3 {
                        sum[c] += rgba[i + c] as u64 * alpha;
                    }
                    sum[3] += alpha;
                }
            }
            let count = ((y1.min(height) - y0) * (x1.min(width) - x0)).max(1) as u64;
            if sum[3] == 0 {
                out.extend([0, 0, 0, 0]);
            } else {
                out.extend([
                    (sum[0] / sum[3]) as u8,
                    (sum[1] / sum[3]) as u8,
                    (sum[2] / sum[3]) as u8,
                    (sum[3] / count) as u8,
                ]);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(id: &str, state: State) -> Line {
        Line {
            id: id.into(),
            name: id.to_uppercase(),
            root: PathBuf::from(id),
            state,
        }
    }

    fn actions(items: &[Item]) -> Vec<Action> {
        items
            .iter()
            .flat_map(|item| match item {
                Item::Action {
                    action: Some(action),
                    ..
                } => vec![action.clone()],
                Item::Sub { items, .. } => actions(items),
                _ => vec![],
            })
            .collect()
    }

    #[test]
    fn a_start_of_rustemudroid_starts_the_icon_only_when_it_can_be_reached() {
        assert!(auto_start(true, false, true));
        // No tray to show it in: no process the user could not reach.
        assert!(!auto_start(true, false, false));
        // Already there: no second icon.
        assert!(!auto_start(true, true, true));
        // Turned off in the manager's settings.
        assert!(!auto_start(false, false, true));
    }

    #[test]
    fn closing_the_window_leaves_the_manager_in_the_tray_only_when_the_icon_is_there() {
        assert!(closes_to_tray(true, true));
        assert!(!closes_to_tray(true, false));
        assert!(!closes_to_tray(false, false));
        // Turned off: the icon goes away by itself shortly.
        assert!(!closes_to_tray(false, true));
    }

    #[test]
    fn one_icon_and_one_window_per_data_folder() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        assert!(!running(base));
        assert!(!window_open(base));
        let icon = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(base.join(LOCK))
            .unwrap();
        icon.lock().unwrap();
        // Seen from another open of the file, as another process sees it.
        assert!(running(base));
        assert!(!auto_start(true, running(base), true));
        assert!(!window_open(base));
        icon.unlock().unwrap();
        assert!(!running(base));
        // A lock left by a process that ended is free.
        assert!(auto_start(true, running(base), true));
    }

    #[test]
    fn requests_reach_the_window_once_and_old_ones_are_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        let started = SystemTime::now() - Duration::from_secs(1);
        assert_eq!(take(base, started), None);
        send(base, Request::Show).unwrap();
        assert_eq!(take(base, started), Some(Request::Show));
        assert_eq!(take(base, started), None);
        send(base, Request::Quit).unwrap();
        assert_eq!(take(base, started), Some(Request::Quit));
        send(base, Request::Update).unwrap();
        assert_eq!(take(base, started), Some(Request::Update));
        // Left before this window started: not obeyed, and gone.
        send(base, Request::Show).unwrap();
        assert_eq!(
            take(base, SystemTime::now() + Duration::from_secs(60)),
            None
        );
        assert!(!base.join(REQUEST).exists());
        fs::write(base.join(REQUEST), "dance\n").unwrap();
        assert_eq!(take(base, started), None);
    }

    #[test]
    fn the_menu_starts_or_shows_each_instance_and_asks_before_quitting() {
        for l in Locale::ALL {
            let idle = menu(l, &[line("a", State::Stopped)], None);
            assert_eq!(
                actions(&idle),
                [
                    Action::Open,
                    Action::Remote,
                    Action::Instance("a".into()),
                    Action::Quit { stop: false }
                ]
            );
            // Nothing to stop: the entry is there but does nothing.
            assert!(idle.iter().any(|item| matches!(
                item,
                Item::Action { action: None, label, .. } if !label.is_empty()
            )));
            let busy = menu(
                l,
                &[
                    line("a", State::Running),
                    line("b", State::Starting),
                    line("c", State::Stopped),
                ],
                None,
            );
            assert_eq!(
                actions(&busy),
                [
                    Action::Open,
                    Action::Remote,
                    Action::Instance("a".into()),
                    Action::Instance("b".into()),
                    Action::Instance("c".into()),
                    Action::StopAll,
                    Action::Quit { stop: false },
                    Action::Quit { stop: true },
                ]
            );
            let Some(Item::Sub { label, items }) = busy.last() else {
                panic!("quitting with Androids open asks first");
            };
            assert!(label.contains('2'), "{label}");
            assert_eq!(items.len(), 2);
            // The instance's name is in its entry, in every language.
            assert!(busy.iter().any(|item| matches!(
                item,
                Item::Action { label, .. } if label.contains('C')
            )));
            assert!(matches!(&busy[0], Item::Action { default: true, .. }));
        }
        let none = menu(Locale::EnUs, &[], None);
        assert_eq!(
            actions(&none),
            [Action::Open, Action::Remote, Action::Quit { stop: false }]
        );
        let many: Vec<Line> = (0..LISTED + 3)
            .map(|n| line(&format!("i{n}"), State::Stopped))
            .collect();
        let long = menu(Locale::EnUs, &many, None);
        assert_eq!(actions(&long).len(), 2 + LISTED + 1);
        assert!(long.iter().any(|item| matches!(
            item,
            Item::Action { action: None, label, .. } if label.contains("3 more")
        )));
        assert_eq!(tooltip(Locale::EnUs, &many, None), super::super::TITLE);
        assert!(
            tooltip(Locale::PtBr, &[line("a", State::Running)], None).ends_with("1 em execução")
        );
    }

    #[test]
    fn the_remote_window_is_offered_right_after_the_manager_in_every_language() {
        let labels: Vec<_> = Locale::ALL
            .into_iter()
            .map(|l| {
                let items = menu(l, &[line("a", State::Running)], None);
                let Item::Action {
                    label,
                    action: Some(Action::Remote),
                    default: false,
                } = &items[1]
                else {
                    panic!("{l:?}: {:?}", items[1]);
                };
                assert!(matches!(&items[2], Item::Separator));
                assert!(label.contains("RustEmuDroid Remote"), "{label}");
                label.clone()
            })
            .collect();
        assert_eq!(
            labels,
            [
                "Abrir o RustEmuDroid Remote",
                "Open RustEmuDroid Remote",
                "Abrir RustEmuDroid Remote",
            ]
        );
    }

    #[test]
    fn a_new_version_is_first_in_the_menu_and_in_the_tooltip() {
        for l in Locale::ALL {
            let items = menu(l, &[line("a", State::Stopped)], Some("9.1.0"));
            let Item::Action {
                label,
                action: Some(Action::Update),
                ..
            } = &items[0]
            else {
                panic!("{l:?}: {:?}", items[0]);
            };
            assert!(label.contains("RustEmuDroid 9.1.0"), "{label}");
            assert!(matches!(items[1], Item::Separator));
            assert_eq!(
                actions(&items)[1..],
                [
                    Action::Open,
                    Action::Remote,
                    Action::Instance("a".into()),
                    Action::Quit { stop: false }
                ]
            );
            assert!(tooltip(l, &[], Some("9.1.0")).contains("RustEmuDroid 9.1.0"));
        }
        assert_eq!(
            menu(Locale::EnUs, &[], Some("9.1.0"))[0],
            entry("Update to RustEmuDroid 9.1.0…", Action::Update)
        );
        assert_eq!(
            tooltip(Locale::EnUs, &[], Some("9.1.0")),
            "RustEmuDroid Multi\nRustEmuDroid 9.1.0 is out"
        );
        let plain = icon_rgba(32).unwrap();
        let sign = badged(plain.clone(), 32);
        assert_eq!(sign.len(), plain.len());
        // The top left stays; the lower right corner is green.
        assert_eq!(sign[..64], plain[..64]);
        let corner = ((26 * 32 + 26) * 4) as usize;
        assert_eq!(sign[corner..corner + 4], [46, 170, 92, 255]);
    }

    #[test]
    fn the_icon_announces_a_new_version_once_and_restarts_after_an_update() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().to_path_buf();
        crate::update::change(&base, |saved| {
            saved.latest = Some("999.0.0".into());
            // Asked a moment ago: no question from the test.
            saved.checked = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs();
            saved.check = Some(false);
        });
        let mut model = Model::new(base.clone(), None, Some(Locale::EnUs));
        // Without "Look for new versions" there is no notification.
        assert_eq!(model.update.as_deref(), Some("999.0.0"));
        assert_eq!(model.take_announcement(), None);
        crate::update::change(&base, |saved| saved.check = Some(true));
        model.refresh();
        let (title, _) = model.take_announcement().unwrap();
        assert_eq!(title, "RustEmuDroid 999.0.0 is out");
        model.refresh();
        assert_eq!(model.take_announcement(), None);
        // Another start of the icon does not announce it again.
        let mut again = Model::new(base.clone(), None, Some(Locale::EnUs));
        assert_eq!(again.take_announcement(), None);
        assert!(!again.replaced);
        crate::update::change(&base, |saved| saved.installed = Some("999.0.0".into()));
        again.refresh();
        assert!(again.replaced);
    }

    #[test]
    fn the_icon_is_the_apps_own_scaled_down() {
        let pixels = icon_rgba(32).unwrap();
        assert_eq!(pixels.len(), 32 * 32 * 4);
        // The icon's own pixels are almost opaque (253 and 254).
        assert!(pixels.chunks(4).any(|pixel| pixel[3] >= 250));
        // A transparent pixel stays transparent; an opaque one keeps its colour.
        assert_eq!(scale(&[9, 9, 9, 0, 9, 9, 9, 0], 2, 1, 1), [0, 0, 0, 0]);
        assert_eq!(
            scale(&[200, 100, 50, 255, 0, 0, 0, 0], 2, 1, 1),
            [200, 100, 50, 127]
        );
    }

    #[test]
    fn a_model_reads_the_instances_and_the_setting() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().to_path_buf();
        // No list yet: on, empty.
        let model = Model::new(base.clone(), None, Some(Locale::EsEs));
        assert!(model.enabled && model.lines.is_empty());
        assert_eq!(model.locale, Locale::EsEs);
        assert!(enabled(&base));
        fs::write(
            base.join("instances.json"),
            r#"{"instances":[{"id":"one","name":"One","path":"instances/1"}],"manager":{"tray":false}}"#,
        )
        .unwrap();
        let model = Model::new(base.clone(), None, None);
        assert!(!model.enabled);
        assert!(!enabled(&base));
        assert_eq!(model.lines.len(), 1);
        assert_eq!(model.lines[0].state, State::Stopped);
        assert_eq!(model.lines[0].root, base.join("instances").join("1"));
    }
}
