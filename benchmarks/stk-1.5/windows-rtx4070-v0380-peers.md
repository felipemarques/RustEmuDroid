# SuperTuxKart Vulkan Mailbox on the RTX 4070 Ti SUPER: the published v0.38.0, BlueStacks, Kemu and LDPlayer 14, alternated

On December 1, 2026 between 09:13 and 11:04 (local time, UTC−3), the Windows test PC alternated the **published v0.38.0 RustEmuDroid client**, BlueStacks 5 Pie64, Kemu 0.7.1 and LDPlayer 14. Every one of them rendered on the **GeForce RTX 4070 Ti SUPER**, which is connected directly over PCIe and drives the primary monitor. The client showed the engine's own render surface in a child window of the panel, its Windows default, at a 1600 × 900 panel and with the window maximised. One boot of the published v0.33.0, maximised, ran in the same session for continuity. Only the Windows Best performance power mode was measured. This repeats [the series of November 29 with v0.29.0](windows-rtx4070-v0290-peers.md) (`v0290a`) step for step with the new client.

| Player and condition | Laps (game FPS) | Median | Mean |
|---|---|---:|---:|
| RustEmuDroid v0.38.0, 1600 × 900 panel | 542.10 · 559.64, 458.57 · 469.13, 513.52 · 522.88, 522.07 · 530.26, 458.48 · 489.31, 537.33 · 543.12 (6 boots, 12 laps) | **522.5** | **512.2** |
| RustEmuDroid v0.38.0, window maximised | 513.07 · 554.38, 550.36 · 518.67, 543.99 · 540.07, 530.79 · 558.82, 417.84 · 381.66, 490.32 · 531.07 (6 boots, 12 laps) | **530.9** | **510.9** |
| BlueStacks 5 Pie64 · Android 9, window as the player opens it | 446.52 · 454.66, 443.23 · 357.66 (2 boots, 4 laps) | 444.9 | 425.5 |
| BlueStacks 5 Pie64, window maximised | 461.99 · 466.39, 465.43 · 466.86 (2 boots, 4 laps) | 465.9 | 465.2 |
| Kemu 0.7.1 · Android 16, window as the player opens it | 382.49 · 333.26, 454.74 · 424.73 (2 boots, 4 laps) | 403.6 | 398.8 |
| Kemu 0.7.1, window maximised | 419.17 · 402.95, 361.39 · 330.93 (2 boots, 4 laps) | 382.2 | 378.6 |
| LDPlayer 14 · Android 14, window as the player opens it | 320.90 · 345.66, 334.62 · 333.91 (2 boots, 4 laps) | 334.3 | 333.8 |
| LDPlayer 14, window maximised | 347.34 · 345.69, 345.44 · 337.49 (2 boots, 4 laps) | 345.6 | 344.0 |
| RustEmuDroid v0.33.0, window maximised (continuity) | 536.71 · 555.08 (1 boot, 2 laps) | 545.9 | 545.9 |

The median is the middle of the lap values (the mean of the two middle ones for an even count); the mean is the mean of the lap values.

**What this series shows.** On this card the v0.38.0 client measured more than every other player in this replay, at both window sizes, by median and by mean:

- **At 1600 × 900:** median 522.5, which is 17.4% more than BlueStacks (444.9), 29.5% more than Kemu (403.6) and 56.3% more than LDPlayer 14 (334.3). By mean 512.2: 20.4%, 28.4% and 53.5% more.
- **With the windows maximised:** median 530.9, which is 14.0% more than BlueStacks (465.9), 38.9% more than Kemu (382.2) and 53.6% more than LDPlayer 14 (345.6). By mean 510.9: 9.8%, 34.9% and 48.5% more. BlueStacks maximised was the steadiest condition of the session (461.99–466.86). Four v0.38.0 laps were below BlueStacks' fastest lap: 417.84 and 381.66 maximised (one boot) and 458.57 and 458.48 at 1600 × 900; three of them ran in the busier stretch described [below](#background-load).
- **Against the published v0.33.0:** the one v0.33.0 boot of this session, maximised, measured 536.71 and 555.08 (mean 545.9); v0.38.0 maximised was 2.7% lower by median and 6.4% lower by mean, with one boot of v0.33.0 against six. Against the client-only record of November 30 (565.3 at 1600 × 900 and 530.1 maximised, means), v0.38.0 measured 9.4% and 3.6% less by mean (7.6% less and 0.2% more by median). Against the v0.29.0 series of November 29 (514.7 and 503.1) it measured 0.5% less and 1.6% more.
- **Present mode** (PresentMon, every step): in every v0.38.0 boot 98.80–99.21% of the engine's presents were *Hardware Composed: Independent Flip*, a plane of the graphics card, and the rest *Composed: Flip*; 98.83% in the v0.33.0 boot. Kemu's presents were all *Composed: Flip*, LDPlayer's all *Composed: Copy with GPU GDI*, BlueStacks' *Composed: Copy with GPU GDI* (81.3% in its first boot, 99.9–100% in the others) and the rest *Composed: Flip*.
- **Compared with November 29**, the other players measured more or about the same: BlueStacks 425.5 and 465.2 (385.9 and 405.7 then), Kemu 398.8 and 378.6 (413.6 and 388.5), LDPlayer 14 333.8 and 344.0 (307.5 and 311.4). The monitors ran at 120 Hz instead of 100 Hz.

**What it does not show.** It is one game, one replay and one PC, with two boots per peer condition and one continuity boot. Between about 10:29 and 10:51 other programs on the PC were busier ([below](#background-load)); the laps in that window are counted. The difference between v0.38.0 and v0.33.0 is within the spread of the v0.38.0 boots of this session (the five v0.38.0 maximised boots outside that window measured 490.32–558.82) and is not established by one boot.

## Workload and conditions

Every player ran SuperTuxKart 1.5's built-in Black Forest replay at High with Vulkan, at 1600 × 900 and 100% render scale in Android. RustEmuDroid, BlueStacks and LDPlayer had four vCPUs, and one guest ran at a time. The game's VSync setting was off and `max_fps=90` was written, which the built-in benchmark does not apply. Every replay of every player logged `VkPresentModeKHR: 1` (Mailbox). All 21 graphics fields were the same in every lap and are listed in the data file. Game FPS is the frame count of the game's own frame report divided by its profiled duration. Each step is one cold boot with one warm-up lap, which is not counted, and two timed laps. Android's display ran at 90 Hz in RustEmuDroid, BlueStacks and Kemu, and at 240 Hz in LDPlayer, as LDPlayer sets it.

**The PC.** Ryzen 9 8945HS, NVIDIA driver 610.88. The RTX 4070 Ti SUPER drives the primary 1920 × 1080 monitor (`\\.\DISPLAY1`); the integrated Radeon 780M drives a second 1920 × 1080 monitor above it (`\\.\DISPLAY5`). Windows listed both at **120 Hz** before and after every step (100 Hz on November 29, when the Radeon's monitor was `\\.\DISPLAY9`). Windows' active monitor devices were two "Generic Monitor" entries, and the owner's two 24BL550J monitors were listed with status Unknown, as on November 29; the session could not see the monitors' power state.

**Order.** One session (`duel0380 v0380a`) held the benchmark lock from 09:12:56 to 11:05:47, with nothing else under test on the PC. It ran the 25 steps of November 29 in the same order, 45 seconds apart, with the v0.33.0 boot in the place of the v0.27.3 boot: client 1600 × 900, BlueStacks, client maximised, Kemu, client 1600 × 900, LDPlayer 14, client maximised, BlueStacks maximised, client 1600 × 900, Kemu maximised, client maximised, LDPlayer 14 maximised, **v0.33.0 maximised**, Kemu, client maximised, LDPlayer 14, client 1600 × 900, BlueStacks, client maximised, Kemu maximised, client 1600 × 900, LDPlayer 14 maximised, client maximised, BlueStacks maximised, client 1600 × 900. **Every step exited with status 0 and two timed laps; nothing was retried.**

**No emulator or player process was running before any step.** A lab Android VM that was open earlier that night was closed by the owner at 09:12, before the session. The BlueStacks and Kemu operators ran with the same stand-in as before, which only checks at each hand-over point that no emulator VM process is running. None ever was, and nothing was opened. The owner's LDPlayer 14 instance was not running.

**Power mode.** The overlay before the session was Balanced. Every step turned Best performance (`ded574b5-45a0-4f42-8737-46345c09c238`) on for itself and put Balanced back after it.

**adb.** The client steps used a private adb server (`ANDROID_ADB_SERVER_PORT=5061`), because the shared server on port 5037 had stopped registering emulators on this PC. The other players used the default server, as before.

**Presentation trace.** In every step PresentMon 2.6.0 traced the presents of all processes for 90 seconds from 140 seconds after the step's start, without elevation, overlapping the timed laps of every player. The trace ran in every step of every player, so its cost is in all the figures.

### Background load

| Background load | Host cores |
|---|---:|
| Whole machine before each step | 0.21–1.55 |
| Other programs during RustEmuDroid's timed laps | 0.45–1.38 (above 0.8 only in `dv0380a-c16-5` lap 1 and both laps of `dv0380a-cmx-5`) |
| Other programs during BlueStacks' timed laps | 0.59–1.64 (above 0.8 only in both laps of `stk-blue-profile-dv0380a2`) |
| Other programs during LDPlayer's timed laps | 0.69–0.82 |
| Other programs during Kemu's timed laps | not sampled by its operator |

Between about 10:29 and 10:51 Chrome, Windows' desktop compositor and RustDesk were among the busiest other processes, and the machine used 1.31–1.55 host cores before the steps at 10:42 and 10:46. The timed laps in that window are BlueStacks `stk-blue-profile-dv0380a2` (443.23, 357.66), RustEmuDroid `dv0380a-cmx-5` (417.84, 381.66) and `dv0380a-c16-5` (458.48, 489.31), Kemu `stk-mailbox-rtx-kemu-v0380am2` (361.39, 330.93) and LDPlayer `stk-ld14-dv0380am2` (345.44, 337.49). They include the lowest lap of BlueStacks, of RustEmuDroid at both sizes and of Kemu and LDPlayer maximised, and are counted like every other lap.

### Window sizes

Every player window was on DISPLAY1 in every sample.

| Player and condition | Window | Picture |
|---|---|---|
| Client, 1600 × 900 | 1646 × 1000, sized by the harness | the engine's surface at 1600 × 900 in the panel |
| Client, maximised (v0.38.0 and v0.33.0) | maximised, 1920 × 1032 client area | the engine's surface at 1762 × 992 (source 1761 × 991) |
| BlueStacks | 1634 × 934 at first, 1921 × 934 for the rest of the step | Android's display 1600 × 900 |
| BlueStacks, maximised | maximised at 1920 × 1032 at first, then a 2236 × 1032 window not reported as maximised | as above |
| Kemu | 1334 × 762 | Android's display 1600 × 900 |
| Kemu, maximised | maximised, 1920 × 1032 | as above |
| LDPlayer 14 | 1648 × 943 | a 1600 × 900 render window |
| LDPlayer 14, maximised | maximised, 1936 × 1048, by its operator | |

## Which card each player used

Each player was put on the RTX 4070 Ti SUPER the same way as on November 29 and checked there in its own logs and in Windows' GPU counters, which the session sampled twice per step:

| Player | Set for the session | Proof, in every boot |
|---|---|---|
| RustEmuDroid | `NVIDIA GeForce RTX 4070 Ti SUPER` in the client's graphics card preference, in the step's disposable client state | engine log `Selecting Vulkan device: NVIDIA GeForce RTX 4070 Ti SUPER, Version: 1.4.341`; the game reported `Goldfish GFXStream (NVIDIA GeForce RTX 4070 Ti SUPER)`; GPU counters: the engine's QEMU process 4.2–18.1% 3D on the RTX 4070 Ti SUPER |
| BlueStacks | Windows graphics preference of `HD-Player.exe` and `HD-GLCheck.exe` "Let Windows decide" (it was High performance) | the game reported `NVIDIA GeForce RTX 4070 Ti SUPER`; GPU counters: `HD-Player.exe` 11.4–15.3% 3D on the RTX 4070 Ti SUPER |
| Kemu | its operator starts Kemu with `ANDROID_EMU_VK_SELECT_GPU=NVIDIA GeForce RTX 4070 Ti SUPER` | the game reports `Adreno (TM) 830`, the name Kemu presents to Android; GPU counters: Kemu's QEMU process 10.7–16.5% 3D on the RTX 4070 Ti SUPER |
| LDPlayer 14 | Windows graphics preference of `Ld9BoxHeadless.exe` and `dnplayer.exe` "Let Windows decide" (it was High performance) | GPU counters: the VM process 14.3–22.3% 3D on the RTX 4070 Ti SUPER; the game reports `Adreno (TM) 750` |

**Settings changed for the session and restored afterwards.** The before values were recorded first and checked again after the restore:

| Setting | Before and after | During the session |
|---|---|---|
| `HKCU\Software\Microsoft\DirectX\UserGpuPreferences`: `HD-Player.exe`, `HD-GLCheck.exe` (BlueStacks), `Ld9BoxHeadless.exe`, `C:\LDPlayer\LDPlayer14\dnplayer.exe` | `GpuPreference=2;` (High performance) | `GpuPreference=0;` (Let Windows decide) |
| `bluestacks.conf`, `bst.instance.Pie64_1.gl_win_screen` (the monitor the instance opens on) | `\\.\DISPLAY9` | `\\.\DISPLAY1` (the RTX 4070 Ti SUPER's) |

A snapshot taken before the change and after the restore compared every value under `UserGpuPreferences` and `GraphicsSettings` (identical), the SHA-256 of LDPlayer 14's configuration files and of Kemu's AVD ini files (byte-identical) and the instance's window lines in `bluestacks.conf` (identical). `bluestacks.conf` as a whole file was not byte-identical: the player rewrites its boot duration, session number and account tokens in that file at every boot, and the BlueStacks operator's receipts report the file as changed after every step, as on November 29. Every value the session changed is back to its value before.

## Present modes

The share of each process's presents in the step's trace, by PresentMon's present mode. "Presents per second" is from the median interval between presents; for Windows' compositor (`dwm.exe`) it is its presents over the 90-second trace.

| Player and condition | Boots traced | Player's presents | Present mode of the player's presents | Compositor presents per second |
|---|---:|---|---|---:|
| RustEmuDroid v0.38.0, 1600 × 900 | 6 | the engine (`qemu-system-x86_64.exe`), 90 per second | Hardware Composed: Independent Flip 98.82–98.95%, the rest Composed: Flip | 19.2–31.8 |
| RustEmuDroid v0.38.0, maximised | 6 | the engine, 90 per second | Hardware Composed: Independent Flip 98.80–99.21%, the rest Composed: Flip | 20.1–34.2 |
| RustEmuDroid v0.33.0, maximised | 1 | the engine, 90 per second | Hardware Composed: Independent Flip 98.83%, the rest Composed: Flip | 23.5 |
| BlueStacks | 2 | `HD-Player.exe`, 90 per second | Composed: Copy with GPU GDI 81.3% and Composed: Flip 18.7% in the first boot; Composed: Copy with GPU GDI 100% in the second | 35.8–75.2 |
| BlueStacks, maximised | 2 | `HD-Player.exe`, 90 per second | Composed: Copy with GPU GDI 99.9–99.95% | 52.2–54.8 |
| Kemu | 2 | Kemu's QEMU process, 90 per second | Composed: Flip 100% | 35.9–64.6 |
| Kemu, maximised | 2 | Kemu's QEMU process, 90 per second | Composed: Flip 100% | 36.4–36.8 |
| LDPlayer 14 | 2 | `Ld9BoxHeadless.exe`, 239–240 per second | Composed: Copy with GPU GDI 100% | 117.0–117.5 |
| LDPlayer 14, maximised | 2 | `Ld9BoxHeadless.exe`, 239–240 per second | Composed: Copy with GPU GDI 100% | 113.5–116.1 |

The client's own window (`rustemudroid.exe`) presented 12–21 times a second in most client boots, and 60 and 115 times a second in two maximised boots, as *Composed: Copy with GPU GDI*: its toolbar and frame around the panel. The engine presents at Android's display rate (90 Hz), not at the game's frame rate. The trace shows how each picture reached the screen. It does not count game frames.

## Laps in the order they ran

| Start | Player and condition | Run · lap | Game frames | Game FPS | Other programs (cores) | Card in Windows' GPU counters |
|---|---|---|---:|---:|---:|---|
| 09:14:58 | v0.38.0, 1600 × 900 | `dv0380a-c16-1` · 1 | 20,666 | 542.10 | 0.50 | RTX 4070 Ti SUPER |
| 09:15:46 | v0.38.0, 1600 × 900 | `dv0380a-c16-1` · 2 | 21,335 | 559.64 | 0.50 | RTX 4070 Ti SUPER |
| 09:19:11 | BlueStacks | `stk-blue-profile-dv0380a1` · 1 | 17,024 | 446.52 | 0.60 | RTX 4070 Ti SUPER |
| 09:20:06 | BlueStacks | `stk-blue-profile-dv0380a1` · 2 | 17,333 | 454.66 | 0.68 | RTX 4070 Ti SUPER |
| 09:23:42 | v0.38.0, maximised | `dv0380a-cmx-1` · 1 | 19,562 | 513.07 | 0.62 | RTX 4070 Ti SUPER |
| 09:24:30 | v0.38.0, maximised | `dv0380a-cmx-1` · 2 | 21,137 | 554.38 | 0.52 | RTX 4070 Ti SUPER |
| 09:27:48 | Kemu | `stk-mailbox-rtx-kemu-v0380a1` · 1 | 14,584 | 382.49 | not sampled | RTX 4070 Ti SUPER |
| 09:28:36 | Kemu | `stk-mailbox-rtx-kemu-v0380a1` · 2 | 12,708 | 333.26 | not sampled | RTX 4070 Ti SUPER |
| 09:32:04 | v0.38.0, 1600 × 900 | `dv0380a-c16-2` · 1 | 17,483 | 458.57 | 0.77 | RTX 4070 Ti SUPER |
| 09:32:52 | v0.38.0, 1600 × 900 | `dv0380a-c16-2` · 2 | 17,884 | 469.13 | 0.66 | RTX 4070 Ti SUPER |
| 09:37:29 | LDPlayer 14 | `stk-ld14-dv0380a1` · 1 | 12,235 | 320.90 | 0.73 | RTX 4070 Ti SUPER |
| 09:38:18 | LDPlayer 14 | `stk-ld14-dv0380a1` · 2 | 13,179 | 345.66 | 0.76 | RTX 4070 Ti SUPER |
| 09:41:55 | v0.38.0, maximised | `dv0380a-cmx-2` · 1 | 20,981 | 550.36 | 0.52 | RTX 4070 Ti SUPER |
| 09:42:43 | v0.38.0, maximised | `dv0380a-cmx-2` · 2 | 19,775 | 518.67 | 0.62 | RTX 4070 Ti SUPER |
| 09:46:02 | BlueStacks, maximised | `stk-blue-profile-dv0380am1` · 1 | 17,612 | 461.99 | 0.59 | RTX 4070 Ti SUPER |
| 09:46:58 | BlueStacks, maximised | `stk-blue-profile-dv0380am1` · 2 | 17,781 | 466.39 | 0.65 | RTX 4070 Ti SUPER |
| 09:50:36 | v0.38.0, 1600 × 900 | `dv0380a-c16-3` · 1 | 19,578 | 513.52 | 0.46 | RTX 4070 Ti SUPER |
| 09:51:24 | v0.38.0, 1600 × 900 | `dv0380a-c16-3` · 2 | 19,936 | 522.88 | 0.45 | RTX 4070 Ti SUPER |
| 09:54:36 | Kemu, maximised | `stk-mailbox-rtx-kemu-v0380am1` · 1 | 15,981 | 419.17 | not sampled | RTX 4070 Ti SUPER |
| 09:55:24 | Kemu, maximised | `stk-mailbox-rtx-kemu-v0380am1` · 2 | 15,363 | 402.95 | not sampled | RTX 4070 Ti SUPER |
| 09:58:51 | v0.38.0, maximised | `dv0380a-cmx-3` · 1 | 20,739 | 543.99 | 0.50 | RTX 4070 Ti SUPER |
| 09:59:40 | v0.38.0, maximised | `dv0380a-cmx-3` · 2 | 20,589 | 540.07 | 0.51 | RTX 4070 Ti SUPER |
| 10:04:18 | LDPlayer 14, maximised | `stk-ld14-dv0380am1` · 1 | 13,243 | 347.34 | 0.75 | RTX 4070 Ti SUPER |
| 10:05:07 | LDPlayer 14, maximised | `stk-ld14-dv0380am1` · 2 | 13,180 | 345.69 | 0.69 | RTX 4070 Ti SUPER |
| 10:08:41 | v0.33.0, maximised | `dv0380a-c33mx-1` · 1 | 20,462 | 536.71 | 0.54 | RTX 4070 Ti SUPER |
| 10:09:29 | v0.33.0, maximised | `dv0380a-c33mx-1` · 2 | 21,162 | 555.08 | 0.52 | RTX 4070 Ti SUPER |
| 10:12:39 | Kemu | `stk-mailbox-rtx-kemu-v0380a2` · 1 | 17,337 | 454.74 | not sampled | RTX 4070 Ti SUPER |
| 10:13:27 | Kemu | `stk-mailbox-rtx-kemu-v0380a2` · 2 | 16,193 | 424.73 | not sampled | RTX 4070 Ti SUPER |
| 10:16:59 | v0.38.0, maximised | `dv0380a-cmx-4` · 1 | 20,236 | 530.79 | 0.54 | RTX 4070 Ti SUPER |
| 10:17:48 | v0.38.0, maximised | `dv0380a-cmx-4` · 2 | 21,306 | 558.82 | 0.55 | RTX 4070 Ti SUPER |
| 10:22:21 | LDPlayer 14 | `stk-ld14-dv0380a2` · 1 | 12,758 | 334.62 | 0.73 | RTX 4070 Ti SUPER |
| 10:23:10 | LDPlayer 14 | `stk-ld14-dv0380a2` · 2 | 12,730 | 333.91 | 0.71 | RTX 4070 Ti SUPER |
| 10:26:44 | v0.38.0, 1600 × 900 | `dv0380a-c16-4` · 1 | 19,904 | 522.07 | 0.56 | RTX 4070 Ti SUPER |
| 10:27:32 | v0.38.0, 1600 × 900 | `dv0380a-c16-4` · 2 | 20,215 | 530.26 | 0.54 | RTX 4070 Ti SUPER |
| 10:30:54 | BlueStacks | `stk-blue-profile-dv0380a2` · 1 | 16,898 | 443.23 | 0.95 | RTX 4070 Ti SUPER |
| 10:31:49 | BlueStacks | `stk-blue-profile-dv0380a2` · 2 | 13,636 | 357.66 | 1.64 | RTX 4070 Ti SUPER |
| 10:35:37 | v0.38.0, maximised | `dv0380a-cmx-5` · 1 | 15,931 | 417.84 | 1.05 | RTX 4070 Ti SUPER |
| 10:36:26 | v0.38.0, maximised | `dv0380a-cmx-5` · 2 | 14,552 | 381.66 | 1.38 | RTX 4070 Ti SUPER |
| 10:39:42 | Kemu, maximised | `stk-mailbox-rtx-kemu-v0380am2` · 1 | 13,779 | 361.39 | not sampled | RTX 4070 Ti SUPER |
| 10:40:30 | Kemu, maximised | `stk-mailbox-rtx-kemu-v0380am2` · 2 | 12,617 | 330.93 | not sampled | RTX 4070 Ti SUPER |
| 10:44:01 | v0.38.0, 1600 × 900 | `dv0380a-c16-5` · 1 | 17,479 | 458.48 | 1.02 | RTX 4070 Ti SUPER |
| 10:44:49 | v0.38.0, 1600 × 900 | `dv0380a-c16-5` · 2 | 18,656 | 489.31 | 0.60 | RTX 4070 Ti SUPER |
| 10:49:31 | LDPlayer 14, maximised | `stk-ld14-dv0380am2` · 1 | 13,170 | 345.44 | 0.82 | RTX 4070 Ti SUPER |
| 10:50:20 | LDPlayer 14, maximised | `stk-ld14-dv0380am2` · 2 | 12,867 | 337.49 | 0.80 | RTX 4070 Ti SUPER |
| 10:53:54 | v0.38.0, maximised | `dv0380a-cmx-6` · 1 | 18,694 | 490.32 | 0.70 | RTX 4070 Ti SUPER |
| 10:54:42 | v0.38.0, maximised | `dv0380a-cmx-6` · 2 | 20,246 | 531.07 | 0.63 | RTX 4070 Ti SUPER |
| 10:58:01 | BlueStacks, maximised | `stk-blue-profile-dv0380am2` · 1 | 17,745 | 465.43 | 0.65 | RTX 4070 Ti SUPER |
| 10:58:57 | BlueStacks, maximised | `stk-blue-profile-dv0380am2` · 2 | 17,799 | 466.86 | 0.68 | RTX 4070 Ti SUPER |
| 11:02:36 | v0.38.0, 1600 × 900 | `dv0380a-c16-6` · 1 | 20,485 | 537.33 | 0.54 | RTX 4070 Ti SUPER |
| 11:03:24 | v0.38.0, 1600 × 900 | `dv0380a-c16-6` · 2 | 20,707 | 543.12 | 0.49 | RTX 4070 Ti SUPER |

| Player and condition | Boots | Laps | Median | Mean | Lowest | Highest | Sample standard deviation |
|---|---:|---:|---:|---:|---:|---:|---:|
| v0.38.0, 1600 × 900 | 6 | 12 | 522.48 | 512.20 | 458.48 | 559.64 | 34.92 |
| v0.38.0, maximised | 6 | 12 | 530.93 | 510.92 | 381.66 | 558.82 | 55.88 |
| BlueStacks | 2 | 4 | 444.87 | 425.52 | 357.66 | 454.66 | 45.49 |
| BlueStacks, maximised | 2 | 4 | 465.91 | 465.17 | 461.99 | 466.86 | 2.20 |
| Kemu | 2 | 4 | 403.61 | 398.81 | 333.26 | 454.74 | 52.80 |
| Kemu, maximised | 2 | 4 | 382.17 | 378.61 | 330.93 | 419.17 | 40.03 |
| LDPlayer 14 | 2 | 4 | 334.26 | 333.77 | 320.90 | 345.66 | 10.13 |
| LDPlayer 14, maximised | 2 | 4 | 345.56 | 343.99 | 337.49 | 347.34 | 4.42 |
| v0.33.0, maximised | 1 | 2 | 545.90 | 545.90 | 536.71 | 555.08 | 12.99 |

### Steps in the order they ran

| Step | Started | Finished | Player and condition | Machine busy before (cores) | Exit |
|---|---|---|---|---:|---:|
| `dv0380a-c16-1` | 09:13:13 | 09:16:48 | v0.38.0, 1600 × 900 | 0.51 | 0 |
| `stk-blue-profile-dv0380a1` | 09:17:43 | 09:21:08 | BlueStacks | 0.41 | 0 |
| `dv0380a-cmx-1` | 09:22:03 | 09:25:34 | v0.38.0, maximised | 0.35 | 0 |
| `stk-mailbox-rtx-kemu-v0380a1` | 09:26:29 | 09:29:29 | Kemu | 0.42 | 0 |
| `dv0380a-c16-2` | 09:30:24 | 09:33:56 | v0.38.0, 1600 × 900 | 0.89 | 0 |
| `stk-ld14-dv0380a1` | 09:34:51 | 09:39:20 | LDPlayer 14 | 0.40 | 0 |
| `dv0380a-cmx-2` | 09:40:16 | 09:43:46 | v0.38.0, maximised | 0.31 | 0 |
| `stk-blue-profile-dv0380am1` | 09:44:41 | 09:47:58 | BlueStacks, maximised | 0.30 | 0 |
| `dv0380a-c16-3` | 09:48:53 | 09:52:28 | v0.38.0, 1600 × 900 | 0.31 | 0 |
| `stk-mailbox-rtx-kemu-v0380am1` | 09:53:23 | 09:56:18 | Kemu, maximised | 0.41 | 0 |
| `dv0380a-cmx-3` | 09:57:13 | 10:00:43 | v0.38.0, maximised | 0.36 | 0 |
| `stk-ld14-dv0380am1` | 10:01:38 | 10:06:08 | LDPlayer 14, maximised | 0.36 | 0 |
| `dv0380a-c33mx-1` | 10:07:03 | 10:10:31 | v0.33.0, maximised | 0.21 | 0 |
| `stk-mailbox-rtx-kemu-v0380a2` | 10:11:26 | 10:14:21 | Kemu | 0.33 | 0 |
| `dv0380a-cmx-4` | 10:15:16 | 10:18:51 | v0.38.0, maximised | 0.37 | 0 |
| `stk-ld14-dv0380a2` | 10:19:46 | 10:24:11 | LDPlayer 14 | 0.28 | 0 |
| `dv0380a-c16-4` | 10:25:06 | 10:28:36 | v0.38.0, 1600 × 900 | 0.32 | 0 |
| `stk-blue-profile-dv0380a2` | 10:29:31 | 10:32:57 | BlueStacks | 0.64 | 0 |
| `dv0380a-cmx-5` | 10:33:52 | 10:37:29 | v0.38.0, maximised | 0.68 | 0 |
| `stk-mailbox-rtx-kemu-v0380am2` | 10:38:24 | 10:41:24 | Kemu, maximised | 0.45 | 0 |
| `dv0380a-c16-5` | 10:42:19 | 10:45:53 | v0.38.0, 1600 × 900 | 1.55 | 0 |
| `stk-ld14-dv0380am2` | 10:46:48 | 10:51:21 | LDPlayer 14, maximised | 1.31 | 0 |
| `dv0380a-cmx-6` | 10:52:16 | 10:55:46 | v0.38.0, maximised | 0.31 | 0 |
| `stk-blue-profile-dv0380am2` | 10:56:41 | 10:59:58 | BlueStacks, maximised | 0.34 | 0 |
| `dv0380a-c16-6` | 11:00:53 | 11:04:27 | v0.38.0, 1600 × 900 | 0.32 | 0 |

### The picture in the panel was live

The harness captured the client window six times during every lap and compared consecutive captures. In every timed lap of the client, 75–96% of the panel's pixels changed from one capture to the next, and the harness's measure of a panel filled with one colour stayed at or below 1.6%: the panel showed the moving race. No other window covered it. Every client step reported `Panel: the engine's render surface, inside the client's window; the engine presents straight to the screen and no frame is copied.`

## Identities

| Item | RustEmuDroid | BlueStacks | Kemu | LDPlayer 14 |
|---|---|---|---|---|
| Client or player | **published v0.38.0**: release asset `RustEmuDroid-v0.38.0-windows-x86_64.zip`, SHA-256 `0d75e435697ce3e5d3b36062946c6cc5baa87f55201524308478f38ab9397183` (matches the release's asset digest), executable SHA-256 `ce176e2c37ed0e3a5501d385cde717c846aace56f134b30d5a3c195beb44c007`, file version 0.38.0, release commit `1c2190c`. That executable is the release workflow's build; the local build of the same commit named in the release notes (`f28907ae…9196`) was not timed. Continuity boot: published v0.33.0, executable `da474e71…8608`, release commit `69fce92` | BlueStacks 5 player 5.22.166.1003, lab instance `Pie64_1` | Kemu v0.7.1 (`Kemu.exe` `e5052772…`) | LDPlayer 14.0.36.0, dedicated instance `rustemudroid-bench` (4 CPUs, 8 GB, 1600 × 900 at 240 dpi, 240 FPS, VSync off) |
| Who applied the settings | A lab harness started the client (`ui --play`, English) on a disposable lab profile with `--sdk` pointing at the engine. It set the engine environment and `RUSTEMUDROID_PANEL=engine-child`, and named the RTX 4070 Ti SUPER in the client's graphics card preference. Preferences: Host GPU, 90 Hz. The corrected Android graphics drivers were on (the client's default since v0.31.0). | The operator's preference transaction prepares the instance and puts its preferences back afterwards; the operator installed the QA APK | The operator boots Kemu's own runtime, sets Android to 90 Hz and puts the policy back afterwards | The operator backs up the instance's configuration, sets the values above and restores it by hash afterwards |
| Engine | Android Emulator 37.3.10.0 from the same stage folder as on November 29 (stock `emulator.exe` `7476c5d7…9717`, rebuilt QEMU core `fc990b45…b94f`, gfxstream renderer `7d01cde7…085fe`, hashed after the session) | BlueStacks' own engine | Kemu's own engine (user-mode APIC) | LDPlayer's own engine |
| Android image | Official Android 17 Google Play x86-64 image (`CE2A.260420.051.A2`) | Android 9, API 28 | Android 16, API 36 | Android 14, API 34 |
| Game package | QA build of SuperTuxKart 1.5 (version code 328, x86-64), SHA-256 `dbde91eb1451e5f165cbc09b8d1144d13d35283d5f6752cec52704e3e696ff8e` | The operator's profiling build of that package, which Android lists as debuggable; base `dbde91eb…`. No profiler was requested. | `dbde91eb…` | `dbde91eb…` |
| Measurement source | The game's frame report | The game's frame report | The game's frame report | The game's frame report |

**Engine settings in every RustEmuDroid boot**, as on November 29: `RUSTEMUDROID_QA_WHPX_SYNC_TSC=1`, `RUSTEMUDROID_QA_WHPX_APIC=hv`, `RUSTEMUDROID_QA_VULKAN_CACHED_HOST=1`, `RUSTEMUDROID_QA_VULKAN_CACHED_DEVICE_LOCAL=2`, `RUSTEMUDROID_QA_ASG_SPIN_US=3000`, `RUSTEMUDROID_QA_VCPU_PLACEMENT=sets-high` and `ANDROID_EMULATOR_FEATURES=VulkanNativeSwapchain,-QuickbootFileBacked`. The lab profile holds `hw.gltransport=asg`. The client confirmed each boot that finished in 21.2–23.5 seconds.

## What differs from November 29

- **Our client.** The published v0.38.0 executable instead of v0.29.0, with one v0.33.0 boot for continuity instead of one v0.27.3 boot.
- **The monitors** ran at 120 Hz instead of 100 Hz.
- **The corrected Android graphics drivers** were on in the client steps (off on November 29).
- **adb.** The client steps used a private adb server.
- **No failed step.** Six boots per client condition, as planned (five at 1600 × 900 on November 29).
- **Background load.** Other programs were busier between about 10:29 and 10:51 ([above](#background-load)).
- Everything else is as before: the card, the players and their versions, the card settings of the peers and their restore, the engine stage, the game package and its settings, the power mode, the presentation trace and the order of the steps.

## What this record does not show

- Other games, scenes or PCs.
- The monitors' physical power state.
- A client on a PC whose monitors are all driven by one graphics card.
- A client applying the engine settings from its own preferences, or the engine that first-time setup installs.
- The Balanced power mode or an idle desktop; Linux.
- Not sampled: the host load during Kemu's laps, physical scanout and input latency.

## Recalculate the results

Game FPS is `1000 × frames / profiled duration in ms` from each lap's report. The medians and means are taken over the lap values; pooling frames over durations gives the means to one decimal. The data file lists:

- every lap, with its frame count, duration, start and end time, game renderer, host load and the SHA-256 of its game report and per-frame profile;
- every step in order, with its start and end time, exit status, the load and the emulator or player processes before it, Windows' screen list before and after it, the windows each player showed and on which monitor, the session's GPU counter samples and the step's presentation trace summary (with the SHA-256 of the trace);
- the card proof of each player, the settings changed and restored, and the check of the restore.

[Data, identities and hashes](windows-rtx4070-v0380-peers.json)

The lap files themselves (game reports, per-frame profiles, window captures, presentation traces, engine and client logs) stay on the test PC and are not published with this record.
