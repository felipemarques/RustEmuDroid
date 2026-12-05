//! Installing an APK in the Android of a window and opening it, shared by
//! **Try RustEmuDroid** and by APK files dropped on the window: the ADB
//! calls, scoped to the window's own serial, Android's answer to
//! `adb install` in plain words, and the package an APK declares.

use crate::ui::i18n::Locale;
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
    process::Command,
};

mod manifest;
#[cfg(test)]
mod tests;

pub(in crate::ui) use manifest::package_of;

/// The Android of a window: its ADB client and its serial. Every call goes
/// to this serial only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::ui) struct Link {
    pub adb: PathBuf,
    pub serial: String,
}

/// The ADB command for `args`, addressed to the serial of `link`.
pub(in crate::ui) fn command(
    link: &Link,
    args: impl IntoIterator<Item = impl AsRef<OsStr>>,
) -> Command {
    let mut command = Command::new(&link.adb);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW for the adb client.
    }
    command
        .args(["-s", &link.serial])
        .args(args)
        .stdin(std::process::Stdio::null());
    command
}

/// Runs ADB for `args` on the serial of `link`: its output and errors
/// together, `Err` when ADB failed.
pub(in crate::ui) fn adb(
    link: &Link,
    args: impl IntoIterator<Item = impl AsRef<OsStr>>,
) -> Result<String, String> {
    let out = command(link, args)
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

/// `adb install -r <apk>`: Android's answer, the output of a failed call
/// included, read by [`install_reply`].
pub(in crate::ui) fn install(link: &Link, apk: &Path) -> String {
    adb(
        link,
        [OsStr::new("install"), OsStr::new("-r"), apk.as_os_str()],
    )
    .unwrap_or_else(|error| error)
}

/// Whether the Android behind `link` is the virtual device at `avd`: the
/// serial still belongs to this window's session.
pub(in crate::ui) fn same_session(link: &Link, avd: &Path) -> bool {
    adb(link, ["emu", "avd", "path"]).is_ok_and(|reply| answers_for(&reply, avd))
}

/// Whether the engine's answer to `emu avd path` names `avd`.
pub(in crate::ui) fn answers_for(reply: &str, avd: &Path) -> bool {
    reply
        .lines()
        .next()
        .map(str::trim)
        .is_some_and(|path| Path::new(path) == avd)
}

/// Android's answer to which activity opens `package` from a launcher.
fn resolve_launcher(link: &Link, package: &str) -> Result<String, String> {
    adb(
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
    )
}

/// Whether `package` has an activity a launcher opens.
pub(in crate::ui) fn has_launcher(link: &Link, package: &str) -> bool {
    valid_package(package)
        && resolve_launcher(link, package)
            .is_ok_and(|reply| launcher_activity(&reply, package).is_some())
}

/// Opens the launcher activity of `package` on the Android behind `link`.
pub(in crate::ui) fn open(link: &Link, package: &str, l: Locale) -> Result<(), String> {
    if !valid_package(package) {
        return Err(text::open_failed(l).to_owned());
    }
    let reply = resolve_launcher(link, package)?;
    let activity = launcher_activity(&reply, package)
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

/// The `package/activity` line of `cmd package resolve-activity --brief`.
pub(in crate::ui) fn launcher_activity<'a>(reply: &'a str, package: &str) -> Option<&'a str> {
    reply.lines().rev().map(str::trim).find(|line| {
        line.strip_prefix(package)
            .is_some_and(|rest| rest.starts_with('/') && rest.len() > 1)
    })
}

/// An Android package name: two or more parts of letters, digits and `_`,
/// each starting with a letter. Only such a name reaches Android's shell.
pub(in crate::ui) fn valid_package(package: &str) -> bool {
    let parts: Vec<&str> = package.split('.').collect();
    package.len() <= 255
        && parts.len() >= 2
        && parts.iter().all(|part| {
            part.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
}

/// Android's answer to `adb install`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::ui) enum InstallReply {
    Installed,
    /// Another copy of the app, signed by someone else, is installed.
    OtherCopy,
    /// A newer version of the app is installed.
    Downgrade,
    /// Android has no room for it.
    NoSpace,
    /// The app has native code for none of the processors this Android runs.
    NoMatchingAbis,
    /// The app needs a newer version of Android.
    OlderSdk,
    /// The file is not an APK Android can read.
    Invalid,
    Refused(String),
}

/// Reads the answer of `adb install`.
pub(in crate::ui) fn install_reply(reply: &str) -> InstallReply {
    if reply.lines().any(|line| line.trim() == "Success") {
        InstallReply::Installed
    } else if reply.contains("INSTALL_FAILED_UPDATE_INCOMPATIBLE") {
        InstallReply::OtherCopy
    } else if reply.contains("INSTALL_FAILED_VERSION_DOWNGRADE") {
        InstallReply::Downgrade
    } else if reply.contains("INSTALL_FAILED_INSUFFICIENT_STORAGE") {
        InstallReply::NoSpace
    } else if reply.contains("INSTALL_FAILED_NO_MATCHING_ABIS")
        || reply.contains("INSTALL_FAILED_CPU_ABI_INCOMPATIBLE")
    {
        InstallReply::NoMatchingAbis
    } else if reply.contains("INSTALL_FAILED_OLDER_SDK") {
        InstallReply::OlderSdk
    } else if reply.contains("INSTALL_PARSE_FAILED_")
        || reply.contains("INSTALL_FAILED_INVALID_APK")
        || reply.contains("INSTALL_FAILED_INVALID_URI")
    {
        InstallReply::Invalid
    } else {
        InstallReply::Refused(reply.trim().to_owned())
    }
}

/// Why Android refused an APK, in plain words. `None` for an installed one.
pub(in crate::ui) fn reason(reply: &InstallReply, l: Locale) -> Option<String> {
    Some(match reply {
        InstallReply::Installed => return None,
        InstallReply::OtherCopy => l
            .pick(
                "Outra cópia deste app, assinada por outra fonte, já está instalada. Desinstale-a no Android e tente de novo.",
                "Another copy of this app, signed by another source, is already installed. Uninstall it in Android and try again.",
                "Ya hay otra copia de esta aplicación, firmada por otra fuente. Desinstálala en Android y vuelve a intentarlo.",
            )
            .to_owned(),
        InstallReply::Downgrade => l
            .pick(
                "Uma versão mais nova deste app já está instalada.",
                "A newer version of this app is already installed.",
                "Ya hay instalada una versión más nueva de esta aplicación.",
            )
            .to_owned(),
        InstallReply::NoSpace => text::no_space(l).to_owned(),
        InstallReply::NoMatchingAbis => l
            .pick(
                "Este app não foi feito para o tipo de processador deste Android.",
                "This app was not made for the processor type of this Android.",
                "Esta aplicación no está hecha para el tipo de procesador de este Android.",
            )
            .to_owned(),
        InstallReply::OlderSdk => l
            .pick(
                "Este app precisa de uma versão mais nova do Android.",
                "This app needs a newer version of Android.",
                "Esta aplicación necesita una versión más nueva de Android.",
            )
            .to_owned(),
        InstallReply::Invalid => l
            .pick(
                "O arquivo não é um APK válido ou está danificado.",
                "The file is not a valid APK, or it is damaged.",
                "El archivo no es un APK válido o está dañado.",
            )
            .to_owned(),
        InstallReply::Refused(reply) => format!("{} {reply}", text::install_failed(l)),
    })
}

pub(in crate::ui) mod text {
    use crate::ui::i18n::Locale;

    pub(in crate::ui) fn install_failed(l: Locale) -> &'static str {
        l.pick(
            "O Android recusou a instalação.",
            "Android refused the installation.",
            "Android ha rechazado la instalación.",
        )
    }

    pub(in crate::ui) fn no_space(l: Locale) -> &'static str {
        l.pick(
            "Falta espaço no Android para instalar.",
            "Android is out of space for the installation.",
            "Android no tiene espacio para la instalación.",
        )
    }

    pub(in crate::ui) fn open_failed(l: Locale) -> &'static str {
        l.pick(
            "Instalado, mas o Android não o abriu.",
            "Installed, but Android did not open it.",
            "Instalado, pero Android no lo ha abierto.",
        )
    }
}
