# RustEmuDroid

[Português brasileiro](README.pt-BR.md) · [Español](README.es-ES.md) · [Windows and Linux downloads](https://github.com/felipemarques/RustEmuDroid/releases/latest) · [Performance history](docs/performance-history.md)

RustEmuDroid runs Android games and apps in one desktop window on x86-64 Windows and Linux. The Rust client starts the virtual machine, displays Android and handles input and window management. Inside the VM, the bundled Android Home opens to your installed games. The desktop client and Home are ad-free. Brazilian Portuguese is the default. Choose English (US) or Spanish (Spain) in **Settings → System → Language** and save to change the desktop controls and Android Home together. Installed games and apps keep their own language settings.

![RustEmuDroid with the Android game library open](docs/screenshots/en-us/games.png)

From v1.2.0, Android Home has three tabs on its left rail. **Games** opens with **Continue playing**: the game you last opened from Home and a **PLAY** button, above your games in the order you open them most from Home, each with when you last played it. **Apps** shows everything else as icons. **Theme** picks the accent color (orange, magenta, cyan, violet, amber or green) and angular or rounded corners. The same choice is under **Settings → Display → Color and corners** on the computer, and changing it in one place changes both. The search box filters the open tab. Home counts only the games opened from Home and reads nothing from other apps.

The desktop window wears the same look from v1.2.0. The session screen, Settings, Help, the other dialogs and the RustEmuDroid Multi manager sit on a near-black page lit softly in the accent color, with translucent panels and fine light borders. Buttons, fields, cards, menus, chips and dialogs follow the corner style, cut at two corners or rounded. **START ANDROID**, **Save** and the manager's start buttons glow, and a slim glowing mark shows the open page in Settings and the chosen Android in the manager. Changing the color or the corners restyles the window at once: Settings shows the choice while it is open, and **Cancel** goes back to the saved one. The crab mascot wears the chosen color too: in the title bar, on the start screen, in Settings and Help, in the manager, in the RustEmuDroid Remote window, on Android Home and in the window and tray icons where the desktop allows it; the icon of the program file and of its shortcuts stays the original red-orange crab. Nothing is lit behind the Android picture while it runs, so games draw as before. [v1.2.0 notes](docs/releases/v1.2.0.md)

*The games in this screenshot were installed on the test profile. A new profile starts with the apps supplied by its Android image.*

## Run a prebuilt version

1. Open the [latest GitHub Release](https://github.com/felipemarques/RustEmuDroid/releases/latest) and find **Assets**.
2. On Windows, extract `RustEmuDroid-vX.Y.Z-windows-x86_64.zip` into a writable directory. On Linux, extract `RustEmuDroid-vX.Y.Z-linux-x86_64.tar.gz` with `tar -xzf` to keep the execute permission. The filename includes the release version in place of `X.Y.Z`. For the current release, v1.10.0, the files are `RustEmuDroid-v1.10.0-windows-x86_64.zip` and `RustEmuDroid-v1.10.0-linux-x86_64.tar.gz`. The release also carries the phone app for [remote play](#remote-play), `RustEmuDroid-Remote-…apk`.
3. On Windows, open `rustemudroid.exe`. On Linux, run `./rustemudroid` in the extracted directory. On a PC without a runtime, choose **Install Android runtime or image**.

| Task | Windows PowerShell | Linux shell |
|---|---|---|
| Check the runtime and virtualization | `.\rustemudroid.exe doctor` | `./rustemudroid doctor` |
| Open the desktop client | `.\rustemudroid.exe ui` | `./rustemudroid ui` |

For a development build, sign in to GitHub, open a successful [Desktop builds run](https://github.com/felipemarques/RustEmuDroid/actions/workflows/build.yml) and download the package under **Artifacts**.

The archive contains only the executable, `rustemudroid.exe` on Windows or `rustemudroid` on Linux. The executable includes the RustEmuDroid Home APK. The Linux executable also carries the small library that protects the video memory with some graphics cards (v0.24.1). The runtime and Android image are supplied separately. The experimental Vulkan cache and performance engines for Windows are built separately and are not part of the download. A source build also requires Rust and Cargo.

## Updates

The first time RustEmuDroid opens, it asks whether to look for new versions. Nothing opens over Android by itself: while Android starts or runs in the window, the question (and What's new after an update) waits behind an **Updates?** (or **What's new**) button in the title bar. If you say yes, it asks GitHub for the number of the latest release when it starts and every 12 hours, and nothing else (see [Update privacy](#update-privacy)). **Settings → System → Updates** turns this on or off, and **Check now** asks at once. When a newer version is out:

- the manager's icon in the tray gets a green sign with an arrow, its tooltip says "RustEmuDroid X.Y.Z is out" and its menu starts with **Update to RustEmuDroid X.Y.Z…**. A notification says so once per version: the icon's own notification on Windows, a desktop notification on Linux when `notify-send` is installed;
- the Android window shows a **New version X.Y.Z** button in its title bar, and RustEmuDroid Multi a line under its title bar, until **Later**.

**Update now** downloads the archive for your system from the release, with its `SHA256SUMS` and their signature `SHA256SUMS.sig`. RustEmuDroid checks that the signature is the one of the release key built into it (Ed25519; the public half is [build-aux/release-key.pub](build-aux/release-key.pub)), that the signed checksums list the archive of the version it installs, newer than the running one, and that the archive matches its line. Only then does it put the new executable in place of the running one; the old one stays beside it as `rustemudroid.previous.exe` on Windows or `rustemudroid.previous` on Linux. The data folder (`.rustemudroid/`), the runtime and the Android images are not touched. When Androids are open it asks first: **Update when they close**, or **Stop all and update**. **Restart now** opens the new version, which shows once what is new in it. Anything that does not match is refused and RustEmuDroid stays as it was, with **Download** to open the release page. A release without a signature, or a build without the release key, offers only **Download** ([Signed checksums](docs/releases.md#signed-checksums)). Releases are signed from v1.8.0. Versions before v1.8.0 cannot update themselves: download v1.8.0 once by hand.

A RustEmuDroid built from a Git checkout, as [Abrir RustEmuDroid.cmd](Abrir%20RustEmuDroid.cmd) builds it, is not replaced by a release. Its **Update now** runs `git pull --ff-only` and the same `cargo build --locked --release --features ui` into the same target folder, only when the checkout has no uncommitted changes, and then offers **Restart now**.

From a terminal, `rustemudroid update` says whether a newer version is out, and `rustemudroid update --install` installs it with the same checks.

### Update privacy

The check is one request for `https://github.com/felipemarques/RustEmuDroid/releases/latest`, made only while **Look for new versions** is on or when you ask (**Check now**, `rustemudroid update`). RustEmuDroid reads the version from the address GitHub redirects to; it names itself `RustEmuDroid/<version>` and sends no identifier, setting or usage data. GitHub sees the request as it sees any visit, with your IP address. Installing downloads the release's files from GitHub. What the windows know about updates stays in `updates.json` in the data folder.

## Prepare the Android runtime

| Requirement | Windows x86-64 | Linux x86-64 |
|---|---|---|
| Hardware virtualization | Enable CPU hardware virtualization in firmware and **Windows Hypervisor Platform** in Windows Features. | Enable CPU virtualization and give your user read/write access to `/dev/kvm`. Check with `test -r /dev/kvm && test -w /dev/kvm`. |
| Desktop and graphics | Install the host GPU driver. | Use an X11 or Wayland session with working OpenGL. Android's sound needs a few system libraries of the engine's window; RustEmuDroid names any that are missing. The APK picker uses the desktop file portal. If games close or freeze Android, choose the **Host GPU** mode: with graphics cards that need it, RustEmuDroid then prepares the emulator's video memory by itself. [Graphics cards on Linux](docs/linux-runtime.md#amd-graphics-on-bare-metal-linux) |
| Android runtime | Use first-time setup, a compatible emulator already installed or a compatible SDK. | Use first-time setup or a compatible x86-64 runtime. |

### First-time setup in RustEmuDroid

1. Choose **Original** for Android 15 AOSP or **Google Play** for Android 17 with the Play Store. The optional **Android 11 (32-bit apps)** is for apps that only have 32-bit code ([below](#apps-with-32-bit-code-only)). Select **Review download** to see the destination, maximum download size and Google's terms.
2. If you accept the terms, select the checkbox and **Download and install**. RustEmuDroid downloads the emulator, ADB and the image directly from Google and verifies each archive's size and checksum. Allow extra disk space for extraction.
3. Select **Use and start this profile**. To add the other image later, open the same installer in **Settings → System**. The installer reuses existing managed components. Each profile has its own app data.

![English setup dialog with the download size and license terms](docs/screenshots/en-us/setup.png)

Setup works without a preinstalled Android SDK, Android Studio, Java or `sdkmanager`. It installs to `%LOCALAPPDATA%\RustEmuDroid\runtime` on Windows or `$XDG_DATA_HOME/RustEmuDroid/runtime` on Linux, which defaults to `~/.local/share/RustEmuDroid/runtime`.

From a terminal, run the executable with `runtime-setup --image original`, `runtime-setup --image google-play` or `runtime-setup --image android11` to review the terms and size. After review, repeat with `--accept-license` to download. Use `--licenses-from <licenses-directory>` to reuse an existing acceptance of the exact terms. For a custom installation directory, add `--destination <folder>` to the setup command, then launch with `--sdk <folder> ui`. RustEmuDroid recognizes its installed emulator and ADB there.

**Windows with a compatible emulator already installed.** RustEmuDroid uses that emulator only when you choose it: set `RUSTEMUDROID_KEMU_ROOT` to its directory, pass the directory with `--sdk`, or create the profile from its image with `init --system-dir`. It is never picked by itself, even in its default location; when no runtime is found, the error names the installation it saw. This path uses the emulator's bundled ADB, Android image and engine with the Host or Auto GPU setting, and the launcher output names that engine at every start.

**Portable runtime on Windows or Linux.** Place the complete platform-specific `emulator/` and `platform-tools/` packages and your `system-images/` tree in a folder named `runtime/` beside the RustEmuDroid executable. Start `ui` from the extracted release directory. The launcher can discover this layout even with Android Studio and the SDK environment variables absent. Keep the Android image and libraries intact. A separate SDK installation can still be selected with `--sdk`.

**SDK installation.**

With `sdkmanager` on your PATH, install the runtime and the optional Google Play image with the following command. Accept the SDK licenses when prompted.

```sh
sdkmanager --install "emulator" "platform-tools" "system-images;android-37.0;google_apis_playstore;x86_64"
```

For a Google APIs image, another supported package is `system-images;android-35;google_apis;x86_64`. `sdkmanager --list` shows the available packages. Existing SDK installations can be located through `ANDROID_HOME`, `ANDROID_SDK_ROOT` or the default SDK location. [SDK Manager](https://developer.android.com/tools/sdkmanager) · [Emulator acceleration](https://developer.android.com/studio/run/emulator-acceleration)

On Ubuntu 24.04 under WSL2, the v0.7.0 Linux release booted Android 17 Google Play with KVM. In WSLg, an arena action game presented 60 frames/s in a match using native OpenGL ES on the integrated host GPU through Direct3D 12. Guest Vulkan used a CPU renderer on this machine. [Setup, driver selection and game measurements](docs/linux-runtime.md)

## Try it without an account

No game, no APK and no store sign-in are needed to see what RustEmuDroid does. **Try it without an account** on the start screen, or the gift button on the right-hand bar under **Install APK**, opens a short list of free, open-source games and apps. One click on **Install and open** downloads the item, checks it, installs it and opens it; Android starts first if it is off. Each item shows its icon, what it tests, its size and its license:

| Item | What it tests | Size |
|---|---|---|
| 3D block world | 3D in OpenGL ES, a keyboard and mouse layout with free look | 44 MB |
| 3D kart racing | 3D in OpenGL ES, a gamepad or the arrow keys | 165 MB |
| Space arena combat | an ARM-only app through the image's ARM translation, 2D and 3D | 47 MB |
| Vulkan platformer | 3D in Vulkan and ARM translation together | 87 MB |
| Vulkan space arcade | Vulkan on x86-64, an on-screen stick for a gamepad or keyboard layout | 74 MB |
| Turn-based 2D dungeon | remote play from a phone, recording and screenshots | 31 MB |

The files come from a public repository of open-source Android apps, straight to this computer, without an account; nothing about you is sent beyond the file request. RustEmuDroid holds the address, size and SHA-256 fingerprint of each file and installs only a file that matches them; any other file is discarded. The games belong to their authors, under free licenses. Below the list, the dialog suggests what to try next: the control scheme editor, a screenshot, a recording, remote play, a second instance and **Close all apps**.

![The Try RustEmuDroid dialog over Android Home, with free games, what each one tests, its size and its license](docs/screenshots/en-us/try-it.png)

The icons come from the same repository, with the same checks, only once the dialog is open; they are kept in `try-it-pictures` next to `launcher.json`.

**Checked** on 2026-12-03 on the Windows test PC (dedicated graphics card, Android 17 with Google Play at 1600 × 900, a new profile): each of the six items was installed and opened from the dialog, between 1½ and 2 minutes from the click to the game in front, mostly the download. In play, Android's frame counter showed 57 frames/s in the block world, 60 in the kart race (menu and track), 55 to 60 in the arena's 3D mode, 60 in the Vulkan platformer, the Vulkan arcade and the dungeon. Remote play with these items was not tried.

## Choose a profile

Open the gear in the title bar. Each profile has its own writable disk, installed apps, accounts and saves. **Original** is the default profile for that working directory. Its Android version depends on the chosen image.

| Configuration | Runtime and first use |
|---|---|
| Original with a compatible emulator | On Windows, a compatible emulator already installed can supply its Android 16 / API 36 image and matching engine with Host or Auto GPU, once you choose it with `RUSTEMUDROID_KEMU_ROOT`, `--sdk` or `init --system-dir`. The tested setup uses ANGLE/Vulkan. |
| Original with the SDK or portable runtime | On first use, the image search checks Google Play API 37.0, Google APIs 36, Google APIs 35, then the newest installed x86-64 AOSP `default` image. Use `init --image` to select a specific package. |
| Android 17 with Google Play | Install the API 37.0 Google Play image, select **Android 17** in **Settings → System → Android profile** and save. This SDK image includes the Play Store and Google Play services. The card indicates when the image is missing. |
| Android 11 (32-bit apps), optional | Install it with the setup wizard (v0.36.0), select **Android 11** in **Settings → System → Android profile** and save. The API 30 Google Play image also runs apps that only have 32-bit code. See [below](#apps-with-32-bit-code-only). |

Gaming profiles request four vCPUs, 8 GiB of guest RAM and 1600 × 900 at 60 Hz. A generic SDK profile requests four vCPUs, 3 GiB and 1080 × 1920. On Windows, the engine of a compatible installed emulator keeps a separate writable disk under `gaming/`.

### Apps with 32-bit code only

The Android 17 image runs 64-bit apps only. Android refuses an app whose native code is only 32-bit (`armeabi-v7a`, `armeabi` or `x86`). From v0.36.0 the client offers an optional **Android 11 (32-bit apps)** profile for those apps. It uses the official API 30 Google Play image, which runs 32-bit x86 code natively and ARM code through its own translation. Choose it in the setup wizard, or answer the dialog that appears when such an install fails. With the image installed, the dialog restarts Android in that profile and installs the app there. Without it, the dialog closes Android and opens the installer on that image. Nothing changes until you answer, and your other profiles keep their data.

The trade-off: it is an older Android with no security updates since 2024, and some new games will not install on it. The emulator's corrections for games are made for Android 17, so in this profile the corrected graphics drivers, device models, the per-game OpenGL ES driver and game rates above 60 Hz stay off. The boot details and Settings say so. The image's terms, shown before the download, limit its translation of ARM apps to developing and testing apps. On the test PC, the image (1.74 GiB with the emulator and ADB) installed through the wizard's path. Android 11 started in 40.8 s on the first boot and 26.3 s after that. An ARMv7-only test app and an x86-only one installed and ran at 60 FPS on the computer's graphics card. [Release notes](docs/releases/v0.36.0.md)

![Setup wizard with the Android 11 image chosen and its trade-off](docs/screenshots/en-us/android11.png)

### Settings

From v1.0.0, Settings (the gear in the title bar, or **Settings** on the session screen) is a dialog with the categories on the left and one page per category:

| Page | What it holds |
|---|---|
| **Display** | Refresh rate, FPS counter, window options, on Windows the picture in the panel, and the accent color and corners shared with Android Home. |
| **Performance** | On Windows: the best performance power mode, the performance engine and the Vulkan memory cache. |
| **Graphics** | Rendering mode, Vulkan graphics card, shared Vulkan memory, the corrected Android graphics drivers and OpenGL ES 3.2 through ANGLE. |
| **Device** | Device model and camera. |
| **Games** | Game profiles, ARM translation for ARM games and where 32-bit apps run. |
| **Audio** | Where Android's sound plays. |
| **Shortcuts** | The keyboard shortcuts. |
| **Remote play** | Sharing when Android starts, and the stream's highest resolution, frames per second, highest bitrate, port and video compression. |
| **System** | Language, Android profile, runtime, image and profile folders, launcher output, the startup check and Android's own settings. |

**Save** and **Cancel** are at the bottom; nothing is saved before **Save**. While Android runs, a change that only applies when Android starts turns the button into **Save and restart Android**. A `launcher.json` from an earlier version loads unchanged: every option kept its saved key and default. [v1.0.0 notes](docs/releases/v1.0.0.md)

![The Display page of Settings, with the category list on the left](docs/screenshots/en-us/settings.png)

To try a high-refresh display, open **Settings → Display → Refresh rate**, choose a rate at or below the monitor's current refresh rate and save. Android restarts. The CLI equivalent is `boot --refresh-rate 90`. **Use profile refresh rate** returns to the profile's own display timing. On supported Android releases, a selection above 60 Hz also requests the higher rate for games during the session. Games can impose a lower limit. [Measurements in a racing game](docs/game-testing.md#managed-windows-runtime-and-android-refresh-rate)

In a smaller window, enable **Settings → Display → Window → Fit video frames to the window** and save. The native player can then transfer fewer pixels per frame while the game renders at its configured Android resolution. Fullscreen uses the native resolution. PNG and MP4 preserve it. GIF and animated JPEG XL use native frames as input and fit the output within 720 × 720. The option is off by default and takes effect during the session. On Windows it applies while the panel copies the frames. [Results in a smaller window](benchmarks/stk-1.5/vulkan-end-scene.md#matching-the-screenshot-stream-to-the-windows-panel)

From v0.26.0, on Windows the panel shows the engine's own picture: the client takes the engine's render surface into its window and the engine presents each frame straight to the screen there, so no frame is copied. Control markers, notices, menus, dialogs and the controls editor stay on top of the live picture, and screenshots, recordings, clips, GIFs and instant replay still work. **Settings → Display → Picture in the panel** chooses **Automatic (the engine draws straight into the window)**, the default, or **Always copy the frames**; changing it restarts Android. When the engine's surface does not appear within 30 seconds, stops being usable, its picture stands still while Android's keeps changing, or the engine's window stops answering for 3 seconds, the panel goes back to copying the frames by itself and says why in **Settings → System → Launcher output**. With the engine of a compatible installed emulator, and on Linux, the panel copies the frames as before. [If the picture looks wrong](#troubleshooting) · [Release notes](docs/releases/v0.26.0.md)

When the panel copies the frames, on Windows it reads Android's screen from a memory region it shares with the engine (from v0.25.0), instead of receiving the pixels of every frame inside the gRPC messages. Nothing has to be turned on and no temporary file is used. This was verified on the Windows test PC with the separately built performance engine, and not yet with the other engines. When the engine refuses the region, does not write into it, shows no picture through it or a read fails, the client goes back to the frames inside the messages by itself and says why in **Settings → System → Launcher output**. On Linux this path has never run against a real engine, so it stays off unless you ask for it. [The variable that chooses the path](#cli-and-storage) · [If the picture looks wrong](#troubleshooting) · [Release notes](docs/releases/v0.25.0.md)

On Windows, open **Settings → Performance → Vulkan memory cache** (experimental) to try a prepared SDK engine. Select its `sdk` folder or the folder containing it with **Choose runtime folder…**, then save and restart Android. The engine uses the selected profile’s Android image and app data. To restore the regular engine, choose **Use default engine** and save. [Prepare the cache engine](experiments/whpx-clock/README.md#2-create-the-private-runtime).

<details>
<summary>Show the Performance page</summary>

![The Performance page of Settings on Windows: power mode, performance engine and Vulkan memory cache](docs/screenshots/en-us/vulkan-cache-settings.png)

</details>

**Settings → Performance → Performance engine** (experimental) selects a separately built Windows engine for the profile. Choose the folder that holds `rustemudroid-engine.json` and `sdk` with **Choose performance engine…**, turn on the options the engine offers, then save and restart Android. The desktop checks the engine's SHA-256 digests at every start. If a file is missing or changed, or the profile does not use an SDK image with the **Host GPU** or **Automatic** mode, it says why and starts Android with the default engine. **Remove performance engine** switches back; the next start restores the profile's `config.ini`. A profile uses either this engine or the Vulkan memory cache. Before going back to v0.22.0 or older, remove the engine, save and start Android once. [Build the engine](experiments/whpx-clock/README.md#4-build-the-performance-engine)

Settings shows a switch only for the options the engine lists. After startup, **Settings → System → Launcher output** names the options the engine confirmed.

| Switch | Default | What it does |
|---|---|---|
| **CPU virtualization tuning** | On | Synchronized clock, fast APIC access and paravirtualized end of interrupt. With engines that list `whpx_apic_hv` (v0.24.0), Windows itself emulates the interrupt controller, which replaces the last two. If the computer does not allow that, the engine keeps them and Android starts normally. |
| **Cached Vulkan memory** | On | Games write graphics memory through a cached path. |
| **Graphics commands through shared memory** | On | Graphics commands go through a shared-memory ring, which keeps about one extra processor core busy while a game runs. Writes `hw.gltransport=asg` to the profile's `config.ini`. |
| **Compose the screen with Vulkan** | On | The computer composes Android's screen with Vulkan, and Android uses ANGLE for OpenGL ES. |
| **Dedicated cores for Android** | On | Each virtual processor gets its own physical core, never core 0. Available when the PC has more physical cores than the profile's virtual processors plus two. |
| **Reduce Android kernel protections** | Off | Turns off processor vulnerability mitigations and memory clearing inside Android. Use it only on a profile dedicated to games. |

On the same page, under **Power**, **Windows best performance power mode while Android runs** turns on the Windows Best performance power mode while Android is open and restores the previous mode when it closes. It works with any engine, is off by default and is not used on battery power. [Latest measurement with this engine](#latest-benchmark) · [Earlier series and limits](docs/performance-history.md#performance-engine-in-uncapped-mailbox)

## Several instances

Starting with v1.1.0, each profile is an **instance**: an Android with its own apps, accounts and data that can run at the same time as others, each in its own window. The Android image stays in the runtime, shared read-only; each instance keeps only what it writes. Profiles from earlier versions (Original, Android 17 and Android 11) show up as instances where they already were: nothing is moved or deleted, and only `instances.json` is added to the data folder.

Open the **RustEmuDroid Multi** manager with `rustemudroid manager` (on Windows, also through [Abrir RustEmuDroid Multi.cmd](Abrir%20RustEmuDroid%20Multi.cmd) in a checkout). The manager's menu button makes shortcuts on the desktop and in the Start menu (on Linux, in the applications menu), for the manager and for the [remote window](#play-another-computers-android), and so does `rustemudroid manager --shortcut`.

From v1.3.0 the manager also lives in the system tray (the notification area on Windows), with the app's icon. Opening RustEmuDroid (the usual window, its shortcuts or an instance's window) puts it there when it is not there yet, one icon per data folder, and closing the manager's window leaves it there. A click on the icon opens the manager or brings it to the front. Its menu opens the manager, opens the [remote window](#play-another-computers-android) (**Open RustEmuDroid Remote**), starts each stopped instance or brings an open one's window forward, stops all, and quits. **Quit** closes only the manager: the instances' windows keep running, and with Androids running it asks first whether to keep them or stop them all. **Manager settings → Keep the manager in the system tray** turns this off. On Linux the icon uses the StatusNotifierItem protocol over D-Bus, with nothing to install; on a desktop without a tray it does not start, and closing the manager's window quits it as before. [v1.3.0 notes](docs/releases/v1.3.0.md)

![RustEmuDroid Multi manager with three Android 11 instances](docs/screenshots/en-us/manager.png)

- **New instance** makes a clean Android from an installed image or a **copy** of another stopped instance, with a resolution (Tablet, Phone, Ultrawide or Custom, each with its DPI), cores and memory. A copy keeps Android's sparse files sparse and takes the space of the data, not the image's full size.
- The gear of each line changes the name, resolution, cores, memory and sound (**Mute Android**; **Mute while the window is minimised**, on Windows) and deletes the instance after a confirmation. Cores, memory and screen go to the instance's `config.ini`, only those keys, and apply the next time its Android starts. Copying and deleting are blocked while the instance is open.
- **Start selected** opens one window per instance, with the chosen interval between them; **Stop selected** asks each window to shut its Android down and close, as its close button does; **Arrange windows** puts the open windows in a grid or a cascade on the free area of the manager's screen. On Linux, arranging works on X11; on Wayland the system does not let one program move another's windows.
- In each instance's window, the title bar's **Instances** button opens the manager (or brings it to the front), and **Settings** shows that instance's options: **Display → Resolution**, **Performance → Cores** and **Memory**, **Audio → Mute**. The profile cannot be switched there: each instance opens in its own window.
- Each instance's disk space is measured (the space its files really take), and cores, memory and resolution come from its `config.ini`. The state is live: stopped, starting or running, with the ADB serial.

![New instance dialog with image, starting point, resolution, cores and memory](docs/screenshots/en-us/manager-new.png)

For several instances at once, 2 cores and 3 GB each are usually enough. Each session picks free console and ADB ports without racing another one that starts at the same moment, and each window's ADB stays on the serial it verified. With the performance engine's **Dedicated cores for Android**, instances pin their virtual processors to the same cores; turn that option off for instances that run together. On the Windows test PC, two Android 11 instances with 2 cores and 3 GB started together (36.2 s and 28.4 s to `sys.boot_completed=1`), were arranged side by side and shut down normally in 4 s; copying one of them took 2.2 s. Two Android 17 instances made, copied, started, arranged, stopped and deleted with the manager's buttons also started together. The engine gives each Android 17 instance at least 4 GB, and the list shows the memory it used. [Release notes](docs/releases/v1.1.0.md)

```sh
rustemudroid instances list
rustemudroid instances create "Farm 1" --image android11 --cores 2 --ram 3072 --screen 1280x720@240
rustemudroid instances clone "Farm 1" "Farm 2"
rustemudroid instances start "Farm 1" "Farm 2" --interval 5 --wait
rustemudroid instances arrange --layout grid --per-row 2
rustemudroid instances stop "Farm 1" "Farm 2"
```

`instances` also has `rename`, `set` (cores, memory, screen and sound) and `delete --yes`. An instance is named by its name, its ID or its number in `instances list`, and `rustemudroid ui --instance <name>` opens the window of one of them.

## Game profiles

From v0.30.0 the client applies settings by itself to some games, by their Android package name: a built-in table that ships with the client, and your own entries in `game-profiles.json` next to `launcher.json` (they come first). An entry can be limited to integrated or dedicated graphics; the client reads which card the engine chose for Android from the engine's log. **Settings → Games → Game profiles** shows the card, the profile in use while its game is in front, and a switch per game to keep the defaults.

| Setting | When it applies |
|---|---|
| OpenGL ES driver (`gles_driver`: `angle` or `native`) | Set in Android while it starts, for every game in the table. From v0.32.0 a game without this setting gets ANGLE when its APK carries `libUE4.so`, and a choice the client added is taken back when its entry goes. A game of that engine's newer version (found by its library in the APK) gets ANGLE when the instance has a device model, and every app you installed gets it with **Settings → Graphics → OpenGL ES 3.2 (through ANGLE)**; `native` wins in both cases. |
| Launch options (`launch_extras`) | A game opened without them is opened again with them, once per game process. |
| Shared Vulkan memory, Vulkan compatibility layer options (`vulkan_layer`), refresh rate (`refresh_rate`) | Fixed when Android starts. The first time the game is in front without them, the client asks once whether to restart Android with the game's settings and opens the game again; it never restarts by itself. The refresh floor applies only while the game is in front, at most at the monitor's rate. `refresh_rate: 60` (v0.32.0) marks a game that holds 60 frames per second: at 90 or 144 Hz the restart offered is at 60 Hz. If you set such a game to draw more than 60 in its own settings, answer **Not now**: in the v0.33.0 test a battle arena game ran at 58 FPS after the offer instead of 80 at 90 Hz ([v0.33.0 notes](docs/releases/v0.33.0.md)). |
| Graphics card name (`gpu_identity`) | Off unless an entry asks for it. On Windows, Vulkan reports that name, and optionally vendor and device IDs, from the start of the game's process while it is in front; other apps opened meanwhile see the real card. |
| Device model (`device`, v0.35.0) | Fixed when Android starts, like the settings above. A model chosen in **Settings → Device → Device model** applies to every app of the profile. See [device models](docs/game-profiles.md#device-models). |

The built-in table holds three cases measured on the test PC: a game that needs ANGLE on every card (since v0.2.1), and two games on an integrated card, one with shared Vulkan memory (stuck on its loading screen before, 44.1 FPS after) and one started on OpenGL ES 3.0 through ANGLE (ended in Android's Vulkan driver before, 29.9 FPS after; the game holds 30). `RUSTEMUDROID_GAME_PROFILES=0` turns profiles off. When an app ships only 32-bit code, installing it now says so: the Android image runs 64-bit apps only. From v0.36.0 it also offers the [Android 11 profile](#apps-with-32-bit-code-only). [Release notes](docs/releases/v0.30.0.md)

From v0.32.0, after a round of tests with games from the Play Store, the table also holds four games that need ANGLE (three stopped at start with “only supports ES 3.1+” or “only supports OpenGL ES 2”, one drew the ground of its maps black) and two games that hold 60 frames per second with `refresh_rate: 60` (at 90 Hz they were shown at 44 and 55 FPS instead of 47–51 and 59.9). A game of the same engine without a profile is found by `libUE4.so` in its APK, while Android starts or the first time it comes to the front, and gets ANGLE; a user's entry with `gles_driver: native` keeps Android's own driver (from v0.33.0 these games start with it too, at the same frame rate and a higher processor cost in the test, so the table and the rule keep ANGLE). The graphics card name now reaches every process of a game (`package:name`). The packages whose ANGLE choice the client added are kept next to the virtual device, and their choice is taken back when they no longer have a reason for it; a choice set by hand stays. [v0.32.0 notes](docs/releases/v0.32.0.md)

From v0.35.0 a **device model** makes Android present itself to apps as a known high-end phone: model, brand, manufacturer, board and chip, and that phone's graphics card name. The build fingerprint stays the image's own. Some games offer their highest frame rates only on phones they know. In the test, the battle arena game (`com.mobile.legends`) offered a fourth "High Frame Rate" option with a model. At 120 Hz it ran at 89.7 FPS with that option, against 76.5 with the highest one it offered before. Choose a model for every app of a profile from the list in **Settings → Device → Device model**, or for one game with `device` in its profile; Android restarts only after you accept. It applies to the Android image the client knows. The [guide to game profiles](docs/game-profiles.md) explains every field, how to try and measure a profile and how to contribute one. `rustemudroid profiles check` checks your `game-profiles.json`, `profiles devices` lists the models and `boot --device-model <id>` starts Android with one. [v0.35.0 notes](docs/releases/v0.35.0.md)

The list also has a high-end tablet and a phone with another chip and graphics family, and each model says in Settings and in `profiles devices` what it is good for. Advanced users can add models of their own in a `devices.json` next to `launcher.json`: each value is checked before it reaches Android, a model with a mistake or with a built-in id is skipped with the reason in the boot details, and the rest work like the built-in ones ([your own device models](docs/game-profiles.md#your-own-device-models)).

![The Device page of Settings with a device model chosen](docs/screenshots/en-us/device-model.png)

From v0.38.0, after a second round with Play Store games, the table puts a large online shooter on Android's own OpenGL ES driver with the `phone-a` model at 120 Hz (through ANGLE it ended when its graphics level was changed; 29 FPS before, about 75 FPS after the restart), gives a shooter with a training map 120 Hz (59.9 FPS before, 117.2 after) and puts a role-playing game on ANGLE (Android's own driver ended it during its logo). Android holds a game at 60 frames per second for the life of its process if the process started before games could pass 60, so after the restart a profile above 60 Hz asks for, the client now lets games pass 60 before it opens the game, and opens a game that started too early again, once. With the corrected graphics drivers or a device model, Android's modem works again: the phone process no longer stops responding every few seconds. Android's own OpenGL ES driver now also draws ASTC textures kept in 2D arrays, which it showed black, such as the ground of that shooter's maps. [v0.38.0 notes](docs/releases/v0.38.0.md)

## Help

From v0.34.0 the **?** button in the title bar opens Help at **Games and profiles**, a plain-language guide to how the client handles games. It shows the four steps between opening a game and playing it (you open it; the client looks for a profile in your `game-profiles.json`, then in the built-in table; a game without one whose APK carries `libUE4.so` gets ANGLE and is reopened once; a restart, such as 60 Hz, is only offered), where the profiles are in Settings, the four kinds of adjustment and when to decline the 60 Hz offer, the profiles loaded right now, and how to write your own profile: the actual path of the file next to `launcher.json`, an example to copy and a button that opens the folder. It ends with the store and account problems that no setting of the emulator solves and other useful settings. **Settings → Games → Game profiles → How does this work?** opens the same page. The other tabs are **Getting started**, **Remote play** (v0.37.0), **Shortcuts** and **About**, all in the language chosen in Settings. [v0.34.0 notes](docs/releases/v0.34.0.md)

![Help open at Games and profiles, with the four steps between opening a game and playing it](docs/screenshots/en-us/help.png)

## Remote play

From v0.37.0, RustEmuDroid shares the Android running on your computer with other devices on your home network, so you can play it on your phone. The phone app is **RustEmuDroid Remote**, an APK published with each release. The picture and the sound go to the phone, the phone's touches come back to Android, and the person at the computer can keep playing at the same time. There is no account and no server in between: the phone talks straight to the computer, encrypted. [v0.37.0 notes](docs/releases/v0.37.0.md)

### Install the app on your phone

You need a 64-bit phone with Android 8.0 or later on the same Wi-Fi as the computer.

1. On the phone, open the [latest release](https://github.com/felipemarques/RustEmuDroid/releases/latest) in the browser. Under **Assets**, tap `RustEmuDroid-Remote-v1.10.0-debug-signed.apk` to download it.
2. Open the downloaded file, from the browser's notification or its downloads list. The first time, Android asks to let the browser install unknown apps: tap **Settings**, turn on **Allow from this source**, go back and tap **Install**. If Android then warns about an unknown app, tap **More details** → **Install anyway**: the app is not from a store, and its source is this repository.
3. Open **RustEmuDroid Remote**. You can turn the browser's permission off again afterwards.

The APK is signed with a test key while the project has no release key. Android may refuse to install a later release over it; then uninstall the app first and pair again. The `.sha256` file next to the APK holds its checksum.

### Pair the phone and play

1. On the computer, start Android, click the **Remote play** icon (a screen with waves) on the right-hand bar and tick **Share this Android on the home network**. The first time, the system may ask whether RustEmuDroid may communicate on networks: allow **Private networks** only.
2. Click **Make a pairing link**. A square code shows up. It works once, for 5 minutes.
3. On the phone, tap **Scan the computer's code** and point the camera at it (allow the camera the first time). Without a camera, click **Copy link** on the computer, send the link to the phone and tap **Paste link**.
4. Check that the phone and the computer show the same 6-digit safety number.

The picture fills the phone and turns with it. Touch it to play; the phone's back button is Android's **Back**. The small handle at the top (•••) opens **Back**, **Home**, **Recents**, **Figures** (frame rate, delay, size) and **Disconnect**. Next time, tap the computer under **Paired computers** in the app while sharing is on. Leaving the app ends the session.

![Remote play in Help: what it is, pairing a phone, security and the network prompt](docs/screenshots/en-us/remote-help.png)

### Play another computer's Android

From v1.4.0, another computer's Android opens in a window of its own, **RustEmuDroid Remote**, apart from the window of this computer's Android, which keeps running. Open it in any of these ways; when the data folder's remote window is open already, each of them brings that window forward (on Windows) instead of opening a second one:

- **Open RustEmuDroid Remote** in the menu of the RustEmuDroid icon in the system tray (the notification area on Windows), which every open of RustEmuDroid puts there (unless it is turned off in the manager's settings).
- **Connect to another computer** in the RustEmuDroid window, on the session screen or in the **Remote play** window.
- Its shortcut. The remote window's **Create shortcut** button, under the list of computers, makes **RustEmuDroid Remote** shortcuts on the desktop and in the Start menu (Windows) or an entry in the applications menu (Linux, `~/.local/share/applications/rustemudroid-remote.desktop`) and says where; once they exist the button reads **Shortcut created**. `rustemudroid remote --shortcut` and the manager's shortcut button make the same shortcuts. A shortcut opens the remote window without starting this computer's Android.
- `rustemudroid remote` from a terminal.

In a checkout on Windows, [Abrir RustEmuDroid Remoto.cmd](Abrir%20RustEmuDroid%20Remoto.cmd) builds the client and opens the window, or focuses it.

1. On the other computer, share its Android and make a pairing link, as for a phone, and copy the link.
2. In the remote window, paste the link and click **Connect**, or click **Connect** next to a computer under **Paired computers**.
3. The other computer's Android fills the window with its picture and sound. Mouse, keyboard and gamepads play it with the other computer's controls for the game in front; when that computer turns its controls off, keys go to Android as they are, as they do there. F11 switches to full screen; **Disconnect** brings the list back.

`rustemudroid remote connect <link>` opens the window and connects at once. On Linux the window plays the sound through the system's sound server, loading the server's playback library only when the sound starts: on a system without it the window still opens, the session goes on without sound and the bar says why.

### Security and limits

- Sharing is off until you tick it. While it is on, RustEmuDroid waits for connections only on the computer's private network addresses (10/8, 172.16/12, 192.168/16 and IPv6 unique local addresses), and only paired devices get a session.
- Pairing takes the one-time code. The phone keeps the computer's certificate and the computer keeps the phone's; both sides check them on every connection (TLS 1.3), and the picture, sound and touches travel encrypted. The safety number lets you see that nobody sits in between.
- In the **Remote play** window, **Paired devices** → **Remove** ends that device's sessions and it must pair again; untick **Can control** to let a device only watch.
- RustEmuDroid never creates or changes firewall rules. If the home network shows as public on the computer, change it to private.
- This version works on the home network only; connections over the internet are not offered.
- Another computer can be the other side too: see [Play another computer's Android](#play-another-computers-android). `remote host`, `remote devices list` and `remote devices revoke <id>` do the rest from the command line.

**Measured** on 2026-11-30 on the Windows test PC (dedicated graphics card, Android 17 at 1600 × 900, a kart race replay as the game). While a device received the stream, the game drew 132.6 frames a second against 142.4 without it, 6.9 % fewer (median of nine replays each over three boots; per boot the loss was 2.9 % to 8.5 %; a client on the same PC that receives the stream without decoding it stands in for the phone). A client that also decodes on the same PC costs the game 14–17 %, so judge remote play from another device. The stream reached the client at 57–59 frames a second, 3 ms after the window's picture. In an Android 16 emulator on the same PC, the phone app paired with the link, showed the panel's picture during the race at 57.8 frames a second, 16 ms after the window's picture (95th percentile 28 ms) through Android's own decoder, played the sound, a tap on the phone opened a Settings page on the computer's Android, and removing the phone on the computer ended its session with a message. A real phone over Wi-Fi has not been measured yet.

![The race on the phone app, in an Android emulator](docs/screenshots/remote-phone-game.webp)

## Use the desktop controls

| Task | How to do it |
|---|---|
| Find and install apps | Search under **Games** or **Apps**. Long-press a card to change its category. The install button on the right accepts a single APK and refreshes the library. |
| Install by dragging | Drag one or more `.apk` files from the file manager onto the window, the Android picture included. They are installed one after another in that window's Android (started first if it is off, or once it is ready), a notice at the bottom shows each one, and **Open** starts the app. Android's refusals are explained in plain words. Bundles of several APKs (`.xapk`, `.apks`) are not supported yet. On Linux this works in an X11 session; on Wayland use the install button. |
| Scroll the Android library | With the pointer over the cards in **Games** or **Apps**, use the mouse wheel or a vertical two-finger scroll on a touchpad. |
| Navigate Android | The four-square button opens Apps. The title bar also contains **Back**, **Home** and **Recent apps**. Home returns to Games. Next to them, **Close all apps** (a square with a cross) empties Recent apps in one click, as the **Clear all** past the last card of Android's overview does: Android ends those apps and Home comes to the front. Home, the keyboard and Android's own services keep running. Click to tap and drag to swipe. |
| Map a keyboard or controller | Open a game and click the keyboard icon. Choose **Button**, click a touch target, then press the physical key or controller button. For WASD or the left stick, choose **Directional control**, click the center of the virtual stick and adjust its radius. Right-click a marker to remove it. **Save** stores relative coordinates for that Android package. Windows gamepads use XInput. |
| Adjust media | The right toolbar controls Android media volume, mute and screen rotation. Hold a volume button to change several levels. From v1.3.0 each click also shows Android's own volume bar. |
| Use a webcam | In **Settings → Device → Camera**, select a front or rear host webcam, starting with index 0. Save and restart Android to apply hardware changes. Grant camera access inside the Android app when needed. A simulated front camera is also available. |
| Choose where Android's sound plays | **Settings → Audio → Audio output** (v0.27.0). **System default** is preselected and follows the computer's default output, also when you change it while Android is open; with it the engine starts exactly as before. Pick another device to send Android there, then save and restart Android. On Windows, RustEmuDroid plays that sound itself; on the test PC a touch sound reached the device no later than through the engine's own output. If the saved device is disconnected when Android starts, Android uses the system default and a notice at the bottom right of the window says so. On Windows the same happens when the device goes away while Android is open, and the sound returns to it when it is back; **Settings → Audio** shows where the sound of the running session plays. From the command line, `audio-outputs` lists the devices and, on Linux, `boot --audio-output <ID or name>` selects one. [How it works and its limits](docs/releases/v0.27.0.md) |
| Fullscreen and version | Press **F11**. Move the pointer to the top or right edge to reveal controls in fullscreen. The title bar and **?** dialog show the version. |

![About dialog with the application logo and version](docs/screenshots/en-us/about.png)

**Stop Android** stops the VM and returns to the panel. Closing the window with **X** or the system close shortcut shows the shutdown screen. The native window keeps responding until the VM exits, then closes automatically. This also works during boot. Closing an idle panel takes effect immediately.

![Window waiting for Android to shut down](docs/screenshots/en-us/shutdown.png)

After stopping Android, the session screen lets you start the same profile again with **START ANDROID**. It shows the mascot, the profile's name with a status line and chips that summarise the profile: cores, RAM, resolution, refresh rate and render mode. The chips show only what the profile's files say. Below are **Settings**, **Connect to another computer** and **Open captures folder**. After a session in the same run of the client, a **Last session** panel shows how long Android took to be ready.

![Session screen after stopping Android, with START ANDROID, the profile's chips and the last session](docs/screenshots/en-us/idle.png)

The crab moves during startup and shutdown, in About, and when Android Home has no matching items. The game view keeps the mascot off the rendering path.

![Preview of the desktop mascot animation](docs/mascot-preview.png)

Click **? → Shortcuts** in the title bar to see the available keys, what each one does and when it works.

![Shortcuts in the Help window](docs/screenshots/en-us/shortcuts.png)

## Capture gameplay

| Action | Shortcut | Output |
|---|---|---|
| Screenshot | **Ctrl+Shift+S** | Full-resolution PNG of the guest display |
| Start or stop video | **Ctrl+Shift+R** | Silent H.264 MP4 with a 30 FPS target |
| Record a moment | **Ctrl+Shift+J** | The next three seconds as an animated JPEG XL at 10 FPS |
| Save a recent highlight | **Ctrl+Shift+H** | The previous three seconds as an animated JPEG XL at 10 FPS, with instant replay enabled |
| Record a GIF | GIF tool in the sidebar | The next three seconds as a looping GIF at 10 FPS |

To keep a goal or an overtake you just saw, open the clock on the sidebar and enable instant replay **before** playing. Once the buffer is ready, press **Ctrl+Shift+H** after the highlight, or save it from that menu. The buffer is off at the start of each Android session. Turning it off discards its unsaved footage.

![Instant replay menu in the English desktop client](docs/screenshots/en-us/replay.png)

Open the folder button on the sidebar to find your files in `captures/` beside `launcher.json`. PNG works directly in Rust. Install FFmpeg with `libx264` for MP4 and `libjxl_anim` for animated JPEG XL. Set `RUSTEMUDROID_FFMPEG` to an executable path if FFmpeg is outside PATH. Animations fit within 720 × 720 and keep their aspect ratio. The window waits for pending exports when you close it.

## Create a control scheme

Open a game and click the keyboard icon in the sidebar to open **Game controls**. Choose keyboard/mouse or gamepad to show that device's button hints. Both devices can still send input. Adjust the hints' opacity or switch schemes here. Under **Mouse sensitivity**, change X for horizontal movement and Y for vertical movement while aiming or using mouse free look. The active game scheme saves both values. Set either axis to 1.00 for its original speed.

![Game controls menu over a racing game](docs/screenshots/en-us/controls.png)

**Keep several layouts for one game.** Click **Manage profiles** in the keyboard menu. Choose **New profile** for an empty layout or **Duplicate** to copy the current positions and bindings. Enter a name, such as *Driving*, and click **Apply**. Choose **Edit controls**, drag the controls onto the game's buttons and click **Save**. To switch while playing, select a saved layout under **Game profile** in the keyboard menu. Each game remembers its last selection when you reopen it. You can also rename, delete, import or export profiles in **Manage profiles**.

![The profile manager showing two control layouts for a racing game](docs/screenshots/en-us/profiles.png)

During gameplay, press **Ctrl+Shift+P** to switch to the next saved profile for the current game. After the last, the shortcut returns to the first. The name on screen confirms the selection.

Choose **Controls editor** from the menu or press **Ctrl+Shift+A**. Drag a control from the palette onto the game, then select it to bind an input and adjust its properties. For movement, drop a **D-pad** over the game's virtual joystick. Assign **Up**, **Down**, **Left**, and **Right** individually in **Control settings**. Click the center of the D-pad to select it and drag the lower-right handle to match the game's joystick. The handle and panel adjust the same radius. Under **Controller stick**, choose **Left** or **Right** to steer with that stick alongside the direction keys. Choose **Off** to use only the assigned directions. Click **Save** to apply the scheme.

**Try a game's own keys before mapping movement.** Keys that no control uses go to Android as they are, and some games read WASD themselves. A D-pad holds a finger on the game's screen while a direction key is down. On a screen where the game sends the hero to the spot you touch, such as some town or world maps, the hero walks toward the D-pad's place and keeps walking after you let go, because the game finishes the trip. Leave movement unmapped if the game already answers WASD, or keep a profile without the D-pad for those screens.

For maps that pan when dragged, drop **Edge scroll** on a clear spot in the map and save. Move the pointer to an edge of the game display to pan toward it. Adjust the horizontal and vertical margins and speeds in **Control settings**. Move the pointer away from the edge to stop.

For games that respond to motion sensors, add **Tilt**, bind a key or button, and choose the X, Y, or Z axis and an angle from −45° to +45° in **Control settings**. Hold the binding to tilt the virtual device relative to its current orientation. Release it to restore the original orientation. This control requires virtual sensor support.

For click-to-move games, drop **MOBA joystick** over the virtual stick and use **Place hero** to mark the hero's on-screen position. Right-click a destination to move the stick in that direction. Adjust the stick radius and hero speed for the game. Assign **Stop movement** if you want to interrupt a move. Use **MOBA ability** to aim a skill from its own in-game control.

Place **Free look** over the game's camera control. Bind the four directions individually, or enable **Look with the mouse** and hold its assigned key while moving the mouse. For an app or map that scrolls when dragged, drop **Scroll** on the surface and use the wheel over the game display. Adjust the speed and amplitude, and choose whether Scroll overrides other wheel mappings.

For an on-screen steering wheel, place **Rotate** at its center and enable **Single-touch wheel**. Set the starting contact angle, radius and turn angle. With a positive turn angle, the main binding turns clockwise and **Reverse turn** turns counterclockwise. Each direction holds one contact until you release its binding. **Rotate** uses two fingers by default.

The palette has 15 tiles for 14 control types. **Mouse wheel** is a ready-made **Swipe** binding for one wheel direction.

![The controls editor showing a W, A, S, D D-pad over a racing game's main menu](docs/screenshots/en-us/editor.png)

*The game's language can be changed in its own settings.*

## Build from source

Install current stable Rust with Cargo. Windows also needs the Visual Studio C++ Desktop build tools and Windows SDK. On Ubuntu 24.04, install the native dependencies:

```sh
sudo apt-get update
sudo apt-get install -y build-essential pkg-config libudev-dev libwayland-dev libxkbcommon-dev libx11-dev libxi-dev libxrandr-dev libxcursor-dev libgl1-mesa-dev
```

```sh
git clone https://github.com/felipemarques/RustEmuDroid.git
cd RustEmuDroid
cargo build --locked --release --features ui
cargo run --locked --release --features ui -- ui
```

On Windows, [Abrir RustEmuDroid.cmd](Abrir%20RustEmuDroid.cmd) builds the release client and opens it, or focuses its existing window. [Abrir RustEmuDroid Multi.cmd](Abrir%20RustEmuDroid%20Multi.cmd) does the same for the instance manager, and [Abrir RustEmuDroid Remoto.cmd](Abrir%20RustEmuDroid%20Remoto.cmd) for the remote window. Omitting `--features ui` builds the CLI. On Linux the build also compiles a small C library with `cc` (part of `build-essential`), which the client loads into the engine with graphics cards that need it.

## CLI and storage

```sh
cargo run --locked -- doctor
cargo run --locked -- init --image "system-images;android-35;google_apis;x86_64"
cargo run --locked -- boot --headless --check --gpu auto
cargo run --locked -- boot --help
```

To use the Android image of a compatible emulator installed on Windows, with a separate data directory:

```powershell
cargo run --locked -- --state-dir .rustemudroid/emulator init --system-dir "<emulator folder>/system-img"
cargo run --locked --release --features ui -- --state-dir .rustemudroid/emulator ui
```

Use the same `--state-dir` for initialization, boot and UI. The default is `.rustemudroid/windows/` or `.rustemudroid/linux/` relative to the working directory. `launcher.json` holds preferences. The active profile contains the AVD and `boot-*.log`. `RUSTEMUDROID_FIRST_CONSOLE_PORT` (an even port from 5554 to 5584) starts the port search further up, for test sessions that must leave the first pairs free. `boot --check` waits for `sys.boot_completed=1` and stops that VM. `--timeout` sets the boot deadline in seconds and `--engine sdk` explicitly selects the SDK engine. The client selects free ports and verifies the AVD path before sending shutdown commands.

On Windows, `boot --vulkan-cache-runtime <folder>` starts the profile with a prepared Vulkan cache engine, and `boot --performance-engine <folder>` starts it with a performance engine and its default options, without the kernel option. The two cannot be combined. The performance engine writes `hw.gltransport` to the profile's `config.ini` and records the original lines in `rustemudroid-performance.json` beside it. The next start without the engine restores them.

```powershell
.\rustemudroid.exe --state-dir 'D:\Android\MyProfile' boot --gpu host --performance-engine 'D:\Android\PerformanceEngine'
```

On Linux, set `RUSTEMUDROID_AMD_LINUX` before starting the client to diagnose the video memory handling with graphics cards that use it: `off` starts the engine as before v0.24.1, and `stock`, `full-size` or `all-types` forces that memory mode.

Set `RUSTEMUDROID_VIDEO_TRANSPORT` before starting the client to choose how the panel gets its picture (v0.25.0). `inline` keeps every frame inside its gRPC message, the path of v0.24, on Windows and on Linux. `shared` asks for shared memory, which is what turns it on on Linux, where it uses a file in `/dev/shm` and has never run against a real engine. Without the variable, Windows uses shared memory and Linux does not.

```powershell
$env:RUSTEMUDROID_VIDEO_TRANSPORT = 'inline'; .\rustemudroid.exe ui
```

`audio-outputs` lists the computer's audio outputs, one per line: the ID, the name and, for the system default, a mark (v0.27.0). On Linux, `boot --audio-output <ID or name>` plays Android on that output of the sound server. An `--audio-output` that cannot be honoured stops before anything starts, with a message and exit code 2: no output has that ID or name, the outputs cannot be listed, it is combined with `--headless`, or it is used on Windows, where only the RustEmuDroid window can play on another device (choose it in **Settings → Audio** instead).

```sh
./rustemudroid audio-outputs
./rustemudroid boot --audio-output '<ID from the list>'
```

On Windows, `RUSTEMUDROID_PANEL` overrides **Settings → Display → Picture in the panel** for tests (v0.26.0): `engine-child` shows the engine's render surface and `frames` copies the frames. `RUSTEMUDROID_VIDEO_TRANSPORT` then chooses how the copied frames travel.

## Performance and troubleshooting

### Latest benchmark

**SuperTuxKart 1.5 in uncapped Vulkan on the RTX 4070 Ti SUPER · December 1, 2026 · the published v0.38.0 client.** In one session that alternated the players on the RTX 4070 Ti SUPER, RustEmuDroid measured more than BlueStacks, Kemu and LDPlayer 14 in this replay on this PC, both at a 1600 × 900 panel and with the windows maximised, by median and by mean. The session repeated the series of November 29 below step for step with the new client.

| Player | Window not maximised | Window maximised |
|---|---:|---:|
| **RustEmuDroid v0.38.0**, the engine's surface in the panel | **522.5 FPS** median, 512.2 mean (6 boots, 12 laps) | **530.9 FPS** median, 510.9 mean (6 boots, 12 laps) |
| BlueStacks 5 Pie64 · Android 9 | 444.9 FPS median, 425.5 mean (2 boots) | 465.9 FPS median, 465.2 mean (2 boots) |
| Kemu 0.7.1 · Android 16 | 403.6 FPS median, 398.8 mean (2 boots) | 382.2 FPS median, 378.6 mean (2 boots) |
| LDPlayer 14 · Android 14 | 334.3 FPS median, 333.8 mean (2 boots) | 345.6 FPS median, 344.0 mean (2 boots) |
| RustEmuDroid v0.33.0, the same panel | not run | 545.9 FPS (1 boot) |

All players ran the game's built-in Black Forest replay at High with Vulkan and game VSync off (Mailbox, uncapped), at 1600 × 900 in Android (90 Hz; LDPlayer sets 240 Hz). The PC was the Windows test PC (Ryzen 9 8945HS; GeForce RTX 4070 Ti SUPER, connected directly over PCIe and driving the primary monitor) in the Windows Best performance power mode, with both monitors at 120 Hz (100 Hz on November 29). FPS comes from the game's own frame report; the median is the middle lap value and the mean the mean of the lap values. The players took turns in one session between 09:13 and 11:04, with two timed laps per boot after a warm-up lap and no other test work running; every step completed and none was retried. A presentation trace (PresentMon) ran in every step of every player. Other programs used 0.45–0.82 host core during the sampled laps, except between about 10:29 and 10:51, when Chrome, the desktop compositor and remote-desktop software were busier (0.95–1.64), during the lowest laps of BlueStacks, of RustEmuDroid at both sizes and of Kemu and LDPlayer maximised; those laps are counted. Each player was put on the RTX 4070 Ti SUPER and checked there as before. For BlueStacks and LDPlayer that meant setting their per-app Windows graphics preference to "Let Windows decide" for the session and restoring it afterwards; the restored values matched a snapshot taken before.

At 1600 × 900 RustEmuDroid measured, by median, 17.4% more than BlueStacks, 29.5% more than Kemu and 56.3% more than LDPlayer 14 (by mean 20.4%, 28.4% and 53.5%). Maximised it measured, by median, 14.0% more than BlueStacks, 38.9% more than Kemu and 53.6% more than LDPlayer 14 (by mean 9.8%, 34.9% and 48.5%). BlueStacks maximised measured more than on November 29 (465.2 against 405.7) and was the steadiest condition of the session; four RustEmuDroid laps, three of them in the busier stretch, were below its fastest lap (466.9). In every v0.38.0 boot, 98.8–99.2% of the engine's presents went to the screen by independent flip on a plane of the card; all the other players' presents were composed. Against the client-only follow-up of November 30 (565.3 and 530.1, means) v0.38.0 measured 9.4% and 3.6% less, and the one v0.33.0 boot of this session measured 545.9 maximised, which one boot does not establish as a difference. **The limits:** one game and one replay on one PC, with two boots per condition for the other players.

The Rust window was the published v0.38.0 executable (SHA-256 `ce176e2c…c007`), started by a lab harness on a disposable Android 17 Google Play profile with the engine's environment set and the corrected Android graphics drivers on, the client's default. The performance engine is built from the published source kit and is not part of the download; the default engine was not measured. BlueStacks ran the debuggable variant of the game package, the others the same base package. [Full record: per-lap values with their times, present modes, each player's card, window sizes, host load, identities and the settings check](benchmarks/stk-1.5/windows-rtx4070-v0380-peers.md)

### Previous benchmark

**SuperTuxKart 1.5 in uncapped Vulkan on the RTX 4070 Ti SUPER · November 29, 2026 · the published v0.29.0 client.** In one session that alternated the players on the RTX 4070 Ti SUPER, RustEmuDroid measured more than BlueStacks, Kemu and LDPlayer 14 in this replay on this PC, both at a 1600 × 900 panel and with the windows maximised. The panel's picture reached the screen on a plane of the graphics card instead of through Windows' compositor, which is the change in v0.29.0.

| Player | Window not maximised | Window maximised |
|---|---:|---:|
| **RustEmuDroid v0.29.0**, the engine's surface in the panel | **514.7 FPS** (5 boots, 10 laps) | **503.1 FPS** (6 boots, 12 laps) |
| BlueStacks 5 Pie64 · Android 9 | 385.9 FPS (2 boots) | 405.7 FPS (2 boots) |
| Kemu 0.7.1 · Android 16 | 413.6 FPS (2 boots) | 388.5 FPS (2 boots) |
| LDPlayer 14 · Android 14 | 307.5 FPS (2 boots) | 311.4 FPS (2 boots) |
| RustEmuDroid v0.27.3, the same panel | not run | 385.7 FPS (1 boot) |

All players ran the game's built-in Black Forest replay at High with Vulkan and game VSync off (Mailbox, uncapped), at 1600 × 900 in Android (90 Hz; LDPlayer sets 240 Hz). The PC was the Windows test PC (Ryzen 9 8945HS; GeForce RTX 4070 Ti SUPER, connected directly over PCIe and driving the primary monitor) in the Windows Best performance power mode. FPS comes from the game's own frame report. The players took turns in one session between 12:07 and 14:09, with two timed laps per boot after a warm-up lap and no other test work running. A presentation trace (PresentMon) ran in every step of every player. Other programs used 0.60–1.36 host core during the sampled laps, except one RustEmuDroid lap at 2.47 while Windows' malware scanner was running. Each player was put on the RTX 4070 Ti SUPER and checked there as in the series before. For BlueStacks and LDPlayer that meant setting their per-app Windows graphics preference to "Let Windows decide" for the session and restoring it afterwards. Windows listed both monitors as active the whole time; they may have been switched off at the plug, which the session could not see.

At 1600 × 900 RustEmuDroid measured 24.5% more than Kemu, 33.4% more than BlueStacks and 67.4% more than LDPlayer 14. Its slowest lap (484.1) was above the fastest lap of any other player (436.8). Maximised it measured 24.0% more than BlueStacks, 29.5% more than Kemu and 61.6% more than LDPlayer 14, and 30.5% more than the one v0.27.3 boot of the same session. In every v0.29.0 boot, 98.7–99.0% of the engine's presents went to the screen by independent flip on a plane of the card; in the v0.27.3 boot all of them were composed. Compared with the evening before on this card, the client went from 384.6 to 514.7 at 1600 × 900 and from 370.4 to 503.1 maximised. The other players measured about the same as then or more. **The limits:** one game and one replay on one PC, with two boots per condition for the other players.

The Rust window was the published v0.29.0 executable (SHA-256 `75ccfa98…6a8c`), started by a lab harness on a disposable Android 17 Google Play profile with the engine's environment set. The performance engine is built from the published source kit and is not part of the download; the default engine was not measured. Two client boots at 1600 × 900 did not finish booting. The retry of the second stopped in its first timed lap when the game crashed in its own Vulkan renderer, so that condition has five boots instead of six. BlueStacks ran the debuggable variant of the game package, the others the same base package. All four BlueStacks steps completed their laps and then ended with exit status 1 while closing the player, as in the earlier series. [Full record: per-lap values, present modes, each player's card, window sizes, host load, identities and what failed](benchmarks/stk-1.5/windows-rtx4070-v0290-peers.md)

**Follow-up with the published v0.33.0 client · November 30, 2026.** The same replay on the same card, RustEmuDroid alone (three boots per condition, 14:52–15:19): **565.3 FPS** at a 1600 × 900 panel and **530.1 FPS** maximised, 9.8% and 5.4% more than v0.29.0 in the series above (514.7 and 503.1). 98.7–98.9% of the engine's presents still went to the screen by independent flip. No other player ran in this session, the monitors ran at 120 Hz instead of 100 Hz, and the corrected Android graphics drivers were on (the v0.29.0 series ran without them), so the gain is not attributable to one change and the comparison with the other players above is unchanged. [Record](benchmarks/stk-1.5/windows-rtx4070-v0330-client.md)

### Earlier measurements

The figures below were measured on earlier releases and stay here as history. Where a report names the client version, it is given. [Performance history from the first prototype](docs/performance-history.md)

**November 28, 2026, evening · SuperTuxKart 1.5 in uncapped Vulkan on the RTX 4070 Ti SUPER · the published v0.27.3 client.** RustEmuDroid measured 384.6 FPS at a 1600 × 900 panel and 370.4 FPS maximised, against BlueStacks' 390.9 and 390.1, Kemu's 377.5 and 370.3 and LDPlayer 14's 306.8 and 311.0: level with BlueStacks at 1600 × 900 and behind it maximised. [Full record: per-lap values, each player's card, window sizes, host load, identities and what failed](benchmarks/stk-1.5/windows-rtx4070-child-window-panel-peers.md)

**November 28, 2026, morning · SuperTuxKart 1.5 in uncapped Vulkan on the RTX 5070 Ti · the v0.26.0 release candidate.** RustEmuDroid measured 443.7 FPS at a 1600 × 900 panel and 432.1 FPS maximised, against BlueStacks' 364.9 and 330.0, Kemu's 331.1 and LDPlayer 14's 302.1, with one boot per condition for BlueStacks and Kemu. [Full record: per-lap values, window sizes, host load, identities and what failed](benchmarks/stk-1.5/windows-rtx-child-window-panel-peers.md)

**November 27, 2026 · SuperTuxKart 1.5 in uncapped Vulkan on the RTX 5070 Ti · a pre-release build of the v0.25.0 client, not the published executable.** One session compared the panel's shared memory path with the path of v0.24 and with BlueStacks. It did not establish a lead over BlueStacks.

| Arm | Game FPS | Laps |
|---|---:|---:|
| BlueStacks 5 Pie64 | 361.0 | 6 |
| RustEmuDroid, panel through shared memory, 800 × 450 panel | 397.6 | 4 |
| RustEmuDroid, panel through shared memory, default 1040 × 585 panel | 401.0 | 4 |
| RustEmuDroid, frames inside the messages (the v0.24 path), 800 × 450 panel | 372.4 | 4 |

The workload, PC and power mode were as above, with the arms alternated between 10:23 and 11:07 and other programs using 0.74–1.09 host core during the timed laps, and **Fit video frames to the window** on. BlueStacks measured 361.0 there against 419.3 on November 26, about 14% lower, with the cause unknown, so that session did not establish a lead. The Rust window was a build of commit `a7efd99`, the first two feature commits of v0.25.0 on the v0.24.0 source, started by a lab harness; Kemu and the default engine were not measured. [Full record: per-lap values, host load, identities and what failed](benchmarks/stk-1.5/windows-rtx-mailbox-shared-memory-panel-bluestacks.md)

**November 26, 2026 · SuperTuxKart 1.5 in uncapped Vulkan on the RTX 5070 Ti · RustEmuDroid client v0.22.0.** In the alternated series of that day BlueStacks was ahead in both Windows power modes.

| Windows power mode | RustEmuDroid, performance engine | BlueStacks 5 Pie64 | BlueStacks ahead by |
|---|---:|---:|---:|
| Balanced | 392.9 FPS (2 laps) | **402.5 FPS** (4 laps) | 2.4% |
| Best performance | 393.6 FPS (8 laps) | **419.3 FPS** (4 laps) | 6.5% |

Both players ran the game's built-in Black Forest replay at High with Vulkan and game VSync off (Mailbox, uncapped), at 1600 × 900 and 90 Hz in Android, on the Windows test PC (Ryzen 9 8945HS, GeForce RTX 5070 Ti). FPS comes from the game's own frame report. The players took turns in one session between 16:06 and 16:47, with other programs using 0.54–0.68 host core during RustEmuDroid's laps. RustEmuDroid ran the official Android 17 Google Play image on the separately built performance engine, with the settings of all six switches, including **Reduce Android kernel protections**, and with the interrupt controller emulated by Windows, in an 800 × 450 panel. BlueStacks ran Android 9 in its own player.

The Rust window was the **v0.22.0** client, and a test operator applied the engine settings around it. This is a historical comparison on an older client. Releases v0.23.0 and v0.24.0 added the client's own way of applying these settings, and v0.24.1 changed Linux behaviour only; none of them was timed here. The performance engine is built from the published source kit and is not part of the download. The default engine and Kemu were not measured in this series. RustEmuDroid's Balanced figure comes from one boot, because one run was refused at start and a second boot was lost to an adb timeout. [Full record: per-lap values, identities and what failed](benchmarks/stk-1.5/windows-rtx-mailbox-hypervisor-apic-bluestacks.md)

The Windows benchmarks compare PUBG menu transitions and Training Grounds with the SuperTuxKart replay on the dedicated and integrated GPUs. Each result identifies the scene, frame counter and graphics settings. [FPS comparison table](docs/game-testing.md#fps-comparisons-on-the-windows-test-pc)

To compare PUBG on your own PC, record the same scene in RustEmuDroid and BlueStacks. The collector reports how often Android presented a new game frame and how long the longest pause lasted. [Commands and measurement method](docs/game-testing.md#record-a-game-scene-on-your-own-pc)

The [Radeon 780M benchmark](benchmarks/stk-1.5/radeon-780m/README.md) compares integrated graphics across RustEmuDroid, Kemu and BlueStacks. It includes per-run measurements and host GPU verification.

For a repeatable graphics test on Windows, try **FPS WW2 URP → Start Game → Level 1**. Choose a source in **Settings → Display → FPS counter** to see the game's counter. For a second Vulkan workload, open **andar → Continue → Begin → Skip** and face the gate in the rain. Both scenes have measurements on the Radeon 780M and RTX 5070 Ti. [FPS WW2 URP results](docs/game-testing.md#radeon-780m-vulkan-compatibility) · [ANDAR results and download](docs/game-testing.md#andar) · [All game tests](docs/game-testing.md)

**PUBG and SuperTuxKart on Windows, v0.18.0 and v0.21.1.** At 1600 × 900 on the RTX 5070 Ti, PUBG's Lobby and Inventory route at Balanced/High averaged 25.20 Android presentations/s on RustEmuDroid 0.18.0 and 29.58 on BlueStacks Pie64. The first Inventory close took 1.60–1.68 s on Android 17 and 0.17 s on Pie64. At 90 Hz on the RTX, the same x86-64 build of SuperTuxKart averaged 85.62 game FPS on RustEmuDroid 0.21.1, 90.02 on Kemu 0.7.1 and 89.99 on BlueStacks in two High/Vulkan FIFO replays per player. On the integrated Radeon 780M, in an earlier series whose report does not name the client version, SuperTuxKart High averaged 59.71 game FPS on the Android 17 Vulkan profile, 59.87 on Kemu and 59.99 on BlueStacks, both using OpenGL ES, with a 60 FPS cap. [PUBG results and frame times](docs/game-testing.md#pubg-inventory-retest-with-rustemudroid-v0180) · [SuperTuxKart graphics settings and results](benchmarks/stk-1.5/radeon-780m/README.md) · [90 Hz replays on v0.21.1](benchmarks/stk-1.5/windows-current-three-players.md)

### Troubleshooting

- **FPS.** In **Settings → Display → FPS counter**, choose **Rust panel** to count frames processed for drawing, or **Game surface** to count new presentations of the foreground game; **Off** hides the counter. Click **Save** to apply immediately. A dash means the counter is warming up or Android has no identifiable game surface. A stationary surface can show zero. On Windows, while the panel shows the engine's own surface (v0.26.0), it processes no frames, so **Rust panel** shows Android's count as well. The game’s own profiler measures its internal render rate.
- **Black screen or slow graphics.** Run `doctor`, check the selected Vulkan adapter and try Host or Auto. On Linux, **Automatic** may end in the emulator's software renderer, so choose **Host GPU** to use the graphics card; with a graphics card, the engine draws OpenGL ES with the processor in **Automatic** unless the `glxinfo` program is installed. [What Automatic chooses](docs/linux-runtime.md#what-automatic-chooses-on-a-linux-pc-with-a-graphics-card) Software/SwiftShader can help isolate driver issues. The SDK engine uses a GLES compatibility path with the image of a compatible installed emulator on Linux.
- **A game says “… only supports ES 3.2+”.** Android's own OpenGL ES driver offers version 3.1; ANGLE, which draws OpenGL ES over Android's Vulkan, offers 3.2 (on the test PC's dedicated card a test program in Android read `OpenGL ES 3.2` with the full 3.2 extension set). Turn on **Settings → Graphics → OpenGL ES 3.2 (through ANGLE)** for the instance, save and restart Android: every app you installed then draws OpenGL ES through ANGLE, except games whose profile has `"gles_driver": "native"`, and an app installed while Android runs is opened again once with ANGLE. To give ANGLE to one game only, add an entry with `"gles_driver": "angle"` to `game-profiles.json` instead. The option is off by default and needs the Android 17 Google Play image, the **Host GPU** or **Automatic** mode and Android's Vulkan on the graphics card; otherwise **Technical details** say it was not applied. Games of the newer version of the engine above (found by its library in the APK) ask for 3.2 when the instance has a device model, because that engine then picks generic settings that turn Vulkan off; the client gives them ANGLE by itself in that case. Some games close or draw wrongly through ANGLE (in our tests a game of that engine's newer version ended within 2 s, and a large online shooter ended when its graphics level changed); their built-in entries keep Android's own driver. [Game profiles](#game-profiles)
- **A game says “This device only supports OpenGL ES 2/3 … only supports ES 3.1+” or “only supports OpenGL ES 2”.** Its engine could not get an OpenGL ES context from Android's own driver. From v0.33.0 Android's corrected EGL driver gives it one (see the next entries). From v0.32.0 the client sets ANGLE for such a game by itself when its APK carries `libUE4.so`, and opens it again; for a game it does not detect, add an entry with `"gles_driver": "angle"` to `game-profiles.json` next to `launcher.json` and restart Android. [Game profiles](#game-profiles) · [v0.32.0 notes](docs/releases/v0.32.0.md)
- **“Unreadable settings” at start, or a different Android than usual.** From v0.31.1 a `launcher.json` that cannot be read stops the start: the window names the file and the line and column of the error, and Android waits. A common cause is a Windows path typed with single backslashes: write each backslash twice (`C:\\Users\\...`) or use forward slashes, then choose **I fixed it, try again**. **Start with the default settings** keeps the old file as `launcher.json.bad-<date>` next to it. The command line (`doctor`, `init`, `boot`) refuses that data directory with the same explanation. Up to v0.31.0 such a file was replaced by the defaults without a message, and on a PC with a compatible emulator installed in its default folder the client could make a new profile from that emulator's image and boot it, without Google Play. From v0.31.1 that emulator is used only when you choose it, and the launcher output names its engine at every start. [v0.31.1 notes](docs/releases/v0.31.1.md)
- **The picture in the panel looks wrong: torn, or two frames mixed.** When the panel on Windows copies the frames (**Always copy the frames**, the engine of a compatible installed emulator or after a fallback), from v0.25.0 it copies each frame from memory it shares with the engine, and the engine does not synchronise its writes with the reader, so a frame can now and then be drawn torn until the next one replaces it. **Settings → System → Launcher output**, and **Technical details** on the session screen, name the path in use: `Panel video: memory shared with the engine.`, or `Panel video: frames inside the control channel; shared memory was not used because …` with the reason. The client goes back to the frames inside the messages by itself when the engine refuses the memory region, does not write into it, shows no picture through it or a read fails. The new path was verified with the separately built performance engine only. To rule it out, close the client, set `RUSTEMUDROID_VIDEO_TRANSPORT=inline` and start it again; the line then says that the variable turned shared memory off. On Linux shared memory is off unless `RUSTEMUDROID_VIDEO_TRANSPORT=shared` is set, and it has never run against a real engine there. [The variable](#cli-and-storage) · [How it works and its limits](docs/releases/v0.25.0.md)
- **The panel copies frames although Automatic is chosen, or the engine's picture looks wrong.** From v0.26.0, **Settings → System → Launcher output** and **Technical details** name the panel's path: `Panel: the engine's render surface, inside the client's window; …`, or `Panel: frames copied from the engine; the engine's surface was not used because …` with the reason: the surface did not appear within 30 seconds, it stopped being usable, Windows refused a call, its picture stood still while Android's kept changing or, from v0.27.1, its area stayed one flat colour while Android showed a picture (both tried again 60 seconds later, three times at most), or the engine's window stopped responding for 3 seconds. The check judges the picture only while the panel is on a monitor and nothing covers it. Up to v0.27.1 the surface stayed black in the panel on a computer whose graphics card that draws the engine's picture has no monitor of its own; from v0.27.2 the panel changes the surface's size only inside the engine's window, which keeps the picture there, and the panel is black for about a second at each size change ([v0.27.2 notes](docs/releases/v0.27.2.md)). On a computer with two graphics cards, up to v0.28.0 the engine's picture could be copied from one card to the other and composed by Windows at every frame, which cost frame rate; from v0.29.0 the engine's window waits next to the monitor that shows the client, so Windows can show the picture on the screen without composing it, and the panel is sized once more when the client moves to another monitor ([v0.29.0 notes](docs/releases/v0.29.0.md)). If the panel still goes black for a few seconds every minute before it copies the frames again, the engine's surface shows nothing on that computer: choose **Always copy the frames** ([v0.27.1 notes](docs/releases/v0.27.1.md)). A small engine window shows for about 0.2 seconds at boot; that is known and needs an engine change. At 150% display scaling this path was only partly checked. With a gamepad connected the client repaints 60 times a second, which costs game FPS while control markers are shown. To rule the path out, choose **Settings → Display → Picture in the panel → Always copy the frames** and save; Android restarts with the path of v0.25.0. [How it works and its limits](docs/releases/v0.26.0.md)
- **Testing integrated graphics on a Windows PC with two GPUs.** Select the integrated adapter under **Settings → Graphics → Vulkan graphics card**. Android's display compositor can still use the other GPU for OpenGL. To match both, locate the running `qemu-system-x86_64.exe` in Task Manager, add that specific executable in Windows **Settings → System → Display → Graphics**, and choose the option that names the integrated GPU. Restart Android. This Windows preference applies to other instances using the same executable. [How we verified both renderers](docs/game-testing.md#inventory-on-the-radeon-780m)
- **Vulkan memory allocation crashes on some integrated GPUs.** On Windows, select the **Android 17 Google Play** profile, choose **Host GPU** or **Automatic**, and explicitly select the integrated GPU under **Settings → Graphics → Vulkan graphics card**. Turn on **Shared Vulkan memory (integrated graphics)** under **Settings → Graphics → Vulkan memory** (the setting names the GPU it was made for), then save and restart Android. This experimental setting is off by default, applies per profile, and was verified with Android Emulator SDK 37.3.10.
- **A game of a widely used engine's newer version closes about 25 seconds after it starts on Linux.** Its log ends with `PSO->VulkanPipeline == 0`: the game asked Vulkan for a pipeline that must not be compiled, and Android's Vulkan driver answered in a way the game does not expect. The Windows client has handled this since v0.27.3; the Linux client now loads a small Vulkan layer into the engine that compiles such pipelines instead, and the engine log says `vulkan guard: pipelines asked to return early are compiled instead` when it acts. Use the **Host GPU** mode. `RUSTEMUDROID_VULKAN_GUARD=0` turns the layer off. Under WSL2 the game stopped this way without the layer and reached its first level with it; it was not yet run on a Linux PC with a graphics card. [Details](docs/linux-runtime.md#pipelines-that-games-ask-to-return-early)
- **Games close or freeze Android on Linux with some graphics cards.** Choose the **Host GPU** mode: on Linux, **Automatic** may end in the emulator's software renderer: up to v1.2.0 it always did, because the client started the engine with `-no-window`, and from v1.2.1 it still did under WSL. From v0.24.1 the client prepares a video memory protection for the engine and, with the host GPU, shows Android the card's whole video memory instead of the small window the processor reaches. **Technical details** shows a line about the graphics card on Linux. If the driver still loses the device, the failure now reads `The graphics driver lost the device and the engine exited (…)` with the log path. If Android stops with a message about processor virtualization and graphics memory, enabling **Above 4G Decoding** and **Resizable BAR** in the firmware or using Linux 6.13 or newer should avoid it; neither was measured. `doctor` prints the same advice when it applies. All of this was measured on one PC with a dedicated graphics card and Linux 6.8. [Measurements and limits](docs/linux-runtime.md#amd-graphics-on-bare-metal-linux)
- **`Engine exited (exit code: 0xc0000094)` when a game opens.** The engine stopped on a division by zero inside the graphics card's driver. This happens with some games that use a compressed texture format the graphics card does not support, with both panel paths, so **Always copy the frames** and the other settings do not avoid it. From v0.26.1 the failure says so in the three languages and names the app that was open. From v0.27.3 the client avoids the case it knows of with the default engine (next entry); otherwise start Android again and keep that game closed. [Release notes](docs/releases/v0.26.1.md)
- **A Vulkan game ends the engine about 20 seconds after it starts.** Up to v0.27.2, on Windows, some Vulkan games ended the engine 20 to 26 seconds after they were opened, with a division by zero inside the graphics driver (the failure above), or stopped on their own and went back to Home. From v0.27.3 the client places a small compatibility layer between the engine and the Vulkan loader, with the default engine and the engines built from it, which handles the two requests behind it; the engine log shows a line beginning with `vulkan guard:` when it acts, and **Technical details** say why if the layer could not be installed. To start the engine without it, set `RUSTEMUDROID_VULKAN_GUARD=0` in the client's environment. [v0.27.3 notes](docs/releases/v0.27.3.md)
- **A Vulkan game ends the engine as a match starts, an OpenGL ES game shows only its menus over a black scene, or a game stops at start because it gets no OpenGL ES context, or the ground of a game on Android's own OpenGL ES driver is black.** Four faults of the Android 17 image's own graphics drivers cause this: its Vulkan driver passes an undefined value from some descriptor updates on to the engine, which then ends; its OpenGL ES encoder refuses half-float colour targets in OpenGL ES 2 and drops every draw into them; corrected from v0.33.0, its EGL driver refuses `EGL_CONTEXT_FLAGS_KHR` set to 0, which games of a widely used engine pass ([v0.33.0 notes](docs/releases/v0.33.0.md)); and, corrected from v0.38.0, its OpenGL ES entry library sends ASTC textures kept in 2D arrays to the host undecoded, and a graphics card without ASTC draws them black ([v0.38.0 notes](docs/releases/v0.38.0.md)). From v0.31.0 the client starts Android with a corrected copy of both drivers when the profile uses the Android 17 x86_64 image of build CE2A.260420.051.A2: it writes a copy of the image's vendor disk with the libraries replaced (four from v0.38.0) into the profile's virtual device folder (`vendor-qemu.img`, about 74 MB), and an uncompressed copy of its first-stage ramdisk that mounts `/vendor` from that disk into the profile's `guest-drivers` folder (about 3.4 MB). The system partition, its verification data and the build properties stay as they are; other images and the engines of other installed emulators are left alone. **Technical details** show `Android graphics drivers: corrected Vulkan and OpenGL ES versions` with the image, or why the image's own drivers are in use. To go back to them, untick **Settings → Graphics → Android's drivers → Corrected Android graphics drivers** for the profile, or set `RUSTEMUDROID_GUEST_DRIVERS=0` in the client's environment. The libraries are built from the drivers' sources by `native/android/guest-drivers/build-guest-drivers.sh`, which also records their licences. [Measurements](docs/game-testing.md#corrected-android-graphics-drivers) · [Build](native/android/guest-drivers/README.md)
- **No sound, or the sound plays on another device.** With **System default** the engine plays on the computer's default output itself. With another device chosen, on Windows the RustEmuDroid window plays the sound: **Settings → Audio** shows where the sound of the running session plays and why, and **Settings → System → Launcher output** lists every change (`Android sound moved to the system default output.`, `Android sound is back on …`, `Android sound is not playing. …` with the reason). A device that is unplugged or disabled while Android runs is replaced by the default output, and the sound returns to it within a few seconds of its return. To rule the window's player out, choose **System default**, save and restart Android: the engine then plays its own sound as before v0.27.0. [How it works and its limits](docs/releases/v0.27.0.md) From v1.2.1, on Linux the panel starts the engine with a hidden window, which plays sound; up to v1.2.0 it ran the windowless engine, which has none. The hidden window needs an X server (`DISPLAY`, which most Wayland sessions also provide) and the system libraries of the engine's window, such as `libxkbfile.so.1`, `libSM.so.6`, `libICE.so.6` and the sound server's `libpulse.so.0`. When one is missing, Android still opens, without sound, and a notice at the bottom right of the window lists the libraries to install (on Ubuntu: `sudo apt install libxkbfile1 libsm6 libice6 libpulse0`), then restart Android. [v1.2.1 notes](docs/releases/v1.2.1.md)
- **Several ADB devices.** Run `adb devices -l` and use `adb -s <serial>` to target the correct instance. Look up the session serial in the launcher output.
- **A large online shooter closes during startup on Android 17 Google Play.** Starting with v0.2.1, the launcher selects the built-in ANGLE driver for that game when using host or automatic GPU rendering on this x86-64 image with Vulkan support. Existing per-app preferences take precedence. On Linux, v0.13.3 skips adding the preference when the session confirms that Vulkan selected a CPU device. On the test PC's dedicated GPU this fixed the native EGL crash when the game presented a frame. [Android per-app graphics drivers](https://developer.android.com/games/develop/vulkan/overview)
- **The same shooter stays on its studio logos on the Android 16 image of a compatible emulator.** Open **Settings → Games → ARM games**, turn on **Lightweight ARM translation for ARM games** and save. The option shows only with that emulator's Android 16 image on the Original profile. If Android is running, choose **Save and restart Android**. In RustEmuDroid’s Original profile, build 21718 reached the update prompt in 56 seconds and then the welcome screen. In a fresh profile in that emulator's own player, the same build crashed before the Lobby with both translation settings. This setting applies to all ARM apps during that boot. [Original profile test](docs/game-testing.md#pubg-startup-on-kemu-android-16) · [Test in the emulator's own player](benchmarks/pubg-mobile/windows-kemu-qt-21718.md)
- **Missing games after switching.** Return to the profile where you installed them. A fresh clone contains neither installed games nor accounts.

## Architecture and verification

| Component | Role |
|---|---|
| [Desktop UI](src/ui.rs) | Rust, eframe/egui and Glow. Owns the native window, controls, settings and shutdown screen. |
| [Experimental GPUI viewer](experiments/README.md) | A separate Rust window can display live Android video. Playing the same recorded kart clip with the published viewers on the test PC's integrated GPU, Windows recorded 71.18 presentation events/s for GPUI and 82.50 for the current Glow renderer. [Measurements](experiments/results/windows-viewers-stk-presentmon.md#published-gpui-lab-v011) · [Screenshot](experiments/screenshots/gpui-en-US.png) |
| [VM lifecycle](src/android.rs) | Discovers the SDK and images, creates AVDs, launches the selected emulator and waits for its exit. On Windows it also checks and starts the cache or performance engine chosen for the profile. On Linux it prepares the video memory protection for graphics cards that need it and reads the engine log for a lost graphics device or a frozen VM. |
| [Video memory protection](native/linux/userptr_guard.c) | Small C library for Linux, built with the client and loaded into the engine when the computer's graphics card needs it. |
| [Display and input](src/display.rs) | Subscribes to `EmulatorController.streamScreenshot` over authenticated local gRPC, retains the latest pending RGBA frame and forwards touch and key input. On Windows the panel by default holds the engine's render surface as a child window, so the engine presents straight into the client's window, and the client draws its overlays above it in a layered window, watches that the engine answers and that the picture lives, and falls back to copied frames by itself (v0.26.0). When frames are copied, on Windows the engine writes each frame into a named memory region the client creates, and the messages only announce it (v0.25.0, verified with the performance engine). On Linux, and whenever the engine refuses the region, does not write into it, shows no picture through it or a read fails, the pixels travel inside the messages. [Engine surface](src/display/engine_window.rs) · [Shared region](src/display/shared_frames.rs) · [When it is used and when the client falls back](src/display/adaptive_video/shared.rs) |
| [Audio output](src/audio_output.rs) | Lists the computer's audio outputs and plans the engine's start for the chosen one: nothing changes for the system default, `QEMU_PA_SINK` on Linux, `-no-audio` on Windows. There the window plays the engine's audio stream on the chosen device, falls back to the default output and returns, and stops the device stream after 5 seconds of silence (v0.27.0). [Player](src/audio_output/windows.rs) · [Device choice](src/audio_output/windows/route.rs) · [Engine stream](src/display/audio.rs) |
| [Instances](src/instances.rs) | The `instances.json` list, earlier profiles listed where they are, making, copying (sparse files stay sparse), renaming and deleting, each instance's `config.ini` keys, the measured disk space and the requests to the windows to close or move. [Manager](src/ui/manager.rs) · [Window side](src/ui/instance_window.rs) · [Command line](src/instances/cli.rs) |
| [Android Home](android/home) | Native Android activity with Games, Apps and Theme tabs. Reads launcher entries through PackageManager, uses app banners or icons and records its own launches for **Continue playing** and the order of Games. Exchanges the accent color and corners with the client through an ADB broadcast, and carries Inter and Space Grotesk under the SIL Open Font License. The desktop client installs the embedded development APK through ADB. |

Run `cargo test --locked --features ui` for the offline tests. On Linux they also build and run the video memory protection library's own test, which needs a C compiler. [GitHub Actions](.github/workflows/build.yml) tests and builds release binaries for Windows and Ubuntu x86-64 on pushes, pull requests and manual runs. Guest tests require a local AVD. To repeat the native Windows close test, set `RUSTEMUDROID_TEST_STATE` to the absolute directory of an idle launcher profile, then run `cargo test --locked --features ui real_window_paints_until_android_exits -- --ignored --nocapture`.

To rebuild Android Home, install a JDK, a platform `android.jar` and Android Build-Tools. Run `python android/home/build.py <android.jar> <build-tools-dir>`. The script uses `~/.android/debug.keystore` by default and supports `--keystore` and `--alias`. To upgrade existing installations, retain the signing identity and update the version code in the manifest and [installation check](src/controls.rs).

## License

RustEmuDroid is free software under the GNU Affero General Public License, version 3 only (`AGPL-3.0-only`). The full text is in [LICENSE](LICENSE). If you modify RustEmuDroid and let other people use your version over a network, you must offer them its source code. The Rust dependencies keep their own licenses; [deny.toml](deny.toml) lists the licenses they may use, and the build workflow checks them.
