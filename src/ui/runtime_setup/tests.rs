use super::*;
use std::fs;

#[test]
fn selected_custom_install_keeps_original_and_play_profiles_separate() {
    let temp = tempfile::tempdir().unwrap();
    let runtime = temp.path().join("my installed runtime");
    let external = temp.path().join("another SDK");
    let base = temp.path().join("profile data");
    let prefs = base.join("launcher.json");
    for name in ["emulator", "platform-tools"] {
        for root in [&runtime, &external] {
            fs::create_dir_all(root.join(name)).unwrap();
        }
        fs::write(
            runtime.join(name).join(".rustemudroid-package"),
            format!("{name}\n{}\n", "a".repeat(64)),
        )
        .unwrap();
    }
    for (package, tool) in [("emulator", "emulator"), ("platform-tools", "adb")] {
        for root in [&runtime, &external] {
            fs::write(
                root.join(package)
                    .join(format!("{tool}{}", std::env::consts::EXE_SUFFIX)),
                [],
            )
            .unwrap();
        }
    }
    for image in [ORIGINAL_ID, GOOGLE_ID] {
        let dir = image_path(&runtime, image);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("system.img"), []).unwrap();
    }
    let current = LaunchConfig::load(Some(runtime.clone()), base.clone(), None, &prefs);
    assert!(custom_install_destination(&current.sdk, ImageChoice::GooglePlay).is_none());
    fs::write(runtime.join(".rustemudroid-install.lock"), []).unwrap();
    let destination = custom_install_destination(&current.sdk, ImageChoice::GooglePlay).unwrap();
    assert_eq!(destination, runtime);
    assert!(
        custom_install_destination(external.to_str().unwrap(), ImageChoice::GooglePlay).is_none()
    );

    let sdk = Sdk::find(Some(runtime.clone())).unwrap();
    assert!(managed(&sdk));
    let original = Profile::new(base.clone());
    original
        .init(initial_image(&sdk, true, Locale::EnUs).unwrap())
        .unwrap();
    let aosp = image_path(&runtime, ORIGINAL_ID).canonicalize().unwrap();
    assert_eq!(
        original.system_dir(&sdk).unwrap().canonicalize().unwrap(),
        aosp
    );
    let data = base.join("avd/RustEmuDroid.avd/userdata-qemu.img");
    fs::write(&data, b"original profile data").unwrap();

    let mut wizard = Wizard::new(&current, &current);
    wizard.destination = destination;
    wizard.choice = ImageChoice::GooglePlay;
    let play = wizard
        .installed_config(&current, &current, &base, GOOGLE_ID)
        .unwrap();
    assert_eq!(Path::new(&play.sdk), runtime);
    assert_eq!(Path::new(&play.state), base.join("google-play-37"));
    assert_eq!(Path::new(&play.image), image_path(&runtime, GOOGLE_ID));
    assert_eq!(fs::read(data).unwrap(), b"original profile data");
    assert!(!base.join("google-play-37/avd/RustEmuDroid.ini").exists());
}

#[cfg(unix)]
#[test]
fn wizard_does_not_extend_managed_runtime_through_external_images_link() {
    let temp = tempfile::tempdir().unwrap();
    let runtime = temp.path().join("managed");
    let external = temp.path().join("external");
    fs::create_dir_all(&external).unwrap();
    for package in ["emulator", "platform-tools"] {
        fs::create_dir_all(runtime.join(package)).unwrap();
        fs::write(
            runtime.join(package).join(".rustemudroid-package"),
            format!("{package}\n{}\n", "a".repeat(64)),
        )
        .unwrap();
    }
    fs::write(runtime.join(".rustemudroid-install.lock"), []).unwrap();
    std::os::unix::fs::symlink(&external, runtime.join("system-images")).unwrap();
    assert!(
        custom_install_destination(runtime.to_str().unwrap(), ImageChoice::GooglePlay).is_none()
    );
    assert!(fs::read_dir(external).unwrap().next().is_none());
}

#[test]
fn installed_image_uses_the_right_profile_and_preserves_the_existing_avd() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("runtime");
    let base = temp.path().join("state");
    for tool in ["emulator/emulator", "platform-tools/adb"] {
        let file = root.join(format!("{tool}{}", std::env::consts::EXE_SUFFIX));
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, []).unwrap();
    }
    for image in [ORIGINAL_ID, GOOGLE_ID] {
        let folder = image_path(&root, image);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("system.img"), []).unwrap();
    }
    let config = LaunchConfig::load(
        Some(temp.path().join("custom-sdk")),
        base.clone(),
        None,
        &base.join("launcher.json"),
    );
    let mut wizard = Wizard::new(&config, &config);
    wizard.destination = root.clone();
    let original = wizard
        .installed_config(&config, &config, &base, ORIGINAL_ID)
        .unwrap();
    assert_eq!(Path::new(&original.state), base);
    assert_eq!(Path::new(&original.image), image_path(&root, ORIGINAL_ID));
    assert!(!base.exists());
    let sdk = Sdk::find(Some(root.clone())).unwrap();
    Profile::new(base.clone())
        .init(super::super::SystemImage::from_sdk(&sdk, ORIGINAL_ID).unwrap())
        .unwrap();
    assert_eq!(
        Path::new(
            &wizard
                .installed_config(&config, &config, &base, ORIGINAL_ID)
                .unwrap()
                .state
        ),
        base.join("portable-original")
    );
    let config = original;
    let mut wizard = Wizard::new(&config, &config);
    wizard.destination = root.clone();
    assert!(
        wizard
            .installed_config(&config, &config, &base, ORIGINAL_ID)
            .unwrap()
            .image
            .is_empty()
    );
    let fallback = base.join("portable-original");
    Profile::new(fallback.clone())
        .init(super::super::SystemImage::from_sdk(&sdk, ORIGINAL_ID).unwrap())
        .unwrap();
    assert_eq!(
        Path::new(
            &wizard
                .installed_config(&config, &config, &base, ORIGINAL_ID)
                .unwrap()
                .state
        ),
        fallback
    );
    wizard.choice = ImageChoice::GooglePlay;
    let play = wizard
        .installed_config(&config, &config, &base, GOOGLE_ID)
        .unwrap();
    assert_eq!(Path::new(&play.state), base.join("google-play-37"));
    assert_eq!(Path::new(&play.image), image_path(&root, GOOGLE_ID));
    let displaced = base.join("google-play-37/avd/RustEmuDroid.avd/config.ini");
    fs::create_dir_all(displaced.parent().unwrap()).unwrap();
    fs::write(&displaced, "custom data").unwrap();
    assert_eq!(
        Path::new(
            &wizard
                .installed_config(&config, &config, &base, GOOGLE_ID)
                .unwrap()
                .state
        ),
        base.join("portable-google-play")
    );
    assert_eq!(fs::read_to_string(displaced).unwrap(), "custom data");
    let mut changed = config.clone();
    changed.sdk = "new SDK override".into();
    assert!(
        wizard
            .installed_config(&changed, &config, &base, GOOGLE_ID)
            .is_err()
    );
    assert!(
        wizard
            .installed_config(&config, &changed, &base, GOOGLE_ID)
            .is_err()
    );
}

#[test]
fn the_android_11_image_gets_a_profile_of_its_own_next_to_the_others() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("runtime");
    let base = temp.path().join("state");
    // Three images, three pairs of folders, none shared.
    let folders: Vec<PathBuf> = ImageChoice::ALL
        .into_iter()
        .flat_map(|choice| profile_dirs(&base, choice))
        .collect();
    for (i, folder) in folders.iter().enumerate() {
        assert!(!folders[i + 1..].contains(folder), "{}", folder.display());
    }
    assert_eq!(
        profile_dirs(&base, ImageChoice::Android11),
        [base.join("android-11"), base.join("portable-android-11")]
    );
    for tool in ["emulator/emulator", "platform-tools/adb"] {
        let file = root.join(format!("{tool}{}", std::env::consts::EXE_SUFFIX));
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, []).unwrap();
    }
    for image in [GOOGLE_ID, ANDROID11_ID] {
        let folder = image_path(&root, image);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("system.img"), []).unwrap();
    }
    let config = LaunchConfig::load(
        Some(root.clone()),
        base.clone(),
        None,
        &base.join("launcher.json"),
    );
    // The Play profile in use keeps its data.
    let sdk = Sdk::find(Some(root.clone())).unwrap();
    let play = base.join("google-play-37");
    Profile::new(play.clone())
        .init(super::super::SystemImage::from_sdk(&sdk, GOOGLE_ID).unwrap())
        .unwrap();
    let mut wizard = Wizard::new(&config, &config);
    wizard.destination = root.clone();
    wizard.choice = ImageChoice::Android11;
    let android11 = wizard
        .installed_config(&config, &config, &base, ANDROID11_ID)
        .unwrap();
    assert_eq!(Path::new(&android11.state), base.join("android-11"));
    assert_eq!(Path::new(&android11.image), image_path(&root, ANDROID11_ID));
    assert!(
        fs::read_to_string(play.join("avd/RustEmuDroid.ini"))
            .unwrap()
            .contains("target=android-37.0")
    );
    // Once made, the Android 11 profile is used again as it is.
    let made = base.join("android-11");
    Profile::new(made.clone())
        .init(super::super::SystemImage::from_sdk(&sdk, ANDROID11_ID).unwrap())
        .unwrap();
    let again = wizard
        .installed_config(&config, &config, &base, ANDROID11_ID)
        .unwrap();
    assert_eq!(Path::new(&again.state), made);
    assert!(again.image.is_empty());
    assert_eq!(
        crate::android::profile_api_level(&made, None),
        Some(crate::android::OLDER_ANDROID_API)
    );
    // The command line names it too.
    use clap::ValueEnum;
    assert_eq!(
        ImageChoice::from_str("android11", true),
        Ok(ImageChoice::Android11)
    );
}

#[test]
fn the_first_page_offers_android_11_with_its_trade_off_in_three_languages() {
    let ctx = egui::Context::default();
    let root = tempfile::tempdir().unwrap();
    let prefs = root.path().join("launcher.json");
    for locale in Locale::ALL {
        let mut config = LaunchConfig::load(None, root.path().into(), None, &prefs);
        config.locale = locale;
        let brand = ctx.load_texture(
            "brand",
            egui::ColorImage::filled([2, 2], egui::Color32::WHITE),
            Default::default(),
        );
        let mut app = Launcher::new(brand, config, prefs.clone(), false);
        app.open_runtime_setup_for(ImageChoice::Android11);
        let render = |app: &mut Launcher| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(610., 510.),
                    )),
                    ..Default::default()
                },
                |ctx| app.show_runtime_setup(ctx),
            )
        };
        render(&mut app);
        let output = render(&mut app);
        let texts: Vec<String> = output
            .shapes
            .iter()
            .filter_map(|entry| match &entry.shape {
                egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        assert!(
            texts.iter().any(|t| t == android11_title(locale)),
            "{texts:?}"
        );
        let tradeoff = android11_tradeoff(locale);
        assert!(texts.iter().any(|t| t == tradeoff), "{texts:?}");
        for fact in ["2024", "Android 17", "32"] {
            assert!(tradeoff.contains(fact), "{fact}: {tradeoff}");
        }
        assert!(texts.iter().any(|t| t == "Google Play"), "{texts:?}");
    }
    assert_ne!(
        android11_tradeoff(Locale::PtBr),
        android11_tradeoff(Locale::EsEs)
    );
}

#[test]
fn install_terms_require_an_explicit_click_and_remain_usable_in_all_languages() {
    use egui::{Event, Modifiers, PointerButton, Pos2, Rect};
    let ctx = egui::Context::default();
    let root = tempfile::tempdir().unwrap();
    let prefs = root.path().join("launcher.json");
    for (l, terms, accept, install) in [
        (
            Locale::PtBr,
            "Termos do Google",
            "Li e aceito os termos do Google para estes pacotes.",
            "Baixar e instalar",
        ),
        (
            Locale::EnUs,
            "Google license terms",
            "I have read and accept Google's terms for these packages.",
            "Download and install",
        ),
        (
            Locale::EsEs,
            "Condiciones de Google",
            "He leído y acepto las condiciones de Google para estos paquetes.",
            "Descargar e instalar",
        ),
    ] {
        let mut config = LaunchConfig::load(None, root.path().into(), None, &prefs);
        config.locale = l;
        let brand = ctx.load_texture(
            "brand",
            egui::ColorImage::filled([2, 2], egui::Color32::WHITE),
            Default::default(),
        );
        let mut app = Launcher::new(brand, config, prefs.clone(), false);
        app.open_runtime_setup();
        let wizard = app.installer.as_mut().unwrap();
        wizard.phase = Phase::Terms(InstallPlan {
            image: ORIGINAL_ID.into(),
            total_bytes: 3 * 1024 * 1024,
            licenses: vec![crate::runtime_install::LicenseTerms {
                id: "fixture".into(),
                text: "Fixture license for layout and consent testing. ".repeat(200),
            }],
            components: vec![],
        });
        wizard.destination = root.path().join("runtime");
        let bounds = Rect::from_min_size(Pos2::ZERO, egui::vec2(610., 510.));
        let render = |app: &mut Launcher, events| {
            ctx.run(
                egui::RawInput {
                    events,
                    screen_rect: Some(bounds),
                    ..Default::default()
                },
                |ctx| app.show_runtime_setup(ctx),
            )
        };
        render(&mut app, vec![]);
        let output = render(&mut app, vec![]);
        let locate = |s: &str| {
            output
                .shapes
                .iter()
                .find_map(|entry| match &entry.shape {
                    egui::Shape::Text(text) if text.galley.text() == s => {
                        Some(text.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing label {s}"))
        };
        let click = |app: &mut Launcher, p| {
            for pressed in [true, false] {
                render(
                    app,
                    vec![
                        Event::PointerMoved(p),
                        Event::PointerButton {
                            pos: p,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                );
            }
        };
        assert!(bounds.contains(locate(terms)));
        click(&mut app, locate(install));
        assert!(matches!(
            app.installer.as_ref().unwrap().phase,
            Phase::Terms(_)
        ));
        assert!(!app.installer.as_ref().unwrap().accepted);
        click(&mut app, locate(accept));
        assert!(app.installer.as_ref().unwrap().accepted);
        assert!(!root.path().join("runtime").exists() && !prefs.exists());
    }
}

#[test]
fn cancel_download_keeps_the_job_alive_until_worker_cleanup() {
    let root = tempfile::tempdir().unwrap();
    let config = LaunchConfig::load(
        None,
        root.path().into(),
        None,
        &root.path().join("launcher.json"),
    );
    let mut wizard = Wizard::new(&config, &config);
    let (tx, events) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    wizard.phase = Phase::Download {
        events,
        cancel: Arc::clone(&cancel),
        progress: None,
    };
    wizard.cancel();
    wizard.poll();
    assert!(cancel.load(Ordering::Acquire) && wizard.installing());
    tx.send(Message::Finished(Err("cancelled".into()))).unwrap();
    wizard.poll();
    assert!(matches!(wizard.phase, Phase::Choose));
}
