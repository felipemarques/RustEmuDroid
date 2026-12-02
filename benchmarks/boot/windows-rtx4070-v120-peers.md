# Cold-boot time on the RTX 4070 Ti SUPER: the published v1.2.0, BlueStacks 5, Kemu and LDPlayer 14, alternated

On December 2, 2026 between 10:11 and 10:57 (local time, UTC−3), the Windows test PC started the **published v1.2.0 RustEmuDroid client**, BlueStacks 5, Kemu 0.7.1 and LDPlayer 14 from cold, one at a time and taking turns: one warm-up boot each that was not counted, then six rounds of one boot each. All 28 boots completed, and none was retried. Each boot was timed from the moment it was started to (a) the player's first window, (b) Android reporting its boot complete and (c) the home screen resumed and drawn. (c) is the headline.

**What this session shows.** On this PC, BlueStacks reached its home screen first: median **10.9 s**, against Kemu's **15.5 s**, RustEmuDroid's **17.0 s** and LDPlayer 14's **19.1 s**. RustEmuDroid was third, 6.1 s behind BlueStacks and 1.5 s behind Kemu, and 2.1 s ahead of LDPlayer 14. Its window appeared first (1.1 s median). Its six boots and BlueStacks' were the most even of the session: home screen within 0.6 s (16.8–17.4 s) and 0.5 s (10.7–11.2 s). The four players run four different Android versions (9, 16, 17 and 14), and BlueStacks runs the oldest of them (Android 9), so this compares the players as each is installed here, not the same Android.

**What it does not show.** One PC, one session and six counted boots per player. The Windows file cache was warm after each player's warm-up, for every player alike. The RustEmuDroid client used the lab engine stage and engine settings of the FPS records, not the engine that first-time setup installs. No boot-animation frame was recorded in any warm-up (described [below](#what-was-timed)), so criterion (c) came down to the home app resumed plus a screenshot that was not uniform.

## Results

| Player · Android | Counted boots | (a) window shown | (b) Android boot completed | (c) home screen responsive | Spread of (c) |
|---|---:|---:|---:|---:|---:|
| RustEmuDroid v1.2.0 · Android 17 (Google Play) | 6 | 1.1 s | 16.4 s | **17.0 s** | 16.8–17.4 s |
| BlueStacks 5 · Android 9 (Pie64) | 6 | 2.6 s | 10.2 s | **10.9 s** | 10.7–11.2 s |
| Kemu 0.7.1 · Android 16 | 6 | 1.2 s | 14.6 s | **15.5 s** | 15.0–18.6 s |
| LDPlayer 14 · Android 14 | 6 | 1.6 s | 17.3 s | **19.1 s** | 18.0–20.4 s |

Medians over the counted boots; the spread is the lowest and highest value of (c).

### Every boot in the order it ran

| Boot | Started | Player | Counted | (a) s | (b) s | (c) s | Machine busy before (cores) | Other programs during the boot (cores) | Left running from earlier closes |
|---|---|---|---|---:|---:|---:|---:|---:|---|
| `w-R` | 10:11:23 | RustEmuDroid v1.2.0 | warm-up | 1.15 | 34.55 | 55.20 | 0.74 | 1.23 | – |
| `w-B` | 10:13:35 | BlueStacks 5 | warm-up | 2.68 | 10.78 | 22.02 | 0.40 | 0.84 | – |
| `w-K` | 10:15:23 | Kemu 0.7.1 | warm-up | 1.35 | 14.72 | 26.07 | 0.30 | 0.44 | – |
| `w-L` | 10:17:04 | LDPlayer 14 | warm-up | 1.75 | 26.03 | 44.03 | 0.93 | 0.79 | – |
| `r1-R` | 10:19:01 | RustEmuDroid v1.2.0 | yes | 1.16 | 16.37 | 17.02 | 0.48 | 0.81 | – |
| `r1-B` | 10:20:33 | BlueStacks 5 | yes | 2.64 | 10.32 | 11.09 | 0.34 | 0.94 | – |
| `r1-K` | 10:22:10 | Kemu 0.7.1 | yes | 1.14 | 16.74 | 18.55 | 0.45 | 0.75 | – |
| `r1-L` | 10:23:44 | LDPlayer 14 | yes | 1.38 | 17.82 | 20.39 | 0.56 | 2.32 | – |
| `r2-R` | 10:27:02 | RustEmuDroid v1.2.0 | yes | 1.14 | 16.47 | 16.93 | 0.53 | 0.89 | – |
| `r2-B` | 10:28:34 | BlueStacks 5 | yes | 2.63 | 10.06 | 10.77 | 0.35 | 1.00 | – |
| `r2-K` | 10:30:11 | Kemu 0.7.1 | yes | 1.14 | 14.37 | 14.97 | 1.10 | 0.68 | – |
| `r2-L` | 10:31:48 | LDPlayer 14 | yes | 1.53 | 18.00 | 19.25 | 0.33 | 0.95 | – |
| `r3-R` | 10:33:21 | RustEmuDroid v1.2.0 | yes | 1.10 | 16.36 | 16.85 | 0.31 | 0.89 | – |
| `r3-B` | 10:34:52 | BlueStacks 5 | yes | 2.57 | 10.12 | 10.66 | 0.41 | 0.99 | – |
| `r3-K` | 10:36:29 | Kemu 0.7.1 | yes | 1.32 | 14.85 | 15.46 | 0.42 | 0.50 | – |
| `r3-L` | 10:38:00 | LDPlayer 14 | yes | 1.58 | 17.29 | 18.96 | 0.50 | 1.03 | – |
| `r4-R` | 10:39:35 | RustEmuDroid v1.2.0 | yes | 1.14 | 16.35 | 17.09 | 0.45 | 1.02 | – |
| `r4-B` | 10:41:08 | BlueStacks 5 | yes | 2.51 | 10.38 | 11.19 | 0.92 | 1.05 | – |
| `r4-K` | 10:42:46 | Kemu 0.7.1 | yes | 1.32 | 14.33 | 15.55 | 0.44 | 0.61 | – |
| `r4-L` | 10:44:16 | LDPlayer 14 | yes | 1.60 | 16.27 | 18.51 | 0.50 | 0.98 | – |
| `r5-R` | 10:45:47 | RustEmuDroid v1.2.0 | yes | 1.12 | 15.95 | 17.42 | 0.52 | 0.99 | – |
| `r5-B` | 10:47:21 | BlueStacks 5 | yes | 2.56 | 10.34 | 11.05 | 0.55 | 0.94 | – |
| `r5-K` | 10:48:58 | Kemu 0.7.1 | yes | 1.39 | 14.98 | 16.16 | 0.51 | 0.69 | – |
| `r5-L` | 10:50:29 | LDPlayer 14 | yes | 1.58 | 17.37 | 19.20 | 0.64 | 0.92 | – |
| `r6-R` | 10:52:01 | RustEmuDroid v1.2.0 | yes | 1.04 | 16.36 | 16.79 | 0.41 | 0.92 | – |
| `r6-B` | 10:53:34 | BlueStacks 5 | yes | 2.56 | 10.15 | 10.77 | 0.40 | 0.90 | – |
| `r6-K` | 10:55:11 | Kemu 0.7.1 | yes | 1.12 | 14.31 | 15.31 | 0.47 | 0.50 | – |
| `r6-L` | 10:56:41 | LDPlayer 14 | yes | 1.57 | 16.10 | 18.03 | 0.40 | 0.92 | – |

### Statistics

| Player | Measure | Boots | Median | Mean | Lowest | Highest | Sample standard deviation |
|---|---|---:|---:|---:|---:|---:|---:|
| RustEmuDroid v1.2.0 | (a) window | 6 | 1.13 | 1.12 | 1.04 | 1.16 | 0.04 |
| RustEmuDroid v1.2.0 | (b) boot completed | 6 | 16.36 | 16.31 | 15.95 | 16.47 | 0.18 |
| RustEmuDroid v1.2.0 | (c) home | 6 | 16.98 | 17.02 | 16.79 | 17.42 | 0.23 |
| BlueStacks 5 | (a) window | 6 | 2.56 | 2.58 | 2.51 | 2.64 | 0.05 |
| BlueStacks 5 | (b) boot completed | 6 | 10.23 | 10.23 | 10.06 | 10.38 | 0.13 |
| BlueStacks 5 | (c) home | 6 | 10.91 | 10.92 | 10.66 | 11.19 | 0.22 |
| Kemu 0.7.1 | (a) window | 6 | 1.23 | 1.24 | 1.12 | 1.39 | 0.12 |
| Kemu 0.7.1 | (b) boot completed | 6 | 14.61 | 14.93 | 14.31 | 16.74 | 0.93 |
| Kemu 0.7.1 | (c) home | 6 | 15.51 | 16.00 | 14.97 | 18.55 | 1.31 |
| LDPlayer 14 | (a) window | 6 | 1.58 | 1.54 | 1.38 | 1.60 | 0.08 |
| LDPlayer 14 | (b) boot completed | 6 | 17.33 | 17.14 | 16.10 | 18.00 | 0.79 |
| LDPlayer 14 | (c) home | 6 | 19.08 | 19.06 | 18.03 | 20.39 | 0.80 |


## What was timed

Each sample is one cold start of one player, timed from the moment it was started (t0) to three points:

- **(a) Window shown:** the first visible top-level window, at least 200 × 150 pixels, not minimised and not hidden by the compositor, of a process of that player started after t0. It was polled every 0.1 s. The console window of the command file that started the player was not counted.
- **(b) Android boot completed:** Android's `sys.boot_completed` property read as `1` through the player's own adb. Each player had its own adb server on a private port (5061–5064), started before t0 and stopped after the sample. The serial was the one proven to belong to this boot:
  - RustEmuDroid and Kemu: the console port of the engine process started after t0, whose `-avd` argument and AVD folder in its environment were this session's;
  - BlueStacks: the loopback adb port owned by the `HD-Player.exe` started after t0;
  - LDPlayer: the instance's adb port owned by its own NAT process, started with the VM process after t0.

  It was polled every 0.5 s.
- **(c) Home screen responsive:** the first poll after (b) where both of these held:
  1. the top resumed activity in `dumpsys activity activities` belonged to the player's home, pinned in its warm-up boot;
  2. a screenshot of Android's display taken through adb (`screencap`, never the Windows desktop) was not uniform (standard deviation of the luminance at least 6 on a 0–255 scale on an 80 × 45 grey thumbnail) and differed from every boot-animation frame recorded in that player's warm-up.

  Screenshots were taken only once (1) held, so the counted boots carried no screenshot load before the home was resumed. It was polled every 0.5 s.

Each time is the moment the confirming reply reached the harness, so it includes the adb round trip and is late by up to one polling interval. The same criteria, intervals and tools applied to every player.

**The home of each player**, pinned in its warm-up boot, was the app Android resolves for the home intent plus the activity that stayed resumed once the boot settled:

| Player | Home app (home intent) | Screen on top after the warm-up settled | Activity that confirmed (c) in the counted boots |
|---|---|---|---|
| RustEmuDroid | `com.google.android.apps.nexuslauncher` | `org.rustemudroid.home/.HomeActivity` (the client's Android home) | the launcher, in all six |
| BlueStacks | `com.uncube.launcher3` | `com.bluestacks.gamecenter/.AppCenterActivity` (BlueStacks' App Center, opened over the launcher at boot) | the App Center, in all six |
| Kemu | `com.android.launcher3` | the same | the launcher, in all six (Android's `FallbackHome` came first in four boots and did not count) |
| LDPlayer 14 | `com.ldmnq.launcher3` | the same | the launcher, in all six |

**No boot-animation frame was recorded.** The warm-up recorded frames only while Android reported its boot-animation service as running and before `sys.boot_completed`. For RustEmuDroid, BlueStacks and LDPlayer, adb first answered once the boot had already completed. Kemu's adb answered about 5 s earlier, but its boot-animation service was never reported as running. So part (2) of (c) only required a screenshot that was not uniform. That check rejected one frame: in RustEmuDroid's boot `r5-R` the first screenshot with the launcher resumed was almost uniform (deviation 5.7), and the next one, 1.1 s later, confirmed the home.

**RustEmuDroid's own count.** In every counted boot the client printed `Boot confirmed in 20.4–20.9s`, counted from its own start, while adb answered `sys.boot_completed=1` here 15.95–16.47 s after t0. The client's message comes about 4–4.5 s after the point measured as (b); this record uses (b) and (c) as defined above for every player.

## How each player was started and closed

Every player was started from the normal desktop shell: the harness asked `explorer.exe` to run a generated command file, so every player ran with the user's normal (not elevated) Windows token, as when it is started from a shortcut. t0 is the moment of that request.

| Player | Started with | Closed with | Instance and Android |
|---|---|---|---|
| RustEmuDroid v1.2.0 | `rustemudroid.exe --sdk <stage> --lang en-us --state-dir <profile> ui`, the published executable, with the engine environment of the FPS records set in the command file | the client's window closed (`CloseMainWindow`); the client shuts Android down | a new disposable profile created by the client's own `init` (4 vCPUs, 8 GB, 1600 × 900 at 320 dpi, data partition 32 GB) plus the two lab lines of the FPS records' profile (`hw.gltransport=asg` and the kernel parameters); official Android 17 Google Play image (`CE2A.260420.051.A2`) |
| BlueStacks 5 (5.22.166.1003) | `HD-Player.exe --instance Pie64_1` | `adb shell reboot -p`; once Android was off (its adb port closed, 2–3 s), the window was closed and the process ended if it was still running, as the player's own lab wrapper does | lab instance `Pie64_1` (4 CPUs, 8 GB, 1600 × 900, Vulkan renderer), Android 9 |
| Kemu 0.7.1 | `Kemu.exe` from the copied v0.7.1 runtime (identical to the installation) with its data folder set to the lab copy (`LOCALAPPDATA`), the RTX 4070 Ti SUPER named in `ANDROID_EMU_VK_SELECT_GPU` and `KEMU_WHPX_APIC=user`, `KEMU_WHPX_XSAVE_COMPAT=1`, as in the FPS records (Kemu's default hypervisor APIC does not boot on this AMD host) | the engine's window closed (`CloseMainWindow`); Kemu powers Android off first | the lab AVD of the FPS records (4 cores, 8 GB, 1600 × 900, 90 Hz), Android 16 |
| LDPlayer 14 (14.0.36.0) | `ldconsole.exe launch --name rustemudroid-bench` | `ldconsole quit --index 1` | dedicated instance `rustemudroid-bench` set for the session as in the FPS records (4 CPUs, 8 GB, 1600 × 900 at 240 dpi, local adb on), Android 14 |

**Ports.** The RustEmuDroid client's first console port was set to 5570 (`RUSTEMUDROID_FIRST_CONSOLE_PORT`), and 5554/5555 were also held on loopback until its engine had chosen a port. It used `emulator-5570` in every boot. Kemu refuses to start while 5554 is held, and it took `emulator-5554` in every boot, as it did in the FPS records. The owner's emulator was closed for the whole session, and the harness would have stopped if any other emulator or player process had appeared. None did.

**Warm-up.** The first boot of every player in the session was not counted. For RustEmuDroid it was the first boot of the new profile, the boot that creates Android's data; for the others it was the first boot of the session. Each player's home was pinned in this boot. The warm-up times in the table are listed for completeness only: their (c) also includes the time the harness spent pinning the home and waiting for the boot to settle.

**Cold.** Before every sample, every process of every player had exited, including the service processes a player leaves running after its own close (BlueStacks' `BstkSVC.exe` and `BlueStacksAppplayerWeb.exe`, LDPlayer's VirtualBox service). This was checked at every start: none was left running at any t0. The machine was then idle for 45 seconds, and its background load was measured during the first 10 of them. Android's data, the players' files and the Windows file cache were not cleared: after the warm-up every boot read files that Windows may still hold in memory, for every player alike.

**Order.** Warm-up RustEmuDroid, BlueStacks, Kemu, LDPlayer, then six rounds in the same order.

## The PC

Ryzen 9 8945HS; NVIDIA GeForce RTX 4070 Ti SUPER (driver 610.88), connected directly over PCIe and driving the primary 1920 × 1080 monitor at 120 Hz (`\\.\DISPLAY1`); the integrated Radeon 780M drives a second monitor (`\\.\DISPLAY5`, 120 Hz). Windows 11 build 26300. The **Windows Best performance** power mode was on for the whole session (it was Balanced before and was put back after). Two identical NVMe disks (Kingston SNV3S1000G): BlueStacks, LDPlayer and RustEmuDroid's disposable profile are on `C:`; RustEmuDroid's engine stage and Android image, and Kemu's runtime and AVD, are on `D:`.

**Which card.** RustEmuDroid named the RTX 4070 Ti SUPER in the client's graphics card preference, and the client reported `Vulkan: NVIDIA GeForce RTX 4070 Ti SUPER (Dedicated)` in every boot. Kemu's log reported `Selecting Vulkan device: NVIDIA GeForce RTX 4070 Ti SUPER` in every boot. For BlueStacks and LDPlayer, the per-app Windows graphics preference was set to "Let Windows decide" (the RTX 4070 Ti SUPER, the primary display adapter), and Windows' GPU counters showed their processes' 3D work on that card after each boot.

**Background load.** Before each boot the whole machine used 0.30–1.11 host cores (above 0.8 before `w-L`, while a Notepad window was busy, before `r2-K`, while Windows Update's `TiWorker.exe` ran, and before `r4-B`). During the boots, programs other than the player used 0.44–1.23 cores, except in LDPlayer's `r1-L` (2.32, Windows Defender's `MsMpEng.exe` at 0.88). `r1-L` was LDPlayer's slowest boot (20.4 s to its home) and is counted.


## Identities

| Item | RustEmuDroid | BlueStacks | Kemu | LDPlayer 14 |
|---|---|---|---|---|
| Client or player | **published v1.2.0**: release asset `RustEmuDroid-v1.2.0-windows-x86_64.zip`, SHA-256 `75e8558c1e2fd8f3670c632786325c52ebc9e0a3480a3c0a4cdfbdc6bfd8f442` (matches the release's asset digest), executable SHA-256 `b6c7b90bdbe464583fb988c24f8c0bb16487002763049b4a78f9605c8a75eb65`, file version 1.2.0, release commit `5fb14ea` | BlueStacks 5 player 5.22.166.1003, lab instance `Pie64_1` | Kemu v0.7.1, a copy of the installed runtime checked file by file (`Kemu.exe`, its QEMU and its image's `build.prop`) | LDPlayer 14.0.36.0, dedicated instance `rustemudroid-bench` |
| Engine | Android Emulator 37.3.10.0 from the stage of the FPS records: stock `emulator.exe` `7476c5d7…9717`, rebuilt QEMU core `fc990b45…b94f`, gfxstream renderer `7d01cde7…85fe` (hashed before the session). Environment: `RUSTEMUDROID_QA_WHPX_SYNC_TSC=1`, `RUSTEMUDROID_QA_WHPX_APIC=hv`, `RUSTEMUDROID_QA_VULKAN_CACHED_HOST=1`, `RUSTEMUDROID_QA_VULKAN_CACHED_DEVICE_LOCAL=2`, `RUSTEMUDROID_QA_ASG_SPIN_US=3000`, `RUSTEMUDROID_QA_VCPU_PLACEMENT=sets-high`, `ANDROID_EMULATOR_FEATURES=VulkanNativeSwapchain,-QuickbootFileBacked`. The client always starts the engine with `-no-snapshot` (no quick boot) | BlueStacks' own engine | Kemu's own engine (user-mode APIC); Kemu deletes its boot snapshot on close, so every start is a full boot | LDPlayer's own engine |
| Android | `google/sdk_gphone64_x86_64/emu64xa:17/CE2A.260420.051.A2` (Android 17, API 37) | Android 9, API 28 (`.../b0q:9/TP1A.220624.014/...`, the device identity the player presents) | `Kemu/sdk_phone64_x86_64_digitalis/emu64xa:Baklava/BP4A.251205.006` (Android 16, API 36) | Android 14, API 34 (`.../star2qltechn:14/UQ1A.240205...`, the device identity the player presents) |
| Lab harness | `claude/runs/boot120.py` on the test PC (not published), with offline unit tests of its parsers, screenshot criteria, statistics and settings comparison | the same | the same | the same |


## Settings changed for the session and restored afterwards

Before any change, the harness recorded the values below and took a snapshot of:

- every value under `HKCU\Software\Microsoft\DirectX\UserGpuPreferences` and `...\GraphicsSettings`, and Kemu's own registry settings;
- the SHA-256 of LDPlayer 14's configuration files, of Kemu's AVD files (the owner's and the lab copy's `performance.ini`) and of the BlueStacks configuration, plus BlueStacks' `Pie64_1` window and adb lines;
- the power mode;
- a listing (size and time) of every file of the owner's RustEmuDroid data (`%LOCALAPPDATA%\RustEmuDroid` and the owner's profile).

After the session every changed value was put back, and the snapshot taken afterwards matched the one before in every entry. The BlueStacks configuration file as a whole is not byte-identical, because the player rewrites its boot statistics in it at every start; its window and adb lines were compared one by one and matched.

| Setting | Before and after | During the session |
|---|---|---|
| `UserGpuPreferences`: `HD-Player.exe`, `HD-GLCheck.exe`, `Ld9BoxHeadless.exe`, `C:\LDPlayer\LDPlayer14\dnplayer.exe` | `GpuPreference=2;` (High performance) | `GpuPreference=0;` (Let Windows decide) |
| `bluestacks.conf`: `bst.instance.Pie64_1.gl_win_screen` | `\\.\DISPLAY9` | `\\.\DISPLAY1` |
| `bluestacks.conf`: `bst.enable_adb_access` | `0` | `1` |
| `bluestacks.conf`: `bst.instance.Pie64_1.status.adb_port` | `5555` | `5565`, written by the player at boot |
| `leidian1.config` (instance `rustemudroid-bench`) | its own values (1280 × 720, local adb off), restored byte for byte | 4 CPUs, 8 GB, 1600 × 900 at 240 dpi, local adb on |
| Windows power mode | Balanced | Best performance |

**Attempts before this session.** Three earlier starts of the same session were stopped before any counted boot:

1. The serial check went through the engine console, which answered late in RustEmuDroid's warm-up.
2. BlueStacks' warm-up never matched a home pinned only from the home intent.
3. Kemu's launcher refused to start while 5554 was held.

Their settings were restored and checked the same way. Only warm-up boots, plus one start of Kemu to read its refusal, ran in them, and none of their times is used here.

## What this record does not show

- Other PCs, disks or graphics cards; Linux.
- A first boot after a Windows restart (the file cache was warm after each player's warm-up, for every player alike) or the very first boot of a new Android installation (the warm-up boots were not counted).
- RustEmuDroid with the engine that first-time setup installs, or with the client applying the engine settings from its own preferences: the client used the same lab engine stage and engine environment as the FPS records.
- The same Android version on every player.
- The Balanced power mode.
- How long each player takes to become usable for a particular app or game after its home screen.

## Recalculate the results

Every time is in seconds from t0 and is listed per boot in the data file. The data file also gives, per boot, the serial and its proof, the polls, the window seen, the background load, the graphics card counters, the close method and the settings proof. The medians are taken over the six counted boots of each player; the median of six values is the mean of the two middle ones.

[Data, identities and settings proof](windows-rtx4070-v120-peers.json)

The screenshots of Android's display used for (c), the launch command files and the players' logs stay on the test PC and are not published with this record.
