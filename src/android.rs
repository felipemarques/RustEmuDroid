pub(crate) mod angle_choices;
mod cached_runtime;
mod engine_faults;
mod engine_folder;
mod gpu_identity;
mod gpu_memory_linux;
mod guest_drivers;
mod performance;
mod power;
mod refresh;
mod vulkan_guard;

#[cfg(test)]
pub(crate) use engine_faults::exit_code_reason as exit_code_reason_for_tests;
#[cfg_attr(not(feature = "ui"), allow(unused_imports))]
pub(crate) use gpu_identity::Switch as GpuIdentitySwitch;
pub use performance::PerformanceEngine;
#[cfg(feature = "ui")]
pub(crate) use refresh::GameFloor;

/// Desktop start: undo a power mode overlay left by a session that crashed.
#[cfg(all(windows, feature = "ui"))]
pub(crate) fn recover_power_overlay() {
    if let Some(dir) = power::default_dir()
        && let Err(error) = power::recover(&power::System, &dir)
    {
        eprintln!("power overlay: {error}");
    }
}
/// `doctor`: what a Linux computer should know when its graphics card and
/// kernel can freeze Android in some games.
pub(crate) fn gpu_memory_linux_advice(locale: Locale) -> Option<String> {
    gpu_memory_linux::doctor_advice(locale)
}
#[cfg(all(feature = "ui", any(windows, test)))]
pub use performance::PerformanceOptions;
#[cfg(all(windows, feature = "ui"))]
pub(crate) use performance::{
    Capability, Tuning, avd_vcpus, manifest_capabilities, manifest_modified, physical_cores,
    placement_fits,
};

use std::{
    env,
    ffi::OsStr,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    net::{Ipv4Addr, TcpListener},
    path::{Path, PathBuf, absolute},
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread::sleep,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use crate::{
    Engine, Gpu, Result, audio_output,
    game_profiles::{self, BootNeeds, CardClass},
    locale::Locale,
};

const AVD: &str = "RustEmuDroid";
const POLL_INTERVAL: Duration = Duration::from_millis(500);
const STANDALONE_EMULATOR: &str = "qemu/windows-x86_64/qemu-system-x86_64.exe";
const STANDALONE_IMAGE: &str = "system-img";

#[derive(Clone, Copy, PartialEq, Eq)]
enum RuntimeKind {
    Sdk,
    Portable,
    Standalone,
}

pub struct Sdk {
    pub root: PathBuf,
    pub adb: PathBuf,
    emulator: PathBuf,
    locale: Locale,
    kind: RuntimeKind,
}

impl Sdk {
    #[cfg(feature = "ui")]
    pub fn find(explicit: Option<PathBuf>) -> Result<Self> {
        Self::find_localized(explicit, Locale::default())
    }

    pub fn find_localized(explicit: Option<PathBuf>, locale: Locale) -> Result<Self> {
        let configured = explicit
            .or_else(|| env::var_os("ANDROID_HOME").map(PathBuf::from))
            .or_else(|| env::var_os("ANDROID_SDK_ROOT").map(PathBuf::from));
        let portable = crate::update::program()
            .ok()
            .and_then(|exe| exe.parent().map(|parent| parent.join("runtime")));
        let managed = crate::runtime_install::default_destination().ok();
        Self::discover(
            configured,
            portable,
            default_sdk_path(),
            cfg!(windows).then(standalone_install_root).flatten(),
            managed,
            locale,
        )
        .map_err(|error| match unconfigured_standalone_install() {
            Some(found) => format!(
                "{error}\n{} {}. {}",
                locale.pick(
                    "Há uma instalação independente do motor em",
                    "A standalone engine installation exists at",
                    "Hay una instalación independiente del motor en",
                ),
                found.display(),
                locale.pick(
                    "Ela só é usada quando escolhida: defina RUSTEMUDROID_KEMU_ROOT com essa pasta ou informe-a com --sdk.",
                    "It is only used when chosen: set RUSTEMUDROID_KEMU_ROOT to that folder or pass it with --sdk.",
                    "Solo se usa si se elige: define RUSTEMUDROID_KEMU_ROOT con esa carpeta o indícala con --sdk.",
                ),
            )
            .into(),
            None => error,
        })
    }

    fn discover(
        configured: Option<PathBuf>,
        portable: Option<PathBuf>,
        default: Option<PathBuf>,
        standalone: Option<PathBuf>,
        managed: Option<PathBuf>,
        locale: Locale,
    ) -> Result<Self> {
        if let Some(root) = configured {
            // A standalone engine installation chosen by its folder.
            if is_standalone_install(&root) {
                return Self::from_root(root, RuntimeKind::Standalone, locale);
            }
            let kind = if portable
                .iter()
                .chain(&managed)
                .any(|path| same_directory(&root, path))
                || crate::runtime_install::owns_runtime_tools(&root)
            {
                RuntimeKind::Portable
            } else {
                RuntimeKind::Sdk
            };
            return Self::from_root(root, kind, locale);
        }
        if let Some(root) = portable
            && let Ok(runtime) = Self::from_root(root, RuntimeKind::Portable, locale)
        {
            return Ok(runtime);
        }
        let sdk = default
            .filter(|root| root.exists())
            .map(|root| Self::from_root(root, RuntimeKind::Sdk, locale));
        let mut detail = match sdk {
            Some(Ok(runtime)) => return Ok(runtime),
            Some(Err(error)) => Some(error),
            None => None,
        };
        if let Some(root) = standalone
            && (root.join(STANDALONE_EMULATOR).is_file() || root.join("Kemu.exe").is_file())
        {
            match Self::from_root(root, RuntimeKind::Standalone, locale) {
                Ok(runtime) => return Ok(runtime),
                Err(error) => detail = Some(error),
            }
        }
        if let Some(root) = managed.filter(|root| root.is_dir()) {
            match Self::from_root(root, RuntimeKind::Portable, locale) {
                Ok(runtime) => return Ok(runtime),
                Err(error) => detail = Some(error),
            }
        }
        let command = if cfg!(windows) {
            r".\rustemudroid.exe runtime-setup --image google-play"
        } else {
            "./rustemudroid runtime-setup --image google-play"
        };
        let message = locale.pick(
            "Runtime Android não encontrado. Execute o comando abaixo na pasta do programa para consultar os detalhes da instalação.",
            "Android runtime not found. Run the following command from the extracted application folder to review the installation.",
            "No se ha encontrado el entorno de Android. Ejecuta el siguiente comando desde la carpeta del programa para consultar los detalles de instalación.",
        );
        if let Some(error) = detail {
            Err(format!("{error}\n{message}\n{command}").into())
        } else {
            Err(format!("{message}\n{command}").into())
        }
    }

    fn from_root(root: PathBuf, kind: RuntimeKind, locale: Locale) -> Result<Self> {
        let root = absolute(root)?;
        let (emulator, adb) = if kind == RuntimeKind::Standalone {
            (
                root.join(STANDALONE_EMULATOR),
                root.join("platform-tools/adb.exe"),
            )
        } else {
            let suffix = env::consts::EXE_SUFFIX;
            (
                root.join("emulator").join(format!("emulator{suffix}")),
                root.join("platform-tools").join(format!("adb{suffix}")),
            )
        };
        for tool in [&emulator, &adb] {
            if !tool.is_file() {
                return Err(format!(
                    "{} {}",
                    locale.pick(
                        "Ferramenta Android ausente em",
                        "Android tool missing at",
                        "Falta la herramienta de Android en",
                    ),
                    tool.display()
                )
                .into());
            }
        }
        if kind == RuntimeKind::Standalone {
            let image = root.join(STANDALONE_IMAGE);
            SystemImage::from_dir_localized(image.clone(), locale)?;
            if !is_standalone_image(&image) {
                return Err(locale
                    .pick(
                        "A pasta system-img não identifica uma imagem da instalação independente do motor.",
                        "The system-img directory does not identify an image of the standalone engine installation.",
                        "La carpeta system-img no identifica una imagen de la instalación independiente del motor.",
                    )
                    .into());
            }
        }
        Ok(Self {
            root,
            emulator,
            adb,
            locale,
            kind,
        })
    }

    pub fn is_standalone(&self) -> bool {
        self.kind == RuntimeKind::Standalone
    }

    pub fn is_portable(&self) -> bool {
        self.kind == RuntimeKind::Portable
    }

    pub fn engine_path(&self) -> &Path {
        &self.emulator
    }

    fn require_sdk(&self) -> Result<()> {
        if self.is_standalone() {
            return Err(self
                .locale
                .pick(
                    "Esse modo exige o Android SDK. Informe o caminho com --sdk.",
                    "This mode requires the Android SDK. Set its path with --sdk.",
                    "Este modo requiere el SDK de Android. Indica su ruta con --sdk.",
                )
                .into());
        }
        Ok(())
    }

    pub fn require_matching_image(&self, image: &Path) -> Result<()> {
        if self.is_standalone() && !matching_standalone_image(&self.root, image) {
            return Err(self
                .locale
                .pick(
                    "Sem o Android SDK, use a imagem system-img da instalação independente do motor.",
                    "With only the standalone engine installation, use that installation's system-img image.",
                    "Si solo está la instalación independiente del motor, usa la imagen system-img de esa instalación.",
                )
                .into());
        }
        Ok(())
    }

    fn validate_boot_mode(&self, engine: Engine, gpu: Gpu) -> Result<()> {
        if engine == Engine::Sdk || !matches!(gpu, Gpu::Host | Gpu::Auto) {
            self.require_sdk()?;
        }
        Ok(())
    }

    fn matching_runtime(
        &self,
        system: &Path,
        engine: Engine,
        gpu: Gpu,
        installed_standalone: Option<PathBuf>,
    ) -> Result<Option<PathBuf>> {
        self.validate_boot_mode(engine, gpu)?;
        if self.is_standalone() {
            self.require_matching_image(system)?;
            return Ok(Some(self.root.clone()));
        }
        Ok(installed_standalone.filter(|root| {
            engine == Engine::Auto
                && matches!(gpu, Gpu::Host | Gpu::Auto)
                && matching_standalone_image(root, system)
        }))
    }

    pub fn check_acceleration(&self) -> Result<()> {
        #[cfg(windows)]
        if self.is_standalone() {
            check_whpx(self.locale)?;
            println!(
                "{}",
                self.locale.pick(
                    "Hipervisor Windows disponível (WHPX).",
                    "Windows hypervisor available (WHPX).",
                    "Hipervisor de Windows disponible (WHPX).",
                )
            );
            return Ok(());
        }
        let status = self.sdk_acceleration_command().status()?;
        if !status.success() {
            return Err(format!(
                "{}: {status}",
                self.locale.pick(
                    "Falha na verificação do hipervisor",
                    "Hypervisor check failed",
                    "Error al comprobar el hipervisor"
                )
            )
            .into());
        }
        Ok(())
    }

    fn sdk_acceleration_command(&self) -> Command {
        #[cfg(windows)]
        {
            // The SDK launcher can split the helper's path on spaces when forwarding this check.
            let helper = self.emulator.with_file_name("emulator-check.exe");
            if helper.is_file() {
                let mut command = Command::new(helper);
                command.arg("accel");
                return command;
            }
        }
        let mut command = Command::new(&self.emulator);
        command.arg("-accel-check");
        command
    }
}

#[cfg(windows)]
fn check_whpx(locale: Locale) -> Result<()> {
    use windows_sys::{
        Win32::{
            Foundation::FreeLibrary,
            System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
        },
        w,
    };

    type GetCapability = unsafe extern "system" fn(u32, *mut u64, u32, *mut u32) -> i32;
    // WHvCapabilityCodeHypervisorPresent returns BOOL in the capability buffer.
    let available = unsafe {
        let module = LoadLibraryExW(
            w!("WinHvPlatform.dll"),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        if module.is_null() {
            false
        } else {
            let available = GetProcAddress(module, c"WHvGetCapability".as_ptr().cast())
                .is_some_and(|address| {
                    let capability = std::mem::transmute::<_, GetCapability>(address);
                    let mut value = 0u64;
                    let mut written = 0;
                    capability(0, &mut value, 8, &mut written) == 0
                        && written >= 4
                        && value as u32 != 0
                });
            FreeLibrary(module);
            available
        }
    };
    if !available {
        return Err(locale
            .pick(
                "O hipervisor Windows (WHPX) não está disponível para a instalação independente do motor.",
                "The Windows hypervisor (WHPX) is unavailable for the standalone engine installation.",
                "El hipervisor de Windows (WHPX) no está disponible para la instalación independiente del motor.",
            )
            .into());
    }
    Ok(())
}

fn same_directory(left: &Path, right: &Path) -> bool {
    fs::canonicalize(left).is_ok_and(|path| fs::canonicalize(right).ok().as_ref() == Some(&path))
}

fn path_is_inside(path: &Path, root: &Path) -> bool {
    fs::canonicalize(root).is_ok_and(|root| {
        path.ancestors()
            .find_map(|ancestor| fs::canonicalize(ancestor).ok())
            .is_some_and(|parent| parent.starts_with(root))
    })
}

pub(crate) fn default_sdk_path() -> Option<PathBuf> {
    if cfg!(windows) {
        env::var_os("LOCALAPPDATA").map(|home| PathBuf::from(home).join("Android/Sdk"))
    } else {
        env::var_os("HOME").map(|home| PathBuf::from(home).join("Android/Sdk"))
    }
}

/// The standalone engine installation the user chose with
/// `RUSTEMUDROID_KEMU_ROOT`. An installation in its default folder is never
/// picked by itself: it is another product, with another Android, and using
/// it without being asked boots a system the user did not choose.
pub fn standalone_install_root() -> Option<PathBuf> {
    chosen_standalone_root(env::var_os("RUSTEMUDROID_KEMU_ROOT"))
}

fn chosen_standalone_root(variable: Option<std::ffi::OsString>) -> Option<PathBuf> {
    variable.filter(|root| !root.is_empty()).map(PathBuf::from)
}

/// Where a standalone engine installation usually lives, for the guard on
/// data directories and the hint when no runtime is configured.
fn default_standalone_location() -> Option<PathBuf> {
    cfg!(windows)
        .then(|| env::var_os("ProgramFiles").map(|p| PathBuf::from(p).join("Kemu")))
        .flatten()
}

/// A standalone engine installation in its default folder that nothing
/// configures, named when no runtime is found.
fn unconfigured_standalone_install() -> Option<PathBuf> {
    default_standalone_location()
        .filter(|root| standalone_install_root().is_none() && is_standalone_install(root))
}

fn is_standalone_install(root: &Path) -> bool {
    root.join(STANDALONE_EMULATOR).is_file()
        && !root
            .join("emulator")
            .join(format!("emulator{}", env::consts::EXE_SUFFIX))
            .is_file()
}

/// The installation a profile's image belongs to, when that image is the
/// `system-img` of a standalone engine installation. Choosing the image (with
/// `init --system-dir` or in Settings) chooses its engine.
fn standalone_install_of_image(system_dir: &Path) -> Option<PathBuf> {
    let root = absolute(system_dir).ok()?.parent()?.to_owned();
    matching_standalone_image(&root, system_dir).then_some(root)
}

pub struct Profile {
    pub root: PathBuf,
    locale: Locale,
    avd_home: PathBuf,
    user_home: PathBuf,
}

impl Profile {
    #[cfg(feature = "ui")]
    pub fn new(root: PathBuf) -> Self {
        Self::localized(root, Locale::default())
    }
    pub fn localized(root: PathBuf, locale: Locale) -> Self {
        Self {
            locale,
            avd_home: root.join("avd"),
            user_home: root.join("home"),
            root,
        }
    }

    pub fn init(&self, image: SystemImage) -> Result<()> {
        let gaming = image.tag.starts_with("google_apis_playstore");
        self.init_disk(image, gaming)
    }

    fn init_disk(&self, image: SystemImage, gaming: bool) -> Result<()> {
        self.ensure_writable_location()?;
        let SystemImage { api, tag, location } = image;
        let directory = self.avd_home.join(format!("{AVD}.avd"));
        let entry = self.avd_home.join(format!("{AVD}.ini"));
        let profile_path = directory
            .to_str()
            .filter(|path| !path.contains(['\r', '\n']))
            .ok_or("O diretório do AVD deve ser um caminho UTF-8 sem quebras de linha.")?;

        fs::create_dir_all(&directory)?;
        fs::create_dir_all(&self.user_home)?;
        let hardware = if gaming {
            "hw.ramSize=8192\nhw.lcd.width=1600\nhw.lcd.height=900\nhw.lcd.density=320\n\
             hw.initialOrientation=landscape\nhw.lcd.vsync=60\nuserdata.useQcow2=no\n\
             skin.dynamic=no\nskin.name=1600x900\nskin.path=1600x900\ndisk.dataPartition.size=32G"
        } else {
            "hw.ramSize=3072\nhw.lcd.width=1080\nhw.lcd.height=1920\nhw.lcd.density=420\ndisk.dataPartition.size=4G"
        };
        let play_store = tag.starts_with("google_apis_playstore");
        let config = format!(
            "AvdId={AVD}\nabi.type=x86_64\nhw.cpu.arch=x86_64\nhw.cpu.ncore=4\n\
             {hardware}\nhw.gpu.enabled=yes\nhw.gpu.mode=auto\nhw.keyboard=yes\nPlayStore.enabled={play_store}\n\
             image.sysdir.1={location}\ntag.id={tag}\n"
        );
        write_once(
            &directory.join("config.ini"),
            &config,
            &["image.sysdir.1", "tag.id", "abi.type"],
        )?;
        write_once(
            &entry,
            &format!("path={profile_path}\ntarget={api}\n"),
            &["path", "target"],
        )?;
        println!(
            "AVD {AVD} {} {}",
            self.locale.pick("pronto em", "ready at", "listo en"),
            directory.display()
        );
        Ok(())
    }

    fn ensure_writable_location(&self) -> Result<()> {
        if cfg!(windows)
            && let Some(root) = standalone_install_root()
                .into_iter()
                .chain(default_standalone_location())
                .find(|root| root.join(STANDALONE_EMULATOR).is_file())
            && [
                self.root.clone(),
                self.root.join("vm-session.lock"),
                self.user_home.clone(),
                self.avd_home.join(format!("{AVD}.avd")),
                self.avd_home.join(format!("{AVD}.ini")),
            ]
            .iter()
            .any(|path| path_is_inside(path, &root))
        {
            return Err(self
                .locale
                .pick(
                    "Escolha um diretório de dados fora da instalação independente do motor.",
                    "Choose a data directory outside the standalone engine installation.",
                    "Elige un directorio de datos fuera de la instalación independiente del motor.",
                )
                .into());
        }
        Ok(())
    }

    pub(crate) fn system_dir(&self, sdk: &Sdk) -> Result<PathBuf> {
        let directory = self.avd_home.join(format!("{AVD}.avd"));
        let entry = self.avd_home.join(format!("{AVD}.ini"));
        let contents = fs::read_to_string(&entry)
            .map_err(|error| format!("Execute init. {error}: {}", entry.display()))?;
        let configured = property(&contents, "path");
        if configured.map(Path::new) != Some(directory.as_path())
            || !directory.join("config.ini").is_file()
        {
            return Err(format!(
                "O AVD de {} não aponta para os dados locais do protótipo.",
                entry.display()
            )
            .into());
        }
        let config = fs::read_to_string(directory.join("config.ini"))?;
        let location = property(&config, "image.sysdir.1")
            .ok_or("O perfil não informa o diretório da imagem Android.")?;
        let system_dir = sdk.root.join(location);
        if !system_dir.join("system.img").is_file() {
            return Err(format!("system.img ausente em {}", system_dir.display()).into());
        }
        Ok(system_dir)
    }
}

pub struct SystemImage {
    api: String,
    tag: String,
    location: String,
}

impl SystemImage {
    pub fn preferred(sdk: &Sdk) -> Result<Self> {
        if sdk.is_standalone() {
            return Self::from_dir_localized(sdk.root.join(STANDALONE_IMAGE), sdk.locale);
        }
        for package in [
            "system-images;android-37.0;google_apis_playstore;x86_64",
            "system-images;android-36;google_apis;x86_64",
            "system-images;android-35;google_apis;x86_64",
        ] {
            if let Ok(image) = Self::from_sdk(sdk, package) {
                return Ok(image);
            }
        }
        let images = sdk.root.join("system-images");
        let newest_aosp = fs::read_dir(images)
            .into_iter()
            .flatten()
            .filter_map(|entry| {
                let entry = entry.ok()?;
                let api = entry.file_name().into_string().ok()?;
                let version = api.strip_prefix("android-")?;
                let (level, extension) = version.split_once('.').unwrap_or((version, "0"));
                let version = (level.parse::<u16>().ok()?, extension.parse::<u16>().ok()?);
                let package = format!("system-images;{api};default;x86_64");
                Self::from_sdk(sdk, &package)
                    .ok()
                    .map(|image| (version, image))
            })
            .max_by(|(left, a), (right, b)| {
                left.cmp(right).then_with(|| a.location.cmp(&b.location))
            });
        if let Some((_, image)) = newest_aosp {
            return Ok(image);
        }
        if crate::runtime_install::owns_runtime_tools(&sdk.root) {
            return Err(sdk
                .locale
                .pick(
                    "Instale uma imagem com runtime-setup no mesmo destino ou informe a pasta da imagem.",
                    "Install an image with runtime-setup in the same destination or specify the image directory.",
                    "Instala una imagen con runtime-setup en el mismo destino o indica la carpeta de la imagen.",
                )
                .into());
        }
        Err(sdk
            .locale
            .pick(
                "Instale a imagem pelo SDK Manager ou informe a pasta da imagem.",
                "Install a system image with SDK Manager or specify its directory.",
                "Instala una imagen con SDK Manager o indica su carpeta.",
            )
            .into())
    }
    pub fn from_sdk(sdk: &Sdk, package: &str) -> Result<Self> {
        sdk.require_sdk()?;
        let (api, tag) = parse_image(package).map_err(|_| {
            sdk.locale.pick(
                "Use um pacote system-images x86_64 válido.",
                "Use a valid x86_64 system-images package.",
                "Usa un paquete system-images x86_64 válido.",
            )
        })?;
        let location = format!("system-images/{api}/{tag}/x86_64/");
        if !sdk.root.join(&location).join("system.img").is_file() {
            let installer = if crate::runtime_install::owns_runtime_tools(&sdk.root) {
                "runtime-setup"
            } else {
                "SDK Manager"
            };
            return Err(format!(
                "{} {} ({package}, {installer})",
                sdk.locale.pick(
                    "Imagem ausente em",
                    "Image missing at",
                    "Falta la imagen en"
                ),
                sdk.root.join(&location).display()
            )
            .into());
        }
        Ok(Self {
            api: api.into(),
            tag: tag.into(),
            location,
        })
    }

    pub fn from_dir_localized(path: PathBuf, locale: Locale) -> Result<Self> {
        let path = absolute(path)?;
        if !path.join("system.img").is_file() {
            return Err(format!(
                "{} {}",
                locale.pick(
                    "system.img ausente em",
                    "system.img missing at",
                    "Falta system.img en"
                ),
                path.display()
            )
            .into());
        }
        let metadata = fs::read_to_string(path.join("source.properties")).unwrap_or_default();
        let tag = property(&metadata, "SystemImage.TagId").unwrap_or("default");
        let props_path = path.join("build.prop");
        let props = fs::read_to_string(&props_path)
            .map_err(|error| format!("{}: {error}", props_path.display()))?;
        if property(&props, "ro.product.cpu.abi") != Some("x86_64") {
            return Err(format!(
                "{} {}",
                props_path.display(),
                locale.pick(
                    "deve declarar ABI x86_64.",
                    "must declare the x86_64 ABI.",
                    "debe declarar la ABI x86_64."
                )
            )
            .into());
        }
        let api: u16 = property(&props, "ro.build.version.sdk")
            .ok_or(locale.pick(
                "A imagem deve declarar ro.build.version.sdk.",
                "The image must declare ro.build.version.sdk.",
                "La imagen debe declarar ro.build.version.sdk.",
            ))?
            .parse()?;
        let location = path
            .to_str()
            .filter(|path| !path.contains(['\r', '\n']))
            .ok_or(locale.pick(
                "O caminho da imagem deve ser UTF-8 sem quebras de linha.",
                "The image path must be UTF-8 without line breaks.",
                "La ruta de la imagen debe ser UTF-8 sin saltos de línea.",
            ))?;
        Ok(Self {
            api: format!("android-{api}"),
            tag: tag.into(),
            location: location.into(),
        })
    }
}

/// The newest API level whose x86_64 images still run 32-bit apps (Android
/// 11, the optional image for them). The emulator's corrections for games are
/// made for Android 17; at or below this level the client says which stay off.
pub(crate) const OLDER_ANDROID_API: u16 = 30;

/// The Android version of an API level, for messages about older images.
pub(crate) fn android_name(api: u16) -> String {
    match api {
        30 => "Android 11".into(),
        29 => "Android 10".into(),
        28 => "Android 9".into(),
        _ => format!("Android (API {api})"),
    }
}

/// The Android API level of an image folder: from its package description,
/// else from its build properties.
pub(crate) fn image_api_level(dir: &Path) -> Option<u16> {
    let level = |file: &str, key: &str| {
        let text = fs::read_to_string(dir.join(file)).ok()?;
        property(&text, key)?.split('.').next()?.parse::<u16>().ok()
    };
    level("source.properties", "AndroidVersion.ApiLevel")
        .or_else(|| level("build.prop", "ro.build.version.sdk"))
}

/// The Android API level of a profile: the one its virtual device was made
/// with, else the level of `image`, the image it is about to be made with.
#[cfg(feature = "ui")]
pub(crate) fn profile_api_level(state: &Path, image: Option<&Path>) -> Option<u16> {
    fs::read_to_string(state.join("avd").join(format!("{AVD}.ini")))
        .ok()
        .and_then(|ini| {
            property(&ini, "target")?
                .strip_prefix("android-")?
                .split('.')
                .next()?
                .parse()
                .ok()
        })
        .or_else(|| image.and_then(image_api_level))
}

fn property<'a>(contents: &'a str, name: &str) -> Option<&'a str> {
    contents.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == name).then_some(value.trim())
    })
}

fn parse_image(package: &str) -> Result<(&str, &str)> {
    let parts: Vec<_> = package.split(';').collect();
    if let ["system-images", api, tag, "x86_64"] = parts.as_slice() {
        let valid_api = api.strip_prefix("android-").is_some_and(|suffix| {
            suffix.split('.').count() <= 2
                && suffix
                    .split('.')
                    .all(|p| !p.is_empty() && p.bytes().all(|c| c.is_ascii_digit()))
        });
        if valid_api
            && matches!(
                *tag,
                "default" | "google_apis" | "google_apis_playstore" | "google_apis_playstore_ps16k"
            )
        {
            return Ok((api, tag));
        }
    }
    Err("Use system-images;android-<API>;google_apis;x86_64 ou a variante google_apis_playstore/default.".into())
}

fn write_once(path: &Path, content: &str, identity_keys: &[&str]) -> Result<()> {
    match OpenOptions::new().create_new(true).write(true).open(path) {
        Ok(mut file) => file.write_all(content.as_bytes())?,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            let existing = fs::read_to_string(path)?;
            if !identity_keys
                .iter()
                .all(|key| property(&existing, key) == property(content, key))
            {
                return Err(format!(
                    "{} já contém outra configuração. Use outro --state-dir.",
                    path.display()
                )
                .into());
            }
        }
        Err(error) => return Err(error.into()),
    }
    Ok(())
}

/// Takes the profile's session lock, trying again for a moment: the manager
/// tests the lock (with a shared lock let go at once) to show whether an
/// instance runs.
fn lock_soon(lease: &File) -> std::result::Result<(), fs::TryLockError> {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match lease.try_lock() {
            Err(fs::TryLockError::WouldBlock) if Instant::now() < deadline => {
                sleep(Duration::from_millis(50));
            }
            other => return other,
        }
    }
}

/// Held from choosing the console and ADB ports until the engine listens on
/// them, so that two sessions starting together never choose the same pair.
/// Shared by every RustEmuDroid of this user, whatever its data folder.
struct PortLease(Option<File>);

impl PortLease {
    const FILE: &str = "rustemudroid-ports.lock";

    fn take(stop: &AtomicBool) -> Self {
        let Ok(file) = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(env::temp_dir().join(Self::FILE))
        else {
            return Self(None);
        };
        // A session that never lets go (it cannot: the lock ends with its
        // process) is not waited for forever.
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            match file.try_lock() {
                Ok(()) => return Self(Some(file)),
                Err(fs::TryLockError::WouldBlock)
                    if Instant::now() < deadline && !stop.load(Ordering::Acquire) =>
                {
                    sleep(Duration::from_millis(100));
                }
                Err(_) => return Self(None),
            }
        }
    }

    /// Lets go once the engine accepts connections on its console port, it
    /// has exited, or after half a minute.
    fn release_when_listening(self, port: u16, vm: &mut RunningProcess, stop: &AtomicBool) {
        if self.0.is_none() {
            return;
        }
        let address = std::net::SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let deadline = Instant::now() + Duration::from_secs(30);
        while Instant::now() < deadline && !stop.load(Ordering::Acquire) {
            if std::net::TcpStream::connect_timeout(&address, Duration::from_millis(250)).is_ok()
                || !matches!(vm.0.try_wait(), Ok(None))
            {
                break;
            }
            sleep(Duration::from_millis(100));
        }
    }
}

impl Drop for PortLease {
    fn drop(&mut self) {
        if let Some(file) = &self.0 {
            let _ = file.unlock();
        }
    }
}

/// `RUSTEMUDROID_FIRST_CONSOLE_PORT` starts the search further up (an even
/// port from 5554 to 5584), for test sessions that must leave the first
/// pairs to the ones people use. Without it the search starts at 5554.
const FIRST_PORT_ENV: &str = "RUSTEMUDROID_FIRST_CONSOLE_PORT";

fn first_console_port(value: Option<&str>) -> u16 {
    value
        .and_then(|value| value.trim().parse::<u16>().ok())
        .filter(|port| (5554..=5584).contains(port) && port % 2 == 0)
        .unwrap_or(5554)
}

/// The first console and ADB port pair nobody uses, held until the engine is
/// started. A pair is in use when either port cannot be bound here or already
/// answers (a listener bound to every address leaves the loopback bindable).
fn free_port_pair() -> Result<(u16, TcpListener, TcpListener)> {
    let first = first_console_port(env::var(FIRST_PORT_ENV).ok().as_deref());
    let answers = |port: u16| {
        std::net::TcpStream::connect_timeout(
            &std::net::SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
            Duration::from_millis(100),
        )
        .is_ok()
    };
    for port in (first..=5584).step_by(2) {
        if let (Ok(console), Ok(adb)) = (
            TcpListener::bind((Ipv4Addr::LOCALHOST, port)),
            TcpListener::bind((Ipv4Addr::LOCALHOST, port + 1)),
        ) {
            // Our own listeners answer too: test the pair with them closed.
            drop((console, adb));
            if answers(port) || answers(port + 1) {
                continue;
            }
            if let (Ok(console), Ok(adb)) = (
                TcpListener::bind((Ipv4Addr::LOCALHOST, port)),
                TcpListener::bind((Ipv4Addr::LOCALHOST, port + 1)),
            ) {
                return Ok((port, console, adb));
            }
        }
    }
    Err(format!("Nenhum par de portas livres para console e ADB entre {first} e 5585.").into())
}

#[derive(Default, Clone, Copy, PartialEq, clap::ValueEnum)]
#[cfg_attr(feature = "ui", derive(serde::Serialize, serde::Deserialize))]
pub enum Camera {
    #[default]
    Profile,
    EmulatedFront,
    WebcamFront,
    WebcamBack,
}

#[derive(Default, Clone, PartialEq, clap::Args)]
#[cfg_attr(feature = "ui", derive(serde::Serialize, serde::Deserialize))]
pub struct Hardware {
    /// Nome do dispositivo Vulkan para os modos host e auto.
    #[arg(long = "gpu-device", default_value = "")]
    pub adapter: String,
    /// Taxa de atualização da tela do Android em Hz. Use um valor que o monitor suporte.
    #[arg(long, value_name = "HZ")]
    #[cfg_attr(
        feature = "ui",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub refresh_rate: Option<std::num::NonZeroU16>,
    /// Origem da câmera do Android.
    #[arg(long, value_enum, default_value_t = Camera::Profile)]
    pub camera: Camera,
    /// Índice da webcam do computador para webcam-front ou webcam-back.
    #[arg(long, default_value_t = 0)]
    pub webcam_index: u8,
    /// Usar tradução ARM leve com Berberis na imagem da instalação independente do motor (compatibilidade com jogos ARM).
    #[arg(long, default_value_t = false)]
    #[cfg_attr(feature = "ui", serde(default))]
    pub arm_lite: bool,
    /// Saída de áudio do Android: ID ou nome do dispositivo. Vazio segue o padrão do sistema.
    #[arg(
        long = "audio-output",
        value_name = "ID",
        default_value = "",
        hide_default_value = true
    )]
    #[cfg_attr(
        feature = "ui",
        serde(default, skip_serializing_if = "String::is_empty")
    )]
    pub audio_output: String,
    /// Nome mostrado para `audio_output` quando foi salvo, para as mensagens de boot.
    #[arg(skip)]
    #[cfg_attr(
        feature = "ui",
        serde(default, skip_serializing_if = "String::is_empty")
    )]
    pub audio_output_name: String,
}

impl Hardware {
    fn apply(&self, command: &mut Command, gpu: Gpu) {
        if let Some(hz) = self.refresh_rate {
            command.arg("-vsync-rate").arg(hz.to_string());
        }
        if matches!(gpu, Gpu::Auto | Gpu::Host) && !self.adapter.is_empty() {
            command.env("ANDROID_EMU_VK_SELECT_GPU", &self.adapter);
        }
        match self.camera {
            Camera::Profile => {}
            Camera::EmulatedFront => {
                command.args(["-camera-front", "emulated"]);
            }
            Camera::WebcamFront | Camera::WebcamBack => {
                command
                    .arg(if self.camera == Camera::WebcamFront {
                        "-camera-front"
                    } else {
                        "-camera-back"
                    })
                    .arg(format!("webcam{}", self.webcam_index));
            }
        }
    }
}

pub struct BootOptions {
    pub gpu: Gpu,
    pub hardware: Hardware,
    pub uma_vulkan: bool,
    /// Android's graphics drivers from the corrected copy of the vendor
    /// partition (`guest_drivers`), for the images it supports.
    pub guest_drivers: bool,
    pub vulkan_cache_runtime: Option<PathBuf>,
    /// Takes precedence over `vulkan_cache_runtime`. Falls back to the normal
    /// engine when its manifest or hashes do not match.
    pub performance_engine: Option<PerformanceEngine>,
    /// Windows: Best performance power mode overlay while this VM runs.
    pub performance_power: bool,
    pub engine: Engine,
    pub headless: bool,
    pub check: bool,
    pub embedded: bool,
    /// Windows: the engine presents into the client's window when it can
    /// (Settings, "automatic"); `RUSTEMUDROID_PANEL` overrides it.
    pub engine_panel: bool,
    pub timeout: Duration,
    /// A game's engine settings fixed at boot (game profiles), on top of the
    /// saved ones: the restart the user accepted for that game.
    pub game: BootNeeds,
    /// Game profiles: the per-app OpenGL ES drivers set while Android starts.
    pub game_profiles: game_profiles::Catalog,
    /// Windows: the region the Vulkan compatibility layer reads the graphics
    /// card to report from (game profiles).
    pub gpu_identity: Option<std::sync::Arc<GpuIdentitySwitch>>,
    /// The device model preset chosen for every app (Settings); a game's
    /// restart (`game.device`) takes precedence.
    pub device: Option<String>,
    /// OpenGL ES 3.2 through ANGLE for every app the user installed (an
    /// instance's option), except games whose profile keeps Android's own
    /// driver.
    pub gles32: bool,
    /// Android starts without sound (an instance's option).
    pub mute: bool,
}

/// What the running Android started with, for game profiles.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionFacts {
    pub card: CardClass,
    pub card_name: Option<String>,
    /// The engine settings of game profiles that this Android has.
    pub boot: BootNeeds,
    /// The layer can report another graphics card in this session.
    pub identity_ready: bool,
    /// Android's per-app OpenGL ES driver can be set in this session.
    pub angle_ready: bool,
    /// The instance's OpenGL ES 3.2 option is in effect in this session:
    /// every app the user installed draws OpenGL ES through ANGLE.
    pub gles32: bool,
    /// A device model can be given to this profile's Android (its image and
    /// engine allow it).
    pub device_ready: bool,
    /// Android lets the emulator raise games above 60 Hz (Android 15 or
    /// newer, see `refresh`); false on the optional Android 11 image.
    pub high_refresh_ready: bool,
}

pub enum BootEvent {
    Starting(String),
    Ready(String),
    Message(String),
    /// The saved audio output is not in use. The window shows this where the
    /// user sees it while Android is on screen.
    SoundNotice(String),
    /// Android has started; what it started with (game profiles).
    Session(SessionFacts),
    Display {
        console: u16,
        rpc: u16,
        avd: PathBuf,
        #[cfg(feature = "ui")]
        adb: PathBuf,
        /// Windows: the engine keeps its own window, whose render surface is
        /// to be held by the client's window: the process ID of its launcher.
        #[cfg(feature = "ui")]
        engine_window: Option<u32>,
        /// Windows endpoint the window plays the engine's sound to.
        #[cfg(feature = "ui")]
        audio_output: Option<audio_output::Device>,
    },
}

/// `RUSTEMUDROID_PANEL=engine-child` makes the engine's render surface a
/// child of the client's window (Windows) whatever Settings say;
/// `RUSTEMUDROID_PANEL=frames` keeps the copied frames. For tests.
pub(crate) const PANEL_ENV: &str = "RUSTEMUDROID_PANEL";

/// Whether the engine presents into the client's window: what Settings ask
/// for (`chosen`) unless `RUSTEMUDROID_PANEL` (`value`) names a path.
/// Only Windows has that path.
fn engine_window_panel(value: Option<&str>, chosen: bool) -> bool {
    if !cfg!(windows) {
        return false;
    }
    match value.map(str::trim) {
        Some(value) if value.eq_ignore_ascii_case("engine-child") => true,
        Some(value) if value.eq_ignore_ascii_case("frames") => false,
        _ => chosen,
    }
}

/// Where the engine's own window starts when the client holds its render
/// surface: off the desktop, next to the primary monitor until the panel
/// keeps it next to the client's window (see `engine_parking`).
#[cfg(windows)]
fn engine_window_at() -> (i32, i32) {
    crate::engine_parking::spot(0).0
}
#[cfg(not(windows))]
fn engine_window_at() -> (i32, i32) {
    (-25_000, -25_000)
}
/// Its scale when it starts, so that it is small for the moment it is shown
/// before it moves there.
const ENGINE_WINDOW_SCALE: &str = "0.200000";

const USER_INI: &str = "emulator-user.ini";
/// The engine's own window entries of `emulator-user.ini` as they were before
/// the client changed them, to be put back when frames are copied.
const USER_INI_BACKUP: &str = "rustemudroid-window-before.ini";
const WINDOW_KEYS: [&str; 3] = ["window.x", "window.y", "window.scale"];

fn key_of(line: &str) -> &str {
    line.split('=').next().unwrap_or_default().trim()
}

/// Replaces `path` with `text` in one step (a file next to it renamed over
/// it), so that an interrupted write never leaves half a file.
fn write_atomically(path: &Path, text: &str) -> io::Result<()> {
    let temporary = path.with_extension("ini.rustemudroid-new");
    fs::write(&temporary, text)?;
    fs::rename(&temporary, path).inspect_err(|_| {
        let _ = fs::remove_file(&temporary);
    })
}

fn read_or_empty(path: &Path) -> io::Result<String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(error),
    }
}

/// Asks the engine (through its per-AVD UI settings, `emulator-user.ini`) to
/// open its window off the desktop and small. Together with `-fixed-scale`,
/// which skips the engine's check that moves a window back onto a monitor,
/// the window leaves the desktop by itself right after it first shows. The
/// other entries of the file are kept; the window entries it had are kept
/// aside the first time and put back by `restore_engine_window`.
fn prepare_engine_window(avd: &Path, at: (i32, i32)) -> io::Result<()> {
    let path = avd.join(USER_INI);
    let text = read_or_empty(&path)?;
    let backup = avd.join(USER_INI_BACKUP);
    if !backup.exists() {
        let before: Vec<&str> = text
            .lines()
            .filter(|line| {
                WINDOW_KEYS
                    .iter()
                    .any(|key| key_of(line).eq_ignore_ascii_case(key))
            })
            .collect();
        write_atomically(&backup, &(before.join("\n") + "\n"))?;
    }
    write_atomically(&path, &engine_window_settings(&text, at))
}

/// Frames are copied: the engine's window entries go back to what they were
/// before the client changed them (or away, if there were none).
fn restore_engine_window(avd: &Path) -> io::Result<()> {
    let backup = avd.join(USER_INI_BACKUP);
    let Ok(before) = fs::read_to_string(&backup) else {
        return Ok(());
    };
    let path = avd.join(USER_INI);
    let text = read_or_empty(&path)?;
    write_atomically(
        &path,
        &with_window_entries(&text, before.lines().filter(|line| !line.trim().is_empty())),
    )?;
    fs::remove_file(backup)
}

fn engine_window_settings(text: &str, at: (i32, i32)) -> String {
    let wanted = [
        format!("window.x = {}", at.0),
        format!("window.y = {}", at.1),
        format!("window.scale = {ENGINE_WINDOW_SCALE}"),
    ];
    with_window_entries(text, wanted.iter().map(String::as_str))
}

/// `text` with its window entries replaced by `entries`, first, and every
/// other line kept in its order.
fn with_window_entries<'a>(text: &str, entries: impl Iterator<Item = &'a str>) -> String {
    let mut lines: Vec<String> = entries.map(str::to_owned).collect();
    lines.extend(
        text.lines()
            .filter(|line| {
                !WINDOW_KEYS
                    .iter()
                    .any(|key| key_of(line).eq_ignore_ascii_case(key))
            })
            .map(str::to_owned),
    );
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

impl std::fmt::Display for BootEvent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Starting(message)
            | Self::Ready(message)
            | Self::Message(message)
            | Self::SoundNotice(message) => f.write_str(message),
            Self::Session(facts) => write!(
                f,
                "Vulkan: {} ({:?}).",
                facts.card_name.as_deref().unwrap_or("?"),
                facts.card
            ),
            Self::Display {
                console, rpc, avd, ..
            } => write!(
                f,
                "Tela integrada em emulator-{console} (RPC {rpc}, {}).",
                avd.display()
            ),
        }
    }
}

pub(crate) fn is_standalone_image(system_dir: &Path) -> bool {
    fs::read_to_string(system_dir.join("build.prop")).is_ok_and(|props| {
        property(&props, "ro.system.build.fingerprint").is_some_and(|v| v.starts_with("Kemu/"))
    })
}

pub(crate) fn uma_vulkan_adapter(gpu: Gpu, adapter: &str) -> bool {
    matches!(gpu, Gpu::Host | Gpu::Auto) && adapter == "AMD Radeon 780M Graphics"
}

pub(crate) fn uma_vulkan_sdk_image(sdk: &Sdk, image: &Path) -> bool {
    let expected = sdk
        .root
        .join("system-images/android-37.0/google_apis_playstore/x86_64");
    image.join("system.img").is_file()
        && fs::canonicalize(expected)
            .is_ok_and(|path| fs::canonicalize(image).ok().as_ref() == Some(&path))
        && fs::read_to_string(image.join("source.properties")).is_ok_and(|meta| {
            property(&meta, "SystemImage.TagId") == Some("google_apis_playstore")
                && property(&meta, "SystemImage.Abi") == Some("x86_64")
        })
        && !is_standalone_image(image)
        && fs::read_to_string(sdk.root.join("emulator/lib/advancedFeatures.ini"))
            .is_ok_and(|meta| property(&meta, "VulkanAllocateDeviceMemoryOnly").is_some())
}

/// A game profile's shared Vulkan memory: the same engine feature as the
/// integrated graphics option, on the Vulkan modes of the tested image.
fn game_shared_memory_applies(
    wanted: bool,
    windows_sdk: bool,
    gpu: Gpu,
    sdk: &Sdk,
    image: &Path,
) -> bool {
    wanted
        && windows_sdk
        && matches!(gpu, Gpu::Host | Gpu::Auto)
        && uma_vulkan_sdk_image(sdk, image)
}

fn uma_vulkan_applies(
    enabled: bool,
    windows_sdk: bool,
    gpu: Gpu,
    adapter: &str,
    sdk: &Sdk,
    image: &Path,
) -> bool {
    enabled && windows_sdk && uma_vulkan_adapter(gpu, adapter) && uma_vulkan_sdk_image(sdk, image)
}

/// The SDK launch's emulator features as ONE `-feature` argument with a
/// comma-separated list (as on the standalone engine path), or nothing.
///
/// `all_vulkan_memory` turns off the emulator's `VulkanAllocateDeviceMemoryOnly`,
/// so Android also sees the Vulkan memory types outside the card's own memory:
/// the integrated GPU option on Windows and the "all types" mode on Linux
/// (see `gpu_memory_linux`).
fn feature_args(
    compat_egl: bool,
    plan: Option<&performance::Plan>,
    all_vulkan_memory: bool,
) -> Vec<String> {
    let mut features = Vec::new();
    if compat_egl {
        // The stock SDK renderer boots this image through its bundled GLES driver.
        features.push("-GuestAngle,-Vulkan,-MultiDisplay");
    }
    if let Some(plan) = plan {
        features.extend(plan.features());
    }
    if all_vulkan_memory {
        features.push("-VulkanAllocateDeviceMemoryOnly");
    }
    if features.is_empty() {
        Vec::new()
    } else {
        vec!["-feature".into(), features.join(",")]
    }
}

/// Game profiles on an older Android (the optional Android 11 image): the
/// per-game OpenGL ES driver is not set there, and why.
fn older_angle_note(api: u16, locale: Locale) -> String {
    format!(
        "{}: {} ({}, API {api}).",
        locale.pick("Perfis de jogos", "Game profiles", "Perfiles de juegos"),
        locale.pick(
            "o driver OpenGL ES por jogo (ANGLE) fica desligado e os jogos usam o driver do próprio Android; essa escolha é feita e testada para o Android 17",
            "the per-game OpenGL ES driver (ANGLE) stays off and games use Android's own driver; that choice is made and tested for Android 17",
            "el controlador OpenGL ES por juego (ANGLE) queda desactivado y los juegos usan el controlador del propio Android; esa elección está hecha y probada para Android 17",
        ),
        android_name(api)
    )
}

/// The instance asks for OpenGL ES 3.2 through ANGLE, but this session
/// cannot set Android's per-app driver.
fn gles32_unavailable(locale: Locale) -> String {
    locale
        .pick(
            "OpenGL ES 3.2 pelo ANGLE: não aplicado nesta sessão. Ele precisa da imagem Android 17 com Google Play, da renderização Host ou Automática e do Vulkan do Android na placa de vídeo (não no processador).",
            "OpenGL ES 3.2 through ANGLE: not applied in this session. It needs the Android 17 Google Play image, the Host or Automatic rendering and Android's Vulkan on the graphics card (not on the processor).",
            "OpenGL ES 3.2 mediante ANGLE: no se aplica en esta sesión. Necesita la imagen Android 17 con Google Play, el renderizado Host o Automático y el Vulkan de Android en la tarjeta gráfica (no en el procesador).",
        )
        .to_owned()
}

/// The line for the details when the instance's OpenGL ES 3.2 option is in
/// effect: how many apps draw through ANGLE.
fn gles32_note(apps: usize, locale: Locale) -> String {
    format!(
        "{} ({apps}).",
        locale.pick(
            "OpenGL ES 3.2 pelo ANGLE para os apps que você instalou, menos os jogos cujo perfil mantém o driver próprio do Android",
            "OpenGL ES 3.2 through ANGLE for the apps you installed, except games whose profile keeps Android's own driver",
            "OpenGL ES 3.2 mediante ANGLE para las apps que instalaste, salvo los juegos cuyo perfil mantiene el controlador propio de Android",
        )
    )
}

fn should_configure_guest_angle(boot_log: &Path, linux: bool) -> bool {
    !linux
        || !fs::read(boot_log)
            .is_ok_and(|log| selected_vulkan_is_cpu(&String::from_utf8_lossy(&log)))
}

fn selected_vulkan_is_cpu(log: &str) -> bool {
    // Host GLES may use a different adapter. Require the actual Vulkan selection
    // and its matching physical device type from the same emulator boot.
    let selected = log.lines().rev().find_map(|line| {
        line.split_once("Selecting Vulkan device: ")
            .map(|(_, selection)| selection)
    });
    let Some((selected, _)) = selected.and_then(|entry| entry.rsplit_once(", Version: ")) else {
        return false;
    };
    let mut matching_types = log
        .lines()
        .filter_map(|line| {
            let (_, device) = line.split_once("Found physical GPU '")?;
            let (name, properties) = device.rsplit_once("', type: ")?;
            let (device_type, _) = properties.split_once(',')?;
            (selected == name).then_some(device_type)
        })
        .peekable();
    matching_types.peek().is_some()
        && matching_types.all(|kind| kind == "VK_PHYSICAL_DEVICE_TYPE_CPU")
}

/// The window flag of the engine under the RustEmuDroid panel. `-no-window`
/// selects the headless engine, which plays no sound; a hidden engine window
/// keeps the engine's sound. On Linux that window needs an X server (Wayland
/// desktops provide one through `DISPLAY`), so without one the engine runs
/// headless and silent. On Windows the panel may instead hold the engine's
/// own window (`engine_window`), which needs no flag.
fn panel_window_flag(engine_window: bool) -> Option<&'static str> {
    window_flag_for(
        engine_window,
        env::var_os("DISPLAY").is_some_and(|display| !display.is_empty()),
    )
}

const fn window_flag_for(engine_window: bool, x_display: bool) -> Option<&'static str> {
    if cfg!(target_os = "linux") {
        if x_display {
            Some("-qt-hide-window")
        } else {
            Some("-no-window")
        }
    } else if engine_window {
        None
    } else {
        Some("-qt-hide-window")
    }
}

/// On Linux the hidden engine window loads system libraries that the
/// headless engine does not (X11 session, sound server, certificates). When
/// one is missing the windowed engine can not start at all, so the panel keeps
/// the headless engine, which boots without sound, and says what is missing.
/// Elsewhere, or when nothing is missing or `ldd` can not tell, the flag stays.
fn linux_window_libraries(
    flag: &'static str,
    emulator: &Path,
    locale: Locale,
    notice: impl FnOnce(String),
) -> &'static str {
    if !cfg!(target_os = "linux") || flag != "-qt-hide-window" {
        return flag;
    }
    let missing = missing_window_libraries(emulator);
    if missing.is_empty() {
        return flag;
    }
    notice(format!(
        "{}: {}",
        locale.pick(
            "O Android vai abrir sem som. Para ter som, instale estas bibliotecas do sistema e reinicie o Android",
            "Android will open without sound. For sound, install these system libraries and restart Android",
            "Android se abrirá sin sonido. Para tener sonido, instala estas bibliotecas del sistema y reinicia Android",
        ),
        missing.join(", ")
    ));
    "-no-window"
}

/// The libraries of the windowed engine and of its X11 window plugin that the
/// system lacks, as `ldd` resolves them with the engine's own library folders.
fn missing_window_libraries(emulator: &Path) -> Vec<String> {
    let Some(root) = emulator.parent() else {
        return Vec::new();
    };
    let lib = root.join("lib64");
    let Ok(library_path) = env::join_paths([lib.clone(), lib.join("qt").join("lib")]) else {
        return Vec::new();
    };
    let mut missing = Vec::new();
    for binary in [
        root.join("qemu")
            .join("linux-x86_64")
            .join("qemu-system-x86_64"),
        lib.join("qt")
            .join("plugins")
            .join("platforms")
            .join("libqxcbAndroidEmu.so"),
    ] {
        if !binary.is_file() {
            continue;
        }
        let Ok(output) = Command::new("ldd")
            .arg(&binary)
            .env("LD_LIBRARY_PATH", &library_path)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
        else {
            return Vec::new();
        };
        for name in libraries_not_found(&String::from_utf8_lossy(&output.stdout)) {
            if !missing.contains(&name) {
                missing.push(name);
            }
        }
    }
    missing
}

/// `libxkbfile.so.1 => not found` lines of `ldd`'s output.
fn libraries_not_found(ldd: &str) -> Vec<String> {
    ldd.lines()
        .filter_map(|line| {
            let (name, target) = line.trim().split_once("=>")?;
            target
                .trim()
                .starts_with("not found")
                .then(|| name.trim().to_owned())
        })
        .collect()
}

/// Whether an engine started with these arguments can play sound itself.
fn engine_plays_sound<'a>(args: impl IntoIterator<Item = &'a OsStr>) -> bool {
    !args.into_iter().any(|arg| arg == "-no-window")
}

/// Whether Android has the engine's sound in the RustEmuDroid panel. The
/// settings read it so their text follows how the engine is really started.
#[cfg(feature = "ui")]
pub(crate) fn panel_engine_plays_sound() -> bool {
    // Both Windows panels keep the engine's window, so the choice does not matter.
    engine_plays_sound(panel_window_flag(false).map(OsStr::new))
}

fn apply_audio_plan(command: &mut Command, plan: &audio_output::Plan) {
    for (variable, value) in &plan.set_env {
        command.env(variable, value);
    }
    if plan.no_audio && !command.get_args().any(|arg| arg == "-no-audio") {
        command.arg("-no-audio");
    }
}

fn matching_standalone_image(root: &Path, system: &Path) -> bool {
    root.join(STANDALONE_EMULATOR).is_file()
        && same_directory(&root.join(STANDALONE_IMAGE), system)
        && is_standalone_image(system)
}

pub fn boot(
    sdk: &Sdk,
    profile: &Profile,
    options: BootOptions,
    stop: &AtomicBool,
    mut notify: impl FnMut(BootEvent),
) -> Result<()> {
    let BootOptions {
        gpu,
        hardware,
        uma_vulkan,
        guest_drivers,
        vulkan_cache_runtime,
        performance_engine,
        performance_power,
        engine,
        headless,
        check,
        embedded,
        engine_panel,
        timeout,
        game,
        game_profiles,
        gpu_identity,
        device,
        gles32,
        mute,
    } = options;
    if stop.load(Ordering::Acquire) {
        return Ok(());
    }
    sdk.validate_boot_mode(engine, gpu)?;
    profile.ensure_writable_location()?;
    let system_dir = profile.system_dir(sdk)?;
    // This guest Vulkan HAL uses the shared RX/TX extensions of the matching goldfish pipe.
    let installed = sdk.matching_runtime(
        &system_dir,
        engine,
        gpu,
        cfg!(windows)
            .then(|| standalone_install_of_image(&system_dir))
            .flatten(),
    )?;
    let runtime = installed.as_deref();
    if let Some(root) = runtime {
        // Never silent: the user sees which engine runs this profile.
        notify(BootEvent::Message(format!(
            "{} {}",
            sdk.locale.pick(
                "Motor da instalação independente escolhida para este perfil:",
                "Engine of the standalone installation chosen for this profile:",
                "Motor de la instalación independiente elegida para este perfil:",
            ),
            root.display()
        )));
    }
    let sdk_image = runtime.is_none() && !is_standalone_image(&system_dir);
    // Posted once this session owns the profile.
    let mut verified = None;
    let performance = performance_engine.as_ref().and_then(|choice| {
        match performance::select(&choice.path, sdk_image, gpu, sdk.locale) {
            Ok(selected) => {
                verified = Some(performance::verified_message(
                    &selected.manifest,
                    sdk.locale,
                ));
                let capabilities = &selected.manifest.capabilities;
                let fits = performance::placement_fits(
                    performance::physical_cores(),
                    performance::avd_vcpus(&profile.avd_home.join(format!("{AVD}.avd"))),
                );
                let plan = performance::Plan::new(&choice.options, capabilities, fits);
                Some((selected.sdk, plan))
            }
            Err(error) => {
                notify(BootEvent::Message(performance::fallback_message(
                    sdk.locale,
                    &error.to_string(),
                )));
                None
            }
        }
    });
    let cache_sdk = vulkan_cache_runtime
        .as_deref()
        .filter(|_| performance_engine.is_none())
        .map(|path| cached_runtime::select(path, sdk_image, gpu, sdk.locale))
        .transpose()?;
    let plan = performance.as_ref().map(|(_, plan)| plan);
    let engine_sdk = performance
        .as_ref()
        .map(|(engine, _)| engine)
        .or(cache_sdk.as_ref())
        .unwrap_or(sdk);
    let gaming;
    let profile = if runtime.is_some() {
        gaming = Profile::localized(profile.root.join("gaming"), sdk.locale);
        gaming.init_disk(
            SystemImage::from_dir_localized(system_dir.clone(), sdk.locale)?,
            true,
        )?;
        &gaming
    } else {
        profile
    };
    let compat_egl = runtime.is_none() && is_standalone_image(&system_dir);
    // Keep this handle for the entire boot/session. The OS releases its lock on exit.
    let lease = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(profile.root.join("vm-session.lock"))?;
    match lock_soon(&lease) {
        Ok(()) => {}
        Err(fs::TryLockError::WouldBlock) => {
            return Err(sdk
                .locale
                .pick(
                    "Este perfil já está em uso por outra sessão do RustEmuDroid.",
                    "Another RustEmuDroid session is using this profile.",
                    "Otra sesión de RustEmuDroid está usando este perfil.",
                )
                .into());
        }
        Err(fs::TryLockError::Error(error)) => return Err(error.into()),
    }
    if let Some(verified) = verified {
        notify(BootEvent::Message(verified));
    }
    // Apply or restore the preset's config.ini keys while this session owns the profile.
    // Profiles that never used the preset are left untouched.
    if let Err(error) = performance::sync_avd_config(
        &profile.avd_home.join(format!("{AVD}.avd")),
        &performance::avd_settings(plan),
        sdk.locale,
    ) {
        if plan.is_some() {
            return Err(error);
        }
        notify(BootEvent::Message(format!(
            "{}: {error}",
            sdk.locale.pick(
                "Não foi possível restaurar as chaves do motor de desempenho no config.ini",
                "Could not restore the performance engine keys in config.ini",
                "No se han podido restaurar las claves del motor de rendimiento en config.ini",
            )
        )));
    }
    // Held until boot() returns, which also covers every error path.
    #[cfg(windows)]
    let power_api = power::System;
    #[cfg(windows)]
    let _power = match power::default_dir().filter(|_| performance_power) {
        Some(dir) => match power::acquire(&power_api, &dir) {
            Ok(Some(lease)) => {
                // A later session only adds a lease: say so only if the mode is on now.
                if lease.overlay_active() {
                    notify(BootEvent::Message(
                    sdk.locale
                        .pick(
                            "Modo de energia de melhor desempenho do Windows ativado enquanto o Android estiver aberto.",
                            "Windows best performance power mode is on while Android runs.",
                            "Modo de energía de máximo rendimiento de Windows activado mientras Android esté abierto.",
                        )
                        .into(),
                    ));
                }
                Some(lease)
            }
            // On battery power the overlay is skipped without a message.
            Ok(None) => None,
            Err(error) => {
                notify(BootEvent::Message(format!(
                    "{}: {error}",
                    sdk.locale.pick(
                        "Não foi possível ativar o modo de energia de melhor desempenho",
                        "Could not turn on the best performance power mode",
                        "No se ha podido activar el modo de energía de máximo rendimiento",
                    )
                )));
                None
            }
        },
        None => None,
    };
    #[cfg(not(windows))]
    let _ = performance_power;
    // The WHPX user APIC and guest XSAVE workaround were needed on hosts whose
    // processor reports this vendor.
    let whpx_workaround = runtime.is_some()
        && env::var("PROCESSOR_IDENTIFIER").is_ok_and(|id| id.contains("AuthenticAMD"));
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
    let log_path = profile
        .root
        .join(format!("boot-{stamp}-{}.log", std::process::id()));
    let log = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&log_path)?;
    let mut command = if let Some(root) = runtime {
        let mut cmd = Command::new(root.join(STANDALONE_EMULATOR));
        let mut paths: Vec<_> = [
            "lib64/qt/lib",
            "lib64",
            "lib64/gles_swiftshader",
            "lib64/vulkan",
            "",
        ]
        .iter()
        .map(|p| root.join(p))
        .collect();
        if let Some(path) = env::var_os("PATH") {
            paths.extend(env::split_paths(&path));
        }
        cmd.current_dir(&profile.root)
            .env("PATH", env::join_paths(paths)?)
            .env_remove("KEMU_UI")
            .env_remove("KEMU_INSTANCE_HANDLE")
            .env_remove("KEMU_INSTANCE")
            .env("ANDROID_EMULATOR_LAUNCHER_DIR", root)
            .env("QT_PLUGIN_PATH", root.join("lib64/qt/plugins"))
            .env("QT_QPA_PLATFORM_PLUGIN_PATH", root.join("lib64/qt/plugins"))
            .args([
                "-no-boot-anim",
                "-crash-report-mode",
                "disabled",
                "-feature",
                "GuestAngle,VulkanBatchedDescriptorSetUpdate,-MultiDisplay",
            ]);
        if whpx_workaround && env::var_os("KEMU_WHPX_APIC").is_none() {
            cmd.env("KEMU_WHPX_APIC", "user");
        }
        cmd
    } else {
        let mut cmd = Command::new(&engine_sdk.emulator);
        if let Some(plan) = plan {
            plan.apply(&mut cmd);
        } else if cache_sdk.is_some() {
            cmd.env("RUSTEMUDROID_QA_VULKAN_CACHED_HOST", "1")
                .env_remove("RUSTEMUDROID_QA_WHPX_SYNC_TSC");
        }
        if embedded || headless {
            // The SDK can block before ADB starts to ask about a previous crash.
            // The launcher and QEMU both inherit this session-local setting.
            cmd.env("ANDROID_EMU_ENABLE_CRASH_REPORTING", "0");
        }
        cmd
    };
    // The emulator launcher resolves QEMU next to its executable. Keep SDK image
    // lookup on the profile's normal root, including relative image.sysdir.1.
    let sdk_root = runtime.unwrap_or(&sdk.root);
    // A session started for a game (game profiles) runs at the game's rate.
    let game_rate = game.refresh_rate.and_then(std::num::NonZeroU16::new);
    let mut engine_hardware = hardware.clone();
    if game_rate.is_some() {
        engine_hardware.refresh_rate = game_rate;
    }
    engine_hardware.apply(&mut command, gpu);
    // The stock engine or a build of it: the Vulkan compatibility layer
    // between the engine and the Vulkan driver (`vulkan_guard`; Windows in
    // place of the loader, Linux as a layer the loader opens).
    let vulkan_guard_note = vulkan_guard::apply(
        &mut command,
        runtime.is_none(),
        &profile.root.join("lib"),
        &game.vulkan_layer,
        gpu_identity.as_deref().map(GpuIdentitySwitch::name),
        sdk.locale,
    );
    let identity_ready = cfg!(windows)
        && gpu_identity.is_some()
        && command
            .get_envs()
            .any(|(key, value)| key == gpu_identity::VARIABLE && value.is_some());
    command
        .env("ANDROID_HOME", sdk_root)
        .env("ANDROID_SDK_ROOT", sdk_root)
        .env("ANDROID_AVD_HOME", &profile.avd_home)
        .env("ANDROID_EMULATOR_HOME", &profile.user_home)
        .env("ANDROID_USER_HOME", &profile.user_home)
        .args([
            "-avd",
            AVD,
            "-accel",
            "on",
            "-gpu",
            gpu.as_str(),
            "-no-snapshot",
            "-no-metrics",
        ])
        .arg("-sysdir")
        .arg(&system_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log.try_clone()?))
        .stderr(Stdio::from(log));
    // The image's vendor partition with corrected graphics drivers, from the profile's folders.
    let wanted_model = game.device.as_deref().or(device.as_deref());
    let model = wanted_model.and_then(game_profiles::devices::find);
    let model_notes = game_profiles::devices::boot_notes(wanted_model, sdk.locale);
    let guest_drivers::Outcome {
        note: guest_drivers_note,
        model_note,
        model: device_model,
        model_ready: device_ready,
    } = guest_drivers::apply(
        &mut command,
        sdk_image,
        guest_drivers,
        model.as_ref(),
        &system_dir,
        &profile.root,
        &profile.avd_home.join(format!("{AVD}.avd")),
        sdk.locale,
    );
    let uma_vulkan_memory = uma_vulkan_applies(
        uma_vulkan,
        cfg!(windows) && runtime.is_none() && !compat_egl,
        gpu,
        &hardware.adapter,
        sdk,
        &system_dir,
    ) || game_shared_memory_applies(
        game.shared_vulkan_memory,
        cfg!(windows) && runtime.is_none() && !compat_egl,
        gpu,
        sdk,
        &system_dir,
    );
    // Linux with the affected graphics driver: keep the engine's user-pointer buffers out of
    // fork() and choose how much of the card's memory Android sees.
    let gpu_memory = runtime
        .is_none()
        .then(|| gpu_memory_linux::Decision::detect(gpu, &hardware.adapter))
        .flatten();
    let gpu_memory_applied = gpu_memory
        .as_ref()
        .map(|decision| decision.apply(&mut command, !compat_egl, sdk.locale));
    let gpu_memory_host = gpu_memory.as_ref().map(gpu_memory_linux::Decision::host);
    command.args(feature_args(
        compat_egl,
        plan,
        uma_vulkan_memory
            || gpu_memory_applied
                .as_ref()
                .is_some_and(|applied| applied.all_memory_types),
    ));
    if headless {
        // -no-window selects the stock headless QEMU. The staged cache build
        // supplies the Qt core, which also supports running with a hidden window.
        let window_flag = if cache_sdk.is_some() || plan.is_some() {
            "-qt-hide-window"
        } else {
            "-no-window"
        };
        command.args([window_flag, "-no-audio"]);
    }

    // Until the engine listens on its ports, no other session chooses any.
    let port_lease = PortLease::take(stop);
    let (port, console, adb_port) = free_port_pair()?;
    let serial = format!("emulator-{port}");
    command.arg("-port").arg(port.to_string());
    // The stock flag that hides the Qt window also keeps the engine from
    // creating its render surface, so the window stays and the panel keeps it
    // out of sight.
    let engine_window = engine_window_panel(env::var(PANEL_ENV).ok().as_deref(), engine_panel)
        && embedded
        && runtime.is_none();
    let avd = profile.avd_home.join(format!("{AVD}.avd"));
    if !engine_window && embedded {
        // Not fatal: the hidden window of this path never shows.
        let _ = restore_engine_window(&avd);
    }
    if engine_window {
        match prepare_engine_window(&avd, engine_window_at()) {
            Ok(()) => {
                command.arg("-fixed-scale");
            }
            // The window is still moved off the desktop once it shows.
            Err(error) => notify(BootEvent::Message(format!(
                "{}: {error}",
                sdk.locale.pick(
                    "Não foi possível preparar a janela do motor",
                    "Could not prepare the engine's window",
                    "No se ha podido preparar la ventana del motor",
                )
            ))),
        }
    }
    let rpc_socket = if embedded {
        let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let rpc = socket.local_addr()?.port();
        if let Some(flag) = panel_window_flag(engine_window) {
            let flag = linux_window_libraries(flag, &engine_sdk.emulator, sdk.locale, |notice| {
                notify(BootEvent::SoundNotice(notice));
            });
            command.arg(flag);
        }
        command
            .args(["-grpc-use-token", "-grpc"])
            .arg(rpc.to_string());
        // Linux reads ANDROID_EMULATOR_DISCOVERY_DIR, Windows uses LOCALAPPDATA/Temp.
        command.env("ANDROID_EMULATOR_DISCOVERY_DIR", &profile.user_home);
        Some((socket, rpc))
    } else {
        None
    };
    // After the window flags, before -qemu: everything after it goes to the engine core.
    let mut audio = audio_output::plan(
        &hardware.audio_output,
        &hardware.audio_output_name,
        || audio_output::inventory(sdk.locale),
        audio_output::Mode {
            windows: cfg!(windows),
            embedded,
            headless,
            engine_sound: engine_plays_sound(command.get_args()),
        },
        sdk.locale,
    );
    if mute {
        audio = audio_output::Plan {
            no_audio: true,
            messages: vec![
                sdk.locale
                    .pick(
                        "Som do Android desligado nesta instância.",
                        "Android's sound is off in this instance.",
                        "Sonido de Android desactivado en esta instancia.",
                    )
                    .into(),
            ],
            ..Default::default()
        };
    }
    apply_audio_plan(&mut command, &audio);
    for message in &audio.messages {
        notify(BootEvent::Message(message.clone()));
    }
    if let Some(notice) = &audio.notice {
        notify(BootEvent::SoundNotice(notice.clone()));
    }
    #[cfg(feature = "ui")]
    let audio_output = audio.client_endpoint;
    if compat_egl {
        command.args(["-qemu", "-append", "androidboot.hardwareegl=emulation"]);
    } else if whpx_workaround {
        command.args(["-qemu", "-append", "noxsaves"]);
    }
    let rpc = rpc_socket.map(|(_, rpc)| rpc);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // ADB is shared with other emulators. Start its server outside the private VM job.
        let mut adb = RunningProcess(
            Command::new(&sdk.adb)
                .arg("start-server")
                .creation_flags(0x08000000)
                .stdout(Stdio::null())
                .spawn()?,
        );
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            if stop.load(Ordering::Acquire) {
                return Ok(());
            }
            if let Some(status) = adb.0.try_wait()? {
                if !status.success() {
                    return Err(format!(
                        "{}: {status}",
                        sdk.locale.pick(
                            "Falha ao iniciar o ADB",
                            "Could not start ADB",
                            "No se ha podido iniciar ADB"
                        )
                    )
                    .into());
                }
                break;
            }
            if Instant::now() >= deadline {
                return Err(sdk
                    .locale
                    .pick(
                        "O servidor ADB não respondeu ao iniciar.",
                        "The ADB server did not respond during startup.",
                        "El servidor ADB no ha respondido durante el arranque.",
                    )
                    .into());
            }
            sleep(Duration::from_millis(100));
        }
    }
    if stop.load(Ordering::Acquire) {
        return Ok(());
    }
    drop((console, adb_port));
    let mut vm = RunningProcess(command.spawn()?);
    #[cfg(windows)]
    let _job = vm_job(&vm.0).map_err(|error| {
        format!(
            "{}: {error}",
            sdk.locale.pick(
                "Falha ao vincular a VM ao launcher",
                "Could not attach the VM to the launcher",
                "No se ha podido vincular la VM al cliente"
            )
        )
    })?;
    port_lease.release_when_listening(port, &mut vm, stop);

    notify(BootEvent::Starting(format!(
        "{} {AVD} / {serial}. {}: {}. Log: {}",
        sdk.locale.pick("Iniciando", "Starting", "Iniciando"),
        sdk.locale.pick("Motor", "Engine", "Motor"),
        command.get_program().to_string_lossy(),
        log_path.display()
    )));
    if let Some(rpc) = rpc {
        notify(BootEvent::Display {
            console: port,
            rpc,
            avd: profile.avd_home.join(format!("{AVD}.avd")),
            #[cfg(feature = "ui")]
            adb: sdk.adb.clone(),
            #[cfg(feature = "ui")]
            engine_window: engine_window.then(|| vm.0.id()),
            #[cfg(feature = "ui")]
            audio_output: audio_output.clone(),
        });
    }
    if let Some(applied) = gpu_memory_applied {
        notify(BootEvent::Message(applied.note));
    }
    if let Some(note) = vulkan_guard_note {
        notify(BootEvent::Message(note));
    }
    if let Some(note) = guest_drivers_note {
        notify(BootEvent::Message(note));
    }
    if let Some(note) = model_note {
        notify(BootEvent::Message(note));
    }
    for note in model_notes {
        notify(BootEvent::Message(note));
    }
    let start = Instant::now();
    let mut guest_graphics_ready = !compat_egl;
    let expected_avd = profile.avd_home.join(format!("{AVD}.avd"));
    // Linux: the engine explains a lost graphics device or a KVM error only in
    // its log. Each poll reads what was appended since the previous one.
    let mut faults = engine_faults::LogWatch::new(cfg!(target_os = "linux"));
    while start.elapsed() < timeout {
        if stop.load(Ordering::Acquire) {
            break;
        }
        if let Some(status) = vm.0.try_wait()? {
            return Err(faults
                .exit_error(
                    &log_path,
                    status,
                    sdk.locale.pick(
                        "Emulador encerrou antes do boot",
                        "Emulator exited before boot",
                        "El emulador se cerró antes del arranque",
                    ),
                    gpu_memory_host,
                    sdk.locale,
                )
                .into());
        }
        faults.poll(&log_path);
        if let Some(notice) = faults.stall_notice(sdk.locale) {
            notify(BootEvent::Message(notice));
        }
        if let Some(error) = faults.frozen_error(&log_path, gpu_memory_host, sdk.locale) {
            stop_frozen_vm(sdk, &serial, &expected_avd, &mut vm);
            return Err(error.into());
        }
        if !owns_console(sdk, &serial, &expected_avd) {
            sleep(POLL_INTERVAL);
            continue;
        }
        if !guest_graphics_ready {
            // This property is stored on the prototype's writable data disk.
            guest_graphics_ready = adb_output(
                sdk,
                &serial,
                [
                    "shell",
                    "su",
                    "0",
                    "setprop",
                    "persist.graphics.egl",
                    "emulation",
                ],
            )
            .is_some();
        }
        if guest_graphics_ready
            && adb_output(sdk, &serial, ["shell", "getprop", "sys.boot_completed"])
                .is_some_and(|output| output.trim() == "1")
        {
            if cache_sdk.is_some() {
                let activated = fs::read(&log_path).is_ok_and(|log| {
                    String::from_utf8_lossy(&log)
                        .contains("RustEmuDroid QA: requested cached Vulkan host allocations")
                });
                if !activated {
                    if stop_owned_vm(sdk, &serial, &expected_avd) {
                        let _ = wait_for_exit(&mut vm.0, Duration::from_secs(15));
                    }
                    return Err(format!(
                        "{} {}",
                        sdk.locale.pick(
                            "O motor iniciou sem confirmar o cache Vulkan. Consulte",
                            "The engine started without confirming Vulkan caching. See",
                            "El motor arrancó sin confirmar la caché Vulkan. Consulta",
                        ),
                        log_path.display(),
                    )
                    .into());
                }
                notify(BootEvent::Message(
                    sdk.locale
                        .pick(
                            "Cache de memória Vulkan ativado pelo motor.",
                            "Engine enabled Vulkan memory caching.",
                            "El motor activó la caché de memoria Vulkan.",
                        )
                        .into(),
                ));
            }
            // Checked once now; if a proof line is still missing (some gates print
            // on first use, and older engines buffer stderr), the session loop
            // keeps looking for a bounded time. Boot is never held back for it.
            let mut confirmation = plan.map(|_| performance::Confirmation::new(Instant::now()));
            // Returns whether the result is still open.
            let mut confirm = |last: bool, notify: &mut dyn FnMut(BootEvent)| {
                let (Some(plan), Some(pending)) = (plan, confirmation.as_mut()) else {
                    return false;
                };
                let contents = fs::read(&log_path)
                    .map(|log| String::from_utf8_lossy(&log).into_owned())
                    .unwrap_or_default();
                let mut cmdline = || adb_output(sdk, &serial, ["shell", "cat", "/proc/cmdline"]);
                if let Some(inactive) =
                    pending.check(plan, Instant::now(), &contents, &mut cmdline, last)
                {
                    notify(BootEvent::Message(
                        plan.status(&inactive, &contents, sdk.locale, &log_path),
                    ));
                    confirmation = None;
                    return false;
                }
                true
            };
            confirm(false, &mut notify);
            let (card, card_name) = fs::read(&log_path)
                .map(|log| CardClass::from_engine_log(&String::from_utf8_lossy(&log)))
                .unwrap_or_default();
            let version = adb_output(
                sdk,
                &serial,
                ["shell", "getprop", "ro.build.version.release"],
            )
            .unwrap_or_else(|| "?".into());
            let api_level = adb_output(sdk, &serial, ["shell", "getprop", "ro.build.version.sdk"])
                .and_then(|level| level.trim().parse::<u16>().ok());
            let angle_ready = version.trim() == "17"
                && matches!(gpu, Gpu::Auto | Gpu::Host)
                && fs::read_to_string(system_dir.join("source.properties"))
                    .ok()
                    .is_some_and(|meta| {
                        property(&meta, "SystemImage.TagId") == Some("google_apis_playstore")
                            && property(&meta, "SystemImage.Abi") == Some("x86_64")
                    })
                && should_configure_guest_angle(&log_path, cfg!(target_os = "linux"));
            let auto_angle = game_profiles::AutoAngle {
                every_app: gles32 && angle_ready,
                device_model: device_model.is_some(),
            };
            if gles32 && !angle_ready {
                notify(BootEvent::Message(gles32_unavailable(sdk.locale)));
            }
            if angle_ready {
                // Game profiles: Android's per-app OpenGL ES driver for each
                // game, set before any of them opens, and the games of an
                // engine that needs ANGLE, found by its library in their
                // APKs (every app the user installed with the instance's
                // OpenGL ES 3.2 option).
                let installed = if game_profiles.enabled() || auto_angle.every_app {
                    angle_choices::scan(
                        &mut |script| {
                            bounded_adb_within(
                                Command::new(&sdk.adb).args(["-s", &serial, "shell", script]),
                                Duration::from_secs(30),
                            )
                        },
                        &expected_avd,
                        &[],
                    )
                    // Without the list, the apps that already have the
                    // option's choice keep it until the next boot.
                    .or_else(|| {
                        auto_angle.every_app.then(|| {
                            angle_choices::record(&expected_avd)
                                .into_iter()
                                .map(|package| (package, angle_choices::Engine::None))
                                .collect()
                        })
                    })
                    .unwrap_or_default()
                } else {
                    Default::default()
                };
                let (angle, back) = game_profiles.guest_drivers(card, &installed, auto_angle);
                let outcome = angle_choices::apply(
                    &mut |script| adb_output(sdk, &serial, ["shell", script]),
                    &expected_avd,
                    &angle,
                    &back,
                );
                match &outcome {
                    Some(angle_choices::Outcome::Applied { removed, .. }) => {
                        notify(BootEvent::Message(format!(
                            "{}: {}",
                            sdk.locale.pick(
                                "Perfis de jogos: OpenGL ES pelo ANGLE sobre Vulkan para",
                                "Game profiles: OpenGL ES through ANGLE over Vulkan for",
                                "Perfiles de juegos: OpenGL ES mediante ANGLE sobre Vulkan para",
                            ),
                            if angle.is_empty() {
                                "-".to_owned()
                            } else {
                                angle.join(", ")
                            }
                        )));
                        if !removed.is_empty() {
                            notify(BootEvent::Message(format!(
                                "{}: {}",
                                sdk.locale.pick(
                                    "Perfis de jogos: driver OpenGL ES próprio do Android de volta para",
                                    "Game profiles: Android's own OpenGL ES driver back for",
                                    "Perfiles de juegos: controlador OpenGL ES propio de Android de nuevo para",
                                ),
                                removed.join(", ")
                            )));
                        }
                    }
                    None => notify(BootEvent::Message(
                        sdk.locale
                            .pick(
                                "Perfis de jogos: não foi possível configurar o driver OpenGL ES dos jogos.",
                                "Game profiles: could not configure the games' OpenGL ES driver.",
                                "Perfiles de juegos: no se ha podido configurar el controlador OpenGL ES de los juegos.",
                            )
                            .into(),
                    )),
                    _ => {}
                }
                if auto_angle.every_app && outcome.is_some() {
                    // Installed apps only: profile entries list games that may be absent.
                    let apps = angle
                        .iter()
                        .filter(|package| installed.contains_key(*package))
                        .count();
                    notify(BootEvent::Message(gles32_note(apps, sdk.locale)));
                }
            }
            let older = api_level.filter(|&api| api <= OLDER_ANDROID_API);
            if let Some(api) = older
                && game_profiles.enabled()
            {
                notify(BootEvent::Message(older_angle_note(api, sdk.locale)));
            }
            if hardware.arm_lite && is_standalone_image(&system_dir) && version.trim() == "16" {
                let bridge = adb_output(
                    sdk,
                    &serial,
                    ["shell", "getprop", "ro.dalvik.vm.native.bridge"],
                );
                if bridge.as_deref().map(str::trim) == Some("libberberis_arm64.so") {
                    const MODE: &str = "lite-translate-or-interpret";
                    let applied = adb_output(
                        sdk,
                        &serial,
                        ["shell", "su", "0", "setprop", "berberis.mode", MODE],
                    )
                    .and_then(|_| adb_output(sdk, &serial, ["shell", "getprop", "berberis.mode"]))
                    .is_some_and(|value| value.trim() == MODE);
                    notify(BootEvent::Message(
                        if applied {
                            sdk.locale.pick(
                                "Tradução ARM leve ativada para este boot.",
                                "Lightweight ARM translation enabled for this boot.",
                                "Traducción ARM ligera activada en este arranque.",
                            )
                        } else {
                            sdk.locale.pick(
                                "O Android não permitiu ativar a tradução ARM leve.",
                                "Android could not enable lightweight ARM translation.",
                                "Android no ha podido activar la traducción ARM ligera.",
                            )
                        }
                        .into(),
                    ));
                }
            }
            // A session for a game applies its rate's floor only while the
            // game is in front (the client does that); otherwise as saved.
            let refresh = refresh::boot(
                sdk,
                &serial,
                &expected_avd,
                if game_rate.is_some() {
                    None
                } else {
                    hardware.refresh_rate
                },
                &mut notify,
            );
            let vsync = adb_output(sdk, &serial, ["shell", "getprop", "ro.boot.qemu.vsync"])
                .and_then(|rate| rate.trim().parse::<u16>().ok());
            notify(BootEvent::Session(SessionFacts {
                card,
                card_name: card_name.clone(),
                boot: BootNeeds {
                    shared_vulkan_memory: uma_vulkan_memory,
                    vulkan_layer: game.vulkan_layer.clone(),
                    refresh_rate: vsync,
                    device: device_model.clone(),
                },
                identity_ready,
                angle_ready,
                gles32: auto_angle.every_app,
                device_ready,
                high_refresh_ready: api_level.is_some_and(|api| api >= refresh::HIGH_REFRESH_API),
            }));
            notify(BootEvent::Ready(format!(
                "{} {:.1}s ({serial}, Android {}, sys.boot_completed=1).",
                sdk.locale.pick(
                    "Boot confirmado em",
                    "Boot confirmed in",
                    "Arranque confirmado en"
                ),
                start.elapsed().as_secs_f64(),
                version.trim()
            )));
            if let Some(fingerprint) =
                adb_output(sdk, &serial, ["shell", "getprop", "ro.build.fingerprint"])
            {
                notify(BootEvent::Message(format!(
                    "{}: {}",
                    sdk.locale
                        .pick("Imagem Android", "Android image", "Imagen Android"),
                    fingerprint.trim()
                )));
            }

            if check {
                // Headless check: finish the bounded confirmation before shutting down.
                while confirm(stop.load(Ordering::Acquire), &mut notify) {
                    sleep(POLL_INTERVAL);
                }
            } else {
                loop {
                    confirm(false, &mut notify);
                    if let Some(status) = vm.0.try_wait()? {
                        // Everything the engine buffered is in the log now.
                        confirm(true, &mut notify);
                        if status.success() {
                            return Ok(());
                        }
                        // A code with a known cause explains more than the bare words.
                        let fallback = engine_faults::exit_code_reason(status.code(), sdk.locale)
                            .unwrap_or_else(|| {
                                sdk.locale.pick(
                                    "Motor encerrou",
                                    "Engine exited",
                                    "El motor se cerró",
                                )
                            });
                        return Err(faults
                            .exit_error(&log_path, status, fallback, gpu_memory_host, sdk.locale)
                            .into());
                    }
                    if stop.load(Ordering::Acquire) {
                        break;
                    }
                    faults.poll(&log_path);
                    if let Some(notice) = faults.stall_notice(sdk.locale) {
                        notify(BootEvent::Message(notice));
                    }
                    if let Some(error) = faults.frozen_error(&log_path, gpu_memory_host, sdk.locale)
                    {
                        // Android no longer runs although the engine process is alive.
                        confirm(true, &mut notify);
                        stop_frozen_vm(sdk, &serial, &expected_avd, &mut vm);
                        return Err(error.into());
                    }
                    sleep(POLL_INTERVAL);
                }
            }
            confirm(true, &mut notify);
            refresh::shutdown(refresh, sdk, &serial, &expected_avd, &mut notify);
            if !stop_owned_vm(sdk, &serial, &expected_avd) {
                return Err(sdk
                    .locale
                    .pick(
                        "Falha ao pedir o encerramento normal da VM.",
                        "Could not request a clean VM shutdown.",
                        "Error al solicitar el apagado de la VM.",
                    )
                    .into());
            }
            if !wait_for_exit(&mut vm.0, Duration::from_secs(15))? {
                return Err(sdk
                    .locale
                    .pick(
                        "A VM não encerrou após o pedido de desligamento.",
                        "The VM did not exit after the shutdown request.",
                        "La VM sigue activa después de solicitar el apagado.",
                    )
                    .into());
            }
            return Ok(());
        }
        sleep(POLL_INTERVAL);
    }

    if stop_owned_vm(sdk, &serial, &expected_avd) {
        let _ = wait_for_exit(&mut vm.0, Duration::from_secs(10));
    }
    if stop.load(Ordering::Acquire) {
        return Ok(());
    }
    Err(format!(
        "{} ({serial}): {}",
        sdk.locale.pick(
            "Tempo limite de boot excedido",
            "Boot timed out",
            "Se ha agotado el tiempo de arranque"
        ),
        log_path.display()
    )
    .into())
}

fn owns_console(sdk: &Sdk, serial: &str, expected: &Path) -> bool {
    adb_output(sdk, serial, ["emu", "avd", "path"])
        .is_some_and(|output| output.lines().next().map(str::trim).map(Path::new) == Some(expected))
}

fn stop_owned_vm(sdk: &Sdk, serial: &str, expected: &Path) -> bool {
    if !owns_console(sdk, serial, expected) {
        return false;
    }
    // emu kill can power off before recent APK and preference writes reach the virtual disk.
    // During early boot the shell may still be unavailable. adb_output bounds that wait.
    let _ = adb_output(sdk, serial, ["shell", "sync"]);
    owns_console(sdk, serial, expected) && adb_output(sdk, serial, ["emu", "kill"]).is_some()
}

/// Ends a VM whose engine reported a KVM error: its process is alive but
/// Android no longer runs. The normal request comes first; an engine that does
/// not answer it is ended when its `RunningProcess` is dropped.
fn stop_frozen_vm(sdk: &Sdk, serial: &str, expected: &Path, vm: &mut RunningProcess) {
    if stop_owned_vm(sdk, serial, expected) {
        let _ = wait_for_exit(&mut vm.0, Duration::from_secs(15));
    }
}

fn adb_output(
    sdk: &Sdk,
    serial: &str,
    args: impl IntoIterator<Item = impl AsRef<OsStr>>,
) -> Option<String> {
    bounded_adb(Command::new(&sdk.adb).args(["-s", serial]).args(args))
}

pub(crate) fn bounded_adb(command: &mut Command) -> Option<String> {
    bounded_adb_within(command, Duration::from_secs(4))
}

/// [`bounded_adb`] for a command that may take up to `timeout`.
pub(crate) fn bounded_adb_within(command: &mut Command, timeout: Duration) -> Option<String> {
    use std::io::Read;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = RunningProcess(
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?,
    );
    let stdout = child.0.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    // Drain the pipe while adb is running: a layer list may exceed a Windows pipe buffer.
    std::thread::spawn(move || {
        let mut output = String::new();
        let read = stdout.take(1024 * 1024).read_to_string(&mut output);
        let _ = tx.send(read.ok().filter(|&size| size < 1024 * 1024).map(|_| output));
    });
    let start = Instant::now();
    let output = rx.recv_timeout(timeout).ok()??;
    if !wait_for_exit(&mut child.0, timeout.saturating_sub(start.elapsed())).ok()? {
        return None;
    }
    child.0.wait().ok()?.success().then_some(output)
}

fn wait_for_exit(child: &mut Child, timeout: Duration) -> io::Result<bool> {
    let start = Instant::now();
    loop {
        if child.try_wait()?.is_some() {
            return Ok(true);
        }
        if start.elapsed() >= timeout {
            return Ok(false);
        }
        sleep(Duration::from_millis(100));
    }
}

struct RunningProcess(Child);

#[cfg(windows)]
fn vm_job(child: &Child) -> io::Result<std::os::windows::io::OwnedHandle> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };
    // An unnamed, non-inheritable handle ties the VM to this launcher even if a
    // native fault prevents Rust destructors from running. Normal shutdown still uses ADB.
    unsafe {
        let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let job = OwnedHandle::from_raw_handle(handle);
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectExtendedLimitInformation,
            (&raw const info).cast(),
            std::mem::size_of_val(&info) as u32,
        ) == 0
            || AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(job)
    }
}

impl Drop for RunningProcess {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Engine, Gpu, Locale, RuntimeKind, STANDALONE_EMULATOR, STANDALONE_IMAGE, Sdk, SystemImage,
        env, fs, parse_image, property,
    };
    use std::path::{Path, PathBuf};

    struct TestRoot(PathBuf);

    #[test]
    fn an_older_image_is_known_by_its_api_level_and_named_in_plain_words() {
        use super::{OLDER_ANDROID_API, android_name, image_api_level, older_angle_note};
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(image_api_level(dir.path()), None);
        // An image folder from the SDK describes its package; build.prop is the fallback.
        fs::write(dir.path().join("build.prop"), "ro.build.version.sdk=30\n").unwrap();
        assert_eq!(image_api_level(dir.path()), Some(30));
        fs::write(
            dir.path().join("source.properties"),
            "Pkg.Desc=x\nAndroidVersion.ApiLevel=37.0\n",
        )
        .unwrap();
        assert_eq!(image_api_level(dir.path()), Some(37));
        assert_eq!(android_name(OLDER_ANDROID_API), "Android 11");
        assert_eq!(android_name(26), "Android (API 26)");
        #[cfg(feature = "ui")]
        {
            use super::profile_api_level;
            let state = dir.path().join("profile");
            // A new profile: the image it is about to be made with.
            assert_eq!(profile_api_level(&state, Some(dir.path())), Some(37));
            assert_eq!(profile_api_level(&state, None), None);
            fs::create_dir_all(state.join("avd")).unwrap();
            fs::write(
                state.join("avd/RustEmuDroid.ini"),
                "path=x\ntarget=android-30\n",
            )
            .unwrap();
            // A profile already made: its own image.
            assert_eq!(profile_api_level(&state, Some(dir.path())), Some(30));
        }
        let notes: Vec<_> = [Locale::PtBr, Locale::EnUs, Locale::EsEs]
            .into_iter()
            .map(|locale| older_angle_note(30, locale))
            .collect();
        assert!(notes.iter().all(|n| n.contains("Android 11, API 30")));
        assert!(notes[1].starts_with("Game profiles: the per-game OpenGL ES driver (ANGLE)"));
        assert!(notes[0] != notes[1] && notes[1] != notes[2] && notes[0] != notes[2]);
    }

    #[test]
    fn audio_plan_sets_the_engine_environment_and_flag_once() {
        use super::{Command, apply_audio_plan, audio_output::Plan};
        use std::ffi::OsStr;
        let mut command = Command::new("emulator");
        command.args(["-avd", "RustEmuDroid"]);
        // The system default: the engine's arguments and environment stay as they are.
        apply_audio_plan(&mut command, &Plan::default());
        assert_eq!(command.get_envs().count(), 0);
        assert_eq!(command.get_args().count(), 2);

        apply_audio_plan(
            &mut command,
            &Plan {
                set_env: vec![("QEMU_PA_SINK", "output.usb".into())],
                ..Default::default()
            },
        );
        let envs: Vec<_> = command.get_envs().collect();
        assert_eq!(
            envs,
            [(OsStr::new("QEMU_PA_SINK"), Some(OsStr::new("output.usb")))]
        );
        assert!(!command.get_args().any(|arg| arg == "-no-audio"));

        let windows = Plan {
            no_audio: true,
            client_endpoint: Some(super::audio_output::Device {
                id: "{0.0.0.00000000}.{bbbb}".into(),
                name: "Headphones (USB)".into(),
            }),
            ..Default::default()
        };
        let count =
            |command: &Command| command.get_args().filter(|arg| *arg == "-no-audio").count();
        apply_audio_plan(&mut command, &windows);
        assert_eq!(count(&command), 1);
        // A boot check already passes -no-audio; it is not repeated.
        apply_audio_plan(&mut command, &windows);
        assert_eq!(count(&command), 1);
    }

    #[test]
    fn engine_sound_follows_the_window_flag_of_the_launch() {
        use super::engine_plays_sound;
        use std::ffi::OsStr;
        let sound =
            |args: &[&'static str]| engine_plays_sound(args.iter().map(|arg| OsStr::new(*arg)));
        assert!(!sound(&["-avd", "x", "-no-window"]));
        assert!(sound(&["-avd", "x", "-qt-hide-window"]));
        assert!(sound(&["-avd", "x"]));
        // The settings text reads the same decision as the panel's launch.
        #[cfg(feature = "ui")]
        for engine_window in [false, true] {
            assert_eq!(
                super::panel_engine_plays_sound(),
                super::panel_window_flag(engine_window) != Some("-no-window")
            );
        }
    }

    #[test]
    fn missing_libraries_are_read_from_ldd() {
        let ldd = "\tlinux-vdso.so.1 (0x00007ffd)\n\
                   \tlibpulse.so.0 => /lib/x86_64-linux-gnu/libpulse.so.0 (0x0000)\n\
                   \tlibxkbfile.so.1 => not found\n\
                   \tlibSM.so.6 => not found\n\
                   \t/lib64/ld-linux-x86-64.so.2 (0x0000)\n";
        assert_eq!(
            super::libraries_not_found(ldd),
            ["libxkbfile.so.1", "libSM.so.6"]
        );
        assert!(super::libraries_not_found("").is_empty());
    }

    #[test]
    fn only_the_hidden_window_on_linux_is_checked_for_libraries() {
        // An engine folder without binaries: nothing can be found missing.
        let engine = std::path::Path::new("/nonexistent/emulator/emulator");
        for flag in ["-no-window", "-qt-hide-window"] {
            let mut told = false;
            let chosen = super::linux_window_libraries(flag, engine, Locale::EnUs, |_| told = true);
            assert_eq!(chosen, flag);
            assert!(!told);
        }
    }

    #[test]
    fn the_panel_keeps_the_engine_sound_wherever_a_window_can_exist() {
        use super::window_flag_for;
        for engine_window in [false, true] {
            if cfg!(target_os = "linux") {
                // A desktop session: hidden window, with sound.
                assert_eq!(
                    window_flag_for(engine_window, true),
                    Some("-qt-hide-window")
                );
                // No X server: only the headless engine can start.
                assert_eq!(window_flag_for(engine_window, false), Some("-no-window"));
            } else {
                for x_display in [false, true] {
                    assert_ne!(
                        window_flag_for(engine_window, x_display),
                        Some("-no-window")
                    );
                }
            }
        }
    }

    #[test]
    fn display_refresh_override_only_changes_the_selected_boot() {
        let mut hardware = super::Hardware::default();
        let mut profile_default = super::Command::new("emulator");
        hardware.apply(&mut profile_default, Gpu::Host);
        assert!(!profile_default.get_args().any(|arg| arg == "-vsync-rate"));

        hardware.refresh_rate = std::num::NonZeroU16::new(90);
        let mut requested = super::Command::new("emulator");
        hardware.apply(&mut requested, Gpu::Host);
        assert_eq!(
            requested.get_args().collect::<Vec<_>>(),
            ["-vsync-rate", "90"]
        );
    }

    #[test]
    fn sdk_acceleration_check_uses_the_windows_helper_when_present() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().join("SDK with spaces");
        for folder in ["emulator", "platform-tools"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        let suffix = env::consts::EXE_SUFFIX;
        let emulator = root.join("emulator").join(format!("emulator{suffix}"));
        let adb = root.join("platform-tools").join(format!("adb{suffix}"));
        for tool in [&emulator, &adb] {
            fs::write(tool, b"").unwrap();
        }
        let sdk = Sdk::from_root(root, RuntimeKind::Portable, Locale::EnUs).unwrap();
        let fallback = sdk.sdk_acceleration_command();
        assert_eq!(fallback.get_program(), emulator.as_os_str());
        assert_eq!(fallback.get_args().collect::<Vec<_>>(), ["-accel-check"]);

        let helper = emulator.with_file_name("emulator-check.exe");
        fs::write(&helper, b"").unwrap();
        let command = sdk.sdk_acceleration_command();
        let (program, argument) = if cfg!(windows) {
            (&helper, "accel")
        } else {
            (&emulator, "-accel-check")
        };
        assert_eq!(command.get_program(), program.as_os_str());
        assert_eq!(command.get_args().collect::<Vec<_>>(), [argument]);
    }

    #[test]
    fn first_run_points_to_runtime_setup_and_preserves_explicit_path_errors() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("Android").join("Sdk");
        for locale in [Locale::PtBr, Locale::EnUs, Locale::EsEs] {
            let discover = |configured| {
                Sdk::discover(configured, None, Some(missing.clone()), None, None, locale)
                    .err()
                    .unwrap()
                    .to_string()
            };
            let automatic = discover(None);
            let command = automatic.lines().last().unwrap();
            assert_eq!(
                command,
                if cfg!(windows) {
                    r".\rustemudroid.exe runtime-setup --image google-play"
                } else {
                    "./rustemudroid runtime-setup --image google-play"
                }
            );
            let explicit = discover(Some(missing.clone()));
            assert!(explicit.contains(missing.to_str().unwrap()));
            assert!(!explicit.contains("runtime-setup"));
        }
        fs::create_dir_all(&missing).unwrap();
        for locale in [Locale::PtBr, Locale::EnUs, Locale::EsEs] {
            let error = Sdk::discover(None, None, Some(missing.clone()), None, None, locale)
                .err()
                .unwrap()
                .to_string();
            assert!(error.contains(missing.to_str().unwrap()));
            assert!(error.lines().last().unwrap().contains("runtime-setup"));
        }
    }

    impl TestRoot {
        fn new() -> Self {
            let root = env::temp_dir().join(format!(
                "rustemudroid-runtime-test-{}-{}",
                std::process::id(),
                super::SystemTime::now()
                    .duration_since(super::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
    }

    impl Drop for TestRoot {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn file(root: &Path, name: &str, value: &str) {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, value).unwrap();
    }

    fn sdk_layout(root: &Path) {
        let suffix = env::consts::EXE_SUFFIX;
        file(root, &format!("emulator/emulator{suffix}"), "");
        file(root, &format!("platform-tools/adb{suffix}"), "");
    }

    fn standalone_layout(root: &Path) {
        file(root, STANDALONE_EMULATOR, "");
        file(root, "platform-tools/adb.exe", "");
        file(root, "system-img/system.img", "");
        file(
            root,
            "system-img/build.prop",
            "ro.system.build.fingerprint=Kemu/test\nro.product.cpu.abi=x86_64\nro.build.version.sdk=36\n",
        );
    }

    #[test]
    fn portable_runtime_precedes_implicit_installs_but_respects_overrides() {
        let dir = TestRoot::new();
        let portable = dir.0.join("runtime");
        let global = dir.0.join("global");
        let standalone = dir.0.join("standalone");
        let managed = dir.0.join("managed");
        sdk_layout(&portable);
        sdk_layout(&global);
        standalone_layout(&standalone);
        sdk_layout(&managed);
        let find = |configured| {
            Sdk::discover(
                configured,
                Some(portable.clone()),
                Some(global.clone()),
                Some(standalone.clone()),
                Some(managed.clone()),
                Locale::EnUs,
            )
        };
        assert!(find(None).unwrap().kind == RuntimeKind::Portable);
        assert!(find(Some(portable.join("emulator/.."))).unwrap().kind == RuntimeKind::Portable);
        assert!(find(Some(global.clone())).unwrap().kind == RuntimeKind::Sdk);
        assert!(find(Some(dir.0.join("missing"))).is_err());
        let adb = format!("platform-tools/adb{}", env::consts::EXE_SUFFIX);
        fs::remove_file(portable.join(&adb)).unwrap();
        assert_eq!(find(None).unwrap().root, global);
        fs::remove_file(global.join(adb)).unwrap();
        assert_eq!(find(None).unwrap().root, standalone);
        fs::remove_file(standalone.join("platform-tools/adb.exe")).unwrap();
        assert_eq!(find(None).unwrap().root, managed);
    }

    #[test]
    fn a_managed_custom_destination_remains_portable_when_selected() {
        let directory = tempfile::tempdir().unwrap();
        let external = directory.path().join("external SDK");
        let custom = directory.path().join("custom managed runtime");
        sdk_layout(&external);
        sdk_layout(&custom);
        file(
            &custom,
            "emulator/.rustemudroid-package",
            &format!("emulator\n{}\n", "a".repeat(40)),
        );
        let find = |root| {
            Sdk::discover(
                Some(root),
                None,
                Some(external.clone()),
                None,
                None,
                Locale::EnUs,
            )
            .unwrap()
        };
        assert!(!find(custom.clone()).is_portable());
        file(
            &custom,
            "platform-tools/.rustemudroid-package",
            &format!("platform-tools\n{}\n", "b".repeat(64)),
        );
        let sdk = find(custom.clone());
        assert!(sdk.is_portable());
        assert_eq!(sdk.root, custom);
        assert!(
            SystemImage::preferred(&sdk)
                .err()
                .unwrap()
                .to_string()
                .contains("runtime-setup")
        );
        let package = crate::runtime_install::ImageChoice::GooglePlay.package();
        assert!(
            SystemImage::from_sdk(&sdk, package)
                .err()
                .unwrap()
                .to_string()
                .contains("runtime-setup")
        );
        file(
            &sdk.root,
            "system-images/android-37.0/google_apis_playstore/x86_64/system.img",
            "",
        );
        assert_eq!(SystemImage::preferred(&sdk).unwrap().api, "android-37.0");
        let external = find(external.clone());
        assert!(!external.is_portable());
        assert!(
            SystemImage::preferred(&external)
                .err()
                .unwrap()
                .to_string()
                .contains("SDK Manager")
        );
    }

    #[test]
    fn standalone_engine_requires_its_matching_image_and_hardware_rendering() {
        let dir = TestRoot::new();
        let standalone = dir.0.join("installed-standalone");
        let fake = dir.0.join("other-standalone");
        standalone_layout(&standalone);
        standalone_layout(&fake);
        let sdk = Sdk::discover(
            None,
            None,
            Some(dir.0.join("missing-sdk")),
            Some(standalone.clone()),
            None,
            Locale::EnUs,
        )
        .unwrap();
        let own_image = standalone.join(STANDALONE_IMAGE);
        assert!(sdk.is_standalone());
        assert_eq!(sdk.adb, standalone.join("platform-tools/adb.exe"));
        let image = SystemImage::preferred(&sdk).unwrap();
        assert!(super::same_directory(
            Path::new(&image.location),
            &own_image
        ));
        assert_eq!(
            sdk.matching_runtime(&own_image, Engine::Auto, Gpu::Host, None)
                .unwrap(),
            Some(standalone),
        );
        let sdk_only = sdk.matching_runtime(&own_image, Engine::Sdk, Gpu::Host, None);
        assert_eq!(
            sdk_only.unwrap_err().to_string(),
            "This mode requires the Android SDK. Set its path with --sdk.",
        );
        for gpu in [Gpu::Software, Gpu::SwiftShader] {
            assert!(
                sdk.matching_runtime(&own_image, Engine::Auto, gpu, None)
                    .is_err()
            );
        }
        assert!(
            sdk.matching_runtime(&fake.join(STANDALONE_IMAGE), Engine::Auto, Gpu::Auto, None)
                .is_err()
        );
        assert!(SystemImage::from_sdk(&sdk, "system-images;android-36;default;x86_64").is_err());
    }

    #[test]
    fn a_standalone_installation_is_used_only_when_chosen() {
        let dir = TestRoot::new();
        let standalone = dir.0.join("standalone");
        let sdk_root = dir.0.join("sdk");
        standalone_layout(&standalone);
        sdk_layout(&sdk_root);
        // Nothing configured: only the variable names an installation; its
        // default folder is not looked at.
        assert_eq!(super::chosen_standalone_root(None), None);
        assert_eq!(super::chosen_standalone_root(Some("".into())), None);
        assert_eq!(
            super::chosen_standalone_root(Some(standalone.clone().into_os_string())),
            Some(standalone.clone())
        );
        let none = Sdk::discover(None, None, None, None, None, Locale::EnUs);
        assert!(none.err().unwrap().to_string().contains("runtime-setup"));

        // Its folder given as the runtime (--sdk or Settings) selects it.
        let chosen = Sdk::discover(
            Some(standalone.clone()),
            None,
            None,
            None,
            None,
            Locale::EnUs,
        )
        .unwrap();
        assert!(chosen.is_standalone());
        assert_eq!(chosen.root, standalone);
        assert!(super::is_standalone_install(&standalone));
        assert!(!super::is_standalone_install(&sdk_root));

        // A profile made from its image (init --system-dir) runs on its
        // engine; a profile on an SDK image never does.
        let image = standalone.join(STANDALONE_IMAGE);
        assert_eq!(
            super::standalone_install_of_image(&image),
            Some(standalone.clone())
        );
        let sdk_image = sdk_root.join("system-images/android-37.0/google_apis_playstore/x86_64");
        file(&sdk_image, "system.img", "");
        assert_eq!(super::standalone_install_of_image(&sdk_image), None);
        let sdk = Sdk::from_root(sdk_root, RuntimeKind::Sdk, Locale::EnUs).unwrap();
        assert_eq!(
            sdk.matching_runtime(
                &image,
                Engine::Auto,
                Gpu::Host,
                super::standalone_install_of_image(&image)
            )
            .unwrap(),
            Some(standalone)
        );
        assert_eq!(
            sdk.matching_runtime(
                &sdk_image,
                Engine::Auto,
                Gpu::Host,
                super::standalone_install_of_image(&sdk_image)
            )
            .unwrap(),
            None
        );
    }

    #[test]
    fn sdk_still_handles_explicit_engine_and_software_modes_for_standalone_image() {
        let dir = TestRoot::new();
        let sdk_root = dir.0.join("sdk");
        let standalone = dir.0.join("standalone");
        sdk_layout(&sdk_root);
        standalone_layout(&standalone);
        let sdk = Sdk::from_root(sdk_root, RuntimeKind::Sdk, Locale::EnUs).unwrap();
        let image = standalone.join(STANDALONE_IMAGE);
        let choose = |engine, gpu| {
            sdk.matching_runtime(&image, engine, gpu, Some(standalone.clone()))
                .unwrap()
        };
        assert_eq!(choose(Engine::Auto, Gpu::Auto), Some(standalone.clone()));
        assert!(choose(Engine::Sdk, Gpu::Auto).is_none());
        assert!(choose(Engine::Auto, Gpu::Software).is_none());
        assert!(!super::path_is_inside(&dir.0.join("outside"), &standalone));
        assert!(super::path_is_inside(
            &standalone.join("new/state"),
            &standalone
        ));
    }

    #[test]
    fn prefers_known_google_images_then_highest_numeric_aosp_version() {
        let dir = TestRoot::new();
        sdk_layout(&dir.0);
        let sdk = Sdk::from_root(dir.0.clone(), RuntimeKind::Portable, Locale::EnUs).unwrap();
        for level in ["9", "100", "100.2", "100.10", "999.bad"] {
            file(
                &dir.0,
                &format!("system-images/android-{level}/default/x86_64/system.img"),
                "",
            );
        }
        assert_eq!(SystemImage::preferred(&sdk).unwrap().api, "android-100.10");
        file(
            &dir.0,
            "system-images/android-35/google_apis/x86_64/system.img",
            "",
        );
        let image = SystemImage::preferred(&sdk).unwrap();
        assert_eq!(
            (image.api.as_str(), image.tag.as_str()),
            ("android-35", "google_apis")
        );
    }

    #[test]
    fn guest_angle_skips_only_a_confirmed_linux_cpu_vulkan_selection() {
        use super::should_configure_guest_angle;

        let folder = tempfile::tempdir().unwrap();
        let log = folder.path().join("boot.log");
        let cpu = "INFO | Found physical GPU 'llvmpipe (LLVM 21.1.8, 256 bits)', type: VK_PHYSICAL_DEVICE_TYPE_CPU, apiVersion: 1.4.363\n";
        let gpu = "INFO | Found physical GPU 'Integrated Test GPU', type: VK_PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU, apiVersion: 1.4.359\n";
        let choose_cpu =
            "INFO | Selecting Vulkan device: llvmpipe (LLVM 21.1.8, 256 bits), Version: 1.4.363\n";
        let choose_gpu = "INFO | Selecting Vulkan device: Integrated Test GPU, Version: 1.4.359\n";
        let choose_unknown =
            "INFO | Selecting Vulkan device: An unclassified device, Version: 1.3.0\n";

        assert!(should_configure_guest_angle(&log, true));
        for (text, expected) in [
            (format!("{cpu}{gpu}{choose_cpu}"), false),
            (format!("{cpu}{gpu}{choose_gpu}"), true),
            (format!("{cpu}{gpu}{choose_cpu}{choose_gpu}"), true),
            (format!("{cpu}{gpu}{choose_gpu}{choose_cpu}"), false),
            (format!("{cpu}{choose_unknown}"), true),
            (format!("{cpu}{choose_cpu}{choose_unknown}"), true),
            (cpu.to_owned(), true),
        ] {
            fs::write(&log, &text).unwrap();
            assert_eq!(should_configure_guest_angle(&log, true), expected, "{text}");
            assert!(should_configure_guest_angle(&log, false), "{text}");
        }

        // A matching name with conflicting device types is inconclusive.
        let conflict = cpu.replace("DEVICE_TYPE_CPU", "DEVICE_TYPE_DISCRETE_GPU");
        fs::write(&log, format!("{cpu}{conflict}{choose_cpu}")).unwrap();
        assert!(should_configure_guest_angle(&log, true));
    }

    #[cfg(feature = "ui")]
    #[test]
    fn uma_vulkan_flag_requires_explicit_opt_in_and_the_tested_sdk_profile() {
        use super::{Gpu, Locale, Sdk, feature_args, fs, uma_vulkan_applies};
        use std::process::Command;

        let dir = tempfile::tempdir().unwrap();
        let sdk = Sdk {
            root: dir.path().to_path_buf(),
            emulator: dir.path().join("emulator/emulator"),
            adb: dir.path().join("platform-tools/adb"),
            locale: Locale::default(),
            kind: super::RuntimeKind::Sdk,
        };
        let features = sdk.root.join("emulator/lib/advancedFeatures.ini");
        let image = sdk
            .root
            .join("system-images/android-37.0/google_apis_playstore/x86_64");
        fs::create_dir_all(features.parent().unwrap()).unwrap();
        fs::create_dir_all(&image).unwrap();
        fs::write(&features, "VulkanAllocateDeviceMemoryOnly = off\n").unwrap();
        fs::write(image.join("system.img"), "").unwrap();
        fs::write(
            image.join("source.properties"),
            "SystemImage.TagId=google_apis_playstore\nSystemImage.Abi=x86_64\n",
        )
        .unwrap();

        let adapter = "AMD Radeon 780M Graphics";
        let args = |enabled, windows_sdk, gpu, adapter, image: &std::path::Path| {
            let mut command = Command::new(&sdk.emulator);
            command.args(feature_args(
                false,
                None,
                uma_vulkan_applies(enabled, windows_sdk, gpu, adapter, &sdk, image),
            ));
            command
                .get_args()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        };
        for gpu in [Gpu::Host, Gpu::Auto] {
            assert_eq!(
                args(true, true, gpu, adapter, &image),
                ["-feature", "-VulkanAllocateDeviceMemoryOnly"]
            );
        }
        assert!(args(false, true, Gpu::Host, adapter, &image).is_empty());
        assert!(args(true, false, Gpu::Host, adapter, &image).is_empty());
        assert!(args(true, true, Gpu::Software, adapter, &image).is_empty());
        assert!(args(true, true, Gpu::SwiftShader, adapter, &image).is_empty());
        assert!(args(true, true, Gpu::Auto, "", &image).is_empty());
        assert!(args(true, true, Gpu::Host, "Another Integrated Graphics", &image).is_empty());
        assert!(args(true, true, Gpu::Host, adapter, &sdk.root).is_empty());
        fs::write(
            image.join("build.prop"),
            "ro.system.build.fingerprint=Kemu/test\n",
        )
        .unwrap();
        assert!(args(true, true, Gpu::Host, adapter, &image).is_empty());
        fs::remove_file(image.join("build.prop")).unwrap();
        fs::write(&features, "# VulkanAllocateDeviceMemoryOnly = off\n").unwrap();
        assert!(args(true, true, Gpu::Host, adapter, &image).is_empty());
    }

    #[test]
    fn emulator_features_share_one_argument() {
        use super::{feature_args, performance};
        let mut options = performance::PerformanceOptions::default();
        let swapchain = performance::Plan::new(&options, &performance::Capability::ALL, true);
        options.vulkan_composition = false;
        let without = performance::Plan::new(&options, &performance::Capability::ALL, true);
        for (plan, all_memory, expected) in [
            (None, false, None),
            (Some(&without), false, None),
            (None, true, Some("-VulkanAllocateDeviceMemoryOnly")),
            (
                Some(&without),
                true,
                Some("-VulkanAllocateDeviceMemoryOnly"),
            ),
            (Some(&swapchain), false, Some("VulkanNativeSwapchain")),
            (
                Some(&swapchain),
                true,
                Some("VulkanNativeSwapchain,-VulkanAllocateDeviceMemoryOnly"),
            ),
        ] {
            let args = feature_args(false, plan, all_memory);
            match expected {
                None => assert!(args.is_empty()),
                Some(list) => assert_eq!(args, ["-feature", list]),
            }
        }
        assert_eq!(
            feature_args(true, None, false),
            ["-feature", "-GuestAngle,-Vulkan,-MultiDisplay"]
        );
    }

    #[cfg(windows)]
    #[test]
    fn losing_the_vm_job_handle_terminates_its_child() {
        use std::{os::windows::process::CommandExt, process::Command, time::Duration};
        let mut child = super::RunningProcess(
            Command::new("powershell.exe")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    "Start-Sleep -Seconds 30",
                ])
                .creation_flags(0x08000000)
                .spawn()
                .unwrap(),
        );
        let job = super::vm_job(&child.0).unwrap();
        assert!(child.0.try_wait().unwrap().is_none());
        drop(job);
        assert!(super::wait_for_exit(&mut child.0, Duration::from_secs(3)).unwrap());
    }

    #[test]
    fn the_panel_path_follows_settings_unless_the_environment_names_one() {
        for chosen in [false, true] {
            for unnamed in [None, Some(""), Some("engine-window"), Some("child")] {
                assert_eq!(
                    super::engine_window_panel(unnamed, chosen),
                    cfg!(windows) && chosen
                );
            }
            for child in ["engine-child", " ENGINE-CHILD\n"] {
                assert_eq!(
                    super::engine_window_panel(Some(child), chosen),
                    cfg!(windows)
                );
            }
            for frames in ["frames", "Frames "] {
                assert!(!super::engine_window_panel(Some(frames), chosen));
            }
        }
    }

    #[test]
    fn the_engine_window_is_asked_to_open_off_the_desktop_and_small_and_put_back_later() {
        const FAR: (i32, i32) = (-25_000, -25_000);
        let saved = "window.x = 100\nwindow.y = 100\nwindow.scale = -1.000000\nresizable.config.id = -1\nposture = 0\nuuid = 1795717770811\n";
        let wanted = "window.x = -25000\nwindow.y = -25000\nwindow.scale = 0.200000\nresizable.config.id = -1\nposture = 0\nuuid = 1795717770811\n";
        assert_eq!(super::engine_window_settings(saved, FAR), wanted);
        // Applied again, or to a file the engine has not written yet.
        assert_eq!(super::engine_window_settings(wanted, FAR), wanted);
        assert_eq!(
            super::engine_window_settings("", FAR),
            "window.x = -25000\nwindow.y = -25000\nwindow.scale = 0.200000\n"
        );
        let dir = tempfile::tempdir().unwrap();
        let ini = dir.path().join("emulator-user.ini");
        std::fs::write(&ini, saved).unwrap();
        super::prepare_engine_window(dir.path(), FAR).unwrap();
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), wanted);
        // The engine rewrites its file meanwhile; the first values are kept.
        std::fs::write(&ini, wanted.replace("uuid = 1795717770811", "uuid = 7")).unwrap();
        super::prepare_engine_window(dir.path(), FAR).unwrap();
        super::restore_engine_window(dir.path()).unwrap();
        assert_eq!(
            std::fs::read_to_string(&ini).unwrap(),
            saved.replace("uuid = 1795717770811", "uuid = 7")
        );
        assert!(!dir.path().join(super::USER_INI_BACKUP).exists());
        // Nothing to put back: nothing changes.
        super::restore_engine_window(dir.path()).unwrap();
        assert_eq!(
            std::fs::read_to_string(&ini).unwrap(),
            saved.replace("uuid = 1795717770811", "uuid = 7")
        );
        // A file without window entries gets none back.
        let empty = tempfile::tempdir().unwrap();
        super::prepare_engine_window(empty.path(), FAR).unwrap();
        super::restore_engine_window(empty.path()).unwrap();
        assert_eq!(
            std::fs::read_to_string(empty.path().join("emulator-user.ini")).unwrap(),
            "\n"
        );
        assert_eq!(std::fs::read_dir(empty.path()).unwrap().count(), 1);
    }

    #[test]
    fn reads_settings_after_android_emulator_reformats_them() {
        assert_eq!(
            property(
                "image.sysdir.1 = C:\\Program Files\\Engine\\system-img\r\n",
                "image.sysdir.1"
            ),
            Some("C:\\Program Files\\Engine\\system-img")
        );
    }

    #[test]
    fn accepts_installed_android_image_package_ids() {
        assert_eq!(
            parse_image("system-images;android-35;google_apis;x86_64").unwrap(),
            ("android-35", "google_apis")
        );
        assert!(parse_image("system-images;android-36;default;x86_64").is_ok());
        assert!(parse_image("system-images;android-37.0;google_apis_playstore;x86_64").is_ok());
    }

    #[test]
    fn rejects_path_components_and_other_abis() {
        for image in [
            "system-images;android-35/../../;google_apis;x86_64",
            "system-images;android-35;../../../avd;x86_64",
            "system-images;android-35;google_apis;arm64-v8a",
        ] {
            assert!(parse_image(image).is_err(), "{image}");
        }
    }
}

#[cfg(test)]
#[test]
fn sessions_choose_their_ports_one_at_a_time() {
    let stop = AtomicBool::new(false);
    let first = PortLease::take(&stop);
    assert!(first.0.is_some());
    let (send, receive) = std::sync::mpsc::channel();
    let waiter = std::thread::spawn(move || {
        let stop = AtomicBool::new(false);
        let started = Instant::now();
        let second = PortLease::take(&stop);
        send.send(started.elapsed()).unwrap();
        second.0.is_some()
    });
    sleep(Duration::from_millis(400));
    // The second session waits while the first one chooses its ports.
    assert!(receive.try_recv().is_err());
    drop(first);
    assert!(waiter.join().unwrap());
    assert!(receive.recv().unwrap() >= Duration::from_millis(350));
    // A session asked to stop does not wait for the lease.
    let held = PortLease::take(&stop);
    let stopping = AtomicBool::new(true);
    let started = Instant::now();
    assert!(PortLease::take(&stopping).0.is_none());
    assert!(started.elapsed() < Duration::from_secs(5));
    drop(held);
}

#[cfg(test)]
#[test]
fn a_port_pair_in_use_is_left_alone() {
    assert_eq!(first_console_port(None), 5554);
    assert_eq!(first_console_port(Some("5570")), 5570);
    for wrong in ["5571", "5000", "5586", "x"] {
        assert_eq!(first_console_port(Some(wrong)), 5554, "{wrong}");
    }
    // Whatever pair is chosen, it is not one that something listens on.
    let taken = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)).unwrap();
    let (port, console, adb) = free_port_pair().unwrap();
    assert_eq!(port % 2, 0);
    assert!((5554..=5584).contains(&port));
    assert_ne!(
        console.local_addr().unwrap().port(),
        taken.local_addr().unwrap().port()
    );
    drop(adb);
    // A pair held by another session is skipped.
    let (next, ..) = free_port_pair().unwrap();
    assert_ne!(next, port);
}
