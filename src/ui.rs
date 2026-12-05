mod apk_drop;
mod apk_install;
pub(crate) mod brand;
mod capture_panel;
mod chrome;
mod device_model;
mod game_profiles;
mod help;
pub(crate) mod i18n;
mod instance_options;
mod instance_window;
pub(crate) mod look;
pub(crate) mod manager;
mod mascot;
mod prefs_problem;
pub(crate) mod remote_app;
mod remote_connect;
mod remote_panel;
mod remote_play;
mod runtime_setup;
mod session_panel;
mod settings;
pub(crate) mod theme;
mod thirty_two_bit;
mod try_it;
mod updates;
pub(crate) use remote_panel::countdown as remote_countdown;
use settings::LaunchConfig;
pub(crate) use settings::RemoteConfig;
pub(crate) use settings::print_gpu_inventory;
pub(crate) use settings::write_json;
#[cfg(test)]
mod chrome_tests;
#[cfg(all(test, windows))]
mod live_window_test;
#[cfg(test)]
mod theme_tests;

use std::{
    collections::{BTreeSet, VecDeque},
    path::PathBuf,
    sync::mpsc::{self, Receiver},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use crate::toolbar::consume_player_shortcut;
use capture_panel::replay_popup_id;
use eframe::egui::{self, Color32};
use i18n::Locale;

use crate::{
    Engine, Gpu, Result,
    android::{self, BootEvent, BootOptions, Profile, Sdk, SystemImage},
    capture::{Capture, Event as CaptureEvent},
    controls::{Action, Controls, Update},
    display::Display,
    toolbar::Tool,
};

// The names the client's windows use, on the palette of `theme`.
const BACKGROUND: Color32 = theme::GRAPHITE;
const PANEL: Color32 = theme::SURFACE;
const BORDER: Color32 = theme::LINE_STRONG;
const INK: Color32 = theme::TEXT;
const MUTED: Color32 = theme::TEXT_MUTED;
const MINT: Color32 = theme::STATUS_OK;
const ERROR: Color32 = Color32::from_rgb(255, 157, 148);
const APP_TITLE: &str = concat!("RustEmuDroid v", env!("CARGO_PKG_VERSION"));
fn version_label(locale: Locale) -> String {
    format!(
        "{} {}",
        locale.pick("Versão", "Version", "Versión"),
        env!("CARGO_PKG_VERSION")
    )
}

/// A failure of the running VM, followed by the app Android last reported in
/// the foreground, which is usually the one that brought the engine down.
fn with_open_app(error: String, app: Option<&str>, locale: Locale) -> String {
    match app {
        Some(app) => format!(
            "{error}\n{} {app}",
            locale.pick(
                "App aberto quando aconteceu:",
                "App open when it happened:",
                "App abierta cuando ocurrió:",
            )
        ),
        None => error,
    }
}

#[cfg(test)]
#[test]
fn a_failure_names_the_app_that_was_open() {
    let error = "Engine exited (exit code: 0xc0000094): C:\\profile\\boot.log".to_string();
    assert_eq!(
        with_open_app(error.clone(), Some("org.example.game"), Locale::EnUs),
        format!("{error}\nApp open when it happened: org.example.game")
    );
    assert!(
        with_open_app(error.clone(), Some("a.b"), Locale::PtBr)
            .ends_with("\nApp aberto quando aconteceu: a.b")
    );
    assert!(
        with_open_app(error.clone(), Some("a.b"), Locale::EsEs)
            .ends_with("\nApp abierta cuando ocurrió: a.b")
    );
    assert_eq!(with_open_app(error.clone(), None, Locale::EnUs), error);
}

fn branded_window() -> Result<(eframe::NativeOptions, egui::ColorImage)> {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/rustemudroid.png"))?;
    let brand = egui::ColorImage::from_rgba_unmultiplied(
        [icon.width as usize, icon.height as usize],
        &icon.rgba,
    );
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_TITLE)
            .with_decorations(false)
            .with_icon(icon)
            .with_inner_size([1080.0, 680.0])
            .with_min_inner_size([610.0, 510.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    Ok((options, brand))
}

fn install_window(creation: &eframe::CreationContext<'_>, brand: egui::ColorImage) -> brand::Brand {
    #[cfg(windows)]
    let icon = window_icon::WindowIcon::new(creation);
    #[cfg(not(windows))]
    let icon = Some(brand::WindowIcon::new());
    theme::install(&creation.egui_ctx);
    let texture =
        creation
            .egui_ctx
            .load_texture("RustEmuDroid", brand.clone(), egui::TextureOptions::LINEAR);
    // Windows: the brand may be drawn over the engine's picture.
    #[cfg(windows)]
    crate::display::remember_texture(texture.id(), &brand);
    brand::Brand::with_icon(texture, icon)
}

#[cfg(windows)]
pub(crate) mod window_icon;

pub enum Startup {
    Android,
    /// One instance in a window of its own (`ui --instance`).
    Instance(String),
}

pub fn run(
    sdk: Option<PathBuf>,
    state: PathBuf,
    startup: Startup,
    gpu: Option<Gpu>,
    locale: Option<Locale>,
) -> Result<()> {
    #[cfg(windows)]
    android::recover_power_overlay();
    let (options, brand) = branded_window()?;
    eframe::run_native(
        "RustEmuDroid",
        options,
        Box::new(move |creation| {
            let texture = install_window(creation, brand);
            let prefs_file = state.join(crate::launcher_prefs::FILE);
            // Every window of this kind starts its Android.
            let play = true;
            let mut chosen = None;
            let launcher = match LaunchConfig::read(sdk.clone(), state.clone(), gpu, &prefs_file) {
                Ok(mut config) => {
                    if let Some(locale) = locale {
                        config.locale = locale;
                    }
                    let mut problem = None;
                    if let Startup::Instance(key) = &startup {
                        match instance_window::choose(&state, key, &mut config) {
                            Ok(found) => chosen = Some(found),
                            Err(error) => problem = Some(error.to_string()),
                        }
                    }
                    let mut launcher =
                        Launcher::new(texture, config, prefs_file, play && problem.is_none());
                    if let Some(problem) = problem {
                        launcher.status = problem;
                        launcher.failed = true;
                    }
                    launcher
                }
                // Nothing starts until the user decides about the file.
                Err(error) => {
                    let problem = prefs_problem::PrefsProblem::new(
                        error,
                        sdk,
                        state.clone(),
                        gpu,
                        locale,
                        play,
                    );
                    let mut launcher =
                        Launcher::new(texture, problem.placeholder(), prefs_file, false);
                    launcher.prefs_problem = Some(problem);
                    launcher
                }
            };
            let mut launcher = launcher;
            launcher.presence = instance_window::Presence::new(Some(state.clone()), chosen);
            launcher.updates = Some(updates::Updates::new(state.clone()));
            Ok(Box::new(launcher))
        }),
    )?;
    Ok(())
}

fn default_standalone_image(sdk: &Sdk) -> Option<PathBuf> {
    if sdk.is_portable() || !cfg!(windows) {
        return None;
    }
    android::standalone_install_root()
        .map(|path| path.join("system-img"))
        .filter(|path| path.join("system.img").is_file())
}

struct Launcher {
    brand: brand::Brand,
    config: LaunchConfig,
    prefs_file: PathBuf,
    /// `launcher.json` exists but cannot be read: shown until the user decides.
    prefs_problem: Option<prefs_problem::PrefsProblem>,
    settings: Option<LaunchConfig>,
    /// The page of Settings on screen.
    settings_page: settings::Category,
    /// What the idle screen shows about the selected profile, and for which
    /// profile and session state it was read.
    idle_facts: Option<((String, String, BootStage), session_panel::ProfileFacts)>,
    /// When the current session was started, and how long the last one of
    /// this run took until Android was ready.
    boot_started: Option<Instant>,
    last_boot: Option<Duration>,
    installer: Option<runtime_setup::Wizard>,
    adapters: settings::AdapterList,
    audio_outputs: settings::AudioOutputList,
    images: settings::ProfileImages,
    restart: bool,
    home_ready: bool,
    task: Option<Session>,
    closing: bool,
    stop: Arc<AtomicBool>,
    stop_after_tilt: Option<std::time::Instant>,
    display: Option<Display>,
    capture: Capture,
    pending_captures: Vec<Tool>,
    native_frame_wait: Option<std::time::Instant>,
    capture_notice: Option<(CaptureEvent, std::time::Instant)>,
    sound_notice: Option<SoundNotice>,
    controls: Option<Controls>,
    /// Game profiles: the table for the next session and for Settings.
    game_catalog: crate::game_profiles::Catalog,
    game_runtime: Option<game_profiles::GameRuntime>,
    game_offer: Option<game_profiles::Offer>,
    /// Games whose restart was offered in this run of the client.
    games_offered: BTreeSet<String>,
    /// The game and settings of the restart the user accepted.
    pending_game: Option<(String, crate::game_profiles::BootNeeds)>,
    game_open_after_boot: Option<String>,
    /// The Android 11 profile offered after Android refused a 32-bit app.
    thirty_two_bit: Option<thirty_two_bit::Offer>,
    /// An app to install once Android is on screen: the 32-bit app the user
    /// chose to install in the Android 11 profile.
    pending_apk: Option<PathBuf>,
    gpu_identity: Option<Arc<android::GpuIdentitySwitch>>,
    monitor_rate: Option<(Instant, Option<u16>)>,
    help_open: bool,
    help_tab: help::HelpTab,
    /// A section of the game page to scroll to once.
    help_jump: Option<help::GamesSection>,
    playing: bool,
    play: bool,
    stage: BootStage,
    checking_boot: bool,
    status: String,
    failed: bool,
    output: VecDeque<String>,
    remote: remote_play::RemoteUi,
    /// Several instances: what this window tells the manager.
    presence: instance_window::Presence,
    /// Settings: the options of the profile's instance, while it is open.
    instance_settings: Option<instance_options::InstanceSettings>,
    /// New versions of RustEmuDroid (not in windows made by tests).
    updates: Option<updates::Updates>,
    /// Try RustEmuDroid: free games installed with one click.
    try_it: try_it::TryIt,
    /// APK files dropped on the window, installed in its Android.
    apk_drop: apk_drop::ApkDrop,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum BootStage {
    #[default]
    Idle,
    Preparing,
    Starting,
    Booted,
    Verified,
    Stopped,
}

struct Session {
    events: Receiver<BootEvent>,
    worker: thread::JoinHandle<std::result::Result<(), String>>,
}

/// How long a sound notice stays once Android is on screen.
const SOUND_NOTICE_TIME: Duration = Duration::from_secs(20);

/// Where Android's sound went, shown in the notice pop-up of the session.
struct SoundNotice {
    text: String,
    details: Option<String>,
    /// The sound stopped or is not where the user chose.
    problem: bool,
    /// When Android was first on screen with this notice. Its time only runs
    /// from then, so a notice raised while Android starts is not missed.
    seen: Option<std::time::Instant>,
}

impl Launcher {
    fn new(
        brand: impl Into<brand::Brand>,
        config: LaunchConfig,
        prefs_file: PathBuf,
        play: bool,
    ) -> Self {
        Self {
            brand: brand.into(),
            config,
            prefs_file,
            prefs_problem: None,
            home_ready: false,
            settings: None,
            settings_page: Default::default(),
            idle_facts: None,
            boot_started: None,
            last_boot: None,
            installer: None,
            adapters: Default::default(),
            audio_outputs: Default::default(),
            images: Default::default(),
            restart: false,
            task: None,
            closing: false,
            stop: Arc::new(AtomicBool::new(false)),
            stop_after_tilt: None,
            display: None,
            capture: Capture::default(),
            pending_captures: Vec::new(),
            native_frame_wait: None,
            capture_notice: None,
            sound_notice: None,
            controls: None,
            game_catalog: Default::default(),
            game_runtime: None,
            game_offer: None,
            games_offered: BTreeSet::new(),
            pending_game: None,
            game_open_after_boot: None,
            thirty_two_bit: None,
            pending_apk: None,
            gpu_identity: None,
            monitor_rate: None,
            help_open: false,
            help_tab: help::HelpTab::Games,
            help_jump: None,
            playing: false,
            play,
            stage: BootStage::Idle,
            checking_boot: false,
            status: String::new(),
            failed: false,
            output: VecDeque::new(),
            remote: Default::default(),
            presence: Default::default(),
            instance_settings: None,
            updates: None,
            try_it: Default::default(),
            apk_drop: Default::default(),
        }
    }

    fn start(&mut self, check: bool) {
        if self.closing
            || self.task.is_some()
            || self.installer.is_some()
            || self.prefs_problem.is_some()
        {
            return;
        }
        let sdk = self.config.sdk.trim().to_owned();
        let state = PathBuf::from(self.config.state.trim());
        let base_state = self
            .prefs_file
            .parent()
            .and_then(|p| std::path::absolute(p).ok());
        let image = self.config.image.trim().to_owned();
        if let Ok(root) = std::path::absolute(&state) {
            self.presence.refresh(&root);
        }
        let mute = self.presence.mute();
        let gpu = self.config.gpu;
        let hardware = self.config.hardware.clone();
        let uma_vulkan = self.config.uma_vulkan();
        let guest_drivers = self.config.guest_drivers();
        let gles32 = self.config.gles32();
        let vulkan_cache_runtime = if cfg!(windows) {
            self.config.vulkan_cache_runtime().map(PathBuf::from)
        } else {
            None
        };
        let performance_engine = if cfg!(windows) {
            self.config.performance_engine().cloned()
        } else {
            None
        };
        let performance_power = cfg!(windows) && self.config.performance_power();
        let engine_panel = cfg!(windows) && self.config.panel == settings::PanelChoice::Automatic;
        let language = self.config.locale;
        // Read the user's device models again first: the chosen one may be
        // among them.
        self.game_catalog = self.load_game_catalog();
        let device_model = self.config.device_model().map(str::to_owned);
        let game_profiles = self.game_catalog.clone();
        let (game_open, game_boot) = match self.pending_game.take() {
            Some((package, boot)) if !check => (Some(package), boot),
            _ => (None, Default::default()),
        };
        self.game_open_after_boot = game_open;
        self.gpu_identity = (cfg!(windows) && !check)
            .then(android::GpuIdentitySwitch::create)
            .and_then(|created| created.ok())
            .map(Arc::new);
        let gpu_identity = self.gpu_identity.clone();
        let (events, receiver) = mpsc::channel();
        self.failed = false;
        self.home_ready = false;
        self.boot_started = Some(Instant::now());
        self.stage = BootStage::Preparing;
        self.checking_boot = check;
        self.status.clear();
        self.output.clear();
        self.sound_notice = None;

        self.stop = Arc::new(AtomicBool::new(false));
        self.stop_after_tilt = None;
        let stop = self.stop.clone();
        self.playing = !check;
        let worker = thread::spawn(move || {
            let result = (|| -> Result<()> {
                let sdk =
                    Sdk::find_localized((!sdk.is_empty()).then(|| PathBuf::from(sdk)), language)?;
                let state = std::path::absolute(state)?;
                let needs_init = !state.join("avd/RustEmuDroid.ini").is_file();
                let profile = Profile::localized(state, language);
                if !image.is_empty() {
                    let path = PathBuf::from(image);
                    sdk.require_matching_image(&path)?;
                    let matches = !needs_init
                        && profile
                            .system_dir(&sdk)
                            .ok()
                            .and_then(|current| current.canonicalize().ok())
                            .is_some_and(|current| {
                                path.canonicalize()
                                    .is_ok_and(|selected| selected == current)
                            });
                    if !matches {
                        profile.init(SystemImage::from_dir_localized(path, language)?)?
                    }
                } else if needs_init {
                    let image = runtime_setup::initial_image(
                        &sdk,
                        base_state.as_ref() == Some(&profile.root),
                        language,
                    )?;
                    profile.init(image)?
                }
                android::boot(
                    &sdk,
                    &profile,
                    BootOptions {
                        gpu,
                        hardware,
                        uma_vulkan,
                        guest_drivers,
                        vulkan_cache_runtime,
                        performance_engine,
                        performance_power,
                        engine: Engine::Auto,
                        headless: check,
                        check,
                        embedded: !check,
                        engine_panel,
                        timeout: Duration::from_secs(180),
                        game: game_boot,
                        game_profiles,
                        gpu_identity,
                        device: device_model,
                        gles32,
                        mute,
                    },
                    &stop,
                    |e| {
                        println!("{e}");
                        let _ = events.send(e);
                    },
                )
            })();
            result.map_err(|error| error.to_string())
        });
        self.task = Some(Session {
            events: receiver,
            worker,
        });
    }

    fn receive(&mut self, ctx: &egui::Context, gl: Option<&eframe::glow::Context>) {
        let Some(task) = &self.task else { return };
        let finished = task.worker.is_finished();
        for event in task.events.try_iter() {
            self.presence.observe(&event);
            match event {
                BootEvent::Display {
                    console,
                    rpc,
                    avd,
                    adb,
                    engine_window,
                    audio_output,
                } => {
                    if self.stop.load(Ordering::Acquire) {
                        continue;
                    }
                    self.game_runtime = Some(game_profiles::GameRuntime::new(
                        adb.clone(),
                        console,
                        avd.clone(),
                        self.game_catalog.clone(),
                        self.gpu_identity.clone(),
                        self.game_open_after_boot.take(),
                        self.config.locale,
                    ));
                    self.remote.engine = Some(crate::remote::EngineLink::Avd {
                        console,
                        rpc,
                        avd: avd.clone(),
                    });
                    let mut controls = Controls::new(adb, console, avd.clone());
                    controls.set_locale(self.config.locale);
                    controls.set_look(self.config.look);
                    self.controls = Some(controls);
                    let mut display = Display::open(console, rpc, avd.clone(), ctx);
                    display.enable_native_texture(gl);
                    #[cfg(windows)]
                    if let Some(launcher) = engine_window {
                        display.watch_engine_window(launcher);
                    }
                    #[cfg(not(windows))]
                    let _ = engine_window;
                    display.play_audio(console, rpc, avd, audio_output);
                    self.display = Some(display);
                }
                BootEvent::Session(facts) => {
                    let locale = self.config.locale;
                    let line = format!(
                        "{}: {} ({})",
                        locale.pick(
                            "Placa de vídeo do Android",
                            "Android's graphics card",
                            "Tarjeta gráfica de Android",
                        ),
                        facts.card_name.as_deref().unwrap_or("?"),
                        facts.card.label(locale)
                    );
                    println!("{line}");
                    self.output.push_back(line);
                    if self.output.len() > 30 {
                        self.output.pop_front();
                    }
                    if let Some(runtime) = &mut self.game_runtime {
                        runtime.started(facts);
                    }
                }
                event => {
                    let line = event.to_string();
                    if matches!(event, BootEvent::Starting(_)) {
                        self.stage = BootStage::Starting;
                    } else if matches!(event, BootEvent::SoundNotice(_)) {
                        self.sound_notice = Some(SoundNotice {
                            text: line.clone(),
                            details: None,
                            problem: true,
                            seen: None,
                        });
                    } else if matches!(event, BootEvent::Ready(_)) {
                        self.stage = BootStage::Booted;
                        self.last_boot = self.boot_started.take().map(|start| start.elapsed());
                        self.status = line.clone();
                        self.remote.share_when_ready = self.config.remote.share_on_start;
                        if !self.stop.load(Ordering::Acquire)
                            && let Some(controls) = &mut self.controls
                        {
                            controls.send(Action::PrepareHome(self.config.locale), ctx);
                        }
                    }
                    self.output.push_back(line);
                    if self.output.len() > 30 {
                        self.output.pop_front();
                    }
                }
            }
        }
        // The panel's video transport goes to the boot details, once per change.
        if let Some(transport) = self
            .display
            .as_mut()
            .and_then(Display::take_video_transport_change)
        {
            self.output
                .push_back(transport.describe(self.config.locale));
            if self.output.len() > 30 {
                self.output.pop_front();
            }
        }
        // So does what the panel shows: the engine's own window or copied frames.
        if let Some(path) = self
            .display
            .as_mut()
            .and_then(Display::take_panel_path_change)
        {
            let line = path.describe(self.config.locale);
            println!("{line}");
            self.output.push_back(line);
            if self.output.len() > 30 {
                self.output.pop_front();
            }
        }
        let locale = self.config.locale;
        let notices = self
            .display
            .as_mut()
            .map(|display| display.take_audio_notices(locale))
            .unwrap_or_default();
        // While Android shuts down, the engine's stream ends by design.
        if !self.stopping() {
            for notice in notices {
                let line = match &notice.details {
                    Some(details) => format!("{} {details}", notice.text),
                    None => notice.text.clone(),
                };
                // On the console too, as the panel's path is: a session's log shows it.
                println!("{line}");
                self.output.push_back(line);
                if self.output.len() > 30 {
                    self.output.pop_front();
                }
                self.sound_notice = Some(SoundNotice {
                    text: notice.text,
                    details: notice.details,
                    problem: notice.problem,
                    seen: None,
                });
            }
        }
        if !finished {
            return;
        }
        // The VM worker owns the child and its cleanup. Join only once it has exited.
        let result =
            self.task.take().unwrap().worker.join().unwrap_or_else(|_| {
                Err("O processo de controle do emulador foi interrompido.".into())
            });
        self.stop_after_tilt = None;
        self.presence.session_ended();
        self.display = None;
        self.game_runtime = None;
        self.game_offer = None;
        self.thirty_two_bit = None;
        self.sound_notice = None;
        self.pending_captures.clear();
        self.native_frame_wait = None;
        self.set_replay_armed(false);
        self.capture.stop();
        let open_app = self
            .controls
            .take()
            .and_then(|controls| controls.last_app().map(str::to_owned));
        self.home_ready = false;
        self.playing = false;
        self.play = std::mem::take(&mut self.restart) && !self.closing && result.is_ok();
        // A 32-bit app waits for the Android 11 profile only while it is on its way.
        if !self.play && self.installer.is_none() {
            self.pending_apk = None;
        }
        if self.play {
            ctx.request_repaint();
        }
        if !self.closing && ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        }
        // For the window's output (an instance's client.log): how it ended.
        match &result {
            Ok(()) => println!(
                "{}",
                self.config.locale.pick(
                    "Sessão do Android encerrada.",
                    "Android session ended.",
                    "Sesión de Android terminada.",
                )
            ),
            Err(error) => eprintln!("RustEmuDroid: {error}"),
        }
        match result {
            Ok(()) => {
                self.stage = if self.checking_boot && self.stage == BootStage::Booted {
                    BootStage::Verified
                } else {
                    BootStage::Stopped
                };
            }
            Err(error) => {
                self.status = with_open_app(error, open_app.as_deref(), self.config.locale);
                self.failed = true;
            }
        }
    }

    /// Runs the time of the sound notice while Android is on screen and
    /// removes the notice when that time is over.
    fn poll_sound_notice(&mut self, ctx: &egui::Context) {
        let on_screen = self.playing && self.home_ready;
        let Some(notice) = &mut self.sound_notice else {
            return;
        };
        if on_screen && notice.seen.is_none() {
            notice.seen = Some(std::time::Instant::now());
        }
        let Some(seen) = notice.seen else {
            return;
        };
        let left = SOUND_NOTICE_TIME.saturating_sub(seen.elapsed());
        if left.is_zero() {
            self.sound_notice = None;
        } else {
            ctx.request_repaint_after(left);
        }
    }

    fn stopping(&self) -> bool {
        self.stop_after_tilt.is_some() || self.stop.load(Ordering::Acquire)
    }

    fn request_stop(&mut self) {
        self.pending_captures.clear();
        self.native_frame_wait = None;
        if self.stopping() {
            return;
        }
        self.set_replay_armed(false);
        if let Some(runtime) = &mut self.game_runtime {
            runtime.stop();
        }
        if let Some(display) = &mut self.display {
            display.release();
            if !display.tilt_restored() {
                self.stop_after_tilt =
                    Some(std::time::Instant::now() + crate::display::TILT_RESTORE_TIMEOUT);
                return;
            }
        }
        self.stop.store(true, Ordering::Release);
    }

    fn poll_stop(&mut self, ctx: &egui::Context) {
        if let Some(deadline) = self.stop_after_tilt {
            if self.display.as_ref().is_none_or(Display::tilt_restored)
                || std::time::Instant::now() >= deadline
            {
                self.stop_after_tilt = None;
                self.stop.store(true, Ordering::Release);
            } else {
                ctx.request_repaint_after(Duration::from_millis(16));
            }
        }
    }
}

/// `RUSTEMUDROID_FRAME_STATS`: how many input events (and pointer button
/// events among them) reached the client, at most four lines a second, for
/// tests of its responsiveness.
fn trace_input(ctx: &egui::Context) {
    use std::cell::Cell;
    thread_local! {
        static SINCE: Cell<(Option<Instant>, usize, usize, usize)> = const { Cell::new((None, 0, 0, 0)) };
        static FRAMES: Cell<(Option<Instant>, u32)> = const { Cell::new((None, 0)) };
    }
    if std::env::var_os("RUSTEMUDROID_FRAME_STATS").is_none() {
        return;
    }
    // How often the client repaints, and what asked for the last repaint.
    FRAMES.with(|frames| {
        let (since, count) = frames.get();
        let now = Instant::now();
        match since {
            Some(since) if now.duration_since(since) >= Duration::from_secs(2) => {
                let causes: Vec<String> = ctx
                    .repaint_causes()
                    .iter()
                    .map(|cause| format!("{}:{}", cause.file, cause.line))
                    .collect();
                println!(
                    "client_frames at_ms={} per_s={:.1} last_causes={causes:?}",
                    crate::display::trace_clock_ms(),
                    f64::from(count + 1) / now.duration_since(since).as_secs_f64()
                );
                frames.set((Some(now), 0));
            }
            Some(since) => frames.set((Some(since), count + 1)),
            None => frames.set((Some(now), 0)),
        }
    });
    let (events, buttons, keys) = ctx.input(|input| {
        let count =
            |wanted: fn(&egui::Event) -> bool| input.events.iter().filter(|e| wanted(e)).count();
        (
            input.events.len(),
            count(|event| matches!(event, egui::Event::PointerButton { .. })),
            count(|event| matches!(event, egui::Event::Key { .. })),
        )
    });
    SINCE.with(|since| {
        let (last, count, pressed, typed) = since.get();
        let (count, pressed, typed) = (count + events, pressed + buttons, typed + keys);
        let now = Instant::now();
        if count > 0
            && last.is_none_or(|last| now.duration_since(last) >= Duration::from_millis(250))
        {
            println!(
                "client_input at_ms={} events={count} buttons={pressed} keys={typed}",
                crate::display::trace_clock_ms()
            );
            since.set((Some(now), 0, 0, 0));
        } else {
            since.set((last, count, pressed, typed));
        }
    });
}

impl eframe::App for Launcher {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        trace_input(ctx);
        // An open Settings dialog shows the look it would save.
        let look = self.shown_look();
        theme::set_look(ctx, look);
        self.brand.follow(ctx, look.accent);
        let close_requested = ctx.input(|input| input.viewport().close_requested());
        if close_requested && !self.closing {
            self.closing = true;
            self.play = false;
            self.restart = false;
            self.request_stop();
            self.capture.stop();
            self.controls = None;
            self.remote.engine_gone();
            if let Some(wizard) = &self.installer {
                wizard.cancel();
            }
        }
        if let Some(wizard) = &mut self.installer {
            wizard.poll();
        }
        self.instance_frame(ctx);
        self.poll_stop(ctx);
        self.receive(ctx, frame.gl().map(|gl| gl.as_ref()));
        self.poll_sound_notice(ctx);
        if self.stop.load(Ordering::Acquire) {
            self.capture.stop();
            if self.closing {
                self.display = None;
            }
        }
        while let Some(event) = self.capture.poll() {
            self.capture_notice = Some((event, std::time::Instant::now()));
        }
        if self.capture.busy() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        if self.closing {
            if self.task.is_some()
                || self.capture.busy()
                || self.installer.as_ref().is_some_and(|w| w.installing())
            {
                if close_requested {
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                }
                self.show_shutdown(ctx);
            } else if !close_requested {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            return;
        }
        if self
            .monitor_rate
            .is_none_or(|(when, _)| when.elapsed() >= Duration::from_secs(2))
        {
            self.monitor_rate = Some((Instant::now(), settings::current_monitor_rate(Some(frame))));
        }
        if self.display.is_none() && self.remote.engine.is_some() {
            self.remote.engine_gone();
        }
        self.show_main(ctx, frame);
        if !self.external_dialog_open() {
            self.remote_frame(ctx);
        }
        self.show_capture_notice(ctx);
        self.show_game_offer(ctx);
        self.show_thirty_two_bit_offer(ctx);
        self.adapters.poll(ctx);
        self.audio_outputs.poll(ctx);
        if !self.external_dialog_open() {
            self.show_settings(ctx, Some(frame));
        }
        if self.help_open {
            self.show_help(ctx);
        }
        self.poll_try_it(ctx);
        if self.try_it.open {
            self.show_try_it(ctx);
        }
        self.apk_drop_frame(ctx);
        self.show_runtime_setup(ctx);
        self.show_prefs_problem(ctx);
        self.update_frame(ctx);
        // Once everything over the panel is drawn, before it shows: remote
        // play never sends a picture with the client's own windows on it.
        self.publish_panel_view(ctx, frame);
        // Last: whatever this frame drew over the panel stays visible over
        // an engine surface held by the client's window.
        if let Some(display) = &mut self.display {
            display.end_frame(ctx);
        }
    }
}

impl Launcher {
    fn has_player_view(&self) -> bool {
        self.playing
    }

    fn show_main(&mut self, ctx: &egui::Context, _frame: &eframe::Frame) {
        let locale = self.config.locale;
        if std::mem::take(&mut self.play) {
            self.start(false)
        }
        if self.task.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }

        match self
            .controls
            .as_mut()
            .and_then(|controls| controls.poll(ctx))
        {
            Some(Update::HomeReady) => {
                self.home_ready = true;
                if let Some(runtime) = &mut self.game_runtime {
                    runtime.home_ready();
                }
                // The 32-bit app, now in the Android 11 profile the user chose.
                if let Some(apk) = self.pending_apk.take()
                    && let Some(controls) = &mut self.controls
                {
                    controls.send(Action::Install(apk), ctx);
                }
            }
            Some(Update::ThirtyTwoBit { apk, abis, .. }) => self.offer_thirty_two_bit(apk, abis),
            Some(Update::HomeLook { sent, home }) => self.adopt_home_look(sent, home),
            _ => {}
        }
        self.watch_game_profiles(ctx);
        let fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        if self.home_ready
            && let Some(controls) = &mut self.controls
        {
            // Lets a failure name the app that was open.
            controls.watch_open_app(ctx);
        }
        if self.home_ready
            && let (Some(controls), Some(display)) = (&mut self.controls, &mut self.display)
            && display.mapping.wants_package()
        {
            display.set_package(controls.foreground_package(ctx));
        }
        // A panel that shows the engine's own picture processes no frames to count.
        let through = self.display.as_ref().is_some_and(Display::frames_bypassed);
        let android_fps = self.config.show_fps && (self.config.android_fps || through);
        let native_fps = android_fps && self.playing && self.home_ready && !self.stopping();
        if let Some(controls) = &mut self.controls {
            controls.update_surface_fps(native_fps, ctx);
        }
        let toggling_fullscreen = (self.has_player_view() || fullscreen)
            && ctx.input(|i| {
                i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Key {
                            key: crate::toolbar::FULLSCREEN_KEY,
                            pressed: true,
                            repeat: false,
                            ..
                        }
                    )
                })
            });
        if toggling_fullscreen {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!fullscreen));
        }
        let reveal = ctx.input(|i| {
            i.pointer
                .hover_pos()
                .is_some_and(|p| p.y < 42. || p.x >= i.content_rect().right() - 48.)
        });
        let replay_menu_was_open = egui::Popup::is_id_open(ctx, replay_popup_id());
        let show_chrome = !fullscreen
            || !self.has_player_view()
            || reveal
            || self.settings.is_some()
            || self.help_open
            || self.try_it.open
            || self.external_dialog_open()
            || replay_menu_was_open
            || self.display.as_ref().is_some_and(|d| d.controls_open());
        let resizing = chrome::handle_resize(ctx);
        // The lit page, under the title bar too, only where no Android
        // picture shows.
        if !self.playing {
            theme::backdrop(
                &ctx.layer_painter(egui::LayerId::background()),
                ctx.content_rect(),
            );
        }
        if show_chrome {
            self.title_bar(ctx, fullscreen, resizing);
        }
        if self.playing {
            let stopping = self.stopping();
            let tools_interactive = self.home_ready
                && !stopping
                && self.settings.is_none()
                && !self.help_open
                && !self.try_it.open
                && !self.external_dialog_open();
            let capture_interactive = tools_interactive
                && self
                    .display
                    .as_ref()
                    .is_some_and(|display| !display.controls_open());
            if tools_interactive
                && consume_player_shortcut(ctx, egui::Key::A, true)
                && let Some(display) = &mut self.display
                && !display.mapping.editing
            {
                display.toggle_mapping();
            }
            let mut save_replay = false;
            if capture_interactive {
                for (key, tool) in crate::toolbar::PLAYER_SHORTCUTS {
                    if tool == Tool::Keymap || !consume_player_shortcut(ctx, key, true) {
                        continue;
                    }
                    match tool {
                        Tool::RecordVideo => self.capture_action(self.record_tool()),
                        Tool::SaveReplay => save_replay = true,
                        other => self.capture_action(other),
                    }
                }
            }
            if show_chrome {
                egui::SidePanel::right("android-tools")
                    .resizable(false)
                    .exact_width(46.)
                    .frame(
                        egui::Frame::new()
                            .fill(theme::RAIL)
                            .stroke(egui::Stroke::new(1_f32, theme::LINE))
                            .inner_margin(5),
                    )
                    .show(ctx, |ui| {
                        ui.vertical_centered(|ui| {
                            if let Some(controls) = &mut self.controls {
                                crate::toolbar::session_tools(
                                    ui,
                                    controls,
                                    self.stage == BootStage::Booted && !stopping,
                                    locale,
                                );
                            }
                            // Under the APK button: games to install without an APK.
                            if crate::toolbar::Tool::TryIt.button(ui, locale) {
                                self.open_try_it();
                            }
                            if self.home_ready
                                && let Some(display) = &mut self.display
                            {
                                let anchor = ui.next_widget_position().y;
                                if crate::toolbar::Tool::Keymap.button(ui, locale) {
                                    display.toggle_controls_menu(anchor);
                                }
                            }
                            if self.home_ready {
                                save_replay |= self.show_capture_tools(ui, capture_interactive);
                                if crate::toolbar::Tool::Remote.button(ui, locale) {
                                    self.remote.panel_open = !self.remote.panel_open;
                                }
                            }
                        });
                    });
            }
            let interactive = self.settings.is_none()
                && !self.help_open
                && !self.try_it.open
                && !self.external_dialog_open()
                && !replay_menu_was_open
                && !egui::Popup::is_id_open(ctx, replay_popup_id())
                && !self.stopping()
                && !resizing;
            let capturing = !self.pending_captures.is_empty()
                || self.capture.mode().is_some()
                || self.capture.replay_armed();
            let adapt_video = self.config.adaptive_video && !capturing;
            let turned = self.controls.as_mut().is_some_and(Controls::take_rotation);
            #[cfg(windows)]
            if let Some(display) = &mut self.display {
                use raw_window_handle::{HasWindowHandle, RawWindowHandle};
                if let Ok(handle) = _frame.window_handle()
                    && let RawWindowHandle::Win32(handle) = handle.as_raw()
                {
                    display.set_host_window(handle.hwnd.get());
                }
            }
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(egui::Color32::BLACK))
                .show(ctx, |ui| {
                    if self.home_ready
                        && let Some(display) = &mut self.display
                    {
                        let rotation = display.rotation();
                        display.set_adaptive_video(adapt_video);
                        display.set_frames_wanted(capturing);
                        if turned {
                            display.refresh_geometry();
                        }
                        display.show(ui, interactive, locale);
                        if let Some(controls) = &mut self.controls {
                            controls.library_wheel(
                                display.take_library_wheel(),
                                interactive && !display.controls_open() && ctx.input(|i| i.focused),
                                ctx,
                            );
                        }
                        if rotation != display.rotation() {
                            self.capture.reset_replay();
                        }
                        if self.capture.mode().is_some()
                            && let Some(shot) = display.take_new_native_shot()
                        {
                            self.capture.update(shot);
                        }
                    } else {
                        self.show_boot(ui, ctx);
                    }
                });
            self.poll_native_captures(ctx);
            self.sample_replay(ctx);
            if save_replay {
                self.capture_action(Tool::SaveReplay);
            }
            return;
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| self.show_idle(ui));
    }

    fn external_dialog_open(&self) -> bool {
        self.installer.is_some()
    }

    /// New versions: the question asked once, What's new, the update's
    /// dialog, and what the update asks of the window.
    fn update_frame(&mut self, ctx: &egui::Context) {
        let free = self.settings.is_none()
            && !self.help_open
            && !self.external_dialog_open()
            && self.prefs_problem.is_none()
            && self.game_offer.is_none()
            && self.thirty_two_bit.is_none();
        let own = std::path::absolute(self.config.state.trim()).ok();
        // Starting or running Android: nothing opens over it by itself.
        let quiet = self.play || self.playing || self.task.is_some();
        let Some(updates) = &mut self.updates else {
            return;
        };
        updates.own = own;
        updates.quiet = quiet;
        updates.dialogs(ctx, self.config.locale, free);
        for event in updates.poll(ctx) {
            match event {
                updates::Event::StopOwnAndroid => {
                    self.play = false;
                    self.restart = false;
                    self.request_stop();
                }
                updates::Event::Restart(program) => {
                    crate::update::restart_on_exit(program);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }

    fn push_output(&mut self, line: String) {
        self.output.push_back(line);
        if self.output.len() > 30 {
            self.output.pop_front();
        }
    }

    /// The table of game profiles as saved: the built-in one, the user's file
    /// next to `launcher.json` and the games switched off in Settings. The
    /// user's device models next to it are read again first, since profiles
    /// may name them.
    fn load_game_catalog(&self) -> crate::game_profiles::Catalog {
        let base = self
            .prefs_file
            .parent()
            .and_then(|dir| std::path::absolute(dir).ok());
        if let Some(base) = &base {
            crate::game_profiles::devices::load_user(base, self.config.locale);
        }
        crate::game_profiles::Catalog::load(
            base.as_deref(),
            self.config.game_profiles_off.iter().cloned(),
            self.config.locale,
        )
    }

    /// Game profiles for the app in front, and the restart they may offer.
    fn watch_game_profiles(&mut self, ctx: &egui::Context) {
        if !self.home_ready || self.stopping() {
            return;
        }
        let (Some(runtime), Some(controls)) = (&mut self.game_runtime, &mut self.controls) else {
            return;
        };
        // While a game with a profile is in front, its leaving is seen sooner.
        if runtime.front().is_some() {
            controls.foreground_package(ctx);
        }
        let monitor = self.monitor_rate.and_then(|(_, rate)| rate);
        let offer = runtime.observe(controls.last_foreground(), monitor, &mut self.games_offered);
        let lines = runtime.take_lines();
        for line in lines {
            println!("{line}");
            self.push_output(line);
        }
        if let Some(offer) = offer {
            let automatic = crate::game_profiles::accepts_offers(
                std::env::var(crate::game_profiles::SWITCH_VARIABLE)
                    .ok()
                    .as_deref(),
            );
            if automatic {
                self.accept_game_offer(offer);
            } else {
                self.game_offer = Some(offer);
            }
        }
    }

    fn accept_game_offer(&mut self, offer: game_profiles::Offer) {
        let line = format!(
            "{}: {} ({})",
            self.config.locale.pick(
                "Reiniciando o Android com as configurações do jogo",
                "Restarting Android with the game's settings",
                "Reiniciando Android con los ajustes del juego",
            ),
            offer.package,
            offer.boot.describe(self.config.locale).join("; ")
        );
        println!("{line}");
        self.push_output(line);
        self.pending_game = Some((offer.package, offer.boot));
        self.restart = true;
        self.request_stop();
    }

    /// Asks once whether Android restarts with a game's engine settings.
    fn show_game_offer(&mut self, ctx: &egui::Context) {
        let Some(offer) = self.game_offer.clone() else {
            return;
        };
        let locale = self.config.locale;
        let mut accept = false;
        let mut close = false;
        let modal = egui::Modal::new("game-profile-offer".into())
            .frame(theme::dialog_frame(20))
            .show(ctx, |ui| {
            theme::dialog_light(ui, 18.);
            ui.set_max_width(460.);
            theme::form(ui);
            ui.heading(locale.pick(
                "Perfil de jogo",
                "Game profile",
                "Perfil de juego",
            ));
            ui.label(egui::RichText::new(&offer.package).monospace());
            ui.add_space(6.);
            ui.label(locale.pick(
                "Este jogo funciona melhor com configurações que só valem quando o Android inicia:",
                "This game runs better with settings that only apply when Android starts:",
                "Este juego funciona mejor con ajustes que solo se aplican al iniciar Android:",
            ));
            for line in offer.missing.describe(locale) {
                ui.label(format!("• {line}"));
            }
            ui.add_space(6.);
            ui.label(
                egui::RichText::new(locale.pick(
                    "O jogo abre de novo depois do reinício. As configurações valem até o Android ser reiniciado normalmente. Este aviso não aparece de novo enquanto o emulador estiver aberto.",
                    "The game opens again after the restart. The settings last until Android is restarted normally. This question is not asked again while the emulator is open.",
                    "El juego se abre de nuevo tras el reinicio. Los ajustes duran hasta que Android se reinicie normalmente. Esta pregunta no vuelve a aparecer mientras el emulador esté abierto.",
                ))
                .color(MUTED),
            );
            ui.add_space(10.);
            ui.horizontal(|ui| {
                accept = theme::primary(
                    ui,
                    true,
                    locale.pick(
                        "Reiniciar o Android com as configurações do jogo",
                        "Restart Android with the game's settings",
                        "Reiniciar Android con los ajustes del juego",
                    ),
                )
                .clicked();
                close = ui
                    .add(theme::button(locale.pick("Agora não", "Not now", "Ahora no")))
                    .clicked();
            });
        });
        if accept {
            self.game_offer = None;
            self.accept_game_offer(offer);
        } else if close || modal.should_close() {
            self.game_offer = None;
        }
    }
}

fn path_input(ui: &mut egui::Ui, label: &str, value: &mut String) {
    let label = theme::label(ui, label);
    ui.add_sized(
        [ui.available_width(), 34.0],
        egui::TextEdit::singleline(value)
            .margin(egui::Margin::symmetric(10, 7))
            .font(egui::TextStyle::Monospace),
    )
    .labelled_by(label.id);
    ui.add_space(9.0);
}

fn gpu_label(gpu: Gpu, locale: Locale) -> &'static str {
    match gpu {
        Gpu::Auto => locale.pick("Automática", "Automatic", "Automática"),
        Gpu::Host => locale.pick("GPU do computador", "Host GPU", "GPU del equipo"),
        Gpu::Software => "Software",
        Gpu::SwiftShader => "SwiftShader",
    }
}

impl Drop for Launcher {
    fn drop(&mut self) {
        self.request_stop();
        while let Some(deadline) = self.stop_after_tilt {
            if self.display.as_ref().is_none_or(Display::tilt_restored)
                || std::time::Instant::now() >= deadline
            {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        self.stop.store(true, Ordering::Release);
        self.display.take();
        if let Some(session) = self.task.take() {
            let _ = session.worker.join();
        }
    }
}
