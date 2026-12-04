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
        .mut_subcommand("update", |cmd| {
            arguments(cmd.about(l.pick(
                "Procura uma versão nova do RustEmuDroid no GitHub; com --install, instala-a (só versões assinadas).",
                "Look for a new version of RustEmuDroid on GitHub; with --install, install it (signed releases only).",
                "Busca una versión nueva de RustEmuDroid en GitHub; con --install, la instala (solo versiones firmadas).",
            )), [
                ("install", l.pick(
                    "Baixa, confere a assinatura e põe a versão nova no lugar desta.",
                    "Download it, check its signature and put it in place of this version.",
                    "La descarga, comprueba su firma y la pone en lugar de esta versión.",
                )),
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
                    "Confere um arquivo game-profiles.json ou devices.json e mostra o que ele faria.",
                    "Check a game-profiles.json or devices.json file and show what it would do.",
                    "Comprueba un archivo game-profiles.json o devices.json y muestra lo que haría.",
                )), [
                    ("file", l.pick(
                        "O arquivo. Sem ele, o game-profiles.json e o devices.json da pasta de dados (--state-dir).",
                        "The file. Without it, the game-profiles.json and devices.json of the data directory (--state-dir).",
                        "El archivo. Sin él, el game-profiles.json y el devices.json de la carpeta de datos (--state-dir).",
                    )),
                ])
            })
            .mut_subcommand("devices", |cmd| {
                cmd.about(l.pick(
                    "Lista os modelos de aparelho (os embutidos e os do seu devices.json) e para que serve cada um.",
                    "List the device models (built in and from your devices.json) and what each one is good for.",
                    "Enumera los modelos de dispositivo (los integrados y los de tu devices.json) y para qué sirve cada uno.",
                ))
            })
        });
    let command = command.mut_subcommand("instances", |cmd| instances_help(cmd, l));
    #[cfg(feature = "ui")]
    let command = command.mut_subcommand("manager", |cmd| {
        arguments(
            cmd.about(l.pick(
                "Abre o gerenciador de instâncias (RustEmuDroid Multi).",
                "Open the instance manager (RustEmuDroid Multi).",
                "Abre el gestor de instancias (RustEmuDroid Multi).",
            )),
            [(
                "shortcut",
                l.pick(
                    "Cria atalhos do gerenciador e da janela RustEmuDroid Remote para esta pasta de dados (área de trabalho e menu Iniciar no Windows, menu de aplicativos no Linux) e sai.",
                    "Make shortcuts that open the manager and the RustEmuDroid Remote window on this data folder (desktop and Start menu on Windows, applications menu on Linux), then exit.",
                    "Crea accesos directos al gestor y a la ventana RustEmuDroid Remote para esta carpeta de datos (escritorio y menú Inicio en Windows, menú de aplicaciones en Linux) y sale.",
                ),
            )],
        )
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
            ("instance", l.pick(
                "Abre esta instância (nome, ID ou número de instances list) em vez do perfil das Configurações.",
                "Open this instance (name, ID or number from instances list) instead of the profile in Settings.",
                "Abre esta instancia (nombre, ID o número de instances list) en lugar del perfil de los Ajustes.",
            )),
    ])
}

fn instances_help(command: Command, l: Locale) -> Command {
    let which = l.pick(
        "Instância: nome, ID ou número de instances list.",
        "Instance: name, ID or number from instances list.",
        "Instancia: nombre, ID o número de instances list.",
    );
    let several = l.pick(
        "Instâncias: nome, ID ou número de instances list.",
        "Instances: name, ID or number from instances list.",
        "Instancias: nombre, ID o número de instances list.",
    );
    let timeout = l.pick(
        "Tempo máximo de espera, em segundos.",
        "Longest wait, in seconds.",
        "Tiempo máximo de espera, en segundos.",
    );
    let hardware = |cmd: Command| {
        arguments(
            cmd,
            [
                (
                    "cores",
                    l.pick(
                        "Núcleos do processador.",
                        "Processor cores.",
                        "Núcleos del procesador.",
                    ),
                ),
                (
                    "ram",
                    l.pick("Memória em MB.", "Memory in MB.", "Memoria en MB."),
                ),
                (
                    "screen",
                    l.pick(
                        "Tela: LARGURAxALTURA@DPI, como 1280x720@240.",
                        "Screen: WIDTHxHEIGHT@DPI, such as 1280x720@240.",
                        "Pantalla: ANCHOxALTO@DPI, como 1280x720@240.",
                    ),
                ),
            ],
        )
    };
    command
        .about(l.pick(
            "Várias instâncias do Android: listar, criar, copiar, iniciar e parar.",
            "Several Android instances: list, create, copy, start and stop them.",
            "Varias instancias de Android: enumerar, crear, copiar, iniciar y detener.",
        ))
        .mut_subcommand("list", |cmd| {
            cmd.about(l.pick(
                "Lista as instâncias, o que cada uma usa e se está rodando.",
                "List the instances, what each one uses and whether it runs.",
                "Enumera las instancias, lo que usa cada una y si está en ejecución.",
            ))
        })
        .mut_subcommand("create", |cmd| {
            arguments(hardware(cmd).about(l.pick(
                "Cria uma instância com um Android limpo.",
                "Create an instance with a clean Android.",
                "Crea una instancia con un Android limpio.",
            )), [
                ("name", l.pick("Nome da instância.", "Name of the instance.", "Nombre de la instancia.")),
                ("image", l.pick("Imagem do Android.", "Android image.", "Imagen de Android.")),
            ])
        })
        .mut_subcommand("clone", |cmd| {
            arguments(hardware(cmd).about(l.pick(
                "Copia os apps e dados de uma instância parada para uma nova.",
                "Copy the apps and data of a stopped instance into a new one.",
                "Copia las aplicaciones y los datos de una instancia detenida a una nueva.",
            )), [
                ("source", which),
                ("name", l.pick("Nome da nova instância.", "Name of the new instance.", "Nombre de la nueva instancia.")),
            ])
        })
        .mut_subcommand("rename", |cmd| {
            arguments(cmd.about(l.pick(
                "Muda o nome de uma instância.",
                "Rename an instance.",
                "Cambia el nombre de una instancia.",
            )), [
                ("instance", which),
                ("name", l.pick("Novo nome.", "New name.", "Nuevo nombre.")),
            ])
        })
        .mut_subcommand("set", |cmd| {
            arguments(hardware(cmd).about(l.pick(
                "Muda núcleos, memória, tela e som de uma instância. Vale no próximo início do Android.",
                "Change an instance's cores, memory, screen and sound. Applies the next time Android starts.",
                "Cambia los núcleos, la memoria, la pantalla y el sonido de una instancia. Se aplica la próxima vez que se inicie Android.",
            )), [
                ("instance", which),
                ("mute", l.pick("Android sem som.", "Android without sound.", "Android sin sonido.")),
                ("mute_minimized", l.pick(
                    "Sem som enquanto a janela estiver minimizada.",
                    "No sound while the window is minimised.",
                    "Sin sonido mientras la ventana esté minimizada.",
                )),
            ])
        })
        .mut_subcommand("delete", |cmd| {
            arguments(cmd.about(l.pick(
                "Apaga uma instância parada, com os apps e dados dela.",
                "Delete a stopped instance with its apps and data.",
                "Borra una instancia detenida con sus aplicaciones y datos.",
            )), [
                ("instance", which),
                ("yes", l.pick(
                    "Confirma que os apps e dados serão apagados.",
                    "Confirm that the apps and data will be deleted.",
                    "Confirma que se borrarán las aplicaciones y los datos.",
                )),
            ])
        })
        .mut_subcommand("start", |cmd| {
            arguments(cmd.about(l.pick(
                "Abre a janela de cada instância, que inicia o Android dela.",
                "Open each instance's window, which starts its Android.",
                "Abre la ventana de cada instancia, que inicia su Android.",
            )), [
                ("instances", several),
                ("interval", l.pick(
                    "Segundos entre um início e o próximo. Padrão: o do gerenciador.",
                    "Seconds between one start and the next. Default: the manager's.",
                    "Segundos entre un inicio y el siguiente. Predeterminado: el del gestor.",
                )),
                ("wait", l.pick(
                    "Espera o Android de cada uma terminar de iniciar.",
                    "Wait until each one's Android has finished starting.",
                    "Espera a que el Android de cada una termine de iniciarse.",
                )),
                ("timeout", timeout),
            ])
        })
        .mut_subcommand("arrange", |cmd| {
            arguments(cmd.about(l.pick(
                "Organiza as janelas das instâncias abertas, como o botão Organizar janelas do gerenciador.",
                "Arrange the open instances' windows, as the manager's Arrange windows button does.",
                "Organiza las ventanas de las instancias abiertas, como el botón Organizar ventanas del gestor.",
            )), [
                ("layout", l.pick(
                    "Grade (grid) ou cascata (cascade). Padrão: a do gerenciador.",
                    "Grid or cascade. Default: the manager's.",
                    "Cuadrícula (grid) o cascada (cascade). Predeterminado: el del gestor.",
                )),
                ("per_row", l.pick(
                    "Janelas por linha na grade. Padrão: o do gerenciador.",
                    "Windows per row in the grid. Default: the manager's.",
                    "Ventanas por fila en la cuadrícula. Predeterminado: el del gestor.",
                )),
            ])
        })
        .mut_subcommand("stop", |cmd| {
            arguments(cmd.about(l.pick(
                "Desliga o Android das instâncias e fecha as janelas delas.",
                "Shut down the instances' Android and close their windows.",
                "Apaga el Android de las instancias y cierra sus ventanas.",
            )), [
                ("instances", several),
                ("timeout", timeout),
            ])
        })
}

#[cfg(test)]
#[test]
fn instance_commands_parse_and_have_help_in_every_language() {
    use crate::instances::cli::Command as Instances;
    let parse = |args: &[&str]| parse_args(args.iter().map(OsString::from).collect());
    let action = |args: &[&str]| match parse(args) {
        Ok(Cli {
            command: crate::Action::Instances { action },
            ..
        }) => action,
        Ok(_) => panic!("{args:?}: another command"),
        Err((error, _)) => panic!("{args:?}: {error}"),
    };
    assert!(matches!(
        action(&["rustemudroid", "instances", "list"]),
        Instances::List
    ));
    assert!(matches!(
        action(&[
            "rustemudroid",
            "instances",
            "create",
            "Farm 1",
            "--image",
            "android11",
            "--cores",
            "2",
            "--ram",
            "3072",
            "--screen",
            "1280x720@240",
        ]),
        Instances::Create {
            image: crate::runtime_install::ImageChoice::Android11,
            ..
        }
    ));
    assert!(matches!(
        action(&[
            "rustemudroid",
            "instances",
            "clone",
            "0",
            "Copy",
            "--cores",
            "2"
        ]),
        Instances::Clone { .. }
    ));
    assert!(matches!(
        action(&["rustemudroid", "instances", "rename", "a", "b"]),
        Instances::Rename { .. }
    ));
    assert!(matches!(
        action(&[
            "rustemudroid",
            "instances",
            "set",
            "a",
            "--mute",
            "on",
            "--mute-minimized",
            "off"
        ]),
        Instances::Set {
            mute: Some(true),
            mute_minimized: Some(false),
            ..
        }
    ));
    assert!(matches!(
        action(&["rustemudroid", "instances", "delete", "a", "--yes"]),
        Instances::Delete { yes: true, .. }
    ));
    assert!(matches!(
        action(&[
            "rustemudroid",
            "instances",
            "start",
            "a",
            "b",
            "--interval",
            "0",
            "--wait"
        ]),
        Instances::Start {
            interval: Some(0),
            wait: true,
            ..
        }
    ));
    assert!(matches!(
        action(&["rustemudroid", "instances", "stop", "a"]),
        Instances::Stop { .. }
    ));
    assert!(matches!(
        action(&[
            "rustemudroid",
            "instances",
            "arrange",
            "--layout",
            "cascade"
        ]),
        Instances::Arrange {
            layout: Some(crate::instances::Arrangement::Cascade),
            per_row: None
        }
    ));
    // A screen without its DPI, a start without an instance, an unknown
    // image and a switch that is neither on nor off are refused.
    for args in [
        &[
            "rustemudroid",
            "instances",
            "create",
            "x",
            "--screen",
            "1280x720",
        ][..],
        &["rustemudroid", "instances", "start"],
        &[
            "rustemudroid",
            "instances",
            "create",
            "x",
            "--image",
            "android9",
        ],
        &["rustemudroid", "instances", "set", "x", "--mute", "maybe"],
    ] {
        assert!(parse(args).is_err(), "{args:?}");
    }
    #[cfg(feature = "ui")]
    {
        assert!(matches!(
            parse(&["rustemudroid", "ui", "--instance", "Farm 1"]),
            Ok(Cli {
                command: crate::Action::Ui {
                    instance: Some(_),
                    ..
                },
                ..
            })
        ));
        assert!(matches!(
            parse(&["rustemudroid", "manager", "--shortcut"]),
            Ok(Cli {
                command: crate::Action::Manager { shortcut: true, .. },
                ..
            })
        ));
        // The icon in the tray: started by RustEmuDroid itself.
        assert!(matches!(
            parse(&["rustemudroid", "manager", "--tray"]),
            Ok(Cli {
                command: crate::Action::Manager {
                    tray: true,
                    shortcut: false,
                    update: false,
                },
                ..
            })
        ));
    }
    for locale in [Locale::PtBr, Locale::EnUs, Locale::EsEs] {
        let mut command = cli_command(locale);
        let instances = command.find_subcommand_mut("instances").unwrap();
        assert!(instances.get_about().is_some());
        for name in [
            "list", "create", "clone", "rename", "set", "delete", "start", "arrange", "stop",
        ] {
            let sub = instances.find_subcommand(name).unwrap();
            assert!(sub.get_about().is_some(), "{name}");
            for argument in sub.get_arguments() {
                assert!(
                    argument.get_help().is_some(),
                    "{name} {}",
                    argument.get_id()
                );
            }
        }
    }
    // The Spanish help is Spanish, not the Portuguese doc comments.
    let mut command = cli_command(Locale::EsEs);
    let about = command
        .find_subcommand_mut("instances")
        .and_then(|command| command.find_subcommand("clone"))
        .and_then(|command| command.get_about())
        .unwrap()
        .to_string();
    assert!(about.starts_with("Copia las aplicaciones"), "{about}");
}

#[cfg(feature = "ui")]
fn remote_help(command: Command, l: Locale) -> Command {
    arguments(
        command.about(l.pick(
            "Jogar remoto: compartilha este Android ou mostra o de outro PC. Sem subcomando, abre a janela RustEmuDroid Remote.",
            "Remote play: share this Android or show another computer's. Without a subcommand, opens the RustEmuDroid Remote window.",
            "Juego remoto: comparte este Android o muestra el de otro equipo. Sin subcomando, abre la ventana RustEmuDroid Remote.",
        )),
        [(
            "shortcut",
            l.pick(
                "Cria atalhos da janela RustEmuDroid Remote para esta pasta de dados (área de trabalho e menu Iniciar no Windows, menu de aplicativos no Linux) e sai.",
                "Make shortcuts that open the RustEmuDroid Remote window on this data folder (desktop and Start menu on Windows, applications menu on Linux), then exit.",
                "Crea accesos directos a la ventana RustEmuDroid Remote para esta carpeta de datos (escritorio y menú Inicio en Windows, menú de aplicaciones en Linux) y sale.",
            ),
        )],
    )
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
                    "Abre a janela RustEmuDroid Remote, que mostra o Android de outro PC.",
                    "Open the RustEmuDroid Remote window, which shows another computer's Android.",
                    "Abre la ventana RustEmuDroid Remote, que muestra el Android de otro equipo.",
                )),
                [(
                    "link",
                    l.pick(
                        "Link de pareamento (rustemudroid://pair?...). Sem ele, a janela lista os PCs pareados.",
                        "Pairing link (rustemudroid://pair?...). Without it, the window lists the paired computers.",
                        "Enlace de emparejamiento (rustemudroid://pair?...). Sin él, la ventana enumera los equipos emparejados.",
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
                action: Some(crate::RemoteAction::Devices {
                    action: crate::DevicesAction::Revoke { .. }
                }),
                shortcut: false,
            },
            ..
        })
    ));
    assert!(matches!(
        parse(&["rustemudroid", "remote", "host"]),
        Ok(Cli {
            command: crate::Action::Remote {
                action: Some(crate::RemoteAction::Host { avd: None }),
                ..
            },
            ..
        })
    ));
    // The remote window: on its own, with a link, and its shortcuts.
    assert!(matches!(
        parse(&["rustemudroid", "remote"]),
        Ok(Cli {
            command: crate::Action::Remote {
                action: None,
                shortcut: false
            },
            ..
        })
    ));
    assert!(matches!(
        parse(&["rustemudroid", "remote", "connect"]),
        Ok(Cli {
            command: crate::Action::Remote {
                action: Some(crate::RemoteAction::Connect { link: None }),
                ..
            },
            ..
        })
    ));
    assert!(matches!(
        parse(&[
            "rustemudroid",
            "remote",
            "connect",
            "rustemudroid://pair?a=1"
        ]),
        Ok(Cli {
            command: crate::Action::Remote {
                action: Some(crate::RemoteAction::Connect { link: Some(_) }),
                ..
            },
            ..
        })
    ));
    assert!(matches!(
        parse(&["rustemudroid", "remote", "--shortcut"]),
        Ok(Cli {
            command: crate::Action::Remote {
                action: None,
                shortcut: true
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
            ("gles32", l.pick(
                "OpenGL ES 3.2 pelo ANGLE para os apps que você instalou, menos os jogos cujo perfil mantém o driver próprio do Android. Só na imagem Android 17 com Google Play e com o Vulkan na placa de vídeo.",
                "OpenGL ES 3.2 through ANGLE for the apps you installed, except games whose profile keeps Android's own driver. Only on the Android 17 Google Play image, with Vulkan on the graphics card.",
                "OpenGL ES 3.2 mediante ANGLE para las apps que instalaste, salvo los juegos cuyo perfil mantiene el controlador propio de Android. Solo en la imagen Android 17 con Google Play y con Vulkan en la tarjeta gráfica.",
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
