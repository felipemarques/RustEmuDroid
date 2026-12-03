//! New versions of RustEmuDroid: asking which one is the latest, saying so,
//! and installing it.
//!
//! The question is one request for the page of the latest release on GitHub,
//! which answers with a redirect to the page of its tag: the version is in
//! the address. No API (so no limit of requests and nothing to parse but one
//! header), and nothing is sent but the request itself, with
//! `RustEmuDroid/<version>` as the program asking. It is made only when the
//! person said yes to "Look for new versions", at start and every 12 hours,
//! or when they press **Check now**.
//!
//! What the windows of a data folder know about updates is in
//! `updates.json` there, shared by the manager's icon, its window and the
//! Android windows: the answer to the first question, the latest version
//! found, the version closed with **Later**, the one the icon announced, the
//! newest one that ran (for **What's new**) and one installed that runs after
//! a restart.
//!
//! Installing is in [`install`] (a release downloaded and checked against a
//! signature) and [`checkout`] (a build from a copy of the source code).

pub(crate) mod checkout;
pub(crate) mod install;

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{OnceLock, mpsc},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::locale::Locale;

/// This program's version.
pub(crate) const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// Where the releases are published.
const REPOSITORY: &str = "https://github.com/felipemarques/RustEmuDroid";
/// Another place for the releases, for tests with a local server. Plain HTTP
/// only to this computer.
pub(crate) const URL_VARIABLE: &str = "RUSTEMUDROID_UPDATE_URL";
/// The public key of such a test server's releases (hex). Honoured only
/// together with a test server on this computer.
pub(crate) const TEST_KEY_VARIABLE: &str = "RUSTEMUDROID_UPDATE_TEST_KEY";
const FILE: &str = "updates.json";
/// How often a program that stays open asks again.
pub(crate) const INTERVAL: Duration = Duration::from_secs(12 * 60 * 60);
/// A start shortly after another window of the data folder asked does not
/// ask again.
const AT_START: Duration = Duration::from_secs(10 * 60);
const TIMEOUT: Duration = Duration::from_secs(30);

/// The numbers of a version "1.6.0" (a leading "v" is allowed).
pub(crate) fn parse(version: &str) -> Option<(u64, u64, u64)> {
    let version = version.trim();
    let version = version.strip_prefix('v').unwrap_or(version);
    let mut parts = version.split('.');
    let mut number = || -> Option<u64> {
        let part = parts.next()?;
        // Digits only: no signs, no spaces, no pre-release suffixes.
        (!part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
            .then(|| part.parse().ok())
            .flatten()
    };
    let version = (number()?, number()?, number()?);
    parts.next().is_none().then_some(version)
}

/// Whether `candidate` is a newer version than `than`.
pub(crate) fn newer(candidate: &str, than: &str) -> bool {
    match (parse(candidate), parse(than)) {
        (Some(candidate), Some(than)) => candidate > than,
        _ => false,
    }
}

/// The repository's address: GitHub, or a test server.
pub(crate) fn repository() -> String {
    match std::env::var(URL_VARIABLE) {
        Ok(url) if !url.trim().is_empty() => url.trim().trim_end_matches('/').to_owned(),
        _ => REPOSITORY.to_owned(),
    }
}

/// The address is HTTPS, or plain HTTP to this computer (a test server).
pub(crate) fn allowed(url: &str) -> bool {
    if url.starts_with("https://") {
        return true;
    }
    let Some(rest) = url.strip_prefix("http://") else {
        return false;
    };
    let authority = rest.split('/').next().unwrap_or_default();
    let host = match authority.rsplit_once(':') {
        Some((host, port)) if port.bytes().all(|b| b.is_ascii_digit()) => host,
        _ => authority,
    };
    matches!(host, "127.0.0.1" | "localhost" | "[::1]")
}

/// The repository is a test server on this computer.
pub(crate) fn local_test_server() -> bool {
    let url = repository();
    url.starts_with("http://") && allowed(&url)
}

/// The page of a release, for **Download** and the full notes.
pub(crate) fn release_page(version: &str) -> String {
    format!("{}/releases/tag/v{version}", repository())
}

/// The page of the latest release.
pub(crate) fn latest_page() -> String {
    format!("{}/releases/latest", repository())
}

pub(crate) fn user_agent() -> String {
    format!("RustEmuDroid/{CURRENT}")
}

/// The latest version ("1.7.0"), or why it is not known.
pub(crate) fn latest() -> Result<String, String> {
    let url = latest_page();
    if !allowed(&url) {
        return Err(format!("not HTTPS: {url}"));
    }
    let client = reqwest::blocking::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(user_agent())
        .connect_timeout(Duration::from_secs(12))
        .timeout(TIMEOUT)
        .build()
        .map_err(|error| error.to_string())?;
    let response = client
        .head(&url)
        .header(reqwest::header::ACCEPT, "text/html")
        .send()
        .map_err(|error| error.to_string())?;
    let location = response
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|value| value.to_str().ok());
    version_of(response.status().as_u16(), location)
}

/// The version in the redirect the releases page answers with.
pub(crate) fn version_of(status: u16, location: Option<&str>) -> Result<String, String> {
    if !(300..400).contains(&status) {
        return Err(format!("unexpected answer: {status}"));
    }
    let location = location.ok_or("no release named in the answer")?;
    let tag = location
        .split(['?', '#'])
        .next()
        .unwrap_or_default()
        .rsplit_once("/releases/tag/")
        .map(|(_, tag)| tag.trim_end_matches('/'))
        .ok_or_else(|| format!("no release in {location}"))?;
    let version = tag.strip_prefix('v').unwrap_or(tag);
    parse(version).ok_or_else(|| format!("not a version: {tag}"))?;
    Ok(version.to_owned())
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

/// What `updates.json` holds. Fields a newer version wrote are kept.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Saved {
    /// "Look for new versions": `None` until the person answered.
    pub check: Option<bool>,
    /// The latest version found.
    pub latest: Option<String>,
    /// When the last question started (seconds since 1970).
    pub checked: u64,
    /// The version whose line the person closed with **Later**.
    pub later: Option<String>,
    /// The version the icon's notification announced.
    pub notified: Option<String>,
    /// The newest version that ran with this data folder.
    pub ran: Option<String>,
    /// A version put in place of the running one, which runs after a restart.
    pub installed: Option<String>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

impl Saved {
    pub(crate) fn read(base: &Path) -> Self {
        fs::read(base.join(FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn write(&self, base: &Path) -> std::io::Result<()> {
        fs::create_dir_all(base)?;
        let mut temp = tempfile::NamedTempFile::new_in(base)?;
        serde_json::to_writer_pretty(temp.as_file_mut(), self)?;
        temp.persist(base.join(FILE)).map_err(|error| error.error)?;
        Ok(())
    }

    /// A version newer than this one, when one was found.
    pub(crate) fn available(&self) -> Option<&str> {
        self.latest
            .as_deref()
            .filter(|latest| newer(latest, CURRENT))
    }

    /// The line in the windows: a newer version the person did not close.
    pub(crate) fn line(&self) -> Option<&str> {
        self.available()
            .filter(|latest| self.later.as_deref() != Some(*latest))
    }

    /// A newer version waits next to this one for a restart.
    pub(crate) fn restart_pending(&self) -> bool {
        self.installed
            .as_deref()
            .is_some_and(|installed| newer(installed, CURRENT))
    }

    /// Whether a question is due: the person said yes, and the last one is
    /// older than the interval (or than a few minutes at start).
    pub(crate) fn due(&self, now: u64, starting: bool) -> bool {
        if self.check != Some(true) {
            return false;
        }
        let wait = if starting { AT_START } else { INTERVAL };
        // A clock set back counts as due.
        self.checked > now + 60 || now.saturating_sub(self.checked) >= wait.as_secs()
    }
}

/// Reads `updates.json`, lets `change` edit it and saves it when anything
/// changed. Several programs share the file; it is replaced whole.
pub(crate) fn change<T>(base: &Path, change: impl FnOnce(&mut Saved) -> T) -> (Saved, T) {
    let saved = Saved::read(base);
    let mut changed = saved.clone();
    let result = change(&mut changed);
    if changed != saved
        && let Err(error) = changed.write(base)
    {
        eprintln!("RustEmuDroid: {}: {error}", base.join(FILE).display());
    }
    (changed, result)
}

/// At the start of a program: notes the version that runs, and whether
/// **What's new** is to be shown (once, when it is newer than the one that
/// ran before with this data folder).
pub(crate) fn started(base: &Path) -> (Saved, bool) {
    change(base, |saved| {
        let show = saved.ran.as_deref().is_some_and(|ran| newer(CURRENT, ran));
        if saved.ran.as_deref().is_none_or(|ran| newer(CURRENT, ran)) {
            saved.ran = Some(CURRENT.to_owned());
        }
        if saved
            .installed
            .as_deref()
            .is_some_and(|installed| !newer(installed, CURRENT))
        {
            saved.installed = None;
        }
        show
    })
}

/// Asks in the background when due, and records the answer. Used by every
/// program of the data folder that stays open.
#[derive(Default)]
pub(crate) struct Checker {
    asked_at_start: bool,
    pending: Option<(mpsc::Receiver<Result<String, String>>, bool)>,
}

/// What a question ended with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    /// Asked for with **Check now**: the version found, or why not.
    Asked(Result<String, String>),
    /// A question on its own: the file has the answer.
    Background,
}

impl Checker {
    /// Starts a question when one is due (or `now` asks for it), and
    /// returns the answer of the one that ended.
    pub(crate) fn tick(&mut self, base: &Path, ask_now: bool) -> Option<Answer> {
        if let Some((receiver, asked)) = &self.pending {
            return match receiver.try_recv() {
                Ok(result) => {
                    let asked = *asked;
                    self.pending = None;
                    if let Ok(version) = &result {
                        let version = version.clone();
                        change(base, |saved| {
                            // Asked for: the line shows again.
                            if asked && saved.later.as_deref() == Some(version.as_str()) {
                                saved.later = None;
                            }
                            saved.latest = Some(version);
                        });
                    } else if let Err(error) = &result
                        && !asked
                    {
                        eprintln!("RustEmuDroid: looking for a new version: {error}");
                    }
                    Some(if asked {
                        Answer::Asked(result)
                    } else {
                        Answer::Background
                    })
                }
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.pending = None;
                    None
                }
            };
        }
        let starting = !self.asked_at_start;
        self.asked_at_start = true;
        let time = now();
        // Taken in the file before asking, so that the other programs of
        // the data folder do not ask too.
        let (_, go) = change(base, |saved| {
            let go = ask_now || saved.due(time, starting);
            if go {
                saved.checked = time;
            }
            go
        });
        if go {
            let (send, receive) = mpsc::channel();
            std::thread::spawn(move || {
                let _ = send.send(latest());
            });
            self.pending = Some((receive, ask_now));
        }
        None
    }

    pub(crate) fn busy(&self) -> bool {
        self.pending.is_some()
    }
}

/// The profiles of the data folder whose Android or window is open.
pub(crate) fn open_androids(base: &Path) -> Vec<PathBuf> {
    use crate::instances::{self, Registry, session};
    let mut roots: Vec<PathBuf> = Registry::saved(base)
        .map(|registry| {
            registry
                .instances
                .iter()
                .map(|instance| instance.root(base))
                .collect()
        })
        .unwrap_or_default();
    if let Some(profile) = instances::launcher_profile(base)
        && !roots
            .iter()
            .any(|root| instances::same_folder(root, &profile))
    {
        roots.push(profile);
    }
    roots
        .into_iter()
        .filter(|root| session::state(root) != session::State::Stopped)
        .collect()
}

/// The program that runs, as it was when it started: on Linux, after the
/// file was replaced, the kernel names it "… (deleted)".
pub(crate) fn program() -> std::io::Result<PathBuf> {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    if let Some(path) = PROGRAM.get() {
        return Ok(path.clone());
    }
    let exe = std::env::current_exe()?;
    let text = exe.to_string_lossy();
    let exe = match text.strip_suffix(" (deleted)") {
        Some(path) => PathBuf::from(path),
        None => exe,
    };
    Ok(PROGRAM.get_or_init(|| exe).clone())
}

static RESTART: OnceLock<PathBuf> = OnceLock::new();

/// After the window closes, `program` starts again with the same
/// arguments (see [`restart_if_asked`]).
pub(crate) fn restart_on_exit(program: PathBuf) {
    let _ = RESTART.set(program);
}

/// Starts the program asked for by [`restart_on_exit`], if any, with this
/// one's arguments and working folder.
pub(crate) fn restart_if_asked() {
    if let Some(program) = RESTART.get()
        && let Err(error) = start_again(program)
    {
        eprintln!("RustEmuDroid: {}: {error}", program.display());
    }
}

pub(crate) fn start_again(program: &Path) -> std::io::Result<std::process::Child> {
    let mut command = std::process::Command::new(program);
    command
        .args(std::env::args_os().skip(1))
        .stdin(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: the window is the program's own, not a console.
        command.creation_flags(0x0800_0000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    command.spawn()
}

/// Opens an address in the browser.
pub(crate) fn open_page(url: &str) -> std::io::Result<()> {
    #[cfg(windows)]
    let opener = "explorer.exe";
    #[cfg(target_os = "macos")]
    let opener = "open";
    #[cfg(not(any(windows, target_os = "macos")))]
    let opener = "xdg-open";
    std::process::Command::new(opener).arg(url).spawn()?;
    Ok(())
}

/// The notes of this version, as written for its release
/// (`docs/releases/vX.Y.Z.md`), when the build had them.
const NOTES: &str = include_str!(concat!(env!("OUT_DIR"), "/whats-new.md"));

/// What is new in this version, short: the title, the opening paragraph and
/// the sections up to the tests, without links and emphasis.
pub(crate) fn whats_new() -> Option<String> {
    summary(NOTES)
}

fn summary(notes: &str) -> Option<String> {
    let mut out = Vec::new();
    for line in notes.lines() {
        let trimmed = line.trim_end();
        if let Some(heading) = trimmed.strip_prefix("## ") {
            let heading = heading.trim().to_lowercase();
            // What follows is for those who test, not for those who use it.
            if ["tests", "live check", "not checked", "measured"]
                .iter()
                .any(|word| heading.starts_with(word))
            {
                break;
            }
        }
        out.push(plain(trimmed));
    }
    while out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    let text = out.join("\n").trim().to_owned();
    (!text.is_empty()).then_some(text)
}

/// A line of Markdown as text: `[text](link)` keeps its text, `**` goes.
fn plain(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(start) = rest.find('[') {
        let after = &rest[start + 1..];
        match after
            .find("](")
            .and_then(|close| after[close + 2..].find(')').map(|end| (close, end)))
        {
            Some((close, end)) if !after[..close].contains('[') => {
                out.push_str(&rest[..start]);
                out.push_str(&after[..close]);
                rest = &after[close + 2 + end + 1..];
            }
            _ => {
                out.push_str(&rest[..start + 1]);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out.replace("**", "")
}

/// Texts shared by the windows, the icon and the command line.
pub(crate) mod text {
    use super::Locale;

    pub(crate) fn is_out(l: Locale, version: &str) -> String {
        format!(
            "RustEmuDroid {version} {}",
            l.pick("foi lançado", "is out", "ya está disponible")
        )
    }

    pub(crate) fn update_to(l: Locale, version: &str) -> String {
        format!(
            "{} RustEmuDroid {version}…",
            l.pick("Atualizar para o", "Update to", "Actualizar a")
        )
    }

    pub(crate) fn installed(l: Locale, version: &str) -> String {
        format!(
            "RustEmuDroid {version} {}",
            l.pick(
                "está instalado: vale ao reiniciar.",
                "is installed: it runs after a restart.",
                "está instalado: se aplica al reiniciar.",
            )
        )
    }

    pub(crate) fn privacy(l: Locale) -> &'static str {
        l.pick(
            "Só o número da versão mais recente é pedido ao GitHub, ao abrir e a cada 12 horas. Nada mais é enviado.",
            "Only the number of the latest version is asked from GitHub, at start and every 12 hours. Nothing else is sent.",
            "Solo se pide a GitHub el número de la versión más reciente, al abrir y cada 12 horas. No se envía nada más.",
        )
    }
}

/// `rustemudroid update`: says whether a newer version is out and, with
/// `install`, installs it as the windows do.
pub(crate) fn command(base: &Path, install: bool, l: Locale) -> crate::Result<()> {
    let (_, show) = started(base);
    if show && let Some(notes) = whats_new() {
        println!(
            "{} {CURRENT}\n\n{notes}\n",
            l.pick(
                "Novidades da versão",
                "What's new in",
                "Novedades de la versión"
            )
        );
    }
    let latest = latest().map_err(|error| {
        format!(
            "{}: {error}",
            l.pick(
                "Não foi possível saber a versão mais recente",
                "Could not learn the latest version",
                "No se ha podido saber la versión más reciente",
            )
        )
    })?;
    change(base, |saved| {
        saved.latest = Some(latest.clone());
        saved.checked = now();
    });
    if !newer(&latest, CURRENT) {
        println!(
            "RustEmuDroid {CURRENT}: {}",
            l.pick(
                "esta é a versão mais recente.",
                "this is the latest version.",
                "esta es la versión más reciente.",
            )
        );
        return Ok(());
    }
    println!("{}", text::is_out(l, &latest));
    if !install {
        println!("{}", release_page(&latest));
        return Ok(());
    }
    let program = program()?;
    if let Some(checkout) = checkout::detect(&program) {
        return Err(format!(
            "{} {}. {}",
            l.pick(
                "Este RustEmuDroid foi compilado de uma cópia do código em",
                "This RustEmuDroid was built from a copy of the source code in",
                "Este RustEmuDroid se compiló desde una copia del código en",
            ),
            checkout.root.display(),
            l.pick(
                "Atualize pela janela ou com git pull e cargo build.",
                "Update it from the window, or with git pull and cargo build.",
                "Actualízalo desde la ventana, o con git pull y cargo build.",
            )
        )
        .into());
    }
    let installed = install::install(&latest, &program, |step| {
        if let Some(line) = step.describe(l) {
            println!("{line}");
        }
    })
    .map_err(|error| format!("{error}\n{}", release_page(&latest)))?;
    change(base, |saved| saved.installed = Some(latest.clone()));
    println!("{}", text::installed(l, &latest));
    println!("{}", installed.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_by_their_numbers() {
        assert_eq!(parse("1.6.0"), Some((1, 6, 0)));
        assert_eq!(parse("v1.10.2"), Some((1, 10, 2)));
        for bad in ["1.6", "1.6.0.1", "1.6.x", "1.6.0-rc1", "", "+1.6.0", "1..0"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        assert!(newer("1.7.0", "1.6.0"));
        assert!(newer("1.6.10", "1.6.9"));
        assert!(newer("2.0.0", "1.99.99"));
        assert!(!newer("1.6.0", "1.6.0"));
        assert!(!newer("1.5.9", "1.6.0"));
        assert!(!newer("garbage", "1.6.0"));
        assert!(!newer("1.7.0", "garbage"));
    }

    #[test]
    fn the_version_from_the_redirect() {
        let at = "https://github.com/felipemarques/RustEmuDroid/releases/tag/v1.6.0";
        assert_eq!(version_of(302, Some(at)), Ok("1.6.0".to_owned()));
        assert_eq!(
            version_of(301, Some("/x/releases/tag/v2.0.1/?a=b")),
            Ok("2.0.1".to_owned())
        );
        // Not a redirect, none at all, somewhere else, not a version.
        assert!(version_of(200, Some(at)).is_err());
        assert!(version_of(404, None).is_err());
        assert!(version_of(302, None).is_err());
        assert!(version_of(302, Some("https://github.com/login")).is_err());
        assert!(version_of(302, Some("https://x/releases/tag/nightly")).is_err());
    }

    #[test]
    fn plain_http_only_to_this_computer() {
        assert!(allowed("https://github.com/a"));
        assert!(allowed("http://127.0.0.1:5571/repo"));
        assert!(allowed("http://localhost/repo"));
        assert!(!allowed("http://example.com/repo"));
        assert!(!allowed("http://127.0.0.1.example.com/repo"));
        assert!(!allowed("ftp://127.0.0.1/repo"));
    }

    #[test]
    fn the_file_is_shared_and_keeps_what_a_newer_version_wrote() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        assert_eq!(Saved::read(base), Saved::default());
        fs::write(base.join(FILE), r#"{"check":true,"future":[1,2]}"#).unwrap();
        change(base, |saved| saved.latest = Some("9.0.0".into()));
        let text = fs::read_to_string(base.join(FILE)).unwrap();
        assert!(text.contains("future"), "{text}");
        let saved = Saved::read(base);
        assert_eq!(saved.check, Some(true));
        assert_eq!(saved.available(), Some("9.0.0"));
        assert_eq!(saved.line(), Some("9.0.0"));
        change(base, |saved| saved.later = Some("9.0.0".into()));
        assert_eq!(Saved::read(base).line(), None);
        // A broken file is read as empty and replaced when something changes.
        fs::write(base.join(FILE), "{").unwrap();
        assert_eq!(Saved::read(base), Saved::default());
    }

    #[test]
    fn older_or_equal_versions_are_not_offered() {
        let mut saved = Saved {
            latest: Some(CURRENT.into()),
            ..Default::default()
        };
        assert_eq!(saved.available(), None);
        saved.latest = Some("0.1.0".into());
        assert_eq!(saved.available(), None);
        saved.latest = Some("999.0.0".into());
        assert_eq!(saved.available(), Some("999.0.0"));
    }

    #[test]
    fn asking_only_when_the_person_said_yes_and_not_too_often() {
        let mut saved = Saved::default();
        let now = 1_000_000;
        assert!(!saved.due(now, true));
        saved.check = Some(false);
        assert!(!saved.due(now, true));
        saved.check = Some(true);
        assert!(saved.due(now, true));
        saved.checked = now - 60;
        // Another window asked a minute ago.
        assert!(!saved.due(now, true));
        saved.checked = now - AT_START.as_secs();
        assert!(saved.due(now, true));
        assert!(!saved.due(now, false));
        saved.checked = now - INTERVAL.as_secs();
        assert!(saved.due(now, false));
        // A clock set back.
        saved.checked = now + 3600;
        assert!(saved.due(now, false));
    }

    #[test]
    fn whats_new_once_after_an_update() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        // The first start with this feature only notes the version.
        assert!(!started(base).1);
        assert_eq!(Saved::read(base).ran.as_deref(), Some(CURRENT));
        assert!(!started(base).1);
        change(base, |saved| {
            saved.ran = Some("0.1.0".into());
            saved.installed = Some(CURRENT.into());
        });
        let (saved, show) = started(base);
        assert!(show);
        assert_eq!(saved.ran.as_deref(), Some(CURRENT));
        // The version installed is the one that runs now.
        assert_eq!(saved.installed, None);
        assert!(!started(base).1);
        // A newer one ran here before (an older program opened): nothing.
        change(base, |saved| saved.ran = Some("999.0.0".into()));
        assert!(!started(base).1);
        assert_eq!(Saved::read(base).ran.as_deref(), Some("999.0.0"));
        change(base, |saved| saved.installed = Some("999.0.1".into()));
        assert!(Saved::read(base).restart_pending());
    }

    #[test]
    fn the_notes_in_short() {
        let notes = "# RustEmuDroid v9.0.0: things\n\nIt does [more](../README.md#x) and **better**.\n\n## A feature\n\n- [x] [a](b) and [c](d)\n\n## Tests\n\n- many\n";
        let text = summary(notes).unwrap();
        assert!(text.starts_with("# RustEmuDroid v9.0.0: things"), "{text}");
        assert!(text.contains("It does more and better."), "{text}");
        assert!(text.contains("- [x] a and c"), "{text}");
        assert!(text.contains("## A feature"));
        assert!(!text.contains("many"));
        assert_eq!(summary("## Tests\n- x"), None);
        assert_eq!(plain("[unclosed and [a](b)"), "[unclosed and a");
    }
}
