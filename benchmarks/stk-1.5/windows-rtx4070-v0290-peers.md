# SuperTuxKart Vulkan Mailbox on the RTX 4070 Ti SUPER: the published v0.29.0, BlueStacks, Kemu and LDPlayer 14, alternated

On November 29, 2026 between 12:07 and 14:09 (local time, UTC−3), the Windows test PC alternated the **published v0.29.0 RustEmuDroid client**, BlueStacks 5 Pie64, Kemu 0.7.1 and LDPlayer 14. Every one of them rendered on the **GeForce RTX 4070 Ti SUPER**, which is connected directly over PCIe and drives the primary monitor. The client showed the engine's own render surface in a child window of the panel, its Windows default, at a 1600 × 900 panel and with the window maximised. In v0.29.0 the engine's window waits next to the monitor that shows the panel, so that Windows can show the engine's picture without composing it. One boot of the published v0.27.3, maximised, ran in the same session for continuity. Only the Windows Best performance power mode was measured. This repeats [the series of the evening before on the same card](windows-rtx4070-child-window-panel-peers.md) (`r4070a`/`r4070b`, published v0.27.3) with the new client.

| Player and condition | Laps (game FPS) | Mean |
|---|---|---:|
| RustEmuDroid v0.29.0, 1600 × 900 panel | 513.97 · 526.36, 484.08 · 506.62, 498.47 · 502.18, 535.58 · 534.23, 526.78 · 518.84 (5 boots, 10 laps) | **514.7** |
| RustEmuDroid v0.29.0, window maximised | 523.47 · 541.93, 532.71 · 487.03, 432.60 · 472.46, 520.67 · 510.48, 539.67 · 466.06, 493.60 · 516.85 (6 boots, 12 laps) | **503.1** |
| BlueStacks 5 Pie64 · Android 9, window as the player opens it | 366.15 · 365.48, 412.88 · 398.96 (2 boots, 4 laps) | 385.9 |
| BlueStacks 5 Pie64, window maximised | 382.94 · 405.63, 423.78 · 410.28 (2 boots, 4 laps) | 405.7 |
| Kemu 0.7.1 · Android 16, window as the player opens it | 436.78 · 425.98, 392.23 · 399.31 (2 boots, 4 laps) | 413.6 |
| Kemu 0.7.1, window maximised | 384.46 · 388.49, 404.57 · 376.51 (2 boots, 4 laps) | 388.5 |
| LDPlayer 14 · Android 14, window as the player opens it | 305.11 · 304.46, 315.67 · 304.87 (2 boots, 4 laps) | 307.5 |
| LDPlayer 14, window maximised | 316.42 · 320.08, 306.79 · 302.26 (2 boots, 4 laps) | 311.4 |
| RustEmuDroid v0.27.3, window maximised (continuity) | 383.83 · 387.47 (1 boot, 2 laps) | 385.7 |

Each mean is the mean of the lap values.

**What this series shows.** On this card the v0.29.0 client measured more than every other player in this replay, at both window sizes:

- **At 1600 × 900:** 514.7, which is 24.5% more than Kemu (413.6), 33.4% more than BlueStacks (385.9) and 67.4% more than LDPlayer 14 (307.5). Its slowest lap (484.08) was above the fastest lap of any other player (Kemu's 436.78).
- **With the windows maximised:** 503.1, which is 24.0% more than BlueStacks (405.7), 29.5% more than Kemu (388.5) and 61.6% more than LDPlayer 14 (311.4). Its slowest lap (432.60) ran while Windows' malware scanner used 1.63 host cores. It was below Kemu's fastest lap at its usual window (436.78) and above every peer lap with the window maximised.
- **Against v0.27.3 in the same session**, maximised: 503.1 against 385.7 (one boot), 30.5% more.
- **Present mode** (PresentMon, every timed step): in every v0.29.0 boot 98.7–99.0% of the engine's presents were *Hardware Composed: Independent Flip*, a plane of the graphics card, and the rest *Composed: Flip*. In the v0.27.3 boot all of them were *Composed: Flip*. Windows' compositor presented 18.5–32.7 times a second in the v0.29.0 boots and 76.7 times a second in the v0.27.3 boot. In Windows' GPU counters the compositor did no work of 1% or more on the RTX 4070 Ti SUPER in any v0.29.0 boot with timed laps, and 6.9% in the v0.27.3 boot.
- **Compared with the evening before**, the client went from 384.6 to 514.7 at 1600 × 900 (+33.8%). Maximised it went from 370.4 to 503.1 (+35.8%; 370.4 is that series' mean without its one uncomposed boot, 403.9 with it). The other players measured about the same as then or higher: BlueStacks 385.9 and 405.7 (390.9 and 390.1 then), Kemu 413.6 and 388.5 (377.5 and 370.3), LDPlayer 14 307.5 and 311.4 (306.8 and 311.0).

**What it does not show.** It is one game, one replay and one PC, with two boots per peer condition. The owner's monitors may have been switched off at the plug ([below](#displays)). The release notes of v0.29.0 measured the uncomposed mode with the monitors off; on November 28 the same mode was seen once with them on.

## Workload and conditions

Every player ran SuperTuxKart 1.5's built-in Black Forest replay at High with Vulkan, at 1600 × 900 and 100% render scale in Android. RustEmuDroid, BlueStacks and LDPlayer had four vCPUs, and one guest ran at a time, as in the series before. The game's VSync setting was off and `max_fps=90` was written, which the built-in benchmark does not apply. Every replay of every player logged `VkPresentModeKHR: 1` (Mailbox). All 21 graphics fields were the same in every lap and are listed in the data file. Game FPS is the frame count of the game's own frame report divided by its profiled duration, about 38.1 seconds per lap. Each step is one cold boot with one warm-up lap, which is not counted, and two timed laps. Android's display ran at 90 Hz in RustEmuDroid, BlueStacks and Kemu, and at 240 Hz in LDPlayer, as LDPlayer sets it.

**The PC.** Ryzen 9 8945HS, NVIDIA driver 610.88. Three graphics adapters: the RTX 4070 Ti SUPER, which drives the primary 1920 × 1080 monitor; the integrated Radeon 780M, which drives a second monitor above it; and an RTX 5070 Ti with no monitor, which no player used.

**Order.** One session (`v0290a`) held the benchmark lock for its whole length, with nothing else under test on the PC. It ran 27 steps in this order, 45 seconds apart: client 1600 × 900, BlueStacks, client maximised, Kemu, client 1600 × 900 (failed to boot) and its retry, LDPlayer 14, client maximised, BlueStacks maximised, client 1600 × 900, Kemu maximised, client maximised, LDPlayer 14 maximised, **v0.27.3 maximised**, Kemu, client maximised, LDPlayer 14, client 1600 × 900, BlueStacks, client maximised, Kemu maximised, client 1600 × 900, LDPlayer 14 maximised, client maximised, BlueStacks maximised, client 1600 × 900 (failed to boot) and its retry (failed in its first timed lap). [What failed](#what-failed).

**The owner's everyday Android VM was closed** for the whole session. No emulator or player process was running before any step. The BlueStacks and Kemu operators ran with the same stand-in as in the series before, which only checks at each hand-over point that no emulator VM process is running. None ever was, and nothing was opened. The owner's LDPlayer 14 instance was not running.

**Power mode.** The overlay before the session was Balanced. Every step turned Best performance (`ded574b5-45a0-4f42-8737-46345c09c238`) on for itself and put Balanced back after it. During BlueStacks' timed laps the first eight logical processors averaged 103.5–105.8% of nominal frequency, and during LDPlayer's 102.1–104.7%.

**Presentation trace.** In every step PresentMon 2.6.0 traced the presents of all processes for 90 seconds from 140 seconds after the step's start, without elevation. In every timed step the trace overlapped the timed laps: 52–61 s for RustEmuDroid and BlueStacks, 32–35 s for Kemu and 85–88 s for LDPlayer. The trace ran in every step of every player, so its cost is in all the figures. The series before ran without it.

| Background load | Host cores |
|---|---:|
| Whole machine before each step | 0.37–1.27 |
| Other programs during RustEmuDroid's timed laps | 0.60–2.47 (2.47 in one lap, with Windows' malware scanner at 1.63; otherwise at most 1.26) |
| Other programs during BlueStacks' timed laps | 0.97–1.21 |
| Other programs during LDPlayer's timed laps | 1.22–1.36 |
| Other programs during Kemu's timed laps | not sampled by its operator |

### Displays

Windows listed the same two screens before and after every step: `\\.\DISPLAY1` on the RTX 4070 Ti SUPER (primary, 1920 × 1080 at 100 Hz) and `\\.\DISPLAY9` on the Radeon 780M (1920 × 1080 at 100 Hz, above it). Windows' active monitor devices during the session were two "Generic Monitor" entries, and the owner's two 24BL550J monitors were listed with status Unknown. The monitors may have been switched off at the plug while Windows kept listing them, as during the measurements of the v0.29.0 release notes; the session could not see their power state.

**Window sizes.** Every player window was on DISPLAY1 in every sample.

| Player and condition | Window | Picture |
|---|---|---|
| Client, 1600 × 900 | 1646 × 1000, sized by the harness | the engine's surface at 1600 × 900 in the panel |
| Client, maximised (v0.29.0 and v0.27.3) | maximised, 1936 × 1048 | the engine's surface at 1762 × 992 (source 1761 × 991) |
| BlueStacks | 1634 × 934 at first, 1921 × 934 for the rest of the step | Android's display 1600 × 900 |
| BlueStacks, maximised | maximised at 1920 × 1032 at first, then a 2236 × 1032 window not reported as maximised | as above |
| Kemu | 1334 × 762 | Android's display 1600 × 900 |
| Kemu, maximised | maximised, 1920 × 1032 | as above |
| LDPlayer 14 | 1648 × 943 | a 1600 × 900 render window |
| LDPlayer 14, maximised | maximised, 1936 × 1048, by its operator | |

## Which card each player used

Each player was put on the RTX 4070 Ti SUPER the same way as in the series before. Each was then checked in its own logs and in Windows' GPU counters, which the session sampled twice per step:

| Player | Set for the session | Proof, in every boot |
|---|---|---|
| RustEmuDroid | `NVIDIA GeForce RTX 4070 Ti SUPER` in the client's graphics card preference, in the step's disposable client state | engine log `Selecting Vulkan device: NVIDIA GeForce RTX 4070 Ti SUPER, Version: 1.4.341`; the game reported `Goldfish GFXStream (NVIDIA GeForce RTX 4070 Ti SUPER)`; GPU counters: the engine's QEMU process 4.4–18.0% 3D on the RTX 4070 Ti SUPER |
| BlueStacks | Windows graphics preference of `HD-Player.exe` and `HD-GLCheck.exe` "Let Windows decide" (it was High performance, which puts the RTX 5070 Ti first here) | player log `GL_RENDERER = NVIDIA GeForce RTX 4070 Ti SUPER/PCIe/SSE2`; the game reported `NVIDIA GeForce RTX 4070 Ti SUPER`; GPU counters: `HD-Player.exe` 11.2–15.7% 3D on the RTX 4070 Ti SUPER |
| Kemu | its operator starts Kemu with `ANDROID_EMU_VK_SELECT_GPU=NVIDIA GeForce RTX 4070 Ti SUPER` | Kemu's engine log `Selecting Vulkan device: NVIDIA GeForce RTX 4070 Ti SUPER, Version: 1.4.341`; the game reports `Adreno (TM) 830`, the name Kemu presents to Android; GPU counters: Kemu's QEMU process 13.3–15.3% 3D on the RTX 4070 Ti SUPER |
| LDPlayer 14 | Windows graphics preference of `Ld9BoxHeadless.exe` and `dnplayer.exe` "Let Windows decide" (it was High performance) | GPU counters during every timed lap: the VM process on the RTX 4070 Ti SUPER (3D 17.6–19.6%); the game reports `Adreno (TM) 750` |

The NVIDIA control panel's global "OpenGL rendering GPU" was left as the owner set it on November 28 (the RTX 4070 Ti SUPER); the session did not change it.

**Settings changed for the session and restored afterwards.** The before values were backed up first, and the values after were verified identical:

| Setting | Before and after | During the session |
|---|---|---|
| `HKCU\Software\Microsoft\DirectX\UserGpuPreferences`: `HD-Player.exe`, `HD-GLCheck.exe` (BlueStacks), `Ld9BoxHeadless.exe`, `C:\LDPlayer\LDPlayer14\dnplayer.exe` | `GpuPreference=2;` (High performance) | `GpuPreference=0;` (Let Windows decide) |
| `bluestacks.conf`, `bst.instance.Pie64_1.gl_win_screen` (the monitor the instance opens on) | `\\.\DISPLAY9` (the Radeon's monitor) | `\\.\DISPLAY1` (the RTX 4070 Ti SUPER's) |

## Present modes

The share of each process's presents in the step's trace, by PresentMon's present mode. "Presents per second" is from the median interval between presents. For Windows' compositor (`dwm.exe`) it is its presents over the 90-second trace.

| Player and condition | Boots traced | Player's presents | Present mode of the player's presents | Compositor presents per second |
|---|---:|---|---|---:|
| RustEmuDroid v0.29.0, 1600 × 900 | 5 | the engine (`qemu-system-x86_64.exe`), 90 per second | Hardware Composed: Independent Flip 98.7–99.0%, the rest Composed: Flip | 21.9–32.7 |
| RustEmuDroid v0.29.0, maximised | 6 | the engine, 90 per second | Hardware Composed: Independent Flip 98.8–98.9%, the rest Composed: Flip | 18.5–28.2 |
| RustEmuDroid v0.27.3, maximised | 1 | the engine, 90 per second | Composed: Flip 100% | 76.7 |
| BlueStacks | 2 | `HD-Player.exe`, 88–90 per second | Composed: Copy with GPU GDI 55% and Composed: Flip 45% in the first boot; Composed: Copy with GPU GDI 99.95% in the second | 52.0–68.3 |
| BlueStacks, maximised | 2 | `HD-Player.exe`, 90 per second | Composed: Copy with GPU GDI 99.8–99.95% | 50.8–58.9 |
| Kemu | 2 | Kemu's QEMU process, 90–91 per second | Composed: Flip 100% | 39.5–46.5 |
| Kemu, maximised | 2 | Kemu's QEMU process, 90 per second | Composed: Flip 100% | 39.5–52.3 |
| LDPlayer 14 | 2 | `Ld9BoxHeadless.exe`, 239–240 per second | Composed: Copy with GPU GDI 100% | 102.0–106.9 |
| LDPlayer 14, maximised | 2 | `Ld9BoxHeadless.exe`, 240 per second | Composed: Copy with GPU GDI 100% | 98.1–99.6 |

The client's own window (`rustemudroid.exe`) presented 12–14 times a second in every client boot, as *Composed: Copy with GPU GDI*: its toolbar and frame around the panel. The engine presents at Android's display rate (90 Hz), not at the game's frame rate. The trace shows how each picture reached the screen. It does not count game frames.

## Laps in the order they ran

| Start | Player and condition | Run · lap | Game frames | Game FPS | Other programs (cores) | Card in Windows' GPU counters |
|---|---|---|---:|---:|---:|---|
| 12:09 | v0.29.0, 1600 × 900 | `dv0290a-c16-1` · 1 | 19,595 | 513.97 | 0.70 | RTX 4070 Ti SUPER |
| 12:10 | v0.29.0, 1600 × 900 | `dv0290a-c16-1` · 2 | 20,067 | 526.36 | 0.70 | RTX 4070 Ti SUPER |
| 12:13 | BlueStacks | `stk-blue-profile-dv0290a1` · 1 | 13,960 | 366.15 | 1.21 | RTX 4070 Ti SUPER |
| 12:14 | BlueStacks | `stk-blue-profile-dv0290a1` · 2 | 13,935 | 365.48 | 1.21 | RTX 4070 Ti SUPER |
| 12:18 | v0.29.0, maximised | `dv0290a-cmx-1` · 1 | 19,958 | 523.47 | 0.63 | RTX 4070 Ti SUPER |
| 12:18 | v0.29.0, maximised | `dv0290a-cmx-1` · 2 | 20,661 | 541.93 | 0.63 | RTX 4070 Ti SUPER |
| 12:22 | Kemu | `stk-mailbox-rtx-kemu-v0290a1` · 1 | 16,653 | 436.78 | not sampled | RTX 4070 Ti SUPER |
| 12:23 | Kemu | `stk-mailbox-rtx-kemu-v0290a1` · 2 | 16,241 | 425.98 | not sampled | RTX 4070 Ti SUPER |
| 12:31 | v0.29.0, 1600 × 900 | `dv0290a-c16-3` · 1 | 18,456 | 484.08 | 0.79 | RTX 4070 Ti SUPER |
| 12:32 | v0.29.0, 1600 × 900 | `dv0290a-c16-3` · 2 | 19,314 | 506.62 | 0.71 | RTX 4070 Ti SUPER |
| 12:37 | LDPlayer 14 | `stk-ld14-dv0290a1` · 1 | 11,632 | 305.11 | 1.33 | RTX 4070 Ti SUPER |
| 12:37 | LDPlayer 14 | `stk-ld14-dv0290a1` · 2 | 11,608 | 304.46 | 1.36 | RTX 4070 Ti SUPER |
| 12:41 | v0.29.0, maximised | `dv0290a-cmx-2` · 1 | 20,311 | 532.71 | 0.70 | RTX 4070 Ti SUPER |
| 12:42 | v0.29.0, maximised | `dv0290a-cmx-2` · 2 | 18,569 | 487.03 | 0.71 | RTX 4070 Ti SUPER |
| 12:45 | BlueStacks, maximised | `stk-blue-profile-dv0290am1` · 1 | 14,599 | 382.94 | 1.14 | RTX 4070 Ti SUPER |
| 12:46 | BlueStacks, maximised | `stk-blue-profile-dv0290am1` · 2 | 15,464 | 405.63 | 1.12 | RTX 4070 Ti SUPER |
| 12:50 | v0.29.0, 1600 × 900 | `dv0290a-c16-4` · 1 | 19,004 | 498.47 | 0.88 | RTX 4070 Ti SUPER |
| 12:51 | v0.29.0, 1600 × 900 | `dv0290a-c16-4` · 2 | 19,146 | 502.18 | 0.75 | RTX 4070 Ti SUPER |
| 12:54 | Kemu, maximised | `stk-mailbox-rtx-kemu-v0290am1` · 1 | 14,659 | 384.46 | not sampled | RTX 4070 Ti SUPER |
| 12:55 | Kemu, maximised | `stk-mailbox-rtx-kemu-v0290am1` · 2 | 14,813 | 388.49 | not sampled | RTX 4070 Ti SUPER |
| 12:58 | v0.29.0, maximised | `dv0290a-cmx-3` · 1 | 16,494 | 432.60 | 2.47 | RTX 4070 Ti SUPER |
| 12:59 | v0.29.0, maximised | `dv0290a-cmx-3` · 2 | 18,013 | 472.46 | 0.87 | RTX 4070 Ti SUPER |
| 13:03 | LDPlayer 14, maximised | `stk-ld14-dv0290am1` · 1 | 12,064 | 316.42 | 1.27 | RTX 4070 Ti SUPER |
| 13:04 | LDPlayer 14, maximised | `stk-ld14-dv0290am1` · 2 | 12,203 | 320.08 | 1.34 | RTX 4070 Ti SUPER |
| 13:08 | v0.27.3, maximised | `dv0290a-o27mx-1` · 1 | 14,635 | 383.83 | 1.26 | RTX 4070 Ti SUPER |
| 13:08 | v0.27.3, maximised | `dv0290a-o27mx-1` · 2 | 14,774 | 387.47 | 1.11 | RTX 4070 Ti SUPER |
| 13:12 | Kemu | `stk-mailbox-rtx-kemu-v0290a2` · 1 | 14,954 | 392.23 | not sampled | RTX 4070 Ti SUPER |
| 13:12 | Kemu | `stk-mailbox-rtx-kemu-v0290a2` · 2 | 15,224 | 399.31 | not sampled | RTX 4070 Ti SUPER |
| 13:16 | v0.29.0, maximised | `dv0290a-cmx-4` · 1 | 19,850 | 520.67 | 0.77 | RTX 4070 Ti SUPER |
| 13:17 | v0.29.0, maximised | `dv0290a-cmx-4` · 2 | 19,461 | 510.48 | 0.67 | RTX 4070 Ti SUPER |
| 13:21 | LDPlayer 14 | `stk-ld14-dv0290a2` · 1 | 12,036 | 315.67 | 1.32 | RTX 4070 Ti SUPER |
| 13:22 | LDPlayer 14 | `stk-ld14-dv0290a2` · 2 | 11,623 | 304.87 | 1.24 | RTX 4070 Ti SUPER |
| 13:25 | v0.29.0, 1600 × 900 | `dv0290a-c16-5` · 1 | 20,418 | 535.58 | 0.75 | RTX 4070 Ti SUPER |
| 13:26 | v0.29.0, 1600 × 900 | `dv0290a-c16-5` · 2 | 20,367 | 534.23 | 0.66 | RTX 4070 Ti SUPER |
| 13:30 | BlueStacks | `stk-blue-profile-dv0290a2` · 1 | 15,741 | 412.88 | 1.03 | RTX 4070 Ti SUPER |
| 13:30 | BlueStacks | `stk-blue-profile-dv0290a2` · 2 | 15,211 | 398.96 | 1.09 | RTX 4070 Ti SUPER |
| 13:34 | v0.29.0, maximised | `dv0290a-cmx-5` · 1 | 20,575 | 539.67 | 0.77 | RTX 4070 Ti SUPER |
| 13:35 | v0.29.0, maximised | `dv0290a-cmx-5` · 2 | 17,770 | 466.06 | 0.69 | RTX 4070 Ti SUPER |
| 13:38 | Kemu, maximised | `stk-mailbox-rtx-kemu-v0290am2` · 1 | 15,425 | 404.57 | not sampled | RTX 4070 Ti SUPER |
| 13:39 | Kemu, maximised | `stk-mailbox-rtx-kemu-v0290am2` · 2 | 14,356 | 376.51 | not sampled | RTX 4070 Ti SUPER |
| 13:42 | v0.29.0, 1600 × 900 | `dv0290a-c16-6` · 1 | 20,083 | 526.78 | 0.71 | RTX 4070 Ti SUPER |
| 13:43 | v0.29.0, 1600 × 900 | `dv0290a-c16-6` · 2 | 19,782 | 518.84 | 0.60 | RTX 4070 Ti SUPER |
| 13:48 | LDPlayer 14, maximised | `stk-ld14-dv0290am2` · 1 | 11,697 | 306.79 | 1.23 | RTX 4070 Ti SUPER |
| 13:48 | LDPlayer 14, maximised | `stk-ld14-dv0290am2` · 2 | 11,523 | 302.26 | 1.22 | RTX 4070 Ti SUPER |
| 13:52 | v0.29.0, maximised | `dv0290a-cmx-6` · 1 | 18,818 | 493.60 | 0.69 | RTX 4070 Ti SUPER |
| 13:53 | v0.29.0, maximised | `dv0290a-cmx-6` · 2 | 19,704 | 516.85 | 0.68 | RTX 4070 Ti SUPER |
| 13:56 | BlueStacks, maximised | `stk-blue-profile-dv0290am2` · 1 | 16,156 | 423.78 | 0.97 | RTX 4070 Ti SUPER |
| 13:57 | BlueStacks, maximised | `stk-blue-profile-dv0290am2` · 2 | 15,642 | 410.28 | 1.14 | RTX 4070 Ti SUPER |

| Player and condition | Boots | Laps | Mean | Lowest | Highest | Sample standard deviation |
|---|---:|---:|---:|---:|---:|---:|
| v0.29.0, 1600 × 900 | 5 | 10 | 514.71 | 484.08 | 535.58 | 16.80 |
| v0.29.0, maximised | 6 | 12 | 503.13 | 432.60 | 541.93 | 33.47 |
| BlueStacks | 2 | 4 | 385.87 | 365.48 | 412.88 | 23.84 |
| BlueStacks, maximised | 2 | 4 | 405.66 | 382.94 | 423.78 | 16.99 |
| Kemu | 2 | 4 | 413.57 | 392.23 | 436.78 | 21.23 |
| Kemu, maximised | 2 | 4 | 388.51 | 376.51 | 404.57 | 11.81 |
| LDPlayer 14 | 2 | 4 | 307.53 | 304.46 | 315.67 | 5.44 |
| LDPlayer 14, maximised | 2 | 4 | 311.39 | 302.26 | 320.08 | 8.27 |
| v0.27.3, maximised | 1 | 2 | 385.65 | 383.83 | 387.47 | 2.58 |

### The picture in the panel was live

The harness captured the client window six times during every lap and compared consecutive captures. In every timed lap of the client, 73–95% of the panel's pixels changed from one capture to the next, and the harness's measure of a panel filled with one colour stayed at or below 1.5%: the panel showed the moving race. No other window covered it. Every client step reported `Panel: the engine's render surface, inside the client's window; the engine presents straight to the screen and no frame is copied.`

## Identities

| Item | RustEmuDroid | BlueStacks | Kemu | LDPlayer 14 |
|---|---|---|---|---|
| Client or player | **published v0.29.0**: release asset `RustEmuDroid-v0.29.0-windows-x86_64.zip`, SHA-256 `bb66b6a5f448d826e447822aad973405d0fa85bb2eda43ab9030042f953e8b6b` (matches the release's asset digest), executable SHA-256 `75ccfa985e4b339c892fe587fb55b2e391420bb5f08d9e52a45c862e64996a8c`, file version 0.29.0, release commit `8f833ef`. That executable is the release workflow's build; the local build of the same commit named in the release notes (`d50e492f…6f5d`) was not timed. Continuity boot: published v0.27.3, executable `74d1ebab…69dd`, release commit `2c2f62d` | BlueStacks 5 player 5.22.166.1003, lab instance `Pie64_1` | Kemu v0.7.1 (`Kemu.exe` `e5052772…978a`, QEMU `9b6dd661…d3ea`) | LDPlayer 14.0.36.0, dedicated instance `rustemudroid-bench` (4 CPUs, 8 GB, 1600 × 900 at 240 dpi, 240 FPS, VSync off) |
| Who applied the settings | A lab harness started the client (`ui --play`, English) on a disposable lab profile with `--sdk` pointing at the engine. It set the engine environment and `RUSTEMUDROID_PANEL=engine-child`, and named the RTX 4070 Ti SUPER in the client's graphics card preference. Preferences: Host GPU, 90 Hz. | The operator's preference transaction prepares the instance and puts its preferences back afterwards; the operator installed the QA APK | The operator boots Kemu's own runtime, sets Android to 90 Hz and puts the policy back afterwards | The operator backs up the instance's configuration, sets the values above and restores it by hash afterwards |
| Engine | Android Emulator 37.3.10.0 from the same stage folder as the series before (stock `emulator.exe` `7476c5d7…9717`, rebuilt QEMU core `fc990b45…b94f`, gfxstream renderer `7d01cde7…085fe`, hashed after the session) | BlueStacks' own engine | Kemu's own engine (user-mode APIC) | LDPlayer's own engine |
| Android image | Official Android 17 Google Play x86-64 image, package revision 7 | Android 9, API 28 | Android 16, API 36 | Android 14, API 34 |
| Game package | QA build of SuperTuxKart 1.5 (version code 328, x86-64), SHA-256 `dbde91eb1451e5f165cbc09b8d1144d13d35283d5f6752cec52704e3e696ff8e` | The operator's profiling build of that package, `f0ef0810…27de`, which Android lists as debuggable; base `dbde91eb…`. No profiler was requested. | `dbde91eb…` | `dbde91eb…` |
| Measurement source | The game's frame report | The game's frame report | The game's frame report | The game's frame report |

**Engine settings in every RustEmuDroid boot**, as in the series before: `RUSTEMUDROID_QA_WHPX_SYNC_TSC=1`, `RUSTEMUDROID_QA_WHPX_APIC=hv`, `RUSTEMUDROID_QA_VULKAN_CACHED_HOST=1`, `RUSTEMUDROID_QA_VULKAN_CACHED_DEVICE_LOCAL=2`, `RUSTEMUDROID_QA_ASG_SPIN_US=3000`, `RUSTEMUDROID_QA_VCPU_PLACEMENT=sets-high` and `ANDROID_EMULATOR_FEATURES=VulkanNativeSwapchain,-QuickbootFileBacked`. The lab profile holds `hw.gltransport=asg` and the kernel parameters `mitigations=off init_on_alloc=0 transparent_hugepage=always`. The client confirmed each boot that finished in 20.8–23.1 seconds.

## What differs from the series before (November 28, evening)

- **Our client.** The published v0.29.0 executable instead of v0.27.3, with one v0.27.3 boot kept for continuity. The copied-frames arm was not run.
- **The presentation trace.** PresentMon ran in every step of every player. It did not run in the series before.
- **Boots.** Five boots at 1600 × 900 and six maximised for RustEmuDroid (five and four before). Two per peer condition, as before.
- **One session** instead of two, with no other agent's test in between.
- Everything else is as before: the card, the players and their versions, the card settings of the peers and their restore, the engine stage, the game package and its settings, and the power mode.

## What failed

- **Two boots of the client at 1600 × 900 did not finish booting** (`dv0290a-c16-2`, `dv0290a-c16-7`). The harness waits 240 seconds for Android. The engine's log ends after the boot's clock synchronisation and processor identification lines, with no later line, and no lap ran. The cause was not established. The same harness failure appears in earlier lab runs of other builds on this PC. The first was replaced by its retry (`dv0290a-c16-3`), which ran normally.
- **The retry of the second** (`dv0290a-c16-8`) booted in 22.2 seconds and ran its warm-up lap at 519.37, which is not counted. Then the game ended 4 seconds into the first timed lap with a segmentation fault: a null pointer read in the game's own Vulkan renderer (`GE::GEVulkanTextureDescriptor::updateDescriptor`, called from `GEVulkanDriver::renderDrawCalls`). The panel then showed one colour, the harness stopped the step, and the session ended with it. RustEmuDroid at 1600 × 900 therefore has five boots instead of the six planned.
- **BlueStacks, all four steps:** as in the series before, the laps completed and each step then ended with exit status 1. The exit dialog could not be confirmed (`Another HWND covers the Rust client`), and the restore refused to run while the player was open. The operator then ended `hd-player.exe` and ran the restore. The receipts record the frame-rate preference as restored, the QA package as removed and the stock game as preserved, with no leftover process.
- **Not sampled:** the host load during Kemu's laps, the processor frequency during RustEmuDroid's and Kemu's laps, physical scanout and input latency.

## What this record does not show

- Other games, scenes or PCs, or the RTX 5070 Ti.
- The monitors' physical power state, or whether the uncomposed mode is granted the same way with the monitors on.
- A client on a PC whose monitors are all driven by one graphics card, where v0.29.0 changes nothing (see the release notes).
- A client applying the engine settings from its own preferences, or the engine that first-time setup installs.
- The Balanced power mode or an idle desktop; Linux.

## Recalculate the results

Game FPS is `1000 × frames / profiled duration in ms` from each lap's report. The means are arithmetic means of the lap values; pooling frames over durations gives the same figures to one decimal. The data file lists:

- every lap, with its frame count, duration, start and end time, game renderer, host load and the SHA-256 of its game report and per-frame profile;
- every step in order, with its exit status, its retry, the load and the emulator or player processes before it, Windows' screen list before and after it, the windows each player showed and on which monitor, the session's GPU counter samples and the step's presentation trace summary (with the SHA-256 of the trace);
- the card proof of each player, the settings changed and restored, and what failed.

[Data, identities and hashes](windows-rtx4070-v0290-peers.json)

The lap files themselves (game reports, per-frame profiles, window captures, presentation traces, engine and client logs) stay on the test PC and are not published with this record.
