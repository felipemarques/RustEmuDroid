//! The work behind an item of **Try RustEmuDroid**, in its own thread:
//! download the APK from the pinned address, check its size and SHA-256
//! while it arrives, wait for Android, install it and open it.

use super::catalog::{self, Decision, GuestFacts, InstallReply, Item};
use crate::ui::i18n::Locale;
use sha2::{Digest, Sha256};
use std::{
    ffi::OsStr,
    io::{Read, Write},
    path::PathBuf,
    process::Command,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

/// The Android of this window, given by the window once Android is ready.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Link {
    pub adb: PathBuf,
    pub serial: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Stage {
    Downloading,
    /// The APK is checked and waits for Android to be ready.
    WaitingForAndroid,
    Installing,
    Opening,
    Done(Result<Finished, String>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Finished {
    Installed,
    /// It was already installed (this version or newer) and was opened.
    Opened,
}

/// What the window and the worker share.
pub(super) struct Shared {
    pub stage: Mutex<Stage>,
    pub bytes: AtomicU64,
    pub cancel: AtomicBool,
    pub link: Mutex<Option<Link>>,
}

impl Shared {
    pub(super) fn new() -> Self {
        Self {
            stage: Mutex::new(Stage::Downloading),
            bytes: AtomicU64::new(0),
            cancel: AtomicBool::new(false),
            link: Mutex::new(None),
        }
    }

    pub(super) fn stage(&self) -> Stage {
        self.stage
            .lock()
            .map(|stage| stage.clone())
            .unwrap_or(Stage::Done(Err(String::new())))
    }

    fn set(&self, stage: Stage) {
        if let Ok(mut current) = self.stage.lock() {
            *current = stage;
        }
    }

    fn link(&self) -> Option<Link> {
        self.link.lock().ok().and_then(|link| link.clone())
    }
}

/// Why a download was refused.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Refusal {
    /// More bytes than the table says.
    TooLarge,
    /// Fewer bytes than the table says.
    WrongSize(u64),
    /// The right size with other contents.
    WrongHash(String),
    Canceled,
    Io(String),
}

/// Copies `source` into `sink`, hashing it, and accepts it only with exactly
/// `size` bytes and the SHA-256 `sha256`. `progress` gets the bytes so far.
pub(super) fn copy_verified(
    mut source: impl Read,
    mut sink: impl Write,
    size: u64,
    sha256: &str,
    progress: &AtomicU64,
    cancel: &AtomicBool,
) -> Result<(), Refusal> {
    let mut hasher = Sha256::new();
    let mut total = 0_u64;
    let mut buffer = vec![0_u8; 256 * 1024];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(Refusal::Canceled);
        }
        let read = match source.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(Refusal::Io(error.to_string())),
        };
        total += read as u64;
        if total > size {
            return Err(Refusal::TooLarge);
        }
        hasher.update(&buffer[..read]);
        sink.write_all(&buffer[..read])
            .map_err(|error| Refusal::Io(error.to_string()))?;
        progress.store(total, Ordering::Relaxed);
    }
    if total != size {
        return Err(Refusal::WrongSize(total));
    }
    let digest: String = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if digest != sha256 {
        return Err(Refusal::WrongHash(digest));
    }
    sink.flush().map_err(|error| Refusal::Io(error.to_string()))
}

pub(super) fn client() -> reqwest::Result<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .https_only(true)
        // A redirect could lead off the allowed host: none are followed.
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("RustEmuDroid/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(15))
        // Each read of the body has this deadline, not the whole download.
        .timeout(Duration::from_secs(45))
        .build()
}

/// Downloads `item` into a new temporary file and returns it checked. The
/// file is removed when it is dropped.
pub(super) fn download(
    item: &Item,
    shared: &Shared,
    l: Locale,
) -> Result<tempfile::NamedTempFile, String> {
    let client = client().map_err(|error| error.to_string())?;
    let mut last = String::new();
    for url in &item.urls {
        // Checked again here: only allowed addresses reach the network.
        if !catalog::allowed_url(url) {
            return Err(format!("{}: {url}", text::address_refused(l)));
        }
        let response = match client.get(url).send() {
            Ok(response) => response,
            Err(error) => {
                last = error.to_string();
                continue;
            }
        };
        let status = response.status();
        if !status.is_success() {
            // A newer version moved the file to another folder: the next address.
            last = format!("HTTP {status}");
            continue;
        }
        if response
            .content_length()
            .is_some_and(|length| length != item.size)
        {
            return Err(text::refusal(
                &Refusal::WrongSize(response.content_length().unwrap_or(0)),
                l,
            ));
        }
        let mut file = tempfile::Builder::new()
            .prefix("rustemudroid-try-")
            .suffix(".apk")
            .tempfile()
            .map_err(|error| error.to_string())?;
        shared.bytes.store(0, Ordering::Relaxed);
        copy_verified(
            response,
            file.as_file_mut(),
            item.size,
            &item.sha256,
            &shared.bytes,
            &shared.cancel,
        )
        .map_err(|refusal| text::refusal(&refusal, l))?;
        return Ok(file);
    }
    Err(format!("{} {last}", text::download_failed(l))
        .trim()
        .to_owned())
}

fn adb(link: &Link, args: impl IntoIterator<Item = impl AsRef<OsStr>>) -> Result<String, String> {
    let mut command = Command::new(&link.adb);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW for the adb client.
    }
    let out = command
        .args(["-s", &link.serial])
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| error.to_string())?;
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout).trim(),
        String::from_utf8_lossy(&out.stderr).trim()
    );
    if out.status.success() {
        Ok(text.trim().to_owned())
    } else {
        Err(text.trim().to_owned())
    }
}

fn facts(link: &Link, package: &str) -> Result<GuestFacts, String> {
    let abis = catalog::parse_abis(&adb(link, ["shell", "getprop", "ro.product.cpu.abilist"])?);
    let installed = adb(link, ["shell", "dumpsys", "package", package])
        .ok()
        .and_then(|reply| catalog::installed_version(&reply, package));
    Ok(GuestFacts { abis, installed })
}

fn open(link: &Link, package: &str, l: Locale) -> Result<(), String> {
    let reply = adb(
        link,
        [
            "shell",
            "cmd",
            "package",
            "resolve-activity",
            "--brief",
            "--user",
            "current",
            "-a",
            "android.intent.action.MAIN",
            "-c",
            "android.intent.category.LAUNCHER",
            package,
        ],
    )?;
    let activity = reply
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| line.starts_with(package) && line.contains('/'))
        .ok_or_else(|| format!("{} {reply}", text::open_failed(l)))?
        .to_owned();
    let out = adb(
        link,
        ["shell", "am", "start", "--user", "current", "-n", &activity],
    )?;
    if out.contains("Error") {
        return Err(format!("{} {out}", text::open_failed(l)));
    }
    Ok(())
}

/// Waits for the window to hand over Android. `None` when canceled.
fn wait_for_android(shared: &Shared) -> Option<Link> {
    loop {
        if shared.cancel.load(Ordering::Relaxed) {
            return None;
        }
        if let Some(link) = shared.link() {
            return Some(link);
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

/// Everything for one item, from the download to the game on screen.
pub(super) fn run(item: &Item, shared: &Arc<Shared>, l: Locale) -> Result<Finished, String> {
    let canceled = || text::canceled(l).to_owned();
    // With Android already on screen, an installed copy saves the download.
    if let Some(link) = shared.link() {
        let guest = facts(&link, &item.package)?;
        match catalog::decide(item, &guest) {
            Decision::Unsupported => return Err(text::unsupported(&guest.abis, l)),
            Decision::Open => {
                shared.set(Stage::Opening);
                open(&link, &item.package, l)?;
                return Ok(Finished::Opened);
            }
            Decision::Install => {}
        }
    }
    shared.set(Stage::Downloading);
    let apk = download(item, shared, l)?;
    shared.set(Stage::WaitingForAndroid);
    let link = wait_for_android(shared).ok_or_else(canceled)?;
    let guest = facts(&link, &item.package)?;
    match catalog::decide(item, &guest) {
        Decision::Unsupported => return Err(text::unsupported(&guest.abis, l)),
        Decision::Open => {
            shared.set(Stage::Opening);
            open(&link, &item.package, l)?;
            return Ok(Finished::Opened);
        }
        Decision::Install => {}
    }
    if shared.cancel.load(Ordering::Relaxed) {
        return Err(canceled());
    }
    shared.set(Stage::Installing);
    let path = apk.path().as_os_str().to_owned();
    let reply =
        adb(&link, [OsStr::new("install"), OsStr::new("-r"), &path]).unwrap_or_else(|error| error);
    match catalog::install_reply(&reply) {
        InstallReply::Installed => {}
        InstallReply::OtherCopy => return Err(text::other_copy(l).to_owned()),
        InstallReply::NoSpace => return Err(text::no_space(l).to_owned()),
        InstallReply::Refused(reply) => return Err(format!("{} {reply}", text::install_failed(l))),
    }
    drop(apk);
    shared.set(Stage::Opening);
    open(&link, &item.package, l)?;
    Ok(Finished::Installed)
}

/// Starts [`run`] in its own thread.
pub(super) fn spawn(item: Item, l: Locale, ctx: eframe::egui::Context) -> Arc<Shared> {
    let shared = Arc::new(Shared::new());
    let worker = shared.clone();
    std::thread::spawn(move || {
        let result = run(&item, &worker, l);
        worker.set(Stage::Done(result));
        ctx.request_repaint();
    });
    shared
}

pub(super) mod text {
    use crate::ui::i18n::Locale;

    pub(in crate::ui::try_it) fn refusal(refusal: &super::Refusal, l: Locale) -> String {
        use super::Refusal;
        match refusal {
            Refusal::TooLarge | Refusal::WrongSize(_) => l
                .pick(
                    "O arquivo baixado não tem o tamanho esperado e foi descartado.",
                    "The downloaded file does not have the expected size and was discarded.",
                    "El archivo descargado no tiene el tamaño esperado y se ha descartado.",
                )
                .to_owned(),
            Refusal::WrongHash(_) => l
                .pick(
                    "O arquivo baixado não confere com a impressão digital (SHA-256) esperada e foi descartado.",
                    "The downloaded file does not match the expected fingerprint (SHA-256) and was discarded.",
                    "El archivo descargado no coincide con la huella (SHA-256) esperada y se ha descartado.",
                )
                .to_owned(),
            Refusal::Canceled => canceled(l).to_owned(),
            Refusal::Io(error) => format!("{} {error}", download_failed(l)),
        }
    }

    pub(in crate::ui::try_it) fn canceled(l: Locale) -> &'static str {
        l.pick("Cancelado.", "Canceled.", "Cancelado.")
    }

    pub(in crate::ui::try_it) fn download_failed(l: Locale) -> &'static str {
        l.pick(
            "Não foi possível baixar.",
            "Could not download.",
            "No se ha podido descargar.",
        )
    }

    pub(in crate::ui::try_it) fn address_refused(l: Locale) -> &'static str {
        l.pick(
            "Endereço de download não permitido",
            "Download address not allowed",
            "Dirección de descarga no permitida",
        )
    }

    pub(in crate::ui::try_it) fn install_failed(l: Locale) -> &'static str {
        l.pick(
            "O Android recusou a instalação.",
            "Android refused the installation.",
            "Android ha rechazado la instalación.",
        )
    }

    pub(in crate::ui::try_it) fn other_copy(l: Locale) -> &'static str {
        l.pick(
            "Outra cópia deste app, assinada por outra fonte, já está instalada. Abra-a pela biblioteca ou desinstale-a antes.",
            "Another copy of this app, signed by another source, is already installed. Open it from the library or uninstall it first.",
            "Ya hay otra copia de esta aplicación, firmada por otra fuente. Ábrela desde la biblioteca o desinstálala antes.",
        )
    }

    pub(in crate::ui::try_it) fn no_space(l: Locale) -> &'static str {
        l.pick(
            "Falta espaço no Android para instalar.",
            "Android is out of space for the installation.",
            "Android no tiene espacio para la instalación.",
        )
    }

    pub(in crate::ui::try_it) fn open_failed(l: Locale) -> &'static str {
        l.pick(
            "Instalado, mas o Android não o abriu.",
            "Installed, but Android did not open it.",
            "Instalado, pero Android no lo ha abierto.",
        )
    }

    pub(in crate::ui::try_it) fn unsupported(abis: &[String], l: Locale) -> String {
        format!(
            "{} ({})",
            l.pick(
                "Este Android não roda o código deste app.",
                "This Android does not run this app's code.",
                "Este Android no ejecuta el código de esta aplicación.",
            ),
            abis.join(", ")
        )
    }
}
