//! Windows: a compatibility layer between the engine and the Vulkan loader,
//! for two requests of Android games that otherwise end badly.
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
    Install,
    Skip,
}

fn plan(
    windows: bool,
    stock_engine: bool,
    switch: Option<&OsStr>,
    user_loader: Option<&OsStr>,
) -> Plan {
    let switched_off = switch.is_some_and(|value| value.to_str().map(str::trim) == Some("0"));
    let users_own = user_loader.is_some_and(|value| !value.is_empty());
    if windows && stock_engine && !switched_off && !users_own {
        Plan::Install
    } else {
        Plan::Skip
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
        cfg!(windows),
        stock_engine,
        env::var_os(SWITCH_VARIABLE).as_deref(),
        env::var_os(LOADER_VARIABLE).as_deref(),
    );
    if options.iter().any(|option| option == OFF_OPTION) {
        plan = Plan::Skip;
    }
    let note = apply_with(command, plan, GUARD, folder, locale);
    if plan == Plan::Install && note.is_none() {
        pass_profile(command, options, identity);
    }
    note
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
    if plan == Plan::Skip {
        return None;
    }
    let reason = if library.is_empty() {
        locale
            .pick(
                "este cliente foi compilado sem ela",
                "this client was built without it",
                "este cliente se compiló sin ella",
            )
            .to_owned()
    } else {
        match install(folder, library) {
            Ok(path) => {
                command.env(LOADER_VARIABLE, path);
                return None;
            }
            Err(error) => format!("{error}: {}", folder.display()),
        }
    };
    Some(format!(
        "{}: {reason}",
        locale.pick(
            "Camada de compatibilidade Vulkan não preparada",
            "Vulkan compatibility layer not prepared",
            "Capa de compatibilidad de Vulkan no preparada",
        )
    ))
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

    #[test]
    fn applies_on_windows_to_the_stock_engine_only() {
        assert_eq!(plan(true, true, None, None), Plan::Install);
        assert_eq!(plan(false, true, None, None), Plan::Skip);
        assert_eq!(plan(true, false, None, None), Plan::Skip);
    }

    #[test]
    fn the_switch_and_a_loader_of_the_users_own_turn_it_off() {
        assert_eq!(plan(true, true, os("0"), None), Plan::Skip);
        assert_eq!(plan(true, true, os(" 0 "), None), Plan::Skip);
        assert_eq!(plan(true, true, os("1"), None), Plan::Install);
        assert_eq!(plan(true, true, os(""), None), Plan::Install);
        assert_eq!(
            plan(true, true, None, os(r"C:\tools\vulkan-1.dll")),
            Plan::Skip
        );
        // An empty value names no file: the engine ignores it as well.
        assert_eq!(plan(true, true, None, os("")), Plan::Install);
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
