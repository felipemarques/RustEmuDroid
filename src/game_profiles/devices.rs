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
//! Advanced users can add their own models in a `devices.json` next to
//! `launcher.json` in the data directory ([`USER_FILE`], [`Custom`]). Its
//! entries have the same format; each one is checked before use, because its
//! values are written into Android's property files: an entry with a wrong
//! value, or with the id of a built-in model, is skipped with a note, and
//! never stops Android from starting.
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
//!   the model is in use (`android::gpu_identity`). Only the name: vendor and
//!   device IDs would send Android's drivers down another card's paths.
//!
//! `ro.hardware` and `ro.board.platform` stay as they are: Android loads its
//! hardware drivers by those names.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, OnceLock, RwLock},
};

use serde_json::Value;

use super::GpuIdentity;
use crate::locale::Locale;

const BUILT_IN: &str = include_str!("devices.json");
/// The format version of `devices.json`. A user's file with a higher one is
/// read for the keys this client knows.
pub(crate) const DEVICES_VERSION: u64 = 1;
/// The user's own models, next to `launcher.json`.
pub(crate) const USER_FILE: &str = "devices.json";
/// Larger user files are not read.
const MAX_FILE: u64 = 64 * 1024;
/// Models read from the user's file; the ones after are skipped with a note.
pub(crate) const MAX_CUSTOM: usize = 32;
/// The longest property value Android keeps for most properties
/// (`PROP_VALUE_MAX` is 92 bytes with the final zero).
pub(crate) const MAX_VALUE: usize = 91;
/// The longest label and "good for" text, in characters.
const MAX_TEXT: usize = 160;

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
/// Code names: one word, no spaces.
const CODE_NAMES: [&str; 3] = ["ro.product.device", "ro.product.name", "ro.product.board"];
/// The keys a model may have. `comment` is read by people only.
pub(crate) const MODEL_KEYS: [&str; 6] = [
    "id",
    "label",
    "good_for",
    "comment",
    "properties",
    "gpu_identity",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Device {
    pub id: String,
    /// pt-BR, en-US, es-ES.
    labels: [String; 3],
    /// What the model is good for, in the same three languages.
    good_for: Option<[String; 3]>,
    /// Name and value of each property, in the order of [`RAMDISK_KEYS`] and
    /// then [`VENDOR_KEYS`].
    pub properties: Vec<(String, String)>,
    pub gpu_identity: Option<GpuIdentity>,
    /// From the user's `devices.json`.
    pub custom: bool,
}

impl Device {
    pub(crate) fn label(&self, locale: Locale) -> &str {
        pick(&self.labels, locale)
    }

    /// A short line on the kind of game the model helps, when it has one.
    pub(crate) fn good_for(&self, locale: Locale) -> Option<&str> {
        self.good_for.as_ref().map(|texts| pick(texts, locale))
    }

    /// The label, marked when the model is the user's own.
    pub(crate) fn title(&self, locale: Locale) -> String {
        if self.custom {
            format!(
                "{} · {}",
                self.label(locale),
                locale.pick("personalizado", "custom", "personalizado")
            )
        } else {
            self.label(locale).to_owned()
        }
    }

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
            .filter(|(key, value)| RAMDISK_KEYS.contains(&key.as_str()) && writable(key, value))
            .map(|(key, value)| (key.as_str(), value.as_str()))
    }

    /// The properties changed in the vendor partition's `build.prop`.
    pub(crate) fn vendor_properties(&self) -> impl Iterator<Item = (&str, &str)> {
        self.properties
            .iter()
            .filter(|(key, value)| VENDOR_KEYS.contains(&key.as_str()) && writable(key, value))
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
            self.title(locale),
        )
    }
}

fn pick(texts: &[String; 3], locale: Locale) -> &str {
    match locale {
        Locale::PtBr => &texts[0],
        Locale::EnUs => &texts[1],
        Locale::EsEs => &texts[2],
    }
}

/// Checked again right before a value is written into a property file, so
/// only a checked value can reach one.
fn writable(key: &str, value: &str) -> bool {
    value_fault(key, value).is_none()
}

/// The built-in presets. Checked by the tests: the file parses completely.
pub(crate) fn built_in() -> &'static [Device] {
    static DEVICES: OnceLock<Vec<Device>> = OnceLock::new();
    DEVICES.get_or_init(|| parse_built_in(BUILT_IN).unwrap_or_default())
}

/// The built-in preset with this `id`.
pub(crate) fn preset(id: &str) -> Option<&'static Device> {
    built_in().iter().find(|device| device.id == id)
}

/// The model with this `id`: a built-in preset, else one of the user's own
/// models in use ([`install`]).
pub(crate) fn find(id: &str) -> Option<Device> {
    preset(id).cloned().or_else(|| {
        custom()
            .devices
            .iter()
            .find(|device| device.id == id)
            .cloned()
    })
}

/// Every model: the built-in presets, then the user's own.
pub(crate) fn all() -> Vec<Device> {
    built_in()
        .iter()
        .cloned()
        .chain(custom().devices.iter().cloned())
        .collect()
}

static CUSTOM: RwLock<Option<Arc<Custom>>> = RwLock::new(None);

/// Makes `custom` the user's models of this process (a process serves one
/// data directory). The client reads the file again before each start of
/// Android, so a change applies at the next start.
pub(crate) fn install(custom: Custom) -> Arc<Custom> {
    let custom = Arc::new(custom);
    if let Ok(mut slot) = CUSTOM.write() {
        *slot = Some(custom.clone());
    }
    custom
}

/// The user's models in use, with the notes of their file.
pub(crate) fn custom() -> Arc<Custom> {
    CUSTOM
        .read()
        .ok()
        .and_then(|slot| slot.clone())
        .unwrap_or_default()
}

/// Reads the user's file in `state_dir` and puts its models in use.
pub(crate) fn load_user(state_dir: &Path, locale: Locale) -> Arc<Custom> {
    install(Custom::read(state_dir, locale))
}

/// A note about the user's file: a model skipped, or a warning about one
/// that is used anyway.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Note {
    pub skipped: bool,
    pub text: String,
}

/// The user's own models (`devices.json` in the data directory) and what is
/// wrong with them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Custom {
    /// The models that passed every check, in the file's order.
    pub devices: Vec<Device>,
    pub notes: Vec<Note>,
    /// The file, when it exists.
    pub file: Option<PathBuf>,
}

impl Custom {
    /// `devices.json` in `state_dir`. No file: no models and no notes.
    pub(crate) fn read(state_dir: &Path, locale: Locale) -> Self {
        let path = state_dir.join(USER_FILE);
        if !path.is_file() {
            return Self::default();
        }
        let mut custom = match read_limited(&path) {
            Ok(text) => Self::from_text(&text, locale),
            Err(error) => Self {
                notes: vec![Note {
                    skipped: true,
                    text: error.to_string(),
                }],
                ..Self::default()
            },
        };
        for note in &mut custom.notes {
            note.text = format!("{}: {}", path.display(), note.text);
        }
        custom.file = Some(path);
        custom
    }

    /// The models of a user's file and what is wrong with them.
    pub(crate) fn from_text(text: &str, locale: Locale) -> Self {
        let mut custom = Self::default();
        let root: Value = match serde_json::from_str(text) {
            Ok(root) => root,
            Err(error) => {
                custom.skip(error.to_string());
                return custom;
            }
        };
        if root
            .get("version")
            .and_then(Value::as_u64)
            .is_some_and(|version| version > DEVICES_VERSION)
        {
            custom.warn(
                locale
                    .pick(
                        "versão mais nova que a deste cliente; só as chaves conhecidas foram lidas",
                        "newer version than this client's; only the keys it knows were read",
                        "versión más nueva que la de este cliente; solo se han leído las claves conocidas",
                    )
                    .to_owned(),
            );
        }
        for key in root.as_object().into_iter().flat_map(|root| root.keys()) {
            if !matches!(key.as_str(), "version" | "devices") {
                custom.warn(Warning::UnknownKey(key.clone()).text(locale));
            }
        }
        let Some(list) = root.get("devices").and_then(Value::as_array) else {
            custom.skip(
                locale
                    .pick(
                        "falta a lista \"devices\"",
                        "the \"devices\" list is missing",
                        "falta la lista \"devices\"",
                    )
                    .to_owned(),
            );
            return custom;
        };
        for (index, value) in list.iter().enumerate() {
            let name = entry_name(index, value, locale);
            if index == MAX_CUSTOM {
                custom.skip(format!("{name}: {}", Problem::TooMany.text(locale)));
                break;
            }
            let checked = device(value, true).and_then(|device| {
                if preset(&device.id).is_some() {
                    Err(Problem::BuiltInId(device.id))
                } else if custom.devices.iter().any(|known| known.id == device.id) {
                    Err(Problem::Repeated(device.id))
                } else {
                    Ok(device)
                }
            });
            match checked {
                Ok(device) => {
                    for warning in warnings(value, &device, families()) {
                        custom.warn(format!(
                            "{name}: {}: {}",
                            locale.pick("aviso", "warning", "aviso"),
                            warning.text(locale)
                        ));
                    }
                    custom.devices.push(device);
                }
                Err(problem) => custom.skip(format!(
                    "{name}: {}; {}",
                    problem.text(locale),
                    locale.pick("ignorado", "skipped", "descartado")
                )),
            }
        }
        custom
    }

    fn skip(&mut self, text: String) {
        self.notes.push(Note {
            skipped: true,
            text,
        });
    }

    fn warn(&mut self, text: String) {
        self.notes.push(Note {
            skipped: false,
            text,
        });
    }

    /// The notes of models that were skipped.
    pub(crate) fn skipped(&self) -> impl Iterator<Item = &Note> {
        self.notes.iter().filter(|note| note.skipped)
    }
}

/// "model 2 (`id`)", for the notes.
fn entry_name(index: usize, value: &Value, locale: Locale) -> String {
    let word = locale.pick("modelo", "model", "modelo");
    match value
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| valid_id(id))
    {
        Some(id) => format!("{word} {} (`{id}`)", index + 1),
        None => format!("{word} {}", index + 1),
    }
}

fn read_limited(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut text = String::new();
    std::fs::File::open(path)?
        .take(MAX_FILE + 1)
        .read_to_string(&mut text)?;
    if text.len() as u64 > MAX_FILE {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("> {MAX_FILE} bytes"),
        ));
    }
    Ok(text)
}

/// What `rustemudroid profiles devices` prints: each model with its id,
/// label and what it is good for (the values themselves are in
/// `devices.json`), then the notes of the user's file.
pub(crate) fn listing(locale: Locale) -> String {
    let mut text = String::new();
    for device in all() {
        text.push_str(&format!("{}\t{}", device.id, device.title(locale)));
        if let Some(good_for) = device.good_for(locale) {
            text.push_str(&format!("\t{good_for}"));
        }
        text.push('\n');
    }
    text.push_str(&user_file_lines(&custom(), locale));
    text
}

/// Where the user's models were read from, and the notes of the file.
pub(crate) fn user_file_lines(custom: &Custom, locale: Locale) -> String {
    let mut text = String::new();
    if let Some(path) = &custom.file {
        text.push_str(&format!(
            "{}: {}\n",
            locale.pick(
                "Seus modelos lidos de",
                "Your own models read from",
                "Tus modelos leídos de"
            ),
            path.display()
        ));
    }
    for note in &custom.notes {
        text.push_str(&format!("! {}\n", note.text));
    }
    text
}

/// The lines the boot details show about device models besides the model in
/// use: the notes of the user's file, and a `wanted` model that is not
/// known (a model of the user's that was removed or skipped).
pub(crate) fn boot_notes(wanted: Option<&str>, locale: Locale) -> Vec<String> {
    let title = locale.pick(
        "Modelo do aparelho",
        "Device model",
        "Modelo del dispositivo",
    );
    let custom = custom();
    let mut lines: Vec<String> = custom
        .notes
        .iter()
        .map(|note| format!("{title}: {}", note.text))
        .collect();
    if let Some(id) = wanted.filter(|id| find(id).is_none()) {
        lines.push(format!(
            "{title}: `{}` {}",
            id.escape_default(),
            locale.pick(
                "não é um modelo embutido nem um modelo válido do seu devices.json; o Android fica com o modelo da imagem",
                "is neither a built-in model nor a valid one of your devices.json; Android keeps the image's own",
                "no es un modelo integrado ni uno válido de tu devices.json; Android mantiene el de la imagen",
            )
        ));
    }
    lines
}

/// Whether `path` holds device models (a `devices` list and no `profiles`).
pub(crate) fn is_models_file(path: &Path) -> bool {
    read_limited(path)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .is_some_and(|root| root.get("devices").is_some() && root.get("profiles").is_none())
}

/// What `rustemudroid profiles check` prints for a user's `devices.json`.
pub(crate) fn check_file(path: &Path, locale: Locale) -> super::Report {
    match read_limited(path) {
        Ok(source) => {
            let (text, problems) = check_text(&source, locale);
            super::Report {
                text: format!("{}\n{text}", path.display()),
                problems,
            }
        }
        Err(error) => super::Report {
            text: format!("{}\n  {error}\n", path.display()),
            problems: 1,
        },
    }
}

/// What `rustemudroid profiles check` prints for the text of a user's
/// `devices.json`, and the number of problems (warnings do not count).
pub(crate) fn check_text(text: &str, locale: Locale) -> (String, usize) {
    let custom = Custom::from_text(text, locale);
    let mut report = String::new();
    for device in &custom.devices {
        report.push_str(&format!("  {}\t{}\n", device.id, device.title(locale)));
    }
    if custom.devices.is_empty() {
        report.push_str(&format!(
            "  {}\n",
            locale.pick(
                "nenhum modelo válido",
                "no valid model",
                "ningún modelo válido"
            )
        ));
    }
    for note in &custom.notes {
        report.push_str(&format!("  ! {}\n", note.text));
    }
    (report, custom.skipped().count())
}

/// A model id: lowercase letters, digits and dashes.
pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 32
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Letters, digits, `_ - . ( ) +` and inner spaces, up to [`MAX_VALUE`]
/// bytes: the value is written into a property file, one `key=value` per
/// line, so a line break, `=`, `#` or `\` could add properties of its own.
#[cfg(test)]
pub(crate) fn valid_value(value: &str) -> bool {
    value_fault("", value).is_none()
}

/// A code name (`ro.product.device`, `.name`, `.board`): [`valid_value`]
/// without spaces.
#[cfg(test)]
pub(crate) fn valid_code_name(value: &str) -> bool {
    value_fault(CODE_NAMES[0], value).is_none()
}

/// What is wrong with `value` for the property `key`.
fn value_fault(key: &str, value: &str) -> Option<ValueFault> {
    if value.is_empty() {
        return Some(ValueFault::Empty);
    }
    if let Some(c) = value.chars().find(|&c| {
        !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '(' | ')' | '+' | ' '))
    }) {
        return Some(ValueFault::Character(c));
    }
    if value.starts_with(' ') || value.ends_with(' ') {
        return Some(ValueFault::Space);
    }
    if CODE_NAMES.contains(&key) && value.contains(' ') {
        return Some(ValueFault::SpaceInCodeName);
    }
    if value.len() > MAX_VALUE {
        return Some(ValueFault::TooLong(value.len()));
    }
    None
}

/// A label or "good for" line: one line of visible text.
pub(crate) fn valid_text(text: &str) -> bool {
    !text.trim().is_empty()
        && text.chars().count() <= MAX_TEXT
        && !text.chars().any(char::is_control)
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ValueFault {
    NotText,
    Empty,
    Character(char),
    Space,
    SpaceInCodeName,
    TooLong(usize),
}

impl ValueFault {
    fn text(&self, locale: Locale) -> String {
        match self {
            Self::NotText => locale
                .pick("não é um texto", "is not a text", "no es un texto")
                .to_owned(),
            Self::Empty => locale
                .pick("está vazio", "is empty", "está vacío")
                .to_owned(),
            Self::Character(c) => format!(
                "{} '{}' {}",
                locale.pick("tem o caractere", "has the character", "tiene el carácter"),
                c.escape_default(),
                locale.pick(
                    "(só letras e algarismos sem acento, espaço e _ - . ( ) +)",
                    "(only unaccented letters and digits, space and _ - . ( ) +)",
                    "(solo letras y cifras sin tilde, espacio y _ - . ( ) +)",
                )
            ),
            Self::Space => locale
                .pick(
                    "começa ou termina com espaço",
                    "starts or ends with a space",
                    "empieza o termina con un espacio",
                )
                .to_owned(),
            Self::SpaceInCodeName => locale
                .pick(
                    "é um nome de código e não pode ter espaços",
                    "is a code name and cannot contain spaces",
                    "es un nombre en clave y no puede tener espacios",
                )
                .to_owned(),
            Self::TooLong(length) => format!(
                "{} {length} {} {MAX_VALUE}",
                locale.pick("tem", "has", "tiene"),
                locale.pick(
                    "caracteres; o Android guarda até",
                    "characters; Android keeps up to",
                    "caracteres; Android guarda hasta",
                )
            ),
        }
    }
}

/// Why a model was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Problem {
    NotObject,
    Id,
    BuiltInId(String),
    Repeated(String),
    Label,
    GoodFor,
    Properties,
    UnknownProperty(String),
    MissingProperty(&'static str),
    Value(&'static str, ValueFault),
    GpuIdentity,
    GpuIds,
    Comment,
    TooMany,
}

impl Problem {
    fn text(&self, locale: Locale) -> String {
        match self {
            Self::NotObject => locale
                .pick("não é um objeto", "is not an object", "no es un objeto")
                .to_owned(),
            Self::Id => locale
                .pick(
                    "falta o `id` ou ele não é válido (letras minúsculas, algarismos e hífens, até 32)",
                    "the `id` is missing or not valid (lowercase letters, digits and dashes, up to 32)",
                    "falta el `id` o no es válido (letras minúsculas, cifras y guiones, hasta 32)",
                )
                .to_owned(),
            Self::BuiltInId(id) => format!(
                "`{id}` {}",
                locale.pick(
                    "já é um modelo embutido; use outro id (um modelo embutido não é substituído)",
                    "is already a built-in model; use another id (a built-in model is never replaced)",
                    "ya es un modelo integrado; usa otro id (un modelo integrado nunca se sustituye)",
                )
            ),
            Self::Repeated(id) => format!(
                "`{id}` {}",
                locale.pick(
                    "aparece mais de uma vez; vale o primeiro",
                    "appears more than once; the first one is used",
                    "aparece más de una vez; se usa el primero",
                )
            ),
            Self::Label => locale
                .pick(
                    "falta o `label` ou ele não é válido (um texto de uma linha, ou um por idioma: pt-BR, en-US, es-ES)",
                    "the `label` is missing or not valid (one line of text, or one per language: pt-BR, en-US, es-ES)",
                    "falta el `label` o no es válido (un texto de una línea, o uno por idioma: pt-BR, en-US, es-ES)",
                )
                .to_owned(),
            Self::GoodFor => locale
                .pick(
                    "o `good_for` não é válido (um texto de uma linha, ou um por idioma: pt-BR, en-US, es-ES)",
                    "the `good_for` is not valid (one line of text, or one per language: pt-BR, en-US, es-ES)",
                    "el `good_for` no es válido (un texto de una línea, o uno por idioma: pt-BR, en-US, es-ES)",
                )
                .to_owned(),
            Self::Properties => locale
                .pick(
                    "falta o objeto `properties`",
                    "the `properties` object is missing",
                    "falta el objeto `properties`",
                )
                .to_owned(),
            Self::UnknownProperty(key) => format!(
                "`{}` {}",
                key.escape_default(),
                locale.pick(
                    "não é uma das propriedades que um modelo pode mudar",
                    "is not one of the properties a model may set",
                    "no es una de las propiedades que un modelo puede cambiar",
                )
            ),
            Self::MissingProperty(key) => {
                format!("{} `{key}`", locale.pick("falta", "missing", "falta"))
            }
            Self::Value(key, fault) => format!("`{key}` {}", fault.text(locale)),
            Self::GpuIdentity => locale
                .pick(
                    "o `gpu_identity` precisa de um `name` (texto visível, até 255 caracteres)",
                    "`gpu_identity` needs a `name` (visible text, up to 255 characters)",
                    "`gpu_identity` necesita un `name` (texto visible, hasta 255 caracteres)",
                )
                .to_owned(),
            Self::GpuIds => locale
                .pick(
                    "o `gpu_identity` de um modelo leva só `name`: IDs de fabricante ou de placa fariam os drivers seguirem os caminhos de outra placa",
                    "a model's `gpu_identity` takes only `name`: vendor or device IDs would send the drivers down another card's paths",
                    "el `gpu_identity` de un modelo solo lleva `name`: los ID de fabricante o de tarjeta harían que los controladores siguieran los caminos de otra tarjeta",
                )
                .to_owned(),
            Self::Comment => locale
                .pick(
                    "o `comment` precisa ser um texto",
                    "`comment` must be a text",
                    "`comment` debe ser un texto",
                )
                .to_owned(),
            Self::TooMany => format!(
                "{} {MAX_CUSTOM} {}",
                locale.pick("mais de", "more than", "más de"),
                locale.pick(
                    "modelos no arquivo; este e os seguintes foram ignorados",
                    "models in the file; this one and the ones after are skipped",
                    "modelos en el archivo; este y los siguientes se descartan",
                )
            ),
        }
    }
}

/// Something odd about a model that is used anyway.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Warning {
    /// The chip maker and the graphics card name are of different families.
    Family {
        soc: String,
        gpu: String,
    },
    NoGpu,
    UnknownKey(String),
}

impl Warning {
    fn text(&self, locale: Locale) -> String {
        match self {
            Self::Family { soc, gpu } => format!(
                "{} ({soc}) {} ({gpu}){}",
                locale.pick(
                    "o fabricante do chip",
                    "the chip maker",
                    "el fabricante del chip"
                ),
                locale.pick(
                    "não costuma vir com esta placa de vídeo",
                    "does not usually come with this graphics card",
                    "no suele venir con esta tarjeta gráfica",
                ),
                locale.pick(
                    "; um jogo pode estranhar a combinação",
                    "; a game may find the combination odd",
                    "; un juego puede extrañar la combinación",
                )
            ),
            Self::NoGpu => locale
                .pick(
                    "sem `gpu_identity`, os jogos veem o nome da placa de vídeo do computador",
                    "without `gpu_identity`, games see the computer's graphics card name",
                    "sin `gpu_identity`, los juegos ven el nombre de la tarjeta gráfica del ordenador",
                )
                .to_owned(),
            Self::UnknownKey(key) => format!(
                "`{}`: {}",
                key.escape_default(),
                locale.pick(
                    "chave desconhecida, ignorada",
                    "unknown key, ignored",
                    "clave desconocida, ignorada",
                )
            ),
        }
    }
}

/// Chip makers (`ro.soc.manufacturer`) and the words their graphics card
/// names carry, from `devices.json`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Family {
    pub soc_manufacturers: Vec<String>,
    pub gpu_words: Vec<String>,
}

pub(crate) fn families() -> &'static [Family] {
    static FAMILIES: OnceLock<Vec<Family>> = OnceLock::new();
    FAMILIES.get_or_init(|| {
        let root: Value = serde_json::from_str(BUILT_IN).unwrap_or_default();
        let words = |family: &Value, key: &str| -> Vec<String> {
            family[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        };
        root["families"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|family| Family {
                soc_manufacturers: words(family, "soc_manufacturer"),
                gpu_words: words(family, "gpu"),
            })
            .collect()
    })
}

fn names_word(gpu: &str, words: &[String]) -> bool {
    let gpu = gpu.to_ascii_lowercase();
    words
        .iter()
        .any(|word| gpu.contains(&word.to_ascii_lowercase()))
}

/// Whether the chip maker and the graphics card name of `device` go
/// together. A maker or a name of no known family is not judged.
pub(crate) fn coherent(families: &[Family], device: &Device) -> bool {
    let (Some(soc), Some(identity)) = (
        device.property("ro.soc.manufacturer"),
        device.gpu_identity.as_ref(),
    ) else {
        return true;
    };
    let maker = families.iter().find(|family| {
        family
            .soc_manufacturers
            .iter()
            .any(|known| known.eq_ignore_ascii_case(soc))
    });
    let known_gpu = families
        .iter()
        .any(|family| names_word(&identity.name, &family.gpu_words));
    match maker {
        Some(maker) if known_gpu => names_word(&identity.name, &maker.gpu_words),
        _ => true,
    }
}

fn warnings(value: &Value, device: &Device, families: &[Family]) -> Vec<Warning> {
    let mut found: Vec<Warning> = value
        .as_object()
        .into_iter()
        .flat_map(|entry| entry.keys())
        .filter(|key| !MODEL_KEYS.contains(&key.as_str()))
        .map(|key| Warning::UnknownKey(key.clone()))
        .collect();
    match &device.gpu_identity {
        None => found.push(Warning::NoGpu),
        Some(identity) if !coherent(families, device) => found.push(Warning::Family {
            soc: device
                .property("ro.soc.manufacturer")
                .unwrap_or_default()
                .to_owned(),
            gpu: identity.name.clone(),
        }),
        Some(_) => {}
    }
    found
}

/// The built-in file: every model must parse, and ids are unique.
fn parse_built_in(text: &str) -> Result<Vec<Device>, String> {
    let root: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let list = root
        .get("devices")
        .and_then(Value::as_array)
        .ok_or("the \"devices\" list is missing")?;
    let mut devices: Vec<Device> = Vec::new();
    for (index, value) in list.iter().enumerate() {
        let device =
            device(value, false).map_err(|problem| format!("device {}: {problem:?}", index + 1))?;
        if devices.iter().any(|known| known.id == device.id) {
            return Err(format!("device {}: id", index + 1));
        }
        devices.push(device);
    }
    Ok(devices)
}

/// One model of a file, or why it is refused. `custom`: from the user's
/// file.
fn device(value: &Value, custom: bool) -> Result<Device, Problem> {
    if !value.is_object() {
        return Err(Problem::NotObject);
    }
    let id = value
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| valid_id(id))
        .ok_or(Problem::Id)?;
    let labels = value
        .get("label")
        .and_then(localized)
        .ok_or(Problem::Label)?;
    let good_for = match value.get("good_for") {
        None => None,
        Some(texts) => Some(localized(texts).ok_or(Problem::GoodFor)?),
    };
    let given = value
        .get("properties")
        .and_then(Value::as_object)
        .ok_or(Problem::Properties)?;
    if let Some(key) = given
        .keys()
        .find(|key| !RAMDISK_KEYS.contains(&key.as_str()) && !VENDOR_KEYS.contains(&key.as_str()))
    {
        return Err(Problem::UnknownProperty(key.clone()));
    }
    let mut properties = Vec::new();
    for (key, required) in RAMDISK_KEYS
        .iter()
        .map(|key| (*key, true))
        .chain(VENDOR_KEYS.iter().map(|key| (*key, false)))
    {
        match given.get(key) {
            Some(value) => {
                let value = value
                    .as_str()
                    .ok_or(Problem::Value(key, ValueFault::NotText))?;
                if let Some(fault) = value_fault(key, value) {
                    return Err(Problem::Value(key, fault));
                }
                properties.push((key.to_owned(), value.to_owned()));
            }
            None if required => return Err(Problem::MissingProperty(key)),
            None => {}
        }
    }
    let gpu_identity = match value.get("gpu_identity") {
        None => None,
        Some(identity) => {
            let identity = super::gpu_identity(identity).ok_or(Problem::GpuIdentity)?;
            if identity.vendor_id.is_some() || identity.device_id.is_some() {
                return Err(Problem::GpuIds);
            }
            Some(identity)
        }
    };
    if let Some(comment) = value.get("comment") {
        comment.as_str().ok_or(Problem::Comment)?;
    }
    Ok(Device {
        id: id.to_owned(),
        labels,
        good_for,
        properties,
        gpu_identity,
        custom,
    })
}

/// A text for every language: one string for all three, or an object with
/// `pt-BR`, `en-US` and `es-ES`.
fn localized(value: &Value) -> Option<[String; 3]> {
    let text = |text: &Value| {
        text.as_str()
            .filter(|text| valid_text(text))
            .map(|text| text.trim().to_owned())
    };
    match value {
        Value::String(_) => {
            let one = text(value)?;
            Some([one.clone(), one.clone(), one])
        }
        Value::Object(texts) => Some([
            text(texts.get("pt-BR")?)?,
            text(texts.get("en-US")?)?,
            text(texts.get("es-ES")?)?,
        ]),
        _ => None,
    }
}

/// The id for a comment line of a property file.
fn safe_id(device: &Device) -> &str {
    if valid_id(&device.id) {
        &device.id
    } else {
        "-"
    }
}

/// The text of the first-stage ramdisk's property file for `device` on an
/// image whose build fingerprint is `fingerprint`.
pub(crate) fn ramdisk_build_prop(device: &Device, fingerprint: &str) -> String {
    let mut text = format!(
        "# RustEmuDroid device model {}\n# The image's own build fingerprint, kept as it is.\nro.build.fingerprint={fingerprint}\n",
        safe_id(device)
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
        out.push_str(&format!(
            "# RustEmuDroid device model {}\n",
            safe_id(device)
        ));
        for line in missing {
            out.push_str(&line);
        }
    }
    out
}

#[cfg(test)]
mod tests;
