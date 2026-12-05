//! Opt-in Windows integration test. Select an idle AVD explicitly.
use super::*;
use eframe::App;
use std::{cell::Cell, io::Write, path::Path, rc::Rc, time::Instant};
use winit::platform::windows::EventLoopBuilderExtWindows;

#[path = "adaptive_video_test.rs"]
mod adaptive_video_test;
#[path = "mapping_preview_test.rs"]
mod mapping_preview_test;
#[path = "rolling_replay_test.rs"]
mod rolling_replay_test;

#[test]
#[ignore = "creates a native Windows window and checks the caption and taskbar HICONs"]
fn native_window_uses_the_embedded_brand() {
    struct CloseOnPaint;
    impl App for CloseOnPaint {
        fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
    let (mut options, brand) = branded_window().unwrap();
    options.event_loop_builder = Some(Box::new(|builder| {
        builder.with_any_thread(true);
    }));
    eframe::run_native(
        "RustEmuDroid",
        options,
        Box::new(move |cc| {
            let _texture = install_window(cc, brand);
            assert!(window_icon::matches_brand(cc));
            Ok(Box::new(CloseOnPaint))
        }),
    )
    .unwrap();
}

pub(super) struct WindowTest {
    app: Launcher,
    output: Option<PathBuf>,
    step: usize,
    pending: bool,
    next: Instant,
    deadline: Instant,
    closing_frames: usize,
    game: Option<String>,
    demo: usize,
    finished: Rc<Cell<bool>>,
}

#[test]
#[ignore = "renders the localized help topics and Settings dialog without starting Android"]
fn capture_localized_session_dialogs() {
    struct Dialogs {
        app: Launcher,
        dir: PathBuf,
        language: usize,
        pending: bool,
        next: Instant,
        settings_frames: usize,
    }
    impl App for Dialogs {
        fn raw_input_hook(&mut self, _: &egui::Context, raw: &mut egui::RawInput) {
            // Settings opens at Display: scrolled once past Resolution and
            // Refresh rate, so FPS counter to Color and corners show.
            if self.app.settings.is_some() && !self.pending {
                self.settings_frames += 1;
                if self.settings_frames == 6 {
                    raw.events
                        .push(egui::Event::PointerMoved(egui::pos2(420., 420.)));
                    raw.events.push(egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0., -55.),
                        modifiers: Default::default(),
                    });
                }
            } else {
                self.settings_frames = 0;
            }
            for event in &raw.events {
                if let egui::Event::Screenshot { image, .. } = event {
                    let dir = self.dir.join(self.app.config.locale.tag());
                    std::fs::create_dir_all(&dir).unwrap();
                    if self.app.settings.is_some() {
                        WindowTest::save(&dir, "settings", image);
                        self.app.settings = None;
                        self.advance_locale();
                    } else if self.app.help_tab == help::HelpTab::Games {
                        WindowTest::save(&dir, "help", image);
                        self.app.help_tab = help::HelpTab::About;
                    } else if self.app.help_tab == help::HelpTab::About {
                        WindowTest::save(&dir, "about", image);
                        self.app.help_tab = help::HelpTab::Shortcuts;
                    } else {
                        WindowTest::save(&dir, "shortcuts", image);
                        self.app.help_open = false;
                        self.app.open_settings();
                    }
                    self.pending = false;
                    self.next = Instant::now() + Duration::from_millis(850);
                }
            }
        }
        fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
            if self.language == Locale::ALL.len() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            self.app.update(ctx, frame);
            assert!(self.app.task.is_none());
            if !self.pending && Instant::now() >= self.next {
                self.pending = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            }
            ctx.request_repaint_after(Duration::from_millis(30));
        }
    }
    impl Dialogs {
        fn advance_locale(&mut self) {
            self.language += 1;
            if let Some(locale) = Locale::ALL.get(self.language) {
                self.app.config.locale = *locale;
                self.app.open_help(help::HelpTab::Games);
            }
        }
    }
    let state = PathBuf::from(
        std::env::var_os("RUSTEMUDROID_TEST_STATE").expect("select a launcher profile"),
    );
    let dir = PathBuf::from(
        std::env::var_os("RUSTEMUDROID_TEST_CAPTURES").expect("choose a capture directory"),
    );
    let prefs = state.join("launcher.json");
    let mut config = LaunchConfig::load(None, state, None, &prefs);
    config.locale = Locale::ALL[0];
    let (mut options, brand) = branded_window().unwrap();
    options.event_loop_builder = Some(Box::new(|builder| {
        builder.with_any_thread(true);
    }));
    eframe::run_native(
        "RustEmuDroid",
        options,
        Box::new(move |cc| {
            let mut app = Launcher::new(install_window(cc, brand), config, prefs, false);
            app.open_help(help::HelpTab::Games);
            Ok(Box::new(Dialogs {
                app,
                dir,
                language: 0,
                pending: false,
                next: Instant::now() + Duration::from_millis(850),
                settings_frames: 0,
            }))
        }),
    )
    .unwrap();
}

#[test]
#[ignore = "captures Help at Remote play in all three languages without starting Android"]
fn capture_localized_remote_help() {
    struct Shots {
        app: Launcher,
        dir: PathBuf,
        language: usize,
        pending: bool,
        next: Instant,
    }
    impl App for Shots {
        fn raw_input_hook(&mut self, _: &egui::Context, raw: &mut egui::RawInput) {
            for event in &raw.events {
                if let egui::Event::Screenshot { image, .. } = event {
                    let dir = self.dir.join(self.app.config.locale.tag());
                    std::fs::create_dir_all(&dir).unwrap();
                    WindowTest::save(&dir, "remote-help", image);
                    self.language += 1;
                    if let Some(locale) = Locale::ALL.get(self.language) {
                        self.app.config.locale = *locale;
                        self.app.open_help(help::HelpTab::Remote);
                    }
                    self.pending = false;
                    self.next = Instant::now() + Duration::from_millis(850);
                }
            }
        }
        fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
            if self.language == Locale::ALL.len() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            self.app.update(ctx, frame);
            assert!(self.app.task.is_none());
            if !self.pending && Instant::now() >= self.next {
                self.pending = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            }
            ctx.request_repaint_after(Duration::from_millis(30));
        }
    }
    let state = PathBuf::from(
        std::env::var_os("RUSTEMUDROID_TEST_STATE").expect("select a launcher profile"),
    );
    let dir = PathBuf::from(
        std::env::var_os("RUSTEMUDROID_TEST_CAPTURES").expect("choose a capture directory"),
    );
    let prefs = state.join("launcher.json");
    let mut config = LaunchConfig::load(None, state, None, &prefs);
    config.locale = Locale::ALL[0];
    let (mut options, brand) = branded_window().unwrap();
    options.event_loop_builder = Some(Box::new(|builder| {
        builder.with_any_thread(true);
    }));
    eframe::run_native(
        "RustEmuDroid",
        options,
        Box::new(move |cc| {
            let mut app = Launcher::new(install_window(cc, brand), config, prefs, false);
            app.open_help(help::HelpTab::Remote);
            Ok(Box::new(Shots {
                app,
                dir,
                language: 0,
                pending: false,
                next: Instant::now() + Duration::from_millis(850),
            }))
        }),
    )
    .unwrap();
}

#[test]
#[ignore = "captures Settings at the device model in all three languages without starting Android"]
fn capture_localized_device_model_setting() {
    struct Shots {
        app: Launcher,
        dir: PathBuf,
        language: usize,
        pending: bool,
        next: Instant,
    }
    impl App for Shots {
        fn raw_input_hook(&mut self, _: &egui::Context, raw: &mut egui::RawInput) {
            for event in &raw.events {
                if let egui::Event::Screenshot { image, .. } = event {
                    let dir = self.dir.join(self.app.config.locale.tag());
                    std::fs::create_dir_all(&dir).unwrap();
                    WindowTest::save(&dir, "device-model", image);
                    self.app.settings = None;
                    self.language += 1;
                    if let Some(locale) = Locale::ALL.get(self.language) {
                        self.app.config.locale = *locale;
                        self.app.open_settings();
                        self.app.settings_page = settings::Category::Device;
                    }
                    self.pending = false;
                    self.next = Instant::now() + Duration::from_millis(850);
                }
            }
        }
        fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
            if self.language == Locale::ALL.len() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            self.app.update(ctx, frame);
            assert!(self.app.task.is_none());
            if !self.pending && Instant::now() >= self.next {
                self.pending = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            }
            ctx.request_repaint_after(Duration::from_millis(30));
        }
    }
    let state = PathBuf::from(
        std::env::var_os("RUSTEMUDROID_TEST_STATE").expect("select a launcher profile"),
    );
    let dir = PathBuf::from(
        std::env::var_os("RUSTEMUDROID_TEST_CAPTURES").expect("choose a capture directory"),
    );
    let prefs = state.join("launcher.json");
    let mut config = LaunchConfig::load(None, state, None, &prefs);
    config.locale = Locale::ALL[0];
    config.set_device_model(Some("phone-a"));
    let (mut options, brand) = branded_window().unwrap();
    options.event_loop_builder = Some(Box::new(|builder| {
        builder.with_any_thread(true);
    }));
    eframe::run_native(
        "RustEmuDroid",
        options,
        Box::new(move |cc| {
            let mut app = Launcher::new(install_window(cc, brand), config, prefs, false);
            app.open_settings();
            app.settings_page = settings::Category::Device;
            Ok(Box::new(Shots {
                app,
                dir,
                language: 0,
                pending: false,
                next: Instant::now() + Duration::from_millis(850),
            }))
        }),
    )
    .unwrap();
}

#[test]
#[ignore = "captures Settings at its Performance page in all three languages without starting Android"]
fn capture_localized_vulkan_cache_settings() {
    struct SettingsCapture {
        app: Launcher,
        output: PathBuf,
        captured: Rc<Cell<usize>>,
        next: Instant,
        deadline: Instant,
        pending: bool,
    }

    impl App for SettingsCapture {
        fn raw_input_hook(&mut self, _: &egui::Context, raw: &mut egui::RawInput) {
            for event in &raw.events {
                if let egui::Event::Screenshot { image, .. } = event
                    && self.pending
                {
                    let directory = self.output.join(self.app.config.locale.tag());
                    std::fs::create_dir_all(&directory).unwrap();
                    WindowTest::save(&directory, "vulkan-cache-settings", image);
                    self.pending = false;
                    let count = self.captured.get() + 1;
                    self.captured.set(count);
                    if let Some(&locale) = Locale::ALL.get(count) {
                        self.app.config.locale = locale;
                        self.app.settings.as_mut().unwrap().locale = locale;
                        self.next = Instant::now() + Duration::from_millis(450);
                    }
                }
            }
        }

        fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
            if self.captured.get() == Locale::ALL.len() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            assert!(Instant::now() < self.deadline, "settings capture timed out");
            self.app.update(ctx, frame);
            assert!(self.app.settings.is_some() && self.app.task.is_none());
            assert_eq!(self.app.settings_page, settings::Category::Performance);
            ctx.request_repaint_after(Duration::from_millis(25));
            if !self.pending && Instant::now() >= self.next {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                self.pending = true;
            }
        }
    }

    let output = PathBuf::from(
        std::env::var_os("RUSTEMUDROID_TEST_CAPTURES").expect("choose a capture directory"),
    );
    let temp = tempfile::tempdir().unwrap();
    let prefs = temp.path().join("launcher.json");
    let mut config = LaunchConfig::load(None, temp.path().into(), None, &prefs);
    config.locale = Locale::ALL[0];
    config.animate_mascot = false;
    config.state = "android-17".into();
    let captured = Rc::new(Cell::new(0));
    let counter = captured.clone();
    let (mut options, brand) = branded_window().unwrap();
    options.event_loop_builder = Some(Box::new(|builder| {
        builder.with_any_thread(true);
    }));
    eframe::run_native(
        "RustEmuDroid",
        options,
        Box::new(move |cc| {
            let mut app = Launcher::new(install_window(cc, brand), config.clone(), prefs, false);
            app.settings = Some(config);
            app.settings_page = settings::Category::Performance;
            let now = Instant::now();
            Ok(Box::new(SettingsCapture {
                app,
                output,
                captured: counter,
                next: now + Duration::from_millis(600),
                deadline: now + Duration::from_secs(18),
                pending: false,
            }))
        }),
    )
    .unwrap();
    assert_eq!(captured.get(), Locale::ALL.len());
}

impl WindowTest {
    fn exercise_game_tools(&mut self, ctx: &egui::Context) {
        match self.demo {
            0 => {
                let package = self.game.as_deref().unwrap();
                assert!(
                    package
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_'))
                );
                let result = self
                    .app
                    .controls
                    .as_ref()
                    .unwrap()
                    .guest_output(&[
                        "shell",
                        "monkey",
                        "-p",
                        package,
                        "-c",
                        "android.intent.category.LAUNCHER",
                        "1",
                    ])
                    .unwrap();
                assert!(result.contains("Events injected: 1"), "{result}");
                self.next = Instant::now() + Duration::from_secs(10);
            }
            1 => self.app.capture_action(Tool::Screenshot),
            2..=6 if self.app.capture.busy() && self.demo != 3 => return,
            2 => {
                self.app.capture_action(Tool::RecordVideo);
                self.next = Instant::now() + Duration::from_secs(3);
            }
            3 => self.app.capture_action(Tool::StopRecording),
            4 => self.app.capture_action(Tool::AnimatedClip),
            5 => self.app.capture_action(Tool::AnimatedGif),
            6 => {
                for ext in ["png", "mp4", "jxl", "gif"] {
                    assert!(
                        std::fs::read_dir(self.app.capture_dir())
                            .unwrap()
                            .flatten()
                            .any(|file| file.path().extension().is_some_and(|e| e == ext)),
                        "missing {ext}"
                    );
                }
                self.app.display.as_mut().unwrap().toggle_mapping();
                self.next = Instant::now() + Duration::from_secs(3);
            }
            7 => self.capture(ctx, "editor"),
            _ => unreachable!(),
        }
        self.demo += 1;
    }

    fn capture(&mut self, ctx: &egui::Context, name: &'static str) {
        self.pending = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::new(name)));
    }

    pub(super) fn save(directory: &Path, name: &str, image: &egui::ColorImage) {
        let mut file = std::io::BufWriter::new(
            std::fs::File::create(directory.join(format!("{name}.ppm"))).unwrap(),
        );
        write!(file, "P6\n{} {}\n255\n", image.width(), image.height()).unwrap();
        for pixel in &image.pixels {
            file.write_all(&[pixel.r(), pixel.g(), pixel.b()]).unwrap();
        }
    }
}

impl App for WindowTest {
    fn raw_input_hook(&mut self, _: &egui::Context, raw: &mut egui::RawInput) {
        for event in &raw.events {
            if let egui::Event::Screenshot {
                user_data, image, ..
            } = event
                && let Some(name) = user_data
                    .data
                    .as_ref()
                    .and_then(|v| v.downcast_ref::<&str>())
            {
                if let Some(dir) = &self.output {
                    Self::save(dir, name, image);
                }
                if *name == "editor" {
                    self.app.display.as_mut().unwrap().toggle_mapping();
                    self.game = None;
                    self.pending = false;
                    continue;
                }
                self.step += 1;
                self.pending = false;
                self.next = Instant::now() + Duration::from_millis(400);
                match *name {
                    "games" => self.app.open_help(help::HelpTab::About),
                    "about" => {
                        self.app.help_open = false;
                        self.app.open_settings();
                    }
                    "settings" => self.app.settings = None,
                    "idle" => self.app.start(false),
                    _ => {}
                }
            }
        }
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.app.update(ctx, frame);
        assert!(!self.app.failed, "{}", self.app.status);
        if !self.app.home_ready
            && !self.app.closing
            && let Some(Err(error)) = self.app.controls.as_ref().and_then(|c| c.message.as_ref())
        {
            panic!("Android Home could not be prepared: {error}");
        }
        assert!(
            Instant::now() < self.deadline,
            "tempo limite: {}",
            self.app.status
        );
        if self.app.closing {
            if self.app.task.is_some() {
                self.closing_frames += 1;
                if self.step == 6 && !self.pending {
                    self.capture(ctx, "shutdown");
                }
            } else {
                assert!(self.closing_frames > 1 && self.step == 7);
                self.finished.set(true);
            }
        } else if self.step == 5 && self.app.task.is_none() && !self.pending {
            self.capture(ctx, "idle");
        } else if self.app.home_ready && !self.pending && Instant::now() >= self.next {
            match self.step {
                0 => {
                    self.step = 1;
                    self.next = Instant::now() + Duration::from_secs(2);
                }
                1 => self.capture(ctx, "games"),
                2 => self.capture(ctx, "about"),
                3 => self.capture(ctx, "settings"),
                4 if self.game.is_some() => self.exercise_game_tools(ctx),
                4 => {
                    self.app.stop.store(true, Ordering::Release);
                    self.step = 5;
                }
                5 => {}
                6 => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                _ => unreachable!(),
            }
        }
        ctx.request_repaint_after(Duration::from_millis(16));
    }
}

#[test]
#[ignore = "opens the selected idle Android profile and closes its native window"]
fn real_window_paints_until_android_exits() {
    let state =
        PathBuf::from(std::env::var_os("RUSTEMUDROID_TEST_STATE").expect("select an idle profile"));
    let prefs = state.join("launcher.json");
    let mut config = LaunchConfig::load(None, state, None, &prefs);
    if let Ok(tag) = std::env::var("RUSTEMUDROID_TEST_LOCALE") {
        config.locale = serde_json::from_value(serde_json::Value::String(tag))
            .expect("expected pt-br, en-us or es-es");
    }
    let output = std::env::var_os("RUSTEMUDROID_TEST_CAPTURES").map(PathBuf::from);
    if let Some(dir) = &output {
        std::fs::create_dir_all(dir).unwrap();
    }
    let game = std::env::var("RUSTEMUDROID_TEST_GAME").ok();
    let prefs = if game.is_some() {
        output
            .as_ref()
            .expect("choose a fresh capture directory for the game test")
            .join("launcher.json")
    } else {
        prefs
    };
    let done = Rc::new(Cell::new(false));
    let finished = done.clone();
    let (mut options, brand) = branded_window().unwrap();
    options.event_loop_builder = Some(Box::new(|builder| {
        builder.with_any_thread(true);
    }));
    eframe::run_native(
        "RustEmuDroid · window test",
        options,
        Box::new(move |cc| {
            let texture = install_window(cc, brand);
            assert!(
                window_icon::matches_brand(cc),
                "Windows must receive the brand for both window icon sizes"
            );
            let now = Instant::now();
            Ok(Box::new(WindowTest {
                app: Launcher::new(texture, config, prefs, true),
                output,
                step: 0,
                pending: false,
                next: now,
                deadline: now + Duration::from_secs(420),
                closing_frames: 0,
                game,
                demo: 0,
                finished,
            }))
        }),
    )
    .unwrap();
    assert!(
        done.get(),
        "the native window closed before the VM had stopped"
    );
}

#[test]
#[ignore = "captures every Settings page in all three languages without starting Android"]
fn capture_localized_settings_pages() {
    struct Pages {
        app: Launcher,
        dir: PathBuf,
        shot: usize,
        pending: bool,
        next: Instant,
    }
    impl Pages {
        fn show(&mut self) {
            let locale = Locale::ALL[self.shot / settings::Category::ALL.len()];
            self.app.config.locale = locale;
            self.app.open_settings();
            self.app.settings_page =
                settings::Category::ALL[self.shot % settings::Category::ALL.len()];
        }
    }
    impl App for Pages {
        fn raw_input_hook(&mut self, _: &egui::Context, raw: &mut egui::RawInput) {
            for event in &raw.events {
                if let egui::Event::Screenshot { image, .. } = event {
                    let dir = self.dir.join(self.app.config.locale.tag());
                    std::fs::create_dir_all(&dir).unwrap();
                    let page = format!("{:?}", self.app.settings_page).to_lowercase();
                    WindowTest::save(&dir, &format!("settings-{page}"), image);
                    self.shot += 1;
                    if self.shot < Locale::ALL.len() * settings::Category::ALL.len() {
                        self.show();
                    }
                    self.pending = false;
                    self.next = Instant::now() + Duration::from_millis(600);
                }
            }
        }
        fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
            if self.shot == Locale::ALL.len() * settings::Category::ALL.len() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            self.app.update(ctx, frame);
            if !self.pending && Instant::now() >= self.next {
                self.pending = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            }
            ctx.request_repaint_after(Duration::from_millis(30));
        }
    }
    let state = PathBuf::from(
        std::env::var_os("RUSTEMUDROID_TEST_STATE").expect("select a launcher profile"),
    );
    let dir = PathBuf::from(
        std::env::var_os("RUSTEMUDROID_TEST_CAPTURES").expect("choose a capture directory"),
    );
    let prefs = state.join("launcher.json");
    let config = LaunchConfig::load(None, state, None, &prefs);
    let (mut options, brand) = branded_window().unwrap();
    options.event_loop_builder = Some(Box::new(|builder| {
        builder.with_any_thread(true);
    }));
    eframe::run_native(
        "RustEmuDroid",
        options,
        Box::new(move |cc| {
            let app = Launcher::new(install_window(cc, brand), config, prefs, false);
            let mut pages = Pages {
                app,
                dir,
                shot: 0,
                pending: false,
                next: Instant::now() + Duration::from_millis(850),
            };
            pages.show();
            Ok(Box::new(pages))
        }),
    )
    .unwrap();
}

/// Writes straight RGBA pixels as a PNG.
pub(super) fn save_png(path: &Path, width: u32, height: u32, rgba: &[u8]) {
    let file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut encoder = png::Encoder::new(file, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(rgba).unwrap();
    writer.finish().unwrap();
}

#[test]
#[ignore = "opens the window and captures the mascot, the window and its icons in every accent"]
fn capture_mascot_in_every_accent() {
    use look::Accent;
    struct Shots {
        app: Launcher,
        dir: PathBuf,
        window: isize,
        accent: usize,
        about: bool,
        pending: bool,
        next: Instant,
        deadline: Instant,
    }
    impl Shots {
        fn show(&mut self) {
            let accent = Accent::ALL[self.accent];
            self.app.config.look.accent = accent;
            if self.about {
                self.app.open_help(help::HelpTab::About);
            } else {
                self.app.help_open = false;
            }
            self.pending = false;
            self.next = Instant::now() + Duration::from_millis(900);
        }
    }
    impl App for Shots {
        fn raw_input_hook(&mut self, _: &egui::Context, raw: &mut egui::RawInput) {
            for event in &raw.events {
                if let egui::Event::Screenshot { image, .. } = event {
                    let accent = Accent::ALL[self.accent];
                    let tag = accent.tag();
                    let rgba: Vec<u8> = image
                        .pixels
                        .iter()
                        .flat_map(|pixel| [pixel.r(), pixel.g(), pixel.b(), 255])
                        .collect();
                    let [width, height] = image.size.map(|side| side as u32);
                    let scene = if self.about { "about" } else { "start" };
                    save_png(
                        &self.dir.join(format!("{tag}-{scene}.png")),
                        width,
                        height,
                        &rgba,
                    );
                    if !self.about {
                        // The icons the window shows now, read back from it.
                        let icons = window_icon::shown(self.window);
                        for (name, icon) in ["small", "large"].into_iter().zip(icons) {
                            let (width, height, rgba) = window_icon::pixels(icon).unwrap();
                            save_png(
                                &self.dir.join(format!("{tag}-window-icon-{name}.png")),
                                width,
                                height,
                                &rgba,
                            );
                            let wanted = brand::icon_rgba(width, accent);
                            if accent != Accent::default() {
                                assert!(
                                    rgba.iter().zip(&wanted).all(|(a, b)| a.abs_diff(*b) <= 1),
                                    "{tag} {name}"
                                );
                            }
                        }
                        let art = brand::art(accent);
                        save_png(
                            &self.dir.join(format!("{tag}-art.png")),
                            art.width as u32,
                            art.height as u32,
                            &art.rgba,
                        );
                        self.about = true;
                    } else {
                        self.about = false;
                        self.accent += 1;
                    }
                    if self.accent < Accent::ALL.len() {
                        self.show();
                    }
                }
            }
        }
        fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
            assert!(Instant::now() < self.deadline, "timed out");
            if self.accent == Accent::ALL.len() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            self.app.update(ctx, frame);
            if !self.pending && Instant::now() >= self.next {
                self.pending = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            }
            ctx.request_repaint_after(Duration::from_millis(30));
        }
    }
    let state = PathBuf::from(
        std::env::var_os("RUSTEMUDROID_TEST_STATE").expect("select a launcher profile"),
    );
    let dir = PathBuf::from(
        std::env::var_os("RUSTEMUDROID_TEST_CAPTURES").expect("choose a capture directory"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let prefs = state.join("launcher.json");
    let mut config = LaunchConfig::load(None, state, None, &prefs);
    config.locale = Locale::EnUs;
    config.animate_mascot = false;
    let (mut options, brand) = branded_window().unwrap();
    options.event_loop_builder = Some(Box::new(|builder| {
        builder.with_any_thread(true);
    }));
    eframe::run_native(
        "RustEmuDroid",
        options,
        Box::new(move |cc| {
            let window = window_icon::handle(cc).unwrap();
            let app = Launcher::new(install_window(cc, brand), config, prefs, false);
            let mut shots = Shots {
                app,
                dir,
                window,
                accent: 0,
                about: false,
                pending: false,
                next: Instant::now(),
                deadline: Instant::now() + Duration::from_secs(60),
            };
            shots.show();
            Ok(Box::new(shots))
        }),
    )
    .unwrap();
}

/// Where a file dropped on the middle of the Android picture goes: the
/// window the system finds under that point (visible, enabled, not
/// transparent to the pointer, as for a drag), then up its parents to the
/// first one with a registered drop target, as OLE looks for it. Returns
/// whether that is `window`, and the chain with class names and processes.
fn drop_target_under_panel(window: windows_sys::Win32::Foundation::HWND) -> (bool, Vec<String>) {
    use windows_sys::Win32::{
        Foundation::{POINT, RECT},
        Graphics::Gdi::{ClientToScreen, ScreenToClient},
        UI::WindowsAndMessaging::{
            CWP_SKIPDISABLED, CWP_SKIPINVISIBLE, CWP_SKIPTRANSPARENT, ChildWindowFromPointEx,
            GetClassNameW, GetClientRect, GetParent, GetPropW, GetWindowThreadProcessId,
            WindowFromPoint,
        },
    };
    let describe = |hwnd| {
        let mut class = [0_u16; 128];
        let mut pid = 0;
        // SAFETY: plain queries of a window handle with buffers of the given size.
        let length = unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
            GetClassNameW(hwnd, class.as_mut_ptr(), 128)
        };
        let own = if pid == std::process::id() {
            "this process"
        } else {
            "other process"
        };
        format!(
            "{hwnd:?} {} ({own})",
            String::from_utf16_lossy(&class[..length.max(0) as usize])
        )
    };
    let prop: Vec<u16> = "OleDropTargetInterface\0".encode_utf16().collect();
    let mut chain = Vec::new();
    // SAFETY: Win32 window queries on live handles; the point is a plain struct.
    unsafe {
        let mut rect: RECT = std::mem::zeroed();
        GetClientRect(window, &mut rect);
        // The middle of the panel: left of the 46-point tool rail, under the title bar.
        let mut screen = POINT {
            x: (rect.right - 46) / 2,
            y: (rect.bottom + 42) / 2,
        };
        ClientToScreen(window, &mut screen);
        chain.push(format!("point {} {}", screen.x, screen.y));
        let topmost = WindowFromPoint(screen);
        chain.push(format!("topmost on the desktop: {}", describe(topmost)));
        let mut deepest = window;
        loop {
            let mut local = screen;
            ScreenToClient(deepest, &mut local);
            let child = ChildWindowFromPointEx(
                deepest,
                local,
                CWP_SKIPINVISIBLE | CWP_SKIPDISABLED | CWP_SKIPTRANSPARENT,
            );
            if child.is_null() || child == deepest {
                break;
            }
            deepest = child;
        }
        let mut current = deepest;
        while !current.is_null() {
            let registered = !GetPropW(current, prop.as_ptr()).is_null();
            chain.push(format!(
                "{}{}",
                describe(current),
                if registered { " [drop target]" } else { "" }
            ));
            if registered {
                return (current == window, chain);
            }
            current = GetParent(current);
        }
    }
    (false, chain)
}

#[test]
#[ignore = "boots the selected idle profile, drops APK files on its window and installs them"]
fn dropped_apks_install_in_this_windows_android() {
    use super::apk_drop::State;
    struct DropTest {
        app: Launcher,
        apks: Vec<PathBuf>,
        dir: PathBuf,
        step: usize,
        dropped: bool,
        hovering: bool,
        pending: bool,
        next: Instant,
        deadline: Instant,
        package: Option<String>,
        report: Vec<String>,
        finished: Rc<Cell<bool>>,
    }
    impl DropTest {
        fn note(&mut self, line: String) {
            println!("apk-drop: {line}");
            self.report.push(line);
        }
        fn capture(&mut self, ctx: &egui::Context, name: &'static str) {
            self.pending = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::new(name)));
        }
    }
    impl App for DropTest {
        fn raw_input_hook(&mut self, _: &egui::Context, raw: &mut egui::RawInput) {
            // Dropped while Android starts: the files wait for it.
            if !self.dropped && self.app.task.is_some() && !self.app.home_ready {
                for apk in &self.apks {
                    raw.dropped_files.push(egui::DroppedFile {
                        path: Some(apk.clone()),
                        ..Default::default()
                    });
                }
                self.dropped = true;
                println!(
                    "apk-drop: dropped {} files while Android starts",
                    self.apks.len()
                );
            }
            if self.hovering {
                raw.hovered_files.push(egui::HoveredFile {
                    path: Some(self.apks[0].clone()),
                    ..Default::default()
                });
            }
            for event in &raw.events {
                if let egui::Event::Screenshot {
                    user_data, image, ..
                } = event
                    && let Some(name) = user_data
                        .data
                        .as_ref()
                        .and_then(|v| v.downcast_ref::<&str>())
                {
                    WindowTest::save(&self.dir, name, image);
                    self.pending = false;
                    self.hovering = false;
                    self.step += 1;
                    self.next = Instant::now() + Duration::from_millis(500);
                }
            }
        }

        fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
            self.app.update(ctx, frame);
            assert!(!self.app.failed, "{}", self.app.status);
            assert!(
                Instant::now() < self.deadline,
                "timed out at step {}",
                self.step
            );
            ctx.request_repaint_after(Duration::from_millis(30));
            if self.pending || Instant::now() < self.next {
                return;
            }
            match self.step {
                0 if self.dropped && self.app.home_ready && !self.app.apk_drop.busy() => {
                    let entries = self.app.apk_drop.entries.clone();
                    for entry in &entries {
                        self.note(format!("{}: {:?}", entry.name, entry.state));
                    }
                    self.package = entries.iter().find_map(|entry| match &entry.state {
                        State::Installed { package } => package.clone(),
                        _ => None,
                    });
                    self.step = 1;
                }
                1 => self.capture(ctx, "apk-drop-notice"),
                2 => {
                    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
                    let handle = frame.window_handle().unwrap();
                    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
                        unreachable!()
                    };
                    let through = self
                        .app
                        .display
                        .as_ref()
                        .is_some_and(crate::display::Display::frames_bypassed);
                    self.note(format!("engine picture held in the window: {through}"));
                    let (ours, chain) = drop_target_under_panel(handle.hwnd.get() as _);
                    for line in chain {
                        self.note(format!("drop chain: {line}"));
                    }
                    self.note(format!("drop on the picture reaches this window: {ours}"));
                    assert!(ours, "the drop target under the picture is not this window");
                    self.hovering = true;
                    self.step = 3;
                    self.next = Instant::now() + Duration::from_millis(400);
                }
                3 => self.capture(ctx, "apk-drop-layer"),
                4 => {
                    let index = self.app.apk_drop.entries.iter().position(|entry| {
                        matches!(entry.state, State::Installed { package: Some(_) })
                    });
                    let index = index.expect("one APK installed with its package");
                    self.app.open_dropped(index, ctx);
                    self.step = 5;
                }
                5 if !self.app.apk_drop.busy() => {
                    let entries = self.app.apk_drop.entries.clone();
                    for entry in &entries {
                        self.note(format!("after Open, {}: {:?}", entry.name, entry.state));
                    }
                    self.step = 6;
                    self.next = Instant::now() + Duration::from_secs(4);
                }
                6 => {
                    let package = self.package.clone().unwrap();
                    let top = self
                        .app
                        .controls
                        .as_ref()
                        .unwrap()
                        .guest_output(&["shell", "dumpsys", "activity", "top-resumed"])
                        .unwrap_or_default();
                    let front = top.contains(&format!("packageName={package}"))
                        || top.contains(&format!("{package}/"));
                    self.note(format!("{package} in front after Open: {front}"));
                    assert!(front, "{top}");
                    self.capture(ctx, "apk-drop-opened");
                }
                7 => {
                    let packages: Vec<String> = self
                        .app
                        .apk_drop
                        .entries
                        .iter()
                        .filter_map(|entry| match &entry.state {
                            State::Installed { package } => package.clone(),
                            _ => None,
                        })
                        .chain(self.package.clone())
                        .collect();
                    let controls = self.app.controls.as_ref().unwrap();
                    for package in packages {
                        let reply = controls.guest_output(&["uninstall", &package]);
                        println!("apk-drop: uninstall {package}: {reply:?}");
                    }
                    std::fs::write(self.dir.join("report.txt"), self.report.join("\n")).unwrap();
                    self.app.stop.store(true, Ordering::Release);
                    self.step = 8;
                }
                8 if self.app.task.is_none() => {
                    self.finished.set(true);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    self.step = 9;
                }
                _ => {}
            }
        }
    }
    let state =
        PathBuf::from(std::env::var_os("RUSTEMUDROID_TEST_STATE").expect("select an idle profile"));
    let apks: Vec<PathBuf> = std::env::var("RUSTEMUDROID_TEST_APKS")
        .expect("list the APK files to drop, separated by ';'")
        .split(';')
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .collect();
    let dir = PathBuf::from(
        std::env::var_os("RUSTEMUDROID_TEST_CAPTURES").expect("choose a capture directory"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let prefs = state.join("launcher.json");
    let mut config = LaunchConfig::load(None, state, None, &prefs);
    if let Ok(tag) = std::env::var("RUSTEMUDROID_TEST_LOCALE") {
        config.locale = serde_json::from_value(serde_json::Value::String(tag))
            .expect("expected pt-br, en-us or es-es");
    }
    let done = Rc::new(Cell::new(false));
    let finished = done.clone();
    let (mut options, brand) = branded_window().unwrap();
    options.event_loop_builder = Some(Box::new(|builder| {
        builder.with_any_thread(true);
    }));
    eframe::run_native(
        "RustEmuDroid · drop test",
        options,
        Box::new(move |cc| {
            let texture = install_window(cc, brand);
            let now = Instant::now();
            Ok(Box::new(DropTest {
                app: Launcher::new(texture, config, prefs, true),
                apks,
                dir,
                step: 0,
                dropped: false,
                hovering: false,
                pending: false,
                next: now,
                deadline: now + Duration::from_secs(480),
                package: None,
                report: Vec::new(),
                finished,
            }))
        }),
    )
    .unwrap();
    assert!(done.get(), "the window closed before Android had stopped");
}
