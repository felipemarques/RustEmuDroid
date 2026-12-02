//! The categories of the Settings dialog and the options each one holds.
//!
//! Every option of `launcher.json` belongs to one category, listed in
//! [`Category::settings`]; the tests check that no saved key is left without
//! a page.

use super::Locale;

/// A page of the Settings dialog, in the order of its category list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(in crate::ui) enum Category {
    #[default]
    Display,
    Performance,
    Graphics,
    Device,
    Games,
    Audio,
    Shortcuts,
    Remote,
    System,
}

impl Category {
    pub(in crate::ui) const ALL: [Self; 9] = [
        Self::Display,
        Self::Performance,
        Self::Graphics,
        Self::Device,
        Self::Games,
        Self::Audio,
        Self::Shortcuts,
        Self::Remote,
        Self::System,
    ];

    pub(in crate::ui) fn label(self, l: Locale) -> &'static str {
        match self {
            Self::Display => l.pick("Exibição", "Display", "Pantalla"),
            Self::Performance => l.pick("Desempenho", "Performance", "Rendimiento"),
            Self::Graphics => l.pick("Gráficos", "Graphics", "Gráficos"),
            Self::Device => l.pick("Aparelho", "Device", "Dispositivo"),
            Self::Games => l.pick("Jogos", "Games", "Juegos"),
            Self::Audio => l.pick("Áudio", "Audio", "Audio"),
            Self::Shortcuts => l.pick("Atalhos", "Shortcuts", "Atajos"),
            Self::Remote => l.pick("Jogar remoto", "Remote play", "Juego remoto"),
            Self::System => l.pick("Sistema", "System", "Sistema"),
        }
    }

    /// The line under the page title.
    pub(in crate::ui) fn blurb(self, l: Locale) -> &'static str {
        match self {
            Self::Display => l.pick(
                "Resolução, taxa de atualização, contador de FPS, janela e cores.",
                "Resolution, refresh rate, FPS counter, window and colors.",
                "Resolución, frecuencia de actualización, contador de FPS, ventana y colores.",
            ),
            Self::Performance => l.pick(
                "Núcleos e memória desta instância, modo de energia e motor.",
                "This instance's cores and memory, power mode and engine.",
                "Núcleos y memoria de esta instancia, modo de energía y motor.",
            ),
            Self::Graphics => l.pick(
                "Como o Android desenha na sua placa de vídeo.",
                "How Android draws on your graphics card.",
                "Cómo dibuja Android en tu tarjeta gráfica.",
            ),
            Self::Device => l.pick(
                "Como o Android se apresenta aos jogos, e a câmera.",
                "How Android presents itself to games, and the camera.",
                "Cómo se presenta Android a los juegos, y la cámara.",
            ),
            Self::Games => l.pick(
                "Perfis de jogos, jogos ARM e apps de 32 bits.",
                "Game profiles, ARM games and 32-bit apps.",
                "Perfiles de juegos, juegos ARM y apps de 32 bits.",
            ),
            Self::Audio => l.pick(
                "Para onde vai o som do Android.",
                "Where Android's sound goes.",
                "Adónde va el sonido de Android.",
            ),
            Self::Shortcuts => l.pick(
                "Atalhos de teclado do RustEmuDroid.",
                "RustEmuDroid's keyboard shortcuts.",
                "Atajos de teclado de RustEmuDroid.",
            ),
            Self::Remote => l.pick(
                "Jogue pelo celular na rede de casa.",
                "Play from your phone on the home network.",
                "Juega desde el móvil en la red de casa.",
            ),
            Self::System => l.pick(
                "Idioma, perfil do Android, runtime e diagnóstico.",
                "Language, Android profile, runtime and diagnostics.",
                "Idioma, perfil de Android, entorno y diagnóstico.",
            ),
        }
    }

    /// The options of this page, in the order it shows them.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(in crate::ui) fn settings(self) -> &'static [Setting] {
        use Setting::*;
        match self {
            Self::Display => &[
                Resolution,
                RefreshRate,
                FpsCounter,
                FitVideo,
                AnimateMascot,
                PanelPicture,
                Look,
            ],
            Self::Performance => &[Cores, Memory, PowerMode, PerformanceEngine, VulkanCache],
            Self::Graphics => &[
                Rendering,
                VulkanAdapter,
                SharedVulkanMemory,
                GuestDrivers,
                Gles32,
            ],
            Self::Device => &[DeviceModel, Camera],
            Self::Games => &[GameProfiles, ArmTranslation, ThirtyTwoBitApps],
            Self::Audio => &[AudioOutput, Mute],
            Self::Shortcuts => &[ShortcutList],
            Self::Remote => &[RemotePlay],
            Self::System => &[
                Language,
                AndroidProfile,
                Folders,
                LauncherOutput,
                CheckBoot,
                AndroidSettings,
            ],
        }
    }

    /// Pages whose changes may wait for the next start of Android.
    pub(in crate::ui) fn applies_at_start(self) -> bool {
        matches!(
            self,
            Self::Display | Self::Performance | Self::Graphics | Self::Device | Self::Audio
        )
    }
}

/// An option of Settings, or an action it offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::ui) enum Setting {
    /// The instance's screen (its `config.ini`).
    Resolution,
    RefreshRate,
    FpsCounter,
    FitVideo,
    AnimateMascot,
    /// Windows.
    PanelPicture,
    /// Accent colour and corners, shared with Android Home.
    Look,
    /// The instance's processor cores and memory (its `config.ini`).
    Cores,
    Memory,
    /// Windows.
    PowerMode,
    /// Windows.
    PerformanceEngine,
    /// Windows.
    VulkanCache,
    Rendering,
    VulkanAdapter,
    /// Windows, integrated graphics, images that support it.
    SharedVulkanMemory,
    GuestDrivers,
    /// OpenGL ES 3.2 through ANGLE for the instance's apps.
    Gles32,
    DeviceModel,
    Camera,
    GameProfiles,
    /// The standalone engine's Android 16 image.
    ArmTranslation,
    /// Where apps with 32-bit code run: the Android 11 profile.
    ThirtyTwoBitApps,
    AudioOutput,
    /// The instance's sound options (`instances.json`).
    Mute,
    ShortcutList,
    RemotePlay,
    Language,
    AndroidProfile,
    /// Runtime folder, system image and profile folder.
    Folders,
    LauncherOutput,
    /// While Android is off.
    CheckBoot,
    /// While Android runs.
    AndroidSettings,
}

impl Setting {
    /// The `launcher.json` keys this option writes; `hardware.`, `remote.`
    /// and `look.` name the keys inside those objects.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(in crate::ui) fn keys(self) -> &'static [&'static str] {
        match self {
            Self::RefreshRate => &["hardware.refresh_rate"],
            Self::FpsCounter => &["show_fps", "android_fps"],
            Self::FitVideo => &["adaptive_video"],
            Self::AnimateMascot => &["animate_mascot"],
            Self::PanelPicture => &["panel"],
            Self::Look => &["look.accent", "look.corners"],
            Self::PowerMode => &["performance_power_by_profile"],
            Self::PerformanceEngine => &["performance_engine_by_profile"],
            Self::VulkanCache => &["vulkan_cache_runtime_by_profile"],
            Self::Rendering => &["gpu"],
            Self::VulkanAdapter => &["hardware.adapter"],
            Self::SharedVulkanMemory => &["amd_uma_vulkan_by_profile"],
            Self::GuestDrivers => &["guest_drivers_by_profile"],
            Self::Gles32 => &["gles32_by_profile"],
            Self::DeviceModel => &["device_model_by_profile"],
            Self::Camera => &["hardware.camera", "hardware.webcam_index"],
            Self::GameProfiles => &["game_profiles_off"],
            Self::ArmTranslation => &["hardware.arm_lite"],
            Self::AudioOutput => &["hardware.audio_output", "hardware.audio_output_name"],
            Self::RemotePlay => &[
                "remote.share_on_start",
                "remote.max_height",
                "remote.max_fps",
                "remote.max_bitrate_kbps",
                "remote.port",
                "remote.encoder",
            ],
            Self::Language => &["locale"],
            Self::AndroidProfile => &["state", "image"],
            Self::Folders => &["sdk", "image", "state"],
            // Kept with the instance, not in `launcher.json`.
            Self::Resolution | Self::Cores | Self::Memory | Self::Mute => &[],
            Self::ThirtyTwoBitApps
            | Self::ShortcutList
            | Self::LauncherOutput
            | Self::CheckBoot
            | Self::AndroidSettings => &[],
        }
    }

    /// The text that names the option on its page.
    pub(in crate::ui) fn title(self, l: Locale) -> &'static str {
        match self {
            Self::Resolution => l.pick("Resolução", "Resolution", "Resolución"),
            Self::Cores => l.pick("Núcleos", "Cores", "Núcleos"),
            Self::Memory => l.pick("Memória", "Memory", "Memoria"),
            Self::Mute => l.pick("Silenciar", "Mute", "Silenciar"),
            Self::RefreshRate => l.pick(
                "Taxa de atualização",
                "Refresh rate",
                "Frecuencia de actualización",
            ),
            Self::FpsCounter => l.pick("Contador de FPS", "FPS counter", "Contador de FPS"),
            Self::FitVideo => l.pick(
                "Ajustar o vídeo ao tamanho da janela",
                "Fit video frames to the window",
                "Ajustar el vídeo al tamaño de la ventana",
            ),
            Self::AnimateMascot => l.pick(
                "Animar o mascote",
                "Animate the mascot",
                "Animar la mascota",
            ),
            Self::PanelPicture => l.pick(
                "Imagem no painel",
                "Picture in the panel",
                "Imagen en el panel",
            ),
            Self::Look => l.pick("Cor e cantos", "Color and corners", "Color y esquinas"),
            Self::PowerMode => l.pick("Energia", "Power", "Energía"),
            Self::PerformanceEngine => l.pick(
                "Motor de desempenho",
                "Performance engine",
                "Motor de rendimiento",
            ),
            Self::VulkanCache => l.pick(
                "Cache de memória Vulkan",
                "Vulkan memory cache",
                "Caché de memoria Vulkan",
            ),
            Self::Rendering => l.pick("Renderização", "Rendering", "Renderizado"),
            Self::VulkanAdapter => l.pick(
                "Placa de vídeo Vulkan",
                "Vulkan graphics card",
                "Tarjeta gráfica Vulkan",
            ),
            Self::SharedVulkanMemory => l.pick(
                "Memória Vulkan compartilhada (gráficos integrados)",
                "Shared Vulkan memory (integrated graphics)",
                "Memoria Vulkan compartida (gráficos integrados)",
            ),
            Self::GuestDrivers => l.pick(
                "Drivers do Android",
                "Android's drivers",
                "Controladores de Android",
            ),
            Self::Gles32 => l.pick(
                "OpenGL ES 3.2 (pelo ANGLE)",
                "OpenGL ES 3.2 (through ANGLE)",
                "OpenGL ES 3.2 (mediante ANGLE)",
            ),
            Self::DeviceModel => l.pick(
                "Modelo do aparelho",
                "Device model",
                "Modelo del dispositivo",
            ),
            Self::Camera => l.pick("Câmera", "Camera", "Cámara"),
            Self::GameProfiles => l.pick("Perfis de jogos", "Game profiles", "Perfiles de juegos"),
            Self::ArmTranslation => l.pick("Jogos ARM", "ARM games", "Juegos ARM"),
            Self::ThirtyTwoBitApps => l.pick("Apps de 32 bits", "32-bit apps", "Apps de 32 bits"),
            Self::AudioOutput => l.pick("Saída de áudio", "Audio output", "Salida de audio"),
            Self::ShortcutList => l.pick("Tela cheia", "Fullscreen", "Pantalla completa"),
            Self::RemotePlay => l.pick(
                "Compartilhar quando o Android iniciar",
                "Share when Android starts",
                "Compartir cuando Android se inicie",
            ),
            Self::Language => l.pick("Idioma", "Language", "Idioma"),
            Self::AndroidProfile => {
                l.pick("Perfil do Android", "Android profile", "Perfil de Android")
            }
            Self::Folders => l.pick(
                "Runtime, imagem e perfil",
                "Runtime, image, and profile",
                "Entorno, imagen y perfil",
            ),
            Self::LauncherOutput => l.pick(
                "Saída do launcher",
                "Launcher output",
                "Salida del iniciador",
            ),
            Self::CheckBoot => l.pick("Verificar boot", "Verify startup", "Comprobar el inicio"),
            Self::AndroidSettings => l.pick(
                "Abrir configurações do Android",
                "Open Android settings",
                "Abrir ajustes de Android",
            ),
        }
    }

    /// The category that shows this option.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(in crate::ui) fn category(self) -> Category {
        Category::ALL
            .into_iter()
            .find(|category| category.settings().contains(&self))
            .expect("every option has a page")
    }
}

/// Keys kept in `launcher.json` that only the file sets: they are read and
/// written back unchanged, and have no control in the dialog.
#[cfg_attr(not(test), allow(dead_code))]
pub(in crate::ui) const FILE_ONLY: [&str; 3] =
    ["remote.audio", "remote.stun_servers", "remote.turn_servers"];
