# Android 17 Google Play on Linux

The Linux x86-64 executable from the [v0.7.0 release](https://github.com/felipemarques/RustEmuDroid/releases/tag/v0.7.0) booted the Android 17 Google Play image in the integrated desktop window on Ubuntu 24.04 under WSL2 and WSLg. The test used the Linux Android Emulator 37.3.10, KVM and a dedicated AVD. Android reported version 17, API 37 and the `x86_64` ABI. The package manager found Google Play services (`com.google.android.gms`) and the Play Store (`com.android.vending`). The test used no Google account.

| Startup | Time reported by RustEmuDroid to `sys.boot_completed=1` |
|---|---:|
| First boot of the new AVD | 166.8 s |
| Next startup of the same AVD | 29.4 s |

Both times precede any check that a game can draw or respond to input. This setup stored the AVD on a Windows volume mounted in WSL. Each time represents a single observation on that configuration.

These two boots used Google's SwiftShader software renderer. The Ubuntu Vulkan loader exposed only a CPU device. A separate run on the same machine exercised hardware OpenGL through WSLg as described below. Bare-metal Linux remains untested on this host.

## Home and game input

Pressing Android Home brought the bundled RustEmuDroid Home to the foreground. Android also resolved the default Home action to `org.rustemudroid.home/.HomeActivity`. The Games tab showed the test game after installation.

The test game, a multiplayer party action game (x86-64 build), displayed its main menu at 1600 × 900. A touch sent through ADB to **Play** opened the three game modes pictured below. The test ended at mode selection. It did not measure a match or the desktop input latency.

![The test game on the Linux Android guest after opening Play, showing the single player, teams and free-for-all choices.](linux-bombsquad.webp)

`.apk` files dragged from the file manager onto the client's window are installed in that window's Android in an X11 session, where the window receives dropped files through the X drag-and-drop protocol. In a Wayland session the window library the client uses does not hand dropped files to the window yet, so a drop does nothing there; install with the **Install APK** button, which opens the desktop's file picker.

<a id="select-the-radeon-780m-for-opengl-es-in-wslg"></a>

## Select the integrated GPU for OpenGL ES in WSLg

On this Ubuntu installation, a default X11 EGL context selected the CPU renderer. With the D3D12 OpenGL driver selected explicitly, the same probe reported `D3D12 (<adapter name>)` for the integrated or the discrete GPU of the test PC, depending on the adapter name. The Android test used the integrated GPU. The installed driver version was 25.2.8. [WSLg graphics support](https://github.com/microsoft/wslg#opengl-accelerated-rendering-in-wslg)

After initializing the profile under **Repeat the boot**, close the current emulator and run this command from the same Linux shell. The three environment variables apply to this launch and its children. Replace `<adapter name>` with part of the name of the GPU you want, as the probe reports it.

```sh
MESA_LOADER_DRIVER_OVERRIDE=d3d12 GALLIUM_DRIVER=d3d12 \
MESA_D3D12_DEFAULT_ADAPTER_NAME='<adapter name>' \
./rustemudroid --sdk "$sdk" --state-dir "$state" --lang en-US ui --gpu host
```

The existing Android 17 AVD reached `sys.boot_completed=1` in 23.1 s on one startup. The emulator log and Android's `dumpsys SurfaceFlinger` both identified the OpenGL ES translator on the integrated GPU through D3D12. With the test game in the foreground, Android reported OpenGL ES 3.1. For Vulkan, the same emulator log identified a CPU device and the guest's `cmd gpu vkjson` listed only a `Goldfish GFXStream` device backed by the CPU renderer. Vulkan games and games using ANGLE over Vulkan in this configuration still use a software Vulkan backend. Both API readings matter when interpreting a benchmark.

Starting in v0.13.3, the Linux launcher skips adding the automatic ANGLE preference for a large online shooter (package `com.tencent.ig`) when the boot log identifies the selected Vulkan device as a CPU renderer. For existing profiles, read the per-app preferences below to verify which driver Android will use. Match the name on `Selecting Vulkan device` to its reported physical device type. The GLES renderer can use a different adapter.

### The test game in an active round

In the test game, open **Settings → Advanced → Benchmarks**, then scroll to **Stress Test**. Both trials used the default random playlist, eight simulated players in the test settings, a 30-second round setting and a 1600 × 900 display. Screenshots taken before and after each sample showed play continuing in the same round. Samples crossing a scene transition were excluded.

| Game surface | Presentations | Span | Presentations/s | Median frame interval | P95 frame interval |
|---|---:|---:|---:|---:|---:|
| First game mode, app using ANGLE over CPU Vulkan | 529 | 17.71 s | 29.81 | 32.40 ms | 41.51 ms |
| Second game mode, app using native GLES on the integrated GPU | 1,057 | 17.60 s | 60.00 | 16.65 ms | 17.55 ms |

On the default path, the game's GPU statistics showed `angleInUse=1`, a GLES context, a Vulkan device and a Vulkan swapchain. Only the compositor used the integrated GPU on this path. With the Android driver preference set to `native` for `net.froemling.bombsquad`, the new game process reported `angleInUse=0`, a GLES context and no Vulkan device or swapchain. The emulator identified its native GLES translator as D3D12 on the integrated GPU. The two samples used different game modes and maps, so they cannot quantify the gain from changing the driver alone.

Poll the game's SurfaceView using `dumpsys SurfaceFlinger --latency` about every 0.4 s. Keep distinct, completed timestamps from column two after the pre-sample baseline. Divide the number of consecutive intervals by their total duration. P95 uses the exclusive percentile of those intervals. [First mode timestamps](../benchmarks/bombsquad/linux-wslg-angle-llvmpipe.csv) · [Second mode timestamps](../benchmarks/bombsquad/linux-wslg-native-radeon-780m.csv)

![The active round of the first game mode on the Linux Android guest at the end of the sample.](linux-bombsquad-king-of-the-hill.webp)

![The second game mode at the end of the native GLES sample on the integrated GPU.](linux-bombsquad-radeon-death-match.webp)

### Reproduce the per-game driver selection

Use the `adb`, `serial` and AVD path check in **Repeat the boot** below. Read the two Android settings before changing them. Package names and driver values line up by position. Record the original values, including absent keys, and preserve other packages when adding a trial entry. Android reads these preferences when the game process starts. [Android per-app ANGLE settings](https://android.googlesource.com/platform/packages/modules/ANGLE/)

```sh
"$adb" -s "$serial" shell settings get global angle_gl_driver_selection_pkgs
"$adb" -s "$serial" shell settings get global angle_gl_driver_selection_values
```

| Global setting | Original in the Linux test profile | During the native GLES trial |
|---|---|---|
| `angle_gl_driver_selection_pkgs` | `com.tencent.ig` | `com.tencent.ig,net.froemling.bombsquad` |
| `angle_gl_driver_selection_values` | `angle` | `angle,native` |

On an idle test profile, write each resulting list using `"$adb" -s "$serial" shell settings put global KEY VALUE` and read both back before reopening the test game. Force-stop only the test game from its Android app info, reopen it and check the `net.froemling.bombsquad` entry in `"$adb" -s "$serial" shell dumpsys gpu --gpustats --app` after gameplay. To finish the trial, restore both original values, using `settings delete global KEY` for any originally absent key, verify them and restart the game. Both original settings in the table were restored after this test.

<a id="amd-graphics-on-bare-metal-linux"></a>

## Graphics memory with some GPU drivers on bare-metal Linux

Starting in v0.24.1, the Linux client handles two memory features that the stock Android Emulator turns on by itself for one family of host Vulkan devices, those served by one particular kernel graphics driver and its open-source Vulkan driver. It prepares this for the Host GPU and Automatic modes, when `/sys/class/drm` lists a card of that family (PCI vendor `0x1002`) and the selected Vulkan adapter does not name another vendor.

Up to v1.2.0 the Automatic GPU mode always ended in the emulator's software renderer on Linux, because the client started the engine with `-no-window` (the engine log shows `emuglConfig_init: vulkan_mode_selected:lavapipe`). From v1.2.1 the panel starts the engine with a hidden window when an X server and the window's libraries are present, so the engine chooses for itself; under WSL it still chose `lavapipe`, and no Linux PC with a graphics card of this family has run it yet. This handling matters with the Host GPU mode.

| Emulator feature | Effect on a card of this family | What the client does |
|---|---|---|
| `VulkanAllocateHostMemory` | The driver receives ordinary process memory. When the engine starts a helper program (adb, `chattr`), the driver can not get that memory back within one second, rejects the next commands (`The CS has been rejected … (-16)`) and the engine aborts with `Encountered device lost.` The same rejection was seen once with no helper program involved. | Leaves the feature on and adds a small library to the engine's `LD_PRELOAD` with the two defences below. [Library source](../native/linux/userptr_guard.c) |
| `VulkanAllocateDeviceMemoryOnly` | Android sees only the video memory the processor can reach. With "Above 4G Decoding" / "Resizable BAR" off in the firmware that window is 256 MB, and games made with one widely used game engine stop with `Vulkan - Out of memory!`. | Chooses a memory mode, below. |

The library defends the memory the driver received in two ways:

1. It keeps that memory out of the start of the engine's helper programs, so starting one no longer takes it away from the driver. A buffer stays protected when a late close of an older buffer on the same addresses arrives. Registering a buffer makes all its pages present at once, which costs that much resident memory up front (the engine's buffers are 16 MiB each).
2. When the driver still rejects a submission of drawing commands because it could not get that memory within its one-second limit, the library makes the memory present and writable again, which has no time limit outside the driver, and sends the same submission again with a short, growing pause, for at most 10 seconds. A rejected submission was not submitted at all, so sending it again repeats nothing. The graphics stack already resends a submission this way when the driver answers EAGAIN.

If the driver keeps rejecting for 10 seconds, the engine still ends as before, and the client then says that the graphics driver lost the device.

| Memory mode | When the client uses it | What it does |
|---|---|---|
| Full size | The window is smaller than the video memory (`mem_info_vis_vram_total` below `mem_info_vram_total`), whatever the kernel | Leaves the emulator's options alone and starts the library with `RUSTEMUDROID_AMD_VISIBLE_VRAM=all`. The driver's memory query then reports the whole video memory as processor visible, so the memory Android can map has its real size. |
| Stock | The window covers the video memory, or the sizes can not be read | Leaves the emulator's options alone. |
| All types | Only with `RUSTEMUDROID_AMD_LINUX=all-types` | Passes `-feature -VulkanAllocateDeviceMemoryOnly`, which also gives Android the memory types outside the card. |

The library is added in all three modes. A default only uses a mode that was measured, and all types froze Android on the one kernel it was measured on.

### Measured on one 8 GB card with Linux 6.8

Everything below comes from one PC and one kernel: one discrete 8 GB card of this family with a 256 MB window, open-source Vulkan driver 25.2.8, Linux 6.8, Android Emulator 37.3.10 and the official Android 17 Google Play image.

The first two tables come from a disposable profile, with the library and the options applied by hand around the stock engine. Without the library, a 3D racing game gave these results:

| `VulkanAllocateDeviceMemoryOnly` | `VulkanAllocateHostMemory` | Result |
|---|---|---|
| on (emulator's choice) | on (emulator's choice) | Game out of memory, 5 of 5 |
| on | off | Game out of memory |
| off (all types) | on | Graphics device lost and engine abort 13–14 s into the race, 2 of 2 |
| off | off | `error: kvm run failed Bad address`, Android frozen |

With the library loaded, when it had only its first defence:

| Game | Stock | All types | Full size |
|---|---|---|---|
| 3D racing game (engine A) | Out of memory | Works, 10 minute race | Works, 10 minute race, peak video memory 3980 MB |
| First-person shooter (engine A) | Out of memory | Works | Works |
| Third-person demo (engine B) | Works | Works | Works |
| Game on engine B | Menu for 150 s without a freeze, not played further | Android frozen after 5 s, `kvm run failed Bad address` | Android frozen after 20 s |
| Game on engine C | The game closes itself (engine assertion), Android keeps running | Android frozen after 18 s | The game closes itself, Android keeps running |

None of these hand-applied runs lost the graphics device. In full size, the sequence that first showed the fault (the engine C game twice, then a 240 s race) and a 600 s race both ran without a graphics error.

### One lost device through the client, and the second defence

The first run through the client lost the graphics device once: 87 s into a race, in full size with the Host GPU mode, with the library active and only its first defence (`The CS has been rejected (-16)`, then `Encountered device lost`). The client showed its "graphics driver lost the device" message.

The cause of that one event was not identified. On this path (`-no-window`, the headless engine binary) the engine starts its helper programs only during boot, before the driver has received any of that memory, so it was not a helper program. The engine had only 5 to 7 such buffers of 16 MiB each. The PC was under heavy memory activity at the time: another program on it was being restarted every 22 s and the kernel was compacting memory, moving up to 340 thousand pages per second. The event came about one second after that program exited. That is a coincidence in time, not a proof. Two later runs on the same path, of 420 s and 900 s, did not repeat it.

What the Linux 6.8 driver does, going by its source: for each submission it must get the pages of every such buffer again, and when it can not within about one second it answers the submission with EBUSY. The Vulkan driver then prints `The CS has been rejected (-16)` and reports the device as lost. Nothing was submitted at that point, which is what makes sending the submission again safe. The second defence was added after this event.

With the final library:

| Run | Result |
|---|---|
| Rejections provoked on purpose: stock engine started with `-qt-hide-window`, all types, the test switch below | The driver rejected 8 submissions in a 150 s race. Every one was accepted when sent again: six after one more attempt in 9–33 ms, two after two more attempts in about 1050 ms. No device lost. |
| The same configuration without the library | Device lost 13–14 s into the race, 2 of 2 |
| Final client, `boot --headless --gpu host`, lab profile | 300 s race without a graphics error. Library installed under the user data folder, the preload and the variable present in the engine process, nothing had to be sent again. A 30 minute race then ran to the end without a graphics error; during it the driver rejected two submissions with no helper program involved, and both were accepted on the first resend, 5 ms later. That is the event the first run through the client died of. |
| Final client, all types forced, game on engine B | `kvm run failed Bad address` 9 s after the game started. The client stopped the VM and showed its explanation with "256 MB of 8192 MB, kernel 6.8". |
| Repeated after an independent review led to a rewrite of the library's bookkeeping | Provoked rejections: 8 in a 150 s race, all accepted, five after one more attempt in 11–12 ms and three after two more attempts in about 1050 ms. Client, 300 s race: one rejection with no helper program involved, accepted on the first resend after 5 ms. Client, all types forced: VM stopped and explained 11 s after the game started. Client, 30 minute race: one such rejection, accepted after 5 ms, no graphics error. A second review pass found nothing of medium severity or higher in that library; after its small points (a full table, the memory of a buffer that went away without a close, a stricter test) the final source was run once more: 8 provoked rejections, all accepted; a 300 s race; the forced freeze, stopped and explained 10 s after the game started; and a 15 minute race with two rejections accepted after 5 and 7 ms. |
| Linux build of the final tree | `cargo fmt` clean, release build with `--features ui`, 167 tests passed, 12 ignored; one of them builds and runs the library's own test |

### Expected, not measured

On Linux 6.8, KVM can not map the driver's system-memory pages into the guest. A game that needs them freezes Android with `error: kvm run failed Bad address`, as the engine B game still does in full size. The client stops that VM and reports the cause.

Going by the kernel and driver sources, two things should remove these freezes: enabling **Above 4G Decoding** and **Resizable BAR** in the firmware (BIOS/UEFI), which should make the window as large as the video memory, and Linux 6.13 or newer, whose KVM should map those pages. All types should then also work on Linux 6.13 or newer. Nobody has run any of this. The client's failure message and `doctor` suggest both remedies as something that should help, and the client does not choose all types by itself on any kernel.

Other cards of this family, integrated graphics of this family and computers with two such cards were not tested.

The client decides from the cards the computer has, not from the card the engine ends up using. With an integrated GPU of this family next to another vendor's card and the automatic adapter selection, the library is added although the engine may use the other card. It does nothing there, and the **Technical details** line still appears. Selecting the other vendor's adapter in Settings leaves the engine as it was.

### What you see

**Technical details** on the start screen shows what the client prepared before the engine started, for example a line ending in `video memory protection prepared; with the host GPU, Android sees the whole 8192 MB instead of the 256 MB window.` It does not say which renderer the engine then chose. With the Host GPU mode the engine log has these lines from the library:

- `RustEmuDroid: userptr guard active`, once the driver registers its first buffer.
- `RustEmuDroid: userptr guard reports all 8192 MiB of video memory as CPU visible (the window is 256 MiB)`, in full size.
- `RustEmuDroid: userptr guard: the driver rejected a submission (busy pages); accepted after N more attempts in M ms (K so far)`, when a submission had to be sent again. The first eight are printed and then every power of two. `still rejected` in place of `accepted` means the 10 seconds ran out; the engine then ends and the client reports the lost device.

The client reads the library's lines about rejected submissions. When one was accepted only after 2 seconds or more, **Technical details** gets one more line while Android runs, ending in `the graphics driver held commands back for about 3 seconds and the video memory protection sent them again. Android can freeze for that long when it happens.` It is shown once, and again only for a wait at least twice as long. When the engine ends after a `still rejected` line, the failure reads `The graphics driver kept rejecting the commands for about 10 seconds although the video memory protection sent them again, and the engine exited (…)` with the log path.

The library is written to `${XDG_DATA_HOME:-$HOME/.local/share}/RustEmuDroid/lib/`, and a library left there by another version of the client is removed once no boot used it for a month. An existing `LD_PRELOAD` is kept. The engine starts without the library, and the **Technical details** line says why, when the library can not be written, when that folder is on a file system mounted `noexec` (a library can not be loaded from it; the client reads `/proc/self/mountinfo`), when the folder's path has a space, a colon or `$`, or when the client was built without the library.

To diagnose, set `RUSTEMUDROID_AMD_LINUX` before starting the client. `off` starts the engine as before. `stock`, `full-size` and `all-types` add the library and force that memory mode. For testing only, `RUSTEMUDROID_USERPTR_GUARD_TEST=allow-fork` makes the library leave the driver's buffers visible to the start of helper programs, which brings back the original rejection on purpose so the second defence can be watched in the engine log. Do not use it for playing. The library also has its own test against a simulated driver ([source](../native/linux/userptr_guard_test.c)), which `cargo test` builds and runs on Linux.

## What Automatic chooses on a Linux PC with a graphics card

No Linux PC with a graphics card has run **Automatic** since v1.2.1. Going by the engine's source (emulator 37.3.10), with the hidden window it chooses:

- **Android's Vulkan:** the graphics card, unless its Vulkan driver lacks what the engine needs (external memory and a few formats), in which case the CPU renderer. Under WSL the only Vulkan device is the CPU renderer, which is why it chose `lavapipe` there.
- **Android's OpenGL ES:** the graphics card only when the `glxinfo` program is installed and reports OpenGL 2.0 or newer. On Linux the engine learns about the graphics card only through that program; without it, OpenGL ES games draw with the CPU renderer while Vulkan games use the card.

So **Host GPU** stays the safe choice on Linux. Install `glxinfo` if you use **Automatic**.

## Pipelines that games ask to return early

Some games ask Vulkan for a pipeline only if it can be made without compiling shaders, and handle "a compile is required" by asking again later. Android's Vulkan driver in the image hands the game a pipeline handle together with that answer; the game finds a handle where it expects none and stops on its own check. A game of a widely used engine's fifth version did this about 25 seconds after it started, on Windows (fixed in v0.27.3) and on a Linux PC with a dedicated graphics card of the family above, Linux 6.8, with the **Host GPU** mode (its log ended with `PSO->VulkanPipeline == 0`). With a device model, from v1.3.0, the same game takes that path on any graphics card, because the client opens it with Vulkan.

The Linux client now gives the stock engine a small Vulkan layer ([source](../native/linux/vulkan_layer.c)) that removes the two flags of that request, so the pipeline is always compiled and the game gets a real one at once. The client writes it with its manifest to `${XDG_DATA_HOME:-$HOME/.local/share}/RustEmuDroid/lib/vulkan-layer-<hash>/` (the profile's `lib` folder, removed a month after no boot used it), puts that folder first in `VK_ADD_LAYER_PATH` and adds `VK_LAYER_RUSTEMUDROID_pipelines` to `VK_INSTANCE_LAYERS`, keeping what you set there. The engine log gets `vulkan guard: pipelines asked to return early are compiled instead` the first time it acts. `RUSTEMUDROID_VULKAN_GUARD=0` starts the engine without it, and so does `"vulkan_layer": ["off"]` in a game's profile. When the layer can not be written or the client was built without it, **Technical details** say so and the engine starts as before.

Measured in Ubuntu 24.04 under WSL2, where the engine's Vulkan is the CPU renderer (`boot --headless --gpu host`, no device model): without the layer (`RUSTEMUDROID_VULKAN_GUARD=0`) that game stopped 12 s after it was opened with the same `PSO->VulkanPipeline == 0`; with it, the engine log had the `vulkan guard:` line, the game reached its title menu and then its first level, and was still running after 4 minutes with no such assert. A test program also asked the engine's own Vulkan loader and the system's for such a pipeline: without the layer, "compile required" and no pipeline; with it, a real pipeline. The game on a Linux PC with a graphics card was not run.

## Boot with a runtime beside the executable

The packaged v0.9.0 Linux client found Android Emulator, ADB and the Android 15 x86-64 AOSP image in a `runtime/` directory beside the executable. The hosted Ubuntu 24.04 test started from an empty profile with the SDK environment variables unset, observed `sys.boot_completed=1` under KVM with SwiftShader, then verified the serial disappeared from ADB after shutdown. [Boot job and logs](https://github.com/felipemarques/RustEmuDroid/actions/runs/45401096585/job/138472366178) · [Portable directory layout](../README.md#prepare-the-android-runtime)

## Repeat the boot

Extract the Linux release and check that your user can read and write `/dev/kvm`. For a first installation, run the following command from the extracted directory to review the Google Play runtime download and terms.

```sh
./rustemudroid runtime-setup --image google-play
```

If you accept the terms, repeat the command with `--accept-license`. You can also review and install the same runtime in the desktop setup dialog. RustEmuDroid installs the emulator, ADB and the Android image together. [First-time setup](../README.md#first-time-setup-in-rustemudroid)

The following commands use the managed Linux runtime and an unused state directory for the fresh Google Play boot. For a portable runtime beside the executable, set `sdk="$PWD/runtime"`. For an existing Linux SDK, set `sdk` to its installed root. SwiftShader reproduces the software-rendered boot described above.

```sh
sdk="${XDG_DATA_HOME:-$HOME/.local/share}/RustEmuDroid/runtime"
state="$HOME/rustemudroid-play17-test"
./rustemudroid --sdk "$sdk" --state-dir "$state" --lang en-US init --image 'system-images;android-37.0;google_apis_playstore;x86_64'
./rustemudroid --sdk "$sdk" --state-dir "$state" --lang en-US ui --gpu swiftshader
```

Use the serial shown in the boot output with the `adb` from the selected runtime. `emu avd path` identifies the running profile before the remaining commands query it.

```sh
serial=emulator-5554  # Replace with your session's serial.
adb="$sdk/platform-tools/adb"
"$adb" -s "$serial" emu avd path
"$adb" -s "$serial" shell getprop sys.boot_completed
"$adb" -s "$serial" shell getprop ro.build.version.sdk
"$adb" -s "$serial" shell pm path com.google.android.gms
"$adb" -s "$serial" shell pm path com.android.vending
"$adb" -s "$serial" shell dumpsys SurfaceFlinger | grep 'GLES:'
```
