use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn main() {
    println!("cargo:rerun-if-changed=assets/rustemudroid.ico");
    embed_release_notes();
    #[cfg(windows)]
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("assets/rustemudroid.ico")
            .set("ProductName", "RustEmuDroid")
            .set("FileDescription", "RustEmuDroid")
            .compile()
            .expect("embed the RustEmuDroid icon");
    }
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        build_userptr_guard();
        build_vulkan_layer();
    }
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        build_vulkan_guard();
    }
}

/// The notes of this version (`docs/releases/vX.Y.Z.md`), shown once in
/// **What's new** after an update; empty when the version has none yet.
fn embed_release_notes() {
    let version = env::var("CARGO_PKG_VERSION").expect("cargo sets the version");
    let notes = PathBuf::from("docs/releases").join(format!("v{version}.md"));
    println!("cargo:rerun-if-changed=docs/releases");
    println!("cargo:rerun-if-changed={}", notes.display());
    println!("cargo:rerun-if-changed=build-aux/release-key.pub");
    let text = fs::read_to_string(&notes).unwrap_or_default();
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    fs::write(out.join("whats-new.md"), text).expect("write the release notes");
}

/// Windows: the library the client gives to the engine in place of the Vulkan
/// loader (`src/android/vulkan_guard.rs`).
///
/// Built with the C compiler of the Windows build tools that the Rust
/// toolchain for Windows already needs to link; the `cc` crate finds it. A
/// build for Windows from another system, or without that compiler, embeds an
/// empty file: the client then starts the engine as before and the boot
/// details say so.
const VULKAN_GUARD_SOURCE: &str = "native/windows/vulkan_guard.c";

fn vulkan_guard_library() -> PathBuf {
    println!("cargo:rerun-if-changed={VULKAN_GUARD_SOURCE}");
    PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR")).join("vulkan_guard.dll")
}

fn empty_vulkan_guard(library: &Path, reason: &str) {
    fs::write(library, b"").expect("write the empty Vulkan compatibility library");
    println!(
        "cargo:warning=RustEmuDroid for Windows is being built without the Vulkan compatibility \
         library ({VULKAN_GUARD_SOURCE}): {reason}"
    );
}

#[cfg(windows)]
fn build_vulkan_guard() {
    let library = vulkan_guard_library();
    let out = library.parent().expect("OUT_DIR is a folder").to_owned();
    let compiler = cc::Build::new().cargo_metadata(false).get_compiler();
    if !compiler.is_like_msvc() {
        return empty_vulkan_guard(
            &library,
            "the C compiler of the Windows build tools was not found",
        );
    }
    // The compiler's own environment (include and library folders), but only
    // the flags below: the library must not depend on how Rust code is built.
    let mut command = Command::new(compiler.path());
    command
        .envs(compiler.get_envs())
        .env_remove("CL")
        .env_remove("_CL_");
    command
        .args(["/nologo", "/O2", "/W4", "/WX", "/MT", "/LD", "/GS"])
        .arg(VULKAN_GUARD_SOURCE)
        .arg(format!("/Fo{}\\", out.display()))
        .arg(format!("/Fe{}", library.display()))
        .args([
            "/link",
            "/NOLOGO",
            "/DYNAMICBASE",
            "/NXCOMPAT",
            "kernel32.lib",
        ]);
    match command.status() {
        Ok(status) if status.success() => {}
        Ok(status) => panic!(
            "could not compile {VULKAN_GUARD_SOURCE} ({status}); see the compiler output above"
        ),
        Err(error) => empty_vulkan_guard(
            &library,
            &format!("the C compiler could not be started: {error}"),
        ),
    }
}

/// Building for Windows on another system: the Windows C compiler is not here.
#[cfg(not(windows))]
fn build_vulkan_guard() {
    empty_vulkan_guard(
        &vulkan_guard_library(),
        "it can only be compiled on Windows",
    );
}

/// Linux: the preload library the client embeds and gives to the engine on
/// the affected graphics driver (`src/android/gpu_memory_linux.rs`).
///
/// A native build uses `CC` or `cc`; a Linux Rust toolchain already needs `cc`
/// to link, so no extra tool is required. A build for another machine only
/// uses a compiler named for the target (`CC_<target>` or `TARGET_CC`): the
/// host's `cc` would produce a library the target can not load. Without one,
/// an empty file is embedded and the client reports that it was built without
/// the library, so `cargo check --target` works from any host.
fn build_userptr_guard() {
    build_linux_library(
        "native/linux/userptr_guard.c",
        "libuserptr_guard.so",
        "the video memory protection library",
        &["-ldl", "-lpthread"],
    );
}

/// Linux: the Vulkan layer the client gives to the engine's Vulkan loader
/// (`src/android/vulkan_guard.rs`), built the same way.
fn build_vulkan_layer() {
    build_linux_library(
        "native/linux/vulkan_layer.c",
        "libvulkan_layer.so",
        "the Vulkan compatibility layer",
        &["-fvisibility=hidden", "-lpthread"],
    );
}

fn build_linux_library(source: &str, file: &str, what: &str, extra: &[&str]) {
    let target = env::var("TARGET").unwrap_or_default();
    let host = env::var("HOST").unwrap_or_default();
    let target_variable = format!("CC_{}", target.replace(['-', '.'], "_"));
    println!("cargo:rerun-if-changed={source}");
    for variable in [target_variable.as_str(), "TARGET_CC", "CC"] {
        println!("cargo:rerun-if-env-changed={variable}");
    }
    let library = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR")).join(file);
    let set = |variable: &str| {
        env::var(variable)
            .ok()
            .filter(|value| !value.trim().is_empty())
    };
    let configured = set(&target_variable)
        .or_else(|| set("TARGET_CC"))
        .or_else(|| (host == target).then(|| set("CC").unwrap_or_else(|| "cc".into())));
    let Some(configured) = configured else {
        fs::write(&library, b"").expect("write the empty library");
        println!(
            "cargo:warning=RustEmuDroid for {target} is being built on {host} without a C compiler \
             for the target: this Linux build is made WITHOUT {what} ({source}). To include it, \
             set {target_variable} or TARGET_CC to a C compiler that produces code for {target}."
        );
        return;
    };
    // The variable may carry arguments ("ccache gcc"), as it may for other build tools.
    let mut words = configured.split_whitespace();
    let compiler = words.next().unwrap_or("cc");
    let mut command = Command::new(compiler);
    command
        .args(words)
        .args(["-O2", "-fPIC", "-shared", "-Wall", "-Wextra", "-o"])
        .arg(&library)
        .arg(source)
        .args(extra);
    match command.status() {
        Ok(status) if status.success() => {}
        Ok(status) => panic!(
            "could not compile {source} with `{compiler}` ({status}). The Linux build embeds this \
             library: see the compiler output above, or set CC to a working C compiler \
             ({target_variable} or TARGET_CC when building for another machine)."
        ),
        Err(error) => panic!(
            "could not run the C compiler `{compiler}` for {source}: {error}. The Linux build embeds \
             this library: install a C compiler (for example gcc) or set CC ({target_variable} or \
             TARGET_CC when building for another machine)."
        ),
    }
}
