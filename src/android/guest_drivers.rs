//! Corrected graphics drivers inside Android, in a copy of the image's vendor
//! partition that belongs to the profile.
//!
//! Four faults of the Android image's own graphics drivers stop games or
//! spoil their image:
//!
//! - **Vulkan descriptor updates.** A game may update a descriptor set with
//!   sampler-only entries and leave the image view of each entry undefined,
//!   as the Vulkan specification allows. Android's Vulkan driver passes that
//!   undefined value on to the engine as an object, and the engine ends when
//!   it cannot find it. The corrected driver clears every field the
//!   descriptor type does not use before it encodes the update.
//! - **Half-float colour targets in OpenGL ES 2.** With the half-float colour
//!   buffer extension, which Android advertises, an RGB or RGBA texture of
//!   type `HALF_FLOAT_OES` can be drawn into. Android's encoder library
//!   reports such a framebuffer as incomplete and drops every draw into it, so
//!   the game shows a black scene. The corrected library accepts it.
//! - **Context flags of 0.** A game may ask `eglCreateContext` for an
//!   OpenGL ES context with `EGL_CONTEXT_FLAGS_KHR` set to 0, which
//!   `EGL_KHR_create_context` allows. Android's EGL driver refuses any flags
//!   value without one of the defined bits with `EGL_BAD_ATTRIBUTE`; with no
//!   context, the game decides the device is too old and stops. The corrected
//!   driver accepts 0 and still refuses undefined bits.
//! - **ASTC data in 2D array textures.** The engine's OpenGL ES translator
//!   decodes ASTC-compressed textures to RGBA8 for 2D textures only; uploads
//!   into a 2D array texture reach the host driver unchanged, and a host GPU
//!   without ASTC samples them as black (a game's terrain, for example). The
//!   corrected OpenGL ES entry library gives such textures an RGBA8 (or
//!   SRGB8_ALPHA8) format and decodes every ASTC upload into them inside
//!   Android before it is sent. Games on the OpenGL ES layer over Vulkan
//!   do not use this library.
//!
//! The corrected libraries are built from the same driver sources with
//! `native/android/guest-drivers/build-guest-drivers.sh` and kept in that folder with their
//! licences. Android mounts its vendor partition from the image's dynamic
//! partition; the engine also attaches the image's `vendor.img` as a disk of
//! its own. For a profile with a supported image the client writes:
//!
//! - `vendor-qemu.img` in the profile's virtual device folder: a copy of that
//!   disk where the four libraries (and the vendor copy of the mount table) get
//!   new contents. The new bytes are appended at the end of the read-only file
//!   system and only the files' inodes point to them; owner, mode and
//!   security labels stay as they are. The engine attaches a vendor image of
//!   that name in the device folder, read-only, instead of the image's own.
//! - `ramdisk.img` in the profile's `guest-drivers` folder: the image's
//!   first-stage ramdisk, uncompressed, whose mount table mounts `/vendor`
//!   from that disk first and keeps the original entries as the fallback. The
//!   engine gets it through `-ramdisk`; without it Android mounts the image's
//!   own vendor partition and the disk goes unused. The engine reads the
//!   image's modem files from the folder of that ramdisk, so the image's
//!   `data/misc/modem_simulator` is copied next to it.
//!
//! A device model ([`crate::game_profiles::devices`]) uses the same two
//! files: the ramdisk also carries `system/etc/ramdisk/build.prop`, which
//! Android's init reads before the partitions' property files, with the
//! model's product names and the image's own build fingerprint; the copy of
//! the vendor partition gets the model's board and chip names in its
//! `build.prop`. With the corrected drivers switched off, a device model
//! still gets both files, with the image's own libraries.
//!
//! The system partition and its verification data are not touched. Images
//! other than the ones listed in [`SUPPORTED`] are left alone, and so are
//! other runtimes. **Settings → Graphics → Corrected Android graphics
//! drivers** (per profile, on by default) and `RUSTEMUDROID_GUEST_DRIVERS=0`
//! in the client's environment start Android with the image's own drivers.

use std::{
    env,
    ffi::OsStr,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
    time::UNIX_EPOCH,
};

use sha2::{Digest, Sha256};

use super::Locale;
use crate::game_profiles::devices::{self, Device};

/// `0` in the client's environment: Android starts with the image's own drivers.
pub(crate) const SWITCH_VARIABLE: &str = "RUSTEMUDROID_GUEST_DRIVERS";

/// The corrected libraries and where they go in the vendor partition.
const PAYLOAD: &[(&str, &[u8])] = &[
    (
        "/lib64/hw/vulkan.ranchu.so",
        include_bytes!("../../native/android/guest-drivers/x86_64/vulkan.ranchu.so"),
    ),
    (
        "/lib64/libOpenglCodecCommon.so",
        include_bytes!("../../native/android/guest-drivers/x86_64/libOpenglCodecCommon.so"),
    ),
    (
        "/lib64/egl/libEGL_emulation.so",
        include_bytes!("../../native/android/guest-drivers/x86_64/libEGL_emulation.so"),
    ),
    (
        "/lib64/egl/libGLESv2_emulation.so",
        include_bytes!("../../native/android/guest-drivers/x86_64/libGLESv2_emulation.so"),
    ),
];
/// Licences of the corrected libraries, written next to the images.
const NOTICE: &str = include_str!("../../native/android/guest-drivers/NOTICE");

/// Android images the corrected libraries were built for: SHA-256 of the
/// image's `ramdisk.img` and `vendor.img`, a name for the boot details and
/// the build fingerprint Android reports with the image's own product names
/// (kept when a device model changes them).
type Supported = &'static [(&'static str, &'static str, &'static str, &'static str)];
const SUPPORTED: Supported = &[(
    "0f2e694d5a46e4dd8cd92a62bbfb7f1c4de454348fac21104a6c7e140ed989a7",
    "c48efbd2497b0915563f651da0dbe71df8932eea4810f84a207d2678c0c173a8",
    "Android 17 x86_64, build CE2A.260420.051.A2",
    "google/sdk_gphone64_x86_64/emu64xa:17/CE2A.260420.051.A2/16418371:user/release-keys",
)];

/// The newest API level of the older images that run 32-bit apps (Android
/// 11): neither the corrected libraries nor a device model are tried on them.
const OLDER_API: u16 = super::OLDER_ANDROID_API;

/// The first-stage mount table in the ramdisk and its copy in the vendor partition.
const RAMDISK_FSTAB: &str = "first_stage_ramdisk/fstab.ranchu";
const VENDOR_FSTAB: &str = "/etc/fstab.ranchu";
/// The property file first-stage init hands to the second stage, read before
/// any partition's. Written at the ramdisk's root and inside the root init
/// switches to, so it is found whichever root init copies it from.
const RAMDISK_PROPS: [&str; 2] = [
    "system/etc/ramdisk/build.prop",
    "first_stage_ramdisk/system/etc/ramdisk/build.prop",
];
/// The vendor partition's property file.
const VENDOR_PROPS: &str = "/build.prop";
/// The engine attaches the image's `vendor.img` at this PCI slot; its only
/// partition is named `vendor`.
const VENDOR_DEVICE: &str = "/dev/block/pci/pci0000:00/0000:00:07.0/by-name/vendor";

const FOLDER: &str = "guest-drivers";
/// The engine copies the modem's SIM profiles into the virtual device folder
/// from this folder next to the ramdisk it starts with, not from the image's
/// folder. Without them it starts without a modem: Android's radio service
/// then ends every few seconds and the phone process stops responding.
const MODEM_DATA: &str = "data/misc/modem_simulator";
const STATE_FILE: &str = "state.json";
/// Read by the engine from the virtual device folder in place of the image's `vendor.img`.
const VENDOR_FILE: &str = "vendor-qemu.img";

/// Where the profile keeps the corrected files.
struct Places<'a> {
    /// The profile's `guest-drivers` folder: ramdisk, state and licences.
    folder: &'a Path,
    /// The profile's virtual device folder.
    device: &'a Path,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Plan {
    Apply,
    /// Turned off in the profile's settings.
    SettingOff,
    /// Turned off by [`SWITCH_VARIABLE`].
    SwitchedOff,
    Skip,
}

fn plan(stock_runtime: bool, enabled: bool, switch: Option<&OsStr>) -> Plan {
    if !stock_runtime {
        Plan::Skip
    } else if switch.is_some_and(|value| value.to_str().map(str::trim) == Some("0")) {
        Plan::SwitchedOff
    } else if !enabled {
        Plan::SettingOff
    } else {
        Plan::Apply
    }
}

/// What the boot got.
#[derive(Debug, Default)]
pub(crate) struct Outcome {
    /// The line about the graphics drivers for the boot details, if any.
    pub note: Option<String>,
    /// The line about the device model, when one was asked for.
    pub model_note: Option<String>,
    /// The device model Android starts with.
    pub model: Option<String>,
    /// A device model can be given to this profile's Android: false for
    /// other runtimes and images.
    pub model_ready: bool,
}

/// Prepares the engine command. `stock_runtime`: the engine is the SDK's
/// engine or a build of it with the image from `system_dir`. `enabled`: the
/// profile's setting. `model`: the device model to start with, if any.
/// `profile_root`: where the profile keeps its own files; `device`: its
/// virtual device folder.
#[allow(clippy::too_many_arguments)]
pub(crate) fn apply(
    command: &mut Command,
    stock_runtime: bool,
    enabled: bool,
    model: Option<&Device>,
    system_dir: &Path,
    profile_root: &Path,
    device: &Path,
    locale: Locale,
) -> Outcome {
    let plan = plan(
        stock_runtime,
        enabled,
        env::var_os(SWITCH_VARIABLE).as_deref(),
    );
    let folder = profile_root.join(FOLDER);
    apply_with(
        command,
        plan,
        system_dir,
        &Places {
            folder: &folder,
            device,
        },
        &Inputs {
            payload: PAYLOAD,
            model,
            vendor_props: VENDOR_PROPS,
        },
        SUPPORTED,
        locale,
    )
}

/// What goes into the profile's copies.
struct Inputs<'a> {
    /// The corrected libraries (used with [`Plan::Apply`]).
    payload: &'a [(&'a str, &'a [u8])],
    model: Option<&'a Device>,
    /// The vendor partition's property file.
    vendor_props: &'a str,
}

fn apply_with(
    command: &mut Command,
    plan: Plan,
    system_dir: &Path,
    places: &Places,
    inputs: &Inputs,
    supported: Supported,
    locale: Locale,
) -> Outcome {
    let title = locale.pick(
        "Drivers gráficos do Android",
        "Android graphics drivers",
        "Controladores gráficos de Android",
    );
    let off_note = match plan {
        Plan::Apply | Plan::Skip => None,
        Plan::SettingOff => Some(format!(
            "{title}: {}",
            locale.pick(
                "os da imagem (desligado nas Configurações)",
                "the image's own (switched off in Settings)",
                "los de la imagen (desactivado en la Configuración)",
            )
        )),
        Plan::SwitchedOff => Some(format!(
            "{title}: {}",
            locale.pick(
                "os da imagem (desligado por RUSTEMUDROID_GUEST_DRIVERS=0)",
                "the image's own (switched off by RUSTEMUDROID_GUEST_DRIVERS=0)",
                "los de la imagen (desactivado por RUSTEMUDROID_GUEST_DRIVERS=0)",
            )
        )),
    };
    let model = inputs.model;
    let unavailable = |reason: &str| {
        model.map(|device| {
            format!(
                "{}: {} ({}): {reason}",
                locale.pick(
                    "Modelo do aparelho",
                    "Device model",
                    "Modelo del dispositivo"
                ),
                locale.pick(
                    "o da imagem do Android",
                    "the Android image's own",
                    "el de la imagen de Android",
                ),
                device.label(locale)
            )
        })
    };
    if plan == Plan::Skip {
        return Outcome {
            model_note: unavailable(locale.pick(
                "este motor não permite trocá-lo",
                "this engine does not allow changing it",
                "este motor no permite cambiarlo",
            )),
            ..Outcome::default()
        };
    }
    let payload: &[(&str, &[u8])] = if plan == Plan::Apply {
        inputs.payload
    } else {
        &[]
    };
    // An older Android (the optional Android 11 image, for 32-bit apps): the
    // corrected libraries and the ramdisk's property file are made for
    // Android 17. Said without reading the image's disks.
    if let Some(api) = super::image_api_level(system_dir).filter(|&api| api <= OLDER_API) {
        withdraw(places);
        let android = super::android_name(api);
        return Outcome {
            note: off_note.or_else(|| {
                Some(format!(
                    "{title}: {} ({android}, API {api})",
                    locale.pick(
                        "os da imagem; as correções são feitas para o Android 17 e esta imagem é mais antiga",
                        "the image's own; the corrections are made for Android 17 and this image is older",
                        "los de la imagen; las correcciones están hechas para Android 17 y esta imagen es más antigua",
                    )
                ))
            }),
            model_note: unavailable(&format!(
                "{android}: {}",
                locale.pick(
                    "o modelo do aparelho é feito para o Android 17",
                    "device models are made for Android 17",
                    "los modelos de dispositivo están hechos para Android 17",
                )
            )),
            ..Outcome::default()
        };
    }
    if payload.is_empty() && model.is_none() {
        withdraw(places);
        return Outcome {
            note: off_note,
            model_ready: true,
            ..Outcome::default()
        };
    }
    match prepare(system_dir, places, payload, inputs, supported) {
        Ok(Prepared::Ready {
            ramdisk,
            vendor,
            image,
        }) => {
            // Without the modem's files the boot still goes on, as with an
            // older client.
            let _ = copy_modem_data(system_dir, places.folder);
            command.arg("-ramdisk").arg(&ramdisk);
            Outcome {
                note: off_note.or_else(|| {
                    Some(format!(
                        "{title}: {} ({image}): {}",
                        locale.pick(
                            "versão corrigida do Vulkan e do OpenGL ES",
                            "corrected Vulkan and OpenGL ES versions",
                            "versión corregida de Vulkan y OpenGL ES",
                        ),
                        vendor.display()
                    ))
                }),
                model_note: model.map(|device| device.describe(locale)),
                model: model.map(|device| device.id.clone()),
                model_ready: true,
            }
        }
        Ok(Prepared::Unsupported) => {
            withdraw(places);
            Outcome {
                note: off_note.or_else(|| {
                    Some(format!(
                        "{title}: {}",
                        locale.pick(
                            "os da imagem (não há correção para esta imagem do Android)",
                            "the image's own (no correction for this Android image)",
                            "los de la imagen (no hay corrección para esta imagen de Android)",
                        )
                    ))
                }),
                model_note: unavailable(locale.pick(
                    "esta imagem do Android não é uma das que o cliente conhece",
                    "this Android image is not one the client knows",
                    "esta imagen de Android no es una de las que conoce el cliente",
                )),
                ..Outcome::default()
            }
        }
        Err(error) => {
            withdraw(places);
            Outcome {
                note: Some(format!(
                    "{title}: {}: {error}",
                    locale.pick(
                        "os da imagem, a cópia corrigida não pôde ser preparada",
                        "the image's own, the corrected copy could not be prepared",
                        "los de la imagen, no se pudo preparar la copia corregida",
                    )
                )),
                model_note: unavailable(&error),
                ..Outcome::default()
            }
        }
    }
}

/// Removes the corrected vendor disk this client wrote, so the device folder
/// holds only what the engine would have without it. A `vendor-qemu.img` the
/// client did not write (no state file) stays.
fn withdraw(places: &Places) {
    let state = places.folder.join(STATE_FILE);
    if state.is_file() {
        let _ = fs::remove_file(places.device.join(VENDOR_FILE));
        let _ = fs::remove_file(state);
    }
}

enum Prepared {
    Ready {
        ramdisk: PathBuf,
        vendor: PathBuf,
        image: &'static str,
    },
    Unsupported,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Stamp {
    len: u64,
    modified: u128,
}

fn stamp(path: &Path) -> io::Result<Stamp> {
    let metadata = fs::metadata(path)?;
    let modified = metadata
        .modified()?
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_nanos());
    Ok(Stamp {
        len: metadata.len(),
        modified,
    })
}

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn payload_hash(payload: &[(&str, &[u8])], model: Option<&Device>) -> String {
    let mut hash = Sha256::new();
    for (path, bytes) in payload {
        hash.update(path.as_bytes());
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    }
    if let Some(device) = model {
        hash.update(b"device model\0");
        for (key, value) in &device.properties {
            hash.update(format!("{key}={value}\n").as_bytes());
        }
    }
    format!("{:x}", hash.finalize())
}

/// What the folder holds, so a boot with unchanged inputs reuses the files
/// without reading the image again.
fn state_text(
    ramdisk: &Stamp,
    vendor: &Stamp,
    payload: &str,
    out_ramdisk: &Stamp,
    out_vendor: &Stamp,
) -> String {
    serde_json::json!({
        "format": 1,
        "payload": payload,
        "image_ramdisk": [ramdisk.len, ramdisk.modified.to_string()],
        "image_vendor": [vendor.len, vendor.modified.to_string()],
        "ramdisk": [out_ramdisk.len, out_ramdisk.modified.to_string()],
        "vendor": [out_vendor.len, out_vendor.modified.to_string()],
    })
    .to_string()
}

fn prepare(
    system_dir: &Path,
    places: &Places,
    payload: &[(&str, &[u8])],
    inputs: &Inputs,
    supported: Supported,
) -> Result<Prepared, String> {
    let folder = places.folder;
    let image_ramdisk = system_dir.join("ramdisk.img");
    let image_vendor = system_dir.join("vendor.img");
    let out_ramdisk = folder.join("ramdisk.img");
    let out_vendor = places.device.join(VENDOR_FILE);
    let (Ok(ramdisk_stamp), Ok(vendor_stamp)) = (stamp(&image_ramdisk), stamp(&image_vendor))
    else {
        return Ok(Prepared::Unsupported);
    };
    let payload_id = payload_hash(payload, inputs.model);
    // The state names the image only after its hashes were found in `supported`.
    let known = |ramdisk: &str, vendor: &str| {
        supported
            .iter()
            .find(|(r, v, _, _)| *r == ramdisk && *v == vendor)
    };
    let label = |ramdisk: &str, vendor: &str| known(ramdisk, vendor).map(|entry| entry.2);
    if let (Ok(state), Ok(out_r), Ok(out_v)) = (
        fs::read_to_string(folder.join(STATE_FILE)),
        stamp(&out_ramdisk),
        stamp(&out_vendor),
    ) && let Some(image) = state
        .lines()
        .next()
        .and_then(|first| first.strip_prefix("image="))
        .and_then(|hashes| hashes.split_once(' '))
        .and_then(|(r, v)| label(r, v))
        && state.lines().nth(1)
            == Some(state_text(&ramdisk_stamp, &vendor_stamp, &payload_id, &out_r, &out_v).as_str())
    {
        return Ok(Prepared::Ready {
            ramdisk: out_ramdisk,
            vendor: out_vendor,
            image,
        });
    }
    let ramdisk_bytes =
        fs::read(&image_ramdisk).map_err(|e| format!("{e}: {}", image_ramdisk.display()))?;
    let vendor_bytes =
        fs::read(&image_vendor).map_err(|e| format!("{e}: {}", image_vendor.display()))?;
    let (ramdisk_hash, vendor_hash) = (sha256_hex(&ramdisk_bytes), sha256_hex(&vendor_bytes));
    let Some(&(_, _, image, fingerprint)) = known(&ramdisk_hash, &vendor_hash) else {
        return Ok(Prepared::Unsupported);
    };
    if out_vendor.exists() && !folder.join(STATE_FILE).is_file() {
        return Err(format!(
            "the profile already has a vendor image of its own: {}",
            out_vendor.display()
        ));
    }
    let ramdisk_props = inputs
        .model
        .map(|device| devices::ramdisk_build_prop(device, fingerprint));
    let (new_ramdisk, fstab) = fixed_ramdisk(&ramdisk_bytes, ramdisk_props.as_deref())?;
    let vendor_props = inputs.model.map(|device| (inputs.vendor_props, device));
    let new_vendor = fixed_vendor(&vendor_bytes, &fstab, payload, vendor_props)?;
    fs::create_dir_all(folder).map_err(|e| format!("{e}: {}", folder.display()))?;
    let io_error = |e: io::Error| format!("{e}: {}", folder.display());
    // The state goes first: from here on the vendor disk counts as ours.
    write_atomically(&folder.join(STATE_FILE), b"writing\n").map_err(io_error)?;
    write_atomically(&out_ramdisk, &new_ramdisk).map_err(io_error)?;
    write_atomically(&out_vendor, &new_vendor)
        .map_err(|e| format!("{e}: {}", out_vendor.display()))?;
    write_atomically(&folder.join("NOTICE.txt"), NOTICE.as_bytes()).map_err(io_error)?;
    let state = format!(
        "image={ramdisk_hash} {vendor_hash}\n{}\n",
        state_text(
            &ramdisk_stamp,
            &vendor_stamp,
            &payload_id,
            &stamp(&out_ramdisk).map_err(io_error)?,
            &stamp(&out_vendor).map_err(io_error)?,
        )
    );
    write_atomically(&folder.join(STATE_FILE), state.as_bytes()).map_err(io_error)?;
    Ok(Prepared::Ready {
        ramdisk: out_ramdisk,
        vendor: out_vendor,
        image,
    })
}

/// Copies the image's [`MODEM_DATA`] folder next to the profile's ramdisk
/// (`folder`), where the engine looks for it. Files already equal are left
/// alone; an image without the folder needs nothing.
fn copy_modem_data(system_dir: &Path, folder: &Path) -> io::Result<()> {
    fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
        fs::create_dir_all(to)?;
        for item in fs::read_dir(from)? {
            let item = item?;
            let (source, target) = (item.path(), to.join(item.file_name()));
            if item.file_type()?.is_dir() {
                copy_tree(&source, &target)?;
            } else {
                let bytes = fs::read(&source)?;
                if fs::read(&target).ok().as_deref() != Some(bytes.as_slice()) {
                    write_atomically(&target, &bytes)?;
                }
            }
        }
        Ok(())
    }
    let source = system_dir.join(MODEM_DATA);
    if !source.is_dir() {
        return Ok(());
    }
    copy_tree(&source, &folder.join(MODEM_DATA))
}

fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let folder = path.parent().unwrap_or(Path::new("."));
    let mut temp = tempfile::Builder::new()
        .prefix(".guest-drivers-")
        .suffix(".tmp")
        .tempfile_in(folder)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(path).map_err(|error| error.error)?;
    Ok(())
}

// ------------------------------------------------------------------ ramdisk

/// The ramdisk with `/vendor` mounted from the vendor disk first (and, for a
/// device model, its property file `props`), written as an uncompressed
/// archive the kernel unpacks as it is, and the new mount table.
fn fixed_ramdisk(image: &[u8], props: Option<&str>) -> Result<(Vec<u8>, String), String> {
    let raw = lz4_legacy(image)?;
    let mut entries = cpio_entries(&raw)?;
    if let Some(props) = props {
        add_ramdisk_props(&mut entries, props)?;
    }
    let mut fstab = None;
    for entry in &mut entries {
        if entry.name == RAMDISK_FSTAB {
            let text = std::str::from_utf8(&entry.data).map_err(|e| e.to_string())?;
            let fixed = fixed_fstab(text)?;
            entry.data = fixed.clone().into_bytes();
            fstab = Some(fixed);
        }
    }
    let fstab = fstab.ok_or("the ramdisk has no first-stage mount table")?;
    Ok((cpio_write(&entries), fstab))
}

/// Adds the property file, and the folders on its way, before the last
/// archive's end marker: entries after a marker belong to the next archive.
fn add_ramdisk_props(entries: &mut Vec<CpioEntry>, props: &str) -> Result<(), String> {
    let template = entries
        .iter()
        .find(|entry| entry.name == RAMDISK_FSTAB)
        .map(|entry| entry.fields)
        .ok_or("the ramdisk has no first-stage mount table")?;
    let end = entries
        .iter()
        .rposition(|entry| entry.name == "TRAILER!!!")
        .unwrap_or(entries.len());
    let mut inode = entries
        .iter()
        .map(|entry| entry.fields[0])
        .max()
        .unwrap_or(0);
    let mut added: Vec<CpioEntry> = Vec::new();
    for path in RAMDISK_PROPS {
        let parts: Vec<&str> = path.split('/').collect();
        for depth in 1..=parts.len() {
            let name = parts[..depth].join("/");
            let file = depth == parts.len();
            if entries.iter().chain(&added).any(|entry| entry.name == name) {
                if file {
                    return Err(format!("the ramdisk already has {name}"));
                }
                continue;
            }
            inode += 1;
            let mut fields = template;
            fields[0] = inode;
            fields[1] = if file { 0o100644 } else { 0o040755 };
            fields[4] = if file { 1 } else { 2 };
            added.push(CpioEntry {
                fields,
                name,
                data: if file {
                    props.as_bytes().to_vec()
                } else {
                    Vec::new()
                },
            });
        }
    }
    entries.splice(end..end, added);
    Ok(())
}

fn fixed_fstab(text: &str) -> Result<String, String> {
    let mut out = String::with_capacity(text.len() + 128);
    let mut done = false;
    for line in text.lines() {
        let fields: Vec<_> = line.split_whitespace().collect();
        if !done
            && fields.len() >= 5
            && fields[0] == "vendor"
            && fields[1] == "/vendor"
            && fields[4].split(',').any(|flag| flag == "logical")
        {
            out.push_str(VENDOR_DEVICE);
            out.push_str(" /vendor erofs ro wait,first_stage_mount\n");
            done = true;
        }
        out.push_str(line);
        out.push('\n');
    }
    if done {
        Ok(out)
    } else {
        Err("the mount table has no logical vendor entry".into())
    }
}

/// The kernel's legacy LZ4 frame: a magic number, then blocks with a 32-bit
/// length each; several frames may follow one another.
fn lz4_legacy(data: &[u8]) -> Result<Vec<u8>, String> {
    const MAGIC: u32 = 0x184C_2102;
    let word = |at: usize| -> Option<u32> {
        data.get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    if word(0) != Some(MAGIC) {
        return Err("the ramdisk is not in the expected compressed format".into());
    }
    let mut at = 4;
    let mut out = Vec::with_capacity(data.len() * 3);
    while let Some(length) = word(at) {
        at += 4;
        if length == MAGIC {
            continue;
        }
        let length = length as usize;
        if length == 0 || at + length > data.len() {
            break;
        }
        lz4_block(&data[at..at + length], &mut out)?;
        at += length;
    }
    Ok(out)
}

fn lz4_block(src: &[u8], out: &mut Vec<u8>) -> Result<(), String> {
    let bad = || "damaged compressed block in the ramdisk".to_owned();
    let mut i = 0;
    let read_len = |i: &mut usize, mut value: usize| -> Result<usize, String> {
        loop {
            let byte = *src.get(*i).ok_or_else(bad)?;
            *i += 1;
            value += byte as usize;
            if byte != 255 {
                return Ok(value);
            }
        }
    };
    while i < src.len() {
        let token = src[i];
        i += 1;
        let mut literals = (token >> 4) as usize;
        if literals == 15 {
            literals = read_len(&mut i, literals)?;
        }
        out.extend_from_slice(src.get(i..i + literals).ok_or_else(bad)?);
        i += literals;
        if i >= src.len() {
            break;
        }
        let offset = u16::from_le_bytes([src[i], *src.get(i + 1).ok_or_else(bad)?]) as usize;
        i += 2;
        let mut length = (token & 15) as usize;
        if length == 15 {
            length = read_len(&mut i, length)?;
        }
        length += 4;
        if offset == 0 || offset > out.len() {
            return Err(bad());
        }
        let start = out.len() - offset;
        for k in 0..length {
            let byte = out[start + k];
            out.push(byte);
        }
    }
    Ok(())
}

struct CpioEntry {
    /// The 13 header fields of the "newc" format, in order.
    fields: [u32; 13],
    name: String,
    data: Vec<u8>,
}

fn cpio_entries(raw: &[u8]) -> Result<Vec<CpioEntry>, String> {
    let bad = || "damaged archive in the ramdisk".to_owned();
    let mut entries = Vec::new();
    let mut at = 0;
    while at + 110 <= raw.len() {
        if &raw[at..at + 6] != b"070701" {
            // Padding between concatenated archives.
            at += 4;
            continue;
        }
        let mut fields = [0u32; 13];
        for (k, field) in fields.iter_mut().enumerate() {
            let hex =
                std::str::from_utf8(&raw[at + 6 + 8 * k..at + 14 + 8 * k]).map_err(|_| bad())?;
            *field = u32::from_str_radix(hex, 16).map_err(|_| bad())?;
        }
        let (size, name_size) = (fields[6] as usize, fields[11] as usize);
        let name_bytes = raw.get(at + 110..at + 110 + name_size).ok_or_else(bad)?;
        let name = String::from_utf8_lossy(name_bytes.strip_suffix(b"\0").unwrap_or(name_bytes))
            .into_owned();
        at = (at + 110 + name_size + 3) & !3;
        let data = raw.get(at..at + size).ok_or_else(bad)?.to_vec();
        at = (at + size + 3) & !3;
        entries.push(CpioEntry { fields, name, data });
    }
    if entries.is_empty() {
        return Err(bad());
    }
    Ok(entries)
}

fn cpio_write(entries: &[CpioEntry]) -> Vec<u8> {
    let mut out = Vec::new();
    for entry in entries {
        let mut fields = entry.fields;
        fields[6] = entry.data.len() as u32;
        fields[11] = entry.name.len() as u32 + 1;
        out.extend_from_slice(b"070701");
        for field in fields {
            out.extend_from_slice(format!("{field:08X}").as_bytes());
        }
        out.extend_from_slice(entry.name.as_bytes());
        out.push(0);
        out.resize(out.len().next_multiple_of(4), 0);
        out.extend_from_slice(&entry.data);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    out.resize(out.len().next_multiple_of(512), 0);
    out
}

// ------------------------------------------------------------------ vendor disk

/// `props`: the vendor partition's property file and the device model whose
/// board and chip names go in it.
fn fixed_vendor(
    disk: &[u8],
    fstab: &str,
    payload: &[(&str, &[u8])],
    props: Option<(&str, &Device)>,
) -> Result<Vec<u8>, String> {
    let partition = gpt_partition(disk)?;
    let mut fs = Erofs::open(disk[partition.clone()].to_vec())?;
    fs.replace(VENDOR_FSTAB, fstab.as_bytes())?;
    for (path, bytes) in payload {
        fs.replace(path, bytes)?;
    }
    if let Some((path, device)) = props {
        let inode = fs.inode(fs.lookup(path)?)?;
        let original = fs.contents(&inode)?;
        let text = std::str::from_utf8(&original)
            .map_err(|_| format!("vendor partition: {path} is not text"))?;
        fs.replace(path, devices::vendor_build_prop(text, device).as_bytes())?;
    }
    fs.seal();
    gpt_rebuild(disk, &fs.image)
}

const SECTOR: usize = 512;

fn le_u32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn le_u64(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap())
}

/// The byte range of the disk's first partition (the vendor disk has one).
fn gpt_partition(disk: &[u8]) -> Result<std::ops::Range<usize>, String> {
    let bad = || "the vendor disk has no partition table of the expected kind".to_owned();
    let header = disk.get(SECTOR..2 * SECTOR).ok_or_else(bad)?;
    if &header[..8] != b"EFI PART" {
        return Err(bad());
    }
    let entries = le_u64(header, 72) as usize * SECTOR;
    let entry = disk.get(entries..entries + 128).ok_or_else(bad)?;
    let (first, last) = (le_u64(entry, 32) as usize, le_u64(entry, 40) as usize);
    let range = first * SECTOR..(last + 1) * SECTOR;
    if first == 0 || last < first || range.end > disk.len() {
        return Err(bad());
    }
    Ok(range)
}

/// The disk again with its single partition holding `fs`, grown to fit it
/// (whole MiB), and both partition tables updated.
fn gpt_rebuild(disk: &[u8], fs: &[u8]) -> Result<Vec<u8>, String> {
    let header = &disk[SECTOR..SECTOR + 92];
    let (count, size) = (le_u32(header, 80) as usize, le_u32(header, 84) as usize);
    let partition = gpt_partition(disk)?;
    let (first, last) = (partition.start / SECTOR, partition.end / SECTOR - 1);
    let tail = disk.len() / SECTOR - (last + 1);
    let mib = (1 << 20) / SECTOR;
    let sectors = (last - first + 1).max(fs.len().div_ceil(SECTOR).div_ceil(mib) * mib);
    let new_last = first + sectors - 1;
    let total = new_last + 1 + tail;
    let table_bytes = count * size;
    let table_sectors = table_bytes.div_ceil(SECTOR);
    if 2 + table_sectors > first || tail < table_sectors + 1 {
        return Err("unexpected layout of the vendor disk".into());
    }
    let mut out = Vec::with_capacity(total * SECTOR);
    out.extend_from_slice(&disk[..first * SECTOR]);
    out.extend_from_slice(fs);
    out.resize(total * SECTOR, 0);
    let mut table = disk[2 * SECTOR..2 * SECTOR + table_bytes].to_vec();
    table[40..48].copy_from_slice(&(new_last as u64).to_le_bytes());
    let table_crc = crc32(&table);
    let make_header = |mine: usize, other: usize, table_at: usize| {
        let mut h = disk[SECTOR..SECTOR + 92].to_vec();
        h[16..20].fill(0);
        h[24..32].copy_from_slice(&(mine as u64).to_le_bytes());
        h[32..40].copy_from_slice(&(other as u64).to_le_bytes());
        h[48..56].copy_from_slice(&((total - 2 - table_sectors) as u64).to_le_bytes());
        h[72..80].copy_from_slice(&(table_at as u64).to_le_bytes());
        h[88..92].copy_from_slice(&table_crc.to_le_bytes());
        let crc = crc32(&h);
        h[16..20].copy_from_slice(&crc.to_le_bytes());
        h
    };
    let backup_table = total - 1 - table_sectors;
    let primary = make_header(1, total - 1, 2);
    let backup = make_header(total - 1, 1, backup_table);
    out[SECTOR..SECTOR + 92].copy_from_slice(&primary);
    out[SECTOR + 92..2 * SECTOR].fill(0);
    out[2 * SECTOR..2 * SECTOR + table_bytes].copy_from_slice(&table);
    out[backup_table * SECTOR..backup_table * SECTOR + table_bytes].copy_from_slice(&table);
    out[(total - 1) * SECTOR..(total - 1) * SECTOR + 92].copy_from_slice(&backup);
    // The protective partition of the first sector covers the whole disk.
    let protective = u32::try_from(total - 1).unwrap_or(u32::MAX);
    out[446 + 12..446 + 16].copy_from_slice(&protective.to_le_bytes());
    Ok(out)
}

fn crc32(bytes: &[u8]) -> u32 {
    crc(bytes, 0xEDB8_8320) ^ 0xFFFF_FFFF
}

/// The read-only file system's superblock checksum: CRC-32C without the final inversion.
fn crc32c_raw(bytes: &[u8]) -> u32 {
    crc(bytes, 0x82F6_3B78)
}

fn crc(bytes: &[u8], polynomial: u32) -> u32 {
    let mut value = 0xFFFF_FFFFu32;
    for &byte in bytes {
        value ^= byte as u32;
        for _ in 0..8 {
            value = if value & 1 != 0 {
                (value >> 1) ^ polynomial
            } else {
                value >> 1
            };
        }
    }
    value
}

/// The read-only file system of the vendor partition, just enough to give
/// existing regular files new contents.
struct Erofs {
    image: Vec<u8>,
    block: usize,
    blocks: u32,
    meta: usize,
    root: u64,
    checksum: bool,
}

const SUPER: usize = 1024;
const MAGIC: u32 = 0xE0F5_E1E2;
/// Superblock checksum (compatible feature).
const COMPAT_CHECKSUM: u32 = 0x1;
/// Incompatible features this code understands: zero padding, compression
/// settings / big clusters, chunked files, device table / second head, tail packing,
/// fragments / deduplication, xattr prefixes. 48-bit addresses and metadata
/// boxes change the inode layout and are refused.
const INCOMPAT_KNOWN: u32 = 0x7F;
const LAYOUT_FLAT_PLAIN: u16 = 0;
const LAYOUT_FLAT_INLINE: u16 = 2;

struct Inode {
    at: usize,
    extended: bool,
    layout: u16,
    mode: u16,
    size: u64,
    start: u32,
    header: usize,
}

impl Erofs {
    fn open(image: Vec<u8>) -> Result<Self, String> {
        let bad = |what: &str| format!("vendor partition: {what}");
        if image.len() < SUPER + 128 || le_u32(&image, SUPER) != MAGIC {
            return Err(bad("not the expected read-only file system"));
        }
        let bits = image[SUPER + 12];
        if !(9..=16).contains(&bits) {
            return Err(bad("unexpected block size"));
        }
        let block = 1usize << bits;
        let incompat = le_u32(&image, SUPER + 80);
        if incompat & !INCOMPAT_KNOWN != 0
            || u16::from_le_bytes([image[SUPER + 86], image[SUPER + 87]]) != 0
        {
            return Err(bad("unsupported features"));
        }
        let compat = le_u32(&image, SUPER + 8);
        let blocks = le_u32(&image, SUPER + 36);
        if blocks as usize * block > image.len() {
            return Err(bad("shorter than its block count"));
        }
        let mut fs = Self {
            root: u16::from_le_bytes([image[SUPER + 14], image[SUPER + 15]]) as u64,
            meta: le_u32(&image, SUPER + 40) as usize * block,
            checksum: compat & COMPAT_CHECKSUM != 0,
            image,
            block,
            blocks,
        };
        if fs.checksum && fs.superblock_checksum() != le_u32(&fs.image, SUPER + 4) {
            return Err(bad("superblock checksum does not match"));
        }
        fs.image.truncate(blocks as usize * block);
        Ok(fs)
    }

    fn superblock_checksum(&self) -> u32 {
        let mut sb = self.image[SUPER..self.block.max(SUPER + 128)].to_vec();
        sb[4..8].fill(0);
        crc32c_raw(&sb)
    }

    fn inode(&self, nid: u64) -> Result<Inode, String> {
        let at = self.meta + nid as usize * 32;
        let i = self
            .image
            .get(at..at + 64)
            .ok_or("vendor partition: inode out of range")?;
        let format = u16::from_le_bytes([i[0], i[1]]);
        let extended = format & 1 != 0;
        let xattr_count = u16::from_le_bytes([i[2], i[3]]) as usize;
        let mode = u16::from_le_bytes([i[4], i[5]]);
        let size = if extended {
            le_u64(i, 8)
        } else {
            le_u32(i, 8) as u64
        };
        let start = le_u32(i, 16);
        let xattrs = if xattr_count == 0 {
            0
        } else {
            12 + (xattr_count - 1) * 4
        };
        Ok(Inode {
            at,
            extended,
            layout: (format >> 1) & 7,
            mode,
            size,
            start,
            header: if extended { 64 } else { 32 } + xattrs,
        })
    }

    fn contents(&self, inode: &Inode) -> Result<Vec<u8>, String> {
        let size = inode.size as usize;
        let start = inode.start as usize * self.block;
        let range = |from: usize, len: usize| {
            self.image
                .get(from..from + len)
                .ok_or("vendor partition: data out of range".to_owned())
        };
        match inode.layout {
            LAYOUT_FLAT_PLAIN => Ok(range(start, size)?.to_vec()),
            LAYOUT_FLAT_INLINE => {
                let full = size / self.block * self.block;
                // A file that fits in its inode's tail has no block address.
                let mut data = if full == 0 {
                    Vec::new()
                } else {
                    range(start, full)?.to_vec()
                };
                data.extend_from_slice(range(inode.at + inode.header, size - full)?);
                Ok(data)
            }
            _ => Err("vendor partition: a directory in an unexpected layout".into()),
        }
    }

    fn lookup(&self, path: &str) -> Result<u64, String> {
        let mut nid = self.root;
        for part in path.split('/').filter(|part| !part.is_empty()) {
            let inode = self.inode(nid)?;
            if inode.mode & 0o170000 != 0o040000 {
                return Err(format!(
                    "vendor partition: {path}: not a directory on the way"
                ));
            }
            let data = self.contents(&inode)?;
            nid = self
                .find_entry(&data, part)
                .ok_or_else(|| format!("vendor partition: {path} not found"))?;
        }
        Ok(nid)
    }

    fn find_entry(&self, data: &[u8], name: &str) -> Option<u64> {
        for block in data.chunks(self.block) {
            let first_name = u16::from_le_bytes([*block.get(8)?, *block.get(9)?]) as usize;
            let count = first_name / 12;
            for k in 0..count {
                let entry = block.get(k * 12..k * 12 + 12)?;
                let nid = le_u64(entry, 0);
                let from = u16::from_le_bytes([entry[8], entry[9]]) as usize;
                let to = if k + 1 < count {
                    u16::from_le_bytes([block[(k + 1) * 12 + 8], block[(k + 1) * 12 + 9]]) as usize
                } else {
                    block.len()
                };
                let raw = block.get(from..to)?;
                let raw = raw.split(|byte| *byte == 0).next().unwrap_or(raw);
                if raw == name.as_bytes() {
                    return Some(nid);
                }
            }
        }
        None
    }

    /// Appends `contents` as whole blocks at the end and points the file's
    /// inode at them, stored without compression.
    fn replace(&mut self, path: &str, contents: &[u8]) -> Result<(), String> {
        let inode = self.inode(self.lookup(path)?)?;
        if inode.mode & 0o170000 != 0o100000 {
            return Err(format!("vendor partition: {path} is not a regular file"));
        }
        if !inode.extended && u32::try_from(contents.len()).is_err() {
            return Err(format!("vendor partition: {path}: too large"));
        }
        let start = self.blocks;
        let blocks = u32::try_from(contents.len().div_ceil(self.block))
            .ok()
            .and_then(|count| start.checked_add(count))
            .ok_or("vendor partition: too large")?;
        self.image.extend_from_slice(contents);
        self.image.resize(blocks as usize * self.block, 0);
        self.blocks = blocks;
        let at = inode.at;
        let format = u16::from_le_bytes([self.image[at], self.image[at + 1]]);
        let format = (format & !(7 << 1)) | (LAYOUT_FLAT_PLAIN << 1);
        self.image[at..at + 2].copy_from_slice(&format.to_le_bytes());
        if inode.extended {
            self.image[at + 8..at + 16].copy_from_slice(&(contents.len() as u64).to_le_bytes());
        } else {
            self.image[at + 8..at + 12].copy_from_slice(&(contents.len() as u32).to_le_bytes());
        }
        self.image[at + 16..at + 20].copy_from_slice(&start.to_le_bytes());
        Ok(())
    }

    /// Writes the block count and, when the image has one, the checksum.
    fn seal(&mut self) {
        self.image[SUPER + 36..SUPER + 40].copy_from_slice(&self.blocks.to_le_bytes());
        if self.checksum {
            let sum = self.superblock_checksum();
            self.image[SUPER + 4..SUPER + 8].copy_from_slice(&sum.to_le_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    const FIXTURES: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/native/android/guest-drivers/test"
    );
    const LOCALES: [Locale; 3] = [Locale::PtBr, Locale::EnUs, Locale::EsEs];
    const TEST_PAYLOAD: &[(&str, &[u8])] = &[
        ("/lib64/hw/vulkan.ranchu.so", b"corrected vulkan driver"),
        ("/lib64/libOpenglCodecCommon.so", &[7u8; 9000]),
    ];

    fn fixture(name: &str) -> Vec<u8> {
        fs::read(Path::new(FIXTURES).join(name)).unwrap()
    }

    /// A copy of the fixture image in a folder of its own, and its entry for `SUPPORTED`.
    fn image() -> (tempfile::TempDir, Supported) {
        let dir = tempfile::tempdir().unwrap();
        let (ramdisk, vendor) = (fixture("ramdisk.img"), fixture("vendor.img"));
        fs::write(dir.path().join("ramdisk.img"), &ramdisk).unwrap();
        fs::write(dir.path().join("vendor.img"), &vendor).unwrap();
        let ramdisk: &'static str = sha256_hex(&ramdisk).leak();
        let vendor: &'static str = sha256_hex(&vendor).leak();
        let entry: Supported = Box::leak(Box::new([(ramdisk, vendor, "test image", FINGERPRINT)]));
        (dir, entry)
    }

    fn args(command: &Command) -> Vec<String> {
        command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }

    /// `root`: the profile's folder; its `guest-drivers` and `device` folders are used.
    fn run(
        plan: Plan,
        image: &Path,
        root: &Path,
        payload: &[(&str, &[u8])],
        supported: Supported,
        locale: Locale,
    ) -> (Command, Option<String>) {
        let (command, outcome) = run_model(plan, image, root, payload, None, supported, locale);
        (command, outcome.note)
    }

    /// The fixture's vendor disk has no `build.prop`: a small text file of it
    /// stands in for it.
    const TEST_VENDOR_PROPS: &str = "/lib64/egl/other.txt";
    const FINGERPRINT: &str = "test/test_x86_64/test:17/T1/1:user/release-keys";

    fn run_model(
        plan: Plan,
        image: &Path,
        root: &Path,
        payload: &[(&str, &[u8])],
        model: Option<&Device>,
        supported: Supported,
        locale: Locale,
    ) -> (Command, Outcome) {
        let mut command = Command::new("engine");
        let (folder, device) = (root.join(FOLDER), root.join("device"));
        let outcome = apply_with(
            &mut command,
            plan,
            image,
            &Places {
                folder: &folder,
                device: &device,
            },
            &Inputs {
                payload,
                model,
                vendor_props: TEST_VENDOR_PROPS,
            },
            supported,
            locale,
        );
        (command, outcome)
    }

    #[test]
    fn the_switch_turns_it_off_and_other_runtimes_are_left_alone() {
        assert_eq!(plan(true, true, None), Plan::Apply);
        assert_eq!(plan(true, true, Some(OsStr::new("1"))), Plan::Apply);
        assert_eq!(plan(true, true, Some(OsStr::new(" 0 "))), Plan::SwitchedOff);
        assert_eq!(plan(true, false, None), Plan::SettingOff);
        assert_eq!(plan(true, false, Some(OsStr::new("0"))), Plan::SwitchedOff);
        assert_eq!(plan(false, true, None), Plan::Skip);
        assert_eq!(plan(false, false, Some(OsStr::new("0"))), Plan::Skip);
    }

    #[test]
    fn the_mount_table_mounts_the_vendor_disk_first_and_keeps_the_fallback() {
        let table = "system /system erofs ro wait,logical,avb=vbmeta,first_stage_mount\n\
                     vendor /vendor erofs ro wait,logical,first_stage_mount\n\
                     vendor /vendor ext4 ro,barrier=1 wait,logical,first_stage_mount\n";
        let fixed = fixed_fstab(table).unwrap();
        let lines: Vec<_> = fixed.lines().collect();
        assert_eq!(lines.len(), 4);
        assert!(lines[0].starts_with("system "));
        assert_eq!(
            lines[1],
            format!("{VENDOR_DEVICE} /vendor erofs ro wait,first_stage_mount")
        );
        assert!(lines[2].starts_with("vendor /vendor erofs"));
        assert!(lines[3].starts_with("vendor /vendor ext4"));
        assert!(fixed_fstab("system /system erofs ro wait,logical\n").is_err());
    }

    #[test]
    fn the_ramdisk_is_unpacked_and_written_back_with_the_new_table() {
        let (ramdisk, fstab) = fixed_ramdisk(&fixture("ramdisk.img"), None).unwrap();
        assert!(fstab.contains(VENDOR_DEVICE));
        let entries = cpio_entries(&ramdisk).unwrap();
        let table = entries.iter().find(|e| e.name == RAMDISK_FSTAB).unwrap();
        assert_eq!(table.data, fstab.as_bytes());
        assert!(entries.iter().any(|e| e.name == "TRAILER!!!"));
        // Every other entry keeps its header and contents.
        let original = cpio_entries(&lz4_legacy(&fixture("ramdisk.img")).unwrap()).unwrap();
        assert_eq!(original.len(), entries.len());
        for (a, b) in original.iter().zip(&entries) {
            assert_eq!(a.name, b.name);
            assert_eq!(a.fields[1], b.fields[1], "mode of {}", a.name);
            if a.name != RAMDISK_FSTAB {
                assert_eq!(a.data, b.data);
            }
        }
        assert!(fixed_ramdisk(b"not compressed", None).is_err());
    }

    #[test]
    fn the_vendor_files_get_the_new_contents_and_keep_their_inodes() {
        let disk = fixture("vendor.img");
        let fixed = fixed_vendor(&disk, "new table\n", TEST_PAYLOAD, None).unwrap();
        let partition = gpt_partition(&fixed).unwrap();
        let fs = Erofs::open(fixed[partition.clone()].to_vec()).unwrap();
        let before = Erofs::open(disk[gpt_partition(&disk).unwrap()].to_vec()).unwrap();
        let table: &[u8] = b"new table\n";
        for (path, contents) in TEST_PAYLOAD.iter().copied().chain([(VENDOR_FSTAB, table)]) {
            let nid = fs.lookup(path).unwrap();
            assert_eq!(nid, before.lookup(path).unwrap());
            let inode = fs.inode(nid).unwrap();
            let old = before.inode(nid).unwrap();
            assert_eq!(fs.contents(&inode).unwrap(), contents, "{path}");
            assert_eq!((inode.mode, inode.header), (old.mode, old.header), "{path}");
            assert_eq!(inode.layout, LAYOUT_FLAT_PLAIN);
            // Owner, times and security attributes are untouched.
            let (a, b) = (inode.at, old.at);
            assert_eq!(
                fs.image[a + 20..a + inode.header],
                before.image[b + 20..b + old.header]
            );
        }
        // An untouched file still reads the same.
        let other = fs
            .inode(fs.lookup("/lib64/egl/other.txt").unwrap())
            .unwrap();
        assert_eq!(fs.contents(&other).unwrap(), b"other\n");
        assert_eq!(fs.superblock_checksum(), le_u32(&fs.image, SUPER + 4));
        // Both partition tables are valid and agree.
        let header = &fixed[SECTOR..SECTOR + 92];
        let mut zeroed = header.to_vec();
        zeroed[16..20].fill(0);
        assert_eq!(crc32(&zeroed), le_u32(header, 16));
        let backup = &fixed[fixed.len() - SECTOR..fixed.len() - SECTOR + 92];
        assert_eq!(le_u64(backup, 24) as usize, fixed.len() / SECTOR - 1);
        assert_eq!(le_u32(backup, 88), le_u32(header, 88));
        assert!(partition.end <= fixed.len() - 33 * SECTOR);
        assert!(fixed_vendor(&disk, "t", &[("/lib64/missing.so", b"x")], None).is_err());
        assert!(fixed_vendor(&disk, "t", &[("/lib64", b"x")], None).is_err());
    }

    #[test]
    fn a_damaged_vendor_image_is_refused() {
        let mut disk = fixture("vendor.img");
        let partition = gpt_partition(&disk).unwrap();
        disk[partition.start + SUPER + 36] ^= 1;
        assert!(fixed_vendor(&disk, "t", TEST_PAYLOAD, None).is_err());
        assert!(fixed_vendor(&[0u8; 4096], "t", TEST_PAYLOAD, None).is_err());
    }

    #[test]
    fn a_supported_image_is_prepared_once_and_given_to_the_engine() {
        let (dir, supported) = image();
        let root = dir.path().join("profile");
        let folder = root.join(FOLDER);
        fs::create_dir_all(root.join("device")).unwrap();
        let (command, note) = run(
            Plan::Apply,
            dir.path(),
            &root,
            TEST_PAYLOAD,
            supported,
            Locale::EnUs,
        );
        let note = note.unwrap();
        assert!(note.contains("corrected Vulkan and OpenGL ES"), "{note}");
        assert!(note.contains("test image"), "{note}");
        let ramdisk = folder.join("ramdisk.img");
        let vendor = root.join("device").join(VENDOR_FILE);
        assert_eq!(
            args(&command),
            ["-ramdisk".to_owned(), ramdisk.display().to_string()]
        );
        assert!(vendor.is_file());
        assert!(folder.join("NOTICE.txt").is_file());
        let written = fs::metadata(&vendor).unwrap().modified().unwrap();
        // A second boot reuses the files.
        let (again, _) = run(
            Plan::Apply,
            dir.path(),
            &root,
            TEST_PAYLOAD,
            supported,
            Locale::EnUs,
        );
        assert_eq!(args(&again), args(&command));
        assert_eq!(fs::metadata(&vendor).unwrap().modified().unwrap(), written);
        // Other libraries: the files are written again.
        let other: &[(&str, &[u8])] = &[("/lib64/hw/vulkan.ranchu.so", b"another build")];
        let (third, _) = run(
            Plan::Apply,
            dir.path(),
            &root,
            other,
            supported,
            Locale::EnUs,
        );
        assert_eq!(args(&third), args(&command));
        let disk = fs::read(&vendor).unwrap();
        let fs = Erofs::open(disk[gpt_partition(&disk).unwrap()].to_vec()).unwrap();
        let inode = fs
            .inode(fs.lookup("/lib64/hw/vulkan.ranchu.so").unwrap())
            .unwrap();
        assert_eq!(fs.contents(&inode).unwrap(), b"another build");
        // Switched off: the disk the client wrote goes, the device folder stays.
        let (off, _) = run(
            Plan::SettingOff,
            dir.path(),
            &root,
            TEST_PAYLOAD,
            supported,
            Locale::EnUs,
        );
        assert!(args(&off).is_empty());
        assert!(!vendor.exists() && root.join("device").is_dir());
        // A vendor image the client did not write is never replaced or removed.
        fs::write(&vendor, b"the user's own").unwrap();
        let (mine, note) = run(
            Plan::Apply,
            dir.path(),
            &root,
            TEST_PAYLOAD,
            supported,
            Locale::EnUs,
        );
        assert!(args(&mine).is_empty());
        assert!(note.unwrap().contains("could not be prepared"));
        let _ = run(
            Plan::SettingOff,
            dir.path(),
            &root,
            TEST_PAYLOAD,
            supported,
            Locale::EnUs,
        );
        assert_eq!(fs::read(&vendor).unwrap(), b"the user's own");
    }

    #[test]
    fn the_modem_files_of_the_image_go_next_to_the_ramdisk() {
        let (dir, supported) = image();
        let modem = dir.path().join(MODEM_DATA);
        fs::create_dir_all(modem.join("etc/modem_simulator/files")).unwrap();
        fs::write(modem.join("iccprofile_for_sim0.xml"), b"<IccProfile/>").unwrap();
        fs::write(
            modem.join("etc/modem_simulator/files/numeric_operator.xml"),
            b"<operators/>",
        )
        .unwrap();
        let root = dir.path().join("profile");
        fs::create_dir_all(root.join("device")).unwrap();
        for (plan, payload) in [(Plan::Apply, TEST_PAYLOAD), (Plan::SwitchedOff, &[][..])] {
            // Switched off, a device model still starts from the profile's ramdisk.
            let model = devices::preset("phone-a").filter(|_| plan == Plan::SwitchedOff);
            let (command, _) = run_model(
                plan,
                dir.path(),
                &root,
                payload,
                model,
                supported,
                Locale::EnUs,
            );
            let arguments = args(&command);
            assert_eq!(arguments[0], "-ramdisk", "{plan:?}");
            // The engine takes the modem's files from the ramdisk's folder.
            let next_to = Path::new(&arguments[1]).parent().unwrap().join(MODEM_DATA);
            assert_eq!(
                fs::read(next_to.join("iccprofile_for_sim0.xml")).unwrap(),
                b"<IccProfile/>"
            );
            assert_eq!(
                fs::read(next_to.join("etc/modem_simulator/files/numeric_operator.xml")).unwrap(),
                b"<operators/>"
            );
        }
        // A changed file of the image is copied again.
        fs::write(
            modem.join("iccprofile_for_sim0.xml"),
            b"<IccProfile v=\"2\"/>",
        )
        .unwrap();
        let _ = run(
            Plan::Apply,
            dir.path(),
            &root,
            TEST_PAYLOAD,
            supported,
            Locale::EnUs,
        );
        assert_eq!(
            fs::read(
                root.join(FOLDER)
                    .join(MODEM_DATA)
                    .join("iccprofile_for_sim0.xml")
            )
            .unwrap(),
            b"<IccProfile v=\"2\"/>"
        );
        // An image without the folder: nothing to copy, the boot goes on.
        assert!(copy_modem_data(&dir.path().join("none"), &root.join("x")).is_ok());
        assert!(!root.join("x").exists());
    }

    #[test]
    fn another_image_and_the_switch_leave_the_command_alone_in_three_languages() {
        let (dir, _) = image();
        let root = dir.path().join("profile");
        let folder = root.join(FOLDER);
        let mut texts = Vec::new();
        for locale in LOCALES {
            let (command, note) = run(Plan::Apply, dir.path(), &root, TEST_PAYLOAD, &[], locale);
            assert!(args(&command).is_empty());
            texts.push(note.unwrap());
            let (command, off) = run(
                Plan::SwitchedOff,
                dir.path(),
                &root,
                TEST_PAYLOAD,
                &[],
                locale,
            );
            assert!(off.unwrap().contains(SWITCH_VARIABLE));
            assert!(args(&command).is_empty());
            let (command, off) = run(
                Plan::SettingOff,
                dir.path(),
                &root,
                TEST_PAYLOAD,
                &[],
                locale,
            );
            assert!(off.is_some_and(|note| !note.contains(SWITCH_VARIABLE)));
            assert!(args(&command).is_empty());
        }
        assert!(
            texts[1].contains("no correction for this Android image"),
            "{}",
            texts[1]
        );
        assert!(texts[0] != texts[1] && texts[1] != texts[2] && texts[0] != texts[2]);
        assert!(!folder.exists());
        let (command, note) = run(
            Plan::Skip,
            dir.path(),
            &root,
            TEST_PAYLOAD,
            &[],
            Locale::EnUs,
        );
        assert_eq!(note, None);
        assert!(args(&command).is_empty());
    }

    #[test]
    fn the_android_11_image_keeps_its_own_drivers_and_model_with_a_reason() {
        // Even an image whose disks would match: an older Android is not tried.
        let (dir, supported) = image();
        fs::write(
            dir.path().join("source.properties"),
            "AndroidVersion.ApiLevel=30\nSystemImage.TagId=google_apis_playstore\n",
        )
        .unwrap();
        let root = dir.path().join("profile");
        fs::create_dir_all(root.join("device")).unwrap();
        // What an earlier boot of this profile with a newer image left.
        fs::create_dir_all(root.join(FOLDER)).unwrap();
        fs::write(root.join(FOLDER).join(STATE_FILE), "image=a b\n").unwrap();
        fs::write(root.join("device").join(VENDOR_FILE), b"old copy").unwrap();
        let device = devices::preset("phone-a").unwrap();
        let mut notes = Vec::new();
        for locale in LOCALES {
            let (command, outcome) = run_model(
                Plan::Apply,
                dir.path(),
                &root,
                TEST_PAYLOAD,
                Some(device),
                supported,
                locale,
            );
            assert!(args(&command).is_empty());
            assert!(!outcome.model_ready && outcome.model.is_none());
            let note = outcome.note.unwrap();
            assert!(
                note.contains("Android 11") && note.contains("API 30"),
                "{note}"
            );
            assert!(note.contains("Android 17"), "{note}");
            let model = outcome.model_note.unwrap();
            assert!(model.contains("Android 11"), "{model}");
            notes.push(note);
        }
        assert!(notes[1].contains("the image's own"), "{}", notes[1]);
        assert!(notes[0] != notes[1] && notes[1] != notes[2] && notes[0] != notes[2]);
        // The copy written for the newer image is taken back.
        assert!(!root.join("device").join(VENDOR_FILE).exists());
        // Switched off in Settings: that reason stays.
        let (_, outcome) = run_model(
            Plan::SettingOff,
            dir.path(),
            &root,
            TEST_PAYLOAD,
            Some(device),
            supported,
            Locale::EnUs,
        );
        assert!(outcome.note.unwrap().contains("switched off in Settings"));
        assert!(!outcome.model_ready);
        assert_eq!(super::super::image_api_level(dir.path()), Some(30));
    }

    #[test]
    fn a_folder_that_cannot_be_written_does_not_stop_the_boot() {
        let (dir, supported) = image();
        let blocked = dir.path().join("blocked");
        fs::create_dir_all(&blocked).unwrap();
        fs::write(blocked.join(FOLDER), b"a file where the folder should be").unwrap();
        let (command, note) = run(
            Plan::Apply,
            dir.path(),
            &blocked,
            TEST_PAYLOAD,
            supported,
            Locale::EnUs,
        );
        let note = note.unwrap();
        assert!(note.contains("could not be prepared"), "{note}");
        assert!(args(&command).is_empty());
    }

    #[test]
    fn the_payload_replaces_the_vulkan_gles_and_egl_drivers() {
        let paths: Vec<&str> = PAYLOAD.iter().map(|(path, _)| *path).collect();
        assert_eq!(
            paths,
            [
                "/lib64/hw/vulkan.ranchu.so",
                "/lib64/libOpenglCodecCommon.so",
                "/lib64/egl/libEGL_emulation.so",
                "/lib64/egl/libGLESv2_emulation.so",
            ]
        );
        for (_, bytes) in PAYLOAD {
            assert!(bytes.starts_with(b"ELF"));
        }
    }

    #[test]
    fn the_shipped_libraries_match_their_checksums() {
        let sums = fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/native/android/guest-drivers/SHA256SUMS"
        ))
        .unwrap();
        for (path, bytes) in PAYLOAD {
            let name = path.rsplit('/').next().unwrap();
            let line = format!("{}  x86_64/{name}", sha256_hex(bytes));
            assert!(sums.lines().any(|l| l == line), "{line}");
        }
    }

    #[test]
    fn a_device_model_adds_its_property_files_and_keeps_the_rest() {
        let device = devices::preset("phone-a").unwrap();
        let props = devices::ramdisk_build_prop(device, FINGERPRINT);
        let (ramdisk, _) = fixed_ramdisk(&fixture("ramdisk.img"), Some(&props)).unwrap();
        let entries = cpio_entries(&ramdisk).unwrap();
        let plain = cpio_entries(&fixed_ramdisk(&fixture("ramdisk.img"), None).unwrap().0).unwrap();
        for path in RAMDISK_PROPS {
            let file = entries.iter().find(|e| e.name == path).unwrap();
            assert_eq!(file.data, props.as_bytes());
            assert_eq!(file.fields[1], 0o100644);
            // Every folder on its way comes before it.
            let at = entries.iter().position(|e| e.name == path).unwrap();
            let mut folder = path;
            while let Some((parent, _)) = folder.rsplit_once('/') {
                let index = entries.iter().position(|e| e.name == parent).unwrap();
                assert!(index < at, "{parent}");
                assert_eq!(entries[index].fields[1] & 0o170000, 0o040000, "{parent}");
                folder = parent;
            }
        }
        // Before the end marker, with inodes of their own; nothing else changes.
        assert_eq!(entries.last().unwrap().name, "TRAILER!!!");
        let inodes: BTreeSet<u32> = entries
            .iter()
            .filter(|e| e.name != "TRAILER!!!")
            .map(|e| e.fields[0])
            .collect();
        assert_eq!(
            inodes.len(),
            entries.len() - entries.iter().filter(|e| e.name == "TRAILER!!!").count()
        );
        let kept: Vec<_> = entries
            .iter()
            .filter(|e| plain.iter().any(|p| p.name == e.name))
            .map(|e| (&e.name, &e.data))
            .collect();
        let before: Vec<_> = plain.iter().map(|e| (&e.name, &e.data)).collect();
        assert_eq!(kept, before);
        // The vendor copy gets the board and chip names.
        let disk = fixture("vendor.img");
        let fixed = fixed_vendor(&disk, "t", &[], Some((TEST_VENDOR_PROPS, device))).unwrap();
        let fs = Erofs::open(fixed[gpt_partition(&fixed).unwrap()].to_vec()).unwrap();
        let text = fs
            .contents(&fs.inode(fs.lookup(TEST_VENDOR_PROPS).unwrap()).unwrap())
            .unwrap();
        let text = String::from_utf8(text).unwrap();
        assert!(text.starts_with("other\n"), "{text}");
        assert!(
            text.contains(&format!(
                "\nro.soc.model={}\n",
                device.property("ro.soc.model").unwrap()
            )),
            "{text}"
        );
        assert!(fixed_vendor(&disk, "t", &[], Some(("/missing.prop", device))).is_err());
    }

    #[test]
    fn a_device_model_needs_a_known_image_and_the_stock_engine() {
        let (dir, supported) = image();
        let root = dir.path().join("profile");
        fs::create_dir_all(root.join("device")).unwrap();
        let device = devices::preset("phone-a").unwrap();
        // With the drivers switched off, the model still gets its files.
        for plan in [Plan::Apply, Plan::SettingOff, Plan::SwitchedOff] {
            let (command, outcome) = run_model(
                plan,
                dir.path(),
                &root,
                TEST_PAYLOAD,
                Some(device),
                supported,
                Locale::EnUs,
            );
            assert!(args(&command).contains(&"-ramdisk".to_owned()), "{plan:?}");
            assert_eq!(outcome.model.as_deref(), Some("phone-a"));
            assert!(outcome.model_ready);
            let line = outcome.model_note.unwrap();
            assert!(line.contains("High-end phone A"), "{line}");
            let disk = fs::read(root.join("device").join(VENDOR_FILE)).unwrap();
            let fs = Erofs::open(disk[gpt_partition(&disk).unwrap()].to_vec()).unwrap();
            let driver = fs
                .inode(fs.lookup("/lib64/hw/vulkan.ranchu.so").unwrap())
                .unwrap();
            if plan == Plan::Apply {
                assert_eq!(fs.contents(&driver).unwrap(), b"corrected vulkan driver");
            } else {
                // The image's own library, where it was.
                let stock = fixture("vendor.img");
                let stock = Erofs::open(stock[gpt_partition(&stock).unwrap()].to_vec()).unwrap();
                let own = stock
                    .inode(stock.lookup("/lib64/hw/vulkan.ranchu.so").unwrap())
                    .unwrap();
                assert_eq!(
                    (driver.start, driver.layout),
                    (own.start, own.layout),
                    "{plan:?}"
                );
            }
            let ramdisk = fs::read(root.join(FOLDER).join("ramdisk.img")).unwrap();
            let props = cpio_entries(&ramdisk)
                .unwrap()
                .into_iter()
                .find(|e| e.name == RAMDISK_PROPS[0])
                .unwrap();
            let props = String::from_utf8(props.data).unwrap();
            assert!(props.contains(&format!("ro.build.fingerprint={FINGERPRINT}\n")));
            assert!(props.contains(&format!(
                "\nro.product.model={}\n",
                device.property("ro.product.model").unwrap()
            )));
        }
        // Another model: the files are written again.
        let other = devices::preset("phone-c").unwrap();
        let (_, outcome) = run_model(
            Plan::Apply,
            dir.path(),
            &root,
            TEST_PAYLOAD,
            Some(other),
            supported,
            Locale::EnUs,
        );
        assert_eq!(outcome.model.as_deref(), Some("phone-c"));
        let ramdisk = fs::read(root.join(FOLDER).join("ramdisk.img")).unwrap();
        assert!(String::from_utf8_lossy(&ramdisk).contains(&format!(
            "\nro.product.model={}\n",
            other.property("ro.product.model").unwrap()
        )));
        // No model and the drivers off: nothing is written, a model could apply.
        let (command, outcome) = run_model(
            Plan::SettingOff,
            dir.path(),
            &root,
            TEST_PAYLOAD,
            None,
            supported,
            Locale::EnUs,
        );
        assert!(args(&command).is_empty());
        assert!(outcome.model_ready && outcome.model.is_none() && outcome.model_note.is_none());
        assert!(!root.join("device").join(VENDOR_FILE).exists());
        // An image the client does not know, or another engine: no model.
        for (plan, supported) in [(Plan::Apply, &[][..]), (Plan::Skip, supported)] {
            for locale in LOCALES {
                let (command, outcome) = run_model(
                    plan,
                    dir.path(),
                    &root,
                    TEST_PAYLOAD,
                    Some(device),
                    supported,
                    locale,
                );
                assert!(args(&command).is_empty());
                assert!(!outcome.model_ready && outcome.model.is_none());
                let line = outcome.model_note.unwrap();
                assert!(line.contains(device.label(locale)), "{line}");
            }
        }
    }

    /// Writes the corrected files for a real image: set
    /// `RUSTEMUDROID_TEST_GUEST_IMAGE` (the image folder) and
    /// `RUSTEMUDROID_TEST_GUEST_OUTPUT` (an empty folder with a `device` folder inside).
    #[test]
    #[ignore]
    fn prepare_a_real_image() {
        let image = PathBuf::from(env::var_os("RUSTEMUDROID_TEST_GUEST_IMAGE").unwrap());
        let output = PathBuf::from(env::var_os("RUSTEMUDROID_TEST_GUEST_OUTPUT").unwrap());
        for round in ["first", "again"] {
            let started = std::time::Instant::now();
            let (command, note) = run(
                Plan::Apply,
                &image,
                &output,
                PAYLOAD,
                SUPPORTED,
                Locale::EnUs,
            );
            println!("{round}: {note:?} in {:?}", started.elapsed());
            assert!(args(&command).contains(&"-ramdisk".to_owned()));
        }
        // A device model, with the image's real vendor property file.
        let device = devices::preset("phone-a").unwrap();
        let mut command = Command::new("engine");
        let (folder, virtual_device) = (output.join(FOLDER), output.join("device"));
        let outcome = apply_with(
            &mut command,
            Plan::Apply,
            &image,
            &Places {
                folder: &folder,
                device: &virtual_device,
            },
            &Inputs {
                payload: PAYLOAD,
                model: Some(device),
                vendor_props: VENDOR_PROPS,
            },
            SUPPORTED,
            Locale::EnUs,
        );
        println!("{outcome:?}");
        assert_eq!(outcome.model.as_deref(), Some("phone-a"));
        let disk = fs::read(virtual_device.join(VENDOR_FILE)).unwrap();
        let fs = Erofs::open(disk[gpt_partition(&disk).unwrap()].to_vec()).unwrap();
        let props = fs
            .contents(&fs.inode(fs.lookup(VENDOR_PROPS).unwrap()).unwrap())
            .unwrap();
        let props = String::from_utf8(props).unwrap();
        println!("{props}");
        assert!(props.contains(&format!(
            "\nro.soc.model={}\n",
            device.property("ro.soc.model").unwrap()
        )));
        assert!(props.contains(&format!(
            "\nro.product.board={}\n",
            device.property("ro.product.board").unwrap()
        )));
    }
}
