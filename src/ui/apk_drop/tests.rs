use super::{Android, ApkDrop, Kind, Outcome, State, kind};
use crate::ui::i18n::Locale;
use eframe::egui;
use std::path::{Path, PathBuf};

const L: Locale = Locale::EnUs;

#[test]
fn only_apk_files_are_installed_and_bundles_get_their_own_message() {
    for (name, expected) in [
        ("game.apk", Kind::Apk),
        ("GAME.APK", Kind::Apk),
        ("my game v1.2.Apk", Kind::Apk),
        ("C:/Downloads/jogo ação.apk", Kind::Apk),
        ("game.xapk", Kind::Bundle),
        ("game.apks", Kind::Bundle),
        ("game.APKM", Kind::Bundle),
        ("game.zip", Kind::Other),
        ("game.apk.zip", Kind::Other),
        ("apk", Kind::Other),
        ("game", Kind::Other),
        (".apk", Kind::Other),
        ("notes.txt", Kind::Other),
    ] {
        assert_eq!(kind(Path::new(name)), expected, "{name}");
    }
}

fn paths(names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(PathBuf::from).collect()
}

#[test]
fn a_drop_lists_every_file_and_queues_the_apks() {
    let mut drop = ApkDrop::default();
    let added = drop.add(paths(&["a.apk", "b.xapk", "c.txt", "d.APK"]), L);
    assert_eq!(added, 2);
    let states: Vec<&State> = drop.entries.iter().map(|entry| &entry.state).collect();
    assert_eq!(states[0], &State::Waiting);
    assert_eq!(states[1], &State::Failed(super::text::bundle(L).to_owned()));
    assert_eq!(
        states[2],
        &State::Failed(super::text::only_apk(L).to_owned())
    );
    assert_eq!(states[3], &State::Waiting);
    assert_eq!(drop.entries[0].name, "a.apk");
    assert!(drop.busy());
    // Nothing to install: nothing waits.
    let mut other = ApkDrop::default();
    assert_eq!(other.add(paths(&["photo.png"]), L), 0);
    assert!(!other.busy());
}

#[test]
fn apks_wait_until_android_is_ready_then_install_one_after_another() {
    let mut drop = ApkDrop::default();
    drop.add(paths(&["first.apk", "second.apk"]), L);
    // Android is starting: nothing is installed yet, nothing is given up.
    for _ in 0..3 {
        assert_eq!(drop.next(Android::Starting, L), None);
    }
    assert!(
        drop.entries
            .iter()
            .all(|entry| entry.state == State::Waiting)
    );
    // Ready: the first one, in the order dropped.
    let (index, path) = drop.next(Android::Ready, L).unwrap();
    assert_eq!((index, path), (0, PathBuf::from("first.apk")));
    assert_eq!(drop.entries[0].state, State::Installing);
    let (_tx, rx) = std::sync::mpsc::channel();
    drop.started(index, rx);
    // One at a time: the second waits for the first.
    assert_eq!(drop.next(Android::Ready, L), None);
    // A file dropped meanwhile joins the same list, after the others.
    drop.add(paths(&["third.apk"]), L);
    assert_eq!(drop.entries.len(), 3);
    drop.running = None;
    drop.finish(
        0,
        &Outcome::Installed {
            package: Some("org.example.first".into()),
        },
        L,
    );
    assert_eq!(
        drop.entries[0].state,
        State::Installed {
            package: Some("org.example.first".into())
        }
    );
    assert_eq!(drop.next(Android::Ready, L).unwrap().0, 1);
    drop.finish(1, &Outcome::Failed("refused".into()), L);
    assert_eq!(drop.next(Android::Ready, L).unwrap().0, 2);
    drop.finish(2, &Outcome::Installed { package: None }, L);
    assert_eq!(drop.next(Android::Ready, L), None);
    assert!(!drop.busy());
    // The next drop starts a new list.
    drop.add(paths(&["fourth.apk"]), L);
    assert_eq!(drop.entries.len(), 1);
}

#[test]
fn android_turned_off_gives_up_what_waits() {
    let mut drop = ApkDrop::default();
    drop.add(paths(&["a.apk", "b.apk"]), L);
    assert_eq!(drop.next(Android::Off, L), None);
    assert!(!drop.busy());
    for entry in &drop.entries {
        assert_eq!(
            entry.state,
            State::Failed(super::text::android_off(L).to_owned())
        );
    }
}

#[test]
fn the_worker_answers_become_plain_states() {
    let mut drop = ApkDrop::default();
    drop.add(paths(&["old.apk", "gone.apk"]), L);
    drop.finish(
        0,
        &Outcome::ThirtyTwoBit {
            abis: vec!["armeabi-v7a".into()],
        },
        L,
    );
    let State::Failed(message) = &drop.entries[0].state else {
        panic!("{:?}", drop.entries[0].state);
    };
    assert!(message.contains("32-bit") && message.contains("armeabi-v7a"));
    // A worker that ended without an answer.
    drop.finish(1, &Outcome::Failed(String::new()), L);
    assert_eq!(
        drop.entries[1].state,
        State::Failed(super::text::interrupted(L).to_owned())
    );
}

#[test]
fn closing_the_notice_gives_up_the_queue_but_not_the_install_in_progress() {
    let mut drop = ApkDrop::default();
    drop.add(paths(&["a.apk", "b.apk"]), L);
    let (index, _) = drop.next(Android::Ready, L).unwrap();
    let (_tx, rx) = std::sync::mpsc::channel();
    drop.started(index, rx);
    drop.dismiss();
    assert_eq!(drop.entries.len(), 1);
    assert_eq!(drop.entries[0].state, State::Installing);
    assert!(drop.queue.is_empty());
}

#[test]
fn every_text_exists_in_three_languages() {
    use super::text;
    let texts: [fn(Locale) -> &'static str; 19] = [
        text::drop_to_install,
        text::cannot_install,
        text::installs_here,
        text::installs_when_ready,
        text::starts_android,
        text::only_apk,
        text::bundle,
        text::title,
        text::close,
        text::queued,
        text::waiting_android,
        text::installing,
        text::installed,
        text::open,
        text::opening,
        text::opened,
        text::android_off,
        text::unreadable,
        text::interrupted,
    ];
    for text in texts {
        let [pt, en, es] = Locale::ALL.map(text);
        assert!(!pt.is_empty() && !en.is_empty() && !es.is_empty());
        assert_ne!(en, pt);
        assert_ne!(en, es);
    }
    assert_eq!(text::drop_to_install(Locale::PtBr), "Solte para instalar");
    assert_eq!(text::drop_to_install(Locale::EnUs), "Drop to install");
    assert_eq!(text::drop_to_install(Locale::EsEs), "Suelta para instalar");
}

#[test]
fn the_sources_name_no_third_party_software() {
    for (name, source) in [
        ("apk_drop.rs", include_str!("../apk_drop.rs")),
        ("apk_install.rs", include_str!("../apk_install.rs")),
        (
            "apk_install/manifest.rs",
            include_str!("../apk_install/manifest.rs"),
        ),
    ] {
        let found = crate::ui::help::tests::denied_in(source);
        assert!(found.is_empty(), "{name}: {found:?}");
    }
}

/// One frame of the window with `input`, returning the texts drawn.
fn frame(app: &mut crate::ui::Launcher, ctx: &egui::Context, input: egui::RawInput) -> Vec<String> {
    let output = ctx.run(input, |ctx| app.apk_drop_frame(ctx));
    let mut texts = Vec::new();
    for clipped in &output.shapes {
        crate::ui::help::tests::collect(&clipped.shape, &mut texts);
    }
    texts
}

fn input() -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1000., 700.),
        )),
        ..Default::default()
    }
}

#[test]
fn files_dragged_over_the_window_show_what_a_drop_does() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = egui::Context::default();
    let mut app = crate::ui::help::tests::app(&ctx, dir.path());
    app.config.locale = L;
    for (file, title, detail) in [
        (
            "game.apk",
            "Drop to install",
            super::text::starts_android(L),
        ),
        (
            "game.xapk",
            "This file cannot be installed",
            super::text::bundle(L),
        ),
        (
            "photo.png",
            "This file cannot be installed",
            super::text::only_apk(L),
        ),
    ] {
        let mut raw = input();
        raw.hovered_files.push(egui::HoveredFile {
            path: Some(file.into()),
            ..Default::default()
        });
        let texts = frame(&mut app, &ctx, raw);
        assert!(texts.iter().any(|text| text == title), "{file}: {texts:?}");
        assert!(texts.iter().any(|text| text == detail), "{file}: {texts:?}");
    }
    // Once the files leave, the layer goes.
    let texts = frame(&mut app, &ctx, input());
    assert!(!texts.iter().any(|text| text == "Drop to install"));
}

#[test]
fn a_drop_while_android_starts_waits_and_targets_this_windows_serial() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = egui::Context::default();
    let mut app = crate::ui::help::tests::app(&ctx, dir.path());
    app.config.locale = L;
    // Android is on its way: the drop must not start another one.
    app.play = true;
    let mut raw = input();
    for file in ["one.apk", "two.apk", "notes.txt"] {
        raw.dropped_files.push(egui::DroppedFile {
            path: Some(dir.path().join(file)),
            ..Default::default()
        });
    }
    frame(&mut app, &ctx, raw);
    // A new area shows from its second frame.
    let texts = frame(&mut app, &ctx, input());
    assert!(app.task.is_none());
    assert_eq!(app.apk_drop.entries.len(), 3);
    assert_eq!(app.apk_drop.queue.len(), 2);
    assert!(
        texts
            .iter()
            .any(|text| text == super::text::waiting_android(L)),
        "{texts:?}"
    );
    assert!(texts.iter().any(|text| text == super::text::only_apk(L)));
    assert!(texts.iter().any(|text| text == "1/3  one.apk"), "{texts:?}");

    // The window's Android on console port 5584: the APKs go to its serial
    // and are checked against its virtual device.
    let avd = dir.path().join("avd").join("rustemudroid.avd");
    app.controls = Some(crate::controls::Controls::new(
        dir.path().join("no-adb.exe"),
        5584,
        avd.clone(),
    ));
    let (link, target_avd) = app.drop_target().unwrap();
    assert_eq!(link.serial, "emulator-5584");
    assert_eq!(link.adb, dir.path().join("no-adb.exe"));
    assert_eq!(target_avd, avd);
    assert_eq!(app.android_for_drop(), Android::Starting);
    app.playing = true;
    app.home_ready = true;
    assert_eq!(app.android_for_drop(), Android::Ready);
    // The first file does not exist: the worker says so without calling ADB.
    frame(&mut app, &ctx, input());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while app.apk_drop.entries[0].state == State::Installing {
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(20));
        frame(&mut app, &ctx, input());
    }
    assert_eq!(
        app.apk_drop.entries[0].state,
        State::Failed(super::text::unreadable(L).to_owned())
    );
    // Android stops: what still waits is given up.
    app.playing = false;
    app.home_ready = false;
    app.play = false;
    while app.apk_drop.busy() {
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(20));
        frame(&mut app, &ctx, input());
    }
    assert!(
        app.apk_drop
            .entries
            .iter()
            .all(|entry| matches!(entry.state, State::Failed(_)))
    );
}
