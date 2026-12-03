//! Whether an instance runs, and the requests the manager and the command
//! line send to the window that runs it. The window owns its Android: it is
//! asked to close, and it shuts Android down before it does.
//!
//! - `vm-session.lock`: held by the session that runs the profile's Android.
//! - `client.json`: the window of the instance (process ID, ADB serial).
//! - `stop-request`: asks that window to shut Android down and close.
//! - `focus-request`: asks that window to come to the front.
//! - `placement.json`: asks that window to move (where the manager cannot
//!   move other programs' windows itself).

use std::{
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant, SystemTime},
};

use serde::{Deserialize, Serialize};

use crate::{Result, locale::Locale};

pub(crate) const CLIENT: &str = "client.json";
pub(crate) const STOP: &str = "stop-request";
pub(crate) const FOCUS: &str = "focus-request";
pub(crate) const PLACEMENT: &str = "placement.json";
/// The output of the last window the manager or the command line opened.
pub(crate) const LOG: &str = "client.log";
const SESSION_LOCK: &str = "vm-session.lock";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    Stopped,
    /// Its window is open; Android is not running yet (or any more).
    Starting,
    Running,
}

/// The session locks of a profile: its own and, when it runs on a
/// standalone engine, the one of the profile made for that engine.
fn locks(root: &Path) -> [PathBuf; 2] {
    [
        root.join(SESSION_LOCK),
        root.join("gaming").join(SESSION_LOCK),
    ]
}

/// Some session holds the lock. Tested with a shared lock taken and let go
/// at once; a session starting at that moment tries again (`android::boot`).
fn held(path: &Path) -> bool {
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

pub(crate) fn android_running(root: &Path) -> bool {
    locks(root).iter().any(|path| held(path))
}

pub(crate) fn state(root: &Path) -> State {
    if android_running(root) {
        State::Running
    } else if client(root).is_some() {
        State::Starting
    } else {
        State::Stopped
    }
}

/// Keeps a profile closed to new sessions (clone and delete), and refuses
/// when its Android or its window is open.
pub(crate) struct Closed(Vec<File>);

impl Drop for Closed {
    fn drop(&mut self) {
        for file in &self.0 {
            let _ = file.unlock();
        }
    }
}

pub(crate) fn hold_closed(root: &Path, l: Locale) -> Result<Closed> {
    let busy = || -> Box<dyn std::error::Error> {
        l.pick(
            "A instância está aberta. Pare-a antes de copiar ou apagar.",
            "The instance is open. Stop it before copying or deleting it.",
            "La instancia está abierta. Detenla antes de copiarla o borrarla.",
        )
        .into()
    };
    if client(root).is_some() {
        return Err(busy());
    }
    let mut files = Vec::new();
    for path in locks(root) {
        if !path.parent().is_some_and(Path::is_dir) {
            continue;
        }
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)?;
        match file.try_lock() {
            Ok(()) => files.push(file),
            Err(std::fs::TryLockError::WouldBlock) => return Err(busy()),
            Err(std::fs::TryLockError::Error(error)) => return Err(error.into()),
        }
    }
    Ok(Closed(files))
}

/// What the window of an instance says about itself.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Client {
    pub pid: u32,
    /// The ADB serial of its Android, once the engine has its ports.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub serial: Option<String>,
    /// Android reported that it finished starting.
    #[serde(default)]
    pub ready: bool,
}

/// The window open for this profile, if its process is alive.
pub(crate) fn client(root: &Path) -> Option<Client> {
    let bytes = fs::read(root.join(CLIENT)).ok()?;
    let client: Client = serde_json::from_slice(&bytes).ok()?;
    alive(client.pid).then_some(client)
}

/// Written by the window that runs this profile.
pub(crate) fn announce(root: &Path, serial: Option<&str>, ready: bool) -> std::io::Result<()> {
    let client = Client {
        pid: std::process::id(),
        serial: serial.map(str::to_owned),
        ready,
    };
    super::avd_config::write_atomically(
        &root.join(CLIENT),
        &serde_json::to_string(&client).expect("plain data"),
    )
}

/// Removed by the window when it closes or changes profile, if still its own.
pub(crate) fn withdraw(root: &Path) {
    let path = root.join(CLIENT);
    let mine = fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Client>(&bytes).ok())
        .is_some_and(|client| client.pid == std::process::id());
    if mine {
        let _ = fs::remove_file(path);
    }
}

/// A process with this ID runs a RustEmuDroid executable.
pub(crate) fn alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(windows)]
    {
        super::windows_desktop::process_image(pid).is_some_and(|image| is_ours(&image))
    }
    #[cfg(target_os = "linux")]
    {
        fs::read_link(format!("/proc/{pid}/exe")).is_ok_and(|image| is_ours(&image))
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        true
    }
}

fn is_ours(image: &Path) -> bool {
    image.file_stem().is_some_and(|stem| {
        stem.to_string_lossy()
            .to_lowercase()
            .starts_with("rustemudroid")
    })
}

/// Asks the window of an instance to shut its Android down and close.
pub(crate) fn request_stop(root: &Path) -> std::io::Result<()> {
    fs::write(root.join(STOP), b"stop\n")?;
    #[cfg(windows)]
    if let Some(client) = client(root) {
        super::windows_desktop::close_windows(client.pid);
    }
    Ok(())
}

/// Asks the window of an instance to come to the front (from the tray).
#[cfg_attr(not(feature = "ui"), allow(dead_code))]
pub(crate) fn request_focus(root: &Path) -> std::io::Result<()> {
    fs::write(
        root.join(FOCUS),
        b"focus
",
    )?;
    // The process the user just clicked can bring it forward at once.
    #[cfg(windows)]
    if let Some(window) =
        client(root).and_then(|client| super::windows_desktop::main_window(client.pid))
    {
        super::windows_desktop::bring_to_front(window);
    }
    Ok(())
}

/// The window checks this: a request made after it started.
pub(crate) fn stop_requested(root: &Path, since: SystemTime) -> bool {
    requested(root, STOP, since)
}

pub(crate) fn focus_requested(root: &Path, since: SystemTime) -> bool {
    requested(root, FOCUS, since)
}

/// A request file made after `since`, taken once.
fn requested(root: &Path, name: &str, since: SystemTime) -> bool {
    let path = root.join(name);
    let Ok(modified) = fs::metadata(&path).and_then(|m| m.modified()) else {
        return false;
    };
    let _ = fs::remove_file(&path);
    modified >= since
}

/// Where the manager asks a window to go, as parts of the screen it is on
/// (0 to 1). A width or height of 0 keeps the window's own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Placement {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[cfg_attr(windows, allow(dead_code))]
pub(crate) fn request_placement(root: &Path, placement: Placement) -> std::io::Result<()> {
    super::avd_config::write_atomically(
        &root.join(PLACEMENT),
        &serde_json::to_string(&placement).expect("plain data"),
    )
}

/// A placement asked for, taken once.
pub(crate) fn take_placement(root: &Path) -> Option<Placement> {
    let path = root.join(PLACEMENT);
    let bytes = fs::read(&path).ok()?;
    let _ = fs::remove_file(&path);
    serde_json::from_slice(&bytes).ok()
}

/// What a window needs to open an instance like the manager's own.
#[derive(Clone, Debug, Default)]
pub(crate) struct Launch {
    pub base: PathBuf,
    pub sdk: Option<PathBuf>,
    pub locale: Option<Locale>,
}

impl Launch {
    pub(crate) fn command(&self, id: &str) -> Result<Command> {
        let exe = crate::update::program()?;
        let mut command = Command::new(exe);
        command.arg("--state-dir").arg(&self.base);
        if let Some(sdk) = &self.sdk {
            command.arg("--sdk").arg(sdk);
        }
        if let Some(locale) = self.locale {
            command.arg("--lang").arg(locale.tag());
        }
        command
            .args(["ui", "--instance", id])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW: the window is the program's own, not a console.
            command.creation_flags(0x0800_0000);
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            // Not tied to the terminal or the manager that started it.
            command.process_group(0);
        }
        Ok(command)
    }

    /// Opens the instance's own window, which starts its Android.
    pub(crate) fn start(&self, id: &str, root: &Path) -> Result<Child> {
        let mut command = self.command(id)?;
        // What the window prints, for when something goes wrong.
        if let Ok(log) = File::create(root.join(LOG)) {
            if let Ok(copy) = log.try_clone() {
                command.stdout(copy);
            }
            command.stderr(log);
        }
        Ok(command.spawn()?)
    }
}

/// Waits until `done` or the time is up, checking twice a second.
pub(crate) fn wait_for(timeout: Duration, mut done: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if done() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}
