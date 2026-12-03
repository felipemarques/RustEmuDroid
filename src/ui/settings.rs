use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    io::Write,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use super::{Gpu, Locale, Profile, Sdk, default_standalone_image, theme};
use crate::android::{
    Camera, Hardware, PerformanceEngine, uma_vulkan_adapter, uma_vulkan_sdk_image,
};
use eframe::egui::{self, RichText};
use serde::{Deserialize, Serialize};

mod category;
mod dialog;
#[cfg(test)]
mod tests_pages;

pub(super) use category::{Category, Setting};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct LaunchConfig {
    pub sdk: String,
    pub state: String,
    pub image: String,
    pub gpu: Gpu,
    pub hardware: Hardware,
    /// Saved under its original key, so existing preferences keep the choice.
    #[serde(
        default,
        rename = "amd_uma_vulkan_by_profile",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub uma_vulkan_by_profile: BTreeMap<PathBuf, bool>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) vulkan_cache_runtime_by_profile: BTreeMap<PathBuf, PathBuf>,
    /// Sibling of the cache runtime. A profile uses at most one of the two.
    /// Read leniently: a bad entry is dropped instead of resetting the file.
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "lenient_map"
    )]
    pub(super) performance_engine_by_profile: BTreeMap<PathBuf, PerformanceEngine>,
    /// Windows power mode overlay while this profile's VM runs. Default off.
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "lenient_map"
    )]
    pub(super) performance_power_by_profile: BTreeMap<PathBuf, bool>,
    /// Profiles that start Android with the image's own graphics drivers
    /// instead of the corrected ones. Default on: only `false` entries are kept.
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "lenient_map"
    )]
    pub(super) guest_drivers_by_profile: BTreeMap<PathBuf, bool>,
    /// The device model preset each profile's Android reports to every app
    /// (`game_profiles::devices`). None: the image's own.
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "lenient_map"
    )]
    pub(super) device_model_by_profile: BTreeMap<PathBuf, String>,
    /// Profiles whose apps draw OpenGL ES 3.2 through ANGLE (Android's
    /// OpenGL ES over its Vulkan driver). Default off: only `true` is kept.
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "lenient_map"
    )]
    pub(super) gles32_by_profile: BTreeMap<PathBuf, bool>,
    pub show_fps: bool,
    #[serde(default)]
    pub android_fps: bool,
    #[serde(default)]
    pub adaptive_video: bool,
    /// Windows: how the Android screen reaches the panel. Read leniently:
    /// older files have none, and a choice this client does not know is
    /// taken as the default.
    #[serde(default, deserialize_with = "lenient_choice")]
    pub panel: PanelChoice,
    #[serde(default = "super::mascot::enabled_by_default")]
    pub animate_mascot: bool,
    #[serde(default)]
    pub locale: Locale,
    /// Game profiles switched off in Settings, by package name.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub game_profiles_off: BTreeSet<String>,
    /// Remote play. Read leniently: older files have none. Written only when
    /// changed, so the file of a client that never touched it stays as it was.
    #[serde(
        default,
        deserialize_with = "lenient_choice",
        skip_serializing_if = "RemoteConfig::is_default"
    )]
    pub remote: RemoteConfig,
    /// Accent colour and corner style, shared with Android Home. Older files
    /// have none and take the default; written only when changed.
    #[serde(
        default,
        deserialize_with = "lenient_choice",
        skip_serializing_if = "super::look::Look::is_default"
    )]
    pub look: super::look::Look,
}

/// Remote play settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct RemoteConfig {
    /// Start sharing when Android is ready. Off unless the person turns it on.
    pub share_on_start: bool,
    pub port: u16,
    /// The most the host sends: picture height, frame rate, bitrate.
    pub max_height: u32,
    pub max_fps: u32,
    pub max_bitrate_kbps: u32,
    pub encoder: RemoteEncoder,
    pub audio: bool,
    /// Address discovery servers for connections across the internet. Empty:
    /// nothing leaves the local network to find addresses.
    pub stun_servers: Vec<String>,
    /// Relay servers the person runs, for networks that block direct paths.
    pub turn_servers: Vec<String>,
}

impl Default for RemoteConfig {
    fn default() -> Self {
        Self {
            share_on_start: false,
            port: crate::remote::DEFAULT_PORT,
            max_height: 1080,
            max_fps: 60,
            max_bitrate_kbps: 15_000,
            encoder: RemoteEncoder::Auto,
            audio: true,
            stun_servers: vec![],
            turn_servers: vec![],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RemoteEncoder {
    #[default]
    Auto,
    Hardware,
    Software,
}

impl RemoteEncoder {
    pub(crate) fn choice(self) -> remote_core::codec::EncoderChoice {
        match self {
            Self::Auto => remote_core::codec::EncoderChoice::Auto,
            Self::Hardware => remote_core::codec::EncoderChoice::Hardware,
            Self::Software => remote_core::codec::EncoderChoice::Software,
        }
    }

    pub(crate) fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::Auto => locale.pick(
                "Automático (placa de vídeo, se houver)",
                "Automatic (graphics card, if any)",
                "Automático (tarjeta gráfica, si la hay)",
            ),
            Self::Hardware => locale.pick("Placa de vídeo", "Graphics card", "Tarjeta gráfica"),
            Self::Software => locale.pick("Processador", "Processor", "Procesador"),
        }
    }
}

impl RemoteConfig {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub(crate) fn host_options(&self, name: String) -> crate::remote::HostOptions {
        let mut options = crate::remote::HostOptions::new(name);
        options.port = self.port;
        options.limits = remote_core::rate::Limits {
            max_height: self.max_height.clamp(360, 2160),
            max_fps: self.max_fps.clamp(15, 120),
            max_bps: self.max_bitrate_kbps.clamp(500, 50_000) * 1000,
        };
        options.encoder = self.encoder.choice();
        options.audio = self.audio;
        options
    }
}

/// How the Android screen reaches the panel (Windows).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum PanelChoice {
    /// The engine presents straight into the client's window when it can;
    /// otherwise, and whenever that stops working, frames are copied.
    #[default]
    Automatic,
    /// Frames are always copied from the engine (shared memory or gRPC).
    CopyFrames,
}

impl PanelChoice {
    pub(super) fn label(self, locale: Locale) -> &'static str {
        match self {
            Self::Automatic => locale.pick(
                "Automática (o motor desenha direto na janela)",
                "Automatic (the engine draws straight into the window)",
                "Automática (el motor dibuja directamente en la ventana)",
            ),
            Self::CopyFrames => locale.pick(
                "Sempre copiar os quadros",
                "Always copy the frames",
                "Copiar siempre los fotogramas",
            ),
        }
    }
}

fn lenient_choice<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned + Default,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// A per-profile map whose entries that do not parse (malformed, or written by
/// a newer client in another shape) are skipped, so one bad entry never makes
/// the whole `launcher.json` fall back to defaults.
fn lenient_map<'de, D, V>(deserializer: D) -> Result<BTreeMap<PathBuf, V>, D::Error>
where
    D: serde::Deserializer<'de>,
    V: serde::de::DeserializeOwned,
{
    let serde_json::Value::Object(entries) = serde_json::Value::deserialize(deserializer)? else {
        return Ok(BTreeMap::new());
    };
    Ok(entries
        .into_iter()
        .filter_map(|(key, value)| {
            serde_json::from_value(value)
                .ok()
                .map(|value| (PathBuf::from(key), value))
        })
        .collect())
}

impl LaunchConfig {
    fn boot_changed(&self, other: &Self) -> bool {
        self.sdk != other.sdk
            || self.image != other.image
            || self.state != other.state
            || self.gpu != other.gpu
            || self.hardware != other.hardware
            || self.uma_vulkan() != other.uma_vulkan()
            || self.vulkan_cache_runtime() != other.vulkan_cache_runtime()
            || self.performance_engine() != other.performance_engine()
            || self.performance_power() != other.performance_power()
            || self.guest_drivers() != other.guest_drivers()
            || self.device_model() != other.device_model()
            || self.gles32() != other.gles32()
            || self.panel != other.panel
    }

    fn profile_key(&self) -> Option<PathBuf> {
        if self.state.trim().is_empty() {
            return None;
        }
        std::path::absolute(self.state.trim()).ok()
    }

    pub(super) fn uma_vulkan(&self) -> bool {
        self.profile_key()
            .and_then(|key| self.uma_vulkan_by_profile.get(&key).copied())
            .unwrap_or(false)
    }

    pub(super) fn performance_power(&self) -> bool {
        self.profile_key()
            .and_then(|key| self.performance_power_by_profile.get(&key).copied())
            .unwrap_or(false)
    }

    #[cfg(any(windows, test))]
    pub(super) fn set_performance_power(&mut self, enabled: bool) {
        if let Some(key) = self.profile_key() {
            if enabled {
                self.performance_power_by_profile.insert(key, true);
            } else {
                self.performance_power_by_profile.remove(&key);
            }
        }
    }

    /// Android starts with the corrected graphics drivers (default on).
    pub(super) fn guest_drivers(&self) -> bool {
        self.profile_key()
            .and_then(|key| self.guest_drivers_by_profile.get(&key).copied())
            .unwrap_or(true)
    }

    fn set_guest_drivers(&mut self, enabled: bool) {
        if let Some(key) = self.profile_key() {
            if enabled {
                self.guest_drivers_by_profile.remove(&key);
            } else {
                self.guest_drivers_by_profile.insert(key, false);
            }
        }
    }

    /// The device model chosen for this profile, if it is a known preset.
    pub(super) fn device_model(&self) -> Option<&str> {
        self.profile_key()
            .and_then(|key| self.device_model_by_profile.get(&key))
            .map(String::as_str)
            .filter(|id| crate::game_profiles::devices::find(id).is_some())
    }

    pub(super) fn set_device_model(&mut self, id: Option<&str>) {
        if let Some(key) = self.profile_key() {
            match id {
                Some(id) => {
                    self.device_model_by_profile.insert(key, id.to_owned());
                }
                None => {
                    self.device_model_by_profile.remove(&key);
                }
            }
        }
    }

    /// The profile's apps draw OpenGL ES 3.2 through ANGLE (default off).
    pub(super) fn gles32(&self) -> bool {
        self.profile_key()
            .and_then(|key| self.gles32_by_profile.get(&key).copied())
            .unwrap_or(false)
    }

    fn set_gles32(&mut self, enabled: bool) {
        if let Some(key) = self.profile_key() {
            if enabled {
                self.gles32_by_profile.insert(key, true);
            } else {
                self.gles32_by_profile.remove(&key);
            }
        }
    }

    fn set_uma_vulkan(&mut self, enabled: bool) {
        if let Some(key) = self.profile_key() {
            if enabled {
                self.uma_vulkan_by_profile.insert(key, true);
            } else {
                self.uma_vulkan_by_profile.remove(&key);
            }
        }
    }

    pub(super) fn vulkan_cache_runtime(&self) -> Option<&Path> {
        self.profile_key()
            .and_then(|key| self.vulkan_cache_runtime_by_profile.get(&key))
            .map(PathBuf::as_path)
    }

    #[cfg(any(windows, test))]
    pub(super) fn set_vulkan_cache_runtime(&mut self, path: Option<PathBuf>) {
        if let Some(key) = self.profile_key() {
            if let Some(path) = path {
                self.performance_engine_by_profile.remove(&key);
                self.vulkan_cache_runtime_by_profile.insert(key, path);
            } else {
                self.vulkan_cache_runtime_by_profile.remove(&key);
            }
        }
    }

    pub(super) fn performance_engine(&self) -> Option<&PerformanceEngine> {
        self.profile_key()
            .and_then(|key| self.performance_engine_by_profile.get(&key))
    }

    /// Choosing another folder keeps the profile's switches.
    #[cfg(any(windows, test))]
    pub(super) fn set_performance_engine(&mut self, path: Option<PathBuf>) {
        let Some(key) = self.profile_key() else {
            return;
        };
        match path {
            Some(path) => {
                self.vulkan_cache_runtime_by_profile.remove(&key);
                self.performance_engine_by_profile
                    .entry(key)
                    .and_modify(|engine| engine.path = path.clone())
                    .or_insert_with(|| PerformanceEngine {
                        path,
                        options: Default::default(),
                    });
            }
            None => {
                self.performance_engine_by_profile.remove(&key);
            }
        }
    }

    #[cfg(any(windows, test))]
    fn performance_options_mut(&mut self) -> Option<&mut crate::android::PerformanceOptions> {
        let key = self.profile_key()?;
        self.performance_engine_by_profile
            .get_mut(&key)
            .map(|engine| &mut engine.options)
    }

    /// The saved preferences, or the defaults when there is no file yet. A
    /// file that exists but cannot be read is an error, never the defaults.
    pub fn read(
        sdk: Option<PathBuf>,
        state: PathBuf,
        gpu: Option<Gpu>,
        file: &Path,
    ) -> Result<Self, crate::launcher_prefs::Unreadable> {
        let saved = crate::launcher_prefs::read(file)?
            .map(|bytes| {
                serde_json::from_slice::<Self>(&bytes)
                    .map_err(|error| crate::launcher_prefs::Unreadable::json(file, &error))
            })
            .transpose()?;
        Ok(saved
            .unwrap_or_else(|| Self::defaults(state))
            .with_overrides(sdk, gpu))
    }

    /// Tests: the saved preferences of a file known to be readable.
    #[cfg(test)]
    pub fn load(sdk: Option<PathBuf>, state: PathBuf, gpu: Option<Gpu>, file: &Path) -> Self {
        Self::read(sdk, state, gpu, file)
            .unwrap_or_else(|error| panic!("{}", error.message(Locale::EnUs)))
    }

    /// The preferences of a data directory without `launcher.json`.
    pub(super) fn defaults(state: PathBuf) -> Self {
        Self {
            sdk: String::new(),
            image: String::new(),
            state: state.display().to_string(),
            gpu: if cfg!(windows) { Gpu::Host } else { Gpu::Auto },
            hardware: Hardware::default(),
            uma_vulkan_by_profile: BTreeMap::new(),
            vulkan_cache_runtime_by_profile: BTreeMap::new(),
            performance_engine_by_profile: BTreeMap::new(),
            performance_power_by_profile: BTreeMap::new(),
            guest_drivers_by_profile: BTreeMap::new(),
            device_model_by_profile: BTreeMap::new(),
            gles32_by_profile: BTreeMap::new(),
            show_fps: true,
            android_fps: false,
            adaptive_video: false,
            panel: PanelChoice::default(),
            animate_mascot: true,
            locale: Locale::default(),
            game_profiles_off: BTreeSet::new(),
            remote: RemoteConfig::default(),
            look: Default::default(),
        }
    }

    /// The SDK and GPU given on the command line win over the saved ones.
    pub(super) fn with_overrides(mut self, sdk: Option<PathBuf>, gpu: Option<Gpu>) -> Self {
        if let Some(sdk) = sdk {
            self.sdk = sdk.display().to_string();
        } else {
            self.migrate_default_sdk(crate::android::default_sdk_path().as_deref());
        }
        if let Some(gpu) = gpu {
            self.gpu = gpu;
        }
        self
    }

    fn migrate_default_sdk(&mut self, default: Option<&Path>) {
        // Older clients saved the detected system SDK in the same field as a manual override.
        let saved = Path::new(&self.sdk);
        if !self.sdk.is_empty()
            && Some(saved) == default
            && Sdk::find(Some(saved.to_owned())).is_err()
        {
            self.sdk.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_play_settings_default_to_off_and_survive_older_and_broken_files() {
        let temp = tempfile::tempdir().unwrap();
        let state = temp.path().join("state");
        let settings = state.join("launcher.json");
        let config = LaunchConfig::load(None, state.clone(), None, &settings);
        assert_eq!(config.remote, RemoteConfig::default());
        assert!(!config.remote.share_on_start);
        assert!(
            config.remote.stun_servers.is_empty(),
            "nothing public by default"
        );
        assert_eq!(config.remote.port, crate::remote::DEFAULT_PORT);
        // A file from before remote play.
        let mut older = serde_json::to_value(&config).unwrap();
        older.as_object_mut().unwrap().remove("remote");
        fs::create_dir_all(&state).unwrap();
        fs::write(&settings, serde_json::to_vec(&older).unwrap()).unwrap();
        let loaded = LaunchConfig::load(None, state.clone(), None, &settings);
        assert_eq!(loaded.remote, RemoteConfig::default());
        // A remote section this version can not read gives the defaults.
        let mut newer = serde_json::to_value(&config).unwrap();
        newer["remote"] = serde_json::json!({"port": 50000, "encoder": "quantum", "extra": 1});
        fs::write(&settings, serde_json::to_vec(&newer).unwrap()).unwrap();
        let loaded = LaunchConfig::load(None, state.clone(), None, &settings);
        assert_eq!(loaded.remote, RemoteConfig::default());
        assert!(loaded.gpu == config.gpu, "the rest of the file stays");
        let mut partial = serde_json::to_value(&config).unwrap();
        partial["remote"] = serde_json::json!({"port": 50000, "share_on_start": true});
        fs::write(&settings, serde_json::to_vec(&partial).unwrap()).unwrap();
        let loaded = LaunchConfig::load(None, state, None, &settings);
        assert_eq!(loaded.remote.port, 50000);
        assert!(loaded.remote.share_on_start);
        assert_eq!(loaded.remote.max_fps, 60);
        let options = loaded.remote.host_options("PC".into());
        assert_eq!(options.limits.max_bps, 15_000_000);
        assert!(options.bind.is_empty(), "private network addresses only");
    }

    #[test]
    fn automatic_runtime_stays_portable_and_saved_overrides_are_preserved() {
        let temp = tempfile::tempdir().unwrap();
        let state = temp.path().join("state");
        let settings = state.join("launcher.json");
        let mut config = LaunchConfig::load(None, state.clone(), None, &settings);
        assert!(config.sdk.is_empty());
        assert!(config.image.is_empty());
        write_json(&settings, &config).unwrap();
        assert!(
            LaunchConfig::load(None, state.clone(), None, &settings)
                .sdk
                .is_empty()
        );

        config.sdk = temp.path().join("older-sdk").display().to_string();
        config.image = temp.path().join("custom-image").display().to_string();
        write_json(&settings, &config).unwrap();
        let saved = LaunchConfig::load(None, state.clone(), None, &settings);
        assert_eq!(saved.sdk, config.sdk);
        assert_eq!(saved.image, config.image);
        let explicit = temp.path().join("another-sdk");
        let selected = LaunchConfig::load(Some(explicit.clone()), state, None, &settings);
        assert_eq!(Path::new(&selected.sdk), explicit);
        assert_eq!(selected.image, config.image);

        let mut migrated = saved;
        migrated.migrate_default_sdk(Some(&temp.path().join("system-sdk")));
        assert_eq!(migrated.sdk, config.sdk);
        migrated.migrate_default_sdk(Some(Path::new(&config.sdk)));
        assert!(migrated.sdk.is_empty());
        assert_eq!(migrated.image, config.image);
    }

    #[test]
    fn display_refresh_migrates_and_round_trips() {
        let temp = tempfile::tempdir().unwrap();
        let prefs = temp.path().join("launcher.json");
        let mut config = LaunchConfig::load(None, temp.path().into(), None, &prefs);
        let old_json = serde_json::to_value(&config).unwrap();
        assert!(old_json["hardware"].get("refresh_rate").is_none());
        let legacy: LaunchConfig = serde_json::from_value(old_json).unwrap();
        assert_eq!(legacy.hardware.refresh_rate, None);

        config.hardware.refresh_rate = std::num::NonZeroU16::new(90);
        assert!(legacy.boot_changed(&config));
        let restored: LaunchConfig =
            serde_json::from_value(serde_json::to_value(config).unwrap()).unwrap();
        assert_eq!(
            restored.hardware.refresh_rate.map(|rate| rate.get()),
            Some(90)
        );
    }

    #[test]
    fn audio_output_defaults_to_the_system_and_round_trips() {
        let temp = tempfile::tempdir().unwrap();
        let prefs = temp.path().join("launcher.json");
        // A launcher.json as a client without the setting wrote it.
        let older = serde_json::json!({
            "sdk": "",
            "state": temp.path().join("older-profile"),
            "image": "",
            "gpu": "Software",
            "hardware": {
                "adapter": "Older GPU",
                "refresh_rate": 90,
                "camera": "WebcamBack",
                "webcam_index": 2,
                "arm_lite": true
            },
            "show_fps": false,
            "android_fps": false,
            "adaptive_video": true,
            "animate_mascot": false,
            "locale": "es-es"
        });
        fs::write(&prefs, serde_json::to_vec_pretty(&older).unwrap()).unwrap();
        let legacy = LaunchConfig::load(None, temp.path().join("unused"), None, &prefs);
        // The file was read, not replaced by the defaults of a missing one.
        assert_eq!(
            Path::new(&legacy.state),
            temp.path().join("older-profile").as_path()
        );
        assert!(legacy.gpu == Gpu::Software && legacy.locale == Locale::EsEs);
        assert!(!legacy.show_fps && legacy.adaptive_video && !legacy.animate_mascot);
        assert_eq!(legacy.hardware.adapter, "Older GPU");
        assert_eq!(legacy.hardware.refresh_rate.map(|hz| hz.get()), Some(90));
        assert!(legacy.hardware.camera == Camera::WebcamBack && legacy.hardware.arm_lite);
        assert_eq!(legacy.hardware.webcam_index, 2);
        // The new setting starts at the system default.
        assert!(legacy.hardware.audio_output.is_empty());
        assert!(legacy.hardware.audio_output_name.is_empty());
        // The system default writes nothing, so that client reads the file back
        // unchanged but for the panel choice of v0.26.0, which is always
        // written (remote play settings at their defaults are not).
        let mut expected = older.clone();
        expected["panel"] = serde_json::json!("automatic");
        assert_eq!(serde_json::to_value(&legacy).unwrap(), expected);

        let mut chosen = legacy.clone();
        chosen.hardware.audio_output = "{0.0.0.00000000}.{bbbb}".into();
        chosen.hardware.audio_output_name = "Headphones (USB)".into();
        assert!(
            chosen.boot_changed(&legacy),
            "a new output restarts Android"
        );
        write_json(&prefs, &chosen).unwrap();
        let restored = LaunchConfig::load(None, temp.path().into(), None, &prefs);
        assert_eq!(restored.hardware.audio_output, "{0.0.0.00000000}.{bbbb}");
        assert_eq!(restored.hardware.audio_output_name, "Headphones (USB)");
        assert!(!restored.boot_changed(&chosen));
    }

    #[test]
    fn audio_output_labels_follow_the_listed_devices() {
        use crate::audio_output::{Device, Inventory};
        let inventory = Inventory {
            devices: vec![Device {
                id: "a".into(),
                name: "Speakers".into(),
            }],
            default: Some("a".into()),
        };
        let mut hardware = Hardware::default();
        assert_eq!(
            audio_output_label(&hardware, Some(&inventory), Locale::EnUs),
            ("System default · Speakers".to_string(), false)
        );
        assert_eq!(
            audio_output_label(&hardware, None, Locale::PtBr),
            ("Padrão do sistema".to_string(), false)
        );
        hardware.audio_output = "a".into();
        assert_eq!(
            audio_output_label(&hardware, Some(&inventory), Locale::EnUs).0,
            "Speakers"
        );
        hardware.audio_output = "gone".into();
        hardware.audio_output_name = "Headset".into();
        assert_eq!(
            audio_output_label(&hardware, Some(&inventory), Locale::EsEs),
            ("Headset (no conectada)".to_string(), true)
        );
        // Not listed yet: show the saved name without calling it missing.
        assert_eq!(
            audio_output_label(&hardware, None, Locale::EnUs),
            ("Headset".to_string(), false)
        );
    }

    #[test]
    fn audio_output_hint_promises_only_what_the_engine_launch_delivers() {
        let chosen = AudioRoute {
            default: false,
            missing: false,
            client_player: false,
            engine_sound: true,
        };
        let default = AudioRoute {
            default: true,
            ..chosen
        };
        let missing = AudioRoute {
            missing: true,
            ..chosen
        };
        assert_eq!(
            audio_output_hint(chosen, Locale::EnUs),
            "The engine sends Android sound to this device. Save and restart Android to apply."
        );
        let window = AudioRoute {
            client_player: true,
            ..chosen
        };
        assert!(
            audio_output_hint(window, Locale::EnUs)
                .starts_with("RustEmuDroid plays Android sound on this device")
        );
        assert!(audio_output_hint(default, Locale::EnUs).starts_with("Follows the system default"));
        assert!(audio_output_hint(missing, Locale::EnUs).starts_with("While this device"));
        // Started with -no-window the engine has no sound: every entry that
        // plays through the engine says so, in each language, instead of
        // promising a device.
        let without_sound = |route: AudioRoute, locale| {
            audio_output_hint(
                AudioRoute {
                    engine_sound: false,
                    ..route
                },
                locale,
            )
        };
        let mut silent = Vec::new();
        for locale in Locale::ALL {
            let texts = [chosen, default, missing].map(|route| without_sound(route, locale));
            assert!(texts[0].contains("-no-window"), "{locale:?}");
            assert!(texts.iter().all(|text| *text == texts[0]), "{locale:?}");
            assert_ne!(texts[0], audio_output_hint(chosen, locale));
            silent.push(texts[0]);
        }
        assert!(silent[0] != silent[1] && silent[1] != silent[2] && silent[0] != silent[2]);
        // A device the window plays itself does not depend on the engine's sound.
        assert_eq!(
            without_sound(window, Locale::EnUs),
            audio_output_hint(window, Locale::EnUs)
        );
        let window_default = AudioRoute {
            default: true,
            ..window
        };
        assert_eq!(without_sound(window_default, Locale::EnUs), silent[1]);
    }

    #[test]
    fn uma_vulkan_pref_defaults_off_and_is_scoped_to_the_selected_profile() {
        let dir = tempfile::tempdir().unwrap();
        let mut original: LaunchConfig = serde_json::from_value(serde_json::json!({
            "sdk": "",
            "state": dir.path(),
            "image": "",
            "gpu": "Auto",
            "hardware": {
                "adapter": "",
                "camera": "Profile",
                "webcam_index": 0
            },
            "show_fps": true
        }))
        .unwrap();
        let old = original.clone();
        assert!(!original.uma_vulkan());
        original.set_uma_vulkan(true);
        assert!(original.boot_changed(&old));

        let written = serde_json::to_value(&original).unwrap();
        // The key of earlier versions, so their preferences keep the choice.
        assert!(written.get("amd_uma_vulkan_by_profile").is_some());
        let mut saved: LaunchConfig = serde_json::from_value(written).unwrap();
        assert!(saved.uma_vulkan());
        let first = saved.state.clone();
        saved.state = dir.path().join("other").display().to_string();
        assert!(!saved.uma_vulkan());
        saved.state = first;
        assert!(saved.uma_vulkan());
        saved.set_uma_vulkan(false);
        assert!(!saved.uma_vulkan());
        assert!(!saved.boot_changed(&old));
    }

    #[test]
    fn keys_of_removed_features_are_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let older: LaunchConfig = serde_json::from_value(serde_json::json!({
            "sdk": "",
            "state": dir.path(),
            "image": "",
            "gpu": "Host",
            "hardware": {
                "adapter": "",
                "camera": "Profile",
                "webcam_index": 0
            },
            "show_fps": true,
            "external_player": { "instance": "Main", "package": "com.example.game" },
            "external_player_last_instance": "Main"
        }))
        .unwrap();
        assert!(older.gpu == Gpu::Host);
        assert!(older.show_fps);
    }

    #[test]
    fn the_panel_choice_defaults_to_automatic_and_old_or_unknown_values_load() {
        let dir = tempfile::tempdir().unwrap();
        let older: LaunchConfig = serde_json::from_value(serde_json::json!({
            "sdk": "",
            "state": dir.path(),
            "image": "",
            "gpu": "Host",
            "hardware": {"adapter": "", "camera": "Profile", "webcam_index": 0},
            "show_fps": true,
            "adaptive_video": true
        }))
        .unwrap();
        assert_eq!(older.panel, PanelChoice::Automatic);
        assert!(older.adaptive_video);
        let mut json = serde_json::to_value(&older).unwrap();
        assert_eq!(json["panel"], "automatic");
        json["panel"] = serde_json::json!("engine_thumbnail");
        let newer: LaunchConfig = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(newer.panel, PanelChoice::Automatic);
        json["panel"] = serde_json::json!("copy_frames");
        let copying: LaunchConfig = serde_json::from_value(json).unwrap();
        assert_eq!(copying.panel, PanelChoice::CopyFrames);
        assert!(copying.boot_changed(&older));
        let restored: LaunchConfig =
            serde_json::from_value(serde_json::to_value(&copying).unwrap()).unwrap();
        assert_eq!(restored.panel, PanelChoice::CopyFrames);
        assert!(!restored.boot_changed(&copying));
        for locale in Locale::ALL {
            let labels = [PanelChoice::Automatic, PanelChoice::CopyFrames].map(|c| c.label(locale));
            assert_ne!(labels[0], labels[1]);
        }
        assert_eq!(
            PanelChoice::CopyFrames.label(Locale::PtBr),
            "Sempre copiar os quadros"
        );
    }

    #[test]
    fn bad_performance_entries_do_not_reset_the_preferences() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = dir.path().join("launcher.json");
        let profile = dir.path().join("android-17");
        let mut config = LaunchConfig::load(None, profile.clone(), None, &prefs);
        config.locale = Locale::EsEs;
        config.set_performance_engine(Some(dir.path().join("engine")));
        let key = std::path::absolute(&profile).unwrap().display().to_string();
        let mut json = serde_json::to_value(&config).unwrap();
        json["performance_engine_by_profile"]["other-profile"] = serde_json::json!(42);
        json["performance_engine_by_profile"]["future-profile"] =
            serde_json::json!({"engine": {"path": 1}});
        json["performance_power_by_profile"] = serde_json::json!({
            (key.clone()): true, "broken-profile": "yes", "future-profile": {"on": true}
        });
        write_json(&prefs, &json).unwrap();
        let loaded = LaunchConfig::load(None, dir.path().join("unused"), None, &prefs);
        assert_eq!(loaded.locale, Locale::EsEs);
        assert_eq!(loaded.state, config.state, "selected profile kept");
        assert_eq!(loaded.performance_engine(), config.performance_engine());
        assert_eq!(loaded.performance_engine_by_profile.len(), 1);
        assert_eq!(
            loaded
                .performance_power_by_profile
                .keys()
                .collect::<Vec<_>>(),
            [&PathBuf::from(&key)]
        );
        // A map replaced by another type is dropped as a whole, nothing else.
        let mut json = serde_json::to_value(&config).unwrap();
        json["performance_engine_by_profile"] = serde_json::json!("x");
        json["performance_power_by_profile"] = serde_json::json!(null);
        write_json(&prefs, &json).unwrap();
        let loaded = LaunchConfig::load(None, dir.path().join("unused"), None, &prefs);
        assert_eq!(loaded.locale, Locale::EsEs);
        assert!(loaded.performance_engine_by_profile.is_empty());
        assert!(loaded.performance_power_by_profile.is_empty());
    }

    #[test]
    fn vulkan_cache_runtime_migrates_and_restarts_only_the_selected_profile() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = dir.path().join("launcher.json");
        let profile = dir.path().join("android-17");
        let legacy = LaunchConfig::load(None, profile.clone(), None, &prefs);
        let json = serde_json::to_value(&legacy).unwrap();
        assert!(json.get("vulkan_cache_runtime_by_profile").is_none());
        let mut configured: LaunchConfig = serde_json::from_value(json).unwrap();
        assert!(configured.vulkan_cache_runtime().is_none());

        let prepared = dir.path().join("prepared");
        configured.set_vulkan_cache_runtime(Some(prepared.clone()));
        assert!(configured.boot_changed(&legacy));
        assert_eq!(configured.state, legacy.state);
        assert_eq!(configured.sdk, legacy.sdk);
        assert_eq!(configured.image, legacy.image);

        write_json(&prefs, &configured).unwrap();
        let mut restored = LaunchConfig::load(None, profile, None, &prefs);
        assert_eq!(restored.vulkan_cache_runtime(), Some(prepared.as_path()));
        assert!(!restored.boot_changed(&configured));
        let original = dir.path().join("original").display().to_string();
        restored.state = original.clone();
        assert!(restored.vulkan_cache_runtime().is_none());
        let mut other = legacy.clone();
        other.state = original;
        assert!(!restored.boot_changed(&other));

        let second = dir.path().join("another").join("sdk");
        restored.set_vulkan_cache_runtime(Some(second.clone()));
        assert!(restored.boot_changed(&other));
        restored.state = legacy.state.clone();
        restored.set_vulkan_cache_runtime(None);
        assert!(!restored.boot_changed(&legacy));
        restored.state = other.state;
        assert_eq!(restored.vulkan_cache_runtime(), Some(second.as_path()));
    }

    #[test]
    fn performance_power_defaults_off_and_is_scoped_to_the_selected_profile() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = dir.path().join("launcher.json");
        let legacy = LaunchConfig::load(None, dir.path().join("android-17"), None, &prefs);
        assert!(!legacy.performance_power());
        let json = serde_json::to_value(&legacy).unwrap();
        assert!(json.get("performance_power_by_profile").is_none());

        let mut configured = legacy.clone();
        configured.set_performance_power(true);
        assert!(configured.boot_changed(&legacy));
        assert!(
            configured.performance_engine().is_none(),
            "independent of the engine"
        );
        write_json(&prefs, &configured).unwrap();
        let mut restored = LaunchConfig::load(None, dir.path().join("android-17"), None, &prefs);
        assert!(restored.performance_power());
        let first = restored.state.clone();
        restored.state = dir.path().join("other").display().to_string();
        assert!(!restored.performance_power());
        restored.state = first;
        restored.set_performance_power(false);
        assert!(!restored.boot_changed(&legacy));
    }

    #[test]
    fn performance_engine_loads_old_preferences_and_replaces_the_cache_runtime() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = dir.path().join("launcher.json");
        let profile = dir.path().join("android-17");
        let cache = dir.path().join("cache-engine");
        // A v0.22.0 file: no performance field, one cache runtime.
        fs::write(
            &prefs,
            serde_json::json!({
                "sdk": "",
                "state": profile,
                "image": "",
                "gpu": "Host",
                "hardware": {"adapter": "", "camera": "Profile", "webcam_index": 0},
                "vulkan_cache_runtime_by_profile": {
                    (std::path::absolute(&profile).unwrap().display().to_string()): cache
                },
                "show_fps": true
            })
            .to_string(),
        )
        .unwrap();
        let legacy = LaunchConfig::load(None, profile.clone(), None, &prefs);
        assert_eq!(legacy.vulkan_cache_runtime(), Some(cache.as_path()));
        assert!(legacy.performance_engine().is_none());
        let json = serde_json::to_value(&legacy).unwrap();
        assert!(json.get("performance_engine_by_profile").is_none());

        let engine = dir.path().join("perf-engine");
        let mut configured = legacy.clone();
        configured.set_performance_engine(Some(engine.clone()));
        assert!(configured.vulkan_cache_runtime().is_none());
        assert_eq!(
            configured.performance_engine(),
            Some(&PerformanceEngine {
                path: engine.clone(),
                options: Default::default()
            })
        );
        assert!(configured.boot_changed(&legacy));
        let options = configured.performance_options_mut().unwrap();
        assert!(!options.guest_kernel_parameters);
        options.dedicated_vcpu_cores = false;
        options.guest_kernel_parameters = true;
        let tuned = configured.clone();

        write_json(&prefs, &configured).unwrap();
        let mut restored = LaunchConfig::load(None, profile.clone(), None, &prefs);
        assert!(!restored.boot_changed(&tuned));
        assert_eq!(restored.performance_engine(), tuned.performance_engine());
        // Another folder keeps the switches; another profile sees nothing.
        restored.set_performance_engine(Some(dir.path().join("rebuilt")));
        let options = &restored.performance_engine().unwrap().options;
        assert!(options.guest_kernel_parameters && !options.dedicated_vcpu_cores);
        let first = restored.state.clone();
        restored.state = dir.path().join("other").display().to_string();
        assert!(restored.performance_engine().is_none());
        assert!(restored.performance_options_mut().is_none());
        restored.state = first;

        // Missing or unknown option fields keep the conservative defaults.
        let key = std::path::absolute(&profile).unwrap().display().to_string();
        let mut partial = serde_json::to_value(&legacy).unwrap();
        partial["performance_engine_by_profile"] = serde_json::json!({
            (key.clone()): {"path": engine, "options": {"clock_sync": false, "future": 1}}
        });
        let partial: LaunchConfig = serde_json::from_value(partial).unwrap();
        let options = &partial.performance_engine().unwrap().options;
        assert!(!options.clock_sync && options.vulkan_memory_cache && options.asg_transport);
        assert!(options.vulkan_composition && options.dedicated_vcpu_cores);
        assert!(!options.guest_kernel_parameters);
        let mut bare = serde_json::to_value(&legacy).unwrap();
        bare["performance_engine_by_profile"] = serde_json::json!({ (key): {"path": engine} });
        let bare: LaunchConfig = serde_json::from_value(bare).unwrap();
        assert_eq!(
            bare.performance_engine().unwrap().options,
            crate::android::PerformanceOptions::default()
        );

        // Choosing the cache runtime again removes the performance engine.
        restored.set_vulkan_cache_runtime(Some(cache.clone()));
        assert!(restored.performance_engine().is_none());
        assert!(!restored.boot_changed(&legacy));
        restored.set_vulkan_cache_runtime(None);
        restored.set_performance_engine(Some(engine));
        restored.set_performance_engine(None);
        assert!(
            restored.performance_engine().is_none() && restored.vulkan_cache_runtime().is_none()
        );
    }
}

fn remote_settings(ui: &mut egui::Ui, remote: &mut RemoteConfig, locale: Locale) {
    theme::setting_row(
        ui,
        locale.pick("Compartilhar", "Sharing", "Compartir"),
        |ui| {
            theme::toggle_row(
                ui,
                &mut remote.share_on_start,
                Setting::RemotePlay.title(locale),
                Some(locale.pick(
                    "Vem desligado. Com o compartilhamento desligado, nada fica esperando conexões.",
                    "Off unless you turn it on. While sharing is off, nothing waits for connections.",
                    "Viene desactivado. Mientras Compartir está desactivado, nada espera conexiones.",
                )),
            );
        },
    );
    theme::setting_row(
        ui,
        locale.pick(
            "Resolução máxima",
            "Highest resolution",
            "Resolución máxima",
        ),
        |ui| {
            theme::select(
                ui,
                "remote-height",
                &format!("{}p", remote.max_height),
                |ui| {
                    for height in [720, 1080, 1440] {
                        ui.selectable_value(&mut remote.max_height, height, format!("{height}p"));
                    }
                },
            );
        },
    );
    theme::setting_row(
        ui,
        locale.pick(
            "Quadros por segundo",
            "Frames per second",
            "Fotogramas por segundo",
        ),
        |ui| {
            theme::select(ui, "remote-fps", &format!("{} FPS", remote.max_fps), |ui| {
                for fps in [30, 60] {
                    ui.selectable_value(&mut remote.max_fps, fps, format!("{fps} FPS"));
                }
            });
        },
    );
    theme::setting_row(
        ui,
        locale.pick(
            "Taxa máxima (Mbit/s)",
            "Highest bitrate (Mbit/s)",
            "Tasa máxima (Mbit/s)",
        ),
        |ui| {
            let mut mbps = remote.max_bitrate_kbps / 1000;
            ui.add(egui::DragValue::new(&mut mbps).range(1..=50));
            remote.max_bitrate_kbps = mbps * 1000;
        },
    );
    theme::setting_row(ui, locale.pick("Porta", "Port", "Puerto"), |ui| {
        ui.add(egui::DragValue::new(&mut remote.port).range(1024..=65535));
    });
    theme::setting_row(
        ui,
        locale.pick(
            "Compressão do vídeo",
            "Video compression",
            "Compresión del vídeo",
        ),
        |ui| {
            theme::select(ui, "remote-encoder", remote.encoder.label(locale), |ui| {
                for encoder in [
                    RemoteEncoder::Auto,
                    RemoteEncoder::Hardware,
                    RemoteEncoder::Software,
                ] {
                    ui.selectable_value(&mut remote.encoder, encoder, encoder.label(locale));
                }
            });
        },
    );
    theme::note_box(
        ui,
        locale.pick(
            "Só a rede de casa: o PC aceita conexões apenas em endereços de rede privada, de aparelhos pareados, e só enquanto o compartilhamento estiver ligado.",
            "Home network only: the computer takes connections only on private network addresses, from paired devices, and only while sharing is on.",
            "Solo la red de casa: el equipo acepta conexiones solo en direcciones de red privada, de dispositivos emparejados, y solo mientras se comparte.",
        ),
    );
}

pub(crate) fn write_json(path: &Path, value: &impl Serialize) -> crate::Result<()> {
    let parent = path.parent().ok_or("Diretório de destino inválido.")?;
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer(temp.as_file_mut(), value)?;
    temp.flush()?;
    temp.persist(path)?;
    Ok(())
}

// Called only by the probe process. Loading/unloading a Vulkan ICD in the live
// OpenGL frontend can invalidate state shared by both parts of a graphics driver.
pub(crate) fn print_gpu_inventory() -> crate::Result<()> {
    serde_json::to_writer(io::stdout().lock(), &vulkan_adapters())?;
    Ok(())
}

fn vulkan_adapters() -> Vec<String> {
    // The names come from the same Vulkan API the emulator uses to select a physical device.
    unsafe {
        let Ok(entry) = ash::Entry::load() else {
            return vec![];
        };
        let Ok(instance) = entry.create_instance(&ash::vk::InstanceCreateInfo::default(), None)
        else {
            return vec![];
        };
        let mut names: Vec<_> = instance
            .enumerate_physical_devices()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|device| {
                let properties = instance.get_physical_device_properties(device);
                properties
                    .device_name_as_c_str()
                    .ok()
                    .map(|s| s.to_string_lossy().into_owned())
            })
            .collect();
        instance.destroy_instance(None);
        names.sort();
        names.dedup();
        names
    }
}

#[derive(Default)]
pub(super) struct AdapterList {
    pub(super) names: Vec<String>,
    pending: Option<(Child, Instant)>,
    error: bool,
}

impl AdapterList {
    fn request(&mut self) {
        if self.pending.is_some() || !self.names.is_empty() {
            return;
        }
        let exe = crate::update::program();
        #[cfg(test)]
        let exe = std::env::var_os("RUSTEMUDROID_TEST_EXE").map_or(exe, |path| Ok(path.into()));
        let child = exe.and_then(|path| {
            let mut cmd = Command::new(path);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
            }
            cmd.arg("gpu-inventory")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
        });
        self.error = child.is_err();
        self.pending = child.ok().map(|child| (child, Instant::now()));
    }

    pub(super) fn poll(&mut self, ctx: &egui::Context) {
        let Some((child, start)) = &mut self.pending else {
            return;
        };
        match child.try_wait() {
            Ok(None) if start.elapsed() < Duration::from_secs(8) => {
                ctx.request_repaint_after(Duration::from_millis(50));
                return;
            }
            Ok(Some(status)) if status.success() => {
                let result = child
                    .stdout
                    .take()
                    .and_then(|out| serde_json::from_reader(out).ok());
                self.error = result.is_none();
                self.names = result.unwrap_or_default();
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                self.error = true;
            }
        }
        self.pending = None;
    }
}

impl Drop for AdapterList {
    fn drop(&mut self) {
        if let Some((mut child, _)) = self.pending.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// The computer's audio outputs, listed off the UI thread when Settings opens.
#[derive(Default)]
pub(super) struct AudioOutputList {
    inventory: Option<crate::audio_output::Inventory>,
    pending: Option<std::sync::mpsc::Receiver<Result<crate::audio_output::Inventory, String>>>,
    error: bool,
}

impl AudioOutputList {
    fn request(&mut self, locale: Locale) {
        if self.pending.is_some() {
            return;
        }
        // Listed again on every open: devices come and go.
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(crate::audio_output::inventory(locale));
        });
        self.pending = Some(receiver);
    }

    pub(super) fn poll(&mut self, ctx: &egui::Context) {
        let Some(pending) = &self.pending else {
            return;
        };
        match pending.try_recv() {
            Ok(result) => {
                self.error = result.is_err();
                self.inventory = result.ok().or(self.inventory.take());
                self.pending = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(50));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.error = true;
                self.pending = None;
            }
        }
    }
}

fn system_default_label(
    inventory: Option<&crate::audio_output::Inventory>,
    locale: Locale,
) -> String {
    let label = locale.pick(
        "Padrão do sistema",
        "System default",
        "Predeterminada del sistema",
    );
    match inventory.and_then(|inventory| inventory.default_device()) {
        Some(device) => format!("{label} · {}", device.name),
        None => label.into(),
    }
}

/// The label of the saved choice, and whether it is a device not present now.
fn audio_output_label(
    hardware: &Hardware,
    inventory: Option<&crate::audio_output::Inventory>,
    locale: Locale,
) -> (String, bool) {
    if hardware.audio_output.is_empty() {
        return (system_default_label(inventory, locale), false);
    }
    if let Some(device) = inventory.and_then(|inventory| inventory.find(&hardware.audio_output)) {
        return (device.name.clone(), false);
    }
    let name = if hardware.audio_output_name.is_empty() {
        &hardware.audio_output
    } else {
        &hardware.audio_output_name
    };
    match inventory {
        Some(_) => (
            format!(
                "{name} ({})",
                locale.pick("não conectada", "not connected", "no conectada")
            ),
            true,
        ),
        None => (name.clone(), false),
    }
}

/// What the selector says below the list about the selected entry.
#[derive(Clone, Copy)]
struct AudioRoute {
    /// "System default" is selected.
    default: bool,
    /// The selected device is not connected now.
    missing: bool,
    /// A chosen device is played by the RustEmuDroid window (Windows).
    client_player: bool,
    /// The engine under the panel plays sound at all (`-no-window` does not).
    engine_sound: bool,
}

fn audio_output_hint(route: AudioRoute, locale: Locale) -> &'static str {
    // Every entry plays through the engine, except a connected device that
    // the window plays itself.
    let through_engine = route.default || route.missing || !route.client_player;
    if through_engine && !route.engine_sound {
        // No promise where the engine is started without sound.
        locale.pick(
            "Aqui o motor roda no modo sem janela (-no-window), que não reproduz som: com esta escolha o Android fica sem som. Ela passa a valer quando o motor tiver som.",
            "Here the engine runs in its windowless mode (-no-window), which plays no sound: with this choice Android stays silent. It applies once the engine has sound.",
            "Aquí el motor se ejecuta en su modo sin ventana (-no-window), que no reproduce sonido: con esta elección Android se queda sin sonido. Se aplicará cuando el motor tenga sonido.",
        )
    } else if route.missing {
        locale.pick(
            "Enquanto esse dispositivo estiver desconectado, o Android usa a saída padrão do sistema.",
            "While this device is disconnected, Android uses the system default output.",
            "Mientras ese dispositivo esté desconectado, Android usa la salida predeterminada del sistema.",
        )
    } else if route.default {
        locale.pick(
            "Acompanha a saída padrão do sistema, também quando ela muda com o Android aberto.",
            "Follows the system default output, also when it changes while Android is open.",
            "Sigue la salida predeterminada del sistema, también cuando cambia con Android abierto.",
        )
    } else if route.client_player {
        locale.pick(
            "O RustEmuDroid reproduz o som do Android nesse dispositivo, com um pequeno atraso extra. Salve e reinicie o Android para aplicar.",
            "RustEmuDroid plays Android sound on this device, with a little extra delay. Save and restart Android to apply.",
            "RustEmuDroid reproduce el sonido de Android en ese dispositivo, con un pequeño retraso adicional. Guarda y reinicia Android para aplicar el cambio.",
        )
    } else {
        locale.pick(
            "O motor envia o som do Android para esse dispositivo. Salve e reinicie o Android para aplicar.",
            "The engine sends Android sound to this device. Save and restart Android to apply.",
            "El motor envía el sonido de Android a ese dispositivo. Guarda y reinicia Android para aplicar el cambio.",
        )
    }
}

/// `session` is where the sound of the running Android is right now, when
/// the RustEmuDroid window plays it.
fn audio_output_section(
    ui: &mut egui::Ui,
    draft: &mut LaunchConfig,
    outputs: &AudioOutputList,
    session: Option<&str>,
    locale: Locale,
) {
    let inventory = outputs.inventory.as_ref();
    let (selected, missing) = audio_output_label(&draft.hardware, inventory, locale);
    theme::select(ui, "audio-output", &selected, |ui| {
        if ui
            .selectable_label(
                draft.hardware.audio_output.is_empty(),
                system_default_label(inventory, locale),
            )
            .clicked()
        {
            draft.hardware.audio_output.clear();
            draft.hardware.audio_output_name.clear();
        }
        if missing {
            let _ = ui.selectable_label(true, &selected);
        }
        for device in inventory
            .map(|inventory| inventory.devices.as_slice())
            .unwrap_or_default()
        {
            if ui
                .selectable_label(draft.hardware.audio_output == device.id, &device.name)
                .clicked()
            {
                draft.hardware.audio_output = device.id.clone();
                draft.hardware.audio_output_name = device.name.clone();
            }
        }
    });
    if outputs.pending.is_some() {
        ui.weak(locale.pick(
            "Consultando saídas de áudio…",
            "Searching for audio outputs…",
            "Buscando salidas de audio…",
        ));
    } else if outputs.error {
        ui.weak(locale.pick(
            "Consulta às saídas de áudio indisponível. O padrão do sistema continua disponível.",
            "Audio output detection failed. The system default is still available.",
            "No se han detectado las salidas de audio. La predeterminada del sistema sigue disponible.",
        ));
    }
    let route = AudioRoute {
        default: draft.hardware.audio_output.is_empty(),
        missing,
        client_player: cfg!(windows),
        // How the panel really starts the engine, not the system's name.
        engine_sound: crate::android::panel_engine_plays_sound(),
    };
    theme::label(ui, audio_output_hint(route, locale));
    if let Some(session) = session {
        theme::label(ui, session);
    }
}

fn camera_label(camera: Camera, locale: Locale) -> &'static str {
    match camera {
        Camera::Profile => locale.pick(
            "Padrão da imagem Android",
            "Android image default",
            "Predeterminada de la imagen Android",
        ),
        Camera::EmulatedFront => locale.pick(
            "Câmera frontal simulada",
            "Simulated front camera",
            "Cámara frontal simulada",
        ),
        Camera::WebcamFront => locale.pick(
            "Webcam do computador · frontal",
            "Host webcam · front",
            "Cámara web del equipo · frontal",
        ),
        Camera::WebcamBack => locale.pick(
            "Webcam do computador · traseira",
            "Host webcam · rear",
            "Cámara web del equipo · trasera",
        ),
    }
}

pub(super) fn current_monitor_rate(frame: Option<&eframe::Frame>) -> Option<u16> {
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows_sys::Win32::Graphics::Gdi::{
            DEVMODEW, DM_DISPLAYFREQUENCY, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW,
            GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFOEXW, MonitorFromWindow,
        };
        let RawWindowHandle::Win32(window) = frame?.window_handle().ok()?.as_raw() else {
            return None;
        };
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        let mut mode = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        unsafe {
            let monitor = MonitorFromWindow(window.hwnd.get() as _, MONITOR_DEFAULTTONEAREST);
            if monitor.is_null()
                || GetMonitorInfoW(monitor, &mut info.monitorInfo) == 0
                || EnumDisplaySettingsW(info.szDevice.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode)
                    == 0
            {
                return None;
            }
        }
        u16::try_from(mode.dmDisplayFrequency)
            .ok()
            .filter(|&hz| hz > 1 && mode.dmFields & DM_DISPLAYFREQUENCY != 0)
    }
    #[cfg(not(windows))]
    {
        let _ = frame;
        None
    }
}

#[derive(Default)]
pub(super) struct ProfileImages {
    sdk: Option<String>,
    original: Option<String>,
    portable_original: Option<PathBuf>,
    missing_original: bool,
    original_state: PathBuf,
    google_state: PathBuf,
    google: PathBuf,
    play_ready: bool,
    /// The optional Android 11 image: its profile folder, image folder and
    /// whether the image is installed.
    android11_state: PathBuf,
    android11: PathBuf,
    android11_ready: bool,
    /// The Android API level of the profile last asked about, by its folder
    /// and image (`api_level`).
    api_level: Option<((String, String), Option<u16>)>,
    has_berberis_image: bool,
    uma_vulkan_google_image: bool,
    uma_vulkan_google_profile: bool,
    uma_vulkan_original_profile: bool,
}

impl ProfileImages {
    /// The name of the profile in `state`, as its card in Settings shows it.
    pub(super) fn profile_title(&self, state: &str, locale: Locale) -> String {
        let state = Path::new(state.trim());
        let name = if state == self.google_state {
            "Android 17".to_owned()
        } else if state == self.android11_state {
            "Android 11".to_owned()
        } else if state == self.original_state {
            "Original".to_owned()
        } else {
            state
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        format!("{}: {name}", locale.pick("Perfil", "Profile", "Perfil"))
    }

    /// The profile folder and image that choosing the Android 11 card saves,
    /// when its image is installed.
    pub(super) fn android11_profile(&self) -> Option<(String, String)> {
        self.android11_ready.then(|| {
            let image = if self.android11_state.join("avd/RustEmuDroid.ini").is_file() {
                String::new()
            } else {
                self.android11.display().to_string()
            };
            (self.android11_state.display().to_string(), image)
        })
    }

    /// The Android API level of a profile (folder and image as saved). Read
    /// once per profile, not on every frame.
    fn api_level(&mut self, state: &str, image: &str) -> Option<u16> {
        let key = (state.trim().to_owned(), image.trim().to_owned());
        if let Some((cached, level)) = &self.api_level
            && *cached == key
        {
            return *level;
        }
        let level = crate::android::profile_api_level(
            Path::new(&key.0),
            (!key.1.is_empty()).then(|| Path::new(&key.1)),
        );
        self.api_level = Some((key, level));
        level
    }

    fn supports_uma_vulkan(&self, draft: &LaunchConfig, base: &Path, google: &Path) -> bool {
        if !cfg!(windows) || !uma_vulkan_adapter(draft.gpu, &draft.hardware.adapter) {
            return false;
        }
        let state = Path::new(draft.state.trim());
        if state.as_os_str().is_empty() {
            return false;
        }
        let image = draft.image.trim();
        if !image.is_empty() {
            return self.uma_vulkan_google_image
                && std::path::absolute(image).is_ok_and(|path| path == self.google);
        }
        (state == google && self.uma_vulkan_google_profile)
            || (state == base && self.uma_vulkan_original_profile)
    }

    pub(super) fn refresh(&mut self, sdk_path: &str, base: &Path) {
        let explicit_sdk = sdk_path.trim();
        let sdk = Sdk::find((!explicit_sdk.is_empty()).then(|| explicit_sdk.into())).ok();
        let managed = sdk
            .as_ref()
            .filter(|sdk| super::runtime_setup::managed(sdk));
        let selected_state = |choice| {
            let [primary, fallback] = super::runtime_setup::profile_dirs(base, choice);
            if let Some(sdk) = managed {
                let requested = super::runtime_setup::image_path(&sdk.root, choice.package());
                if Profile::new(fallback.clone())
                    .system_dir(sdk)
                    .ok()
                    .and_then(|p| p.canonicalize().ok())
                    .is_some_and(|p| {
                        requested
                            .canonicalize()
                            .is_ok_and(|requested| p == requested)
                    })
                {
                    return fallback;
                }
            }
            primary
        };
        self.original_state = selected_state(crate::runtime_install::ImageChoice::Original);
        self.google_state = selected_state(crate::runtime_install::ImageChoice::GooglePlay);
        let base = &self.original_state;
        let original_dir = sdk
            .as_ref()
            .and_then(|sdk| Profile::new(base.into()).system_dir(sdk).ok())
            .or_else(|| sdk.as_ref().and_then(default_standalone_image));
        self.portable_original = managed
            .map(|sdk| {
                super::runtime_setup::image_path(&sdk.root, super::runtime_setup::ORIGINAL_ID)
            })
            .filter(|path| path.join("system.img").is_file());
        self.missing_original = managed.is_some()
            && self.portable_original.is_none()
            && !base.join("avd/RustEmuDroid.ini").is_file();
        self.has_berberis_image = original_dir
            .as_deref()
            .is_some_and(crate::android::is_standalone_image);
        self.original = fs::read_to_string(base.join("avd/RustEmuDroid.ini"))
            .ok()
            .and_then(|ini| {
                ini.lines()
                    .find_map(|l| l.trim().strip_prefix("target=android-").map(str::to_owned))
            })
            .map(|api| match api.as_str() {
                "36" => "Android 16 · API 36".into(),
                _ => format!("API {api}"),
            });
        self.google = super::runtime_setup::image_path(
            sdk.as_ref()
                .map_or(Path::new(sdk_path), |sdk| sdk.root.as_path()),
            super::runtime_setup::GOOGLE_ID,
        );
        self.play_ready = self.google.join("system.img").is_file();
        self.android11_state = selected_state(crate::runtime_install::ImageChoice::Android11);
        self.android11 = super::runtime_setup::image_path(
            sdk.as_ref()
                .map_or(Path::new(sdk_path), |sdk| sdk.root.as_path()),
            super::runtime_setup::ANDROID11_ID,
        );
        self.android11_ready = self.android11.join("system.img").is_file();
        self.api_level = None;
        self.uma_vulkan_google_image = false;
        self.uma_vulkan_google_profile = false;
        self.uma_vulkan_original_profile = false;
        if cfg!(windows)
            && let Some(sdk) = &sdk
        {
            self.uma_vulkan_google_image = uma_vulkan_sdk_image(sdk, &self.google);
            let profile_supports_uma_vulkan = |state: &Path| {
                if state.join("avd/RustEmuDroid.ini").is_file() {
                    Profile::new(state.into())
                        .system_dir(sdk)
                        .ok()
                        .is_some_and(|dir| uma_vulkan_sdk_image(sdk, &dir))
                } else {
                    self.uma_vulkan_google_image
                }
            };
            self.uma_vulkan_google_profile = profile_supports_uma_vulkan(&self.google_state);
            self.uma_vulkan_original_profile = profile_supports_uma_vulkan(base);
        }
        self.sdk = Some(sdk_path.to_owned());
    }
}

#[cfg(windows)]
fn vulkan_cache_runtime_picker(
    ui: &mut egui::Ui,
    frame: Option<&eframe::Frame>,
    draft: &mut LaunchConfig,
    locale: Locale,
) {
    theme::label(
        ui,
        locale.pick(
            "Selecione a pasta sdk do motor preparado ou a pasta que a contém. A escolha vale só para este perfil e mantém a imagem Android e os dados.",
            "Select the prepared engine’s sdk folder or its parent. The choice applies to this profile and keeps its Android image and data.",
            "Selecciona la carpeta sdk del motor preparado o la carpeta que la contiene. El cambio se aplica a este perfil y conserva la imagen y los datos de Android.",
        ),
    );
    if let Some(path) = draft.vulkan_cache_runtime() {
        let path = path.to_string_lossy();
        ui.add(egui::Label::new(path.as_ref()).truncate())
            .on_hover_text(path.as_ref());
    } else {
        ui.weak(locale.pick("Motor padrão", "Default engine", "Motor predeterminado"));
    }
    ui.add_enabled_ui(draft.profile_key().is_some(), |ui| {
        ui.horizontal_wrapped(|ui| {
            let choose = locale.pick(
                "Escolher pasta do motor…",
                "Choose runtime folder…",
                "Elegir carpeta del motor…",
            );
            if ui.add(theme::button(choose)).clicked() {
                let mut dialog = rfd::FileDialog::new().set_title(choose);
                if let Some(frame) = frame {
                    dialog = dialog.set_parent(frame);
                }
                if let Some(path) = draft.vulkan_cache_runtime() {
                    dialog = dialog.set_directory(path);
                }
                if let Some(path) = dialog.pick_folder() {
                    draft.set_vulkan_cache_runtime(Some(path));
                }
            }
            if ui
                .add_enabled(
                    draft.vulkan_cache_runtime().is_some(),
                    theme::button(locale.pick(
                        "Voltar ao motor padrão",
                        "Use default engine",
                        "Volver al motor predeterminado",
                    )),
                )
                .clicked()
            {
                draft.set_vulkan_cache_runtime(None);
            }
        });
    });
}

/// Settings → Games → Game profiles: the card, the game in front, and a switch per
/// game of the table. True when its link to Help was clicked.
fn game_profiles_section(
    ui: &mut egui::Ui,
    draft: &mut LaunchConfig,
    catalog: &crate::game_profiles::Catalog,
    runtime: Option<&super::game_profiles::GameRuntime>,
    locale: Locale,
) -> bool {
    use crate::game_profiles::Origin;
    theme::label(ui, locale.pick(
        "Ajustes que o emulador aplica sozinho a alguns jogos, pelo nome do pacote Android. Desligue um jogo para usar os padrões. A escolha do driver OpenGL ES vale no próximo início do Android.",
        "Settings the emulator applies by itself to some games, by Android package name. Switch a game off to keep the defaults. The OpenGL ES driver choice applies the next time Android starts.",
        "Ajustes que el emulador aplica por sí solo a algunos juegos, por el nombre del paquete Android. Desactiva un juego para mantener los valores predeterminados. La elección del controlador OpenGL ES se aplica la próxima vez que se inicie Android.",
    ));
    let help = ui
        .link(locale.pick(
            "Como isso funciona?",
            "How does this work?",
            "¿Cómo funciona esto?",
        ))
        .on_hover_text(crate::toolbar::Tool::Help.label(locale))
        .clicked();
    let card = runtime.and_then(super::game_profiles::GameRuntime::card);
    if let Some((class, name)) = card {
        ui.weak(format!(
            "{}: {} ({})",
            locale.pick(
                "Placa de vídeo do Android",
                "Android's graphics card",
                "Tarjeta gráfica de Android"
            ),
            name.unwrap_or("?"),
            class.label(locale)
        ));
        match runtime.and_then(super::game_profiles::GameRuntime::front) {
            Some(package) => ui.label(
                RichText::new(format!(
                    "{}: {package}",
                    locale.pick(
                        "Perfil ativo agora",
                        "Active profile now",
                        "Perfil activo ahora"
                    )
                ))
                .color(super::MINT),
            ),
            None => ui.weak(locale.pick(
                "Nenhum jogo com perfil está em primeiro plano.",
                "No game with a profile is in front.",
                "Ningún juego con perfil está en primer plano.",
            )),
        };
    }
    let mut packages: Vec<&str> = Vec::new();
    for entry in catalog.entries() {
        if !packages.contains(&entry.package.as_str()) {
            packages.push(&entry.package);
        }
    }
    if packages.is_empty() {
        ui.weak(locale.pick(
            "Perfis de jogos desligados (RUSTEMUDROID_GAME_PROFILES).",
            "Game profiles are off (RUSTEMUDROID_GAME_PROFILES).",
            "Perfiles de juegos desactivados (RUSTEMUDROID_GAME_PROFILES).",
        ));
    }
    let active = card.map(|(class, _)| class);
    for package in packages {
        let mut on = !draft.game_profiles_off.contains(package);
        let in_use = runtime.and_then(super::game_profiles::GameRuntime::front) == Some(package);
        let label = if in_use {
            RichText::new(package).monospace().color(super::MINT)
        } else {
            RichText::new(package).monospace()
        };
        let switched = ui
            .horizontal(|ui| {
                let switched = theme::switch(ui, &mut on, package).changed();
                ui.label(label);
                switched
            })
            .inner;
        if switched {
            if on {
                draft.game_profiles_off.remove(package);
            } else {
                draft.game_profiles_off.insert(package.to_owned());
            }
        }
        for entry in catalog
            .entries()
            .iter()
            .filter(|entry| entry.package == package)
        {
            let origin = match entry.origin {
                Origin::BuiltIn => locale.pick("embutido", "built in", "integrado"),
                Origin::User => locale.pick("seu arquivo", "your file", "tu archivo"),
            };
            let applies = active.is_some_and(|class| {
                catalog
                    .entry_for(package, class)
                    .is_some_and(|chosen| chosen == entry)
            });
            let text = format!(
                "{} · {origin}: {}",
                entry.card.label(locale),
                entry.settings.describe(locale).join(" · ")
            );
            ui.indent(
                ("game-profile", package, format!("{:?}", entry.card)),
                |ui| {
                    if applies {
                        ui.label(RichText::new(text).small());
                    } else {
                        ui.label(RichText::new(text).small().color(super::MUTED));
                    }
                },
            );
        }
    }
    if let Some(path) = &catalog.overrides {
        ui.weak(format!(
            "{}: {}",
            locale.pick("Seus perfis", "Your own profiles", "Tus perfiles"),
            path.display()
        ));
    }
    for problem in &catalog.problems {
        ui.colored_label(super::ERROR, problem);
    }
    help
}

/// Main label and hover text. Technical names stay in the hover text.
#[cfg(windows)]
fn tuning_text(tuning: crate::android::Tuning, locale: Locale) -> (&'static str, &'static str) {
    use crate::android::Tuning;
    match tuning {
        // One switch for the three CPU virtualization gates.
        Tuning::ClockSync | Tuning::LapicFastpath | Tuning::KvmPvEoi => (
            locale.pick(
                "Ajustes de virtualização do processador",
                "CPU virtualization tuning",
                "Ajustes de virtualización del procesador",
            ),
            locale.pick(
                "Reduz as pausas da máquina virtual: o relógio do Android usa o contador do processador (RUSTEMUDROID_QA_WHPX_SYNC_TSC=1), os acessos ao APIC usam um caminho rápido (RUSTEMUDROID_QA_LAPIC_FASTPATH=1) e o fim de interrupção é paravirtualizado (RUSTEMUDROID_QA_KVM_PV_EOI=1). Com este último, o Android identifica o hipervisor como KVM. Se o motor oferecer, o controlador de interrupções (APIC) passa a ser emulado pelo próprio Windows (RUSTEMUDROID_QA_WHPX_APIC=hv); nesse modo o caminho rápido do APIC e o fim de interrupção paravirtualizado não se aplicam e o Android não vê KVM. Se este computador não permitir, o motor volta ao APIC do modo usuário com os dois ajustes anteriores. Cada item pode ser desligado no arquivo de preferências.",
                "Reduces virtual machine exits: Android’s clock uses the processor’s counter (RUSTEMUDROID_QA_WHPX_SYNC_TSC=1), APIC accesses take a fast path (RUSTEMUDROID_QA_LAPIC_FASTPATH=1) and end of interrupt is paravirtualized (RUSTEMUDROID_QA_KVM_PV_EOI=1). With the last one, Android identifies its hypervisor as KVM. When the engine offers it, the interrupt controller (APIC) is emulated by Windows itself (RUSTEMUDROID_QA_WHPX_APIC=hv); in that mode the fast APIC path and paravirtualized end of interrupt do not apply and Android does not see KVM. If this computer does not allow it, the engine falls back to the user-mode APIC with the two previous settings. Each item can be turned off in the preferences file.",
                "Reduce las salidas de la máquina virtual: el reloj de Android usa el contador del procesador (RUSTEMUDROID_QA_WHPX_SYNC_TSC=1), los accesos al APIC usan una ruta rápida (RUSTEMUDROID_QA_LAPIC_FASTPATH=1) y el fin de interrupción está paravirtualizado (RUSTEMUDROID_QA_KVM_PV_EOI=1). Con este último, Android identifica el hipervisor como KVM. Si el motor lo ofrece, el controlador de interrupciones (APIC) lo emula el propio Windows (RUSTEMUDROID_QA_WHPX_APIC=hv); en ese modo la ruta rápida del APIC y el fin de interrupción paravirtualizado no se aplican y Android no ve KVM. Si este equipo no lo permite, el motor vuelve al APIC del modo usuario con los dos ajustes anteriores. Cada elemento se puede desactivar en el archivo de preferencias.",
            ),
        ),
        Tuning::VulkanMemoryCache => (
            locale.pick(
                "Memória Vulkan com cache",
                "Cached Vulkan memory",
                "Memoria Vulkan con caché",
            ),
            locale.pick(
                "Os jogos escrevem na memória gráfica por um caminho com cache, inclusive na memória da GPU quando o motor permite. Variáveis do motor: RUSTEMUDROID_QA_VULKAN_CACHED_HOST=1 e RUSTEMUDROID_QA_VULKAN_CACHED_DEVICE_LOCAL=2.",
                "Games write graphics memory through a cached path, including GPU memory when the engine supports it. Engine variables: RUSTEMUDROID_QA_VULKAN_CACHED_HOST=1 and RUSTEMUDROID_QA_VULKAN_CACHED_DEVICE_LOCAL=2.",
                "Los juegos escriben en la memoria gráfica por una ruta con caché, incluida la memoria de la GPU cuando el motor lo permite. Variables del motor: RUSTEMUDROID_QA_VULKAN_CACHED_HOST=1 y RUSTEMUDROID_QA_VULKAN_CACHED_DEVICE_LOCAL=2.",
            ),
        ),
        Tuning::AsgTransport => (
            locale.pick(
                "Comandos gráficos por memória compartilhada",
                "Graphics commands through shared memory",
                "Comandos gráficos por memoria compartida",
            ),
            locale.pick(
                "Os comandos gráficos passam por um anel de memória compartilhada e o motor aguarda novos comandos por 3 ms (3000 µs) antes de pausar, o que ocupa cerca de um núcleo extra do processador enquanto um jogo roda. Grava hw.gltransport=asg no config.ini do perfil; ao desligar, o valor anterior é restaurado. Variável do motor: RUSTEMUDROID_QA_ASG_SPIN_US=3000.",
                "Graphics commands go through a shared-memory ring, and the engine waits 3 ms (3000 µs) for new commands before pausing, which keeps about one extra processor core busy while a game runs. Writes hw.gltransport=asg to the profile’s config.ini; turning it off restores the previous value. Engine variable: RUSTEMUDROID_QA_ASG_SPIN_US=3000.",
                "Los comandos gráficos pasan por un anillo de memoria compartida y el motor espera 3 ms (3000 µs) nuevos comandos antes de pausar, lo que ocupa aproximadamente un núcleo adicional del procesador mientras se ejecuta un juego. Escribe hw.gltransport=asg en el config.ini del perfil; al desactivarlo se restaura el valor anterior. Variable del motor: RUSTEMUDROID_QA_ASG_SPIN_US=3000.",
            ),
        ),
        Tuning::VulkanComposition => (
            locale.pick(
                "Compor a tela com Vulkan",
                "Compose the screen with Vulkan",
                "Componer la pantalla con Vulkan",
            ),
            locale.pick(
                "O computador compõe a tela do Android com Vulkan e o Android usa ANGLE para OpenGL ES. Recurso do emulador: VulkanNativeSwapchain.",
                "The computer composes Android’s screen with Vulkan, and Android uses ANGLE for OpenGL ES. Emulator feature: VulkanNativeSwapchain.",
                "El equipo compone la pantalla de Android con Vulkan y Android usa ANGLE para OpenGL ES. Función del emulador: VulkanNativeSwapchain.",
            ),
        ),
        Tuning::DedicatedVcpuCores => (
            locale.pick(
                "Núcleos dedicados para o Android",
                "Dedicated cores for Android",
                "Núcleos dedicados para Android",
            ),
            locale.pick(
                "Cada processador virtual do Android recebe um dos últimos núcleos físicos, nunca o núcleo 0, onde o Windows concentra interrupções. As demais tarefas do motor usam os outros núcleos. Variável do motor: RUSTEMUDROID_QA_VCPU_PLACEMENT=sets-high.",
                "Each Android virtual processor gets one of the last physical cores, never core 0, where Windows concentrates interrupts. The engine’s other tasks use the remaining cores. Engine variable: RUSTEMUDROID_QA_VCPU_PLACEMENT=sets-high.",
                "Cada procesador virtual de Android recibe uno de los últimos núcleos físicos, nunca el núcleo 0, donde Windows concentra las interrupciones. Las demás tareas del motor usan los otros núcleos. Variable del motor: RUSTEMUDROID_QA_VCPU_PLACEMENT=sets-high.",
            ),
        ),
        Tuning::GuestKernelParameters => (
            locale.pick(
                "Reduzir proteções do kernel do Android",
                "Reduce Android kernel protections",
                "Reducir las protecciones del kernel de Android",
            ),
            locale.pick(
                "Grava kernel.parameters=mitigations=off init_on_alloc=0 transparent_hugepage=always no config.ini do perfil. Se o perfil já tiver kernel.parameters próprio, os valores dele são mantidos e estes são acrescentados. Ao desligar, a linha original é restaurada.",
                "Writes kernel.parameters=mitigations=off init_on_alloc=0 transparent_hugepage=always to the profile’s config.ini. If the profile already has its own kernel.parameters, its values are kept and these are appended. Turning it off restores the original line.",
                "Escribe kernel.parameters=mitigations=off init_on_alloc=0 transparent_hugepage=always en el config.ini del perfil. Si el perfil ya tiene su propio kernel.parameters, se conservan sus valores y se añaden estos. Al desactivarlo se restaura la línea original.",
            ),
        ),
    }
}

/// Host setting, independent of the engine manifest.
#[cfg(windows)]
fn performance_power_toggle(ui: &mut egui::Ui, draft: &mut LaunchConfig, locale: Locale) {
    let mut enabled = draft.performance_power();
    let changed = ui
        .add_enabled_ui(draft.profile_key().is_some(), |ui| {
            theme::toggle_row(
                ui,
                &mut enabled,
                locale.pick(
                    "Modo de energia de melhor desempenho do Windows enquanto o Android estiver aberto",
                    "Windows best performance power mode while Android runs",
                    "Modo de energía de máximo rendimiento de Windows mientras Android esté abierto",
                ),
                Some(locale.pick(
                    "Restaura o modo anterior ao fechar e não é usado na bateria. Aumenta o consumo de energia e o ruído dos ventiladores enquanto o Android estiver aberto.",
                    "Restores the previous mode when Android closes and is not used on battery power. Raises power use and fan noise while Android runs.",
                    "Restaura el modo anterior al cerrar y no se usa con batería. Aumenta el consumo de energía y el ruido de los ventiladores mientras Android esté abierto.",
                )),
            )
        })
        .inner
        .on_hover_text(locale.pick(
            "Ativa o modo de energia \"Melhor desempenho\" do Windows ao iniciar o Android e restaura o anterior ao fechar. O plano de energia não muda. Não é usado na bateria.",
            "Turns on the Windows \"Best performance\" power mode when Android starts and restores the previous mode when it closes. The power plan is not changed. Not used on battery power.",
            "Activa el modo de energía \"Máximo rendimiento\" de Windows al iniciar Android y restaura el anterior al cerrarlo. El plan de energía no cambia. No se usa con batería.",
        ))
        .changed();
    if changed {
        draft.set_performance_power(enabled);
    }
}

#[cfg(windows)]
fn performance_engine_picker(
    ui: &mut egui::Ui,
    frame: Option<&eframe::Frame>,
    draft: &mut LaunchConfig,
    locale: Locale,
) {
    use crate::android::{
        Capability, Tuning, avd_vcpus, manifest_capabilities, manifest_modified, physical_cores,
        placement_fits,
    };
    theme::label(
        ui,
        locale.pick(
            "Selecione a pasta do motor com rustemudroid-engine.json ou a subpasta sdk. Os arquivos do motor são conferidos a cada início e, se algo não conferir, o Android inicia com o motor padrão. A escolha vale só para este perfil e mantém a imagem Android e os dados.",
            "Select the engine folder containing rustemudroid-engine.json or its sdk subfolder. The engine files are checked at every start, and Android starts with the default engine if anything does not match. The choice applies to this profile and keeps its Android image and data.",
            "Selecciona la carpeta del motor con rustemudroid-engine.json o su subcarpeta sdk. Los archivos del motor se comprueban en cada inicio y, si algo no coincide, Android se inicia con el motor predeterminado. El cambio se aplica a este perfil y conserva la imagen y los datos de Android.",
        ),
    );
    let selected = draft.performance_engine().map(|engine| engine.path.clone());
    if let Some(path) = &selected {
        let path = path.to_string_lossy();
        ui.add(egui::Label::new(path.as_ref()).truncate())
            .on_hover_text(path.as_ref());
    } else {
        ui.weak(locale.pick(
            "Nenhum motor de desempenho",
            "No performance engine",
            "Ningún motor de rendimiento",
        ));
    }
    ui.add_enabled_ui(draft.profile_key().is_some(), |ui| {
        ui.horizontal_wrapped(|ui| {
            let choose = locale.pick(
                "Escolher motor de desempenho…",
                "Choose performance engine…",
                "Elegir motor de rendimiento…",
            );
            if ui.add(theme::button(choose)).clicked() {
                let mut dialog = rfd::FileDialog::new().set_title(choose);
                if let Some(frame) = frame {
                    dialog = dialog.set_parent(frame);
                }
                if let Some(path) = &selected {
                    dialog = dialog.set_directory(path);
                }
                if let Some(path) = dialog.pick_folder() {
                    draft.set_performance_engine(Some(path));
                }
            }
            if ui
                .add_enabled(
                    selected.is_some(),
                    theme::button(locale.pick(
                        "Remover motor de desempenho",
                        "Remove performance engine",
                        "Quitar el motor de rendimiento",
                    )),
                )
                .clicked()
            {
                draft.set_performance_engine(None);
            }
        });
    });
    let Some(path) = draft.performance_engine().map(|engine| engine.path.clone()) else {
        return;
    };
    // Read the manifest and the host's cores once per folder, profile and change.
    #[derive(Clone)]
    struct Cached {
        path: PathBuf,
        state: String,
        modified: Option<std::time::SystemTime>,
        capabilities: Option<Vec<Capability>>,
        cores: Option<usize>,
        vcpus: usize,
    }
    let id = egui::Id::new("performance-engine-capabilities");
    let modified = manifest_modified(&path);
    let cached = match ui.data_mut(|data| data.get_temp::<Cached>(id)) {
        Some(cached)
            if cached.path == path
                && cached.state == draft.state
                && cached.modified == modified =>
        {
            cached
        }
        _ => {
            let cached = Cached {
                capabilities: manifest_capabilities(&path),
                path,
                state: draft.state.clone(),
                modified,
                cores: physical_cores(),
                vcpus: avd_vcpus(&Path::new(draft.state.trim()).join("avd/RustEmuDroid.avd")),
            };
            ui.data_mut(|data| data.insert_temp(id, cached.clone()));
            cached
        }
    };
    let fits = placement_fits(cached.cores, cached.vcpus);
    let capabilities = cached.capabilities;
    let warning = ui.visuals().warn_fg_color;
    let Some(capabilities) = capabilities else {
        ui.colored_label(
            warning,
            locale.pick(
                "O manifesto do motor não foi encontrado ou é inválido. O Android vai iniciar com o motor padrão.",
                "The engine manifest is missing or invalid. Android will start with the default engine.",
                "No se ha encontrado el manifiesto del motor o no es válido. Android se iniciará con el motor predeterminado.",
            ),
        );
        return;
    };
    let Some(options) = draft.performance_options_mut() else {
        return;
    };
    let mut offered = false;
    let listed = |tuning: Tuning| capabilities.contains(&tuning.capability());
    for tuning in Tuning::ALL {
        if matches!(tuning, Tuning::LapicFastpath | Tuning::KvmPvEoi) {
            continue; // shown with ClockSync
        }
        if tuning == Tuning::ClockSync {
            let group: Vec<_> = Tuning::CPU_VIRTUALIZATION
                .into_iter()
                .filter(|tuning| listed(*tuning))
                .collect();
            if group.is_empty() {
                continue;
            }
            offered = true;
            let (label, help) = tuning_text(tuning, locale);
            let mut enabled = group.iter().all(|tuning| tuning.enabled(options));
            if theme::toggle_row(ui, &mut enabled, label, None)
                .on_hover_text(help)
                .changed()
            {
                for tuning in Tuning::CPU_VIRTUALIZATION {
                    *tuning.enabled_mut(options) = enabled;
                }
            }
            continue;
        }
        if !listed(tuning) {
            continue;
        }
        offered = true;
        let (label, help) = tuning_text(tuning, locale);
        if tuning == Tuning::DedicatedVcpuCores && !fits {
            ui.add_enabled_ui(false, |ui| theme::toggle_row(ui, &mut false, label, None))
                .inner
                .on_disabled_hover_text(help);
            ui.weak(format!(
                "{} {} · {}",
                locale.pick(
                    "Exige mais núcleos físicos que os processadores virtuais do perfil mais dois:",
                    "Needs more physical cores than the profile’s virtual processors plus two:",
                    "Requiere más núcleos físicos que los procesadores virtuales del perfil más dos:",
                ),
                cached
                    .cores
                    .map_or("?".to_owned(), |cores| cores.to_string()),
                cached.vcpus,
            ));
            continue;
        }
        theme::toggle_row(ui, tuning.enabled_mut(options), label, None).on_hover_text(help);
        if tuning == Tuning::GuestKernelParameters {
            ui.colored_label(
                warning,
                locale.pick(
                    "Atenção: desliga as proteções contra falhas do processador e a limpeza de memória dentro do Android. Um app malicioso no Android fica mais perigoso. Use só em um perfil dedicado a jogos.",
                    "Warning: turns off processor vulnerability mitigations and memory clearing inside Android. A malicious Android app becomes more dangerous. Use it only on a profile dedicated to games.",
                    "Atención: desactiva las mitigaciones de vulnerabilidades del procesador y la limpieza de memoria dentro de Android. Una aplicación maliciosa de Android resulta más peligrosa. Úsalo solo en un perfil dedicado a juegos.",
                ),
            );
        }
    }
    if offered {
        theme::label(
            ui,
            locale.pick(
                "Depois do boot, a saída do launcher informa quais ajustes o motor confirmou.",
                "After startup, the launcher output lists the settings the engine confirmed.",
                "Tras el arranque, la salida del iniciador indica qué ajustes ha confirmado el motor.",
            ),
        );
    } else {
        ui.weak(locale.pick(
            "Este motor não oferece ajustes de desempenho.",
            "This engine offers no performance settings.",
            "Este motor no ofrece ajustes de rendimiento.",
        ));
    }
}
