use super::*;
use std::{collections::BTreeMap, sync::atomic::AtomicBool};

use avd_config::{Hardware, Screen};
use session::State;

/// Every file under `root` with its bytes, for before/after comparisons.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut pending = vec![root.to_owned()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                pending.push(path);
            } else {
                files.insert(
                    path.strip_prefix(root).unwrap().to_owned(),
                    fs::read(&path).unwrap(),
                );
            }
        }
    }
    files
}

const CONFIG: &str = "AvdId=RustEmuDroid\r\nabi.type=x86_64\r\nhw.cpu.ncore = 4\r\nhw.ramSize=8192\r\nhw.lcd.width=1600\r\nhw.lcd.height=900\r\nhw.lcd.density=320\r\nskin.name=1600x900\r\nimage.sysdir.1=system-images/android-37.0/google_apis_playstore/x86_64/\r\ntag.id=google_apis_playstore\r\nPlayStore.enabled=true\r\n";

/// A profile as `init` leaves it, with a little user data.
fn profile(root: &Path, target: &str) {
    let avd = root.join("avd/RustEmuDroid.avd");
    fs::create_dir_all(&avd).unwrap();
    fs::create_dir_all(root.join("home")).unwrap();
    fs::write(
        root.join("avd/RustEmuDroid.ini"),
        format!("path={}\ntarget={target}\n", avd.display()),
    )
    .unwrap();
    fs::write(avd.join("config.ini"), CONFIG).unwrap();
    fs::write(avd.join("userdata-qemu.img"), b"user data").unwrap();
}

#[test]
fn the_three_profiles_of_an_older_client_are_listed_where_they_are() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path();
    profile(base, "android-35");
    profile(&base.join("google-play-37"), "android-37.0");
    profile(&base.join("android-11"), "android-30");
    // A folder without an Android (an install never finished) is not listed.
    fs::create_dir_all(base.join("portable-google-play/avd")).unwrap();
    fs::write(base.join("launcher.json"), br#"{"state":"x"}"#).unwrap();
    fs::write(base.join("game-profiles.json"), b"{}").unwrap();
    let before = snapshot(base);

    let registry = Registry::open(base, Locale::EnUs).unwrap();
    let listed: Vec<_> = registry
        .instances
        .iter()
        .map(|i| (i.id.as_str(), i.name.as_str(), i.path.as_str()))
        .collect();
    assert_eq!(
        listed,
        [
            ("original", "Original", ""),
            ("google-play", "Android 17", "google-play-37"),
            ("android-11", "Android 11", "android-11"),
        ]
    );
    assert!(
        registry
            .instances
            .iter()
            .all(|i| i.origin == Origin::Profile)
    );
    assert_eq!(
        registry.instances[1].root(base),
        base.join("google-play-37")
    );
    assert_eq!(registry.instances[0].root(base), base);

    // Nothing moved or changed: only the list and its lock were added.
    let mut after = snapshot(base);
    assert!(after.remove(Path::new(FILE)).is_some());
    assert!(after.remove(Path::new(LOCK)).is_some());
    assert_eq!(before, after);

    // Opening again lists nothing twice, and keeps a rename.
    rename(base, "google-play", "Main", Locale::EnUs).unwrap();
    let again = Registry::open(base, Locale::EnUs).unwrap();
    assert_eq!(again.instances.len(), 3);
    assert_eq!(again.get("google-play").unwrap().name, "Main");
    // The Android of each one is read from its own folder.
    assert_eq!(
        avd_config::facts(&again.get("android-11").unwrap().root(base)).api,
        Some(30)
    );
}

#[test]
fn a_profile_chosen_elsewhere_in_settings_is_listed_too() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().join("data");
    let elsewhere = dir.path().join("games");
    profile(&elsewhere, "android-37.0");
    fs::create_dir_all(&base).unwrap();
    let launcher = serde_json::json!({ "state": elsewhere.display().to_string() });
    fs::write(base.join("launcher.json"), launcher.to_string()).unwrap();
    let registry = Registry::open(&base, Locale::PtBr).unwrap();
    assert_eq!(registry.instances.len(), 1);
    assert_eq!(registry.instances[0].name, "Perfil principal");
    assert!(same_folder(&registry.instances[0].root(&base), &elsewhere));
}

#[test]
fn fields_of_a_newer_client_are_kept_and_a_broken_list_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path();
    fs::write(
        base.join(FILE),
        r#"{"instances":[{"id":"a","name":"A","path":"instances/1","color":"red"}],"theme":"x","manager":{"per_row":99}}"#,
    )
    .unwrap();
    let registry = Registry::open(base, Locale::EnUs).unwrap();
    // Read back within the limits the window offers.
    assert_eq!(registry.manager.per_row, ManagerSettings::PER_ROW_LIMIT);
    save_manager(base, &ManagerSettings::default(), Locale::EnUs).unwrap();
    let text = fs::read_to_string(base.join(FILE)).unwrap();
    assert!(text.contains(r#""color": "red""#), "{text}");
    assert!(text.contains(r#""theme": "x""#), "{text}");

    fs::write(base.join(FILE), "{ not json").unwrap();
    assert!(Registry::open(base, Locale::EnUs).is_err());
    // Never replaced by an empty list.
    assert_eq!(fs::read_to_string(base.join(FILE)).unwrap(), "{ not json");
}

#[test]
fn config_ini_gets_only_its_own_keys() {
    let updated = avd_config::set_keys(
        CONFIG,
        &[
            ("hw.cpu.ncore", "2".into()),
            ("hw.ramSize", "3072".into()),
            ("skin.path", "1280x720".into()),
        ],
    );
    assert_eq!(
        updated,
        CONFIG
            .replace("hw.cpu.ncore = 4", "hw.cpu.ncore = 2")
            .replace("hw.ramSize=8192", "hw.ramSize=3072")
            + "skin.path=1280x720\r\n"
    );
    // A file without a final line break, with a key written twice.
    assert_eq!(
        avd_config::set_keys(
            "a=1\nhw.ramSize=1\nhw.ramSize=2",
            &[("hw.ramSize", "4".into())]
        ),
        "a=1\nhw.ramSize=4\n"
    );
    assert_eq!(avd_config::set_keys("", &[("k", "v".into())]), "k=v\n");

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    profile(root, "android-37.0");
    // A profile made for a standalone engine has its own device.
    profile(&root.join("gaming"), "android-37.0");
    let hardware = Hardware {
        cores: 2,
        ram_mb: 3072,
        screen: Screen::new(720, 1280, 240),
    };
    avd_config::write(root, &hardware, Locale::EnUs).unwrap();
    let foreign = |text: &str| -> Vec<String> {
        text.lines()
            .filter(|line| {
                let key = line.split('=').next().unwrap().trim();
                !avd_config::OWNED_KEYS.contains(&key)
            })
            .map(str::to_owned)
            .collect()
    };
    for profile_root in [root.to_owned(), root.join("gaming")] {
        let text =
            fs::read_to_string(profile_root.join("avd/RustEmuDroid.avd/config.ini")).unwrap();
        // Every line that is not one of the owned keys is as it was.
        assert_eq!(foreign(&text), foreign(CONFIG));
        assert!(text.contains("\r\n"));
        assert!(text.contains("hw.initialOrientation=portrait"));
        assert!(text.contains("skin.name=720x1280"));
        assert_eq!(avd_config::read(&profile_root), hardware);
    }
    let facts = avd_config::facts(root);
    assert_eq!(
        (facts.cores, facts.ram_mb, facts.api),
        (Some(2), Some(3072), Some(37))
    );
    assert!(facts.play_store);
    assert_eq!(avd_config::android_label(facts.api), "Android 17");

    // Out of range values are refused before anything is written.
    let config = root.join("avd/RustEmuDroid.avd/config.ini");
    let before = fs::read(&config).unwrap();
    let wrong = Hardware {
        cores: 0,
        ..hardware
    };
    assert!(avd_config::write(root, &wrong, Locale::EnUs).is_err());
    assert_eq!(fs::read(&config).unwrap(), before);
    // An instance without an Android has nothing to write to.
    assert!(avd_config::write(&root.join("none"), &hardware, Locale::EnUs).is_err());
}

#[test]
fn screen_presets_match_the_shapes() {
    use avd_config::Shape;
    assert_eq!(Shape::of(Screen::new(1600, 900, 320)), Shape::Tablet);
    assert_eq!(Shape::of(Screen::new(1080, 1920, 420)), Shape::Phone);
    assert_eq!(Shape::of(Screen::new(2560, 1080, 320)), Shape::Ultrawide);
    assert_eq!(Shape::of(Screen::new(1234, 777, 200)), Shape::Custom);
    assert_eq!(
        cli::parse_screen("1280x720@240"),
        Ok(Screen::new(1280, 720, 240))
    );
    assert!(cli::parse_screen("1280x720").is_err());
    assert_eq!(avd_config::memory(3072), "3 GB");
    assert_eq!(avd_config::memory(3584), "3.5 GB");
}

#[test]
fn names_are_checked() {
    let mut registry = Registry::default();
    registry.instances.push(Instance::new(
        "a".into(),
        "Farm".into(),
        "x".into(),
        Origin::Clean,
    ));
    let l = Locale::EnUs;
    assert!(registry.check_name("  ", None, l).is_err());
    assert!(registry.check_name("farm", None, l).is_err());
    assert_eq!(registry.check_name("farm", Some("a"), l).unwrap(), "farm");
    assert!(
        registry
            .check_name(&"x".repeat(NAME_LIMIT + 1), None, l)
            .is_err()
    );
    assert!(registry.check_name("two\nlines", None, l).is_err());
    assert_eq!(registry.check_name(" Farm 2 ", None, l).unwrap(), "Farm 2");
    assert_eq!(registry.suggested_name(Locale::PtBr), "Instância 2");
    // By id, name in any case, or number in the list.
    assert_eq!(registry.find("FARM").unwrap().id, "a");
    assert_eq!(registry.find("0").unwrap().id, "a");
    assert!(registry.find("1").is_none());
}

/// Holds a profile's session lock as a running Android does.
fn run_android(root: &Path) -> File {
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join("vm-session.lock"))
        .unwrap();
    lock.try_lock().unwrap();
    lock
}

#[test]
fn a_clone_copies_the_android_of_a_stopped_instance_and_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path();
    profile(&base.join("google-play-37"), "android-37.0");
    let avd = base.join("google-play-37").join("avd/RustEmuDroid.avd");
    // Files of the last session and remote play's identity stay behind.
    fs::write(avd.join("hardware-qemu.ini"), b"old").unwrap();
    fs::write(avd.join("multiinstance.lock"), b"").unwrap();
    fs::create_dir_all(avd.join("snapshots/default_boot")).unwrap();
    fs::write(avd.join("snapshots/default_boot/ram.img"), b"ram").unwrap();
    fs::create_dir_all(avd.join("data/misc")).unwrap();
    fs::write(avd.join("data/misc/kept"), b"kept").unwrap();
    fs::create_dir_all(base.join("google-play-37/remote")).unwrap();
    fs::write(base.join("google-play-37/remote/identity.pem"), b"secret").unwrap();
    // A large file that is mostly zeros, as Android's data image.
    let mut image = vec![0u8; 3 << 20];
    image[1 << 20] = 7;
    image[(3 << 20) - 1] = 9;
    fs::write(avd.join("userdata-qemu.img"), &image).unwrap();
    let registry = Registry::open(base, Locale::EnUs).unwrap();
    let source = registry.find("Android 17").unwrap().clone();
    let never = AtomicBool::new(false);
    let copy = |name: &str| {
        create(
            base,
            None,
            name,
            Source::Copy(source.id.clone()),
            Some(Hardware {
                cores: 2,
                ram_mb: 3072,
                screen: Screen::new(1280, 720, 240),
            }),
            Locale::EnUs,
            &never,
            |_, _| {},
        )
    };
    let empty = |dir: &Path| fs::read_dir(dir).map_or(true, |mut d| d.next().is_none());

    // Refused while its Android runs, and nothing is left behind.
    let running = run_android(&source.root(base));
    assert_eq!(session::state(&source.root(base)), State::Running);
    let error = copy("Copy").unwrap_err().to_string();
    assert!(error.contains("Stop it"), "{error}");
    drop(running);
    assert!(empty(&base.join("instances")));
    // Refused while its window is open (this test process stands for it).
    session::announce(&source.root(base), None, false).unwrap();
    assert_eq!(session::state(&source.root(base)), State::Starting);
    assert!(copy("Copy").is_err());
    session::withdraw(&source.root(base));
    assert!(empty(&base.join("instances")));

    let made = copy("Copy").unwrap();
    assert_eq!(
        made.origin,
        Origin::Clone {
            from: "Android 17".into()
        }
    );
    let root = made.root(base);
    assert!(root.starts_with(base.join("instances")));
    let new_avd = root.join("avd").join("RustEmuDroid.avd");
    assert_eq!(fs::read(new_avd.join("userdata-qemu.img")).unwrap(), image);
    assert_eq!(fs::read(new_avd.join("data/misc/kept")).unwrap(), b"kept");
    for gone in ["hardware-qemu.ini", "multiinstance.lock", "snapshots"] {
        assert!(!new_avd.join(gone).exists(), "{gone}");
    }
    assert!(!root.join("remote").exists());
    // Its device entry points at the copy; the source's still at itself.
    let entry = fs::read_to_string(root.join("avd/RustEmuDroid.ini")).unwrap();
    assert!(
        entry.contains(&format!("path={}", new_avd.display())),
        "{entry}"
    );
    assert!(entry.contains("target=android-37.0"));
    let old = fs::read_to_string(base.join("google-play-37/avd/RustEmuDroid.ini")).unwrap();
    assert!(old.contains(&format!("path={}", avd.display())));
    // Its own cores, memory and screen; the source keeps its own.
    assert_eq!(avd_config::read(&root).cores, 2);
    assert_eq!(avd_config::read(&source.root(base)).cores, 4);
    // Blocks of zeros are not written, where the file system allows holes.
    assert!(disk::tree_size(&new_avd.join("userdata-qemu.img")) <= (3 << 20));
    assert_eq!(
        Registry::open(base, Locale::EnUs).unwrap().instances.len(),
        2
    );

    // A copy that is cancelled leaves nothing.
    let cancel = AtomicBool::new(true);
    assert!(
        create(
            base,
            None,
            "Gone",
            Source::Copy(source.id.clone()),
            None,
            Locale::EnUs,
            &cancel,
            |_, _| {}
        )
        .is_err()
    );
    assert_eq!(
        Registry::open(base, Locale::EnUs).unwrap().instances.len(),
        2
    );
    assert_eq!(fs::read_dir(base.join("instances")).unwrap().count(), 1);
}

#[test]
fn delete_is_refused_while_open_and_removes_only_the_instance() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path();
    profile(base, "android-35");
    profile(&base.join("google-play-37"), "android-37.0");
    fs::write(base.join("launcher.json"), b"{}").unwrap();
    fs::write(base.join("boot-1-2.log"), b"log").unwrap();
    fs::create_dir_all(base.join("captures")).unwrap();
    let registry = Registry::open(base, Locale::EnUs).unwrap();
    assert_eq!(registry.instances.len(), 2);

    let running = run_android(base);
    assert!(delete(base, "original", Locale::EnUs).is_err());
    assert!(base.join("avd/RustEmuDroid.ini").is_file());
    drop(running);
    session::announce(base, Some("emulator-5556"), true).unwrap();
    assert_eq!(
        session::client(base).unwrap().serial.as_deref(),
        Some("emulator-5556")
    );
    assert!(delete(base, "original", Locale::EnUs).is_err());
    session::withdraw(base);

    // The profile in the data folder itself: only its own entries go.
    let other = snapshot(&base.join("google-play-37"));
    delete(base, "original", Locale::EnUs).unwrap();
    for gone in ["avd", "home", "boot-1-2.log", "vm-session.lock"] {
        assert!(!base.join(gone).exists(), "{gone}");
    }
    for kept in ["launcher.json", "captures", FILE] {
        assert!(base.join(kept).exists(), "{kept}");
    }
    assert_eq!(snapshot(&base.join("google-play-37")), other);
    // It does not come back, and the other one is still listed.
    let registry = Registry::open(base, Locale::EnUs).unwrap();
    assert_eq!(registry.instances.len(), 1);
    assert_eq!(registry.instances[0].id, "google-play");

    assert!(delete(base, "nope", Locale::EnUs).is_err());
}

#[test]
fn new_instance_folders_are_never_reused() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path();
    let mut registry = Registry::default();
    let first = registry.new_folder(base);
    fs::create_dir_all(base.join("instances/2")).unwrap();
    let second = registry.new_folder(base);
    assert_eq!(first, ("instance-1".into(), "instances/1".into()));
    // Skips a folder that is there already.
    assert_eq!(second, ("instance-3".into(), "instances/3".into()));
}

#[test]
fn disk_usage_counts_only_the_instance() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path();
    profile(base, "android-35");
    profile(&base.join("google-play-37"), "android-37.0");
    fs::write(base.join("launcher.json"), vec![1u8; 300_000]).unwrap();
    let own = disk::usage(base, base);
    let other = disk::usage(&base.join("google-play-37"), base);
    assert!(own > 0 && other > 0);
    // The other profile and launcher.json are not counted with the first.
    assert!(own < 300_000, "{own}");
    assert_eq!(disk::human(14_200_000_000, Locale::PtBr), "14,2 GB");
    assert_eq!(disk::human(14_200_000_000, Locale::EnUs), "14.2 GB");
    assert_eq!(disk::human(950_000, Locale::EnUs), "950.0 kB");
}

#[test]
fn windows_are_arranged_in_a_grid_or_a_cascade() {
    use layout::{Rect, arrange};
    let area = Rect {
        x: 0,
        y: 40,
        width: 1920,
        height: 1000,
    };
    let mut settings = ManagerSettings::default();
    let sizes = [(1080, 680); 4];
    let grid = arrange(area, &sizes, &settings);
    assert_eq!(grid.len(), 4);
    assert_eq!(
        (grid[0].x, grid[0].y, grid[0].width, grid[0].height),
        (0, 40, 640, 500)
    );
    assert_eq!((grid[2].x, grid[2].y), (1280, 40));
    assert_eq!((grid[3].x, grid[3].y), (0, 540));
    settings.per_row = 2;
    settings.fit_screen = false;
    let kept = arrange(area, &sizes, &settings);
    assert_eq!((kept[1].x, kept[1].width), (1080, 1080));
    assert_eq!((kept[2].x, kept[2].y), (0, 720));
    settings.arrangement = Arrangement::Cascade;
    settings.fit_screen = true;
    let cascade = arrange(area, &sizes, &settings);
    assert_eq!(
        (cascade[1].x - cascade[0].x, cascade[1].y - cascade[0].y),
        (36, 36)
    );
    assert_eq!(cascade[0].width, 1152);
    assert!(arrange(area, &[], &settings).is_empty());
}

#[test]
fn requests_reach_the_window_once() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let started = std::time::SystemTime::now() - std::time::Duration::from_secs(1);
    assert!(!session::stop_requested(root, started));
    session::request_stop(root).unwrap();
    assert!(session::stop_requested(root, started));
    assert!(!session::stop_requested(root, started));
    // A request older than the window is dropped, not obeyed.
    session::request_stop(root).unwrap();
    assert!(!session::stop_requested(
        root,
        std::time::SystemTime::now() + std::time::Duration::from_secs(60)
    ));
    // Coming to the front works the same way.
    assert!(!session::focus_requested(root, started));
    session::request_focus(root).unwrap();
    assert!(session::focus_requested(root, started));
    assert!(!session::focus_requested(root, started));
    let place = session::Placement {
        x: 0.5,
        y: 0.,
        width: 0.5,
        height: 0.5,
    };
    session::request_placement(root, place).unwrap();
    assert_eq!(session::take_placement(root), Some(place));
    assert_eq!(session::take_placement(root), None);
    // A marker left by a process that is gone does not count.
    fs::write(root.join(session::CLIENT), r#"{"pid":4294967294}"#).unwrap();
    assert!(session::client(root).is_none());
    assert_eq!(session::state(root), State::Stopped);
}

#[test]
fn the_memory_shown_is_what_the_engine_gave_android_last_time() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    profile(root, "android-37.0");
    let avd = root.join("avd/RustEmuDroid.avd");
    let at = |name: &str, seconds: u64| {
        let file = OpenOptions::new().write(true).open(avd.join(name)).unwrap();
        file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds))
            .unwrap();
    };
    assert_eq!(avd_config::facts(root).memory_mb(), Some(8192));
    // The engine raised the memory at the last start.
    fs::write(avd.join("hardware-qemu.ini"), "hw.ramSize = 4096\n").unwrap();
    at("config.ini", 1_000);
    at("hardware-qemu.ini", 2_000);
    let facts = avd_config::facts(root);
    assert_eq!((facts.ram_mb, facts.memory_mb()), (Some(8192), Some(4096)));
    // Settings changed since: the new setting is what counts.
    at("config.ini", 3_000);
    assert_eq!(avd_config::facts(root).memory_mb(), Some(8192));
}
