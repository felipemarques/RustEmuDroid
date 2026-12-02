//! `rustemudroid instances …`: the manager's actions on the command line.

use std::{
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
    time::Duration,
};

use super::{
    Registry, Source,
    avd_config::{self, Hardware, Screen},
    disk,
    session::{self, Launch, State},
};
use crate::{Result, UsageError, locale::Locale, runtime_install::ImageChoice};

#[derive(clap::Subcommand)]
pub(crate) enum Command {
    /// Lista as instâncias, o que cada uma usa e se está rodando.
    List,
    /// Cria uma instância com um Android limpo.
    Create {
        /// Nome da instância.
        name: String,
        /// Imagem do Android.
        #[arg(long, value_enum, default_value_t = ImageChoice::GooglePlay)]
        image: ImageChoice,
        #[command(flatten)]
        hardware: HardwareArgs,
    },
    /// Copia os apps e dados de uma instância parada para uma nova.
    Clone {
        /// Instância de origem: nome, ID ou número.
        source: String,
        /// Nome da nova instância.
        name: String,
        #[command(flatten)]
        hardware: HardwareArgs,
    },
    /// Muda o nome de uma instância.
    Rename {
        /// Instância: nome, ID ou número.
        instance: String,
        /// Novo nome.
        name: String,
    },
    /// Muda núcleos, memória, tela e som de uma instância.
    Set {
        /// Instância: nome, ID ou número.
        instance: String,
        #[command(flatten)]
        hardware: HardwareArgs,
        /// Android sem som.
        #[arg(long, value_name = "on|off", value_parser = on_off)]
        mute: Option<bool>,
        /// Sem som enquanto a janela estiver minimizada.
        #[arg(long, value_name = "on|off", value_parser = on_off)]
        mute_minimized: Option<bool>,
    },
    /// Apaga uma instância parada, com os apps e dados dela.
    Delete {
        /// Instância: nome, ID ou número.
        instance: String,
        /// Confirma que os apps e dados serão apagados.
        #[arg(long)]
        yes: bool,
    },
    /// Abre a janela de cada instância, que inicia o Android dela.
    Start {
        /// Instâncias: nome, ID ou número.
        #[arg(required = true)]
        instances: Vec<String>,
        /// Segundos entre um início e o próximo. Padrão: o do gerenciador.
        #[arg(long)]
        interval: Option<u32>,
        /// Espera o Android de cada uma terminar de iniciar.
        #[arg(long)]
        wait: bool,
        /// Tempo máximo de espera, em segundos.
        #[arg(long, default_value_t = 300)]
        timeout: u64,
    },
    /// Organiza as janelas das instâncias abertas.
    Arrange {
        /// Grade ou cascata. Padrão: a do gerenciador.
        #[arg(long, value_enum)]
        layout: Option<super::Arrangement>,
        /// Janelas por linha na grade. Padrão: o do gerenciador.
        #[arg(long)]
        per_row: Option<u32>,
    },
    /// Desliga o Android das instâncias e fecha as janelas delas.
    Stop {
        /// Instâncias: nome, ID ou número.
        #[arg(required = true)]
        instances: Vec<String>,
        /// Tempo máximo de espera, em segundos.
        #[arg(long, default_value_t = 120)]
        timeout: u64,
    },
}

#[derive(clap::Args, Clone, Default)]
pub(crate) struct HardwareArgs {
    /// Núcleos do processador.
    #[arg(long)]
    cores: Option<u32>,
    /// Memória em MB.
    #[arg(long, value_name = "MB")]
    ram: Option<u32>,
    /// Tela: LARGURAxALTURA@DPI, como 1280x720@240.
    #[arg(long, value_name = "WxH@DPI", value_parser = parse_screen)]
    screen: Option<Screen>,
}

impl HardwareArgs {
    fn any(&self) -> bool {
        self.cores.is_some() || self.ram.is_some() || self.screen.is_some()
    }

    fn over(&self, mut hardware: Hardware) -> Hardware {
        hardware.cores = self.cores.unwrap_or(hardware.cores);
        hardware.ram_mb = self.ram.unwrap_or(hardware.ram_mb);
        hardware.screen = self.screen.unwrap_or(hardware.screen);
        hardware
    }
}

fn on_off(value: &str) -> std::result::Result<bool, String> {
    match value.to_ascii_lowercase().as_str() {
        "on" | "true" | "yes" | "1" => Ok(true),
        "off" | "false" | "no" | "0" => Ok(false),
        _ => Err("on | off".into()),
    }
}

pub(crate) fn parse_screen(value: &str) -> std::result::Result<Screen, String> {
    let shape = "WIDTHxHEIGHT@DPI, 1280x720@240";
    let (size, density) = value.split_once('@').ok_or(shape)?;
    let (width, height) = size.split_once(['x', 'X', '×']).ok_or(shape)?;
    let number = |text: &str| text.trim().parse::<u32>().map_err(|_| shape.to_owned());
    Ok(Screen::new(
        number(width)?,
        number(height)?,
        number(density)?,
    ))
}

pub(crate) fn run(
    command: &Command,
    base: &Path,
    sdk: Option<PathBuf>,
    lang: Option<Locale>,
) -> Result<()> {
    let l = lang.unwrap_or_default();
    let sdk = sdk.or_else(|| super::launcher_sdk(base));
    match command {
        Command::List => list(base, l),
        Command::Create {
            name,
            image,
            hardware,
        } => {
            let start = match image {
                ImageChoice::Original => Hardware {
                    cores: 4,
                    ram_mb: 3072,
                    screen: Screen::new(1080, 1920, 420),
                },
                _ => Hardware::DEFAULT,
            };
            let made = super::create(
                base,
                sdk.as_deref(),
                name,
                Source::Clean(*image),
                hardware.any().then(|| hardware.over(start)),
                l,
                &AtomicBool::new(false),
                |_, _| {},
            )?;
            println!(
                "{}: {} ({})",
                l.pick("Instância criada", "Instance created", "Instancia creada"),
                made.name,
                made.id
            );
            Ok(())
        }
        Command::Clone {
            source,
            name,
            hardware,
        } => {
            let registry = Registry::open(base, l)?;
            let from = registry
                .find(source)
                .cloned()
                .ok_or_else(|| super::unknown(source, l))?;
            let start = avd_config::read(&from.root(base));
            let mut shown = 0;
            let made = super::create(
                base,
                sdk.as_deref(),
                name,
                Source::Copy(from.id.clone()),
                hardware.any().then(|| hardware.over(start)),
                l,
                &AtomicBool::new(false),
                |done, total| {
                    let percent = (done * 100).checked_div(total).unwrap_or(100);
                    if percent >= shown {
                        eprintln!("{} {percent}%", l.pick("Copiando", "Copying", "Copiando"));
                        shown = percent + 10;
                    }
                },
            )?;
            println!(
                "{}: {} ({}), {} {}",
                l.pick("Instância criada", "Instance created", "Instancia creada"),
                made.name,
                made.id,
                l.pick("cópia de", "copy of", "copia de"),
                from.name
            );
            Ok(())
        }
        Command::Rename { instance, name } => {
            let renamed = super::rename(base, instance, name, l)?;
            println!("{} ({})", renamed.name, renamed.id);
            Ok(())
        }
        Command::Set {
            instance,
            hardware,
            mute,
            mute_minimized,
        } => {
            let registry = Registry::open(base, l)?;
            let found = registry
                .find(instance)
                .cloned()
                .ok_or_else(|| super::unknown(instance, l))?;
            let root = found.root(base);
            if hardware.any() {
                avd_config::write(&root, &hardware.over(avd_config::read(&root)), l)?;
            }
            if mute.is_some() || mute_minimized.is_some() {
                super::set_sound(
                    base,
                    &found.id,
                    mute.unwrap_or(found.mute),
                    mute_minimized.unwrap_or(found.mute_minimized),
                    l,
                )?;
            }
            println!(
                "{} {}",
                found.name,
                l.pick(
                    "atualizada. As mudanças valem no próximo início do Android.",
                    "updated. The changes apply the next time Android starts.",
                    "actualizada. Los cambios se aplican la próxima vez que se inicie Android.",
                )
            );
            Ok(())
        }
        Command::Delete { instance, yes } => {
            if !yes {
                return Err(UsageError(
                    l.pick(
                        "Apagar uma instância apaga os apps e dados dela. Confirme com --yes.",
                        "Deleting an instance deletes its apps and data. Confirm with --yes.",
                        "Borrar una instancia borra sus aplicaciones y datos. Confírmalo con --yes.",
                    )
                    .into(),
                )
                .into());
            }
            let gone = super::delete(base, instance, l)?;
            println!(
                "{}: {}",
                l.pick("Instância apagada", "Instance deleted", "Instancia borrada"),
                gone.name
            );
            Ok(())
        }
        Command::Start {
            instances,
            interval,
            wait,
            timeout,
        } => {
            let registry = Registry::open(base, l)?;
            let interval = interval.unwrap_or(registry.manager.batch_interval);
            let chosen = instances
                .iter()
                .map(|key| {
                    registry
                        .find(key)
                        .cloned()
                        .ok_or_else(|| super::unknown(key, l))
                })
                .collect::<Result<Vec<_>>>()?;
            let launch = Launch {
                base: base.to_owned(),
                sdk: sdk.clone(),
                locale: lang,
            };
            for (index, instance) in chosen.iter().enumerate() {
                let root = instance.root(base);
                if session::state(&root) != State::Stopped {
                    println!(
                        "{}: {}",
                        instance.name,
                        l.pick("já está aberta", "already open", "ya está abierta")
                    );
                    continue;
                }
                if index > 0 && interval > 0 {
                    std::thread::sleep(Duration::from_secs(interval.into()));
                }
                let child = launch.start(&instance.id, &root)?;
                println!(
                    "{}: {} ({} {})",
                    instance.name,
                    l.pick("iniciando", "starting", "iniciando"),
                    l.pick("processo", "process", "proceso"),
                    child.id()
                );
            }
            if *wait {
                for instance in &chosen {
                    let root = instance.root(base);
                    // Ends early when the window closes (a failed start), or
                    // when it never opens.
                    let started = std::time::Instant::now();
                    let mut seen = false;
                    session::wait_for(Duration::from_secs(*timeout), || {
                        match session::client(&root) {
                            Some(client) => {
                                seen = true;
                                client.ready
                            }
                            None => seen || started.elapsed() > Duration::from_secs(60),
                        }
                    });
                    match session::client(&root) {
                        Some(client) if client.ready => println!(
                            "{}: {} ({})",
                            instance.name,
                            l.pick("Android pronto", "Android ready", "Android listo"),
                            client.serial.unwrap_or_default()
                        ),
                        _ => {
                            return Err(format!(
                                "{}: {}",
                                instance.name,
                                l.pick(
                                    "o Android não terminou de iniciar no tempo.",
                                    "Android did not finish starting in time.",
                                    "Android no terminó de iniciarse a tiempo.",
                                )
                            )
                            .into());
                        }
                    }
                }
            }
            Ok(())
        }
        Command::Arrange { layout, per_row } => {
            if super::layout::wayland() {
                return Err(super::layout::wayland_note(l).into());
            }
            let mut registry = Registry::open(base, l)?;
            if let Some(layout) = layout {
                registry.manager.arrangement = *layout;
            }
            if let Some(per_row) = per_row {
                registry.manager.per_row =
                    (*per_row).clamp(1, super::ManagerSettings::PER_ROW_LIMIT);
            }
            let placed = super::layout::arrange_open(base, &registry, None)?;
            if placed.is_empty() {
                println!(
                    "{}",
                    l.pick(
                        "Nenhuma janela de instância aberta para organizar.",
                        "No open instance window to arrange.",
                        "Ninguna ventana de instancia abierta para organizar.",
                    )
                );
            }
            for (id, rect) in placed {
                let name = registry.get(&id).map_or(id.as_str(), |i| i.name.as_str());
                println!(
                    "{name}: {},{} {}x{}",
                    rect.x, rect.y, rect.width, rect.height
                );
            }
            Ok(())
        }
        Command::Stop { instances, timeout } => {
            let registry = Registry::open(base, l)?;
            let chosen = instances
                .iter()
                .map(|key| {
                    registry
                        .find(key)
                        .cloned()
                        .ok_or_else(|| super::unknown(key, l))
                })
                .collect::<Result<Vec<_>>>()?;
            for instance in &chosen {
                let root = instance.root(base);
                match session::state(&root) {
                    State::Stopped => println!(
                        "{}: {}",
                        instance.name,
                        l.pick("já está parada", "already stopped", "ya está detenida")
                    ),
                    _ if session::client(&root).is_none() => {
                        return Err(format!(
                            "{}: {}",
                            instance.name,
                            l.pick(
                                "o Android foi iniciado fora de uma janela do RustEmuDroid. Encerre-o onde foi iniciado.",
                                "its Android was started outside a RustEmuDroid window. Stop it where it was started.",
                                "su Android se inició fuera de una ventana de RustEmuDroid. Detenlo donde se inició.",
                            )
                        )
                        .into());
                    }
                    _ => {
                        session::request_stop(&root)?;
                        println!(
                            "{}: {}",
                            instance.name,
                            l.pick("desligando", "shutting down", "apagando")
                        );
                    }
                }
            }
            for instance in &chosen {
                let root = instance.root(base);
                if !session::wait_for(Duration::from_secs(*timeout), || {
                    session::state(&root) == State::Stopped
                }) {
                    return Err(format!(
                        "{}: {}",
                        instance.name,
                        l.pick(
                            "não desligou no tempo.",
                            "did not shut down in time.",
                            "no se apagó a tiempo.",
                        )
                    )
                    .into());
                }
                println!(
                    "{}: {}",
                    instance.name,
                    l.pick("parada", "stopped", "detenida")
                );
            }
            Ok(())
        }
    }
}

/// The state as the list says it.
pub(crate) fn state_label(state: State, l: Locale) -> &'static str {
    match state {
        State::Stopped => l.pick("Desligada", "Stopped", "Apagada"),
        State::Starting => l.pick("Iniciando", "Starting", "Iniciando"),
        State::Running => l.pick("Rodando", "Running", "En ejecución"),
    }
}

fn list(base: &Path, l: Locale) -> Result<()> {
    let registry = Registry::open(base, l)?;
    let mut rows = vec![[
        l.pick("Nº", "No.", "N.º").to_owned(),
        "ID".to_owned(),
        l.pick("NOME", "NAME", "NOMBRE").to_owned(),
        "ANDROID".to_owned(),
        l.pick("NÚCLEOS · RAM", "CORES · RAM", "NÚCLEOS · RAM")
            .to_owned(),
        l.pick("RESOLUÇÃO", "RESOLUTION", "RESOLUCIÓN").to_owned(),
        l.pick("DISCO", "DISK", "DISCO").to_owned(),
        l.pick("ESTADO", "STATE", "ESTADO").to_owned(),
        "ADB".to_owned(),
    ]];
    for (index, instance) in registry.instances.iter().enumerate() {
        let root = instance.root(base);
        let facts = avd_config::facts(&root);
        let state = session::state(&root);
        let serial = session::client(&root)
            .and_then(|client| client.serial)
            .filter(|_| state == State::Running)
            .unwrap_or_else(|| "—".into());
        rows.push([
            index.to_string(),
            instance.id.clone(),
            instance.name.clone(),
            avd_config::android_label(facts.api),
            Hardware::cores_and_memory(facts.cores, facts.memory_mb()),
            facts.screen.map_or_else(|| "—".to_owned(), Screen::short),
            disk::human(disk::usage(&root, base), l),
            state_label(state, l).to_owned(),
            serial,
        ]);
    }
    let widths: Vec<usize> = (0..rows[0].len())
        .map(|column| {
            rows.iter()
                .map(|row| row[column].chars().count())
                .max()
                .unwrap_or(0)
        })
        .collect();
    for row in &rows {
        let line = row
            .iter()
            .zip(&widths)
            .map(|(cell, width)| format!("{cell:<width$}"))
            .collect::<Vec<_>>()
            .join("  ");
        println!("{}", line.trim_end());
    }
    if registry.instances.is_empty() {
        println!(
            "{}",
            l.pick(
                "Nenhuma instância. Crie uma com: instances create NOME",
                "No instances. Create one with: instances create NAME",
                "Ninguna instancia. Crea una con: instances create NOMBRE",
            )
        );
    }
    Ok(())
}

/// `manager --shortcut` and the manager's button: the shortcuts of the
/// manager and of the remote window on this data folder.
pub(crate) fn shortcuts(base: &Path, l: Locale) -> Result<Vec<PathBuf>> {
    let mut written = shortcut(base, l)?;
    written.extend(remote_shortcut(base, l)?);
    Ok(written)
}

/// The name of the remote window's shortcuts.
const REMOTE_NAME: &str = "RustEmuDroid Remote";
/// The remote window's entry in the Linux applications menu.
#[cfg(not(windows))]
const REMOTE_ENTRY: &str = "rustemudroid-remote.desktop";

/// `remote --shortcut` and the remote window's button: shortcuts that open
/// the remote window ("RustEmuDroid Remote") on this data folder.
pub(crate) fn remote_shortcut(base: &Path, l: Locale) -> Result<Vec<PathBuf>> {
    let name = REMOTE_NAME;
    #[cfg(windows)]
    {
        let _ = l;
        super::windows_desktop::create_shortcuts_for(base, name, "remote")
    }
    #[cfg(not(windows))]
    {
        let entry = desktop_entry(
            name,
            l.pick(
                "Jogar no Android de outro PC",
                "Play another computer's Android",
                "Jugar en el Android de otro equipo",
            ),
            &std::env::current_exe()?,
            base,
            "remote",
        );
        let folder = applications_folder()?;
        std::fs::create_dir_all(&folder)?;
        let path = folder.join(REMOTE_ENTRY);
        std::fs::write(&path, entry)?;
        Ok(vec![path])
    }
}

/// The shortcuts that [`remote_shortcut`] makes are there and open the
/// remote window of this program on this data folder.
pub(crate) fn remote_shortcut_present(base: &Path) -> bool {
    #[cfg(windows)]
    {
        super::windows_desktop::shortcuts_present(base, REMOTE_NAME, "remote")
    }
    #[cfg(not(windows))]
    {
        let (Ok(exe), Ok(folder)) = (std::env::current_exe(), applications_folder()) else {
            return false;
        };
        std::fs::read_to_string(folder.join(REMOTE_ENTRY)).is_ok_and(|entry| {
            entry
                .lines()
                .any(|line| line == exec_line(&exe, base, "remote"))
        })
    }
}

/// The applications menu's folder of this user (Linux).
#[cfg(not(windows))]
fn applications_folder() -> Result<PathBuf> {
    Ok(std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .ok_or("HOME")?
        .join("applications"))
}

/// An applications menu entry that runs `subcommand` on `base` (Linux). The
/// window class is the entry's name, which the remote window sets.
#[cfg(not(windows))]
fn desktop_entry(name: &str, comment: &str, exe: &Path, base: &Path, subcommand: &str) -> String {
    format!(
        "[Desktop Entry]
Type=Application
Name={name}
Comment={comment}
{}
Terminal=false
Categories=Game;Emulator;
StartupWMClass=rustemudroid-{subcommand}
",
        exec_line(exe, base, subcommand),
    )
}

/// The `Exec=` line of an entry that runs `subcommand` on `base` (Linux).
#[cfg(not(windows))]
fn exec_line(exe: &Path, base: &Path, subcommand: &str) -> String {
    let quote = |path: &Path| format!("\"{}\"", path.display().to_string().replace('"', "\\\""));
    format!(
        "Exec={} --state-dir {} {subcommand}",
        quote(exe),
        quote(base)
    )
}

/// `manager --shortcut`: shortcuts that open the manager on this data folder.
pub(crate) fn shortcut(base: &Path, l: Locale) -> Result<Vec<PathBuf>> {
    let name = "RustEmuDroid Multi";
    #[cfg(windows)]
    {
        let _ = l;
        super::windows_desktop::create_shortcuts(base, name)
    }
    #[cfg(not(windows))]
    {
        let exe = std::env::current_exe()?;
        let home = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share"))
            })
            .ok_or("HOME")?;
        let folder = home.join("applications");
        std::fs::create_dir_all(&folder)?;
        let quote =
            |path: &Path| format!("\"{}\"", path.display().to_string().replace('"', "\\\""));
        let entry = format!(
            "[Desktop Entry]\nType=Application\nName={name}\nComment={}\nExec={} --state-dir {} manager\nTerminal=false\nCategories=Game;Emulator;\n",
            l.pick(
                "Várias instâncias do Android ao mesmo tempo",
                "Several Android instances at once",
                "Varias instancias de Android a la vez",
            ),
            quote(&exe),
            quote(base),
        );
        let path = folder.join("rustemudroid-multi.desktop");
        std::fs::write(&path, entry)?;
        Ok(vec![path])
    }
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn the_remote_menu_entry_opens_the_remote_window_on_the_data_folder() {
        let entry = desktop_entry(
            "RustEmuDroid Remote",
            "Play another computer's Android",
            Path::new("/opt/rust emu/rustemudroid"),
            Path::new("/home/me/data \"x\""),
            "remote",
        );
        assert!(entry.starts_with("[Desktop Entry]\n"));
        assert!(entry.contains("\nName=RustEmuDroid Remote\n"));
        assert!(entry.contains(
            "\nExec=\"/opt/rust emu/rustemudroid\" --state-dir \"/home/me/data \\\"x\\\"\" remote\n"
        ));
        assert!(entry.contains("\nStartupWMClass=rustemudroid-remote\n"));
        let temp = tempfile::tempdir().unwrap();
        // SAFETY: tests in this module do not read the variable concurrently.
        unsafe { std::env::set_var("XDG_DATA_HOME", temp.path()) };
        let written = remote_shortcut(temp.path(), Locale::PtBr).unwrap();
        assert_eq!(
            written,
            [temp.path().join("applications/rustemudroid-remote.desktop")]
        );
        let text = std::fs::read_to_string(&written[0]).unwrap();
        assert!(text.contains("Comment=Jogar no Android de outro PC"));
        // Made for this data folder, in any language; not for another.
        assert!(remote_shortcut_present(temp.path()));
        assert!(!remote_shortcut_present(&temp.path().join("other")));
        let exe = std::env::current_exe().unwrap();
        std::fs::write(
            &written[0],
            text.replace(&exe.display().to_string(), "/old/rustemudroid"),
        )
        .unwrap();
        assert!(!remote_shortcut_present(temp.path()));
        std::fs::remove_file(&written[0]).unwrap();
        assert!(!remote_shortcut_present(temp.path()));
    }
}
