"""Build the bundled Android Home using the installed SDK and JDK (no Gradle)."""
import argparse
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import zipfile

parser = argparse.ArgumentParser()
parser.add_argument("android_jar", type=Path)
parser.add_argument("build_tools", type=Path)
parser.add_argument("--keystore", type=Path, default=Path.home() / ".android/debug.keystore")
parser.add_argument("--alias", default="androiddebugkey")
args = parser.parse_args()
home = Path(__file__).resolve().parent
suffix = ".exe" if os.name == "nt" else ""
script = ".bat" if os.name == "nt" else ""

def run(*argv):
    subprocess.run(list(map(str,argv)), check=True)

with tempfile.TemporaryDirectory() as tmp:
    work = Path(tmp)
    res = work / "res"
    shutil.copytree(home / "res", res)
    drawable = res / "drawable-nodpi"
    drawable.mkdir()
    shutil.copyfile(home.parents[1] / "assets/rustemudroid.png", drawable / "brand.png")
    # The mascot in the other accents, written and checked by the desktop
    # client's tests (`src/ui/brand.rs`).
    for picture in sorted((home / "mascot").glob("brand_*.png")):
        shutil.copyfile(picture, drawable / picture.name)
    # The desktop client's fonts and their licences (SIL Open Font License 1.1).
    fonts = work / "assets" / "fonts"
    fonts.mkdir(parents=True)
    for font in ("Inter-Regular.ttf", "Inter-SemiBold.ttf", "SpaceGrotesk-Bold.ttf",
                 "Inter-OFL.txt", "SpaceGrotesk-OFL.txt", "README.txt"):
        shutil.copyfile(home.parents[1] / "assets/fonts" / font, fonts / font)
    jar = args.android_jar.resolve()
    bt = args.build_tools.resolve()
    generated = work / "generated"
    generated.mkdir()
    run(bt / ("aapt" + suffix), "package", "-f", "-M", home / "AndroidManifest.xml",
        "-S", res, "-A", work / "assets", "-I", jar, "-F", work / "home.apk", "-J", generated)
    classes = work / "classes"
    classes.mkdir()
    run("javac", "--release", "8", "-encoding", "UTF-8", "-classpath", jar, "-d", classes,
        *sorted(home.glob("*.java")), *generated.rglob("R.java"))
    run(bt / ("d8"+script),"--min-api","26","--lib",jar,"--output",work,*classes.rglob("*.class"))
    with zipfile.ZipFile(work/"home.apk","a") as apk:
        apk.write(work/"classes.dex","classes.dex",compress_type=zipfile.ZIP_DEFLATED)
    run(bt / ("zipalign"+suffix),"-f","4",work/"home.apk",work/"aligned.apk")
    # The checked-in prototype APK is signed with the developer's Android debug key.
    # For a custom key, set HOME_KEYSTORE_PASSWORD and pass its alias.
    os.environ.setdefault("HOME_KEYSTORE_PASSWORD","android")
    run(bt / ("apksigner"+script),"sign","--ks",args.keystore,"--ks-key-alias",args.alias,
        "--ks-pass","env:HOME_KEYSTORE_PASSWORD","--out",work/"signed.apk",work/"aligned.apk")
    run(bt / ("apksigner"+script),"verify",work/"signed.apk")
    shutil.copyfile(work/"signed.apk",home/"home.apk")
