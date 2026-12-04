//! The profile file's JSON Schema (`schema.json`) and the device models'
//! (`devices.schema.json`) against the built-in files, the examples in the
//! documentation and the client's own parsers.
//!
//! The validator covers the schema keywords the two schemas use. Patterns are
//! checked by the predicates in [`PATTERNS`]; a pattern without one fails the
//! tests, so the schema and the checks cannot drift apart.

use std::collections::BTreeSet;

use serde_json::Value;

use super::*;

const SCHEMA: &str = include_str!("schema.json");
const DEVICES_SCHEMA: &str = include_str!("devices.schema.json");
const DEVICES: &str = include_str!("devices.json");
const DOCS: [(&str, &str); 3] = [
    (
        "docs/game-profiles.md",
        include_str!("../../docs/game-profiles.md"),
    ),
    (
        "docs/game-profiles.pt-BR.md",
        include_str!("../../docs/game-profiles.pt-BR.md"),
    ),
    (
        "docs/game-profiles.es-ES.md",
        include_str!("../../docs/game-profiles.es-ES.md"),
    ),
];

type Check = fn(&str) -> bool;

/// Every `pattern` of the schema and the check that stands for it.
const PATTERNS: [(&str, Check); 10] = [
    (
        r"^[A-Za-z][A-Za-z0-9_]*(\.[A-Za-z][A-Za-z0-9_]*)+$",
        valid_package,
    ),
    (r"^[A-Za-z0-9_.]{1,64}$", valid_name),
    (r#"^[^'"\\`$]*$"#, |text| {
        !text.contains(['\'', '"', '\\', '`', '$'])
    }),
    (r"^[a-z0-9_-]{1,32}$", valid_switch),
    (r"^[ -~]*[!-~][ -~]*$", |text| {
        text.chars().all(|c| c == ' ' || c.is_ascii_graphic())
            && text.chars().any(|c| c.is_ascii_graphic())
    }),
    (r"^[a-z0-9-]{1,32}$", devices::valid_id),
    (
        r"^[A-Za-z0-9_.()+-]([A-Za-z0-9_.()+ -]*[A-Za-z0-9_.()+-])?$",
        devices::valid_value,
    ),
    (r"^[A-Za-z0-9_.()+-]+$", devices::valid_code_name),
    (
        r"^[^\u0000-\u001f\u007f-\u009f]*[^\s\u0000-\u001f\u007f-\u009f][^\u0000-\u001f\u007f-\u009f]*$",
        devices::valid_text,
    ),
    (r"^0[xX][0-9A-Fa-f]{1,8}$", |text| {
        let digits = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X"));
        digits
            .is_some_and(|d| (1..=8).contains(&d.len()) && d.chars().all(|c| c.is_ascii_hexdigit()))
    }),
];

fn schema() -> Value {
    serde_json::from_str(SCHEMA).unwrap()
}

fn devices_schema() -> Value {
    serde_json::from_str(DEVICES_SCHEMA).unwrap()
}

/// The errors of `value` against `schema`, with their JSON paths.
fn validate(root: &Value, schema: &Value, value: &Value, path: &str, errors: &mut Vec<String>) {
    let fail = |errors: &mut Vec<String>, what: &str| errors.push(format!("{path}: {what}"));
    if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
        let target = reference
            .strip_prefix("#/")
            .unwrap()
            .split('/')
            .fold(root, |node, part| &node[part]);
        validate(root, target, value, path, errors);
    }
    if let Some(kind) = schema.get("type").and_then(Value::as_str) {
        let ok = match kind {
            "object" => value.is_object(),
            "array" => value.is_array(),
            "string" => value.is_string(),
            "boolean" => value.is_boolean(),
            "integer" => value.as_i64().is_some() || value.as_u64().is_some(),
            other => panic!("type {other} not handled"),
        };
        if !ok {
            return fail(errors, &format!("not a {kind}"));
        }
    }
    if let Some(choices) = schema.get("enum").and_then(Value::as_array)
        && !choices.contains(value)
    {
        fail(errors, "not one of the allowed values");
    }
    if let Some(options) = schema.get("oneOf").and_then(Value::as_array) {
        let passing = options
            .iter()
            .filter(|option| {
                let mut inner = Vec::new();
                validate(root, option, value, path, &mut inner);
                inner.is_empty()
            })
            .count();
        if passing != 1 {
            fail(errors, "matches no single option");
        }
    }
    if let Some(text) = value.as_str() {
        let length = text.chars().count() as u64;
        if schema["minLength"].as_u64().is_some_and(|min| length < min) {
            fail(errors, "too short");
        }
        if schema["maxLength"].as_u64().is_some_and(|max| length > max) {
            fail(errors, "too long");
        }
        if let Some(pattern) = schema.get("pattern").and_then(Value::as_str) {
            let check = PATTERNS
                .iter()
                .find(|(known, _)| *known == pattern)
                .unwrap_or_else(|| panic!("no check for the pattern {pattern}"))
                .1;
            if !check(text) {
                fail(errors, "does not match its pattern");
            }
        }
    }
    if let Some(number) = value.as_f64() {
        if schema["minimum"].as_f64().is_some_and(|min| number < min) {
            fail(errors, "below the minimum");
        }
        if schema["maximum"].as_f64().is_some_and(|max| number > max) {
            fail(errors, "above the maximum");
        }
    }
    if let Some(items) = value.as_array()
        && let Some(item) = schema.get("items")
    {
        for (index, element) in items.iter().enumerate() {
            validate(root, item, element, &format!("{path}[{index}]"), errors);
        }
    }
    if let Some(object) = value.as_object() {
        for key in schema["required"].as_array().into_iter().flatten() {
            if !object.contains_key(key.as_str().unwrap()) {
                fail(errors, &format!("{key} is required"));
            }
        }
        if schema["minProperties"]
            .as_u64()
            .is_some_and(|min| (object.len() as u64) < min)
        {
            fail(errors, "too few keys");
        }
        let properties = schema.get("properties").and_then(Value::as_object);
        for (key, element) in object {
            let child = format!("{path}.{key}");
            if let Some(names) = schema.get("propertyNames") {
                validate(root, names, &Value::String(key.clone()), &child, errors);
            }
            match properties.and_then(|properties| properties.get(key)) {
                Some(property) => validate(root, property, element, &child, errors),
                None => match schema.get("additionalProperties") {
                    Some(Value::Bool(false)) => fail(errors, &format!("{key} is not allowed")),
                    Some(other @ Value::Object(_)) => {
                        validate(root, other, element, &child, errors)
                    }
                    _ => {}
                },
            }
        }
    }
}

fn errors(value: &Value) -> Vec<String> {
    let schema = schema();
    let mut errors = Vec::new();
    validate(&schema, &schema, value, "$", &mut errors);
    errors
}

/// The errors of a device models file.
fn device_errors(value: &Value) -> Vec<String> {
    let schema = devices_schema();
    let mut errors = Vec::new();
    validate(&schema, &schema, value, "$", &mut errors);
    errors
}

#[test]
fn every_pattern_of_the_schema_has_a_check() {
    fn walk(value: &Value, found: &mut BTreeSet<String>) {
        match value {
            Value::Object(map) => {
                if let Some(Value::String(pattern)) = map.get("pattern") {
                    found.insert(pattern.clone());
                }
                map.values().for_each(|value| walk(value, found));
            }
            Value::Array(items) => items.iter().for_each(|value| walk(value, found)),
            _ => {}
        }
    }
    let mut found = BTreeSet::new();
    walk(&schema(), &mut found);
    walk(&devices_schema(), &mut found);
    let known: BTreeSet<String> = PATTERNS.iter().map(|(p, _)| (*p).to_owned()).collect();
    assert_eq!(found, known);
}

#[test]
fn the_schema_names_exactly_the_keys_the_client_knows() {
    let schema = schema();
    let keys: BTreeSet<&str> = schema["$defs"]["entry"]["properties"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(keys, ENTRY_KEYS.into_iter().collect());
}

#[test]
fn the_built_in_table_follows_the_schema_and_the_contribution_rules() {
    let table: Value = serde_json::from_str(BUILT_IN).unwrap();
    assert_eq!(errors(&table), Vec::<String>::new());
    for entry in table["profiles"].as_array().unwrap() {
        let package = entry["package"].as_str().unwrap();
        let why = entry["why"]
            .as_str()
            .unwrap_or_else(|| panic!("{package}: no why"));
        // The evidence names the client version it was measured with.
        let names_version = why
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '.'))
            .any(|word| {
                word.strip_prefix('v').is_some_and(|version| {
                    let parts: Vec<&str> = version.trim_end_matches('.').split('.').collect();
                    parts.len() == 3
                        && parts
                            .iter()
                            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
                })
            });
        assert!(names_version, "{package}: the why names no client version");
        // Card class stated in the entry.
        assert!(entry.get("card").is_some(), "{package}: no card");
    }
}

/// The JSON examples of the three documents: valid for the schema and read
/// by the client without a problem.
#[test]
fn the_examples_in_the_documentation_are_valid() {
    let mut examples = 0;
    let mut device_examples = 0;
    for (name, text) in DOCS {
        // A Windows checkout may turn the documents' line ends into CRLF.
        let text = text.replace("\r\n", "\n");
        let mut rest = text.as_str();
        while let Some(start) = rest.find("```json\n") {
            let body = &rest[start + 8..];
            let end = body.find("```").unwrap();
            let example = &body[..end];
            rest = &body[end + 3..];
            let value: Value = serde_json::from_str(example)
                .unwrap_or_else(|error| panic!("{name}: {error}\n{example}"));
            if value.get("devices").is_some() {
                // A user's device models.
                assert_eq!(device_errors(&value), Vec::<String>::new(), "{name}");
                let models = devices::Custom::from_text(example, Locale::EnUs);
                assert_eq!(models.notes, Vec::new(), "{name}");
                assert!(!models.devices.is_empty(), "{name}");
                device_examples += 1;
                continue;
            }
            assert_eq!(errors(&value), Vec::<String>::new(), "{name}\n{example}");
            let (entries, problems) = parse(example, Origin::User, Locale::EnUs);
            assert!(problems.is_empty(), "{name}: {problems:?}");
            assert!(!entries.is_empty(), "{name}");
            let report = check_file_text(example, Locale::EnUs);
            assert_eq!(report.problems, 0, "{name}: {}", report.text);
            examples += 1;
        }
    }
    assert!(examples >= 3, "{examples}");
    assert_eq!(device_examples, 3);
}

#[test]
fn the_device_schema_names_exactly_the_keys_the_client_knows() {
    let schema = devices_schema();
    let model = &schema["$defs"]["model"];
    let keys: BTreeSet<&str> = model["properties"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(keys, devices::MODEL_KEYS.into_iter().collect());
    let properties: BTreeSet<&str> = model["properties"]["properties"]["properties"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let known: BTreeSet<&str> = devices::RAMDISK_KEYS
        .into_iter()
        .chain(devices::VENDOR_KEYS)
        .collect();
    assert_eq!(properties, known);
    let required: BTreeSet<&str> = model["properties"]["properties"]["required"]
        .as_array()
        .unwrap()
        .iter()
        .map(|key| key.as_str().unwrap())
        .collect();
    assert_eq!(required, devices::RAMDISK_KEYS.into_iter().collect());
}

#[test]
fn the_built_in_models_follow_the_device_schema() {
    let file: Value = serde_json::from_str(DEVICES).unwrap();
    assert_eq!(device_errors(&file), Vec::<String>::new());
}

/// Models the client skips are refused by the schema too.
#[test]
fn the_device_schema_and_the_reader_refuse_the_same_mistakes() {
    let model = |change: &dyn Fn(&mut Value)| {
        let mut model = serde_json::json!({
            "id": "mine",
            "label": "Mine",
            "properties": {
                "ro.product.brand": "b", "ro.product.manufacturer": "m",
                "ro.product.model": "M 1", "ro.product.device": "d", "ro.product.name": "n"
            },
            "gpu_identity": {"name": "Card 1"}
        });
        change(&mut model);
        serde_json::json!({ "devices": [model] })
    };
    let good = model(&|_| {});
    assert_eq!(device_errors(&good), Vec::<String>::new());
    let custom = devices::Custom::from_text(&good.to_string(), Locale::EnUs);
    assert_eq!((custom.devices.len(), custom.notes.len()), (1, 0));
    let bad: [&dyn Fn(&mut Value); 12] = [
        &|m| m["id"] = "Mine".into(),
        &|m| m["label"] = "".into(),
        &|m| m["label"] = "two\nlines".into(),
        &|m| m["label"] = serde_json::json!({"en-US": "Mine"}),
        &|m| m["good_for"] = 1.into(),
        &|m| m["properties"]["ro.product.model"] = "M\nro.debuggable=1".into(),
        &|m| m["properties"]["ro.product.model"] = "M=1".into(),
        &|m| m["properties"]["ro.product.model"] = " M".into(),
        &|m| m["properties"]["ro.product.device"] = "two words".into(),
        &|m| m["properties"]["ro.debuggable"] = "1".into(),
        &|m| {
            m["properties"]
                .as_object_mut()
                .unwrap()
                .remove("ro.product.name");
        },
        &|m| m["gpu_identity"]["vendor_id"] = 1.into(),
    ];
    for change in bad {
        let file = model(change);
        assert!(!device_errors(&file).is_empty(), "schema accepts {file}");
        let custom = devices::Custom::from_text(&file.to_string(), Locale::EnUs);
        assert!(custom.devices.is_empty(), "reader accepts {file}");
    }
}

/// Files the parser refuses an entry of are refused by the schema too.
#[test]
fn the_schema_and_the_parser_refuse_the_same_mistakes() {
    let bad = [
        r#"{"profiles": [{"package": "nodots", "gles_driver": "angle"}]}"#,
        r#"{"profiles": [{"package": "a.b", "card": "laptop", "gles_driver": "angle"}]}"#,
        r#"{"profiles": [{"package": "a.b", "gles_driver": "vulkan"}]}"#,
        r#"{"profiles": [{"package": "a.b", "refresh_rate": 30}]}"#,
        r#"{"profiles": [{"package": "a.b", "launch_extras": {"x": "it's"}}]}"#,
        r#"{"profiles": [{"package": "a.b", "vulkan_layer": ["Bad Switch"]}]}"#,
        r#"{"profiles": [{"package": "a.b", "gpu_identity": {"name": " "}}]}"#,
        r#"{"profiles": [{"package": "a.b", "gpu_identity": {"name": "x", "vendor_id": "5143"}}]}"#,
        r#"{"profiles": [{"package": "a.b", "shared_vulkan_memory": "yes"}]}"#,
        r#"{"profiles": [{"package": "a.b", "device": "Phone A"}]}"#,
    ];
    for text in bad {
        let value: Value = serde_json::from_str(text).unwrap();
        assert!(!errors(&value).is_empty(), "schema accepts {text}");
        let (_, problems) = parse(text, Origin::User, Locale::EnUs);
        assert!(!problems.is_empty(), "parser accepts {text}");
    }
    // A misspelt key: the parser ignores it, the schema and the check catch it.
    let typo = r#"{"profiles": [{"package": "a.b", "gles_drivers": "angle", "refresh_rate": 60}]}"#;
    assert!(!errors(&serde_json::from_str(typo).unwrap()).is_empty());
    let report = check_file_text(typo, Locale::EnUs);
    assert_eq!(report.problems, 1, "{}", report.text);
    assert!(report.text.contains("gles_drivers"));
}

#[test]
fn the_check_says_what_a_file_would_do() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(OVERRIDES_FILE);
    fs::write(
        &path,
        r#"{"version": 1, "profiles": [
            {"package": "com.mobile.legends", "card": "any", "why": "test", "device": "phone-a", "refresh_rate": 120},
            {"package": "org.example.bad", "refresh_rate": 30}
        ]}"#,
    )
    .unwrap();
    let report = check_file(&path, Locale::EnUs);
    assert_eq!(report.problems, 1, "{}", report.text);
    assert!(report.text.contains("com.mobile.legends"));
    assert!(report.text.contains("Device model: High-end phone A"));
    assert!(report.text.contains("replaces the built-in entry"));
    assert!(report.text.contains("entry 2: refresh_rate"));
    let missing = check_file(&dir.path().join("none.json"), Locale::EnUs);
    assert_eq!(missing.problems, 1);
}
