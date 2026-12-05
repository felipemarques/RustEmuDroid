use super::{
    InstallReply, Link, answers_for, command, install_reply, launcher_activity, manifest,
    package_of, reason, valid_package,
};
use crate::ui::i18n::Locale;
use std::{io::Write, path::Path};

#[test]
fn every_answer_of_android_gets_its_reason() {
    for (reply, expected) in [
        (
            "Performing Streamed Install\nSuccess",
            InstallReply::Installed,
        ),
        (
            "Failure [INSTALL_FAILED_UPDATE_INCOMPATIBLE: Existing package org.example signatures do not match newer version; ignoring!]",
            InstallReply::OtherCopy,
        ),
        (
            "Failure [INSTALL_FAILED_VERSION_DOWNGRADE: Downgrade detected: Update version code 1 is older than current 2]",
            InstallReply::Downgrade,
        ),
        (
            "Failure [INSTALL_FAILED_INSUFFICIENT_STORAGE]",
            InstallReply::NoSpace,
        ),
        (
            "Failure [INSTALL_FAILED_NO_MATCHING_ABIS: Failed to extract native libraries, res=-113]",
            InstallReply::NoMatchingAbis,
        ),
        (
            "Failure [INSTALL_FAILED_CPU_ABI_INCOMPATIBLE]",
            InstallReply::NoMatchingAbis,
        ),
        (
            "Failure [INSTALL_FAILED_OLDER_SDK: Failed parse during installPackageLI: /data/app/vmdl.tmp/base.apk (at Binary XML file line #7): Requires newer sdk version #36 (current version is #30)]",
            InstallReply::OlderSdk,
        ),
        (
            "Failure [INSTALL_PARSE_FAILED_NOT_APK: Failed to parse /data/app/vmdl.tmp/base.apk]",
            InstallReply::Invalid,
        ),
        (
            "Failure [INSTALL_PARSE_FAILED_NO_CERTIFICATES: Scanning Failed.: No signature found in package of version 2 or newer]",
            InstallReply::Invalid,
        ),
        (
            "Failure [INSTALL_FAILED_INVALID_APK: Split lib_slice was defined multiple times]",
            InstallReply::Invalid,
        ),
    ] {
        assert_eq!(install_reply(reply), expected, "{reply}");
    }
    // Anything else keeps Android's own words.
    assert_eq!(
        install_reply("  adb: device offline \n"),
        InstallReply::Refused("adb: device offline".into())
    );
    // A line that only mentions success is not one.
    assert!(matches!(
        install_reply("Failure [INSTALL_FAILED_ABORTED: Success not reached]"),
        InstallReply::Refused(_)
    ));
}

#[test]
fn the_reasons_are_plain_words_in_three_languages() {
    let answers = [
        InstallReply::OtherCopy,
        InstallReply::Downgrade,
        InstallReply::NoSpace,
        InstallReply::NoMatchingAbis,
        InstallReply::OlderSdk,
        InstallReply::Invalid,
    ];
    assert_eq!(reason(&InstallReply::Installed, Locale::EnUs), None);
    for locale in Locale::ALL {
        let texts: Vec<String> = answers
            .iter()
            .map(|answer| reason(answer, locale).unwrap())
            .collect();
        for (index, text) in texts.iter().enumerate() {
            assert!(!text.contains("INSTALL_"), "{text}");
            assert!(text.ends_with('.'), "{text}");
            assert!(
                texts[..index].iter().all(|other| other != text),
                "repeated: {text}"
            );
        }
        let refused = reason(&InstallReply::Refused("adb: device offline".into()), locale);
        assert!(refused.unwrap().ends_with(" adb: device offline"));
    }
    assert_ne!(
        reason(&InstallReply::OlderSdk, Locale::PtBr),
        reason(&InstallReply::OlderSdk, Locale::EsEs)
    );
    assert_eq!(
        reason(&InstallReply::OlderSdk, Locale::EnUs).unwrap(),
        "This app needs a newer version of Android."
    );
}

#[test]
fn every_call_goes_to_the_serial_of_the_window() {
    let link = Link {
        adb: "adb".into(),
        serial: "emulator-5584".into(),
    };
    let apk = Path::new("C:/APKs/my game.apk");
    let command = command(&link, [apk.as_os_str()]);
    let args: Vec<_> = command.get_args().collect();
    assert_eq!(args[..2], ["-s", "emulator-5584"]);
    assert_eq!(args[2], apk.as_os_str());
}

#[test]
fn the_session_is_recognised_by_its_virtual_device() {
    let avd = Path::new("D:/state/avd/rustemudroid.avd");
    assert!(answers_for("D:/state/avd/rustemudroid.avd\r\nOK", avd));
    assert!(!answers_for("D:/other/avd/rustemudroid.avd\nOK", avd));
    assert!(!answers_for("", avd));
}

#[test]
fn the_launcher_activity_is_read_from_androids_answer() {
    let reply = "priority=0 preferredOrder=0 match=0x108000 specificIndex=-1 isDefault=false\norg.example.game/.MainActivity";
    assert_eq!(
        launcher_activity(reply, "org.example.game"),
        Some("org.example.game/.MainActivity")
    );
    assert_eq!(
        launcher_activity("No activity found", "org.example.game"),
        None
    );
    // Another app whose name starts the same is not this one.
    assert_eq!(
        launcher_activity("org.example.game2/.Main", "org.example.game"),
        None
    );
}

#[test]
fn only_package_names_reach_androids_shell() {
    assert!(valid_package("org.example.game"));
    assert!(valid_package("com.a_b.c2"));
    for bad in [
        "",
        "game",
        "org.example;reboot",
        "org.example game",
        "org.2example",
        "org..example",
        "org.example.$(id)",
    ] {
        assert!(!valid_package(bad), "{bad}");
    }
}

/// A binary manifest whose first element is `element`, with a version code
/// and `package`, as the build tools write it. `raw`: the package attribute
/// carries its string as a raw value, otherwise only as a typed value.
fn binary_manifest(element: &str, package: &str, utf8: bool, raw: bool) -> Vec<u8> {
    let strings = ["versionCode", "package", element, package];
    let mut data = Vec::new();
    let mut offsets = Vec::new();
    for string in strings {
        offsets.push(u32::try_from(data.len()).unwrap());
        if utf8 {
            let length = u8::try_from(string.len()).unwrap();
            data.extend([length, length]);
            data.extend(string.as_bytes());
            data.push(0);
        } else {
            let units: Vec<u16> = string.encode_utf16().collect();
            data.extend(u16::try_from(units.len()).unwrap().to_le_bytes());
            units
                .iter()
                .for_each(|unit| data.extend(unit.to_le_bytes()));
            data.extend([0, 0]);
        }
    }
    while data.len() % 4 != 0 {
        data.push(0);
    }
    let count = u32::try_from(strings.len()).unwrap();
    let strings_start = 28 + 4 * count;
    let pool_size = strings_start + u32::try_from(data.len()).unwrap();
    let mut pool = Vec::new();
    pool.extend(0x0001_u16.to_le_bytes());
    pool.extend(28_u16.to_le_bytes());
    pool.extend(pool_size.to_le_bytes());
    pool.extend(count.to_le_bytes());
    pool.extend(0_u32.to_le_bytes());
    pool.extend((if utf8 { 0x100_u32 } else { 0 }).to_le_bytes());
    pool.extend(strings_start.to_le_bytes());
    pool.extend(0_u32.to_le_bytes());
    offsets
        .iter()
        .for_each(|offset| pool.extend(offset.to_le_bytes()));
    pool.extend(&data);

    let attribute = |name: u32, raw: u32, kind: u8, value: u32| {
        let mut bytes = Vec::new();
        bytes.extend(u32::MAX.to_le_bytes());
        bytes.extend(name.to_le_bytes());
        bytes.extend(raw.to_le_bytes());
        bytes.extend(8_u16.to_le_bytes());
        bytes.push(0);
        bytes.push(kind);
        bytes.extend(value.to_le_bytes());
        bytes
    };
    let mut attributes = attribute(0, u32::MAX, 0x10, 7);
    attributes.extend(if raw {
        attribute(1, 3, 0x03, 3)
    } else {
        attribute(1, u32::MAX, 0x03, 3)
    });
    let size = 16 + 20 + u32::try_from(attributes.len()).unwrap();
    let mut element_chunk = Vec::new();
    element_chunk.extend(0x0102_u16.to_le_bytes());
    element_chunk.extend(16_u16.to_le_bytes());
    element_chunk.extend(size.to_le_bytes());
    element_chunk.extend(1_u32.to_le_bytes());
    element_chunk.extend(u32::MAX.to_le_bytes());
    element_chunk.extend(u32::MAX.to_le_bytes());
    element_chunk.extend(2_u32.to_le_bytes());
    element_chunk.extend(20_u16.to_le_bytes());
    element_chunk.extend(20_u16.to_le_bytes());
    element_chunk.extend(2_u16.to_le_bytes());
    element_chunk.extend([0; 6]);
    element_chunk.extend(attributes);

    let total = 8 + pool.len() + element_chunk.len();
    let mut file = Vec::new();
    file.extend(0x0003_u16.to_le_bytes());
    file.extend(8_u16.to_le_bytes());
    file.extend(u32::try_from(total).unwrap().to_le_bytes());
    file.extend(pool);
    file.extend(element_chunk);
    file
}

#[test]
fn the_package_is_read_from_a_binary_manifest() {
    for utf8 in [true, false] {
        for raw in [true, false] {
            let data = binary_manifest("manifest", "org.example.game", utf8, raw);
            assert_eq!(
                manifest::package_in(&data).as_deref(),
                Some("org.example.game"),
                "utf8 {utf8}, raw {raw}"
            );
        }
    }
    // Another first element, or a name Android would not take: nothing.
    let other = binary_manifest("application", "org.example.game", true, true);
    assert_eq!(manifest::package_in(&other), None);
    let hostile = binary_manifest("manifest", "org.example;reboot", true, true);
    assert_eq!(manifest::package_in(&hostile), None);
}

#[test]
fn a_damaged_manifest_gives_nothing_and_never_panics() {
    let data = binary_manifest("manifest", "org.example.game", false, true);
    for length in 0..data.len() {
        let read = manifest::package_in(&data[..length]);
        assert!(read.is_none() || read.as_deref() == Some("org.example.game"));
    }
    let mut flipped = data.clone();
    for index in 0..flipped.len() {
        let saved = flipped[index];
        for value in [0x00, 0x7f, 0x80, 0xff] {
            flipped[index] = value;
            let _ = manifest::package_in(&flipped);
        }
        flipped[index] = saved;
    }
    assert_eq!(manifest::package_in(b"PK\x03\x04 not a manifest"), None);
    assert_eq!(manifest::package_in(&[]), None);
}

#[test]
fn the_package_of_an_apk_file() {
    let home = Path::new(env!("CARGO_MANIFEST_DIR")).join("android/home/home.apk");
    assert_eq!(package_of(&home).as_deref(), Some("org.rustemudroid.home"));

    let mut file = tempfile::Builder::new().suffix(".apk").tempfile().unwrap();
    {
        let mut zip = zip::ZipWriter::new(file.as_file_mut());
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("AndroidManifest.xml", options).unwrap();
        zip.write_all(&binary_manifest("manifest", "org.example.game", true, true))
            .unwrap();
        zip.start_file("classes.dex", options).unwrap();
        zip.finish().unwrap();
    }
    assert_eq!(package_of(file.path()).as_deref(), Some("org.example.game"));

    let mut text = tempfile::Builder::new().suffix(".apk").tempfile().unwrap();
    text.write_all(b"not an archive").unwrap();
    assert_eq!(package_of(text.path()), None);
    assert_eq!(package_of(Path::new("missing.apk")), None);
}
