//! The table of **Try RustEmuDroid**: free, open-source games and apps,
//! each pinned to one published APK by its address, size and SHA-256.
//! The table is checked when it is read; an entry that breaks a rule makes
//! the whole table invalid, so a mistake shows in the tests and never as a
//! half-working list.

use crate::ui::i18n::Locale;
use serde::Deserialize;

/// The table in the program. Edit it with the rules of [`parse`].
pub(super) const BUILT_IN: &str = include_str!("catalog.json");

/// The only host the downloads come from: the public repository of
/// open-source Android apps whose published APKs the table pins.
pub(super) const HOST: &str = "f-droid.org";
/// The folders of that host that hold published APKs: the current ones and,
/// once a newer version replaces them, the archive.
const FOLDERS: [&str; 2] = ["/repo/", "/archive/"];
/// A ceiling for one download, well above the largest entry.
pub(super) const MAX_SIZE: u64 = 400 * 1024 * 1024;
/// A ceiling for one picture.
pub(super) const MAX_PICTURE: u64 = 2 * 1024 * 1024;
/// The table stays small: a few items, each testing something else.
const MAX_ITEMS: usize = 8;
/// The Android ABIs an entry may name.
const ABIS: [&str; 4] = ["x86_64", "x86", "arm64-v8a", "armeabi-v7a"];

/// A text in the three languages of the program.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Words {
    #[serde(rename = "pt-br")]
    pt_br: String,
    #[serde(rename = "en-us")]
    en_us: String,
    #[serde(rename = "es-es")]
    es_es: String,
}

impl Words {
    pub(super) fn get(&self, locale: Locale) -> &str {
        match locale {
            Locale::PtBr => &self.pt_br,
            Locale::EnUs => &self.en_us,
            Locale::EsEs => &self.es_es,
        }
    }

    fn complete(&self) -> bool {
        Locale::ALL
            .into_iter()
            .all(|locale| !self.get(locale).trim().is_empty())
    }
}

/// What an item lets the user try, shown as small labels.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Tag {
    ThreeD,
    TwoD,
    Vulkan,
    Gles,
    Gamepad,
    KeyboardMouse,
    ArmTranslation,
    RemotePlay,
}

impl Tag {
    pub(super) fn label(self, l: Locale) -> &'static str {
        match self {
            Self::ThreeD => "3D",
            Self::TwoD => "2D",
            Self::Vulkan => "Vulkan",
            Self::Gles => "OpenGL ES",
            Self::Gamepad => l.pick("Controle", "Gamepad", "Mando"),
            Self::KeyboardMouse => {
                l.pick("Teclado e mouse", "Keyboard and mouse", "Teclado y ratón")
            }
            Self::ArmTranslation => l.pick("Tradução ARM", "ARM translation", "Traducción ARM"),
            Self::RemotePlay => l.pick("Jogar remoto", "Remote play", "Juego remoto"),
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Item {
    /// A short name for the item, used by the program only.
    pub id: String,
    /// The Android package: once installed, the game shows its own name.
    pub package: String,
    pub version_code: u64,
    /// Bytes of the APK.
    pub size: u64,
    /// SHA-256 of the APK, lowercase hex.
    pub sha256: String,
    /// Where the APK is published, tried in order (the same file).
    pub urls: Vec<String>,
    /// The license of the app, as an SPDX expression.
    pub license: String,
    /// The app's icon as the repository publishes it with the app.
    pub icon: Picture,
    /// The ABIs the APK has native code for.
    pub abis: Vec<String>,
    pub tags: Vec<Tag>,
    /// What it is, without its name.
    pub title: Words,
    /// What to look at in it.
    pub about: Words,
}

/// A picture of an item, pinned as its APK is.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Picture {
    /// A PNG of the app on the repository, see [`allowed_picture_url`].
    pub url: String,
    pub size: u64,
    pub sha256: String,
    /// The license the picture is published under, as an SPDX expression.
    pub license: String,
}

impl Item {
    /// Only ARM code: it runs through the image's ARM translation.
    pub(super) fn arm_only(&self) -> bool {
        self.abis.iter().all(|abi| abi.starts_with("arm"))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Table {
    version: u32,
    items: Vec<Item>,
}

/// Reads and checks the table.
pub(super) fn parse(json: &str) -> Result<Vec<Item>, String> {
    let table: Table = serde_json::from_str(json).map_err(|error| error.to_string())?;
    if table.version != 1 {
        return Err(format!("unknown table version {}", table.version));
    }
    if table.items.is_empty() || table.items.len() > MAX_ITEMS {
        return Err(format!(
            "{} items, expected 1 to {MAX_ITEMS}",
            table.items.len()
        ));
    }
    for (index, item) in table.items.iter().enumerate() {
        check(item).map_err(|error| format!("{}: {error}", item.id))?;
        if table.items[..index]
            .iter()
            .any(|other| other.id == item.id || other.package == item.package)
        {
            return Err(format!("{}: repeated id or package", item.id));
        }
    }
    Ok(table.items)
}

fn check(item: &Item) -> Result<(), String> {
    if item.id.is_empty()
        || !item
            .id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err("invalid id".into());
    }
    if !valid_package(&item.package) {
        return Err("invalid package".into());
    }
    if item.version_code == 0 {
        return Err("invalid version code".into());
    }
    if item.size == 0 || item.size > MAX_SIZE {
        return Err("invalid size".into());
    }
    if !valid_sha256(&item.sha256) {
        return Err("invalid sha256".into());
    }
    if item.urls.is_empty() {
        return Err("no address".into());
    }
    // Every address names this very file: the package and its version.
    let file = format!("{}_{}.apk", item.package, item.version_code);
    for url in &item.urls {
        if !allowed_url(url) || !url.ends_with(&format!("/{file}")) {
            return Err(format!("address not allowed: {url}"));
        }
    }
    if item.license.trim().is_empty() {
        return Err("no license".into());
    }
    let icon = &item.icon;
    if !allowed_picture_url(&icon.url, &item.package) {
        return Err(format!("picture address not allowed: {}", icon.url));
    }
    if icon.size == 0 || icon.size > MAX_PICTURE || !valid_sha256(&icon.sha256) {
        return Err("invalid picture size or sha256".into());
    }
    if icon.license.trim().is_empty() {
        return Err("no picture license".into());
    }
    if item.abis.is_empty() || item.abis.iter().any(|abi| !ABIS.contains(&abi.as_str())) {
        return Err("invalid ABI list".into());
    }
    if item.tags.is_empty() {
        return Err("no tags".into());
    }
    if item.tags.contains(&Tag::ArmTranslation) != item.arm_only() {
        return Err("the ARM translation tag must match an ARM-only APK".into());
    }
    if !item.title.complete() || !item.about.complete() {
        return Err("text missing in a language".into());
    }
    Ok(())
}

fn valid_sha256(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// An Android package name: two or more parts of letters, digits and `_`,
/// each starting with a letter.
fn valid_package(package: &str) -> bool {
    let parts: Vec<&str> = package.split('.').collect();
    parts.len() >= 2
        && parts.iter().all(|part| {
            part.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
}

/// The only addresses a download may use: HTTPS on [`HOST`], default port,
/// no user, query or fragment, an APK in one of its published folders.
pub(super) fn allowed_url(url: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url) else {
        return false;
    };
    if parsed.scheme() != "https"
        || parsed.host_str() != Some(HOST)
        || parsed.port().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return false;
    }
    let path = parsed.path();
    FOLDERS.iter().any(|folder| {
        path.strip_prefix(folder).is_some_and(|name| {
            name.len() > ".apk".len()
                && name.ends_with(".apk")
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        })
    })
}

/// The folders where the repository publishes the launcher icon it reads
/// from each APK, one per screen density, named `<package>.<versionCode>.png`.
const ICON_FOLDERS: [&str; 6] = [
    "icons-120",
    "icons-160",
    "icons-240",
    "icons-320",
    "icons-480",
    "icons-640",
];

/// The only addresses a picture may use: HTTPS on [`HOST`] as for the
/// APKs, and a PNG of `package` only, in one of two places:
/// - the app's own published pictures, under one language folder
///   (`/repo/<package>/<language>/<name>.png`);
/// - the icon the repository took from one of the app's APKs, for an app
///   that publishes no picture of its own
///   (`/repo/icons-<density>/<package>.<versionCode>.png`).
pub(super) fn allowed_picture_url(url: &str, package: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url) else {
        return false;
    };
    if parsed.scheme() != "https"
        || parsed.host_str() != Some(HOST)
        || parsed.port().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return false;
    }
    let Some(path) = parsed.path().strip_prefix("/repo/") else {
        return false;
    };
    if let Some((folder, name)) = path.split_once('/')
        && ICON_FOLDERS.contains(&folder)
    {
        return name
            .strip_prefix(package)
            .and_then(|rest| rest.strip_prefix('.'))
            .and_then(|rest| rest.strip_suffix(".png"))
            .is_some_and(|code| !code.is_empty() && code.bytes().all(|b| b.is_ascii_digit()));
    }
    let Some(rest) = path
        .strip_prefix(package)
        .and_then(|rest| rest.strip_prefix('/'))
    else {
        return false;
    };
    let Some((language, name)) = rest.split_once('/') else {
        return false;
    };
    !language.is_empty()
        && language
            .bytes()
            .all(|b| b.is_ascii_alphabetic() || b == b'-')
        && name.len() > ".png".len()
        && name.ends_with(".png")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'='))
}

/// What Android reports about itself and the app, read before installing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct GuestFacts {
    /// The ABIs Android runs apps for (`ro.product.cpu.abilist`), the ones
    /// of the image's ARM translation included.
    pub abis: Vec<String>,
    /// The version code of the app if it is installed.
    pub installed: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Decision {
    /// This version or a newer one is installed: just open it.
    Open,
    /// Download, check and install, then open.
    Install,
    /// This Android runs none of the APK's ABIs.
    Unsupported,
}

pub(super) fn decide(item: &Item, guest: &GuestFacts) -> Decision {
    if !item.abis.iter().any(|abi| guest.abis.contains(abi)) {
        return Decision::Unsupported;
    }
    match guest.installed {
        Some(code) if code >= item.version_code => Decision::Open,
        _ => Decision::Install,
    }
}

/// Reads `ro.product.cpu.abilist`.
pub(super) fn parse_abis(reply: &str) -> Vec<String> {
    reply
        .trim()
        .split(',')
        .map(str::trim)
        .filter(|abi| !abi.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The `versionCode` of the installed app in `dumpsys package <package>`,
/// if the reply is about that package (an app that is not installed gives
/// no package section).
pub(super) fn installed_version(reply: &str, package: &str) -> Option<u64> {
    let section = reply
        .split("Package [")
        .skip(1)
        .find(|part| part.starts_with(&format!("{package}]")))?;
    section.split_whitespace().find_map(|word| {
        word.strip_prefix("versionCode=")
            .and_then(|code| code.parse().ok())
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum InstallReply {
    Installed,
    /// Another copy of the app, signed by someone else, is installed.
    OtherCopy,
    /// Android has no room for it.
    NoSpace,
    Refused(String),
}

/// Reads the answer of `adb install`.
pub(super) fn install_reply(reply: &str) -> InstallReply {
    if reply.lines().any(|line| line.trim() == "Success") {
        InstallReply::Installed
    } else if reply.contains("INSTALL_FAILED_UPDATE_INCOMPATIBLE")
        || reply.contains("INSTALL_FAILED_VERSION_DOWNGRADE")
    {
        InstallReply::OtherCopy
    } else if reply.contains("INSTALL_FAILED_INSUFFICIENT_STORAGE") {
        InstallReply::NoSpace
    } else {
        InstallReply::Refused(reply.trim().to_owned())
    }
}

/// `size` bytes as the dialog shows them: megabytes, with the language's
/// decimal mark under 10 MB.
pub(super) fn size_label(size: u64, l: Locale) -> String {
    let mb = size as f64 / 1_000_000.;
    let text = if mb < 10. {
        format!("{mb:.1}")
    } else {
        format!("{mb:.0}")
    };
    let text = match l {
        Locale::EnUs => text,
        Locale::PtBr | Locale::EsEs => text.replace('.', ","),
    };
    format!("{text} MB")
}
