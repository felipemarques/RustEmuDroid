//! A compatibility layer between the engine and the Vulkan driver, for
//! requests of Android games that otherwise end badly: on Windows two, on
//! Linux the second.
//!
//! - **Compressed textures.** Android games ship textures in compressed
//!   formats that desktop graphics cards usually cannot sample. The engine
//!   decodes those textures itself, but when a game asks how much memory an
//!   image in such a format needs, the engine first passes the original
//!   description to the driver and only then replaces the answer with the one
//!   for its decoded copy. Some drivers fault on that description (an integer
//!   division by zero inside the driver) and the engine process ends, seconds
//!   after such a game starts. The layer asks the driver about an
//!   uncompressed image of the same size instead; the engine discards that
//!   answer for these formats anyway, so what Android sees does not change.
//! - **Pipelines asked to return early.** A game may ask for a pipeline only
//!   if no shader compilation is needed. Android's Vulkan driver in the system
//!   image then hands the game a pipeline handle although none was made, and
//!   the game stops on its own check. The layer removes that request, so the
//!   pipeline is always compiled.
//!
//! The stock engine reads `ANDROID_EMU_VK_LOADER_PATH`: the library it loads
//! as the Vulkan loader. The client points it at its own library, built from
//! `native/windows/vulkan_guard.c`, which passes every other call on to the
//! engine's real loader. Measured on the test PC: a game that ended the engine
//! about 20 seconds after it started reaches its title menu, and a Vulkan game
//! that needs neither change keeps its frame rate.
//!
//! When it applies: Windows, the stock engine or a build of it (not another
//! runtime), and no `ANDROID_EMU_VK_LOADER_PATH` of the user's own, which is
//! then passed on unchanged. `RUSTEMUDROID_VULKAN_GUARD=0` in the client's environment starts
//! the engine without the layer, as before. The library is written to the
//! profile's `lib` folder under a name that carries a hash of its contents; a
//! library that cannot be written never stops the boot, the boot details say
//! why.
//!
//! On Linux the pipeline part is a Vulkan layer instead (built from
//! `native/linux/vulkan_layer.c`), which works with whichever Vulkan loader
//! the engine opens: the client writes it with its manifest into a folder of
//! the profile's `lib` folder named after a hash of the library, adds that
//! folder to `VK_ADD_LAYER_PATH` and the layer to `VK_INSTANCE_LAYERS` for
//! the stock engine, keeping what the user set there. The same switch turns it
//! off. On a PC with a graphics card of one family under Linux, a game of a
//! widely used engine's fifth version stopped on that pipeline check about
//! 25 seconds after it started, as it did on Windows before the layer.
//!
//! Game profiles (`crate::game_profiles`) add two things for the session they
//! start: option names for the layer in `RUSTEMUDROID_VULKAN_GUARD_SWITCHES`
//! (comma-separated; `off` starts the engine without the layer), and the name
//! of the region with the graphics card to report in
//! `RUSTEMUDROID_GPU_IDENTITY` (`gpu_identity`).

use std::{
    env,
    ffi::OsStr,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime},
};

use sha2::{Digest, Sha256};

use super::Locale;

/// Read by the engine: the file it loads as the Vulkan loader.
const LOADER_VARIABLE: &str = "ANDROID_EMU_VK_LOADER_PATH";
/// `0` in the client's environment: start the engine without the library.
const SWITCH_VARIABLE: &str = "RUSTEMUDROID_VULKAN_GUARD";
/// Read by the layer: the option names of a game profile, comma-separated.
const OPTIONS_VARIABLE: &str = "RUSTEMUDROID_VULKAN_GUARD_SWITCHES";
/// A game profile's option that starts the engine without the layer.
const OFF_OPTION: &str = "off";

/// Compiled by `build.rs` for Windows targets. Empty when the build had no C
/// compiler for Windows; the boot details then say so.
#[cfg(windows)]
const GUARD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/vulkan_guard.dll"));
/// Never used: [`plan`] gives nothing to do outside Windows.
#[cfg(not(windows))]
const GUARD: &[u8] = &[];

/// Compiled by `build.rs` for Linux targets; empty when the build had no C
/// compiler for the target.
#[cfg(target_os = "linux")]
const LAYER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/libvulkan_layer.so"));
#[cfg(not(target_os = "linux"))]
const LAYER: &[u8] = &[];

/// Read by the Vulkan loader: more folders with layer manifests, and the
/// layers every instance gets.
const LAYER_PATH_VARIABLE: &str = "VK_ADD_LAYER_PATH";
const INSTANCE_LAYERS_VARIABLE: &str = "VK_INSTANCE_LAYERS";
const LAYER_NAME: &str = "VK_LAYER_RUSTEMUDROID_pipelines";
const LAYER_FOLDER_PREFIX: &str = "vulkan-layer-";
const LAYER_FILE: &str = "librustemudroid_vulkan_layer.so";
const LAYER_MANIFEST: &str = "rustemudroid_vulkan_layer.json";

const LIBRARY_PREFIX: &str = "vulkan-guard-";
const LIBRARY_SUFFIX: &str = ".dll";
/// The library while it is being written.
const TEMPORARY_PREFIX: &str = ".vulkan-guard-";
/// A temporary file this old was left by a client that ended while writing.
const STALE_TEMPORARY: Duration = Duration::from_secs(600);
/// Another client version's library is removed only after this long without a
/// boot that used it, so two versions used side by side keep their own.
const UNUSED_LIBRARY: Duration = Duration::from_secs(30 * 24 * 60 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Plan {
    /// Windows: the library in place of the Vulkan loader.
    Install,
    /// Linux: the layer, for whichever loader the engine opens.
    Layer,
    Skip,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum System {
    Windows,
    Linux,
    Other,
}

const SYSTEM: System = if cfg!(windows) {
    System::Windows
} else if cfg!(target_os = "linux") {
    System::Linux
} else {
    System::Other
};

fn plan(
    system: System,
    stock_engine: bool,
    switch: Option<&OsStr>,
    user_loader: Option<&OsStr>,
) -> Plan {
    let switched_off = switch.is_some_and(|value| value.to_str().map(str::trim) == Some("0"));
    let users_own = user_loader.is_some_and(|value| !value.is_empty());
    match system {
        _ if !stock_engine || switched_off => Plan::Skip,
        System::Windows if !users_own => Plan::Install,
        System::Linux => Plan::Layer,
        _ => Plan::Skip,
    }
}

/// Prepares the engine command. `stock_engine`: the engine is the stock
/// engine or a build of it, not another runtime. `folder`: the
/// profile's own folder for the library. `options`: a game profile's option
/// names for the layer; `identity`: the region with the graphics card to
/// report. Returns a line for the boot details when the library could not be
/// given to the engine.
pub(crate) fn apply(
    command: &mut Command,
    stock_engine: bool,
    folder: &Path,
    options: &[String],
    identity: Option<&str>,
    locale: Locale,
) -> Option<String> {
    let mut plan = plan(
        SYSTEM,
        stock_engine,
        env::var_os(SWITCH_VARIABLE).as_deref(),
        env::var_os(LOADER_VARIABLE).as_deref(),
    );
    if options.iter().any(|option| option == OFF_OPTION) {
        plan = Plan::Skip;
    }
    if plan == Plan::Layer {
        return apply_layer(
            command,
            LAYER,
            folder,
            env::var_os(LAYER_PATH_VARIABLE).as_deref(),
            env::var_os(INSTANCE_LAYERS_VARIABLE).as_deref(),
            locale,
        );
    }
    let note = apply_with(command, plan, GUARD, folder, locale);
    if plan == Plan::Install && note.is_none() {
        pass_profile(command, options, identity);
    }
    note
}

fn not_prepared(reason: &str, locale: Locale) -> String {
    format!(
        "{}: {reason}",
        locale.pick(
            "Camada de compatibilidade Vulkan não preparada",
            "Vulkan compatibility layer not prepared",
            "Capa de compatibilidad de Vulkan no preparada",
        )
    )
}

fn built_without(locale: Locale) -> &'static str {
    locale.pick(
        "este cliente foi compilado sem ela",
        "this client was built without it",
        "este cliente se compiló sin ella",
    )
}

/// Linux: installs the layer and names it in the engine's environment: its
/// folder before the folders the user added (`layer_path`), the layer after
/// the layers the user enabled (`instance_layers`).
fn apply_layer(
    command: &mut Command,
    library: &[u8],
    folder: &Path,
    layer_path: Option<&OsStr>,
    instance_layers: Option<&OsStr>,
    locale: Locale,
) -> Option<String> {
    if library.is_empty() {
        return Some(not_prepared(built_without(locale), locale));
    }
    // Both variables are lists separated by colons, with no way to escape one
    // (a Windows path's drive letter only matters for the tests).
    if cfg!(unix) && folder.as_os_str().as_encoded_bytes().contains(&b':') {
        let reason = format!(
            "{}: {}",
            locale.pick(
                "o caminho tem dois-pontos",
                "the path has a colon",
                "la ruta tiene dos puntos",
            ),
            folder.display()
        );
        return Some(not_prepared(&reason, locale));
    }
    let installed = match install_layer(folder, library) {
        Ok(installed) => installed,
        Err(error) => {
            return Some(not_prepared(
                &format!("{error}: {}", folder.display()),
                locale,
            ));
        }
    };
    command.env(
        LAYER_PATH_VARIABLE,
        joined(Some(installed.as_os_str()), layer_path),
    );
    command.env(
        INSTANCE_LAYERS_VARIABLE,
        joined(instance_layers, Some(OsStr::new(LAYER_NAME))),
    );
    None
}

/// `first:second`, or the one that is there. A value already in the list is
/// not added again.
fn joined(first: Option<&OsStr>, second: Option<&OsStr>) -> std::ffi::OsString {
    let first = first.filter(|value| !value.is_empty());
    let second = second.filter(|value| !value.is_empty());
    match (first, second) {
        (Some(first), Some(second)) => {
            let listed = |list: &OsStr, item: &OsStr| {
                list.as_encoded_bytes()
                    .split(|byte| *byte == b':')
                    .any(|entry| entry == item.as_encoded_bytes())
            };
            if listed(first, second) {
                first.to_owned()
            } else if listed(second, first) {
                second.to_owned()
            } else {
                let mut value = first.to_owned();
                value.push(":");
                value.push(second);
                value
            }
        }
        (Some(one), None) | (None, Some(one)) => one.to_owned(),
        (None, None) => Default::default(),
    }
}

/// The manifest the loader reads, next to the library.
fn layer_manifest() -> String {
    format!(
        r#"{{
  "file_format_version": "1.1.2",
  "layer": {{
    "name": "{LAYER_NAME}",
    "type": "GLOBAL",
    "library_path": "./{LAYER_FILE}",
    "api_version": "1.4.309",
    "implementation_version": "1",
    "description": "RustEmuDroid: pipelines that games ask to return early are compiled instead"
  }}
}}
"#
    )
}

/// Writes the library and its manifest into a folder named after a hash of
/// the library, unless it already holds them, and returns that folder. Marks
/// the library as used now, then clears what other versions left.
fn install_layer(folder: &Path, library: &[u8]) -> io::Result<PathBuf> {
    let hash = format!("{:x}", Sha256::digest(library));
    let name = format!("{LAYER_FOLDER_PREFIX}{}", &hash[..12]);
    let target = folder.join(&name);
    let manifest = layer_manifest();
    let complete = fs::read(target.join(LAYER_FILE)).is_ok_and(|bytes| bytes == library)
        && fs::read(target.join(LAYER_MANIFEST)).is_ok_and(|bytes| bytes == manifest.as_bytes());
    if !complete {
        fs::create_dir_all(folder)?;
        let temp = tempfile::Builder::new()
            .prefix(&format!(".{LAYER_FOLDER_PREFIX}"))
            .suffix(".tmp")
            .tempdir_in(folder)?;
        fs::write(temp.path().join(LAYER_FILE), library)?;
        fs::write(temp.path().join(LAYER_MANIFEST), &manifest)?;
        make_loadable(&temp.path().join(LAYER_FILE))?;
        // A folder left incomplete (a client that ended while writing) goes.
        if target.exists() {
            fs::remove_dir_all(&target)?;
        }
        fs::rename(temp.keep(), &target)?;
    }
    let _ = fs::File::options()
        .write(true)
        .open(target.join(LAYER_FILE))
        .and_then(|file| file.set_modified(SystemTime::now()));
    remove_old_layers(folder, &name);
    Ok(target)
}

/// Best effort: the layer folders of other client versions whose library no
/// boot used for a long time, and temporary folders left behind.
fn remove_old_layers(folder: &Path, current: &str) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let age = |path: &Path| {
        fs::metadata(path)
            .and_then(|metadata| metadata.modified())
            .ok()
            .and_then(|modified| modified.elapsed().ok())
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str().filter(|name| *name != current) else {
            continue;
        };
        if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        let path = entry.path();
        let unused = name.starts_with(LAYER_FOLDER_PREFIX)
            && age(&path.join(LAYER_FILE)).is_none_or(|age| age >= UNUSED_LIBRARY);
        let stale = name.starts_with(&format!(".{LAYER_FOLDER_PREFIX}"))
            && age(&path).is_some_and(|age| age >= STALE_TEMPORARY);
        if unused || stale {
            let _ = fs::remove_dir_all(path);
        }
    }
}

/// Mode 0755: the loader maps the library.
#[cfg(unix)]
fn make_loadable(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn make_loadable(_path: &Path) -> io::Result<()> {
    Ok(())
}

/// The game profile's part of the engine's environment.
fn pass_profile(command: &mut Command, options: &[String], identity: Option<&str>) {
    if !options.is_empty() {
        command.env(OPTIONS_VARIABLE, options.join(","));
    }
    if let Some(name) = identity.filter(|name| !name.is_empty()) {
        command.env(super::gpu_identity::VARIABLE, name);
    }
}

fn apply_with(
    command: &mut Command,
    plan: Plan,
    library: &[u8],
    folder: &Path,
    locale: Locale,
) -> Option<String> {
    if plan != Plan::Install {
        return None;
    }
    let reason = if library.is_empty() {
        built_without(locale).to_owned()
    } else {
        match install(folder, library) {
            Ok(path) => {
                command.env(LOADER_VARIABLE, path);
                return None;
            }
            Err(error) => format!("{error}: {}", folder.display()),
        }
    };
    Some(not_prepared(&reason, locale))
}

/// The file name carries a short hash of the contents, so another client
/// version never replaces a library an engine is about to load.
fn library_name(library: &[u8]) -> String {
    let hash = format!("{:x}", Sha256::digest(library));
    format!("{LIBRARY_PREFIX}{}{LIBRARY_SUFFIX}", &hash[..12])
}

/// Reuses the file when it already holds these bytes; otherwise replaces it
/// atomically. Marks it as used now, then clears what was left in the folder.
fn install(folder: &Path, library: &[u8]) -> io::Result<PathBuf> {
    let name = library_name(library);
    let path = folder.join(&name);
    if !fs::read(&path).is_ok_and(|existing| existing == library) {
        fs::create_dir_all(folder)?;
        let mut temp = tempfile::Builder::new()
            .prefix(TEMPORARY_PREFIX)
            .suffix(".tmp")
            .tempfile_in(folder)?;
        temp.write_all(library)?;
        temp.as_file().sync_all()?;
        temp.persist(&path).map_err(|error| error.error)?;
    }
    // Best effort: without it another version may remove the library sooner.
    let _ = fs::File::options()
        .write(true)
        .open(&path)
        .and_then(|file| file.set_modified(SystemTime::now()));
    remove_leftovers(folder, &name);
    Ok(path)
}

/// Best effort, never an error: libraries of other client versions that no
/// boot used for a long time, and temporary files left behind. A library an
/// engine has loaded cannot be removed while that engine runs, and stays.
fn remove_leftovers(folder: &Path, current: &str) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str().filter(|name| *name != current) else {
            continue;
        };
        let age = entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .ok()
            .and_then(|modified| modified.elapsed().ok());
        let unused_library = name.starts_with(LIBRARY_PREFIX)
            && name.ends_with(LIBRARY_SUFFIX)
            && age.is_some_and(|age| age >= UNUSED_LIBRARY);
        let stale_temporary =
            name.starts_with(TEMPORARY_PREFIX) && age.is_some_and(|age| age >= STALE_TEMPORARY);
        if (unused_library || stale_temporary) && entry.file_type().is_ok_and(|kind| kind.is_file())
        {
            let _ = fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_profile_reaches_the_layer_through_the_environment() {
        let value = |command: &Command, name: &str| {
            command
                .get_envs()
                .find(|(key, _)| *key == OsStr::new(name))
                .and_then(|(_, value)| value)
                .map(|value| value.to_string_lossy().into_owned())
        };
        let mut command = Command::new("engine");
        pass_profile(&mut command, &[], None);
        assert_eq!(value(&command, OPTIONS_VARIABLE), None);
        assert_eq!(value(&command, super::super::gpu_identity::VARIABLE), None);
        let options = ["one".to_owned(), "two".to_owned()];
        pass_profile(&mut command, &options, Some("Local\region"));
        assert_eq!(
            value(&command, OPTIONS_VARIABLE).as_deref(),
            Some("one,two")
        );
        assert_eq!(
            value(&command, super::super::gpu_identity::VARIABLE).as_deref(),
            Some("Local\region")
        );
    }

    const LOCALES: [Locale; 3] = [Locale::PtBr, Locale::EnUs, Locale::EsEs];

    fn os(value: &str) -> Option<&OsStr> {
        Some(OsStr::new(value))
    }

    fn loader(command: &Command) -> Option<Option<&OsStr>> {
        command
            .get_envs()
            .find(|(key, _)| *key == OsStr::new(LOADER_VARIABLE))
            .map(|(_, value)| value)
    }

    const WINDOWS: System = System::Windows;
    const LINUX: System = System::Linux;

    #[test]
    fn applies_to_the_stock_engine_only() {
        assert_eq!(plan(WINDOWS, true, None, None), Plan::Install);
        assert_eq!(plan(LINUX, true, None, None), Plan::Layer);
        assert_eq!(plan(System::Other, true, None, None), Plan::Skip);
        assert_eq!(plan(WINDOWS, false, None, None), Plan::Skip);
        assert_eq!(plan(LINUX, false, None, None), Plan::Skip);
    }

    #[test]
    fn the_switch_and_a_loader_of_the_users_own_turn_it_off() {
        assert_eq!(plan(WINDOWS, true, os("0"), None), Plan::Skip);
        assert_eq!(plan(WINDOWS, true, os(" 0 "), None), Plan::Skip);
        assert_eq!(plan(LINUX, true, os("0"), None), Plan::Skip);
        assert_eq!(plan(WINDOWS, true, os("1"), None), Plan::Install);
        assert_eq!(plan(WINDOWS, true, os(""), None), Plan::Install);
        assert_eq!(
            plan(WINDOWS, true, None, os(r"C:\tools\vulkan-1.dll")),
            Plan::Skip
        );
        // An empty value names no file: the engine ignores it as well.
        assert_eq!(plan(WINDOWS, true, None, os("")), Plan::Install);
        // On Linux the layer works with the user's loader too.
        assert_eq!(
            plan(LINUX, true, None, os("/opt/vulkan/libvulkan.so.1")),
            Plan::Layer
        );
    }

    fn variable(command: &Command, name: &str) -> Option<String> {
        command
            .get_envs()
            .find(|(key, _)| *key == OsStr::new(name))
            .and_then(|(_, value)| value)
            .map(|value| value.to_string_lossy().into_owned())
    }

    #[test]
    fn the_linux_layer_is_installed_with_its_manifest_and_named_to_the_loader() {
        let root = tempfile::tempdir().unwrap();
        let lib = root.path().join("lib");
        let mut command = Command::new("engine");
        let note = apply_layer(&mut command, b"layer", &lib, None, None, Locale::EnUs);
        assert_eq!(note, None);
        let folder = PathBuf::from(variable(&command, LAYER_PATH_VARIABLE).unwrap());
        assert_eq!(folder.parent(), Some(lib.as_path()));
        let name = folder.file_name().unwrap().to_str().unwrap();
        assert!(name.starts_with(LAYER_FOLDER_PREFIX));
        assert_eq!(name.len(), LAYER_FOLDER_PREFIX.len() + 12);
        assert_eq!(fs::read(folder.join(LAYER_FILE)).unwrap(), b"layer");
        let manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(folder.join(LAYER_MANIFEST)).unwrap()).unwrap();
        assert_eq!(manifest["layer"]["name"], LAYER_NAME);
        assert_eq!(manifest["layer"]["library_path"], format!("./{LAYER_FILE}"));
        assert_eq!(
            variable(&command, INSTANCE_LAYERS_VARIABLE).as_deref(),
            Some(LAYER_NAME)
        );
        // The user's own values stay, ours added once.
        let mut command = Command::new("engine");
        let theirs = format!("VK_LAYER_mine:{LAYER_NAME}");
        apply_layer(
            &mut command,
            b"layer",
            &lib,
            Some(OsStr::new("/opt/layers")),
            Some(OsStr::new(&theirs)),
            Locale::EnUs,
        );
        assert_eq!(
            variable(&command, LAYER_PATH_VARIABLE).unwrap(),
            format!("{}:/opt/layers", folder.display())
        );
        assert_eq!(
            variable(&command, INSTANCE_LAYERS_VARIABLE).unwrap(),
            theirs
        );
        let mut command = Command::new("engine");
        apply_layer(
            &mut command,
            b"layer",
            &lib,
            None,
            Some(OsStr::new("VK_LAYER_mine")),
            Locale::EnUs,
        );
        assert_eq!(
            variable(&command, INSTANCE_LAYERS_VARIABLE).unwrap(),
            format!("VK_LAYER_mine:{LAYER_NAME}")
        );
        // Without the library, or where it cannot be written, the engine
        // starts as before and the details say why.
        for locale in LOCALES {
            let mut command = Command::new("engine");
            let note = apply_layer(&mut command, b"", &lib, None, None, locale).unwrap();
            assert!(!note.is_empty());
            assert_eq!(variable(&command, LAYER_PATH_VARIABLE), None);
        }
        let blocked = root.path().join("file");
        fs::write(&blocked, b"not a folder").unwrap();
        let mut command = Command::new("engine");
        let note = apply_layer(&mut command, b"layer", &blocked, None, None, Locale::EnUs);
        assert!(note.unwrap().contains("not prepared"));
        assert_eq!(variable(&command, INSTANCE_LAYERS_VARIABLE), None);
    }

    #[test]
    fn a_linux_layer_folder_is_reused_repaired_and_old_ones_go() {
        let root = tempfile::tempdir().unwrap();
        let lib = root.path();
        let first = install_layer(lib, b"layer").unwrap();
        let second = install_layer(lib, b"layer").unwrap();
        assert_eq!(first, second);
        // A folder left half written is completed.
        fs::remove_file(first.join(LAYER_MANIFEST)).unwrap();
        install_layer(lib, b"layer").unwrap();
        assert!(first.join(LAYER_MANIFEST).is_file());
        // Another version's layer, not used for long, goes; a recent one stays.
        let old = SystemTime::now() - UNUSED_LIBRARY - Duration::from_secs(60);
        let make = |name: &str, aged: bool| {
            let folder = lib.join(name);
            fs::create_dir_all(&folder).unwrap();
            let file = folder.join(LAYER_FILE);
            fs::write(&file, b"x").unwrap();
            if aged {
                fs::File::options()
                    .write(true)
                    .open(&file)
                    .unwrap()
                    .set_modified(old)
                    .unwrap();
            }
        };
        make("vulkan-layer-000000000000", true);
        make("vulkan-layer-111111111111", false);
        let other = install_layer(lib, b"another layer").unwrap();
        assert_ne!(other, first);
        assert!(!lib.join("vulkan-layer-000000000000").exists());
        assert!(lib.join("vulkan-layer-111111111111").exists());
        assert!(first.exists());
    }

    #[test]
    fn the_engine_gets_the_installed_library() {
        let folder = tempfile::tempdir().unwrap();
        let lib = folder.path().join("lib");
        let mut command = Command::new("engine");
        let note = apply_with(&mut command, Plan::Install, b"library", &lib, Locale::EnUs);
        assert_eq!(note, None);
        let path = PathBuf::from(loader(&command).flatten().unwrap());
        assert_eq!(path.parent(), Some(lib.as_path()));
        assert_eq!(fs::read(&path).unwrap(), b"library");
        let name = path.file_name().unwrap().to_str().unwrap();
        assert!(name.starts_with(LIBRARY_PREFIX) && name.ends_with(LIBRARY_SUFFIX));
        assert_eq!(name.len(), "vulkan-guard-.dll".len() + 12);
    }

    #[test]
    fn nothing_changes_when_skipped() {
        let folder = tempfile::tempdir().unwrap();
        let lib = folder.path().join("lib");
        let mut command = Command::new("engine");
        assert_eq!(
            apply_with(&mut command, Plan::Skip, b"library", &lib, Locale::EnUs),
            None
        );
        assert_eq!(loader(&command), None);
        assert!(!lib.exists());
    }

    #[test]
    fn a_build_without_the_library_says_so_in_three_languages() {
        let folder = tempfile::tempdir().unwrap();
        let mut texts = Vec::new();
        for locale in LOCALES {
            let mut command = Command::new("engine");
            let note = apply_with(&mut command, Plan::Install, b"", folder.path(), locale).unwrap();
            assert_eq!(loader(&command), None);
            texts.push(note);
        }
        assert!(texts[1].contains("built without it"), "{}", texts[1]);
        assert!(texts[0] != texts[1] && texts[1] != texts[2] && texts[0] != texts[2]);
    }

    #[test]
    fn a_folder_that_cannot_be_written_does_not_stop_the_boot() {
        let folder = tempfile::tempdir().unwrap();
        // A file where the folder should be.
        let blocked = folder.path().join("lib");
        fs::write(&blocked, b"not a folder").unwrap();
        let mut command = Command::new("engine");
        let note = apply_with(
            &mut command,
            Plan::Install,
            b"library",
            &blocked,
            Locale::EnUs,
        );
        assert!(note.unwrap().contains("not prepared"));
        assert_eq!(loader(&command), None);
    }

    #[test]
    fn an_installed_library_is_reused_and_old_leftovers_go() {
        let folder = tempfile::tempdir().unwrap();
        let lib = folder.path();
        let old = SystemTime::now() - UNUSED_LIBRARY - Duration::from_secs(60);
        let aged = |name: &str| {
            let path = lib.join(name);
            fs::write(&path, b"x").unwrap();
            fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(old)
                .unwrap();
        };
        aged("vulkan-guard-000000000000.dll");
        aged(".vulkan-guard-AbCdEf.tmp");
        aged("unrelated.txt");
        fs::write(lib.join("vulkan-guard-111111111111.dll"), b"recent").unwrap();
        let first = install(lib, b"library").unwrap();
        let second = install(lib, b"library").unwrap();
        assert_eq!(first, second);
        assert_eq!(fs::read(&first).unwrap(), b"library");
        let left = |name: &str| lib.join(name).exists();
        assert!(!left("vulkan-guard-000000000000.dll"));
        assert!(!left(".vulkan-guard-AbCdEf.tmp"));
        // Used recently by another version, and not ours: both stay.
        assert!(left("vulkan-guard-111111111111.dll"));
        assert!(left("unrelated.txt"));
    }
}
