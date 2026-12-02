//! Instances: named Android profiles of one data directory, each with its own
//! apps and data, that can run at the same time in their own windows.
//!
//! `instances.json` in the data directory lists them. The three profiles that
//! older clients made (Original in the data directory itself, Android 17 in
//! `google-play-37/`, Android 11 in `android-11/`, and their `portable-*`
//! siblings) are listed where they are: listing them never moves or deletes
//! anything. New instances live in `instances/<number>/`. Every instance
//! keeps the layout of a profile (`avd/`, `home/`, `vm-session.lock`), and the
//! Android system image stays shared and read-only in the runtime.

pub(crate) mod avd_config;
pub(crate) mod cli;
pub(crate) mod disk;
pub(crate) mod layout;
pub(crate) mod session;
#[cfg(windows)]
pub(crate) mod windows_desktop;

#[cfg(test)]
mod tests;

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{
    Result,
    android::{Profile, Sdk, SystemImage},
    locale::Locale,
    runtime_install::ImageChoice,
};

pub(crate) const FILE: &str = "instances.json";
const LOCK: &str = "instances.lock";
/// Where new instances are made, inside the data directory.
const FOLDER: &str = "instances";
const AVD_INI: &str = "avd/RustEmuDroid.ini";
/// The longest name kept, in characters.
pub(crate) const NAME_LIMIT: usize = 40;

/// What `instances.json` holds. Fields a newer client wrote are kept.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Registry {
    #[serde(default)]
    pub instances: Vec<Instance>,
    #[serde(default)]
    pub manager: ManagerSettings,
    /// The number of the next folder under `instances/`. Numbers are never
    /// reused, so settings saved for a deleted instance's folder never reach
    /// a new one.
    #[serde(default)]
    next: u32,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Instance {
    pub id: String,
    pub name: String,
    /// The profile folder: relative to the data directory when inside it
    /// (empty for the data directory itself), otherwise absolute.
    pub path: String,
    #[serde(default)]
    pub origin: Origin,
    /// Android starts without sound (saves the work of playing it).
    #[serde(default, skip_serializing_if = "is_false")]
    pub mute: bool,
    /// The window turns the sound off while it is minimised.
    #[serde(default, skip_serializing_if = "is_false")]
    pub mute_minimized: bool,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

fn is_false(value: &bool) -> bool {
    !value
}

/// How an instance came to be.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Origin {
    /// A new Android.
    #[default]
    Clean,
    /// A profile made by an older client, listed where it was.
    Profile,
    /// A copy of another instance's apps and data, named as it was then.
    Clone { from: String },
}

/// The manager window's own settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct ManagerSettings {
    /// Seconds between two starts of "Start selected".
    pub batch_interval: u32,
    pub arrangement: Arrangement,
    pub per_row: u32,
    /// Arranging also resizes the windows so that they all fit.
    pub fit_screen: bool,
    /// Windows other than the one in focus play no sound.
    pub mute_unfocused: bool,
    /// The manager stays in the tray (the notification area on Windows) and
    /// each open of RustEmuDroid puts it there.
    pub tray: bool,
}

impl Default for ManagerSettings {
    fn default() -> Self {
        Self {
            batch_interval: 5,
            arrangement: Arrangement::Grid,
            per_row: 3,
            fit_screen: true,
            mute_unfocused: false,
            tray: true,
        }
    }
}

impl ManagerSettings {
    pub(crate) const INTERVAL_LIMIT: u32 = 60;
    pub(crate) const PER_ROW_LIMIT: u32 = 8;

    fn normalized(mut self) -> Self {
        self.batch_interval = self.batch_interval.min(Self::INTERVAL_LIMIT);
        self.per_row = self.per_row.clamp(1, Self::PER_ROW_LIMIT);
        self
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Arrangement {
    #[default]
    Grid,
    Cascade,
}

/// A profile folder of an older client, and how its instance is named.
struct Legacy {
    id: &'static str,
    folder: &'static str,
    name: fn(Locale) -> String,
}

const LEGACY: [Legacy; 6] = [
    Legacy {
        id: "original",
        folder: "",
        name: |_| "Original".into(),
    },
    Legacy {
        id: "google-play",
        folder: "google-play-37",
        name: |_| "Android 17".into(),
    },
    Legacy {
        id: "android-11",
        folder: "android-11",
        name: |_| "Android 11".into(),
    },
    Legacy {
        id: "portable-original",
        folder: "portable-original",
        name: |l| portable("Original", l),
    },
    Legacy {
        id: "portable-google-play",
        folder: "portable-google-play",
        name: |l| portable("Android 17", l),
    },
    Legacy {
        id: "portable-android-11",
        folder: "portable-android-11",
        name: |l| portable("Android 11", l),
    },
];

fn portable(name: &str, l: Locale) -> String {
    format!("{name} ({})", l.pick("portátil", "portable", "portátil"))
}

/// A profile folder holds an Android made by `init`.
pub(crate) fn is_profile(root: &Path) -> bool {
    root.join(AVD_INI).is_file()
}

/// The same folder, whether written relative, absolute or with other case.
pub(crate) fn same_folder(a: &Path, b: &Path) -> bool {
    let normal = |path: &Path| {
        path.canonicalize()
            .or_else(|_| std::path::absolute(path))
            .map(|path| {
                let text = path
                    .to_string_lossy()
                    .trim_end_matches(['/', '\\'])
                    .to_owned();
                if cfg!(windows) {
                    text.to_lowercase()
                } else {
                    text
                }
            })
            .ok()
    };
    normal(a).is_some_and(|a| Some(a) == normal(b))
}

impl Instance {
    /// The profile folder.
    pub(crate) fn root(&self, base: &Path) -> PathBuf {
        let path = Path::new(&self.path);
        if path.is_absolute() {
            path.to_owned()
        } else {
            // Saved with '/', joined part by part for this system's separator.
            self.path
                .split(['/', '\\'])
                .filter(|part| !part.is_empty())
                .fold(base.to_owned(), |root, part| root.join(part))
        }
    }

    pub(crate) fn new(id: String, name: String, path: String, origin: Origin) -> Self {
        Self {
            id,
            name,
            path,
            origin,
            mute: false,
            mute_minimized: false,
            extra: Map::new(),
        }
    }
}

/// Holds `instances.lock` while `instances.json` is read and written, so that
/// the manager, the command line and the windows never undo each other.
struct Guard(File);

impl Guard {
    fn take(base: &Path) -> Result<Self> {
        fs::create_dir_all(base)?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(base.join(LOCK))?;
        file.lock()?;
        Ok(Self(file))
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

impl Registry {
    /// The list as saved, without looking for older profiles. A file that
    /// cannot be read is an error, never an empty list.
    fn read(base: &Path) -> Result<Self> {
        match fs::read(base.join(FILE)) {
            Ok(bytes) => {
                let mut registry: Self = serde_json::from_slice(&bytes)
                    .map_err(|error| format!("{}: {error}", base.join(FILE).display()))?;
                registry.manager = registry.manager.normalized();
                Ok(registry)
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error.into()),
        }
    }

    /// The list as saved, read without the lock (it is replaced whole).
    pub(crate) fn saved(base: &Path) -> Result<Self> {
        Self::read(base)
    }

    fn write(&self, base: &Path) -> Result<()> {
        let mut temp = tempfile::NamedTempFile::new_in(base)?;
        serde_json::to_writer_pretty(temp.as_file_mut(), self)?;
        temp.write_all(b"\n")?;
        temp.flush()?;
        temp.persist(base.join(FILE))?;
        Ok(())
    }

    /// The list, with every profile of an older client that is not in it yet.
    /// Saved when that added something.
    pub(crate) fn open(base: &Path, locale: Locale) -> Result<Self> {
        Self::update(base, locale, |registry| Ok(registry.clone()))
    }

    /// Reads the list under the lock, lets `change` edit it, and saves it when
    /// anything changed (including profiles found for the first time).
    pub(crate) fn update<T>(
        base: &Path,
        locale: Locale,
        change: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<T> {
        let _guard = Guard::take(base)?;
        let saved = Self::read(base)?;
        let mut registry = saved.clone();
        registry.discover(base, locale);
        let result = change(&mut registry)?;
        if registry != saved || !base.join(FILE).is_file() {
            registry.write(base)?;
        }
        Ok(result)
    }

    /// Lists the profiles an older client made, where they are.
    pub(crate) fn discover(&mut self, base: &Path, locale: Locale) {
        for legacy in &LEGACY {
            let root = base.join(legacy.folder);
            if !is_profile(&root) || self.contains_folder(base, &root) {
                continue;
            }
            let id = self.unused_id(legacy.id);
            let name = self.unused_name(&(legacy.name)(locale));
            self.instances.push(Instance::new(
                id,
                name,
                legacy.folder.to_owned(),
                Origin::Profile,
            ));
        }
        // The profile chosen in an older client's Settings, when it is a
        // folder of its own somewhere else.
        if let Some(chosen) = launcher_profile(base)
            && is_profile(&chosen)
            && !self.contains_folder(base, &chosen)
        {
            let id = self.unused_id("profile");
            let name = self.unused_name(locale.pick(
                "Perfil principal",
                "Main profile",
                "Perfil principal",
            ));
            self.instances.push(Instance::new(
                id,
                name,
                stored_path(base, &chosen),
                Origin::Profile,
            ));
        }
    }

    fn contains_folder(&self, base: &Path, root: &Path) -> bool {
        self.instances
            .iter()
            .any(|instance| same_folder(&instance.root(base), root))
    }

    fn unused_id(&self, wanted: &str) -> String {
        (1..)
            .map(|n| {
                if n == 1 {
                    wanted.to_owned()
                } else {
                    format!("{wanted}-{n}")
                }
            })
            .find(|id| self.instances.iter().all(|instance| &instance.id != id))
            .expect("an unused id")
    }

    fn name_taken(&self, name: &str, except: Option<&str>) -> bool {
        self.instances.iter().any(|instance| {
            Some(instance.id.as_str()) != except
                && instance.name.to_lowercase() == name.to_lowercase()
        })
    }

    fn unused_name(&self, wanted: &str) -> String {
        (1..)
            .map(|n| {
                if n == 1 {
                    wanted.to_owned()
                } else {
                    format!("{wanted} {n}")
                }
            })
            .find(|name| !self.name_taken(name, None))
            .expect("an unused name")
    }

    /// A name for the next new instance: "Instância 4".
    pub(crate) fn suggested_name(&self, locale: Locale) -> String {
        let word = locale.pick("Instância", "Instance", "Instancia");
        (self.instances.len() + 1..)
            .map(|n| format!("{word} {n}"))
            .find(|name| !self.name_taken(name, None))
            .expect("an unused name")
    }

    /// By id, by name (any case), or by its number in the list (from 0).
    pub(crate) fn find(&self, key: &str) -> Option<&Instance> {
        let key = key.trim();
        self.instances
            .iter()
            .find(|instance| instance.id == key)
            .or_else(|| {
                self.instances
                    .iter()
                    .find(|instance| instance.name.to_lowercase() == key.to_lowercase())
            })
            .or_else(|| {
                key.parse::<usize>()
                    .ok()
                    .and_then(|index| self.instances.get(index))
            })
    }

    pub(crate) fn get(&self, id: &str) -> Option<&Instance> {
        self.instances.iter().find(|instance| instance.id == id)
    }

    pub(crate) fn get_mut(&mut self, id: &str) -> Option<&mut Instance> {
        self.instances.iter_mut().find(|instance| instance.id == id)
    }

    /// The next folder under `instances/`, never used before.
    fn new_folder(&mut self, base: &Path) -> (String, String) {
        loop {
            self.next = self.next.max(1);
            let number = self.next;
            self.next += 1;
            let folder = format!("{FOLDER}/{number}");
            let id = format!("instance-{number}");
            if !base.join(&folder).exists() && self.get(&id).is_none() {
                return (id, folder);
            }
        }
    }

    pub(crate) fn check_name(&self, name: &str, except: Option<&str>, l: Locale) -> Result<String> {
        let name = name.trim();
        if name.is_empty() {
            return Err(l
                .pick(
                    "Dê um nome à instância.",
                    "Give the instance a name.",
                    "Ponle un nombre a la instancia.",
                )
                .into());
        }
        if name.chars().count() > NAME_LIMIT || name.chars().any(char::is_control) {
            return Err(format!(
                "{} {NAME_LIMIT} {}",
                l.pick(
                    "Use um nome de até",
                    "Use a name of up to",
                    "Usa un nombre de hasta"
                ),
                l.pick(
                    "caracteres, numa linha.",
                    "characters, on one line.",
                    "caracteres, en una línea."
                )
            )
            .into());
        }
        if self.name_taken(name, except) {
            return Err(format!(
                "{}: {name}",
                l.pick(
                    "Já existe uma instância com este nome",
                    "There is already an instance with this name",
                    "Ya hay una instancia con este nombre",
                )
            )
            .into());
        }
        Ok(name.to_owned())
    }
}

/// The profile `launcher.json` names, if any. Read leniently: a file the
/// window cannot read is the window's to explain.
pub(crate) fn launcher_profile(base: &Path) -> Option<PathBuf> {
    let bytes = fs::read(base.join(crate::launcher_prefs::FILE)).ok()?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    let state = value.get("state")?.as_str()?.trim();
    (!state.is_empty()).then(|| {
        let path = PathBuf::from(state);
        std::path::absolute(&path).unwrap_or(path)
    })
}

/// The runtime `launcher.json` names, if any.
pub(crate) fn launcher_sdk(base: &Path) -> Option<PathBuf> {
    let bytes = fs::read(base.join(crate::launcher_prefs::FILE)).ok()?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    let sdk = value.get("sdk")?.as_str()?.trim();
    (!sdk.is_empty()).then(|| PathBuf::from(sdk))
}

fn stored_path(base: &Path, root: &Path) -> String {
    match root.strip_prefix(base) {
        Ok(relative) => relative.to_string_lossy().replace('\\', "/"),
        Err(_) => root.to_string_lossy().into_owned(),
    }
}

/// The Android images an instance can be made with.
pub(crate) fn image_title(choice: ImageChoice, l: Locale) -> (&'static str, &'static str) {
    match choice {
        ImageChoice::GooglePlay => ("Android 17", "Google Play"),
        ImageChoice::Android11 => (
            "Android 11",
            l.pick("Apps de 32 bits", "32-bit apps", "Apps de 32 bits"),
        ),
        ImageChoice::Original => (
            "Original",
            l.pick("Imagem padrão", "Default image", "Imagen predeterminada"),
        ),
    }
}

/// What a new instance starts from.
pub(crate) enum Source {
    Clean(ImageChoice),
    /// Another instance, by id.
    Copy(String),
}

/// Makes a new instance and lists it. A copy keeps the source closed for the
/// whole copy; `progress` gets the bytes copied and the bytes to copy.
pub(crate) fn create(
    base: &Path,
    sdk: Option<&Path>,
    name: &str,
    source: Source,
    hardware: Option<avd_config::Hardware>,
    locale: Locale,
    cancel: &std::sync::atomic::AtomicBool,
    mut progress: impl FnMut(u64, u64),
) -> Result<Instance> {
    // Checked and reserved under the lock; the copy itself runs without it.
    let (id, folder, name, from) = Registry::update(base, locale, |registry| {
        let name = registry.check_name(name, None, locale)?;
        let from = match &source {
            Source::Copy(id) => Some(
                registry
                    .get(id)
                    .cloned()
                    .ok_or_else(|| unknown(id, locale))?,
            ),
            Source::Clean(_) => None,
        };
        let (id, folder) = registry.new_folder(base);
        Ok((id, folder, name, from))
    })?;
    let root =
        Instance::new(String::new(), String::new(), folder.clone(), Origin::Clean).root(base);
    let made = (|| -> Result<Instance> {
        let mut instance = match (&source, from) {
            (Source::Clean(choice), _) => {
                let sdk = Sdk::find_localized(sdk.map(Path::to_owned), locale)?;
                let image = SystemImage::from_sdk(&sdk, choice.package()).map_err(|_| {
                    format!(
                        "{} {} {}",
                        image_title(*choice, locale).0,
                        locale.pick(
                            "não está instalada. Instale a imagem nas Configurações da janela do RustEmuDroid ou com runtime-setup --image",
                            "is not installed. Install the image in the RustEmuDroid window's Settings or with runtime-setup --image",
                            "no está instalada. Instala la imagen en los Ajustes de la ventana de RustEmuDroid o con runtime-setup --image",
                        ),
                        match choice {
                            ImageChoice::GooglePlay => "google-play",
                            ImageChoice::Android11 => "android11",
                            ImageChoice::Original => "original",
                        }
                    )
                })?;
                fs::create_dir_all(&root)?;
                Profile::localized(root.clone(), locale).init(image)?;
                Instance::new(id.clone(), name.clone(), folder.clone(), Origin::Clean)
            }
            (Source::Copy(_), Some(from)) => {
                let source_root = from.root(base);
                disk::clone_profile(&source_root, &root, locale, cancel, &mut progress)?;
                let mut instance = Instance::new(
                    id.clone(),
                    name.clone(),
                    folder.clone(),
                    Origin::Clone {
                        from: from.name.clone(),
                    },
                );
                instance.mute = from.mute;
                instance.mute_minimized = from.mute_minimized;
                instance
            }
            (Source::Copy(id), None) => return Err(unknown(id, locale)),
        };
        if let Some(hardware) = hardware {
            avd_config::write(&root, &hardware, locale)?;
        }
        Registry::update(base, locale, |registry| {
            // The name may have been taken while copying.
            instance.name = registry.unused_name(&instance.name);
            registry.instances.push(instance.clone());
            Ok(())
        })?;
        Ok(instance)
    })();
    if made.is_err() {
        // Only the folder made here, never the source.
        let _ = fs::remove_dir_all(&root);
    }
    made
}

fn unknown(key: &str, l: Locale) -> Box<dyn std::error::Error> {
    format!(
        "{}: {key}",
        l.pick(
            "Instância não encontrada",
            "Instance not found",
            "Instancia no encontrada"
        )
    )
    .into()
}

/// Renames an instance. Allowed while it runs: only the list changes.
pub(crate) fn rename(base: &Path, key: &str, name: &str, locale: Locale) -> Result<Instance> {
    Registry::update(base, locale, |registry| {
        let id = registry
            .find(key)
            .map(|instance| instance.id.clone())
            .ok_or_else(|| unknown(key, locale))?;
        let name = registry.check_name(name, Some(&id), locale)?;
        let instance = registry.get_mut(&id).expect("found above");
        instance.name = name;
        Ok(instance.clone())
    })
}

/// Saves the sound options of an instance.
pub(crate) fn set_sound(
    base: &Path,
    id: &str,
    mute: bool,
    mute_minimized: bool,
    locale: Locale,
) -> Result<()> {
    Registry::update(base, locale, |registry| {
        let instance = registry.get_mut(id).ok_or_else(|| unknown(id, locale))?;
        instance.mute = mute;
        instance.mute_minimized = mute_minimized;
        Ok(())
    })
}

pub(crate) fn save_manager(base: &Path, settings: &ManagerSettings, locale: Locale) -> Result<()> {
    Registry::update(base, locale, |registry| {
        registry.manager = settings.clone().normalized();
        Ok(())
    })
}

/// Deletes an instance's apps and data and takes it off the list. Refused
/// while its Android or its window is open; its folder stays closed to a new
/// session while the files go.
pub(crate) fn delete(base: &Path, key: &str, locale: Locale) -> Result<Instance> {
    let instance = Registry::open(base, locale)?
        .find(key)
        .cloned()
        .ok_or_else(|| unknown(key, locale))?;
    let root = instance.root(base);
    {
        let _closed = session::hold_closed(&root, locale)?;
        disk::remove_profile(&root, same_folder(&root, base))?;
    }
    disk::remove_leftovers(&root, same_folder(&root, base));
    Registry::update(base, locale, |registry| {
        registry.instances.retain(|other| other.id != instance.id);
        Ok(())
    })?;
    Ok(instance)
}
