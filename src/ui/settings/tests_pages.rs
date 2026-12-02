//! The Settings dialog's categories: every saved option has a page, every
//! page shows its options, and every option survives `launcher.json`.

use super::*;
use crate::ui::{BootStage, Launcher, theme};
use eframe::egui::{Pos2, RawInput, Rect, Shape, vec2};

/// A preferences value with every option away from its default.
fn every_option_set(dir: &Path) -> LaunchConfig {
    let profile = dir.join("android-17");
    let mut config = LaunchConfig::defaults(profile.clone());
    config.sdk = dir.join("sdk").display().to_string();
    config.image = dir.join("image").display().to_string();
    config.gpu = Gpu::Software;
    config.hardware.adapter = "Test GPU".into();
    config.hardware.refresh_rate = std::num::NonZeroU16::new(120);
    config.hardware.camera = Camera::WebcamBack;
    config.hardware.webcam_index = 3;
    config.hardware.arm_lite = true;
    config.hardware.audio_output = "{0.0.0.00000000}.{aaaa}".into();
    config.hardware.audio_output_name = "Headphones".into();
    config.set_uma_vulkan(true);
    config.set_performance_engine(Some(dir.join("engine")));
    config
        .performance_options_mut()
        .unwrap()
        .guest_kernel_parameters = true;
    // The cache runtime replaces the engine of the same profile: another one.
    config
        .vulkan_cache_runtime_by_profile
        .insert(dir.join("other-profile"), dir.join("cache"));
    config.set_performance_power(true);
    config.set_guest_drivers(false);
    config.set_device_model(Some("phone-a"));
    config.set_gles32(true);
    config.show_fps = true;
    config.android_fps = true;
    config.adaptive_video = true;
    config.panel = PanelChoice::CopyFrames;
    config.animate_mascot = false;
    config.locale = Locale::EsEs;
    config.game_profiles_off.insert("org.example.game".into());
    config.look = crate::ui::look::Look {
        accent: crate::ui::look::Accent::Violet,
        corners: crate::ui::look::Corners::Rounded,
    };
    config.remote = RemoteConfig {
        share_on_start: true,
        port: 50_000,
        max_height: 720,
        max_fps: 30,
        max_bitrate_kbps: 8_000,
        encoder: RemoteEncoder::Software,
        audio: false,
        stun_servers: vec!["stun.example:3478".into()],
        turn_servers: vec!["turn.example:3478".into()],
    };
    config
}

/// The keys of a `launcher.json`, with `hardware.` and `remote.` keys named
/// inside their objects.
fn saved_keys(json: &serde_json::Value) -> Vec<String> {
    let mut keys = Vec::new();
    for (key, value) in json.as_object().unwrap() {
        match (key.as_str(), value) {
            ("hardware" | "remote" | "look", serde_json::Value::Object(inner)) => {
                keys.extend(inner.keys().map(|inner| format!("{key}.{inner}")));
            }
            _ => keys.push(key.clone()),
        }
    }
    keys
}

#[test]
fn every_saved_option_belongs_to_one_category() {
    let dir = tempfile::tempdir().unwrap();
    let json = serde_json::to_value(every_option_set(dir.path())).unwrap();
    let keys = saved_keys(&json);
    let settings: Vec<Setting> = Category::ALL
        .iter()
        .flat_map(|category| category.settings().iter().copied())
        .collect();
    for key in &keys {
        let pages: Vec<_> = settings
            .iter()
            .filter(|setting| setting.keys().contains(&key.as_str()))
            .map(|setting| setting.category())
            .collect();
        assert!(
            !pages.is_empty() || category::FILE_ONLY.contains(&key.as_str()),
            "{key} has no page in Settings"
        );
        // Profile folder and image are written by two controls of one page.
        assert!(
            pages.windows(2).all(|pair| pair[0] == pair[1]),
            "{key} is on two pages: {pages:?}"
        );
    }
    // Nothing points at a key the file does not have.
    for setting in &settings {
        for key in setting.keys() {
            assert!(keys.iter().any(|saved| saved == key), "{setting:?}: {key}");
        }
    }
    for key in category::FILE_ONLY {
        assert!(keys.iter().any(|saved| saved == key), "{key}");
    }
    // Each option is on exactly one page.
    for (index, setting) in settings.iter().enumerate() {
        assert!(
            !settings[index + 1..].contains(setting),
            "{setting:?} is listed twice"
        );
    }
}

#[test]
fn every_option_round_trips_through_launcher_json() {
    let dir = tempfile::tempdir().unwrap();
    let prefs = dir.path().join("launcher.json");
    let configured = every_option_set(dir.path());
    write_json(&prefs, &configured).unwrap();
    let loaded = LaunchConfig::load(None, dir.path().join("unused"), None, &prefs);
    assert!(loaded == configured, "every option is read back as written");
    assert!(!loaded.boot_changed(&configured));
    assert!(loaded.uma_vulkan() && loaded.performance_power() && !loaded.guest_drivers());
    assert_eq!(loaded.device_model(), Some("phone-a"));
    assert!(loaded.gles32());
    assert!(
        loaded
            .performance_engine()
            .unwrap()
            .options
            .guest_kernel_parameters
    );
    assert_eq!(
        serde_json::to_value(&loaded).unwrap(),
        serde_json::to_value(&configured).unwrap()
    );
    // And the defaults of a fresh profile are what earlier versions used.
    let fresh = LaunchConfig::load(
        None,
        dir.path().join("fresh"),
        None,
        &dir.path().join("none.json"),
    );
    assert!(fresh.show_fps && !fresh.android_fps && !fresh.adaptive_video);
    assert!(fresh.animate_mascot && fresh.guest_drivers() && !fresh.performance_power());
    assert_eq!(fresh.panel, PanelChoice::Automatic);
    assert_eq!(fresh.locale, Locale::PtBr);
    assert_eq!(fresh.remote, RemoteConfig::default());
    assert!(fresh.device_model().is_none() && fresh.hardware.refresh_rate.is_none());
    assert!(!fresh.gles32());
}

#[test]
fn a_file_of_the_previous_version_loads_and_saves_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let prefs = dir.path().join("launcher.json");
    let profile = std::path::absolute(dir.path().join("android-17"))
        .unwrap()
        .display()
        .to_string();
    // A v0.38.0 file with every option it knew.
    let older = serde_json::json!({
        "sdk": "",
        "state": profile,
        "image": "",
        "gpu": "Host",
        "hardware": {
            "adapter": "Test GPU",
            "refresh_rate": 90,
            "camera": "WebcamFront",
            "webcam_index": 1,
            "arm_lite": false,
            "audio_output": "{id}",
            "audio_output_name": "Speakers"
        },
        "amd_uma_vulkan_by_profile": { (profile.clone()): true },
        "performance_power_by_profile": { (profile.clone()): true },
        "guest_drivers_by_profile": { (profile.clone()): false },
        "device_model_by_profile": { (profile.clone()): "phone-a" },
        "show_fps": false,
        "android_fps": false,
        "adaptive_video": true,
        "panel": "copy_frames",
        "animate_mascot": false,
        "locale": "en-us",
        "game_profiles_off": ["org.example.game"],
        "remote": {
            "share_on_start": true, "port": 50000, "max_height": 1440, "max_fps": 30,
            "max_bitrate_kbps": 20000, "encoder": "hardware", "audio": false,
            "stun_servers": [], "turn_servers": ["turn.example:3478"]
        }
    });
    fs::write(&prefs, serde_json::to_vec_pretty(&older).unwrap()).unwrap();
    let loaded = LaunchConfig::load(None, dir.path().join("unused"), None, &prefs);
    assert_eq!(serde_json::to_value(&loaded).unwrap(), older);
    assert_eq!(loaded.locale, Locale::EnUs);
    assert!(loaded.uma_vulkan() && loaded.performance_power() && !loaded.guest_drivers());
    assert!(!loaded.gles32());
    // Without a look: Home's default orange with angular corners.
    assert_eq!(loaded.look, crate::ui::look::Look::default());
}

#[test]
fn the_look_is_saved_only_once_chosen_and_survives_a_bad_value() {
    use crate::ui::look::{Accent, Corners, Look};
    let dir = tempfile::tempdir().unwrap();
    let prefs = dir.path().join("launcher.json");
    let mut config = LaunchConfig::load(None, dir.path().into(), None, &prefs);
    assert_eq!(config.look, Look::default());
    write_json(&prefs, &config).unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&fs::read(&prefs).unwrap()).unwrap();
    assert!(saved.get("look").is_none(), "{saved}");
    config.look = Look {
        accent: Accent::Green,
        corners: Corners::Rounded,
    };
    write_json(&prefs, &config).unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&fs::read(&prefs).unwrap()).unwrap();
    assert_eq!(
        saved["look"],
        serde_json::json!({"accent": "green", "corners": "rounded"})
    );
    let loaded = LaunchConfig::load(None, dir.path().into(), None, &prefs);
    assert_eq!(loaded.look, config.look);
    // A look this client does not know keeps the rest of the file.
    let mut odd = saved.clone();
    odd["look"] = serde_json::json!({"accent": "plaid", "corners": "rounded"});
    odd["show_fps"] = serde_json::json!(false);
    fs::write(&prefs, serde_json::to_vec(&odd).unwrap()).unwrap();
    let loaded = LaunchConfig::load(None, dir.path().into(), None, &prefs);
    assert_eq!(loaded.look.accent, Accent::Orange);
    assert_eq!(loaded.look.corners, Corners::Rounded);
    assert!(!loaded.show_fps);
    odd["look"] = serde_json::json!("purple");
    fs::write(&prefs, serde_json::to_vec(&odd).unwrap()).unwrap();
    let loaded = LaunchConfig::load(None, dir.path().into(), None, &prefs);
    assert_eq!(loaded.look, Look::default());
    assert!(!loaded.show_fps);
}

fn texts(output: &egui::FullOutput) -> Vec<String> {
    fn collect(shape: &Shape, out: &mut Vec<String>) {
        match shape {
            Shape::Vec(shapes) => shapes.iter().for_each(|shape| collect(shape, out)),
            Shape::Text(text) => out.push(text.galley.text().to_owned()),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in &output.shapes {
        collect(&clipped.shape, &mut out);
    }
    out
}

/// Options a page shows only on some systems or for some profiles.
fn shown_here(setting: Setting, running: bool) -> bool {
    match setting {
        Setting::PanelPicture
        | Setting::PowerMode
        | Setting::PerformanceEngine
        | Setting::VulkanCache => cfg!(windows),
        // Integrated graphics with a supporting image; the standalone
        // engine's Android 16 image.
        Setting::SharedVulkanMemory | Setting::ArmTranslation => false,
        Setting::CheckBoot => !running,
        Setting::AndroidSettings => running,
        _ => true,
    }
}

#[test]
fn every_page_shows_its_options_in_the_three_languages() {
    for locale in Locale::ALL {
        for running in [false, true] {
            for size in [vec2(1080., 680.), vec2(610., 510.)] {
                let ctx = egui::Context::default();
                theme::install(&ctx);
                let dir = tempfile::tempdir().unwrap();
                let prefs = dir.path().join("launcher.json");
                let mut config = LaunchConfig::load(None, dir.path().into(), None, &prefs);
                config.locale = locale;
                let brand = ctx.load_texture(
                    "brand",
                    egui::ColorImage::filled([2, 2], egui::Color32::WHITE),
                    Default::default(),
                );
                let mut app = Launcher::new(brand, config.clone(), prefs, false);
                app.playing = running;
                app.stage = if running {
                    BootStage::Booted
                } else {
                    BootStage::Stopped
                };
                for category in Category::ALL {
                    app.settings = Some(config.clone());
                    // The profile's instance options, as Settings reads them on opening.
                    app.instance_settings = crate::ui::instance_options::InstanceSettings::load(
                        dir.path(),
                        &config.state,
                        locale,
                    );
                    app.settings_page = category;
                    // Scrolled down step by step: everything the page has.
                    let mut shown = Vec::new();
                    let center = Rect::from_min_size(Pos2::ZERO, size).center();
                    for frame in 0..24 {
                        let events = if frame >= 3 && frame % 3 == 0 {
                            vec![
                                egui::Event::PointerMoved(center),
                                egui::Event::MouseWheel {
                                    unit: egui::MouseWheelUnit::Point,
                                    delta: vec2(0., -240.),
                                    modifiers: egui::Modifiers::NONE,
                                },
                            ]
                        } else {
                            vec![]
                        };
                        let output = ctx.run(
                            RawInput {
                                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                                events,
                                ..Default::default()
                            },
                            |ctx| app.show_settings(ctx, None),
                        );
                        shown.extend(texts(&output));
                    }
                    let page = format!("{locale:?} {category:?} running={running} {size:?}");
                    for item in Category::ALL {
                        assert!(shown.iter().any(|t| t == item.label(locale)), "{page}");
                    }
                    assert!(shown.iter().any(|t| t == category.blurb(locale)), "{page}");
                    for setting in category.settings() {
                        let title = setting.title(locale);
                        let found = shown.iter().any(|t| t == title);
                        if shown_here(*setting, running) {
                            assert!(found, "{page}: {title} in {shown:?}");
                        } else if matches!(setting, Setting::CheckBoot | Setting::AndroidSettings) {
                            assert!(!found, "{page}: {title}");
                        }
                    }
                    assert_eq!(app.settings_page, category, "{page}");
                    assert!(app.settings.is_some(), "{page}");
                }
            }
        }
    }
}

#[test]
fn a_category_click_shows_its_page_and_keeps_the_draft() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let dir = tempfile::tempdir().unwrap();
    let prefs = dir.path().join("launcher.json");
    let config = LaunchConfig::load(None, dir.path().into(), None, &prefs);
    let brand = ctx.load_texture(
        "brand",
        egui::ColorImage::filled([2, 2], egui::Color32::WHITE),
        Default::default(),
    );
    let mut app = Launcher::new(brand, config.clone(), prefs.clone(), false);
    app.open_settings();
    assert_eq!(app.settings_page, Category::Display);
    app.settings.as_mut().unwrap().adaptive_video = true;
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(1080., 680.));
    let mut tick = |events: Vec<egui::Event>| {
        ctx.run(
            RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ctx| app.show_settings(ctx, None),
        )
    };
    let mut output = tick(vec![]);
    for _ in 0..3 {
        output = tick(vec![]);
    }
    for category in Category::ALL.into_iter().rev() {
        let label = category.label(Locale::PtBr);
        let point = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                Shape::Text(text) if text.galley.text() == label => {
                    Some(text.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("{label}"));
        let press = |pressed| egui::Event::PointerButton {
            pos: point,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        tick(vec![egui::Event::PointerMoved(point), press(true)]);
        tick(vec![press(false)]);
        output = tick(vec![]);
        let shown = texts(&output);
        assert!(
            shown.iter().any(|t| t == category.blurb(Locale::PtBr)),
            "{label}"
        );
    }
    assert!(app.settings.as_ref().unwrap().adaptive_video);
    assert!(!prefs.exists(), "nothing saved before Save");
}

#[test]
fn an_instance_window_shows_its_instance_and_saves_its_options() {
    use crate::ui::instance_options::InstanceSettings;
    use crate::ui::instance_window::{Chosen, Presence};
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path();
    // A listed instance with an Android, opened in its own window.
    let root = base.join("instances").join("1");
    let avd = root.join("avd").join("RustEmuDroid.avd");
    std::fs::create_dir_all(&avd).unwrap();
    std::fs::write(
        root.join("avd").join("RustEmuDroid.ini"),
        format!("path={}\ntarget=android-30\n", avd.display()),
    )
    .unwrap();
    let ini = "AvdId=RustEmuDroid\nhw.cpu.ncore=4\nhw.ramSize=8192\nhw.lcd.width=1600\nhw.lcd.height=900\nhw.lcd.density=320\ntag.id=google_apis_playstore\n";
    std::fs::write(avd.join("config.ini"), ini).unwrap();
    std::fs::write(
        base.join(crate::instances::FILE),
        r#"{"instances":[{"id":"instance-1","name":"Farm","path":"instances/1"}]}"#,
    )
    .unwrap();
    let prefs = base.join("launcher.json");
    let mut config = LaunchConfig::load(None, base.into(), None, &prefs);
    config.state = root.display().to_string();
    config.locale = Locale::EnUs;
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let brand = ctx.load_texture(
        "brand",
        egui::ColorImage::filled([2, 2], egui::Color32::WHITE),
        Default::default(),
    );
    let mut app = Launcher::new(brand, config.clone(), prefs.clone(), false);
    app.presence = Presence::new(
        Some(base.to_owned()),
        Some(Chosen {
            name: "Farm".into(),
        }),
    );
    let shown = |app: &mut Launcher, category: Category| {
        app.settings = Some(config.clone());
        app.instance_settings = InstanceSettings::load(base, &config.state, Locale::EnUs);
        app.settings_page = category;
        let mut shown = Vec::new();
        for _ in 0..3 {
            let output = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1080., 680.))),
                    ..Default::default()
                },
                |ctx| app.show_settings(ctx, None),
            );
            shown.extend(texts(&output));
        }
        shown
    };
    let system = shown(&mut app, Category::System);
    assert!(system.iter().any(|t| t == "Instance: Farm"), "{system:?}");
    assert!(system.iter().any(|t| t == "Farm"), "{system:?}");
    // No profile cards and no profile folder: this window opens its instance.
    assert!(!system.iter().any(|t| t == "Original"), "{system:?}");
    assert!(
        !system.iter().any(|t| t.starts_with("Profile folder")),
        "{system:?}"
    );
    let display = shown(&mut app, Category::Display);
    for size in ["1600 × 900 (DPI 320)", "1280 × 720 (DPI 240)", "Ultrawide"] {
        assert!(display.iter().any(|t| t == size), "{size}: {display:?}");
    }
    let performance = shown(&mut app, Category::Performance);
    assert!(performance.iter().any(|t| t == "4 cores (recommended)"));
    assert!(performance.iter().any(|t| t == "8 GB (recommended)"));
    let audio = shown(&mut app, Category::Audio);
    assert!(
        audio
            .iter()
            .any(|t| t == "Mute while the window is minimised")
    );

    // Saved: config.ini gets the cores and memory, instances.json the sound.
    let options = app.instance_settings.as_mut().unwrap();
    assert!(!options.changed());
    options.set_for_tests(2, 3072, true);
    assert!(options.changed());
    options.save(base, Locale::EnUs).unwrap();
    let written = std::fs::read_to_string(avd.join("config.ini")).unwrap();
    assert!(written.contains("hw.cpu.ncore=2") && written.contains("hw.ramSize=3072"));
    assert!(written.contains("tag.id=google_apis_playstore"));
    let registry = crate::instances::Registry::saved(base).unwrap();
    assert!(registry.get("instance-1").unwrap().mute);
    // launcher.json is the window's own business.
    assert!(!prefs.exists());
}
