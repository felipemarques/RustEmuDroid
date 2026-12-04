mod android;
mod audio_output;
#[cfg(feature = "ui")]
mod capture;
mod cli_i18n;
#[cfg(feature = "ui")]
mod controls;
#[cfg(feature = "ui")]
mod display;
#[cfg(windows)]
mod engine_parking;
mod game_profiles;
// The window parts (manager, the windows' own side) are in the desktop build.
#[cfg_attr(not(feature = "ui"), allow(dead_code))]
mod instances;
mod launcher_prefs;
mod locale;
#[cfg(feature = "ui")]
mod remote;
mod runtime_install;
#[cfg(feature = "ui")]
mod surface_fps;
#[cfg(feature = "ui")]
mod toolbar;
#[cfg(feature = "ui")]
mod ui;
mod update;

use std::{
    error::Error,
    path::{PathBuf, absolute},
    process::ExitCode,
    time::Duration,
};

use android::{Profile, Sdk, SystemImage};
use clap::{Parser, Subcommand, ValueEnum};
use locale::Locale;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Parser)]
#[command(version)]
struct Cli {
    /// Diretório raiz do Android SDK. Também lê ANDROID_HOME.
    #[arg(long, global = true)]
    sdk: Option<PathBuf>,

    /// Diretório dos dados do protótipo.
    #[arg(long, global = true)]
    state_dir: Option<PathBuf>,

    #[arg(long, global = true, value_enum, ignore_case = true)]
    lang: Option<Locale>,

    #[command(subcommand)]
    command: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Abre o painel do RustEmuDroid.
    #[cfg(feature = "ui")]
    Ui {
        /// Compatibilidade com atalhos antigos. A interface já inicia o Android ao abrir.
        #[arg(long)]
        play: bool,
        /// Modo de renderização inicial do painel.
        #[arg(long, value_enum)]
        gpu: Option<Gpu>,
        /// Abre esta instância (nome, ID ou número) em vez do perfil das Configurações.
        #[arg(long, value_name = "ID")]
        instance: Option<String>,
    },
    /// Abre o gerenciador de instâncias (RustEmuDroid Multi).
    #[cfg(feature = "ui")]
    Manager {
        /// Cria atalhos do gerenciador para esta pasta de dados e sai.
        #[arg(long)]
        shortcut: bool,
        /// Só o ícone na bandeja do sistema (iniciado pelo próprio RustEmuDroid).
        #[arg(long, hide = true, conflicts_with = "shortcut")]
        tray: bool,
        /// Abre a janela já na atualização (o menu do ícone pede isso).
        #[arg(long, hide = true, conflicts_with_all = ["shortcut", "tray"])]
        update: bool,
    },
    #[cfg(feature = "ui")]
    #[command(hide = true)]
    GpuInventory,

    /// Jogar remoto: compartilha este Android ou mostra o de outro PC. Sem subcomando, abre a janela RustEmuDroid Remote.
    #[cfg(feature = "ui")]
    Remote {
        #[command(subcommand)]
        action: Option<RemoteAction>,
        /// Cria atalhos da janela RustEmuDroid Remote para esta pasta de dados e sai.
        #[arg(long)]
        shortcut: bool,
    },

    /// Procura uma versão nova do RustEmuDroid no GitHub; com --install, instala-a (só versões assinadas).
    Update {
        /// Baixa, confere a assinatura e põe a versão nova no lugar desta.
        #[arg(long)]
        install: bool,
    },

    /// Localiza as ferramentas e verifica o hipervisor.
    Doctor,
    /// Lista as saídas de áudio do computador para boot --audio-output.
    AudioOutputs,
    /// Prepara o runtime Android gerenciado pelo RustEmuDroid.
    RuntimeSetup(runtime_install::SetupArgs),

    /// Cria um AVD local a partir de uma imagem já instalada.
    Init {
        /// Identificador de pacote usado pelo sdkmanager.
        #[arg(long, conflicts_with = "system_dir")]
        image: Option<String>,

        /// Diretório x86-64 com system.img e build.prop, como o system-img de uma instalação avulsa do motor.
        #[arg(long)]
        system_dir: Option<PathBuf>,
    },

    /// Inicia o Android e confirma o boot pelo ADB.
    Boot {
        #[command(flatten)]
        hardware: android::Hardware,
        /// Executa sem abrir a janela do Android Emulator.
        #[arg(long)]
        headless: bool,

        /// Encerra a VM após confirmar o boot.
        #[arg(long)]
        check: bool,

        /// Modo de renderização do Android Emulator.
        #[arg(long, value_enum, default_value_t = Gpu::Auto)]
        gpu: Gpu,

        /// Motor da VM. Auto usa o motor correspondente à imagem de uma instalação avulsa no Windows.
        #[arg(long, value_enum, default_value_t = Engine::Auto)]
        engine: Engine,

        /// Motor de cache Vulkan preparado para Windows.
        #[arg(long, value_name = "DIR")]
        vulkan_cache_runtime: Option<PathBuf>,

        /// Motor de desempenho para Windows com rustemudroid-engine.json (predefinição padrão).
        #[arg(long, value_name = "DIR", conflicts_with = "vulkan_cache_runtime")]
        performance_engine: Option<PathBuf>,

        /// Tempo máximo de espera pelo Android.
        #[arg(long, default_value_t = 180, value_parser = clap::value_parser!(u64).range(1..))]
        timeout: u64,

        /// Modelo do aparelho que o Android informa aos apps (veja profiles devices).
        #[arg(long, value_name = "ID")]
        device_model: Option<String>,

        /// OpenGL ES 3.2 pelo ANGLE para os apps instalados.
        #[arg(long)]
        gles32: bool,
    },

    /// Perfis de jogos e modelos de aparelho.
    Profiles {
        #[command(subcommand)]
        action: ProfilesAction,
    },

    /// Várias instâncias do Android: listar, criar, copiar, iniciar e parar.
    Instances {
        #[command(subcommand)]
        action: instances::cli::Command,
    },
}

#[derive(Subcommand)]
enum ProfilesAction {
    /// Confere um arquivo game-profiles.json ou devices.json e mostra o que ele faria.
    Check {
        /// O arquivo. Sem ele, o game-profiles.json e o devices.json da pasta de dados.
        file: Option<PathBuf>,
    },
    /// Lista os modelos de aparelho (os embutidos e os do seu devices.json).
    Devices,
}

#[cfg(feature = "ui")]
#[derive(Subcommand)]
enum RemoteAction {
    /// Compartilha o Android em execução e mostra o link de pareamento.
    Host {
        /// Pasta do AVD em execução. O padrão é o AVD do perfil.
        #[arg(long)]
        avd: Option<PathBuf>,
    },
    /// Abre a janela RustEmuDroid Remote, que mostra o Android de outro PC.
    Connect {
        /// Link de pareamento (rustemudroid://pair?...). Sem ele, a janela lista os PCs pareados.
        link: Option<String>,
    },
    /// Aparelhos pareados com este PC.
    Devices {
        #[command(subcommand)]
        action: DevicesAction,
    },
}

#[cfg(feature = "ui")]
#[derive(Subcommand)]
enum DevicesAction {
    /// Lista os aparelhos pareados.
    List,
    /// Remove um aparelho pareado.
    Revoke {
        /// Identificador mostrado por remote devices list.
        id: String,
    },
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum Engine {
    Auto,
    Sdk,
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
#[cfg_attr(feature = "ui", derive(serde::Serialize, serde::Deserialize))]
enum Gpu {
    Auto,
    Host,
    Software,
    #[value(name = "swiftshader")]
    SwiftShader,
}

impl Gpu {
    fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Host => "host",
            Self::Software => "software",
            Self::SwiftShader => "swiftshader",
        }
    }
}

fn default_state_dir() -> PathBuf {
    PathBuf::from(".rustemudroid").join(std::env::consts::OS)
}

fn run(cli: Cli) -> Result<()> {
    let language = cli.lang.unwrap_or_default();
    #[cfg(feature = "ui")]
    if matches!(cli.command, Action::GpuInventory) {
        return ui::print_gpu_inventory();
    }
    if let Action::RuntimeSetup(args) = &cli.command {
        return runtime_install::command(args, language);
    }
    if let Action::Profiles { action } = &cli.command {
        let state = cli.state_dir.clone().unwrap_or_else(default_state_dir);
        // The user's own device models, which profiles may name.
        game_profiles::devices::load_user(&state, language);
        return match action {
            ProfilesAction::Check { file } => {
                let report = match file {
                    Some(file) if game_profiles::devices::is_models_file(file) => {
                        game_profiles::devices::check_file(file, language)
                    }
                    Some(file) => game_profiles::check_file(file, language),
                    None => game_profiles::check_data_dir(&state, language),
                };
                print!("{}", report.text);
                if report.problems > 0 {
                    Err(UsageError(format!(
                        "{} {}",
                        report.problems,
                        language.pick(
                            "problema(s) no arquivo",
                            "problem(s) in the file",
                            "problema(s) en el archivo",
                        )
                    ))
                    .into())
                } else {
                    Ok(())
                }
            }
            ProfilesAction::Devices => {
                print!("{}", game_profiles::devices::listing(language));
                Ok(())
            }
        };
    }
    // The user's own device models of the data directory, for every action
    // that starts Android or shows a model.
    game_profiles::devices::load_user(
        &cli.state_dir.clone().unwrap_or_else(default_state_dir),
        language,
    );
    if let Action::Boot {
        device_model: Some(id),
        ..
    } = &cli.command
        && game_profiles::devices::find(id).is_none()
    {
        let mut message = format!(
            "{}: {id} ({})",
            language.pick(
                "modelo de aparelho desconhecido",
                "unknown device model",
                "modelo de dispositivo desconocido",
            ),
            game_profiles::devices::all()
                .iter()
                .map(|device| device.id.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
        let notes =
            game_profiles::devices::user_file_lines(&game_profiles::devices::custom(), language);
        if !notes.is_empty() {
            message = format!("{message}\n{}", notes.trim_end());
        }
        return Err(UsageError(message).into());
    }
    if matches!(cli.command, Action::AudioOutputs) {
        let inventory = audio_output::inventory(language)?;
        let marker = language.pick(
            "padrão do sistema",
            "system default",
            "predeterminada del sistema",
        );
        for device in &inventory.devices {
            let default = inventory.default.as_deref() == Some(device.id.as_str());
            println!(
                "{}\t{}{}",
                device.id,
                device.name,
                if default {
                    format!("\t({marker})")
                } else {
                    String::new()
                }
            );
        }
        return Ok(());
    }
    if let Action::Boot {
        hardware, headless, ..
    } = &cli.command
    {
        // Asked for on the command line: refuse it rather than boot without it.
        audio_output::check_explicit(
            &hardware.audio_output,
            || audio_output::inventory(language),
            audio_output::Mode {
                windows: cfg!(windows),
                embedded: false,
                headless: *headless,
                engine_sound: !*headless,
            },
            language,
        )
        .map_err(UsageError)?;
    }
    let state = cli.state_dir.unwrap_or_else(default_state_dir);
    let state = absolute(state)?;
    // In the language asked for, else the one saved in the broken file.
    let prefs = launcher_prefs::check(&state.join(launcher_prefs::FILE)).map_err(|error| {
        let language = cli
            .lang
            .or_else(|| error.saved_locale())
            .unwrap_or_default();
        (error, language)
    });
    #[cfg(feature = "ui")]
    if let Action::Ui { gpu, instance, .. } = &cli.command {
        // The window explains a broken preferences file and waits for the user.
        if let Err((error, language)) = &prefs {
            eprintln!("RustEmuDroid: {}", error.message(*language));
        }
        let startup = match instance {
            Some(key) => ui::Startup::Instance(key.clone()),
            None => ui::Startup::Android,
        };
        // Opening RustEmuDroid puts the manager in the tray, once per data folder.
        ui::manager::tray::ensure(&state, cli.sdk.as_deref(), cli.lang);
        return ui::run(cli.sdk, state, startup, *gpu, cli.lang);
    }
    if let Action::Update { install } = &cli.command {
        return update::command(&state, *install, language);
    }
    #[cfg(feature = "ui")]
    if let Action::Manager {
        shortcut,
        tray,
        update,
    } = &cli.command
    {
        if *tray {
            return ui::manager::tray::run(cli.sdk, state, cli.lang);
        }
        if *shortcut {
            for path in instances::cli::shortcuts(&state, language)? {
                println!("{}", path.display());
            }
            return Ok(());
        }
        return ui::manager::run(cli.sdk, state, cli.lang, *update);
    }
    #[cfg(feature = "ui")]
    if let Action::Remote { action, shortcut } = &cli.command {
        if *shortcut {
            for path in instances::cli::remote_shortcut(&state, language)? {
                println!("{}", path.display());
            }
            return Ok(());
        }
        return match action {
            None => ui::remote_app::run(state, None, cli.lang),
            Some(RemoteAction::Connect { link }) => {
                ui::remote_app::run(state, link.clone(), cli.lang)
            }
            Some(RemoteAction::Host { avd }) => remote::cli::host(&state, avd.as_deref(), language),
            Some(RemoteAction::Devices {
                action: DevicesAction::List,
            }) => remote::cli::list_devices(&state, language),
            Some(RemoteAction::Devices {
                action: DevicesAction::Revoke { id },
            }) => remote::cli::revoke(&state, id, language),
        };
    }

    // Refused before anything starts: the desktop client would not use this
    // data directory either until the user decides about the file.
    prefs.map_err(|(error, language)| error.cli_message(language))?;
    if let Action::Instances { action } = &cli.command {
        return instances::cli::run(action, &state, cli.sdk, cli.lang);
    }
    let sdk = Sdk::find_localized(cli.sdk, language)?;
    let profile = Profile::localized(state, language);

    match cli.command {
        Action::RuntimeSetup(_)
        | Action::AudioOutputs
        | Action::Profiles { .. }
        | Action::Update { .. }
        | Action::Instances { .. } => unreachable!(),
        #[cfg(feature = "ui")]
        Action::Ui { .. }
        | Action::GpuInventory
        | Action::Remote { .. }
        | Action::Manager { .. } => {
            unreachable!()
        }
        Action::Doctor => {
            let runtime = if sdk.is_standalone() {
                language.pick(
                    "Instalação avulsa",
                    "Standalone installation",
                    "Instalación independiente",
                )
            } else if sdk.is_portable() {
                language.pick("Portátil", "Portable", "Portátil")
            } else {
                "SDK"
            };
            println!("{runtime}: {}", sdk.root.display());
            let engine = language.pick("Motor", "Engine", "Motor");
            println!("{engine}: {}", sdk.engine_path().display());
            println!("ADB: {}", sdk.adb.display());
            let label = language.pick("Dados", "Data", "Datos");
            println!("{label}: {}", profile.root.display());
            if let Some(advice) = android::gpu_memory_linux_advice(language) {
                println!("{advice}");
            }
            sdk.check_acceleration()?;
        }
        Action::Init { image, system_dir } => {
            let image = match system_dir {
                Some(path) => {
                    sdk.require_matching_image(&path)?;
                    SystemImage::from_dir_localized(path, language)?
                }
                None => match image {
                    Some(package) => SystemImage::from_sdk(&sdk, &package)?,
                    None => SystemImage::preferred(&sdk)?,
                },
            };
            profile.init(image)?;
        }
        Action::Boot {
            hardware,
            headless,
            check,
            gpu,
            engine,
            vulkan_cache_runtime,
            performance_engine,
            timeout,
            device_model,
            gles32,
        } => android::boot(
            &sdk,
            &profile,
            android::BootOptions {
                gpu,
                hardware,
                uma_vulkan: false,
                guest_drivers: true,
                vulkan_cache_runtime,
                performance_engine: performance_engine.map(|path| android::PerformanceEngine {
                    path,
                    options: Default::default(),
                }),
                performance_power: false,
                engine,
                headless,
                check,
                embedded: false,
                engine_panel: false,
                timeout: Duration::from_secs(timeout),
                game: Default::default(),
                game_profiles: game_profiles::Catalog::load(None, [], language),
                gpu_identity: None,
                device: device_model,
                gles32,
                mute: false,
            },
            &std::sync::atomic::AtomicBool::new(false),
            |event| println!("{event}"),
        )?,
    }

    Ok(())
}

/// An option that parsed but cannot be honoured on this computer or in this
/// mode. It ends the process like a command-line error.
#[derive(Debug)]
struct UsageError(String);

impl std::fmt::Display for UsageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for UsageError {}

/// 2 for a usage error, as for an option Clap rejects; 1 for any other failure.
fn failure_code(error: &(dyn Error + 'static)) -> u8 {
    if error.is::<UsageError>() { 2 } else { 1 }
}

fn main() -> ExitCode {
    // Where this program was started from, before an update can move it.
    let _ = update::program();
    let cli = match cli_i18n::parse() {
        Ok(cli) => cli,
        Err(status) => return status,
    };
    let result = run(cli);
    // A window closed for "Restart now": the new version takes its place.
    update::restart_if_asked();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("RustEmuDroid: {error}");
            ExitCode::from(failure_code(error.as_ref()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boot(arguments: &[&str]) -> Cli {
        Cli::try_parse_from(
            ["rustemudroid", "--state-dir", "unused", "boot"]
                .iter()
                .chain(arguments),
        )
        .unwrap_or_else(|error| panic!("{error}"))
    }

    #[test]
    fn a_broken_preferences_file_stops_the_command_before_anything_starts() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = dir.path().join(launcher_prefs::FILE);
        // A Windows path with single backslashes: not valid JSON.
        const BROKEN: &str = r#"{"sdk": "C:\Users\me"}"#;
        std::fs::write(&prefs, BROKEN).unwrap();
        let state = dir.path().to_str().unwrap();
        for command in [&["doctor"][..], &["boot", "--headless", "--check"]] {
            let cli = Cli::try_parse_from(
                ["rustemudroid", "--lang", "en-us", "--state-dir", state]
                    .iter()
                    .chain(command),
            )
            .unwrap();
            let error = run(cli).unwrap_err().to_string();
            assert!(error.contains("launcher.json"), "{error}");
            assert!(error.contains("Line 1, column 13"), "{error}");
            assert!(error.contains("Nothing was started"), "{error}");
        }
        // The file is left as it was.
        assert_eq!(std::fs::read_to_string(&prefs).unwrap(), BROKEN);
    }

    #[test]
    fn an_audio_output_that_cannot_be_honoured_is_a_usage_error() {
        // Refused before the runtime is looked for, with the exit code of a
        // command-line error. No device needs to be listed for these two.
        let headless = run(boot(&["--headless", "--audio-output", "Headphones"])).unwrap_err();
        assert_eq!(failure_code(headless.as_ref()), 2);
        assert!(headless.to_string().contains("--headless"));
        if cfg!(windows) {
            let windows = run(boot(&["--audio-output", "Headphones"])).unwrap_err();
            assert_eq!(failure_code(windows.as_ref()), 2);
            assert!(windows.to_string().contains("Windows"));
        }
        let other: Box<dyn Error> = "Emulator exited before boot".into();
        assert_eq!(failure_code(other.as_ref()), 1);
    }
}
