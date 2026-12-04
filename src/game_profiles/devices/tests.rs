use std::{collections::BTreeSet, fs};

use super::*;

const LOCALES: [Locale; 3] = [Locale::PtBr, Locale::EnUs, Locale::EsEs];

#[test]
fn the_built_in_presets_parse_completely() {
    let parsed = parse_built_in(BUILT_IN).unwrap();
    assert_eq!(parsed.len(), built_in().len());
    let root: Value = serde_json::from_str(BUILT_IN).unwrap();
    assert_eq!(root["version"].as_u64(), Some(DEVICES_VERSION));
    assert_eq!(parsed.len(), root["devices"].as_array().unwrap().len());
    // Few presets, each complete and consistent with its card.
    assert!((4..=6).contains(&parsed.len()), "{}", parsed.len());
    for device in &parsed {
        assert!(!device.custom);
        for key in RAMDISK_KEYS.iter().chain(&VENDOR_KEYS) {
            assert!(device.property(key).is_some(), "{} {key}", device.id);
        }
        assert!(device.gpu_identity.is_some(), "{}", device.id);
        // No vendor or device ID: drivers would take that vendor's paths.
        let identity = device.gpu_identity.as_ref().unwrap();
        assert_eq!((identity.vendor_id, identity.device_id), (None, None));
        for locale in LOCALES {
            assert!(device.describe(locale).contains(device.label(locale)));
            assert_eq!(device.title(locale), device.label(locale));
        }
        assert_eq!(find(&device.id).as_ref(), Some(device));
        assert_eq!(preset(&device.id), Some(device));
    }
    assert_eq!(find("missing"), None);
}

/// Every preset says what it is good for, in each language.
#[test]
fn every_preset_says_what_it_is_good_for_in_three_languages() {
    for device in built_in() {
        let texts: Vec<&str> = LOCALES
            .iter()
            .map(|&locale| {
                device
                    .good_for(locale)
                    .unwrap_or_else(|| panic!("{}", device.id))
            })
            .collect();
        for text in &texts {
            assert!(
                text.len() >= 20 && text.chars().count() <= MAX_TEXT,
                "{text}"
            );
        }
        // Translated, not copied.
        assert_ne!(texts[0], texts[1], "{}", device.id);
        assert_ne!(texts[1], texts[2], "{}", device.id);
    }
    // No two presets claim the same thing.
    let english: BTreeSet<&str> = built_in()
        .iter()
        .filter_map(|device| device.good_for(Locale::EnUs))
        .collect();
    assert_eq!(english.len(), built_in().len());
}

/// UI texts are generic: none repeats a value games read.
#[test]
fn labels_name_no_brand_or_model() {
    for device in built_in() {
        for locale in LOCALES {
            let texts = [
                device.label(locale).to_lowercase(),
                device.good_for(locale).unwrap().to_lowercase(),
            ];
            for text in texts {
                for (_, value) in &device.properties {
                    assert!(!text.contains(&value.to_lowercase()), "{text} / {value}");
                }
                for family in families() {
                    for word in family.soc_manufacturers.iter().chain(&family.gpu_words) {
                        assert!(!text.contains(&word.to_lowercase()), "{text} / {word}");
                    }
                }
            }
        }
    }
}

/// Each preset's chip maker and graphics card name are of one family, and
/// the presets cover more than one family and a tablet.
#[test]
fn the_presets_are_coherent_and_cover_two_chip_families() {
    let families = families();
    assert!(families.len() >= 2);
    let mut used = BTreeSet::new();
    for device in built_in() {
        assert!(coherent(families, device), "{}", device.id);
        let soc = device.property("ro.soc.manufacturer").unwrap();
        let gpu = &device.gpu_identity.as_ref().unwrap().name;
        let family = families
            .iter()
            .position(|family| {
                family
                    .soc_manufacturers
                    .iter()
                    .any(|known| known.eq_ignore_ascii_case(soc))
            })
            .unwrap_or_else(|| panic!("{}: no family for its chip maker", device.id));
        assert!(
            names_word(gpu, &families[family].gpu_words),
            "{}",
            device.id
        );
        used.insert(family);
        // The board, device and product are code names.
        for key in CODE_NAMES {
            assert!(
                valid_code_name(device.property(key).unwrap()),
                "{} {key}",
                device.id
            );
        }
        // Brand and manufacturer of one maker.
        assert_eq!(
            device.property("ro.product.brand").unwrap().to_lowercase(),
            device
                .property("ro.product.manufacturer")
                .unwrap()
                .to_lowercase(),
            "{}",
            device.id
        );
    }
    assert!(used.len() >= 2, "{used:?}");
    assert!(
        built_in()
            .iter()
            .any(|device| device.label(Locale::EnUs).contains("tablet")),
        "no tablet"
    );
}

#[test]
fn bad_presets_are_refused() {
    let good = serde_json::json!({
        "id": "x",
        "label": {"pt-BR": "a", "en-US": "b", "es-ES": "c"},
        "properties": {
            "ro.product.brand": "b", "ro.product.manufacturer": "m",
            "ro.product.model": "M-1", "ro.product.device": "d", "ro.product.name": "n"
        }
    });
    let list = |device: Value| serde_json::json!({ "devices": [device] }).to_string();
    let parsed = parse_built_in(&list(good.clone())).unwrap();
    assert_eq!(parsed[0].vendor_properties().count(), 0);
    let mut unknown = good.clone();
    unknown["properties"]["ro.hardware"] = "x".into();
    assert!(parse_built_in(&list(unknown)).is_err());
    let mut missing = good.clone();
    missing["properties"]
        .as_object_mut()
        .unwrap()
        .remove("ro.product.model");
    assert!(parse_built_in(&list(missing)).is_err());
    let mut newline = good.clone();
    newline["properties"]["ro.product.model"] = "a\nro.debuggable=1".into();
    assert!(parse_built_in(&list(newline)).is_err());
    let mut id = good.clone();
    id["id"] = "Phone A".into();
    assert!(parse_built_in(&list(id)).is_err());
    let mut label = good.clone();
    label["label"].as_object_mut().unwrap().remove("es-ES");
    assert!(parse_built_in(&list(label)).is_err());
    let mut good_for = good.clone();
    good_for["good_for"] = serde_json::json!({"pt-BR": "a", "en-US": "b"});
    assert!(parse_built_in(&list(good_for)).is_err());
    let twice = serde_json::json!({ "devices": [good.clone(), good] }).to_string();
    assert!(parse_built_in(&twice).is_err());
}

#[test]
fn the_property_files_carry_the_values_and_keep_the_fingerprint() {
    let device = preset("phone-a").unwrap();
    let ramdisk = ramdisk_build_prop(device, "a/b/c:17/X/1:user/release-keys");
    assert!(ramdisk.contains("\nro.build.fingerprint=a/b/c:17/X/1:user/release-keys\n"));
    for key in RAMDISK_KEYS {
        let line = format!("\n{key}={}\n", device.property(key).unwrap());
        assert!(ramdisk.contains(&line), "{line}");
    }
    assert!(!ramdisk.contains("ro.soc."));
    let original = "# vendor\nro.product.board=goldfish_x86_64\nro.board.platform=\nro.soc.model=ranchu\nro.hardware.power=ranchu\n";
    let vendor = vendor_build_prop(original, device);
    assert!(vendor.contains(&format!(
        "\nro.product.board={}\n",
        device.property("ro.product.board").unwrap()
    )));
    assert!(vendor.contains(&format!(
        "\nro.soc.model={}\n",
        device.property("ro.soc.model").unwrap()
    )));
    assert!(vendor.contains("\nro.board.platform=\n"));
    assert!(vendor.contains("\nro.hardware.power=ranchu\n"));
    assert!(vendor.ends_with(&format!(
        "ro.soc.manufacturer={}\n",
        device.property("ro.soc.manufacturer").unwrap()
    )));
    assert!(!vendor.contains("goldfish") && !vendor.contains("ro.soc.model=ranchu"));
}

/// A user's model with every field, in the documented shape.
fn own(id: &str) -> Value {
    serde_json::json!({
        "id": id,
        "label": "My test phone",
        "good_for": "A game I am testing",
        "comment": "made up for the tests",
        "properties": {
            "ro.product.brand": "maker",
            "ro.product.manufacturer": "Maker",
            "ro.product.model": "Phone X 2 (Pro+)",
            "ro.product.device": "phonex",
            "ro.product.name": "phonex_global",
            "ro.product.board": "board-x",
            "ro.soc.manufacturer": "Chips Inc",
            "ro.soc.model": "CX-100"
        },
        "gpu_identity": { "name": "Test GPU 100" }
    })
}

fn file(devices: &[Value]) -> String {
    serde_json::json!({ "version": 1, "devices": devices }).to_string()
}

#[test]
fn a_users_model_is_read_and_marked_as_custom() {
    let custom = Custom::from_text(&file(&[own("my-phone")]), Locale::EnUs);
    assert_eq!(custom.notes, Vec::<Note>::new());
    assert_eq!(custom.devices.len(), 1);
    let device = &custom.devices[0];
    assert!(device.custom);
    assert_eq!(
        device.property("ro.product.model"),
        Some("Phone X 2 (Pro+)")
    );
    assert_eq!(device.ramdisk_properties().count(), 5);
    assert_eq!(device.vendor_properties().count(), 3);
    for (locale, mark) in LOCALES
        .into_iter()
        .zip(["personalizado", "custom", "personalizado"])
    {
        // One label for every language, marked as the user's own.
        assert_eq!(device.title(locale), format!("My test phone · {mark}"));
        assert!(device.describe(locale).ends_with(&device.title(locale)));
        assert_eq!(device.good_for(locale), Some("A game I am testing"));
    }
    // A label per language also works, and the optional parts may be left out.
    let mut short = own("short");
    short["label"] = serde_json::json!({"pt-BR": "Meu", "en-US": "Mine", "es-ES": "Mío"});
    let entry = short.as_object_mut().unwrap();
    entry.remove("good_for");
    entry.remove("comment");
    for key in VENDOR_KEYS {
        entry["properties"].as_object_mut().unwrap().remove(key);
    }
    let custom = Custom::from_text(&file(&[short]), Locale::PtBr);
    assert!(custom.skipped().next().is_none(), "{:?}", custom.notes);
    assert_eq!(custom.devices[0].label(Locale::EsEs), "Mío");
    assert_eq!(custom.devices[0].good_for(Locale::EsEs), None);
    assert_eq!(custom.devices[0].vendor_properties().count(), 0);
}

/// Values that would write lines of their own into a property file, or
/// that Android would not keep, are refused; the rest of the file is read.
#[test]
fn values_that_could_inject_properties_are_refused() {
    let mut attempts: Vec<(&str, Value)> = vec![
        ("ro.product.model", "X\nro.debuggable=1".into()),
        ("ro.product.model", "X\rro.secure=0".into()),
        ("ro.product.model", "X\u{2028}ro.secure=0".into()),
        ("ro.product.model", "X=1".into()),
        ("ro.product.model", "X # note".into()),
        ("ro.product.model", "X\\".into()),
        ("ro.product.model", "X\u{0}Y".into()),
        ("ro.product.model", "X\tY".into()),
        ("ro.product.model", "Télé".into()),
        ("ro.product.model", "X＝1".into()),
        ("ro.product.model", "$(reboot)".into()),
        ("ro.product.model", "X;Y".into()),
        ("ro.product.model", "'X'".into()),
        ("ro.product.model", " X".into()),
        ("ro.product.model", "X ".into()),
        ("ro.product.model", "".into()),
        ("ro.product.model", "X".repeat(MAX_VALUE + 1).into()),
        ("ro.product.model", 7.into()),
        ("ro.product.model", Value::Null),
        ("ro.product.device", "two words".into()),
        ("ro.product.name", "two words".into()),
        ("ro.product.board", "two words".into()),
        ("ro.soc.model", "X\nro.adb.secure=0".into()),
    ];
    let longest = "X".repeat(MAX_VALUE);
    attempts.push(("ro.product.brand", Value::from(longest.as_str())));
    let mut models = Vec::new();
    for (index, (key, value)) in attempts.iter().enumerate() {
        let mut model = own(&format!("bad-{index}"));
        model["properties"][key] = value.clone();
        models.push(model);
    }
    // Properties a model may not set, also hidden in a key.
    for key in [
        "ro.debuggable",
        "ro.secure",
        "persist.sys.usb.config",
        "ro.product.model\nro.debuggable",
        "ro.build.fingerprint",
    ] {
        let mut model = own(&format!("bad-{}", models.len()));
        model["properties"][key] = "1".into();
        models.push(model);
    }
    // A graphics card name with a line break, and vendor or device IDs.
    for identity in [
        serde_json::json!({"name": "GPU\nro.debuggable=1"}),
        serde_json::json!({"name": "GPU", "vendor_id": "0x1234"}),
        serde_json::json!({"name": "GPU", "device_id": 1}),
        serde_json::json!({"name": ""}),
        serde_json::json!("GPU"),
    ] {
        let mut model = own(&format!("bad-{}", models.len()));
        model["gpu_identity"] = identity;
        models.push(model);
    }
    let longest = format!("bad-{}", attempts.len() - 1);
    let mut accepted = Vec::new();
    for model in models {
        let id = model["id"].as_str().unwrap().to_owned();
        let custom = Custom::from_text(&file(&[model, own("fine")]), Locale::EnUs);
        let ids: Vec<&str> = custom.devices.iter().map(|d| d.id.as_str()).collect();
        if id == longest {
            // The longest value Android keeps is accepted.
            assert_eq!(ids, [id.as_str(), "fine"]);
            assert_eq!(custom.notes, Vec::new());
        } else {
            // The rest of the file is still read.
            assert_eq!(ids, ["fine"], "{id}");
            assert_eq!(custom.skipped().count(), 1, "{id}: {:#?}", custom.notes);
        }
        for note in custom.skipped() {
            assert!(note.text.ends_with("; skipped"), "{}", note.text);
            // A note is one line, whatever the file held.
            assert!(
                !note.text.contains(['\n', '\r', '\u{0}']),
                "{:?}",
                note.text
            );
        }
        accepted.extend(custom.devices);
    }
    // Every line written for the accepted models is a plain key=value.
    for device in &accepted {
        let text = ramdisk_build_prop(device, "fp");
        assert_eq!(text.lines().count(), 3 + RAMDISK_KEYS.len());
        let vendor = vendor_build_prop("ro.soc.model=ranchu\n", device);
        assert_eq!(vendor.lines().count(), 1 + 1 + 2);
        for line in text.lines().chain(vendor.lines()) {
            assert!(
                line.starts_with('#') || line.matches('=').count() == 1,
                "{line}"
            );
        }
    }
}

/// Even a model built without the checks cannot put a bad value into a
/// property file.
#[test]
fn the_property_files_take_only_checked_values() {
    let mut device = Custom::from_text(&file(&[own("checked")]), Locale::EnUs)
        .devices
        .remove(0);
    device.properties[2].1 = "X\nro.debuggable=1".into();
    device.properties[6].1 = "S=1".into();
    device.id = "bad id\nro.secure=0".into();
    let ramdisk = ramdisk_build_prop(&device, "fp");
    assert!(!ramdisk.contains("ro.debuggable") && !ramdisk.contains("ro.secure"));
    assert!(!ramdisk.contains("ro.product.model"));
    let vendor = vendor_build_prop("ro.soc.manufacturer=old\n", &device);
    assert!(!vendor.contains("S=1") && vendor.contains("ro.soc.manufacturer=old"));
}

#[test]
fn a_built_in_id_or_a_repeated_one_is_refused_with_a_reason() {
    let first = own("mine");
    let mut second = own("mine");
    second["label"] = "Second".into();
    for locale in LOCALES {
        let custom = Custom::from_text(
            &file(&[own("phone-a"), first.clone(), second.clone()]),
            locale,
        );
        assert_eq!(custom.devices.len(), 1);
        assert_eq!(custom.devices[0].label(locale), "My test phone");
        let notes: Vec<&str> = custom.skipped().map(|note| note.text.as_str()).collect();
        assert_eq!(notes.len(), 2, "{notes:?}");
        assert!(notes[0].starts_with(&format!(
            "{} 1 (`phone-a`): `phone-a` ",
            locale.pick("modelo", "model", "modelo")
        )));
        assert!(notes[0].contains(locale.pick("embutido", "built-in", "integrado")));
        assert!(
            notes[1].contains("`mine`")
                && notes[1].contains(locale.pick("primeiro", "first", "primero"))
        );
    }
    // The built-in model stays what it was.
    assert!(!find("phone-a").unwrap().custom);
}

#[test]
fn a_chip_maker_and_a_graphics_card_of_different_families_is_a_warning() {
    let families = families();
    let soc = &families[0].soc_manufacturers[0];
    let other = families
        .iter()
        .find(|family| !names_word(&family.gpu_words[0], &families[0].gpu_words))
        .unwrap();
    let mut odd = own("odd");
    odd["properties"]["ro.soc.manufacturer"] = soc.as_str().into();
    odd["gpu_identity"]["name"] = format!("{} 100", other.gpu_words[0]).into();
    let mut matching = own("matching");
    matching["properties"]["ro.soc.manufacturer"] = soc.to_uppercase().into();
    matching["gpu_identity"]["name"] = format!("{} 100", families[0].gpu_words[0]).into();
    let mut no_card = own("no-card");
    no_card.as_object_mut().unwrap().remove("gpu_identity");
    let mut typo = own("typo");
    typo["gpu_identiti"] = serde_json::json!({"name": "x"});
    // Unknown makers and names are not judged.
    let unknown = own("unknown");
    let custom = Custom::from_text(
        &file(&[odd, matching, no_card, typo, unknown]),
        Locale::EnUs,
    );
    // Warnings never skip a model.
    assert_eq!(custom.devices.len(), 5);
    assert!(custom.skipped().next().is_none());
    let notes: Vec<&str> = custom.notes.iter().map(|note| note.text.as_str()).collect();
    assert_eq!(notes.len(), 3, "{notes:?}");
    assert!(notes[0].starts_with("model 1 (`odd`): warning: the chip maker"));
    assert!(notes[0].contains(soc.as_str()));
    assert!(notes[1].starts_with("model 3 (`no-card`): warning: without `gpu_identity`"));
    assert!(notes[2].starts_with("model 4 (`typo`): warning: `gpu_identiti`: unknown key"));
}

#[test]
fn a_broken_file_never_stops_anything() {
    let dir = tempfile::tempdir().unwrap();
    // No file: nothing to say.
    assert_eq!(Custom::read(dir.path(), Locale::EnUs), Custom::default());
    let path = dir.path().join(USER_FILE);
    for (text, note) in [
        ("{", "EOF"),
        ("[]", "the \"devices\" list is missing"),
        (r#"{"devices": {}}"#, "the \"devices\" list is missing"),
        (r#"{"devices": [1]}"#, "model 1: is not an object; skipped"),
        (
            r#"{"devices": [{"id": "x"}]}"#,
            "model 1 (`x`): the `label` is missing",
        ),
    ] {
        fs::write(&path, text).unwrap();
        let custom = Custom::read(dir.path(), Locale::EnUs);
        assert!(custom.devices.is_empty());
        assert_eq!(custom.file.as_deref(), Some(path.as_path()));
        assert_eq!(custom.notes.len(), 1, "{text}: {:?}", custom.notes);
        let first = &custom.notes[0];
        assert!(first.skipped);
        assert!(
            first.text.starts_with(&path.display().to_string()),
            "{}",
            first.text
        );
        assert!(first.text.contains(note), "{text}: {}", first.text);
    }
    // Too large: not read at all.
    fs::write(&path, " ".repeat(MAX_FILE as usize + 1)).unwrap();
    let custom = Custom::read(dir.path(), Locale::EnUs);
    assert!(custom.devices.is_empty() && custom.notes[0].text.contains("bytes"));
    // A newer version is read for what this client knows.
    fs::write(
        &path,
        serde_json::json!({"version": 9, "devices": [own("later")], "extra": 1}).to_string(),
    )
    .unwrap();
    let custom = Custom::read(dir.path(), Locale::EnUs);
    assert_eq!(custom.devices.len(), 1);
    assert_eq!(custom.notes.len(), 2, "{:?}", custom.notes);
    assert!(custom.skipped().next().is_none());
}

#[test]
fn only_the_first_models_of_a_long_file_are_read() {
    let models: Vec<Value> = (0..MAX_CUSTOM + 5)
        .map(|index| own(&format!("model-{index}")))
        .collect();
    let custom = Custom::from_text(&file(&models), Locale::EnUs);
    assert_eq!(custom.devices.len(), MAX_CUSTOM);
    assert_eq!(custom.skipped().count(), 1);
    let (report, problems) = check_text(&file(&models), Locale::EnUs);
    assert_eq!(problems, 1);
    assert!(report.contains("more than 32 models"));
}

/// The models in use come from the built-in list and the user's file; the
/// client's lists show the user's marked as custom.
#[test]
fn the_users_models_join_the_built_in_ones() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join(USER_FILE),
        file(&[own("joined-test-model"), own("phone-c")]),
    )
    .unwrap();
    let custom = load_user(dir.path(), Locale::EnUs);
    assert_eq!(custom.devices.len(), 1);
    let found = find("joined-test-model").unwrap();
    assert!(found.custom);
    assert!(all().iter().any(|device| device.id == "joined-test-model"));
    assert!(!find("phone-c").unwrap().custom);
    let listing = listing(Locale::EnUs);
    assert!(listing.contains("joined-test-model\tMy test phone · custom\tA game I am testing\n"));
    assert!(listing.contains("Your own models read from"));
    assert!(listing.contains("`phone-c` is already a built-in model"));
    for device in built_in() {
        let line = format!(
            "{}\t{}\t{}\n",
            device.id,
            device.label(Locale::EnUs),
            device.good_for(Locale::EnUs).unwrap()
        );
        assert!(listing.contains(&line), "{line}");
    }
}

#[test]
fn the_check_counts_skipped_models_but_not_warnings() {
    let mut odd = own("warned");
    odd.as_object_mut().unwrap().remove("gpu_identity");
    let mut bad = own("refused");
    bad["properties"]["ro.product.model"] = "a\nb".into();
    for locale in LOCALES {
        let (report, problems) = check_text(&file(&[odd.clone(), bad.clone()]), locale);
        assert_eq!(problems, 1, "{report}");
        assert!(report.contains("  warned\tMy test phone · "));
        assert!(report.contains("'\\n'"), "{report}");
    }
    let (report, problems) = check_text("{}", Locale::EnUs);
    assert_eq!(problems, 1);
    assert!(report.contains("no valid model"));
}
