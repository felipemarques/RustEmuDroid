//! An instance's processor cores, memory and screen, kept where the engine
//! reads them: the virtual device's `config.ini`. Only the keys named here
//! are written; every other line of the file stays as it was.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use crate::{Result, locale::Locale};

const CORES: &str = "hw.cpu.ncore";
const RAM: &str = "hw.ramSize";
const WIDTH: &str = "hw.lcd.width";
const HEIGHT: &str = "hw.lcd.height";
const DENSITY: &str = "hw.lcd.density";
const ORIENTATION: &str = "hw.initialOrientation";
const SKIN_NAME: &str = "skin.name";
const SKIN_PATH: &str = "skin.path";
const SKIN_DYNAMIC: &str = "skin.dynamic";

/// The keys this module writes. Nothing else in `config.ini` is touched.
#[cfg(test)]
pub(crate) const OWNED_KEYS: [&str; 9] = [
    CORES,
    RAM,
    WIDTH,
    HEIGHT,
    DENSITY,
    ORIENTATION,
    SKIN_NAME,
    SKIN_PATH,
    SKIN_DYNAMIC,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Hardware {
    pub cores: u32,
    /// Megabytes, as `hw.ramSize`.
    pub ram_mb: u32,
    pub screen: Screen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Screen {
    pub width: u32,
    pub height: u32,
    pub density: u32,
}

impl Screen {
    pub(crate) const fn new(width: u32, height: u32, density: u32) -> Self {
        Self {
            width,
            height,
            density,
        }
    }

    /// "1600 × 900 (DPI 320)".
    pub(crate) fn label(self) -> String {
        format!("{} × {} (DPI {})", self.width, self.height, self.density)
    }

    pub(crate) fn short(self) -> String {
        format!("{} × {} · {}", self.width, self.height, self.density)
    }
}

/// The shapes of screen offered, each with its sizes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shape {
    Tablet,
    Phone,
    Ultrawide,
    Custom,
}

impl Shape {
    pub(crate) const ALL: [Self; 4] = [Self::Tablet, Self::Phone, Self::Ultrawide, Self::Custom];

    pub(crate) fn label(self, l: Locale) -> &'static str {
        match self {
            Self::Tablet => "Tablet",
            Self::Phone => l.pick("Celular", "Phone", "Móvil"),
            Self::Ultrawide => "Ultrawide",
            Self::Custom => l.pick("Personalizada", "Custom", "Personalizada"),
        }
    }

    pub(crate) fn presets(self) -> &'static [Screen] {
        const TABLET: [Screen; 4] = [
            Screen::new(1920, 1080, 320),
            Screen::new(1600, 900, 320),
            Screen::new(1280, 720, 240),
            Screen::new(960, 540, 160),
        ];
        const PHONE: [Screen; 4] = [
            Screen::new(1080, 1920, 420),
            Screen::new(900, 1600, 320),
            Screen::new(720, 1280, 240),
            Screen::new(540, 960, 160),
        ];
        const WIDE: [Screen; 4] = [
            Screen::new(2560, 1080, 320),
            Screen::new(2400, 1080, 320),
            Screen::new(1920, 810, 280),
            Screen::new(1600, 675, 240),
        ];
        match self {
            Self::Tablet => &TABLET,
            Self::Phone => &PHONE,
            Self::Ultrawide => &WIDE,
            Self::Custom => &[],
        }
    }

    /// The shape whose list holds `screen`, else Custom.
    pub(crate) fn of(screen: Screen) -> Self {
        Self::ALL
            .into_iter()
            .find(|shape| shape.presets().contains(&screen))
            .unwrap_or(Self::Custom)
    }
}

pub(crate) const CORE_CHOICES: [u32; 4] = [2, 4, 6, 8];
/// Megabytes.
pub(crate) const RAM_CHOICES: [u32; 5] = [3072, 4096, 6144, 8192, 12288];
pub(crate) const WIDTH_RANGE: std::ops::RangeInclusive<u32> = 320..=7680;
pub(crate) const DENSITY_RANGE: std::ops::RangeInclusive<u32> = 120..=640;
pub(crate) const CORE_RANGE: std::ops::RangeInclusive<u32> = 1..=16;
pub(crate) const RAM_RANGE: std::ops::RangeInclusive<u32> = 1024..=65536;

impl Hardware {
    /// What a new Android 17 or Android 11 profile gets (`Profile::init`).
    pub(crate) const DEFAULT: Self = Self {
        cores: 4,
        ram_mb: 8192,
        screen: Screen::new(1600, 900, 320),
    };

    pub(crate) fn check(&self, l: Locale) -> Result<()> {
        let fits = CORE_RANGE.contains(&self.cores)
            && RAM_RANGE.contains(&self.ram_mb)
            && WIDTH_RANGE.contains(&self.screen.width)
            && WIDTH_RANGE.contains(&self.screen.height)
            && DENSITY_RANGE.contains(&self.screen.density);
        if fits {
            Ok(())
        } else {
            Err(format!(
                "{} {}–{}; {} {}–{} MB; {} {}–{}; DPI {}–{}.",
                l.pick("Use núcleos", "Use cores", "Usa núcleos"),
                CORE_RANGE.start(),
                CORE_RANGE.end(),
                l.pick("memória", "memory", "memoria"),
                RAM_RANGE.start(),
                RAM_RANGE.end(),
                l.pick("largura e altura", "width and height", "ancho y alto"),
                WIDTH_RANGE.start(),
                WIDTH_RANGE.end(),
                DENSITY_RANGE.start(),
                DENSITY_RANGE.end(),
            )
            .into())
        }
    }

    /// "4 · 8 GB".
    pub(crate) fn cores_and_memory(cores: Option<u32>, ram_mb: Option<u32>) -> String {
        let cores = cores.map_or_else(|| "—".to_owned(), |c| c.to_string());
        let ram = ram_mb.map_or_else(|| "—".to_owned(), memory);
        format!("{cores} · {ram}")
    }
}

/// "8 GB", "3,5 GB".
pub(crate) fn memory(ram_mb: u32) -> String {
    if ram_mb % 1024 == 0 {
        format!("{} GB", ram_mb / 1024)
    } else {
        format!("{:.1} GB", ram_mb as f64 / 1024.)
    }
}

/// The `config.ini` files of an instance: its virtual device and, when the
/// profile runs on a standalone engine, the one made for that engine.
fn files(root: &Path) -> Vec<PathBuf> {
    [root.join("avd"), root.join("gaming/avd")]
        .into_iter()
        .map(|home| home.join("RustEmuDroid.avd/config.ini"))
        .filter(|path| path.is_file())
        .collect()
}

pub(crate) fn property<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    text.lines().rev().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == name).then_some(value.trim())
    })
}

/// What `config.ini` says now. Each value is `None` when absent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Facts {
    pub cores: Option<u32>,
    pub ram_mb: Option<u32>,
    /// The memory the engine gave Android at its last start, when the
    /// settings have not changed since: it may raise a value an image needs
    /// more than (its log says so).
    pub ram_used_mb: Option<u32>,
    pub screen: Option<Screen>,
    pub play_store: bool,
    /// The Android API level of the image (`target=android-37.0`).
    pub api: Option<u16>,
}

pub(crate) fn facts(root: &Path) -> Facts {
    let config =
        fs::read_to_string(root.join("avd/RustEmuDroid.avd/config.ini")).unwrap_or_default();
    let entry = fs::read_to_string(root.join("avd/RustEmuDroid.ini")).unwrap_or_default();
    let number = |key| property(&config, key).and_then(|value| value.parse::<u32>().ok());
    // Older files may say "8192M".
    let ram = property(&config, RAM).and_then(|value| {
        value
            .trim_end_matches(['M', 'm', 'B', 'b'])
            .parse::<u32>()
            .ok()
    });
    let screen = match (number(WIDTH), number(HEIGHT), number(DENSITY)) {
        (Some(width), Some(height), Some(density)) => Some(Screen::new(width, height, density)),
        _ => None,
    };
    let api = property(&entry, "target")
        .and_then(|target| target.strip_prefix("android-"))
        .and_then(|level| level.split('.').next())
        .and_then(|level| level.parse().ok())
        .or_else(|| {
            property(&config, "image.sysdir.1")?
                .split(['/', '\\'])
                .find_map(|part| part.strip_prefix("android-"))?
                .split('.')
                .next()?
                .parse()
                .ok()
        });
    Facts {
        cores: number(CORES),
        ram_mb: ram,
        ram_used_mb: used_ram(root),
        screen,
        play_store: property(&config, "PlayStore.enabled")
            .is_some_and(|value| value.eq_ignore_ascii_case("true") || value == "yes")
            || property(&config, "tag.id").is_some_and(|tag| tag.contains("playstore")),
        api,
    }
}

/// `hw.ramSize` of the engine's own record of the last start
/// (`hardware-qemu.ini`), if it is newer than `config.ini`.
pub(crate) fn used_ram(root: &Path) -> Option<u32> {
    let avd = root.join("avd/RustEmuDroid.avd");
    let modified = |name: &str| fs::metadata(avd.join(name)).and_then(|m| m.modified()).ok();
    if modified("hardware-qemu.ini")? < modified("config.ini")? {
        return None;
    }
    let text = fs::read_to_string(avd.join("hardware-qemu.ini")).ok()?;
    property(&text, RAM)?.parse().ok()
}

impl Facts {
    /// The memory Android has: what the engine used last time, else the
    /// setting.
    pub(crate) fn memory_mb(&self) -> Option<u32> {
        self.ram_used_mb.or(self.ram_mb)
    }
}

/// "Android 17" for API 37.
pub(crate) fn android_label(api: Option<u16>) -> String {
    let version = match api {
        Some(37) => "17",
        Some(36) => "16",
        Some(35) => "15",
        Some(34) => "14",
        Some(33) => "13",
        Some(31 | 32) => "12",
        Some(30) => "11",
        Some(29) => "10",
        Some(28) => "9",
        Some(api) => return format!("Android (API {api})"),
        None => return "Android".into(),
    };
    format!("Android {version}")
}

/// `text` with `values` set: each key's lines get the new value (the first
/// keeps its place) and missing keys are added at the end. Line endings and
/// all other lines are kept.
pub(crate) fn set_keys(text: &str, values: &[(&str, String)]) -> String {
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut seen = vec![false; values.len()];
    let mut out = String::with_capacity(text.len() + 64);
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\r', '\n']);
        let ending = &line[body.len()..];
        let key = body.split_once('=').map(|(key, _)| key.trim());
        match key.and_then(|key| values.iter().position(|(name, _)| *name == key)) {
            Some(index) => {
                if !seen[index] {
                    seen[index] = true;
                    let spaced = body.contains(" = ");
                    let (name, value) = &values[index];
                    out.push_str(name);
                    out.push_str(if spaced { " = " } else { "=" });
                    out.push_str(value);
                    out.push_str(if ending.is_empty() { newline } else { ending });
                }
            }
            None => out.push_str(line),
        }
    }
    for (index, (name, value)) in values.iter().enumerate() {
        if !seen[index] {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push_str(newline);
            }
            out.push_str(name);
            out.push('=');
            out.push_str(value);
            out.push_str(newline);
        }
    }
    out
}

pub(crate) fn write_atomically(path: &Path, text: &str) -> std::io::Result<()> {
    let parent = path.parent().unwrap_or(Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(text.as_bytes())?;
    temp.flush()?;
    temp.persist(path).map_err(|error| error.error)?;
    Ok(())
}

fn values(hardware: &Hardware) -> Vec<(&'static str, String)> {
    let Screen {
        width,
        height,
        density,
    } = hardware.screen;
    let size = format!("{width}x{height}");
    vec![
        (CORES, hardware.cores.to_string()),
        (RAM, hardware.ram_mb.to_string()),
        (WIDTH, width.to_string()),
        (HEIGHT, height.to_string()),
        (DENSITY, density.to_string()),
        (
            ORIENTATION,
            if height > width {
                "portrait"
            } else {
                "landscape"
            }
            .into(),
        ),
        (SKIN_NAME, size.clone()),
        (SKIN_PATH, size),
        (SKIN_DYNAMIC, "no".into()),
    ]
}

/// Writes the instance's cores, memory and screen. They apply the next time
/// its Android starts.
pub(crate) fn write(root: &Path, hardware: &Hardware, l: Locale) -> Result<()> {
    hardware.check(l)?;
    let files = files(root);
    if files.is_empty() {
        return Err(l
            .pick(
                "Esta instância ainda não tem um Android.",
                "This instance has no Android yet.",
                "Esta instancia aún no tiene Android.",
            )
            .into());
    }
    let values = values(hardware);
    for path in files {
        let text = fs::read_to_string(&path)?;
        let updated = set_keys(&text, &values);
        if updated != text {
            write_atomically(&path, &updated)?;
        }
    }
    Ok(())
}

/// The cores, memory and screen saved now, with the defaults of a profile
/// for what is missing.
pub(crate) fn read(root: &Path) -> Hardware {
    let facts = facts(root);
    Hardware {
        cores: facts.cores.unwrap_or(Hardware::DEFAULT.cores),
        ram_mb: facts.ram_mb.unwrap_or(Hardware::DEFAULT.ram_mb),
        screen: facts.screen.unwrap_or(Hardware::DEFAULT.screen),
    }
}
