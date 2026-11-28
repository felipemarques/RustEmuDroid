use std::{ffi::OsString, process::ExitCode};

use clap::{
    Command, CommandFactory, FromArgMatches, ValueEnum,
    error::{ContextKind, ErrorKind},
};

use crate::{Cli, locale::Locale};

pub(crate) fn parse() -> Result<Cli, ExitCode> {
    parse_args(std::env::args_os().collect()).map_err(|(error, locale)| {
        let code = if error.use_stderr() { 2 } else { 0 };
        let message = error_text(&error, locale);
        if error.use_stderr() {
            eprint!("{message}");
        } else {
            print!("{message}");
        }
        ExitCode::from(code)
    })
}

fn parse_args(args: Vec<OsString>) -> Result<Cli, (clap::Error, Locale)> {
    let locale = command_locale(&args);
    // A file manager starts the desktop build without command-line arguments.
    let desktop_start = (cfg!(feature = "ui") && args.len() == 1).then(|| OsString::from("ui"));
    let mut matches = cli_command(locale)
        .try_get_matches_from(args.into_iter().chain(desktop_start))
        .map_err(|e| (e, locale))?;
    Cli::from_arg_matches_mut(&mut matches).map_err(|e| (e, locale))
}

#[cfg(all(test, feature = "ui"))]
#[test]
fn desktop_binary_opens_ui_without_arguments_and_keeps_cli_flags() {
    let parse = |args: &[&str]| parse_args(args.iter().map(OsString::from).collect());
    assert!(matches!(
        parse(&["rustemudroid"]),
        Ok(Cli {
            command: crate::Action::Ui { .. },
            ..
        })
    ));
    assert!(matches!(
        parse(&["rustemudroid", "--version"]),
        Err((error, _)) if error.kind() == ErrorKind::DisplayVersion
    ));
    assert!(matches!(
        parse(&["rustemudroid", "doctor"]),
        Ok(Cli {
            command: crate::Action::Doctor,
            ..
        })
    ));
}

fn command_locale(args: &[OsString]) -> Locale {
    let mut locale = Locale::default();
    let mut pending = false;
    for raw in args.iter().skip(1) {
        let arg = raw.to_str().unwrap_or_default();
        if arg == "--" {
            break;
        }
        // Parsing for help must work even when Clap stops at --help before reading
        // global arguments written after the subcommand or help flag.
        let tag = if pending {
            Some(arg)
        } else {
            arg.strip_prefix("--lang=")
        };
        pending = arg == "--lang";
        if let Some(tag) = tag
            && let Ok(value) = Locale::from_str(tag, true)
        {
            locale = value;
        }
    }
    locale
}

fn cli_command(l: Locale) -> Command {
    let command = root_help(Cli::command(), l)
        .about(l.pick(
            "Launcher Android isolado para Windows e Linux",
            "Isolated Android launcher for Windows and Linux",
            "Lanzador de Android aislado para Windows y Linux",
        ))
        .mut_subcommand("runtime-setup", |cmd| {
            arguments(cmd.about(l.pick(
                "Consulte os pacotes e instale o runtime Android.", "Review and install the Android runtime packages.", "Consulta e instala los paquetes del entorno Android.",
            )), [
                ("image", l.pick("Perfil para instalar.", "Profile to install.", "Perfil que se instalará.")),
                ("destination", l.pick("Pasta do runtime. O padrão é a área de dados do usuário.", "Runtime directory. Defaults to the user's data directory.", "Carpeta del entorno. Por defecto se usan los datos del usuario.")),
                ("accept_license", l.pick("Aceite os termos apresentados e baixe os pacotes.", "Accept the displayed terms and download the packages.", "Acepta las condiciones mostradas y descarga los paquetes.")),
                ("licenses_from", l.pick("Use a pasta de licenças do SDK com os aceites correspondentes.", "Use the SDK licenses directory containing matching prior acceptances.", "Usa la carpeta de licencias del SDK con las aceptaciones correspondientes.")),
            ])
        })
        .mut_subcommand("doctor", |cmd| {
            cmd.about(l.pick(
                "Localiza as ferramentas e verifica o hipervisor.",
                "Find the tools and check the hypervisor.",
                "Localiza las herramientas y comprueba el hipervisor.",
            ))
        })
        .mut_subcommand("audio-outputs", |cmd| {
            cmd.about(l.pick(
                "Lista as saídas de áudio do computador para boot --audio-output.",
                "List this computer's audio outputs for boot --audio-output.",
                "Enumera las salidas de audio del equipo para boot --audio-output.",
            ))
        })
        .mut_subcommand("init", |cmd| {
            init_help(cmd, l).about(l.pick(
                "Cria um AVD local a partir de uma imagem já instalada.",
                "Create a local AVD from an installed image.",
                "Crea un AVD local a partir de una imagen instalada.",
            ))
        })
        .mut_subcommand("boot", |cmd| {
            boot_help(cmd, l).about(l.pick(
                "Inicia o Android e confirma o boot pelo ADB.",
                "Start Android and verify boot through ADB.",
                "Inicia Android y confirma el arranque mediante ADB.",
            ))
        })
        .mut_subcommand("profiles", |cmd| {
            cmd.about(l.pick(
                "Perfis de jogos e modelos de aparelho.",
                "Game profiles and device models.",
                "Perfiles de juegos y modelos de dispositivo.",
            ))
            .mut_subcommand("check", |cmd| {
                arguments(cmd.about(l.pick(
                    "Confere um arquivo game-profiles.json e mostra o que ele faria.",
                    "Check a game-profiles.json file and show what it would do.",
                    "Comprueba un archivo game-profiles.json y muestra lo que haría.",
                )), [
                    ("file", l.pick(
                        "O arquivo. Sem ele, o game-profiles.json da pasta de dados (--state-dir).",
                        "The file. Without it, the game-profiles.json of the data directory (--state-dir).",
                        "El archivo. Sin él, el game-profiles.json de la carpeta de datos (--state-dir).",
                    )),
                ])
            })
            .mut_subcommand("devices", |cmd| {
                cmd.about(l.pick(
                    "Lista os modelos de aparelho e os valores que o Android informa com cada um.",
                    "List the device models and the values Android reports with each one.",
                    "Enumera los modelos de dispositivo y los valores que Android comunica con cada uno.",
                ))
            })
        });
    #[cfg(feature = "ui")]
    let command = command.mut_subcommand("ui", |cmd| {
        ui_help(cmd, l).about(l.pick(
            "Abre o painel do RustEmuDroid.",
            "Open the RustEmuDroid desktop window.",
            "Abre la ventana de RustEmuDroid.",
        ))
    });
    #[cfg(feature = "ui")]
    let command = command.mut_subcommand("remote", |cmd| remote_help(cmd, l));
    command
}

fn arguments<const N: usize>(mut cmd: Command, help: [(&'static str, &'static str); N]) -> Command {
    for (name, text) in help {
        cmd = cmd.mut_arg(name, |arg| arg.help(text));
    }
    cmd
}

fn root_help(command: Command, l: Locale) -> Command {
    arguments(command, [
            ("sdk", l.pick(
                "Pasta com emulator e platform-tools. Omita para detecção automática.",
                "Directory containing emulator and platform-tools. Omit for automatic detection.",
                "Carpeta con emulator y platform-tools. Omítela para la detección automática.",
            )),
            ("state_dir", l.pick(
                "Diretório de dados do protótipo.",
                "Prototype data directory.",
                "Directorio de datos del prototipo.",
            )),
            ("lang", l.pick(
                "Idioma da interface e da linha de comando. Padrão do CLI: pt-br.",
                "Desktop and command-line language. CLI default: pt-br.",
                "Idioma de la interfaz y de la línea de comandos. Predeterminado en CLI: pt-br.",
            )),
    ])
}

#[cfg(feature = "ui")]
fn ui_help(command: Command, l: Locale) -> Command {
    arguments(command, [
            ("play", l.pick(
                "Compatibilidade com atalhos antigos. O Android já inicia ao abrir a interface.",
                "Compatibility with old shortcuts. Android already starts when the window opens.",
                "Compatibilidad con accesos directos antiguos. Android ya se inicia al abrir la ventana.",
            )),
            ("gpu", l.pick(
                "Modo de renderização inicial do painel.",
                "Initial desktop rendering mode.",
                "Modo de renderizado inicial de la interfaz.",
            )),
    ])
}

#[cfg(feature = "ui")]
fn remote_help(command: Command, l: Locale) -> Command {
    command
        .about(l.pick(
            "Jogar remoto: compartilha este Android ou mostra o de outro PC.",
            "Remote play: share this Android or show another computer's.",
            "Juego remoto: comparte este Android o muestra el de otro equipo.",
        ))
        .mut_subcommand("host", |sub| {
            arguments(
                sub.about(l.pick(
                    "Compartilha o Android em execução na rede de casa e mostra o link de pareamento.",
                    "Share the running Android on the home network and show the pairing link.",
                    "Comparte el Android en ejecución en la red de casa y muestra el enlace de emparejamiento.",
                )),
                [(
                    "avd",
                    l.pick(
                        "Pasta do AVD em execução. O padrão é o AVD do perfil.",
                        "Folder of the running AVD. Defaults to the profile's AVD.",
                        "Carpeta del AVD en ejecución. Por defecto, el AVD del perfil.",
                    ),
                )],
            )
        })
        .mut_subcommand("connect", |sub| {
            arguments(
                sub.about(l.pick(
                    "Abre a janela mostrando o Android de outro PC.",
                    "Open the window showing another computer's Android.",
                    "Abre la ventana con el Android de otro equipo.",
                )),
                [(
                    "link",
                    l.pick(
                        "Link de pareamento (rustemudroid://pair?...).",
                        "Pairing link (rustemudroid://pair?...).",
                        "Enlace de emparejamiento (rustemudroid://pair?...).",
                    ),
                )],
            )
        })
        .mut_subcommand("devices", |sub| {
            sub.about(l.pick(
                "Aparelhos pareados com este PC.",
                "Devices paired with this computer.",
                "Dispositivos emparejados con este equipo.",
            ))
            .mut_subcommand("list", |cmd| {
                cmd.about(l.pick(
                    "Lista os aparelhos pareados.",
                    "List the paired devices.",
                    "Enumera los dispositivos emparejados.",
                ))
            })
            .mut_subcommand("revoke", |cmd| {
                arguments(
                    cmd.about(l.pick(
                        "Remove um aparelho pareado e encerra as sessões dele.",
                        "Remove a paired device and end its sessions.",
                        "Quita un dispositivo emparejado y cierra sus sesiones.",
                    )),
                    [(
                        "id",
                        l.pick(
                            "Identificador mostrado por remote devices list.",
                            "Identifier shown by remote devices list.",
                            "Identificador que muestra remote devices list.",
                        ),
                    )],
                )
            })
        })
}

#[cfg(all(test, feature = "ui"))]
#[test]
fn remote_commands_parse_and_have_help_in_every_language() {
    let parse = |args: &[&str]| parse_args(args.iter().map(OsString::from).collect());
    assert!(matches!(
        parse(&["rustemudroid", "remote", "devices", "revoke", "abc123"]),
        Ok(Cli {
            command: crate::Action::Remote {
                action: crate::RemoteAction::Devices {
                    action: crate::DevicesAction::Revoke { .. }
                }
            },
            ..
        })
    ));
    assert!(matches!(
        parse(&["rustemudroid", "remote", "host"]),
        Ok(Cli {
            command: crate::Action::Remote {
                action: crate::RemoteAction::Host { avd: None }
            },
            ..
        })
    ));
    for locale in [Locale::PtBr, Locale::EnUs, Locale::EsEs] {
        let mut command = cli_command(locale);
        let remote = command.find_subcommand_mut("remote").unwrap();
        assert!(remote.get_about().is_some());
        for name in ["host", "connect", "devices"] {
            let sub = remote.find_subcommand(name).unwrap();
            assert!(sub.get_about().is_some(), "{name}");
        }
    }
}

fn init_help(command: Command, l: Locale) -> Command {
    arguments(command, [
            ("image", l.pick(
                "Identificador de pacote usado pelo sdkmanager.",
                "Package identifier used by sdkmanager.",
                "Identificador del paquete que utiliza sdkmanager.",
            )),
            ("system_dir", l.pick(
                "Diretório x86-64 com system.img e build.prop, como o system-img de uma instalação avulsa do motor.",
                "x86-64 directory containing system.img and build.prop, such as the system-img of a standalone engine installation.",
                "Directorio x86-64 con system.img y build.prop, como el system-img de una instalación independiente del motor.",
            )),
    ])
}

fn boot_help(command: Command, l: Locale) -> Command {
    arguments(command, [
            ("vulkan_cache_runtime", l.pick(
                "Pasta do motor Windows preparado com cache Vulkan (staging.json ou a subpasta sdk).",
                "Prepared Windows Vulkan cache engine directory (the folder containing staging.json or its sdk subfolder).",
                "Carpeta del motor Windows preparado con caché Vulkan (la carpeta con staging.json o su subcarpeta sdk).",
            )),
            ("performance_engine", l.pick(
                "Pasta do motor de desempenho para Windows (com rustemudroid-engine.json ou a subpasta sdk). Usa a predefinição padrão, sem parâmetros do kernel: grava hw.gltransport no config.ini do perfil, ocupa cerca de um núcleo do computador e faz o Android identificar o hipervisor como KVM.",
                "Windows performance engine directory (containing rustemudroid-engine.json, or its sdk subfolder). Uses the default preset, without kernel parameters: it writes hw.gltransport to the profile’s config.ini, keeps about one host core busy and makes Android report its hypervisor as KVM.",
                "Carpeta del motor de rendimiento para Windows (con rustemudroid-engine.json o su subcarpeta sdk). Usa el ajuste predefinido por defecto, sin parámetros del kernel: escribe hw.gltransport en el config.ini del perfil, mantiene ocupado aproximadamente un núcleo del equipo y hace que Android identifique el hipervisor como KVM.",
            )),
            ("adapter", l.pick(
                "Nome da placa Vulkan para os modos host e auto.",
                "Vulkan adapter name for the host and auto modes.",
                "Nombre de la tarjeta Vulkan para los modos host y auto.",
            )),
            ("refresh_rate", l.pick(
                "Taxa de atualização da tela do Android em Hz. Use um valor até a taxa atual do monitor.",
                "Android display refresh rate in Hz. Use a value at or below the monitor's current refresh rate.",
                "Frecuencia de actualización de Android en Hz. Usa un valor igual o inferior a la frecuencia actual del monitor.",
            )),
            ("camera", l.pick(
                "Origem da câmera do Android.",
                "Android camera source.",
                "Origen de la cámara de Android.",
            )),
            ("webcam_index", l.pick(
                "Índice da webcam do computador.",
                "Index of the computer's webcam.",
                "Índice de la cámara web del equipo.",
            )),
            ("arm_lite", l.pick(
                "Tradução ARM leve com Berberis para apps na imagem Android 16 de uma instalação avulsa.",
                "Light ARM translation with Berberis for apps on the Android 16 image of a standalone installation.",
                "Traducción ARM ligera con Berberis para aplicaciones en la imagen Android 16 de una instalación independiente.",
            )),
            ("audio_output", l.pick(
                "Saída de áudio do Android: ID ou nome mostrado por audio-outputs. Omita para seguir a saída padrão do sistema. Termina com erro se o dispositivo não existir, com --headless e no Windows, onde só a janela do RustEmuDroid reproduz o som em outro dispositivo.",
                "Android audio output: an ID or name listed by audio-outputs. Omit to follow the system default output. Ends with an error if the device does not exist, with --headless, and on Windows, where only the RustEmuDroid window plays the sound on another device.",
                "Salida de audio de Android: un ID o nombre que muestra audio-outputs. Omítela para seguir la salida predeterminada del sistema. Termina con error si el dispositivo no existe, con --headless y en Windows, donde solo la ventana de RustEmuDroid reproduce el sonido en otro dispositivo.",
            )),
            ("headless", l.pick(
                "Executa sem abrir a janela do Android Emulator.",
                "Runs without opening an Android Emulator window.",
                "Se ejecuta sin abrir la ventana de Android Emulator.",
            )),
            ("check", l.pick(
                "Encerra a VM após confirmar o boot.",
                "Stops the VM after confirming that Android has booted.",
                "Detiene la máquina virtual tras confirmar que Android ha arrancado.",
            )),
            ("gpu", l.pick(
                "Modo de renderização do Android Emulator.",
                "Android Emulator rendering mode.",
                "Modo de renderizado de Android Emulator.",
            )),
            ("engine", l.pick(
                "Motor da VM. O modo auto usa o motor correspondente à imagem de uma instalação avulsa no Windows.",
                "VM engine. Auto uses the matching engine for the image of a standalone installation on Windows.",
                "Motor de la máquina virtual. Auto utiliza el motor correspondiente a la imagen de una instalación independiente en Windows.",
            )),
            ("timeout", l.pick(
                "Tempo máximo de espera pelo Android.",
                "Maximum time to wait for Android.",
                "Tiempo máximo de espera de Android.",
            )),
            ("device_model", l.pick(
                "Modelo do aparelho que o Android informa aos apps, pelo ID listado em profiles devices. Só nas imagens do Android que o cliente conhece.",
                "Device model Android reports to apps, by an ID listed by profiles devices. Only on the Android images the client knows.",
                "Modelo del dispositivo que Android comunica a las aplicaciones, por un ID de profiles devices. Solo en las imágenes de Android que conoce el cliente.",
            )),
    ])
}

fn error_text(error: &clap::Error, l: Locale) -> String {
    if l == Locale::EnUs {
        return error.render().to_string();
    }
    if matches!(
        error.kind(),
        ErrorKind::DisplayHelp
            | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
            | ErrorKind::DisplayVersion
    ) {
        // Keep generated command names and syntax, and translate Clap's built-in help text.
        let headings = [
            ("Usage:", l.pick("Uso:", "Usage:", "Uso:")),
            ("Commands:", l.pick("Comandos:", "Commands:", "Comandos:")),
            ("Options:", l.pick("Opções:", "Options:", "Opciones:")),
            (
                "Arguments:",
                l.pick("Argumentos:", "Arguments:", "Argumentos:"),
            ),
            (
                "Print help",
                l.pick("Mostra a ajuda", "Print help", "Muestra la ayuda"),
            ),
            (
                "Print version",
                l.pick("Mostra a versão", "Print version", "Muestra la versión"),
            ),
            (
                "Print this message or the help of the given subcommand(s)",
                l.pick(
                    "Mostra esta mensagem ou a ajuda dos subcomandos",
                    "Print this message or the help of the given subcommand(s)",
                    "Muestra este mensaje o la ayuda de los subcomandos",
                ),
            ),
            (
                "[possible values:",
                l.pick(
                    "[valores possíveis:",
                    "[possible values:",
                    "[valores posibles:",
                ),
            ),
            (
                "[default:",
                l.pick("[padrão:", "[default:", "[valor predeterminado:"),
            ),
        ];
        return headings.into_iter().fold(
            error.render().to_string(),
            |message, (original, translated)| message.replace(original, translated),
        );
    }

    let summary = match error.kind() {
        ErrorKind::InvalidValue | ErrorKind::ValueValidation => {
            l.pick("Valor inválido.", "Invalid value.", "Valor no válido.")
        }
        ErrorKind::UnknownArgument => l.pick(
            "Opção desconhecida.",
            "Unknown option.",
            "Opción desconocida.",
        ),
        ErrorKind::InvalidSubcommand => l.pick(
            "Comando desconhecido.",
            "Unknown command.",
            "Comando desconocido.",
        ),
        ErrorKind::ArgumentConflict => l.pick(
            "As opções não podem ser usadas juntas.",
            "The options cannot be used together.",
            "Las opciones no se pueden utilizar juntas.",
        ),
        ErrorKind::MissingSubcommand => l.pick(
            "Informe um comando.",
            "A command is required.",
            "Indica un comando.",
        ),
        ErrorKind::MissingRequiredArgument => l.pick(
            "Falta uma opção obrigatória.",
            "A required option is missing.",
            "Falta una opción obligatoria.",
        ),
        ErrorKind::TooFewValues
        | ErrorKind::WrongNumberOfValues
        | ErrorKind::TooManyValues
        | ErrorKind::NoEquals => l.pick(
            "Confira o formato e a quantidade de valores da opção.",
            "Check the format and number of values for the option.",
            "Comprueba el formato y el número de valores de la opción.",
        ),
        _ => return error.render().to_string(),
    };
    let mut message = format!("RustEmuDroid: {summary}\n");
    for (context, label) in [
        (ContextKind::InvalidArg, l.pick("Opção", "Option", "Opción")),
        (
            ContextKind::PriorArg,
            l.pick("Outra opção", "Other option", "Otra opción"),
        ),
        (
            ContextKind::InvalidSubcommand,
            l.pick("Comando", "Command", "Comando"),
        ),
        (ContextKind::InvalidValue, l.pick("Valor", "Value", "Valor")),
        (
            ContextKind::ValidValue,
            l.pick("Valores aceitos", "Accepted values", "Valores aceptados"),
        ),
        (
            ContextKind::SuggestedValue,
            l.pick("Valor sugerido", "Suggested value", "Valor sugerido"),
        ),
        (
            ContextKind::SuggestedArg,
            l.pick("Opção sugerida", "Suggested option", "Opción sugerida"),
        ),
        (
            ContextKind::SuggestedSubcommand,
            l.pick("Comando sugerido", "Suggested command", "Comando sugerido"),
        ),
    ] {
        if let Some(value) = error.get(context) {
            message.push_str(&format!("{label}: {value}\n"));
        }
    }
    if let Some(usage) = error.get(ContextKind::Usage) {
        let usage = usage.to_string();
        let usage = usage.strip_prefix("Usage:").unwrap_or(&usage);
        message.push_str(&format!("\nUso:{usage}\n"));
    }
    message.push_str(l.pick(
        "\nUse --help para ver as opções disponíveis.\n",
        "\nUse --help to see available options.\n",
        "\nUsa --help para ver las opciones disponibles.\n",
    ));
    message
}
