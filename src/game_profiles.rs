//! Per-game compatibility profiles: settings the client applies by itself for
//! one game, keyed by the game's Android package name.
//!
//! The built-in table (`game_profiles/table.json`) ships inside the client and
//! carries a version. An optional `game-profiles.json` next to `launcher.json`
//! adds entries or replaces built-in ones; its entries are looked at first.
//! An entry can be limited to a class of graphics card (the card the engine
//! chose for Android, read from the engine's log), so a game that needs a
//! setting on an integrated card keeps the defaults on a dedicated one.
//!
//! What an entry can carry, and when it takes effect:
//!
//! - `gles_driver`: Android's per-app OpenGL ES driver (`angle` or `native`).
//!   Set in Android while it starts, for every entry, so the choice is in
//!   place before the game opens. A game whose profile does not choose the
//!   driver gets ANGLE when its APK carries the library of an engine that
//!   refuses Android's own driver, when it carries the engine's fifth version
//!   and Android has a device model, or when the instance asks for OpenGL ES
//!   3.2 for every app (`android::angle_choices`, [`AutoAngle`]), at boot or
//!   when it first comes to the front. A choice the client added is taken
//!   back once its game no longer has a reason for it.
//! - `launch_extras`: string extras of the game's launch intent, for games
//!   whose engine reads its command line from one. When the game was opened
//!   without them, the client opens it again with them, once per process.
//! - `shared_vulkan_memory`, `vulkan_layer` and `refresh_rate`: engine
//!   settings fixed when Android starts. When the game is in front and the
//!   running Android lacks them, the client offers once to restart Android
//!   with the game's settings; it never restarts on its own.
//! - `refresh_rate` above 60 also sets Android's refresh floor, only while
//!   the game is in front, at the highest of 90, 120 or 144 Hz that the
//!   client's monitor shows (never above the requested rate). Only for games
//!   that draw more than 60 frames per second: a game that holds 60 is shown
//!   at 45 on a 90 Hz display. `refresh_rate: 60` marks such a game: when
//!   Android runs at a rate that 60 does not divide, the offer is a restart
//!   at 60 Hz.
//! - `gpu_identity`: the graphics card name, and optionally the vendor and
//!   device IDs, that Vulkan reports to Android while the game's process
//!   runs. Off unless an entry asks for it.
//! - `device`: a device model preset (`devices.json`, [`devices`]): the
//!   phone model, brand and chip Android reports to apps, fixed when Android
//!   starts. When the game is in front and the running Android has another
//!   model, the client offers once to restart Android with this one. A
//!   model chosen in Settings applies to every app; the graphics card name
//!   of the model in use is reported to every app that opens a window,
//!   unless its profile has a `gpu_identity` of its own.
//!
//! Each entry has a per-game switch in Settings; a game switched off gets no
//! setting from its profile.
// The command-line build uses only the OpenGL ES driver part.
#![cfg_attr(not(feature = "ui"), allow(dead_code))]

pub(crate) mod devices;

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

use serde_json::Value;

pub(crate) use crate::android::angle_choices::Engine;
use crate::locale::Locale;

/// The version of the built-in table's format. A file with a higher version
/// is read for the keys this client knows.
pub(crate) const TABLE_VERSION: u64 = 1;
const BUILT_IN: &str = include_str!("game_profiles/table.json");
/// The user's own entries, next to `launcher.json`.
pub(crate) const OVERRIDES_FILE: &str = "game-profiles.json";
/// `0` or `off`: no profile applies. `accept`: an offer to restart Android
/// with a game's settings is accepted without asking (for tests).
pub(crate) const SWITCH_VARIABLE: &str = "RUSTEMUDROID_GAME_PROFILES";
/// Larger files are not read.
const MAX_FILE: u64 = 256 * 1024;

/// The class of the graphics card the engine chose for Android.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum CardClass {
    /// Not known yet (before the engine chose a card) or not Vulkan.
    #[default]
    Unknown,
    Integrated,
    Dedicated,
    /// A processor-based Vulkan device.
    Software,
}

impl CardClass {
    /// The class of the card the engine selected, from its log: the last
    /// `Selecting Vulkan device:` line and that device's `Found physical
    /// GPU` line of the same boot.
    pub(crate) fn from_engine_log(log: &str) -> (Self, Option<String>) {
        let selected = log.lines().rev().find_map(|line| {
            line.split_once("Selecting Vulkan device: ")
                .map(|(_, selection)| selection)
        });
        let Some((name, _)) = selected.and_then(|entry| entry.rsplit_once(", Version: ")) else {
            return (Self::Unknown, None);
        };
        let kinds: BTreeSet<&str> = log
            .lines()
            .filter_map(|line| {
                let (_, device) = line.split_once("Found physical GPU '")?;
                let (found, properties) = device.rsplit_once("', type: ")?;
                let (kind, _) = properties.split_once(',')?;
                (found == name).then_some(kind.trim())
            })
            .collect();
        let class = match kinds.iter().next().copied() {
            _ if kinds.len() != 1 => Self::Unknown,
            Some("VK_PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU") => Self::Integrated,
            Some("VK_PHYSICAL_DEVICE_TYPE_DISCRETE_GPU") => Self::Dedicated,
            Some("VK_PHYSICAL_DEVICE_TYPE_CPU") => Self::Software,
            _ => Self::Unknown,
        };
        (class, Some(name.trim().to_owned()))
    }

    pub(crate) fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::Unknown => locale.pick("desconhecida", "unknown", "desconocida"),
            Self::Integrated => locale.pick("integrada", "integrated", "integrada"),
            Self::Dedicated => locale.pick("dedicada", "dedicated", "dedicada"),
            Self::Software => locale.pick("no processador", "on the processor", "en el procesador"),
        }
    }
}

/// Which cards an entry is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum CardCondition {
    #[default]
    Any,
    Integrated,
    Dedicated,
}

impl CardCondition {
    fn parse(text: &str) -> Option<Self> {
        match text {
            "any" => Some(Self::Any),
            "integrated" => Some(Self::Integrated),
            "dedicated" | "discrete" => Some(Self::Dedicated),
            _ => None,
        }
    }

    pub(crate) fn matches(self, card: CardClass) -> bool {
        match self {
            Self::Any => true,
            Self::Integrated => card == CardClass::Integrated,
            Self::Dedicated => card == CardClass::Dedicated,
        }
    }

    pub(crate) fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::Any => locale.pick(
                "em qualquer placa de vídeo",
                "on any graphics card",
                "en cualquier tarjeta gráfica",
            ),
            Self::Integrated => locale.pick(
                "com gráficos integrados",
                "on integrated graphics",
                "con gráficos integrados",
            ),
            Self::Dedicated => locale.pick(
                "com placa de vídeo dedicada",
                "on a dedicated graphics card",
                "con tarjeta gráfica dedicada",
            ),
        }
    }
}

/// Android's per-app OpenGL ES driver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GlesDriver {
    /// The system image's own driver, which sends OpenGL ES to the engine.
    Native,
    /// ANGLE, which draws OpenGL ES with Android's Vulkan driver.
    Angle,
}

/// What Vulkan reports to Android as the graphics card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GpuIdentity {
    pub name: String,
    pub vendor_id: Option<u32>,
    pub device_id: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Settings {
    pub gles_driver: Option<GlesDriver>,
    /// Name and value of each string extra, in the order given.
    pub launch_extras: Vec<(String, String)>,
    pub shared_vulkan_memory: bool,
    pub vulkan_layer: Vec<String>,
    pub refresh_rate: Option<u16>,
    pub gpu_identity: Option<GpuIdentity>,
    /// A device model preset ([`devices`]) by its id.
    pub device: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Origin {
    BuiltIn,
    User,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub package: String,
    pub card: CardCondition,
    pub settings: Settings,
    pub origin: Origin,
}

/// Engine settings fixed when Android starts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct BootNeeds {
    pub shared_vulkan_memory: bool,
    pub vulkan_layer: Vec<String>,
    /// The display rate Android starts with: above 60 Hz, or 60 Hz for a
    /// game that holds 60 frames per second.
    pub refresh_rate: Option<u16>,
    /// The device model preset Android starts with ([`devices`]).
    pub device: Option<String>,
}

impl BootNeeds {
    pub(crate) fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// What `self` asks for that the running Android (`session`) lacks.
    pub(crate) fn missing_from(&self, session: &Self) -> Self {
        Self {
            shared_vulkan_memory: self.shared_vulkan_memory && !session.shared_vulkan_memory,
            vulkan_layer: self
                .vulkan_layer
                .iter()
                .filter(|switch| !session.vulkan_layer.contains(switch))
                .cloned()
                .collect(),
            refresh_rate: restart_rate(self.refresh_rate, session.refresh_rate),
            device: self
                .device
                .clone()
                .filter(|device| session.device.as_ref() != Some(device)),
        }
    }

    /// The settings of a restart for `self` on top of the running ones.
    pub(crate) fn merged_with(&self, session: &Self) -> Self {
        let mut vulkan_layer = session.vulkan_layer.clone();
        for switch in &self.vulkan_layer {
            if !vulkan_layer.contains(switch) {
                vulkan_layer.push(switch.clone());
            }
        }
        Self {
            shared_vulkan_memory: self.shared_vulkan_memory || session.shared_vulkan_memory,
            vulkan_layer,
            // Only a rate the running one does not cover: otherwise Android
            // starts at the saved rate, as without the game.
            refresh_rate: restart_rate(self.refresh_rate, session.refresh_rate),
            device: self.device.clone().or_else(|| session.device.clone()),
        }
    }

    /// One line per setting, for an offer and the details.
    pub(crate) fn describe(&self, locale: Locale) -> Vec<String> {
        let mut lines = Vec::new();
        if self.shared_vulkan_memory {
            lines.push(shared_memory_label(locale).to_owned());
        }
        if !self.vulkan_layer.is_empty() {
            lines.push(layer_label(&self.vulkan_layer, locale));
        }
        if let Some(rate) = self.refresh_rate {
            lines.push(refresh_label(rate, locale));
        }
        if let Some(line) = self.device.as_deref().map(|id| device_line(id, locale)) {
            lines.push(line);
        }
        lines
    }
}

/// The device model line of a preset id.
fn device_line(id: &str, locale: Locale) -> String {
    devices::find(id).map_or_else(
        || {
            format!(
                "{}: {id}",
                locale.pick(
                    "Modelo do aparelho",
                    "Device model",
                    "Modelo del dispositivo"
                )
            )
        },
        |device| device.describe(locale),
    )
}

fn shared_memory_label(locale: Locale) -> &'static str {
    locale.pick(
        "Memória Vulkan compartilhada",
        "Shared Vulkan memory",
        "Memoria Vulkan compartida",
    )
}

fn layer_label(switches: &[String], locale: Locale) -> String {
    format!(
        "{}: {}",
        locale.pick(
            "Opções da camada de compatibilidade Vulkan",
            "Vulkan compatibility layer options",
            "Opciones de la capa de compatibilidad Vulkan",
        ),
        switches.join(", ")
    )
}

/// The display rate a restart for a game asks for, given the `running` one:
/// a faster rate for a game that draws more than 60 frames per second, or
/// 60 Hz for a game that holds 60 while Android runs at a rate that 60 does
/// not divide (at 90 Hz such a game is shown at 45). `None`: the running
/// rate serves the game.
fn restart_rate(wanted: Option<u16>, running: Option<u16>) -> Option<u16> {
    let wanted = wanted?;
    if wanted <= 60 {
        running
            .filter(|&running| running > 60 && running % 60 != 0)
            .map(|_| 60)
    } else {
        running
            .is_none_or(|running| running < wanted)
            .then_some(wanted)
    }
}

fn refresh_label(rate: u16, locale: Locale) -> String {
    if rate <= 60 {
        return locale
            .pick(
                "Tela do Android a 60 Hz: o jogo mantém 60 quadros por segundo",
                "Android's display at 60 Hz: the game holds 60 frames per second",
                "Pantalla de Android a 60 Hz: el juego mantiene 60 fotogramas por segundo",
            )
            .to_owned();
    }
    format!(
        "{rate} Hz {}",
        locale.pick(
            "com o jogo em primeiro plano",
            "while the game is in front",
            "con el juego en primer plano",
        )
    )
}

/// The display rate for a requested `rate` on a monitor that shows
/// `monitor` Hz (unknown: the requested rate): the highest of 90, 120 and
/// 144 Hz that both allow, or the monitor's own rate between them. Nothing at
/// 60 Hz or below.
pub(crate) fn effective_refresh(rate: u16, monitor: Option<u16>) -> Option<u16> {
    let limit = monitor.map_or(rate, |monitor| monitor.min(rate));
    let step = [144, 120, 90].into_iter().find(|&step| step <= limit);
    step.filter(|&step| step > 60)
}

impl Settings {
    /// Engine settings fixed at boot, for a monitor that shows `monitor` Hz.
    pub(crate) fn boot_needs(&self, monitor: Option<u16>) -> BootNeeds {
        BootNeeds {
            shared_vulkan_memory: self.shared_vulkan_memory,
            vulkan_layer: self.vulkan_layer.clone(),
            refresh_rate: self.refresh_rate.and_then(|rate| {
                if rate <= 60 {
                    Some(60)
                } else {
                    effective_refresh(rate, monitor)
                }
            }),
            device: self.device.clone(),
        }
    }

    /// One line per setting, for Settings and the details.
    pub(crate) fn describe(&self, locale: Locale) -> Vec<String> {
        let mut lines = Vec::new();
        match self.gles_driver {
            Some(GlesDriver::Angle) => lines.push(
                locale
                    .pick(
                        "OpenGL ES pelo ANGLE sobre Vulkan",
                        "OpenGL ES through ANGLE over Vulkan",
                        "OpenGL ES mediante ANGLE sobre Vulkan",
                    )
                    .to_owned(),
            ),
            Some(GlesDriver::Native) => lines.push(
                locale
                    .pick(
                        "Driver OpenGL ES próprio do Android",
                        "Android's own OpenGL ES driver",
                        "Controlador OpenGL ES propio de Android",
                    )
                    .to_owned(),
            ),
            None => {}
        }
        if !self.launch_extras.is_empty() {
            let extras: Vec<String> = self
                .launch_extras
                .iter()
                .map(|(name, value)| format!("{name}={value}"))
                .collect();
            lines.push(format!(
                "{}: {}",
                locale.pick(
                    "Abre o jogo com",
                    "Opens the game with",
                    "Abre el juego con",
                ),
                extras.join(" ")
            ));
        }
        if self.shared_vulkan_memory {
            lines.push(shared_memory_label(locale).to_owned());
        }
        if !self.vulkan_layer.is_empty() {
            lines.push(layer_label(&self.vulkan_layer, locale));
        }
        if let Some(rate) = self.refresh_rate {
            lines.push(refresh_label(rate, locale));
        }
        if let Some(identity) = &self.gpu_identity {
            lines.push(format!(
                "{}: {}",
                locale.pick(
                    "Placa de vídeo informada ao jogo",
                    "Graphics card reported to the game",
                    "Tarjeta gráfica que se comunica al juego",
                ),
                identity.name
            ));
        }
        if let Some(line) = self.device.as_deref().map(|id| device_line(id, locale)) {
            lines.push(line);
        }
        lines
    }
}

/// The start of the package names of the client's own Android apps (its
/// Home and the remote helper), which never get ANGLE by themselves.
const OWN_APPS: &str = "org.rustemudroid.";

/// What decides the ANGLE choices the client makes by itself, besides the
/// profiles: the instance's option and how Android started.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct AutoAngle {
    /// The instance's "OpenGL ES 3.2 through ANGLE" option, in effect in this
    /// session: every app the user installed gets ANGLE.
    pub every_app: bool,
    /// Android started with a device model. Games of the engine's fifth
    /// version then pick generic settings that turn Vulkan off and ask for
    /// OpenGL ES 3.2, which only ANGLE offers.
    pub device_model: bool,
}

impl AutoAngle {
    /// Whether an app whose APK carries `engine` gets ANGLE, when its profile
    /// leaves the driver open.
    pub(crate) fn wants(self, engine: Engine) -> bool {
        self.every_app
            || match engine {
                Engine::Fourth => true,
                Engine::Fifth => self.device_model,
                Engine::None => false,
            }
    }
}

/// The merged table: the user's entries, then the built-in ones, without
/// the games switched off.
#[derive(Clone, Debug, Default)]
pub(crate) struct Catalog {
    entries: Vec<Entry>,
    off: BTreeSet<String>,
    /// Why the user's file, or part of it, was not used.
    pub(crate) problems: Vec<String>,
    /// The user's file, when there is one.
    pub(crate) overrides: Option<PathBuf>,
    /// False when `RUSTEMUDROID_GAME_PROFILES=0`: no entry, and no game gets
    /// a driver for its engine.
    enabled: bool,
}

impl Catalog {
    /// The built-in table, the user's file in `state_dir` (if any) and the
    /// games switched off in Settings. `RUSTEMUDROID_GAME_PROFILES=0` gives an
    /// empty catalog.
    pub(crate) fn load(
        state_dir: Option<&Path>,
        off: impl IntoIterator<Item = String>,
        locale: Locale,
    ) -> Self {
        if switched_off(std::env::var(SWITCH_VARIABLE).ok().as_deref()) {
            return Self::default();
        }
        let mut problems = Vec::new();
        let mut entries = Vec::new();
        let overrides = state_dir.map(|dir| dir.join(OVERRIDES_FILE));
        if let Some(path) = overrides.as_deref().filter(|path| path.exists()) {
            match read_limited(path) {
                Ok(text) => {
                    let (user, issues) = parse(&text, Origin::User, locale);
                    entries.extend(user);
                    problems.extend(
                        issues
                            .into_iter()
                            .map(|issue| format!("{}: {issue}", path.display())),
                    );
                }
                Err(error) => problems.push(format!("{}: {error}", path.display())),
            }
        }
        entries.extend(built_in());
        Self {
            entries,
            off: off.into_iter().collect(),
            problems,
            overrides,
            enabled: true,
        }
    }

    #[cfg(test)]
    pub(crate) fn from_entries(entries: Vec<Entry>, off: &[&str]) -> Self {
        Self {
            entries,
            off: off.iter().map(|&package| package.to_owned()).collect(),
            enabled: true,
            ..Self::default()
        }
    }

    /// Profiles apply (not switched off by `RUSTEMUDROID_GAME_PROFILES`).
    pub(crate) fn enabled(&self) -> bool {
        self.enabled
    }

    /// Every entry, the user's first, including the games switched off.
    pub(crate) fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub(crate) fn is_off(&self, package: &str) -> bool {
        self.off.contains(package)
    }

    /// The entry that applies to `package` on `card`, switched off or not:
    /// the user's entries before the built-in ones, and within each an entry
    /// for this class of card before one for any card.
    pub(crate) fn entry_for(&self, package: &str, card: CardClass) -> Option<&Entry> {
        let candidates = || {
            self.entries
                .iter()
                .filter(move |entry| entry.package == package && entry.card.matches(card))
        };
        for origin in [Origin::User, Origin::BuiltIn] {
            let specific = candidates()
                .filter(|entry| entry.origin == origin)
                .find(|entry| entry.card != CardCondition::Any);
            let any = || {
                candidates()
                    .filter(|entry| entry.origin == origin)
                    .find(|entry| entry.card == CardCondition::Any)
            };
            if let Some(entry) = specific.or_else(any) {
                return Some(entry);
            }
        }
        None
    }

    /// The profile in effect for `package` on `card`: none for a game
    /// switched off.
    pub(crate) fn resolve(&self, package: &str, card: CardClass) -> Option<&Entry> {
        if self.is_off(package) {
            return None;
        }
        self.entry_for(package, card)
    }

    fn packages(&self) -> BTreeSet<&str> {
        self.entries
            .iter()
            .map(|entry| entry.package.as_str())
            .collect()
    }

    /// Whether the client may choose ANGLE for `package` by itself: its
    /// profile in effect does not choose the driver (an entry with `native`
    /// keeps Android's own), it is not one of the client's own apps, and
    /// either the instance asks for OpenGL ES 3.2 for every app or profiles
    /// are on for this game (not switched off, `RUSTEMUDROID_GAME_PROFILES`).
    pub(crate) fn may_choose_angle(&self, package: &str, card: CardClass, auto: AutoAngle) -> bool {
        valid_package(package)
            && !package.starts_with(OWN_APPS)
            && self
                .resolve(package, card)
                .is_none_or(|entry| entry.settings.gles_driver.is_none())
            && (auto.every_app || (self.enabled && !self.is_off(package)))
    }

    /// The packages whose OpenGL ES driver Android is to set to ANGLE, and
    /// those whose ANGLE choice is to be taken back (switched off, or a
    /// profile that asks for Android's own driver). `installed`: the apps the
    /// user installed, with the engine library each carries.
    pub(crate) fn guest_drivers(
        &self,
        card: CardClass,
        installed: &BTreeMap<String, Engine>,
        auto: AutoAngle,
    ) -> (Vec<String>, Vec<String>) {
        let mut angle: Vec<String> = installed
            .iter()
            .filter(|(package, engine)| {
                auto.wants(**engine) && self.may_choose_angle(package, card, auto)
            })
            .map(|(package, _)| package.clone())
            .collect();
        let mut back = Vec::new();
        for package in self.packages() {
            let wanted = self
                .resolve(package, card)
                .and_then(|entry| entry.settings.gles_driver);
            match wanted {
                Some(GlesDriver::Angle) if !angle.iter().any(|known| known == package) => {
                    angle.push(package.to_owned());
                }
                Some(GlesDriver::Angle) => {}
                Some(GlesDriver::Native) => back.push(package.to_owned()),
                None if self.is_off(package) => back.push(package.to_owned()),
                None => {}
            }
        }
        (angle, back)
    }

    /// Whether some game on `card` has a graphics card identity.
    pub(crate) fn has_identity(&self, card: CardClass) -> bool {
        self.packages().into_iter().any(|package| {
            self.resolve(package, card)
                .is_some_and(|entry| entry.settings.gpu_identity.is_some())
        })
    }
}

/// `0`, `off` or `false` in `RUSTEMUDROID_GAME_PROFILES`.
pub(crate) fn switched_off(value: Option<&str>) -> bool {
    value
        .map(str::trim)
        .is_some_and(|value| matches!(value.to_ascii_lowercase().as_str(), "0" | "off" | "false"))
}

/// `accept` in `RUSTEMUDROID_GAME_PROFILES`.
pub(crate) fn accepts_offers(value: Option<&str>) -> bool {
    value
        .map(str::trim)
        .is_some_and(|value| value.eq_ignore_ascii_case("accept"))
}

fn read_limited(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut text = String::new();
    fs::File::open(path)?
        .take(MAX_FILE + 1)
        .read_to_string(&mut text)?;
    if text.len() as u64 > MAX_FILE {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("> {MAX_FILE} bytes"),
        ));
    }
    Ok(text)
}

/// The keys an entry may have. `why` is read by people, not by the client.
pub(crate) const ENTRY_KEYS: [&str; 10] = [
    "package",
    "card",
    "why",
    "gles_driver",
    "launch_extras",
    "shared_vulkan_memory",
    "vulkan_layer",
    "refresh_rate",
    "gpu_identity",
    "device",
];

/// What `rustemudroid profiles check` prints for a file.
pub(crate) struct Report {
    pub text: String,
    pub problems: usize,
}

/// Reads a user's profile file as the client would and says what each entry
/// would do, which built-in entries it replaces, and what is wrong: entries
/// the client skips and keys it does not know (a misspelt key is ignored).
pub(crate) fn check_file(path: &Path, locale: Locale) -> Report {
    let source = match read_limited(path) {
        Ok(source) => source,
        Err(error) => {
            return Report {
                text: format!("{}\n  {error}\n", path.display()),
                problems: 1,
            };
        }
    };
    let report = check_file_text(&source, locale);
    Report {
        text: format!("{}\n{}", path.display(), report.text),
        ..report
    }
}

/// `rustemudroid profiles check` without a file: the data directory's
/// `game-profiles.json` and `devices.json`, those that exist (the profile
/// file is reported missing when neither does).
pub(crate) fn check_data_dir(state_dir: &Path, locale: Locale) -> Report {
    let profiles = state_dir.join(OVERRIDES_FILE);
    let models = state_dir.join(devices::USER_FILE);
    let mut report = Report {
        text: String::new(),
        problems: 0,
    };
    if profiles.exists() || !models.is_file() {
        report = check_file(&profiles, locale);
    }
    if models.is_file() {
        let more = devices::check_file(&models, locale);
        report.text.push_str(&more.text);
        report.problems += more.problems;
    }
    report
}

/// [`check_file`] for the text of a file.
pub(crate) fn check_file_text(source: &str, locale: Locale) -> Report {
    let mut text = String::new();
    let (entries, mut problems) = parse(source, Origin::User, locale);
    if let Ok(root) = serde_json::from_str::<Value>(source) {
        for key in root.as_object().into_iter().flat_map(|root| root.keys()) {
            if !matches!(key.as_str(), "version" | "profiles") {
                problems.push(unknown_key(key, None, locale));
            }
        }
        let list = root.get("profiles").and_then(Value::as_array);
        for (index, value) in list.into_iter().flatten().enumerate() {
            for key in value.as_object().into_iter().flat_map(|entry| entry.keys()) {
                if !ENTRY_KEYS.contains(&key.as_str()) {
                    problems.push(unknown_key(key, Some(index + 1), locale));
                }
            }
        }
    }
    let table = built_in();
    for entry in &entries {
        text.push_str(&format!(
            "  {} · {}\n",
            entry.package,
            entry.card.label(locale)
        ));
        for line in entry.settings.describe(locale) {
            text.push_str(&format!("    {line}\n"));
        }
        if table
            .iter()
            .any(|known| known.package == entry.package && known.card == entry.card)
        {
            text.push_str(&format!(
                "    {}\n",
                locale.pick(
                    "substitui a entrada embutida deste jogo",
                    "replaces the built-in entry of this game",
                    "sustituye la entrada integrada de este juego",
                )
            ));
        }
    }
    if entries.is_empty() {
        text.push_str(&format!(
            "  {}\n",
            locale.pick(
                "nenhuma entrada válida",
                "no valid entry",
                "ninguna entrada válida"
            )
        ));
    }
    for problem in &problems {
        text.push_str(&format!("  ! {problem}\n"));
    }
    Report {
        text,
        problems: problems.len(),
    }
}

fn unknown_key(key: &str, entry: Option<usize>, locale: Locale) -> String {
    let unknown = locale.pick(
        "chave desconhecida, ignorada",
        "unknown key, ignored",
        "clave desconocida, ignorada",
    );
    match entry {
        Some(index) => format!(
            "{} {index}: {key}: {unknown}",
            locale.pick("entrada", "entry", "entrada")
        ),
        None => format!("{key}: {unknown}"),
    }
}

/// The built-in table. Checked by the tests: every entry parses.
pub(crate) fn built_in() -> Vec<Entry> {
    parse(BUILT_IN, Origin::BuiltIn, Locale::EnUs).0
}

/// The entries of a table and, for the user's file, why some were skipped.
fn parse(text: &str, origin: Origin, locale: Locale) -> (Vec<Entry>, Vec<String>) {
    let mut problems = Vec::new();
    let root: Value = match serde_json::from_str(text) {
        Ok(root) => root,
        Err(error) => return (Vec::new(), vec![error.to_string()]),
    };
    if let Some(version) = root.get("version").and_then(Value::as_u64)
        && version > TABLE_VERSION
    {
        problems.push(
            locale
                .pick(
                    "versão mais nova que a deste cliente; só as chaves conhecidas foram lidas",
                    "newer version than this client's; only the keys it knows were read",
                    "versión más nueva que la de este cliente; solo se han leído las claves conocidas",
                )
                .to_owned(),
        );
    }
    let Some(list) = root.get("profiles").and_then(Value::as_array) else {
        problems.push(
            locale
                .pick(
                    "falta a lista \"profiles\"",
                    "the \"profiles\" list is missing",
                    "falta la lista \"profiles\"",
                )
                .to_owned(),
        );
        return (Vec::new(), problems);
    };
    let mut entries = Vec::new();
    for (index, value) in list.iter().enumerate() {
        match entry(value, origin) {
            Ok(entry) => entries.push(entry),
            Err(field) => problems.push(format!(
                "{} {}: {field}",
                locale.pick("entrada", "entry", "entrada"),
                index + 1
            )),
        }
    }
    (entries, problems)
}

/// One entry, or the name of the field that is wrong.
fn entry(value: &Value, origin: Origin) -> Result<Entry, &'static str> {
    let package = value
        .get("package")
        .and_then(Value::as_str)
        .filter(|package| valid_package(package))
        .ok_or("package")?;
    let card = match value.get("card") {
        None => CardCondition::Any,
        Some(card) => card.as_str().and_then(CardCondition::parse).ok_or("card")?,
    };
    let gles_driver = match value.get("gles_driver") {
        None => None,
        Some(driver) => Some(match driver.as_str() {
            Some("angle") => GlesDriver::Angle,
            Some("native") => GlesDriver::Native,
            _ => return Err("gles_driver"),
        }),
    };
    let mut launch_extras = Vec::new();
    if let Some(extras) = value.get("launch_extras") {
        let extras = extras.as_object().ok_or("launch_extras")?;
        for (name, value) in extras {
            let value = value
                .as_str()
                .filter(|value| valid_extra_value(value))
                .ok_or("launch_extras")?;
            if !valid_name(name) {
                return Err("launch_extras");
            }
            launch_extras.push((name.clone(), value.to_owned()));
        }
    }
    let shared_vulkan_memory = match value.get("shared_vulkan_memory") {
        None => false,
        Some(flag) => flag.as_bool().ok_or("shared_vulkan_memory")?,
    };
    let mut vulkan_layer = Vec::new();
    if let Some(switches) = value.get("vulkan_layer") {
        for switch in switches.as_array().ok_or("vulkan_layer")? {
            let switch = switch
                .as_str()
                .filter(|switch| valid_switch(switch))
                .ok_or("vulkan_layer")?;
            if !vulkan_layer.iter().any(|known| known == switch) {
                vulkan_layer.push(switch.to_owned());
            }
        }
    }
    let refresh_rate = match value.get("refresh_rate") {
        None => None,
        Some(rate) => Some(
            rate.as_u64()
                .and_then(|rate| u16::try_from(rate).ok())
                .filter(|rate| (60..=240).contains(rate))
                .ok_or("refresh_rate")?,
        ),
    };
    let gpu_identity = match value.get("gpu_identity") {
        None => None,
        Some(identity) => Some(gpu_identity(identity).ok_or("gpu_identity")?),
    };
    let device = match value.get("device") {
        None => None,
        Some(id) => Some(
            id.as_str()
                .filter(|id| devices::find(id).is_some())
                .ok_or("device")?
                .to_owned(),
        ),
    };
    Ok(Entry {
        package: package.to_owned(),
        card,
        settings: Settings {
            gles_driver,
            launch_extras,
            shared_vulkan_memory,
            vulkan_layer,
            refresh_rate,
            gpu_identity,
            device,
        },
        origin,
    })
}

fn gpu_identity(value: &Value) -> Option<GpuIdentity> {
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| valid_device_name(name))?;
    let id = |key| match value.get(key) {
        None => Some(None),
        Some(id) => id_number(id).map(Some),
    };
    Some(GpuIdentity {
        name: name.to_owned(),
        vendor_id: id("vendor_id")?,
        device_id: id("device_id")?,
    })
}

/// A number, or a hexadecimal string such as `"0x5143"`.
fn id_number(value: &Value) -> Option<u32> {
    match value {
        Value::Number(number) => number.as_u64().and_then(|id| u32::try_from(id).ok()),
        Value::String(text) => {
            let digits = text
                .strip_prefix("0x")
                .or_else(|| text.strip_prefix("0X"))?;
            u32::from_str_radix(digits, 16).ok()
        }
        _ => None,
    }
}

/// An Android package name: dot-separated parts of letters, digits and
/// underscores, each starting with a letter.
pub(crate) fn valid_package(name: &str) -> bool {
    name.len() <= 255
        && name.contains('.')
        && name.split('.').all(|part| {
            part.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.'))
}

/// Printable ASCII without quotes or backslashes: the value is passed
/// through Android's shell.
fn valid_extra_value(value: &str) -> bool {
    value.len() <= 256
        && value.chars().all(|c| {
            c.is_ascii_graphic() && !matches!(c, '\'' | '"' | '\\' | '`' | '$') || c == ' '
        })
}

fn valid_switch(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_'))
}

/// Fits Vulkan's 256-byte device name with its terminating zero.
fn valid_device_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.len() < 256
        && name.chars().all(|c| c.is_ascii_graphic() || c == ' ')
}

/// The shell text that opens `package`'s launcher activity `component` with
/// the profile's extras.
pub(crate) fn launch_command(component: &str, extras: &[(String, String)]) -> String {
    let mut command = format!("am start -n {component}");
    for (name, value) in extras {
        command.push_str(&format!(" --es {name} '{value}'"));
    }
    command
}

#[cfg(test)]
mod schema_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(package: &str, card: CardCondition, origin: Origin, settings: Settings) -> Entry {
        Entry {
            package: package.into(),
            card,
            settings,
            origin,
        }
    }

    #[test]
    fn the_built_in_table_parses_completely_and_names_packages_only() {
        let (entries, problems) = parse(BUILT_IN, Origin::BuiltIn, Locale::EnUs);
        assert!(problems.is_empty(), "{problems:?}");
        let root: Value = serde_json::from_str(BUILT_IN).unwrap();
        assert_eq!(root["version"].as_u64(), Some(TABLE_VERSION));
        assert_eq!(entries.len(), root["profiles"].as_array().unwrap().len());
        // One entry per package and card class.
        let keys: BTreeSet<_> = entries
            .iter()
            .map(|entry| (entry.package.clone(), format!("{:?}", entry.card)))
            .collect();
        assert_eq!(keys.len(), entries.len());
        // Off by default: no built-in entry changes what a game is told about the card.
        assert!(
            entries
                .iter()
                .all(|entry| entry.settings.gpu_identity.is_none())
        );
        for entry in &entries {
            assert!(valid_package(&entry.package));
            assert_ne!(entry.settings, Settings::default(), "{}", entry.package);
        }
    }

    #[test]
    fn the_measured_integrated_card_cases_apply_only_there() {
        let catalog = Catalog::from_entries(built_in(), &[]);
        let memory = "com.ALIyerEdon.FPSWW2URP";
        let crash = "com.UnityTechnologies.Mobile3DTemplate";
        let integrated = catalog.resolve(memory, CardClass::Integrated).unwrap();
        assert!(integrated.settings.shared_vulkan_memory);
        assert_eq!(catalog.resolve(memory, CardClass::Dedicated), None);
        assert_eq!(catalog.resolve(memory, CardClass::Unknown), None);
        let gles = catalog.resolve(crash, CardClass::Integrated).unwrap();
        assert_eq!(gles.settings.gles_driver, Some(GlesDriver::Angle));
        assert_eq!(
            gles.settings.launch_extras,
            [("unity".to_owned(), "-force-gles30".to_owned())]
        );
        assert_eq!(catalog.resolve(crash, CardClass::Dedicated), None);
        // Games choosing ANGLE on every card get it on every card.
        for card in [
            CardClass::Unknown,
            CardClass::Integrated,
            CardClass::Dedicated,
        ] {
            let (angle, back) = catalog.guest_drivers(card, &BTreeMap::new(), AutoAngle::default());
            assert!(angle.contains(&"jp.konami.pesam".to_owned()));
            assert!(!back.iter().any(|package| angle.contains(package)));
            assert_eq!(
                angle.contains(&crash.to_owned()),
                card == CardClass::Integrated
            );
        }
    }

    #[test]
    fn user_entries_and_specific_cards_come_first() {
        let shared = Settings {
            shared_vulkan_memory: true,
            ..Settings::default()
        };
        let refresh = Settings {
            refresh_rate: Some(120),
            ..Settings::default()
        };
        let catalog = Catalog::from_entries(
            vec![
                entry("a.game", CardCondition::Any, Origin::User, refresh.clone()),
                entry(
                    "a.game",
                    CardCondition::Integrated,
                    Origin::BuiltIn,
                    shared.clone(),
                ),
                entry(
                    "b.game",
                    CardCondition::Any,
                    Origin::BuiltIn,
                    refresh.clone(),
                ),
                entry(
                    "b.game",
                    CardCondition::Dedicated,
                    Origin::BuiltIn,
                    shared.clone(),
                ),
            ],
            &[],
        );
        // The user's entry replaces the built-in one, whatever the card.
        assert_eq!(
            catalog
                .resolve("a.game", CardClass::Integrated)
                .unwrap()
                .settings,
            refresh
        );
        // Among the built-in ones, the card's own before "any".
        assert_eq!(
            catalog
                .resolve("b.game", CardClass::Dedicated)
                .unwrap()
                .settings,
            shared
        );
        assert_eq!(
            catalog
                .resolve("b.game", CardClass::Integrated)
                .unwrap()
                .settings,
            refresh
        );
        assert_eq!(catalog.resolve("c.game", CardClass::Integrated), None);
    }

    #[test]
    fn a_game_switched_off_gets_nothing_and_its_angle_choice_is_taken_back() {
        let catalog = Catalog::from_entries(built_in(), &["jp.konami.pesam"]);
        assert_eq!(
            catalog.resolve("jp.konami.pesam", CardClass::Dedicated),
            None
        );
        assert!(
            catalog
                .entry_for("jp.konami.pesam", CardClass::Dedicated)
                .is_some()
        );
        let (angle, back) =
            catalog.guest_drivers(CardClass::Dedicated, &BTreeMap::new(), AutoAngle::default());
        assert!(!angle.contains(&"jp.konami.pesam".to_owned()));
        assert!(back.contains(&"jp.konami.pesam".to_owned()));
    }

    #[test]
    fn the_override_file_adds_replaces_and_reports_bad_entries() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join(OVERRIDES_FILE),
            r#"{"version": 1, "profiles": [
                {"package": "com.ALIyerEdon.FPSWW2URP", "card": "integrated", "refresh_rate": 90},
                {"package": "org.example.kart", "gpu_identity": {"name": "Mobile GPU 740", "vendor_id": "0x5143", "device_id": 1}},
                {"package": "not a package", "refresh_rate": 90},
                {"package": "org.example.bad", "refresh_rate": 30},
                {"package": "org.example.extras", "launch_extras": {"x": "a'b"}}
            ]}"#,
        )
        .unwrap();
        let catalog = Catalog::load(Some(dir.path()), [], Locale::EnUs);
        assert_eq!(catalog.problems.len(), 3, "{:?}", catalog.problems);
        assert!(catalog.problems[0].contains("entry 3: package"));
        assert!(catalog.problems[1].contains("entry 4: refresh_rate"));
        assert!(catalog.problems[2].contains("entry 5: launch_extras"));
        let replaced = catalog
            .resolve("com.ALIyerEdon.FPSWW2URP", CardClass::Integrated)
            .unwrap();
        assert_eq!(replaced.origin, Origin::User);
        assert_eq!(replaced.settings.refresh_rate, Some(90));
        assert!(!replaced.settings.shared_vulkan_memory);
        let identity = catalog
            .resolve("org.example.kart", CardClass::Dedicated)
            .unwrap()
            .settings
            .gpu_identity
            .clone()
            .unwrap();
        assert_eq!(
            identity,
            GpuIdentity {
                name: "Mobile GPU 740".into(),
                vendor_id: Some(0x5143),
                device_id: Some(1),
            }
        );
        assert!(catalog.has_identity(CardClass::Dedicated));
        assert!(!Catalog::from_entries(built_in(), &[]).has_identity(CardClass::Dedicated));
        // Built-in entries are still there.
        assert!(
            catalog
                .resolve("com.tencent.ig", CardClass::Dedicated)
                .is_some()
        );
    }

    #[test]
    fn a_broken_or_newer_override_file_keeps_the_built_in_table() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(OVERRIDES_FILE);
        fs::write(&path, "{ not json").unwrap();
        let catalog = Catalog::load(Some(dir.path()), [], Locale::PtBr);
        assert_eq!(catalog.problems.len(), 1);
        assert_eq!(catalog.entries().len(), built_in().len());
        fs::write(
            &path,
            r#"{"version": 9, "profiles": [{"package": "org.example.next", "refresh_rate": 120, "later": true}]}"#,
        )
        .unwrap();
        let catalog = Catalog::load(Some(dir.path()), [], Locale::EnUs);
        assert_eq!(catalog.problems.len(), 1);
        assert!(catalog.problems[0].contains("newer version"));
        assert!(
            catalog
                .resolve("org.example.next", CardClass::Unknown)
                .is_some()
        );
        // No file: no problem.
        let empty = tempfile::tempdir().unwrap();
        assert!(
            Catalog::load(Some(empty.path()), [], Locale::EnUs)
                .problems
                .is_empty()
        );
    }

    #[test]
    fn the_card_class_comes_from_the_engines_selection() {
        let log = "\
INFO | emuglConfig_get_vulkan_hardware_gpu_support_info: Found physical GPU 'Dedicated Card 1', type: VK_PHYSICAL_DEVICE_TYPE_DISCRETE_GPU, apiVersion: 1.4.341, driverVersion: 610.88
INFO | emuglConfig_get_vulkan_hardware_gpu_support_info: Found physical GPU 'Integrated Card 2', type: VK_PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU, apiVersion: 1.4.359, driverVersion: 2.0.416
INFO | Selecting Vulkan device: Integrated Card 2, Version: 1.4.359
";
        assert_eq!(
            CardClass::from_engine_log(log),
            (CardClass::Integrated, Some("Integrated Card 2".into()))
        );
        let dedicated = log.replace(
            "Selecting Vulkan device: Integrated Card 2",
            "Selecting Vulkan device: Dedicated Card 1",
        );
        assert_eq!(
            CardClass::from_engine_log(&dedicated).0,
            CardClass::Dedicated
        );
        assert_eq!(
            CardClass::from_engine_log("no selection").0,
            CardClass::Unknown
        );
        let software = "Found physical GPU 'Software Device', type: VK_PHYSICAL_DEVICE_TYPE_CPU, x\nSelecting Vulkan device: Software Device, Version: 1.3\n";
        assert_eq!(CardClass::from_engine_log(software).0, CardClass::Software);
        // Two devices with the same name and different types: not decided.
        let twice = format!(
            "{log}Found physical GPU 'Integrated Card 2', type: VK_PHYSICAL_DEVICE_TYPE_DISCRETE_GPU, x\n"
        );
        assert_eq!(CardClass::from_engine_log(&twice).0, CardClass::Unknown);
    }

    #[test]
    fn refresh_follows_the_monitor_and_boot_needs_compare_with_the_session() {
        assert_eq!(effective_refresh(120, Some(144)), Some(120));
        assert_eq!(effective_refresh(120, Some(100)), Some(90));
        assert_eq!(effective_refresh(144, Some(120)), Some(120));
        assert_eq!(effective_refresh(120, Some(60)), None);
        assert_eq!(effective_refresh(90, None), Some(90));
        assert_eq!(effective_refresh(100, None), Some(90));
        let needs = Settings {
            shared_vulkan_memory: true,
            vulkan_layer: vec!["a".into(), "b".into()],
            refresh_rate: Some(120),
            ..Settings::default()
        }
        .boot_needs(Some(100));
        assert_eq!(needs.refresh_rate, Some(90));
        let session = BootNeeds {
            shared_vulkan_memory: true,
            vulkan_layer: vec!["a".into()],
            refresh_rate: Some(60),
            device: None,
        };
        let missing = needs.missing_from(&session);
        assert_eq!(
            missing,
            BootNeeds {
                shared_vulkan_memory: false,
                vulkan_layer: vec!["b".into()],
                refresh_rate: Some(90),
                device: None,
            }
        );
        assert!(needs.missing_from(&needs.merged_with(&session)).is_empty());
        // A game that needs only memory keeps the saved display rate.
        let memory_only = BootNeeds {
            shared_vulkan_memory: true,
            ..BootNeeds::default()
        };
        assert_eq!(memory_only.merged_with(&session).refresh_rate, None);
        assert_eq!(needs.merged_with(&session).refresh_rate, Some(90));
        // A faster session already covers a slower game.
        let fast = BootNeeds {
            refresh_rate: Some(120),
            ..BootNeeds::default()
        };
        assert!(
            BootNeeds {
                refresh_rate: Some(90),
                ..BootNeeds::default()
            }
            .missing_from(&fast)
            .is_empty()
        );
        assert_eq!(missing.describe(Locale::EnUs).len(), 2);
    }

    #[test]
    fn a_device_model_is_read_from_an_entry_and_asks_for_a_restart_once() {
        let (entries, problems) = parse(
            r#"{"profiles": [
                {"package": "a.game", "device": "phone-a"},
                {"package": "b.game", "device": "no-such-phone"},
                {"package": "c.game", "device": 3}
            ]}"#,
            Origin::User,
            Locale::EnUs,
        );
        assert_eq!(problems, ["entry 2: device", "entry 3: device"]);
        let settings = &entries[0].settings;
        assert_eq!(settings.device.as_deref(), Some("phone-a"));
        let line = settings.describe(Locale::EnUs).join(" ");
        assert!(line.contains("Device model: High-end phone A"), "{line}");
        let needs = settings.boot_needs(None);
        assert_eq!(needs.device.as_deref(), Some("phone-a"));
        // Stock Android or another model: a restart with this one.
        let stock = BootNeeds::default();
        assert_eq!(
            needs.missing_from(&stock).device.as_deref(),
            Some("phone-a")
        );
        let other = BootNeeds {
            device: Some("phone-c".into()),
            ..BootNeeds::default()
        };
        assert_eq!(needs.merged_with(&other).device.as_deref(), Some("phone-a"));
        // Running with it already: nothing to offer.
        assert!(needs.missing_from(&needs.merged_with(&stock)).is_empty());
        // A game without a model keeps the running one.
        assert_eq!(
            BootNeeds {
                shared_vulkan_memory: true,
                ..BootNeeds::default()
            }
            .merged_with(&other)
            .device
            .as_deref(),
            Some("phone-c")
        );
        assert_eq!(needs.describe(Locale::PtBr).len(), 1);
    }

    #[test]
    fn games_refusing_androids_own_driver_and_with_black_ground_draw_through_angle() {
        let catalog = Catalog::from_entries(built_in(), &[]);
        for package in [
            "jp.konami.pesam",
            "com.proximabeta.mf.uamo",
            "com.miraclegames.farlight84",
            "com.netease.newspike",
            "com.HoYoverse.hkrpgoversea",
        ] {
            for card in [
                CardClass::Unknown,
                CardClass::Integrated,
                CardClass::Dedicated,
            ] {
                let entry = catalog.resolve(package, card).unwrap();
                assert_eq!(entry.settings.gles_driver, Some(GlesDriver::Angle));
                // The shooter with the training map also draws above 60.
                let rate = (package == "com.netease.newspike").then_some(120);
                assert_eq!(entry.settings.refresh_rate, rate, "{package}");
                let (angle, _) =
                    catalog.guest_drivers(card, &BTreeMap::new(), AutoAngle::default());
                assert!(angle.contains(&package.to_owned()));
            }
        }
    }

    #[test]
    fn the_engines_games_get_angle_unless_a_profile_or_the_user_decides() {
        let native = Settings {
            gles_driver: Some(GlesDriver::Native),
            ..Settings::default()
        };
        let memory = Settings {
            shared_vulkan_memory: true,
            ..Settings::default()
        };
        let mut entries = vec![
            entry("org.example.mine", CardCondition::Any, Origin::User, native),
            entry(
                "org.example.big",
                CardCondition::Any,
                Origin::BuiltIn,
                memory,
            ),
        ];
        entries.extend(built_in());
        let found: BTreeMap<String, Engine> = [
            ("org.example.engine", Engine::Fourth),
            ("org.example.mine", Engine::Fourth),
            ("org.example.big", Engine::Fourth),
            ("org.example.off", Engine::Fourth),
            ("com.tencent.ig", Engine::Fourth),
            ("jp.konami.pesam", Engine::Fourth),
            ("org.example.fifth", Engine::Fifth),
            ("com.megajam.monkeykingthreetowns", Engine::Fifth),
            ("org.example.app", Engine::None),
            ("org.rustemudroid.home", Engine::None),
        ]
        .into_iter()
        .map(|(package, engine)| (package.to_owned(), engine))
        .collect();
        let catalog = Catalog::from_entries(entries.clone(), &["org.example.off"]);
        let card = CardClass::Dedicated;
        let has = |list: &[String], package: &str| list.iter().any(|known| known == package);
        let stock = AutoAngle::default();
        let (angle, back) = catalog.guest_drivers(card, &found, stock);
        // No profile, or a profile that does not choose the driver: ANGLE.
        assert!(has(&angle, "org.example.engine"));
        assert!(has(&angle, "org.example.big"));
        // The user's own choice wins; a game switched off gets nothing.
        assert!(!has(&angle, "org.example.mine"));
        assert!(has(&back, "org.example.mine"));
        assert!(!has(&angle, "org.example.off"));
        assert!(!catalog.may_choose_angle("org.example.off", card, stock));
        // Once each.
        assert_eq!(angle.iter().filter(|p| *p == "jp.konami.pesam").count(), 1);
        // A built-in entry choosing Android's own driver wins over the rule.
        assert!(!has(&angle, "com.tencent.ig"));
        assert!(has(&back, "com.tencent.ig"));
        assert!(!catalog.may_choose_angle("com.tencent.ig", card, stock));
        // The fifth version and other apps: nothing without a device model.
        assert!(!has(&angle, "org.example.fifth"));
        assert!(!has(&angle, "org.example.app"));
        // With a device model the fifth version gets ANGLE, except the game
        // whose entry keeps Android's own driver.
        let model = AutoAngle {
            device_model: true,
            ..stock
        };
        let (angle, back) = catalog.guest_drivers(card, &found, model);
        assert!(has(&angle, "org.example.fifth") && has(&angle, "org.example.engine"));
        assert!(!has(&angle, "com.megajam.monkeykingthreetowns"));
        assert!(has(&back, "com.megajam.monkeykingthreetowns"));
        assert!(!has(&angle, "org.example.app") && !has(&angle, "org.example.off"));
        // OpenGL ES 3.2 for every app: every app the user installed, the
        // switched-off game too, but never an entry with `native` nor the
        // client's own apps.
        let every = AutoAngle {
            every_app: true,
            ..stock
        };
        let (angle, back) = catalog.guest_drivers(card, &found, every);
        for package in [
            "org.example.engine",
            "org.example.big",
            "org.example.off",
            "org.example.fifth",
            "org.example.app",
            "jp.konami.pesam",
        ] {
            assert!(has(&angle, package), "{package}");
        }
        for package in [
            "org.example.mine",
            "com.tencent.ig",
            "com.megajam.monkeykingthreetowns",
        ] {
            assert!(!has(&angle, package) && has(&back, package), "{package}");
        }
        assert!(!has(&angle, "org.rustemudroid.home"));
        assert_eq!(angle.iter().filter(|p| *p == "jp.konami.pesam").count(), 1);
        // RUSTEMUDROID_GAME_PROFILES=0: an empty catalog, no rule...
        let off = Catalog::default();
        assert!(!off.enabled());
        assert!(!off.may_choose_angle("org.example.engine", card, model));
        assert_eq!(off.guest_drivers(card, &found, model), (vec![], vec![]));
        // ...but the instance's option still applies.
        assert!(off.may_choose_angle("org.example.app", card, every));
        assert_eq!(off.guest_drivers(card, &found, every).0.len(), 9);
        assert!(catalog.enabled());
    }

    #[test]
    fn games_that_hold_60_ask_for_60_hz_and_only_faster_games_for_more() {
        let catalog = Catalog::from_entries(built_in(), &[]);
        for package in ["com.mobile.legends", "com.dts.freefireth"] {
            let settings = &catalog
                .resolve(package, CardClass::Dedicated)
                .unwrap()
                .settings;
            assert_eq!(settings.refresh_rate, Some(60));
            assert_eq!(settings.gles_driver, None);
            let needs = settings.boot_needs(Some(144));
            assert_eq!(needs.refresh_rate, Some(60));
            // At 90 Hz the game is shown at 45: a restart at 60 is offered.
            let at = |rate| BootNeeds {
                refresh_rate: Some(rate),
                ..BootNeeds::default()
            };
            assert_eq!(needs.missing_from(&at(90)).refresh_rate, Some(60));
            assert_eq!(needs.merged_with(&at(90)).refresh_rate, Some(60));
            assert_eq!(needs.missing_from(&at(144)).refresh_rate, Some(60));
            // 60 and 120 Hz show every frame of a game at 60: no restart.
            assert!(needs.missing_from(&at(60)).is_empty());
            assert!(needs.missing_from(&at(120)).is_empty());
            assert!(needs.missing_from(&BootNeeds::default()).is_empty());
        }
        // The built-in entries above 60 Hz are the games measured above 60
        // frames per second: 73 FPS at 120 Hz with a device model, 117 FPS.
        let faster: Vec<&str> = catalog
            .entries()
            .iter()
            .filter(|entry| entry.settings.refresh_rate.is_some_and(|rate| rate > 60))
            .map(|entry| entry.package.as_str())
            .collect();
        assert_eq!(faster, ["com.tencent.ig", "com.netease.newspike"]);
        let shooter = &catalog
            .resolve("com.tencent.ig", CardClass::Dedicated)
            .unwrap()
            .settings;
        assert_eq!(shooter.gles_driver, Some(GlesDriver::Native));
        assert_eq!(shooter.device.as_deref(), Some("phone-a"));
        let needs = shooter.boot_needs(Some(144));
        assert_eq!(needs.refresh_rate, Some(120));
        assert_eq!(needs.device.as_deref(), Some("phone-a"));
        // A faster game still gets the faster rate, never 60.
        assert_eq!(restart_rate(Some(120), Some(90)), Some(120));
        assert_eq!(restart_rate(Some(90), Some(120)), None);
        assert_eq!(restart_rate(None, Some(90)), None);
        assert_eq!(
            Settings {
                refresh_rate: Some(60),
                ..Settings::default()
            }
            .describe(Locale::EnUs),
            ["Android's display at 60 Hz: the game holds 60 frames per second"]
        );
    }

    #[test]
    fn the_switch_variable_and_the_launch_command() {
        assert!(switched_off(Some("0")));
        assert!(switched_off(Some(" OFF ")));
        assert!(!switched_off(Some("accept")));
        assert!(!switched_off(None));
        assert!(accepts_offers(Some("accept")));
        assert!(!accepts_offers(Some("1")));
        assert_eq!(
            launch_command(
                "org.example/.Main",
                &[("unity".into(), "-force-gles30".into())]
            ),
            "am start -n org.example/.Main --es unity '-force-gles30'"
        );
    }

    #[test]
    fn descriptions_exist_in_the_three_languages() {
        let settings = Settings {
            gles_driver: Some(GlesDriver::Angle),
            launch_extras: vec![("unity".into(), "-force-gles30".into())],
            shared_vulkan_memory: true,
            vulkan_layer: vec!["x".into()],
            refresh_rate: Some(120),
            gpu_identity: Some(GpuIdentity {
                name: "Mobile GPU".into(),
                vendor_id: None,
                device_id: None,
            }),
            device: Some("phone-a".into()),
        };
        let lines: Vec<_> = [Locale::PtBr, Locale::EnUs, Locale::EsEs]
            .into_iter()
            .map(|locale| settings.describe(locale))
            .collect();
        assert!(lines.iter().all(|lines| lines.len() == 7));
        assert_ne!(lines[0], lines[1]);
        assert_ne!(lines[1], lines[2]);
    }
}
