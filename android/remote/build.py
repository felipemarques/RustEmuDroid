"""Build the RustEmuDroid Remote phone app with the installed SDK, NDK and JDK (no Gradle).

The native library is built for each ABI with Cargo and the NDK's compilers,
stored uncompressed and aligned to 16 KB pages so that Android maps it in
place. Without a keystore the APK is signed with the local debug key, which
is made when missing; a release key comes from --keystore, --alias and the
REMOTE_KEYSTORE_PASSWORD environment variable.
"""
import argparse
import hashlib
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import sys
import tempfile
import zipfile

ABIS = {"arm64-v8a": "aarch64-linux-android", "x86_64": "x86_64-linux-android"}
MIN_SDK = 26
LIBRARY = "librustemudroid_remote.so"

parser = argparse.ArgumentParser()
parser.add_argument("android_jar", type=Path)
parser.add_argument("build_tools", type=Path)
parser.add_argument("--ndk", type=Path, default=os.environ.get("ANDROID_NDK_HOME") or os.environ.get("ANDROID_NDK_ROOT"))
parser.add_argument("--abi", action="append", choices=sorted(ABIS), help="default: all")
parser.add_argument("--keystore", type=Path)
parser.add_argument("--alias", default="androiddebugkey")
parser.add_argument("--out", type=Path, help="default: target/android/RustEmuDroid-Remote-v<version>.apk")
args = parser.parse_args()
if args.ndk is None:
    sys.exit("Pass --ndk or set ANDROID_NDK_HOME.")

app = Path(__file__).resolve().parent
repo = app.parents[1]
windows = os.name == "nt"
exe = ".exe" if windows else ""
script = ".bat" if windows else ""


def run(*argv, env=None):
    subprocess.run(list(map(str, argv)), check=True, env=env)


def version():
    manifest = (repo / "Cargo.toml").read_text(encoding="utf-8")
    package = manifest[manifest.index("[package]"):]
    return re.search(r'^version\s*=\s*"([^"]+)"', package, re.M).group(1)


def version_code(text):
    major, minor, patch = (int(part) for part in text.split("-")[0].split("."))
    return major * 1_000_000 + minor * 1_000 + patch


def toolchain():
    host = {"Windows": "windows-x86_64", "Linux": "linux-x86_64", "Darwin": "darwin-x86_64"}[platform.system()]
    return args.ndk.resolve() / "toolchains" / "llvm" / "prebuilt" / host / "bin"


def native_library(abi, out_dir):
    """Builds the library for one ABI and puts it, stripped, in out_dir."""
    target = ABIS[abi]
    bin_dir = toolchain()
    clang = bin_dir / f"{target}{MIN_SDK}-clang{'.cmd' if windows else ''}"
    key = target.replace("-", "_")
    env = dict(os.environ)
    env[f"CC_{key}"] = str(clang)
    env[f"CXX_{key}"] = str(bin_dir / f"{target}{MIN_SDK}-clang++{'.cmd' if windows else ''}")
    env[f"AR_{key}"] = str(bin_dir / f"llvm-ar{exe}")
    env[f"CARGO_TARGET_{key.upper()}_LINKER"] = str(clang)
    run("cargo", "build", "--release", "--locked", "-p", "remote-android", "--target", target,
        "--manifest-path", repo / "Cargo.toml", env=env)
    target_dir = Path(os.environ.get("CARGO_TARGET_DIR") or repo / "target")
    built = target_dir / target / "release" / LIBRARY
    destination = out_dir / "lib" / abi / LIBRARY
    destination.parent.mkdir(parents=True)
    run(bin_dir / f"llvm-strip{exe}", "--strip-unneeded", "-o", destination, built)
    return destination


def keystore():
    if args.keystore:
        return args.keystore, os.environ.get("REMOTE_KEYSTORE_PASSWORD")
    debug = Path.home() / ".android" / "debug.keystore"
    if not debug.exists():
        debug.parent.mkdir(parents=True, exist_ok=True)
        run("keytool", "-genkeypair", "-keystore", debug, "-alias", "androiddebugkey",
            "-storepass", "android", "-keypass", "android", "-keyalg", "RSA", "-keysize", "2048",
            "-validity", "10000", "-dname", "CN=Android Debug,O=Android,C=US")
    return debug, "android"


release = version()
out = args.out or repo / "target" / "android" / f"RustEmuDroid-Remote-v{release}.apk"
with tempfile.TemporaryDirectory() as tmp:
    work = Path(tmp)
    res = work / "res"
    shutil.copytree(app / "res", res)
    drawable = res / "drawable-nodpi"
    drawable.mkdir()
    shutil.copyfile(repo / "assets" / "rustemudroid.png", drawable / "brand.png")
    jar = args.android_jar.resolve()
    bt = args.build_tools.resolve()
    generated = work / "generated"
    generated.mkdir()
    unsigned = work / "remote.apk"
    run(bt / ("aapt" + exe), "package", "-f", "-M", app / "AndroidManifest.xml", "-S", res,
        "-I", jar, "-F", unsigned, "-J", generated,
        "--version-name", release, "--version-code", version_code(release))
    classes = work / "classes"
    classes.mkdir()
    run("javac", "--release", "8", "-encoding", "UTF-8", "-Xlint:-options", "-classpath", jar,
        "-d", classes, *sorted(app.glob("*.java")), *generated.rglob("R.java"))
    run(bt / ("d8" + script), "--release", "--min-api", str(MIN_SDK), "--lib", jar,
        "--output", work, *classes.rglob("*.class"))
    native = work / "native"
    libraries = [native_library(abi, native) for abi in (args.abi or sorted(ABIS))]
    with zipfile.ZipFile(unsigned, "a") as apk:
        apk.write(work / "classes.dex", "classes.dex", compress_type=zipfile.ZIP_DEFLATED)
        for library in libraries:
            # Stored, so that Android maps the library straight from the APK.
            apk.write(library, library.relative_to(native).as_posix(), compress_type=zipfile.ZIP_STORED)
    aligned = work / "aligned.apk"
    run(bt / ("zipalign" + exe), "-f", "-P", "16", "4", unsigned, aligned)
    store, password = keystore()
    if password is None:
        sys.exit("Set REMOTE_KEYSTORE_PASSWORD for the release keystore.")
    env = dict(os.environ, REMOTE_KEYSTORE_PASSWORD=password)
    signed = work / "signed.apk"
    run(bt / ("apksigner" + script), "sign", "--ks", store, "--ks-key-alias", args.alias,
        "--ks-pass", "env:REMOTE_KEYSTORE_PASSWORD", "--key-pass", "env:REMOTE_KEYSTORE_PASSWORD",
        "--out", signed, aligned, env=env)
    run(bt / ("apksigner" + script), "verify", signed)
    run(bt / ("zipalign" + exe), "-c", "-P", "16", "4", signed)
    out.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(signed, out)
digest = hashlib.sha256(out.read_bytes()).hexdigest()
out.with_name(out.name + ".sha256").write_text(f"{digest}  {out.name}\n", encoding="utf-8")
print(f"{out}\n{digest}")
