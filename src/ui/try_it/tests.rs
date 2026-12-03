use super::catalog::{
    self, Decision, GuestFacts, InstallReply, Item, Tag, allowed_url, decide, install_reply,
    installed_version, parse, size_label,
};
use super::fetch::{Refusal, copy_verified};
use crate::ui::{Locale, help::tests as help_tests};
use eframe::egui::{self, Pos2, Rect, vec2};
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicBool, AtomicU64};

/// The names of the catalog's games, their engines and the repository,
/// kept as byte length and SHA-256 so this file names none of them. They
/// may appear in package IDs and addresses only.
const CATALOG_NAMES: &[(usize, &str)] = &[
    (
        7,
        "ae307f05efc2985455c015e0f6e5c2c572a5bbf4e6675312ae3314a76d51984a",
    ),
    (
        6,
        "66c62389b8fc648d10d1982e3154571a42e7a0eea43ea18d99e6b2174b2c7ca7",
    ),
    (
        12,
        "c30fd609b81d68806e3c39acac6453ca08beedcb8115f2aaeb55c5115226d71e",
    ),
    (
        6,
        "a10c24921bef33bc8d92ca09ece73aa7d5aea22c514264c90d3083e90ff0f97e",
    ),
    (
        8,
        "e7886603adb46bf8f475ed4abbe45cfd032469b0d7cea2b6398886ba432cdcd5",
    ),
    (
        9,
        "18a3694749792cc4143c12f35849a947492b3328f54640f2fd3e094f85d971a6",
    ),
    (
        23,
        "03d4662eb5358e1b339ee4f0b95972a6eacefb56a23e183e35dd961437b89a9d",
    ),
    (
        12,
        "4bed67f358bb1330f18f844b8f11ccc67e6494b55221a4003238131cc044dff8",
    ),
    (
        16,
        "b838ad74adff856433cee715600417944b115908f07b7017ba1f44d827e048ca",
    ),
    (
        8,
        "6ee7beff4d28c3d4940284791b8218be223312cb11188912e460c0e18fa1cc7b",
    ),
    (
        6,
        "5b7f50a355010c132e9a478998f25f0d094401a9d494fe9535909acef5cce389",
    ),
    (
        5,
        "2a02b2443f7985d89d09001086ae3dcfa6eb0f55c6ef170715d42328e16e6cb8",
    ),
    (
        6,
        "fa0361fe21b3df35e20e3e637bdc64e74f66893a7e7a716dc7ab01d429996960",
    ),
    (
        6,
        "b048ca99c5ca7e8bf9e014c4fd2c87741d9d715c8c0698ebc3dbd53cc11d530b",
    ),
    (
        8,
        "a9635ec52baf2c48a1b2b3e1b346b079650ef896f1017a64a84db5c46d151fb0",
    ),
];

fn names_in(text: &str) -> Vec<String> {
    let mut found = help_tests::denied_in(text);
    for (start, _) in text.char_indices() {
        for &(len, digest) in CATALOG_NAMES {
            let Some(window) = text.get(start..start + len) else {
                continue;
            };
            let hex: String = Sha256::digest(window.as_bytes())
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            if hex == digest && !found.iter().any(|seen| seen == window) {
                found.push(window.to_owned());
            }
        }
    }
    found
}

fn built_in() -> Vec<Item> {
    parse(catalog::BUILT_IN).expect("the built-in table is valid")
}

fn sample() -> serde_json::Value {
    serde_json::json!({
        "version": 1,
        "items": [{
            "id": "sample",
            "package": "org.example.game",
            "version_code": 7,
            "size": 3,
            "sha256": format!("{:x}", Sha256::digest(b"abc")),
            "urls": ["https://f-droid.org/repo/org.example.game_7.apk"],
            "license": "GPL-3.0-only",
            "icon": {
                "url": "https://f-droid.org/repo/org.example.game/en-US/icon_a-b=.png",
                "size": 3,
                "sha256": format!("{:x}", Sha256::digest(b"abc")),
                "license": "GPL-3.0-only"
            },
            "abis": ["x86_64", "arm64-v8a"],
            "tags": ["two-d"],
            "title": {"pt-br": "Jogo", "en-us": "Game", "es-es": "Juego"},
            "about": {"pt-br": "Um jogo", "en-us": "A game", "es-es": "Un juego"}
        }]
    })
}

fn parse_value(value: &serde_json::Value) -> Result<Vec<Item>, String> {
    parse(&value.to_string())
}

#[test]
fn the_built_in_table_is_small_pinned_and_covers_what_there_is_to_try() {
    let items = built_in();
    assert!((4..=7).contains(&items.len()), "{} items", items.len());
    for item in &items {
        assert!(item.size <= catalog::MAX_SIZE);
        assert!(item.urls.iter().all(|url| allowed_url(url)), "{}", item.id);
        assert!(
            item.urls[0].starts_with("https://f-droid.org/repo/"),
            "{}: the current folder first",
            item.id
        );
        // The guest runs 64-bit apps: x86_64, or arm64 through translation.
        assert!(
            item.abis
                .iter()
                .any(|abi| abi == "x86_64" || abi == "arm64-v8a"),
            "{}",
            item.id
        );
    }
    let has = |tag: Tag| items.iter().any(|item| item.tags.contains(&tag));
    for tag in [
        Tag::Vulkan,
        Tag::Gles,
        Tag::ThreeD,
        Tag::TwoD,
        Tag::Gamepad,
        Tag::KeyboardMouse,
        Tag::RemotePlay,
        Tag::ArmTranslation,
    ] {
        assert!(has(tag), "nothing in the table shows {tag:?}");
    }
    assert!(
        items
            .iter()
            .any(|item| item.tags.contains(&Tag::ThreeD) && item.tags.contains(&Tag::Vulkan)),
        "a 3D game drawn with Vulkan"
    );
    let total: u64 = items.iter().map(|item| item.size).sum();
    assert!(total < 600_000_000, "{total} bytes in all");
}

#[test]
fn the_table_describes_its_items_without_their_names() {
    for item in built_in() {
        for locale in Locale::ALL {
            for text in [item.title.get(locale), item.about.get(locale)] {
                assert!(
                    names_in(text).is_empty(),
                    "{}: {:?}",
                    item.id,
                    names_in(text)
                );
            }
        }
    }
}

#[test]
fn a_sample_entry_parses_and_each_broken_rule_is_refused() {
    let items = parse_value(&sample()).unwrap();
    assert_eq!(items[0].package, "org.example.game");
    let broken = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut value = sample();
        change(&mut value);
        parse_value(&value)
    };
    let item = |value: &mut serde_json::Value| value["items"][0].clone();
    for (what, change) in [
        (
            "uppercase hash",
            Box::new(|v: &mut serde_json::Value| {
                let upper = v["items"][0]["sha256"].as_str().unwrap().to_uppercase();
                v["items"][0]["sha256"] = upper.into();
            }) as Box<dyn Fn(&mut serde_json::Value)>,
        ),
        (
            "short hash",
            Box::new(|v: &mut serde_json::Value| v["items"][0]["sha256"] = "abc".into()),
        ),
        (
            "picture of another package",
            Box::new(|v: &mut serde_json::Value| {
                v["items"][0]["icon"]["url"] =
                    "https://f-droid.org/repo/org.other.game/en-US/icon.png".into();
            }),
        ),
        (
            "picture without a license",
            Box::new(|v: &mut serde_json::Value| v["items"][0]["icon"]["license"] = " ".into()),
        ),
        (
            "picture too large",
            Box::new(|v: &mut serde_json::Value| {
                v["items"][0]["icon"]["size"] = (catalog::MAX_PICTURE + 1).into();
            }),
        ),
        (
            "no picture",
            Box::new(|v: &mut serde_json::Value| {
                v["items"][0].as_object_mut().unwrap().remove("icon");
            }),
        ),
        (
            "file of another version",
            Box::new(|v: &mut serde_json::Value| {
                v["items"][0]["urls"] =
                    serde_json::json!(["https://f-droid.org/repo/org.example.game_8.apk"]);
            }),
        ),
        (
            "file of another package",
            Box::new(|v: &mut serde_json::Value| {
                v["items"][0]["urls"] =
                    serde_json::json!(["https://f-droid.org/repo/org.other.game_7.apk"]);
            }),
        ),
        (
            "plain HTTP",
            Box::new(|v: &mut serde_json::Value| {
                v["items"][0]["urls"] =
                    serde_json::json!(["http://f-droid.org/repo/org.example.game_7.apk"]);
            }),
        ),
        (
            "no address",
            Box::new(|v: &mut serde_json::Value| v["items"][0]["urls"] = serde_json::json!([])),
        ),
        (
            "empty size",
            Box::new(|v: &mut serde_json::Value| v["items"][0]["size"] = 0.into()),
        ),
        (
            "huge size",
            Box::new(|v: &mut serde_json::Value| {
                v["items"][0]["size"] = (catalog::MAX_SIZE + 1).into();
            }),
        ),
        (
            "bad package",
            Box::new(|v: &mut serde_json::Value| v["items"][0]["package"] = "game".into()),
        ),
        (
            "unknown ABI",
            Box::new(|v: &mut serde_json::Value| {
                v["items"][0]["abis"] = serde_json::json!(["mips"])
            }),
        ),
        (
            "ARM-only without its tag",
            Box::new(|v: &mut serde_json::Value| {
                v["items"][0]["abis"] = serde_json::json!(["arm64-v8a"])
            }),
        ),
        (
            "ARM tag on an x86_64 APK",
            Box::new(|v: &mut serde_json::Value| {
                v["items"][0]["tags"] = serde_json::json!(["two-d", "arm-translation"]);
            }),
        ),
        (
            "text missing in Spanish",
            Box::new(|v: &mut serde_json::Value| v["items"][0]["title"]["es-es"] = " ".into()),
        ),
        (
            "unknown field",
            Box::new(|v: &mut serde_json::Value| v["items"][0]["install_args"] = "-g".into()),
        ),
        (
            "unknown tag",
            Box::new(|v: &mut serde_json::Value| {
                v["items"][0]["tags"] = serde_json::json!(["fast"])
            }),
        ),
        (
            "other table version",
            Box::new(|v: &mut serde_json::Value| v["version"] = 2.into()),
        ),
        (
            "repeated item",
            Box::new(move |v: &mut serde_json::Value| {
                let copy = item(v);
                v["items"].as_array_mut().unwrap().push(copy);
            }),
        ),
        (
            "too many items",
            Box::new(move |v: &mut serde_json::Value| {
                let copy = item(v);
                let list = v["items"].as_array_mut().unwrap();
                for n in 0..8 {
                    let mut other = copy.clone();
                    other["id"] = format!("item-{n}").into();
                    other["package"] = format!("org.example.game{n}").into();
                    other["urls"] = serde_json::json!([format!(
                        "https://f-droid.org/repo/org.example.game{n}_7.apk"
                    )]);
                    list.push(other);
                }
            }),
        ),
    ] {
        assert!(broken(&*change).is_err(), "{what} was accepted");
    }
}

#[test]
fn downloads_only_use_https_on_the_repository_host() {
    for url in [
        "https://f-droid.org/repo/org.example.game_7.apk",
        "https://f-droid.org/archive/org.example.game_7.apk",
        "https://F-DROID.ORG/repo/org.example.game_7.apk",
    ] {
        assert!(allowed_url(url), "{url}");
    }
    for url in [
        "http://f-droid.org/repo/org.example.game_7.apk",
        "ftp://f-droid.org/repo/org.example.game_7.apk",
        "https://example.com/repo/org.example.game_7.apk",
        "https://mirror.f-droid.org/repo/org.example.game_7.apk",
        "https://f-droid.org.example.com/repo/org.example.game_7.apk",
        "https://example.com/f-droid.org/repo/org.example.game_7.apk",
        "https://f-droid.org@example.com/repo/org.example.game_7.apk",
        "https://user@f-droid.org/repo/org.example.game_7.apk",
        "https://f-droid.org:8443/repo/org.example.game_7.apk",
        "https://f-droid.org/repo/org.example.game_7.apk?mirror=1",
        "https://f-droid.org/repo/org.example.game_7.apk#x",
        "https://f-droid.org/repo/sub/org.example.game_7.apk",
        "https://f-droid.org/repo/../org.example.game_7.apk",
        "https://f-droid.org/other/org.example.game_7.apk",
        "https://f-droid.org/repo/org.example.game_7.zip",
        "https://f-droid.org/repo/.apk",
        "https://f-droid.org/repo/org%2Fexample.apk",
        "https://203.0.113.9/repo/org.example.game_7.apk",
        "not a url",
        "",
    ] {
        assert!(!allowed_url(url), "{url}");
    }
}

fn verify(data: &[u8], size: u64, sha256: &str) -> (Result<(), Refusal>, Vec<u8>) {
    let mut sink = Vec::new();
    let result = copy_verified(
        data,
        &mut sink,
        size,
        sha256,
        &AtomicU64::new(0),
        &AtomicBool::new(false),
    );
    (result, sink)
}

#[test]
fn a_download_is_accepted_only_with_the_pinned_size_and_fingerprint() {
    let good = b"the game".as_slice();
    let hash = format!("{:x}", Sha256::digest(good));
    let size = good.len() as u64;
    let (result, sink) = verify(good, size, &hash);
    assert_eq!(result, Ok(()));
    assert_eq!(sink, good);

    // Same size, other bytes: a swapped or corrupted file.
    let swapped = b"the gamf".as_slice();
    assert!(matches!(
        verify(swapped, size, &hash).0,
        Err(Refusal::WrongHash(_))
    ));
    // Longer: stopped as soon as it passes the pinned size.
    let (result, sink) = verify(b"the game, and more", size, &hash);
    assert_eq!(result, Err(Refusal::TooLarge));
    assert!(sink.len() as u64 <= size + 256 * 1024);
    // Shorter: a cut download.
    assert_eq!(verify(b"the", size, &hash).0, Err(Refusal::WrongSize(3)));
    // Canceled before the first byte.
    let mut sink = Vec::new();
    assert_eq!(
        copy_verified(
            good,
            &mut sink,
            size,
            &hash,
            &AtomicU64::new(0),
            &AtomicBool::new(true),
        ),
        Err(Refusal::Canceled)
    );
    assert!(sink.is_empty());
}

#[test]
fn the_install_decision_follows_the_guest() {
    let items = parse_value(&sample()).unwrap();
    let item = &items[0];
    let guest = |abis: &[&str], installed: Option<u64>| GuestFacts {
        abis: abis.iter().map(|abi| (*abi).to_owned()).collect(),
        installed,
    };
    assert_eq!(
        decide(item, &guest(&["x86_64", "arm64-v8a"], None)),
        Decision::Install
    );
    assert_eq!(
        decide(item, &guest(&["x86_64"], Some(6))),
        Decision::Install
    );
    assert_eq!(decide(item, &guest(&["x86_64"], Some(7))), Decision::Open);
    assert_eq!(decide(item, &guest(&["x86_64"], Some(9))), Decision::Open);
    assert_eq!(
        decide(item, &guest(&["riscv64"], None)),
        Decision::Unsupported
    );

    let mut arm = sample();
    arm["items"][0]["abis"] = serde_json::json!(["arm64-v8a"]);
    arm["items"][0]["tags"] = serde_json::json!(["two-d", "arm-translation"]);
    let arm = &parse_value(&arm).unwrap()[0];
    assert!(arm.arm_only());
    // The image's ARM translation lists arm64-v8a with x86_64.
    assert_eq!(
        decide(arm, &guest(&["x86_64", "arm64-v8a"], None)),
        Decision::Install
    );
    assert_eq!(
        decide(arm, &guest(&["x86_64"], None)),
        Decision::Unsupported
    );
}

#[test]
fn the_guest_answers_are_read() {
    assert_eq!(
        catalog::parse_abis("x86_64,arm64-v8a\r\n"),
        ["x86_64", "arm64-v8a"]
    );
    assert!(catalog::parse_abis("").is_empty());
    let dumpsys = "Packages:\n  Package [org.example.game.extra] (1a2b):\n    versionCode=99 minSdk=24 targetSdk=35\n  Package [org.example.game] (3c4d):\n    userId=10200\n    versionCode=7 minSdk=21 targetSdk=36\n    versionName=1.0\n";
    assert_eq!(installed_version(dumpsys, "org.example.game"), Some(7));
    assert_eq!(
        installed_version(dumpsys, "org.example.game.extra"),
        Some(99)
    );
    assert_eq!(
        installed_version(
            "Unable to find package: org.example.game",
            "org.example.game"
        ),
        None
    );
    assert_eq!(installed_version(dumpsys, "org.example"), None);

    assert_eq!(
        install_reply("Performing Streamed Install\nSuccess"),
        InstallReply::Installed
    );
    assert_eq!(
        install_reply(
            "Failure [INSTALL_FAILED_UPDATE_INCOMPATIBLE: Existing package signatures do not match]"
        ),
        InstallReply::OtherCopy
    );
    assert_eq!(
        install_reply("Failure [INSTALL_FAILED_INSUFFICIENT_STORAGE]"),
        InstallReply::NoSpace
    );
    assert!(matches!(
        install_reply("adb: device offline"),
        InstallReply::Refused(text) if text == "adb: device offline"
    ));
}

#[test]
fn sizes_read_in_each_language() {
    assert_eq!(size_label(9_960_778, Locale::EnUs), "10.0 MB");
    assert_eq!(size_label(9_460_778, Locale::PtBr), "9,5 MB");
    assert_eq!(size_label(165_323_629, Locale::EsEs), "165 MB");
}

/// The text the dialog draws, on a screen tall enough to show it all.
fn dialog_texts(locale: Locale, android: bool) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let ctx = egui::Context::default();
    let mut app = help_tests::app(&ctx, dir.path());
    app.config.locale = locale;
    app.playing = android;
    app.home_ready = android;
    app.open_try_it();
    let mut texts = Vec::new();
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 20000.))),
            ..Default::default()
        };
        // The page without the window: the window's scroll area shows a part of it.
        let output = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let _ = app.try_it_page(ui);
            });
        });
        texts.clear();
        for clipped in &output.shapes {
            help_tests::collect(&clipped.shape, &mut texts);
        }
    }
    // In its window, the dialog stays open until it is closed.
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.))),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.show_try_it(ctx));
    }
    assert!(app.try_it.open);
    assert!(app.try_it.job.is_none());
    texts
}

#[test]
fn the_dialog_draws_in_the_three_languages_without_third_party_names() {
    for android in [false, true] {
        let mut pages = Vec::new();
        for locale in Locale::ALL {
            let texts = dialog_texts(locale, android);
            let all = texts.join("\n");
            assert!(
                names_in(&all).is_empty(),
                "{locale:?}: {:?}",
                names_in(&all)
            );
            // Every item, its size and the list of what to try are on it.
            for item in built_in() {
                assert!(
                    all.contains(item.title.get(locale)),
                    "{locale:?}: {}",
                    item.id
                );
                assert!(
                    all.contains(&size_label(item.size, locale)),
                    "{locale:?}: {}",
                    item.id
                );
            }
            assert!(all.contains(super::title(locale)), "{locale:?}");
            for (name, _) in super::checklist_lines(locale) {
                assert!(all.contains(&name), "{locale:?}: {name}");
            }
            // The privacy note says where the files come from.
            assert!(all.contains(super::privacy(locale)), "{locale:?}");
            let foreign: &[char] = match locale {
                Locale::PtBr => &['ñ', '¿', '¡'],
                Locale::EnUs => &['ç', 'ã', 'õ', 'ñ', '¿', '¡', 'á', 'é', 'í', 'ó', 'ú'],
                Locale::EsEs => &['ç', 'ã', 'õ', 'ê', 'ô'],
            };
            assert!(
                !all.contains(foreign),
                "{locale:?}: {:?}",
                texts.iter().find(|text| text.contains(foreign))
            );
            pages.push(all);
        }
        assert_ne!(pages[0], pages[1]);
        assert_ne!(pages[1], pages[2]);
    }
}

#[test]
fn the_entry_points_and_the_tool_name_no_third_party_software() {
    for locale in Locale::ALL {
        for text in [
            super::entry_label(locale),
            crate::toolbar::Tool::TryIt.label(locale),
        ] {
            assert!(names_in(text).is_empty(), "{text}");
        }
    }
    for (name, source) in [
        ("try_it.rs", include_str!("../try_it.rs")),
        ("try_it/catalog.rs", include_str!("catalog.rs")),
        ("try_it/fetch.rs", include_str!("fetch.rs")),
    ] {
        // Addresses and package IDs are technical identifiers: the host is
        // the only one, in one constant.
        let prose = source.replace(catalog::HOST, "");
        assert!(
            names_in(&prose).is_empty(),
            "{name}: {:?}",
            names_in(&prose)
        );
    }
}

#[test]
fn the_card_texts_read_on_the_card_in_every_look() {
    use crate::ui::{look::Look, theme};
    let card = super::card::seen();
    // The card is dark, as the other dialogs' cards.
    assert!(theme::contrast(card, theme::TEXT) > 12.0);
    for (name, color) in [
        ("title", super::card::TITLE),
        ("body", super::card::BODY),
        ("meta", super::card::META),
        ("done", super::card::DONE),
        ("failed", super::card::FAILED),
    ] {
        let ratio = theme::contrast(color, card);
        assert!(ratio >= 4.5, "{name}: {ratio:.2}");
    }
    // The primary button follows the chosen accent: its text reads on it
    // with each of the six, and the accent as text reads on the card.
    for accent in crate::ui::look::Accent::ALL {
        let palette = theme::Palette::of(Look {
            accent,
            ..Look::default()
        });
        let button = theme::contrast(theme::ACCENT_INK, palette.accent);
        assert!(button >= 4.5, "{accent:?} button: {button:.2}");
        let text = theme::contrast(palette.text, card);
        assert!(text >= 4.5, "{accent:?} text: {text:.2}");
    }
}

#[test]
fn pictures_only_come_from_the_app_folder_of_the_repository() {
    use catalog::allowed_picture_url as allowed;
    let pkg = "org.example.game";
    assert!(allowed(
        "https://f-droid.org/repo/org.example.game/en-US/icon_3px=.png",
        pkg
    ));
    assert!(allowed(
        "https://f-droid.org/repo/org.example.game/pt-BR/featureGraphic.png",
        pkg
    ));
    // The icon the repository took from one of the app's APKs.
    for url in [
        "https://f-droid.org/repo/icons-640/org.example.game.298.png",
        "https://f-droid.org/repo/icons-120/org.example.game.1.png",
    ] {
        assert!(allowed(url, pkg), "{url}");
    }
    for url in [
        "http://f-droid.org/repo/icons-640/org.example.game.298.png",
        "https://f-droid.org.evil.example/repo/icons-640/org.example.game.298.png",
        "https://f-droid.org:8443/repo/icons-640/org.example.game.298.png",
        "https://f-droid.org/repo/icons-640/org.example.game.298.png?x=1",
        "https://f-droid.org/archive/icons-640/org.example.game.298.png",
        "https://f-droid.org/repo/icons-641/org.example.game.298.png",
        "https://f-droid.org/repo/icons/org.example.game.298.png",
        "https://f-droid.org/repo/icons-640/sub/org.example.game.298.png",
        "https://f-droid.org/repo/icons-640/../org.example.game.298.png",
        "https://f-droid.org/repo/icons-640/org.other.game.298.png",
        "https://f-droid.org/repo/icons-640/org.example.gamer.298.png",
        "https://f-droid.org/repo/icons-640/org.example.game.extra.298.png",
        "https://f-droid.org/repo/icons-640/org.example.game.png",
        "https://f-droid.org/repo/icons-640/org.example.game..png",
        "https://f-droid.org/repo/icons-640/org.example.game.29a.png",
        "https://f-droid.org/repo/icons-640/org.example.game_298.png",
        "https://f-droid.org/repo/icons-640/org.example.game.298.svg",
        "https://f-droid.org/repo/icons-640/org.example.game.298.png.png",
        "https://f-droid.org/repo/icons-640/org.example.game.298",
    ] {
        assert!(!allowed(url, pkg), "{url}");
    }
    for url in [
        "http://f-droid.org/repo/org.example.game/en-US/icon.png",
        "https://f-droid.org.evil.example/repo/org.example.game/en-US/icon.png",
        "https://f-droid.org:8443/repo/org.example.game/en-US/icon.png",
        "https://user@f-droid.org/repo/org.example.game/en-US/icon.png",
        "https://f-droid.org/repo/org.example.game/en-US/icon.png?x=1",
        "https://f-droid.org/repo/org.example.game/en-US/icon.png#x",
        "https://f-droid.org/repo/org.example.gamer/en-US/icon.png",
        "https://f-droid.org/repo/org.other.game/en-US/icon.png",
        "https://f-droid.org/repo/org.example.game/icon.png",
        "https://f-droid.org/repo/org.example.game/en-US/sub/icon.png",
        "https://f-droid.org/repo/org.example.game/en-US/../../x.png",
        "https://f-droid.org/repo/org.example.game/en-US/icon.svg",
        "https://f-droid.org/repo/org.example.game/en-US/icon.jpg",
        "https://f-droid.org/archive/org.example.game/en-US/icon.png",
    ] {
        assert!(!allowed(url, pkg), "{url}");
    }
}

/// A small PNG of `width` × `height`, red and opaque.
fn png_of(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer
        .write_image_data(&vec![0xff, 0, 0].repeat((width * height) as usize))
        .unwrap();
    writer.finish().unwrap();
    bytes
}

fn picture_of(bytes: &[u8]) -> catalog::Picture {
    catalog::Picture {
        url: "https://f-droid.org/repo/org.example.game/en-US/icon.png".into(),
        size: bytes.len() as u64,
        sha256: format!("{:x}", Sha256::digest(bytes)),
        license: "CC0-1.0".into(),
    }
}

#[test]
fn a_picture_is_shown_only_when_it_is_the_pinned_file_and_decodes() {
    use super::picture::{cache_path, decode, load, verify};
    let bytes = png_of(4, 3);
    let picture = picture_of(&bytes);
    assert_eq!(verify(&bytes, &picture), Ok(()));
    let mut other = bytes.clone();
    *other.last_mut().unwrap() ^= 1;
    assert!(matches!(
        verify(&other, &picture),
        Err(Refusal::WrongHash(_))
    ));
    assert!(matches!(
        verify(&bytes[1..], &picture),
        Err(Refusal::WrongSize(_))
    ));

    let decoded = decode(&bytes).unwrap();
    assert_eq!(decoded.size, [4, 3]);
    assert_eq!(&decoded.rgba[..4], &[0xff, 0, 0, 0xff]);
    assert!(decode(&png_of(1025, 1)).is_err(), "too wide");
    assert!(decode(b"not a picture").is_err());

    // A cached file that is the pinned one is used without the network.
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(cache_path(folder.path(), &picture), &bytes).unwrap();
    assert_eq!(
        load(&picture, "org.example.game", folder.path()).unwrap(),
        decoded
    );
    // An address outside the app's folder is refused before anything else.
    assert!(load(&picture, "org.other.game", folder.path()).is_err());
}
