//! Device models: what Android tells apps about the phone it runs on.
//!
//! Some games offer their higher frame rates and quality options only on
//! phones they know, by the model, brand and chip that Android reports
//! (`android.os.Build`) and by the name of the graphics card. A device model
//! is a preset of those values, kept in `devices.json`. Android reads them
//! once while it starts, so a model takes effect at the next start of
//! Android: for every app when it is chosen in Settings, or for a game whose
//! profile names it (after the offer to restart).
//!
//! Where each value goes (`android::guest_drivers` writes them):
//!
//! - `ro.product.brand`, `.manufacturer`, `.model`, `.device`, `.name`: a
//!   property file in the profile's first-stage ramdisk, which Android's init
//!   reads before the partitions' own files. The image's partitions set only
//!   the per-partition forms of these names (`ro.product.vendor.model`…), so
//!   the plain names are not set again later. The build fingerprint, which
//!   Android would otherwise derive from brand, name and device, is written
//!   with the image's own value next to them, so it does not change.
//! - `ro.product.board`, `ro.soc.manufacturer`, `ro.soc.model`: set by the
//!   image's vendor partition, so they are changed in the profile's copy of
//!   its `build.prop`.
//! - `gpu_identity`: the graphics card name the Vulkan layer reports while
//!   the model is in use (`android::gpu_identity`).
//!
//! `ro.hardware` and `ro.board.platform` stay as they are: Android loads its
//! hardware drivers by those names.

use std::sync::OnceLock;

use serde_json::Value;

use super::GpuIdentity;
use crate::locale::Locale;

const BUILT_IN: &str = include_str!("devices.json");
#[cfg(test)]
const DEVICES_VERSION: u64 = 1;

/// Properties Android reads from the first-stage ramdisk.
pub(crate) const RAMDISK_KEYS: [&str; 5] = [
    "ro.product.brand",
    "ro.product.manufacturer",
    "ro.product.model",
    "ro.product.device",
    "ro.product.name",
];
/// Properties set by the image's vendor partition.
pub(crate) const VENDOR_KEYS: [&str; 3] =
    ["ro.product.board", "ro.soc.manufacturer", "ro.soc.model"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Device {
    pub id: String,
    /// pt-BR, en-US, es-ES.
    labels: [String; 3],
    /// Name and value of each property, in the order of [`RAMDISK_KEYS`] and
    /// then [`VENDOR_KEYS`].
    pub properties: Vec<(String, String)>,
    pub gpu_identity: Option<GpuIdentity>,
}

impl Device {
    pub(crate) fn label(&self, locale: Locale) -> &str {
        match locale {
            Locale::PtBr => &self.labels[0],
            Locale::EnUs => &self.labels[1],
            Locale::EsEs => &self.labels[2],
        }
    }

    #[cfg(test)]
    pub(crate) fn property(&self, key: &str) -> Option<&str> {
        self.properties
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    /// The properties that go in the first-stage ramdisk.
    pub(crate) fn ramdisk_properties(&self) -> impl Iterator<Item = (&str, &str)> {
        self.properties
            .iter()
            .filter(|(key, _)| RAMDISK_KEYS.contains(&key.as_str()))
            .map(|(key, value)| (key.as_str(), value.as_str()))
    }

    /// The properties changed in the vendor partition's `build.prop`.
    pub(crate) fn vendor_properties(&self) -> impl Iterator<Item = (&str, &str)> {
        self.properties
            .iter()
            .filter(|(key, _)| VENDOR_KEYS.contains(&key.as_str()))
            .map(|(key, value)| (key.as_str(), value.as_str()))
    }

    /// One line for Settings and the details. Labels are generic; the values
    /// games read stay in the data file.
    pub(crate) fn describe(&self, locale: Locale) -> String {
        format!(
            "{}: {}",
            locale.pick(
                "Modelo do aparelho",
                "Device model",
                "Modelo del dispositivo"
            ),
            self.label(locale),
        )
    }
}

/// The built-in presets. Checked by the tests: the file parses completely.
pub(crate) fn built_in() -> &'static [Device] {
    static DEVICES: OnceLock<Vec<Device>> = OnceLock::new();
    DEVICES.get_or_init(|| parse(BUILT_IN).unwrap_or_default())
}

/// The preset with this `id`.
pub(crate) fn find(id: &str) -> Option<&'static Device> {
    built_in().iter().find(|device| device.id == id)
}

/// What `rustemudroid profiles devices` prints: the id and label of each
/// preset (the values themselves are in `devices.json`).
pub(crate) fn listing(locale: Locale) -> String {
    let mut text = String::new();
    for device in built_in() {
        text.push_str(&format!("{}\t{}\n", device.id, device.label(locale)));
    }
    text
}

/// A preset name: lowercase letters, digits and dashes.
pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 32
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Letters, digits and `_ - . ( ) +` and spaces: the value is written into a
/// property file, one per line.
fn valid_value(value: &str) -> bool {
    !value.trim().is_empty()
        && value.len() <= 91
        && value.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '(' | ')' | '+' | ' ')
        })
}

fn parse(text: &str) -> Result<Vec<Device>, String> {
    let root: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let list = root
        .get("devices")
        .and_then(Value::as_array)
        .ok_or("the \"devices\" list is missing")?;
    let mut devices: Vec<Device> = Vec::new();
    for (index, value) in list.iter().enumerate() {
        let device = device(value).map_err(|field| format!("device {}: {field}", index + 1))?;
        if devices.iter().any(|known| known.id == device.id) {
            return Err(format!("device {}: id", index + 1));
        }
        devices.push(device);
    }
    Ok(devices)
}

fn device(value: &Value) -> Result<Device, &'static str> {
    let id = value
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| valid_id(id))
        .ok_or("id")?;
    let labels = value.get("label").ok_or("label")?;
    let label = |tag: &str| {
        labels
            .get(tag)
            .and_then(Value::as_str)
            .filter(|label| !label.trim().is_empty() && label.len() <= 120)
            .map(str::to_owned)
            .ok_or("label")
    };
    let labels = [label("pt-BR")?, label("en-US")?, label("es-ES")?];
    let given = value
        .get("properties")
        .and_then(Value::as_object)
        .ok_or("properties")?;
    if given
        .keys()
        .any(|key| !RAMDISK_KEYS.contains(&key.as_str()) && !VENDOR_KEYS.contains(&key.as_str()))
    {
        return Err("properties");
    }
    let mut properties = Vec::new();
    for (key, required) in RAMDISK_KEYS
        .iter()
        .map(|key| (key, true))
        .chain(VENDOR_KEYS.iter().map(|key| (key, false)))
    {
        match given.get(*key) {
            Some(value) => {
                let value = value
                    .as_str()
                    .filter(|value| valid_value(value))
                    .ok_or("properties")?;
                properties.push(((*key).to_owned(), value.to_owned()));
            }
            None if required => return Err("properties"),
            None => {}
        }
    }
    let gpu_identity = match value.get("gpu_identity") {
        None => None,
        Some(identity) => Some(super::gpu_identity(identity).ok_or("gpu_identity")?),
    };
    if let Some(comment) = value.get("comment") {
        comment.as_str().ok_or("comment")?;
    }
    Ok(Device {
        id: id.to_owned(),
        labels,
        properties,
        gpu_identity,
    })
}

/// The text of the first-stage ramdisk's property file for `device` on an
/// image whose build fingerprint is `fingerprint`.
pub(crate) fn ramdisk_build_prop(device: &Device, fingerprint: &str) -> String {
    let mut text = format!(
        "# RustEmuDroid device model {}\n# The image's own build fingerprint, kept as it is.\nro.build.fingerprint={fingerprint}\n",
        device.id
    );
    for (key, value) in device.ramdisk_properties() {
        text.push_str(&format!("{key}={value}\n"));
    }
    text
}

/// The vendor partition's `build.prop` with the device's values for the
/// properties it sets; a property the file lacks is added at the end.
pub(crate) fn vendor_build_prop(original: &str, device: &Device) -> String {
    let wanted: Vec<(&str, &str)> = device.vendor_properties().collect();
    let mut done = vec![false; wanted.len()];
    let mut out = String::with_capacity(original.len() + 256);
    for line in original.lines() {
        let key = line.split_once('=').map(|(key, _)| key.trim());
        match key.and_then(|key| wanted.iter().position(|(name, _)| *name == key)) {
            Some(index) => {
                let (name, value) = wanted[index];
                out.push_str(&format!("{name}={value}\n"));
                done[index] = true;
            }
            None => {
                out.push_str(line);
                out.push('\n');
            }
        }
    }
    let missing: Vec<_> = wanted
        .iter()
        .zip(&done)
        .filter(|(_, done)| !**done)
        .map(|((name, value), _)| format!("{name}={value}\n"))
        .collect();
    if !missing.is_empty() {
        out.push_str(&format!("# RustEmuDroid device model {}\n", device.id));
        for line in missing {
            out.push_str(&line);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_presets_parse_completely() {
        let parsed = parse(BUILT_IN).unwrap();
        assert_eq!(parsed.len(), built_in().len());
        let root: Value = serde_json::from_str(BUILT_IN).unwrap();
        assert_eq!(root["version"].as_u64(), Some(DEVICES_VERSION));
        assert_eq!(parsed.len(), root["devices"].as_array().unwrap().len());
        // Few presets, each complete and consistent with its card.
        assert!((2..=4).contains(&parsed.len()));
        for device in &parsed {
            for key in RAMDISK_KEYS.iter().chain(&VENDOR_KEYS) {
                assert!(device.property(key).is_some(), "{} {key}", device.id);
            }
            assert!(device.gpu_identity.is_some(), "{}", device.id);
            // No vendor or device ID: drivers would take that vendor's paths.
            let identity = device.gpu_identity.as_ref().unwrap();
            assert_eq!((identity.vendor_id, identity.device_id), (None, None));
            for locale in [Locale::PtBr, Locale::EnUs, Locale::EsEs] {
                assert!(device.describe(locale).contains(device.label(locale)));
            }
            assert_eq!(find(&device.id), Some(device));
        }
        assert_eq!(find("missing"), None);
    }

    /// UI labels are generic: none repeats a value games read.
    #[test]
    fn labels_name_no_brand_or_model() {
        for device in built_in() {
            for locale in [Locale::PtBr, Locale::EnUs, Locale::EsEs] {
                let label = device.label(locale).to_lowercase();
                for (_, value) in &device.properties {
                    assert!(!label.contains(&value.to_lowercase()), "{label} / {value}");
                }
                let gpu = &device.gpu_identity.as_ref().unwrap().name;
                let word = gpu.split_whitespace().next().unwrap().to_lowercase();
                assert!(!label.contains(&word), "{label} / {gpu}");
            }
        }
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
        let parsed = parse(&list(good.clone())).unwrap();
        assert_eq!(parsed[0].vendor_properties().count(), 0);
        let mut unknown = good.clone();
        unknown["properties"]["ro.hardware"] = "x".into();
        assert!(parse(&list(unknown)).is_err());
        let mut missing = good.clone();
        missing["properties"]
            .as_object_mut()
            .unwrap()
            .remove("ro.product.model");
        assert!(parse(&list(missing)).is_err());
        let mut newline = good.clone();
        newline["properties"]["ro.product.model"] = "a\nro.debuggable=1".into();
        assert!(parse(&list(newline)).is_err());
        let mut id = good.clone();
        id["id"] = "Phone A".into();
        assert!(parse(&list(id)).is_err());
        let mut label = good.clone();
        label["label"].as_object_mut().unwrap().remove("es-ES");
        assert!(parse(&list(label)).is_err());
        let twice = serde_json::json!({ "devices": [good.clone(), good] }).to_string();
        assert!(parse(&twice).is_err());
    }

    #[test]
    fn the_property_files_carry_the_values_and_keep_the_fingerprint() {
        let device = find("phone-a").unwrap();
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
}
