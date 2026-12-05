use std::{
    collections::VecDeque,
    ffi::OsStr,
    path::PathBuf,
    process::Command,
    sync::{Arc, Mutex, mpsc},
    thread,
};

use eframe::egui;

use crate::ui::{i18n::Locale, look::Look};

mod close_apps;

const HOME_PACKAGE: &str = "org.rustemudroid.home";
/// How often [`Controls::watch_open_app`] asks Android for the foreground app.
const OPEN_APP_INTERVAL: std::time::Duration = std::time::Duration::from_secs(5);
const HOME_ACTIVITY: &str = "org.rustemudroid.home/.HomeActivity";
const HOME_APK_VERSION: u32 = 7;
/// How often the client asks Home, while it is in front, for a look chosen
/// in its Theme tab.
const LOOK_SYNC_INTERVAL: std::time::Duration = std::time::Duration::from_secs(5);

pub enum Action {
    Louder,
    Quieter,
    ToggleMute,
    Rotate,
    Install(PathBuf),
    AndroidSettings,
    PrepareHome(Locale),
    SetHomeLocale(Locale),
    /// Hands the client's look to Home and reads back the one Home shows.
    /// `force`: Home takes it even over a choice made in its Theme tab.
    SyncLook {
        force: bool,
    },
    Applications,
    /// Closes every app in Android's recent apps, as the overview's
    /// **Clear all** does, and leaves Home in front.
    CloseApps,
}

pub enum Update {
    Notice(String),
    HomeReady,
    HomeLocaleUpdated,
    /// The look Home shows after [`Action::SyncLook`] sent `sent`.
    HomeLook {
        sent: Look,
        home: Look,
    },
    /// Android refused an APK that only has 32-bit code (`abis`), and this
    /// profile's image runs 64-bit apps only. The window offers the Android 11
    /// profile; the error stays in [`Controls::message`] too.
    ThirtyTwoBit {
        apk: PathBuf,
        abis: Vec<String>,
        /// Android's answer to the install.
        reply: String,
    },
}

#[derive(Clone)]
struct Guest {
    adb: PathBuf,
    serial: String,
    avd: PathBuf,
    locale: Locale,
    look: Look,
    fps_transport: Arc<Mutex<Option<String>>>,
}

impl Guest {
    fn surface_query(&self, command: &str) -> Option<String> {
        let mut transport = self.fps_transport.lock().ok()?;
        // Pin latency reads to the specific ADB connection that owns this profile.
        if command == "dumpsys SurfaceFlinger --list" || transport.is_none() {
            *transport = None;
            let devices =
                crate::android::bounded_adb(Command::new(&self.adb).args(["devices", "-l"]))?;
            let mut id = devices.lines().filter_map(|line| {
                let mut fields = line.split_whitespace();
                (fields.next() == Some(self.serial.as_str()) && fields.next() == Some("device"))
                    .then(|| fields.find_map(|v| v.strip_prefix("transport_id:")))?
            });
            let selected = id.next()?.parse::<std::num::NonZeroU64>().ok()?.to_string();
            if id.next().is_some() {
                return None;
            }
            // "emu" addresses the emulator console by serial; shell queries use the pinned transport.
            let path = crate::android::bounded_adb(Command::new(&self.adb).args([
                "-s",
                &self.serial,
                "emu",
                "avd",
                "path",
            ]))?;
            if std::path::Path::new(path.lines().next()?.trim()) != self.avd {
                return None;
            }
            *transport = Some(selected);
        }
        crate::android::bounded_adb(Command::new(&self.adb).args([
            "-t",
            transport.as_deref()?,
            "shell",
            command,
        ]))
    }
    fn home_apk_available(&self) -> bool {
        self.command([
            "shell",
            "cmd",
            "package",
            "path",
            "--user",
            "current",
            HOME_PACKAGE,
        ])
        .is_ok_and(|reply| reply.lines().any(|line| line.starts_with("package:")))
    }

    fn prepare_home(&self, locale: Locale) -> Result<Update, String> {
        use std::io::Write;
        let installed = self.command(["shell", "dumpsys", "package", HOME_PACKAGE])?;
        let version = installed.lines().find_map(|line| {
            line.split_whitespace()
                .next()?
                .strip_prefix("versionCode=")?
                .parse::<u32>()
                .ok()
        });
        // Package settings can outlive an APK the boot-time scanner rejected.
        let reinstall =
            version.unwrap_or_default() < HOME_APK_VERSION || !self.home_apk_available();
        if reinstall {
            let mut apk = tempfile::Builder::new()
                .suffix(".apk")
                .tempfile()
                .map_err(|e| e.to_string())?;
            apk.write_all(include_bytes!("../android/home/home.apk"))
                .map_err(|e| e.to_string())?;
            let message = self.locale.pick(
                "Falha ao instalar a tela inicial.",
                "Could not install the home screen.",
                "No se pudo instalar la pantalla de inicio.",
            );
            let out = self
                .command([
                    OsStr::new("install"),
                    OsStr::new("-r"),
                    OsStr::new("--no-streaming"),
                    apk.path().as_os_str(),
                ])
                .map_err(|detail| format!("{message} {detail}"))?;
            if !out.lines().any(|s| s.trim() == "Success") || !self.home_apk_available() {
                return Err(format!("{message} {out}"));
            }
        }
        self.set_home_locale(locale)?;
        let resolve = || {
            self.command([
                "shell",
                "cmd",
                "package",
                "resolve-activity",
                "--brief",
                "--user",
                "current",
                "-a",
                "android.intent.action.MAIN",
                "-c",
                "android.intent.category.HOME",
            ])
        };
        if !resolve()?.lines().any(|s| s.trim() == HOME_ACTIVITY) {
            self.command([
                "shell",
                "cmd",
                "package",
                "set-home-activity",
                "--user",
                "current",
                HOME_ACTIVITY,
            ])?;
            let resolved = resolve()?;
            if !resolved.lines().any(|s| s.trim() == HOME_ACTIVITY) {
                let message = self.locale.pick(
                    "O Android selecionou outra tela inicial.",
                    "Android selected a different home screen.",
                    "Android ha seleccionado otra pantalla de inicio.",
                );
                return Err(format!("{message} {resolved}"));
            }
        }
        let out = self.command([
            "shell",
            "am",
            "start",
            "-W",
            "--user",
            "current",
            "-a",
            "android.intent.action.MAIN",
            "-c",
            "android.intent.category.HOME",
            "-n",
            HOME_ACTIVITY,
        ])?;
        if !out.lines().any(|s| s.trim() == "Status: ok") {
            let message = self.locale.pick(
                "Falha ao abrir a tela inicial.",
                "Could not open the home screen.",
                "No se pudo abrir la pantalla de inicio.",
            );
            return Err(format!("{message} {out}"));
        }
        if reinstall {
            let message = self.locale.pick(
                "Falha ao gravar a tela inicial no disco.",
                "Could not flush home screen changes to disk.",
                "No se pudieron guardar en el disco los cambios de la pantalla de inicio.",
            );
            self.command(["shell", "sync"])
                .map_err(|detail| format!("{message} {detail}"))?;
        }
        Ok(Update::HomeReady)
    }

    fn set_home_locale(&self, locale: Locale) -> Result<Update, String> {
        let message = self.locale.pick(
            "O Android não confirmou o idioma da tela inicial.",
            "Android did not confirm the home screen language.",
            "Android no ha confirmado el idioma de la pantalla de inicio.",
        );
        let reply = self
            .command([
                "shell",
                "am",
                "broadcast",
                "--user",
                "current",
                "-n",
                "org.rustemudroid.home/.HomeLocaleReceiver",
                "-a",
                "org.rustemudroid.home.SET_LOCALE",
                "--es",
                "locale",
                locale.tag(),
            ])
            .map_err(|detail| format!("{message} {detail}"))?;
        let confirmed = reply.lines().any(|line| {
            line.strip_prefix("Broadcast completed: result=")
                .and_then(|value| value.split([',', ' ']).next())
                == Some("-1")
        });
        if !confirmed {
            return Err(format!("{message} {reply}"));
        }
        Ok(Update::HomeLocaleUpdated)
    }

    fn sync_look(&self, force: bool) -> Result<Update, String> {
        let sent = self.look;
        let reply = self.command(crate::ui::look::sync_args(sent, force));
        match reply.as_deref().ok().and_then(crate::ui::look::parse_reply) {
            Some(home) => Ok(Update::HomeLook { sent, home }),
            // Only a change made in Settings tells the person Home missed it.
            None if force => {
                let message = self.locale.pick(
                    "O Android não confirmou a cor e os cantos da tela inicial.",
                    "Android did not confirm the home screen's color and corners.",
                    "Android no ha confirmado el color y las esquinas de la pantalla de inicio.",
                );
                Err(format!("{message} {}", reply.unwrap_or_else(|e| e)))
            }
            None => Ok(Update::HomeLook { sent, home: sent }),
        }
    }

    fn command(&self, args: impl IntoIterator<Item = impl AsRef<OsStr>>) -> Result<String, String> {
        let mut cmd = Command::new(&self.adb);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW for the adb client.
        }
        let out = cmd
            .args(["-s", &self.serial])
            .args(args)
            .output()
            .map_err(|e| e.to_string())?;
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if out.status.success()
            && !stdout
                .lines()
                .any(|line| line.starts_with("KO:") || line.starts_with("Failure ["))
        {
            Ok(stdout)
        } else {
            Err(
                format!("{stdout} {}", String::from_utf8_lossy(&out.stderr).trim())
                    .trim()
                    .to_owned(),
            )
        }
    }

    /// Android's media volume step, if Android reports it.
    fn media_volume(&self) -> Option<u32> {
        let reply = self
            .command([
                "shell",
                "cmd",
                "media_session",
                "volume",
                "--stream",
                "3",
                "--get",
            ])
            .ok()?;
        parse_media_volume(&reply)
    }

    fn muted(&self) -> Result<bool, String> {
        match self
            .command(["shell", "cmd", "audio", "is-stream-mute", "3"])
            .as_deref()
        {
            Ok("true") => Ok(true),
            Ok("false") => Ok(false),
            _ => {
                let audio = self.command(["shell", "dumpsys", "audio"])?;
                audio
                    .split_once("- STREAM_MUSIC:")
                    .and_then(|(_, stream)| {
                        stream
                            .lines()
                            .skip(1)
                            .take_while(|s| !s.trim().is_empty())
                            .find_map(|s| s.trim().strip_prefix("Muted: ")?.parse().ok())
                    })
                    .ok_or_else(|| {
                        self.locale
                            .pick(
                                "O Android não informou o estado do áudio de mídia.",
                                "Android did not report the media audio state.",
                                "Android no ha comunicado el estado del sonido multimedia.",
                            )
                            .to_owned()
                    })
            }
        }
    }

    fn recent_tasks(&self) -> Result<Vec<close_apps::RecentTask>, String> {
        let dump = self.command(["shell", "dumpsys", "activity", "recents"])?;
        Ok(close_apps::visible_tasks(&dump))
    }

    fn close_apps(&self) -> Result<String, String> {
        let tasks = self.recent_tasks()?;
        // Home first: the overview closes and no app comes to the front
        // while the ones above it go.
        self.command(["shell", "input", "keyevent", "KEYCODE_HOME"])?;
        let closing: Vec<_> = tasks.iter().filter(|task| task.closable()).collect();
        let sdk = self
            .command(["shell", "getprop", "ro.build.version.sdk"])
            .ok()
            .and_then(|level| level.trim().parse().ok())
            .unwrap_or(0);
        let Some(remove) = close_apps::remove_command(&closing, sdk) else {
            return Ok(close_apps::closed_notice(0, self.locale));
        };
        self.command(["shell", &remove])?;
        let after = self.recent_tasks()?;
        let left = close_apps::left_open(&closing, &after);
        if !left.is_empty() {
            return Err(close_apps::left_open_error(&left, self.locale));
        }
        Ok(close_apps::closed_notice(closing.len(), self.locale))
    }

    fn verify_session(&self) -> Result<(), String> {
        let avd = self.command(["emu", "avd", "path"])?;
        if avd
            .lines()
            .next()
            .map(str::trim)
            .map(PathBuf::from)
            .as_ref()
            != Some(&self.avd)
        {
            return Err(self
                .locale
                .pick(
                    "A sessão do Android mudou.",
                    "The Android session changed.",
                    "La sesión de Android ha cambiado.",
                )
                .into());
        }
        Ok(())
    }

    fn perform(&self, action: Action) -> Result<Update, String> {
        self.verify_session()?;
        let notice = match action {
            Action::PrepareHome(locale) => return self.prepare_home(locale),
            Action::SetHomeLocale(locale) => return self.set_home_locale(locale),
            Action::SyncLook { force } => return self.sync_look(force),
            Action::Applications => {
                self.command([
                    "shell",
                    "am",
                    "start",
                    "--user",
                    "current",
                    "-a",
                    "android.intent.action.MAIN",
                    "-c",
                    "android.intent.category.HOME",
                    "-n",
                    "org.rustemudroid.home/.HomeActivity",
                    "--ez",
                    "apps",
                    "true",
                ])?;
                self.locale
                    .pick("Aplicativos", "Apps", "Aplicaciones")
                    .into()
            }
            Action::CloseApps => self.close_apps()?,
            Action::Louder | Action::Quieter => {
                let (direction, key) = if matches!(action, Action::Louder) {
                    ("RAISE", "KEYCODE_VOLUME_UP")
                } else {
                    ("LOWER", "KEYCODE_VOLUME_DOWN")
                };
                // Android's volume key shows Android's own volume bar. Its
                // first press only opens the bar; while the bar is open it
                // also steps the media volume. When the key did not step it,
                // the media stream is stepped directly, so every click shows
                // the bar and changes the volume by one step.
                let before = self.media_volume();
                let keyed = self.command(["shell", "input", "keyevent", key]).is_ok();
                let mut after = self.media_volume();
                for _ in 0..2 {
                    if !needs_step(before, after) {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    after = self.media_volume();
                }
                if !keyed || needs_step(before, after) {
                    let _ = self.command(["shell", "cmd", "audio", "adj-volume", "3", direction]);
                }
                self.media_volume()
                    .map(|n| {
                        format!(
                            "{}{n}",
                            self.locale.pick(
                                "Volume de mídia ",
                                "Media volume ",
                                "Volumen multimedia ",
                            )
                        )
                    })
                    .ok_or_else(|| {
                        self.locale.pick(
                            "O Android não confirmou o volume de mídia.",
                            "Android did not confirm the media volume.",
                            "Android no ha confirmado el volumen multimedia.",
                        )
                    })?
            }
            Action::ToggleMute => {
                let was_muted = self.muted()?;
                let cmd = if was_muted { "adj-unmute" } else { "adj-mute" };
                let _ = self.command(["shell", "cmd", "audio", cmd, "3"]);
                if self.muted()? == was_muted {
                    self.command(["shell", "input", "keyevent", "KEYCODE_VOLUME_MUTE"])?;
                    if self.muted()? == was_muted {
                        return Err(self
                            .locale
                            .pick(
                                "O Android não alterou o som de mídia.",
                                "Android did not change the media mute state.",
                                "Android no ha cambiado el estado del sonido multimedia.",
                            )
                            .into());
                    }
                }
                if was_muted {
                    self.locale.pick(
                        "Som de mídia ativado",
                        "Media sound on",
                        "Sonido multimedia activado",
                    )
                } else {
                    self.locale.pick(
                        "Mídia silenciada",
                        "Media muted",
                        "Sonido multimedia silenciado",
                    )
                }
                .into()
            }
            Action::Rotate => {
                self.command(["emu", "rotate"])?;
                self.locale
                    .pick(
                        "Rotação solicitada ao Android",
                        "Rotation requested",
                        "Rotación solicitada",
                    )
                    .into()
            }
            Action::Install(path) => {
                let reply =
                    match self.command([OsStr::new("install"), OsStr::new("-r"), path.as_os_str()])
                    {
                        Ok(reply) => reply,
                        Err(reply) => {
                            let Some(abis) = thirty_two_bit_abis(&path, &reply) else {
                                return Err(reply);
                            };
                            // Asked only now: what this profile's Android runs.
                            let abilist32 = self
                                .command(["shell", "getprop", "ro.product.cpu.abilist32"])
                                .unwrap_or_default();
                            if runs_32_bit_apps(&abilist32) {
                                // The image runs 32-bit apps, only not these ones.
                                return Err(reply);
                            }
                            return Ok(Update::ThirtyTwoBit {
                                apk: path,
                                abis,
                                reply,
                            });
                        }
                    };
                if !reply.lines().any(|line| line.trim() == "Success") {
                    let message = self.locale.pick(
                        "Falha ao instalar o APK.",
                        "Could not install the APK.",
                        "No se pudo instalar el APK.",
                    );
                    return Err(format!("{message} {reply}"));
                }
                self.locale
                    .pick("APK instalado", "APK installed", "APK instalado")
                    .into()
            }
            Action::AndroidSettings => {
                self.command(["shell", "am", "start", "-a", "android.settings.SETTINGS"])?;
                self.locale
                    .pick(
                        "Configurações do Android abertas",
                        "Opened Android settings",
                        "Ajustes de Android abiertos",
                    )
                    .into()
            }
        };
        Ok(Update::Notice(notice))
    }
}

pub struct Controls {
    guest: Arc<Guest>,
    pub(crate) surface_fps: crate::surface_fps::SurfaceFps,
    pending: Option<mpsc::Receiver<Result<Update, String>>>,
    queue: VecDeque<Action>,
    pub message: Option<Result<String, String>>,
    foreground: Option<String>,
    /// The last app Android reported in the foreground. Kept when a later
    /// query fails, as it does once the engine has stopped.
    last_app: Option<String>,
    next_open_app: std::time::Instant,
    foreground_query: Option<mpsc::Receiver<Option<String>>>,
    next_foreground: std::time::Instant,
    library_delta: i32,
    library_scroll_worker: Option<thread::JoinHandle<Result<(), String>>>,
    // Android was asked to turn since the last `take_rotation`.
    rotated: bool,
    /// Home of this version is installed and open: it understands the look.
    home_prepared: bool,
    next_look_sync: std::time::Instant,
}

impl Controls {
    #[cfg(all(test, windows))]
    pub(crate) fn for_screenshot(package: &str, root: &std::path::Path) -> Self {
        let mut controls = Self::new(root.join("no-adb.exe"), 0, root.into());
        controls.foreground = Some(package.into());
        controls.next_foreground += std::time::Duration::from_secs(60);
        controls
    }

    #[cfg(test)]
    pub(crate) fn guest_output(&self, args: &[&str]) -> Result<String, String> {
        self.guest.command(args.iter().copied())
    }
    pub fn new(adb: PathBuf, port: u16, avd: PathBuf) -> Self {
        Self {
            guest: Arc::new(Guest {
                adb,
                serial: format!("emulator-{port}"),
                avd,
                locale: Locale::default(),
                look: Look::default(),
                fps_transport: Arc::default(),
            }),
            surface_fps: Default::default(),
            pending: None,
            queue: VecDeque::new(),
            message: None,
            foreground: None,
            last_app: None,
            next_open_app: std::time::Instant::now(),
            foreground_query: None,
            next_foreground: std::time::Instant::now(),
            library_delta: 0,
            library_scroll_worker: None,
            rotated: false,
            home_prepared: false,
            next_look_sync: std::time::Instant::now(),
        }
    }

    /// Whether a rotation was asked for since the last call.
    /// The ADB client and the serial of this window's Android, for work
    /// that runs in its own thread (Try RustEmuDroid).
    pub(crate) fn adb_target(&self) -> (PathBuf, String) {
        (self.guest.adb.clone(), self.guest.serial.clone())
    }

    /// The virtual device of this window's Android, to check that its serial
    /// still belongs to this session.
    pub(crate) fn avd(&self) -> &std::path::Path {
        &self.guest.avd
    }

    pub(crate) fn take_rotation(&mut self) -> bool {
        std::mem::take(&mut self.rotated)
    }

    pub fn set_locale(&mut self, locale: Locale) {
        if self.guest.locale != locale {
            Arc::make_mut(&mut self.guest).locale = locale;
            self.message = None;
        }
    }
    /// The look sent to Home from now on.
    pub(crate) fn set_look(&mut self, look: Look) {
        if self.guest.look != look {
            Arc::make_mut(&mut self.guest).look = look;
        }
    }

    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }

    pub(crate) fn update_surface_fps(&mut self, enabled: bool, ctx: &egui::Context) {
        if !enabled {
            self.surface_fps.reset();
            return;
        }
        self.foreground_package(ctx);
        let guest = self.guest.clone();
        self.surface_fps
            .update(self.foreground.as_deref(), ctx, move |command| {
                guest.surface_query(command)
            });
    }

    pub(crate) fn library_wheel(&mut self, delta: i32, interactive: bool, ctx: &egui::Context) {
        if self
            .library_scroll_worker
            .as_ref()
            .is_some_and(|w| w.is_finished())
            && let Some(worker) = self.library_scroll_worker.take()
            && let Ok(Err(error)) = worker.join()
        {
            self.message = Some(Err(error));
        }
        if !interactive {
            self.library_delta = 0;
            return;
        }
        self.library_delta = (self.library_delta + delta).clamp(-30_000, 30_000);
        if self.library_delta == 0 || self.library_scroll_worker.is_some() {
            return;
        }
        // A first wheel action also resolves the foreground on a fresh install with no mappings.
        // Keep it pending during the lookup. Games with their own wheel bindings never reach here.
        let can_scroll = self
            .foreground_package(ctx)
            .is_none_or(|package| package == HOME_PACKAGE);
        if self.foreground_query.is_some() {
            return;
        }
        let distance = std::mem::take(&mut self.library_delta);
        if can_scroll {
            let guest = self.guest.clone();
            let ctx = ctx.clone();
            self.library_scroll_worker = Some(thread::spawn(move || {
                let result = guest.verify_session().and_then(|()| {
                    guest
                        .command([
                            "shell",
                            "am",
                            "broadcast",
                            "--user",
                            "current",
                            "--receiver-registered-only",
                            "--receiver-foreground",
                            "-p",
                            HOME_PACKAGE,
                            "-a",
                            "org.rustemudroid.home.SCROLL_LIBRARY",
                            "--ei",
                            "distance",
                            &distance.to_string(),
                        ])
                        .map(|_| ())
                });
                ctx.request_repaint();
                result
            }));
        }
    }

    /// The last app other than Home that Android reported in the foreground,
    /// if it is still the last one reported: the app that was open when the
    /// engine stopped.
    pub(crate) fn last_app(&self) -> Option<&str> {
        self.last_app
            .as_deref()
            .filter(|package| *package != HOME_PACKAGE)
    }

    /// Asks Android for the app in the foreground at most every
    /// [`OPEN_APP_INTERVAL`] while nothing else asks for it (the control
    /// mappings and the Android FPS counter ask every second), so that a
    /// failure can name the app that was open.
    pub(crate) fn watch_open_app(&mut self, ctx: &egui::Context) {
        let now = std::time::Instant::now();
        if self.foreground_query.is_some() {
            // An answer may be waiting; collecting it starts no new question
            // before `next_foreground`.
            self.foreground_package(ctx);
        } else if now >= self.next_open_app {
            self.next_open_app = now + OPEN_APP_INTERVAL;
            self.foreground_package(ctx);
        }
        // Only while Home is in front: a game never pays for the question.
        if self.home_prepared
            && !self.busy()
            && self.foreground.as_deref() == Some(HOME_PACKAGE)
            && now >= self.next_look_sync
        {
            self.next_look_sync = now + LOOK_SYNC_INTERVAL;
            self.send(Action::SyncLook { force: false }, ctx);
        }
    }

    /// The app Android last reported in front, without asking again.
    pub(crate) fn last_foreground(&self) -> Option<&str> {
        self.foreground.as_deref()
    }

    pub fn foreground_package(&mut self, ctx: &egui::Context) -> Option<&str> {
        if let Some(query) = &self.foreground_query {
            match query.try_recv() {
                Ok(package) => {
                    if package.is_some() {
                        self.last_app.clone_from(&package);
                    }
                    self.foreground = package;
                    self.foreground_query = None;
                    self.next_foreground =
                        std::time::Instant::now() + std::time::Duration::from_secs(1);
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.foreground = None;
                    self.foreground_query = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let now = std::time::Instant::now();
        if self.foreground_query.is_none() && now >= self.next_foreground {
            let guest = self.guest.clone();
            let ctx = ctx.clone();
            let (tx, rx) = mpsc::channel();
            self.foreground_query = Some(rx);
            self.next_foreground = now + std::time::Duration::from_secs(1);
            thread::spawn(move || {
                let package = crate::android::bounded_adb(Command::new(&guest.adb).args([
                    "-s",
                    &guest.serial,
                    "shell",
                    "dumpsys",
                    "activity",
                    "top-resumed",
                ]))
                .and_then(|s| {
                    s.lines().find_map(|line| {
                        line.trim()
                            .strip_prefix("packageName=")?
                            .split_whitespace()
                            .next()
                            .map(str::to_owned)
                    })
                });
                let _ = tx.send(package);
                ctx.request_repaint();
            });
        }
        self.foreground.as_deref()
    }

    pub fn send(&mut self, action: Action, ctx: &egui::Context) {
        self.rotated |= matches!(action, Action::Rotate);
        if self.busy() {
            self.queue.push_back(action);
            return;
        }
        self.message = match action {
            Action::Install(_) => Some(Ok(self
                .guest
                .locale
                .pick("Instalando APK…", "Installing APK…", "Instalando APK…")
                .into())),
            // A question asked in the background leaves the last message.
            Action::SyncLook { force: false } => self.message.take(),
            _ => None,
        };
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let guest = self.guest.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let _ = tx.send(guest.perform(action));
            ctx.request_repaint();
        });
    }

    pub fn poll(&mut self, ctx: &egui::Context) -> Option<Update> {
        if let Some(rx) = &self.pending {
            let result = match rx.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => return None,
                Err(mpsc::TryRecvError::Disconnected) => Err(self
                    .guest
                    .locale
                    .pick(
                        "O controle do Android foi interrompido.",
                        "Android controls were interrupted.",
                        "Se han interrumpido los controles de Android.",
                    )
                    .into()),
            };
            self.pending = None;
            if let Some(action) = self.queue.pop_front() {
                self.send(action, ctx);
            }
            match result {
                Ok(Update::Notice(text)) => self.message = Some(Ok(text)),
                Ok(Update::ThirtyTwoBit { apk, abis, reply }) => {
                    let message = thirty_two_bit_message(&abis, self.guest.locale);
                    self.message = Some(Err(format!("{message} ({reply})")));
                    return Some(Update::ThirtyTwoBit { apk, abis, reply });
                }
                Ok(Update::HomeReady) => {
                    // A look chosen in Home while the client was away wins.
                    self.home_prepared = true;
                    self.send(Action::SyncLook { force: false }, ctx);
                    return Some(Update::HomeReady);
                }
                Ok(update) => return Some(update),
                Err(error) => self.message = Some(Err(error)),
            }
        }
        None
    }
}

/// The native-code ABIs an APK carries (`lib/<abi>/` folders).
fn apk_abis(apk: &std::path::Path) -> Option<std::collections::BTreeSet<String>> {
    let archive = zip::ZipArchive::new(std::fs::File::open(apk).ok()?).ok()?;
    Some(
        archive
            .file_names()
            .filter_map(|name| {
                let name = name.ok()?;
                let rest = name.strip_prefix("lib/")?;
                let (abi, file) = rest.split_once('/')?;
                file.ends_with(".so").then(|| abi.to_owned())
            })
            .collect(),
    )
}

/// When Android refused an APK for its ABIs and the APK has 32-bit native
/// code only: those ABIs.
pub(crate) fn thirty_two_bit_abis(apk: &std::path::Path, reply: &str) -> Option<Vec<String>> {
    if !reply.contains("INSTALL_FAILED_NO_MATCHING_ABIS") {
        return None;
    }
    let abis = apk_abis(apk)?;
    const THIRTY_TWO_BIT: [&str; 4] = ["armeabi-v7a", "armeabi", "x86", "mips"];
    if abis.is_empty()
        || !abis
            .iter()
            .all(|abi| THIRTY_TWO_BIT.contains(&abi.as_str()))
    {
        return None;
    }
    Some(abis.into_iter().collect())
}

/// Whether Android runs 32-bit apps, from `ro.product.cpu.abilist32`.
pub(crate) fn runs_32_bit_apps(abilist32: &str) -> bool {
    abilist32.split(',').any(|abi| !abi.trim().is_empty())
}

/// What a refused 32-bit-only APK means, in the user's language.
pub(crate) fn thirty_two_bit_message(abis: &[String], locale: Locale) -> String {
    format!(
        "{} ({}). {}",
        locale.pick(
            "Este app só tem código de 32 bits",
            "This app only has 32-bit code",
            "Esta aplicación solo tiene código de 32 bits",
        ),
        abis.join(", "),
        locale.pick(
            "A imagem Android deste perfil roda apenas apps de 64 bits (x86_64 e arm64-v8a), por isso o Android recusou a instalação. A maioria dos jogos da loja já é de 64 bits; um perfil Android 11, opcional, roda apps de 32 bits.",
            "The Android image of this profile runs 64-bit apps only (x86_64 and arm64-v8a), so Android refused to install it. Most store games are 64-bit; an optional Android 11 profile runs 32-bit apps.",
            "La imagen Android de este perfil solo ejecuta aplicaciones de 64 bits (x86_64 y arm64-v8a), por eso Android ha rechazado la instalación. La mayoría de los juegos de la tienda ya son de 64 bits; un perfil Android 11, opcional, ejecuta aplicaciones de 32 bits.",
        )
    )
}

/// `[V] volume is 6 in range [0..15]` from `cmd media_session volume --get`.
fn parse_media_volume(reply: &str) -> Option<u32> {
    reply
        .lines()
        .find_map(|line| line.split_once("volume is ")?.1.split_whitespace().next())?
        .parse()
        .ok()
}

/// The volume key did not change the media volume: its press only opened
/// Android's volume bar, or the volume could not be read.
fn needs_step(before: Option<u32>, after: Option<u32>) -> bool {
    before.is_none() || after.is_none() || before == after
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_volume_is_read_from_androids_reply() {
        let reply = "[V] will control stream=3 (STREAM_MUSIC)\n[V] will get volume\n\
                     [V] Connecting to AudioService\n[V] volume is 6 in range [0..15]";
        assert_eq!(parse_media_volume(reply), Some(6));
        assert_eq!(parse_media_volume("[V] Connecting to AudioService"), None);
    }

    #[test]
    fn a_click_steps_the_volume_only_when_the_key_did_not() {
        // The bar was closed: the key only opened it.
        assert!(needs_step(Some(6), Some(6)));
        // The bar was open: the key already stepped the volume.
        assert!(!needs_step(Some(6), Some(7)));
        assert!(!needs_step(Some(6), Some(5)));
        // Android did not answer: step anyway, as before.
        assert!(needs_step(None, Some(6)));
        assert!(needs_step(Some(6), None));
    }

    fn apk(entries: &[&str]) -> tempfile::NamedTempFile {
        use std::io::Write;
        let file = tempfile::Builder::new().suffix(".apk").tempfile().unwrap();
        let mut zip = zip::ZipWriter::new(file.reopen().unwrap());
        for name in entries {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"x").unwrap();
        }
        zip.finish().unwrap();
        file
    }

    #[test]
    fn a_32_bit_only_apk_gets_a_clear_message_in_three_languages() {
        let refused = "Failure [INSTALL_FAILED_NO_MATCHING_ABIS: Failed to extract native libraries, res=-113]";
        let old = apk(&[
            "AndroidManifest.xml",
            "lib/armeabi-v7a/libgame.so",
            "lib/armeabi-v7a/libc++_shared.so",
        ]);
        let abis = thirty_two_bit_abis(old.path(), refused).unwrap();
        assert_eq!(abis, ["armeabi-v7a"]);
        let messages: Vec<String> = [Locale::PtBr, Locale::EnUs, Locale::EsEs]
            .into_iter()
            .map(|locale| thirty_two_bit_message(&abis, locale))
            .collect();
        assert!(messages[1].starts_with("This app only has 32-bit code (armeabi-v7a)."));
        assert!(messages[1].contains("64-bit apps only"));
        assert!(messages[1].contains("Android 11 profile runs 32-bit apps"));
        assert!(messages[0].contains("32 bits") && messages[0].contains("Android 11"));
        assert!(messages[2].contains("32 bits") && messages[2].contains("Android 11"));
        assert_ne!(messages[0], messages[2]);
        // Another failure, or an APK that has 64-bit code too: the plain error.
        assert_eq!(
            thirty_two_bit_abis(old.path(), "Failure [INSTALL_FAILED_INSUFFICIENT_STORAGE]"),
            None
        );
        let both = apk(&["lib/armeabi-v7a/libgame.so", "lib/arm64-v8a/libgame.so"]);
        assert_eq!(thirty_two_bit_abis(both.path(), refused), None);
        let none = apk(&["classes.dex"]);
        assert_eq!(thirty_two_bit_abis(none.path(), refused), None);
        let mixed32 = apk(&["lib/x86/liba.so", "lib/armeabi/liba.so"]);
        let mixed = thirty_two_bit_abis(mixed32.path(), refused).unwrap();
        assert!(thirty_two_bit_message(&mixed, Locale::EnUs).contains("(armeabi, x86)"));
    }

    #[test]
    fn only_an_image_without_32_bit_abis_gets_the_android_11_offer() {
        // Android 17 and the other 64-bit-only images report nothing.
        for empty in ["", "\n", " , "] {
            assert!(!runs_32_bit_apps(empty), "{empty:?}");
        }
        // Android 11 x86_64: the APK's ABIs are not the reason, so no offer.
        assert!(runs_32_bit_apps("x86,armeabi-v7a,armeabi\n"));
        assert!(runs_32_bit_apps("x86"));
    }
    use egui::{Event, Modifiers, PointerButton, RawInput, pos2, vec2};
    use std::time::{Duration, Instant};

    #[test]
    fn the_last_open_app_survives_a_failed_query_and_skips_home() {
        let folder = tempfile::tempdir().unwrap();
        let mut controls =
            Controls::new(folder.path().join("no-adb.exe"), 5556, folder.path().into());
        let ctx = egui::Context::default();
        let answer = |controls: &mut Controls, package: Option<&str>| {
            let (tx, rx) = mpsc::channel();
            tx.send(package.map(str::to_owned)).unwrap();
            controls.foreground_query = Some(rx);
            controls.foreground_package(&ctx);
        };
        assert_eq!(controls.last_app(), None);
        answer(&mut controls, Some("org.example.game"));
        assert_eq!(controls.last_app(), Some("org.example.game"));
        // The engine stopped: the query fails, the app that was open stays known.
        answer(&mut controls, None);
        assert_eq!(controls.foreground, None);
        assert_eq!(controls.last_app(), Some("org.example.game"));
        // Home came back last: nothing to name.
        answer(&mut controls, Some(HOME_PACKAGE));
        assert_eq!(controls.last_app(), None);
    }

    #[test]
    #[ignore = "requires the selected AVD to be showing an animated game SurfaceView"]
    fn live_android_surface_counter_tracks_the_selected_game() {
        let env = |key| std::env::var(key).unwrap();
        let package = env("RUSTEMUDROID_TEST_PACKAGE");
        let mut controls = Controls::new(
            env("RUSTEMUDROID_TEST_ADB").into(),
            env("RUSTEMUDROID_TEST_PORT").parse().unwrap(),
            env("RUSTEMUDROID_TEST_AVD").into(),
        );
        controls.guest.verify_session().unwrap();
        let ctx = egui::Context::default();
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut last = None;
        let mut readings = Vec::new();
        while Instant::now() < deadline && readings.len() < 5 {
            controls.update_surface_fps(true, &ctx);
            if let Some(fps) = controls.surface_fps.value()
                && controls.surface_fps.sample_time() != last
                && fps > 0.
            {
                assert_eq!(controls.foreground.as_deref(), Some(package.as_str()));
                assert!(fps.is_finite());
                last = controls.surface_fps.sample_time();
                readings.push(fps);
            }
            thread::sleep(Duration::from_millis(25));
        }
        assert_eq!(
            readings.len(),
            5,
            "Expected five distinct samples for {package}: {readings:?}"
        );
        controls.update_surface_fps(false, &ctx);
        assert_eq!(controls.surface_fps.value(), None);
        println!(
            "Android SurfaceView {package}: {readings:?} frames/s; counter disabled and cleared"
        );
    }

    // Click the actual egui widgets and independently read AudioService on a selected live AVD.
    #[test]
    #[ignore = "requires an explicitly selected test AVD with media volume between its limits"]
    fn audio_buttons_change_android_media_volume() {
        let env = |k| std::env::var(k).unwrap();
        let mut controls = Controls::new(
            env("RUSTEMUDROID_TEST_ADB").into(),
            env("RUSTEMUDROID_TEST_PORT").parse().unwrap(),
            env("RUSTEMUDROID_TEST_AVD").into(),
        );
        let guest = controls.guest.clone();
        let read = |cmd| {
            guest
                .command(["shell", "cmd", "audio", cmd, "3"])
                .unwrap()
                .split_whitespace()
                .last()
                .unwrap()
                .parse::<i32>()
                .unwrap()
        };
        let before = read("get-stream-volume");
        assert!(before > 0 && before < read("get-max-volume") && !guest.muted().unwrap());
        let ctx = egui::Context::default();
        let mut draw = |events| {
            let raw = RawInput {
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(100., 140.),
                )),
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.;
                        crate::toolbar::audio_buttons(ui, &mut controls, Locale::default());
                    });
            });
            let until = Instant::now() + Duration::from_secs(10);
            while controls.busy() && Instant::now() < until {
                controls.poll(&ctx);
                thread::sleep(Duration::from_millis(10));
            }
            assert!(!controls.busy());
            if let Some(Err(msg)) = &controls.message {
                panic!("{msg}");
            }
        };
        draw(vec![]);
        let mut click = |row: u8| {
            let pos = pos2(16., 16. + 32. * f32::from(row));
            let event = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            draw(vec![Event::PointerMoved(pos), event(true)]);
            draw(vec![event(false)]);
        };
        click(0);
        assert_eq!(read("get-stream-volume"), before + 1);
        click(1);
        assert_eq!(read("get-stream-volume"), before);
        click(2);
        assert!(guest.muted().unwrap());
        click(2);
        assert!(!guest.muted().unwrap());
        assert_eq!(read("get-stream-volume"), before);
    }
}
