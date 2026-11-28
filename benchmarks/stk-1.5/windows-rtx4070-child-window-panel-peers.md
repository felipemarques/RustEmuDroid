# SuperTuxKart Vulkan Mailbox on the RTX 4070 Ti SUPER: the published v0.27.3, BlueStacks, Kemu and LDPlayer 14, alternated

On November 28, 2026 between 18:43 and 20:36 (local time, UTC−3), the Windows test PC alternated the **published v0.27.3 RustEmuDroid client**, BlueStacks 5 Pie64, Kemu 0.7.1 and LDPlayer 14, every one of them rendering on the **GeForce RTX 4070 Ti SUPER**. That card is connected directly over PCIe and drives the primary monitor. The client showed the engine's own render surface in a child window of the panel, its Windows default, at a 1600 × 900 panel and with the window maximised; its copied-frames path ran as a reference. Only the Windows Best performance power mode was measured. This repeats [the session of the same morning on the RTX 5070 Ti](windows-rtx-child-window-panel-peers.md) (`final2`) on the other card.

| Player and condition | Laps (game FPS) | Mean |
|---|---|---:|
| RustEmuDroid v0.27.3, 1600 × 900 panel | 373.43 · 405.07, 399.30 · 384.23, 383.86 · 375.02, 371.04 · 377.87, 391.63 · 384.82 (5 boots, 10 laps) | **384.6** |
| RustEmuDroid v0.27.3, window maximised | 380.36 · 353.08, 379.41 · 379.02, 365.53 · 364.73, 493.90 · 515.11 (4 boots, 8 laps) | **403.9** |
| BlueStacks 5 Pie64 · Android 9, window as the player opens it | 406.69 · 365.75, 398.27 · 392.80 (2 boots, 4 laps) | 390.9 |
| BlueStacks 5 Pie64, window maximised | 381.32 · 406.01, 372.19 · 400.97 (2 boots, 4 laps) | 390.1 |
| Kemu 0.7.1 · Android 16, window as the player opens it | 366.43 · 372.43, 388.83 · 382.24 (2 boots, 4 laps) | 377.5 |
| Kemu 0.7.1, window maximised | 377.29 · 343.73, 393.09 · 367.25 (2 boots, 4 laps) | 370.3 |
| LDPlayer 14 · Android 14, window as the player opens it | 307.22 · 308.51, 299.07 · 312.33 (2 boots, 4 laps) | 306.8 |
| LDPlayer 14, window maximised | 310.19 · 305.79, 312.28 · 315.61 (2 boots, 4 laps) | 311.0 |
| RustEmuDroid v0.27.3, frames copied (shared memory), 1600 × 900 panel | 397.52 · 391.91, 385.91 · 334.31 (2 boots, 4 laps) | 377.4 |

Each mean is the mean of the lap values. The maximised mean of RustEmuDroid includes one boot whose two laps (493.90 and 515.11) ran while the desktop compositor did no GPU work ([below](#one-maximised-boot-ran-without-the-compositor)); without that boot it is **370.4** (6 laps).

**What this series shows.** On this card the RustEmuDroid client no longer leads:

- **At 1600 × 900 it is level with BlueStacks:** 384.6 against 390.9, 1.6% less, and the laps overlap: BlueStacks' four laps span 365.75–406.69, the client's ten span 371.04–405.07.
- **With both windows maximised it is behind BlueStacks:** 370.4 against 390.1 (5.1% less) in its three ordinary boots. Only the boot without composition, 493.90 and 515.11, measured above BlueStacks.
- It measured 1.9% more than Kemu at 1600 × 900 (and 0.0% maximised, without that boot: 370.4 against 370.3), and 25.4% more than LDPlayer 14 (19.1% maximised).
- **Copied frames measured above the child-window panel in their first boot:** 397.52 and 391.91, against the panel's mean of 384.6. Their second boot measured 385.91 and 334.31, and over both boots copied frames averaged 377.4, 1.9% under the panel.
- Compared with `final2`, the client lost about 60 FPS at 1600 × 900 (443.7 then, on the RTX 5070 Ti), while BlueStacks gained (364.9 then), Kemu gained (331.1 then) and LDPlayer 14 stayed level (302.1 then).

**What it does not show.** It is one game, one replay and one PC, with two boots per peer condition. Why the child-window panel is slower than the copied frames in some boots on this card, and why one boot ran without composition, were not established here.

## Workload and conditions

Every player ran SuperTuxKart 1.5's built-in Black Forest replay at High with Vulkan, 1600 × 900 and 100% render scale in Android, four vCPUs in RustEmuDroid, BlueStacks and LDPlayer, one guest at a time, as in `final2`. The game's VSync setting was off and `max_fps=90` was written, which the built-in benchmark does not apply. Every replay of every player logged `VkPresentModeKHR: 1` (Mailbox). All 21 graphics fields were the same in every lap and are listed in the data file. Game FPS is the frame count of the game's own frame report divided by its profiled duration, about 38.1 seconds per lap. Each step is one cold boot with one warm-up lap, which is not counted, and two timed laps. Android's display ran at 90 Hz in RustEmuDroid, BlueStacks and Kemu, and at 240 Hz in LDPlayer, as LDPlayer sets it.

**The PC.** Ryzen 9 8945HS, NVIDIA driver 610.88. Three graphics adapters: the RTX 4070 Ti SUPER, which drives the primary 1920 × 1080 monitor; the integrated Radeon 780M, which drives a second monitor above it; and an RTX 5070 Ti with no monitor, which no player used.

**Order.** The session driver held the benchmark lock for the whole session, with nothing else under test on the PC:

| Session | Steps |
|---|---|
| `r4070a`, cycle 1, 18:43–19:29 | BlueStacks, client 1600 × 900, Kemu, client maximised, LDPlayer 14 (refused at start, and its retry; below), copied frames, BlueStacks maximised, client 1600 × 900, Kemu maximised, client maximised, LDPlayer 14 maximised |
| `r4070a`, cycle 2, 19:29–20:20 | Kemu, client maximised, LDPlayer 14, client 1600 × 900, BlueStacks, copied frames, Kemu maximised, client 1600 × 900, LDPlayer 14 maximised, client maximised, BlueStacks maximised |
| `r4070b`, 20:27–20:36 | LDPlayer 14 (in place of the refused boot), client 1600 × 900 |

Between the two sessions another agent's test used the lock for about six minutes.

**The owner's everyday Android VM was closed** for the whole session. In `final2` the BlueStacks and Kemu operators closed it for their timed boot and reopened it afterwards. Here they ran with a stand-in that only checked, at each of those points, that no emulator VM process was running. None ever was, and nothing was opened. For the Kemu operator, an operator helper was replaced by a stub that only skips the owner-emulator check. The owner's LDPlayer 14 instance was not running.

**Power mode.** The overlay before the session was Balanced. Every step turned Best performance (`ded574b5-45a0-4f42-8737-46345c09c238`) on for itself and put Balanced back after it. During BlueStacks' timed laps the first eight logical processors averaged 102.1–104.2% of nominal frequency.

| Background load | Host cores |
|---|---:|
| Whole machine before each step | 0.43–0.96 |
| Other programs during RustEmuDroid's timed laps | 0.80–1.27 |
| Other programs during BlueStacks' timed laps | 1.06–1.23 |
| Other programs during LDPlayer's timed laps | 1.25–1.38 |
| Other programs during Kemu's timed laps | not sampled by its operator |

**Window sizes.** Every player window was on the RTX 4070 Ti SUPER's monitor in every sample.

| Player and condition | Window | Picture |
|---|---|---|
| Client, 1600 × 900 | 1646 × 1000, sized by the harness | the engine's surface at 1600 × 900 in the panel |
| Client, maximised | maximised, 1936 × 1048 | the engine's surface at 1762 × 992 |
| Copied frames, 1600 × 900 | 1640 × 995, sized by the harness | 1600 × 900 frames copied and drawn by the panel (79.5–83.5 per second) |
| BlueStacks | 1634 × 934 at first, 1921 × 934 for the rest of the step | Android's display 1600 × 900 |
| BlueStacks, maximised | maximised at 1920 × 1032 at first, then a 2236 × 1032 window not reported as maximised | as above |
| Kemu | 1334 × 762 (Kemu's viewport record: a 1280 × 720 picture) | Android's display 1600 × 900 |
| Kemu, maximised | maximised, 1920 × 1032 in Kemu's own viewport record before and after the laps | as above |
| LDPlayer 14 | 1648 × 943 | a 1600 × 900 render window |
| LDPlayer 14, maximised | maximised, 1936 × 1048, by its operator | |

## Which card each player used

Each player was put on the RTX 4070 Ti SUPER the way it chooses its card, and each one was then checked in its own logs and in Windows' GPU counters, which the session sampled twice per step:

| Player | How it chooses the card | Set for the session | Proof, in every boot |
|---|---|---|---|
| RustEmuDroid | the client's graphics card preference, passed to the engine as `ANDROID_EMU_VK_SELECT_GPU`; its automatic choice is the RTX 5070 Ti on this PC | `NVIDIA GeForce RTX 4070 Ti SUPER` in the step's disposable client state | engine log `Selecting Vulkan device: NVIDIA GeForce RTX 4070 Ti SUPER, Version: 1.4.341`; the game reported `Goldfish GFXStream (NVIDIA GeForce RTX 4070 Ti SUPER)`; GPU counters: the engine's QEMU process 4.0–17.1% 3D on the RTX 4070 Ti SUPER (and 1.7–1.8% on the Radeon 780M in the child-window boots) |
| BlueStacks | no card choice in the player; the Windows graphics preference of `HD-Player.exe` and `HD-GLCheck.exe` was High performance, which puts the RTX 5070 Ti first here | Windows graphics preference "Let Windows decide" | player log `GL_RENDERER = NVIDIA GeForce RTX 4070 Ti SUPER/PCIe/SSE2`; the game reported `NVIDIA GeForce RTX 4070 Ti SUPER`; GPU counters: `HD-Player.exe` on the RTX 4070 Ti SUPER |
| Kemu | its engine takes the Vulkan card named in `ANDROID_EMU_VK_SELECT_GPU`, which its operator sets when it starts Kemu | `NVIDIA GeForce RTX 4070 Ti SUPER` (it was the RTX 5070 Ti) | Kemu's engine log `Selecting Vulkan device: NVIDIA GeForce RTX 4070 Ti SUPER, Version: 1.4.341`; the game reports `Adreno (TM) 830`, the name Kemu presents to Android; GPU counters: Kemu's QEMU process 14.2–15.4% 3D on the RTX 4070 Ti SUPER |
| LDPlayer 14 | no card or renderer choice in the player; Windows graphics preference of its VM process `Ld9BoxHeadless.exe` and player `dnplayer.exe`, High performance before | "Let Windows decide" | GPU counters during every timed lap: the VM process on the RTX 4070 Ti SUPER (3D 17.7–19.2%); the game reports `Adreno (TM) 750` |

"Let Windows decide" was chosen after checking the adapter order a probe program sees under each Windows preference. With "Let Windows decide" or no preference, the order is RTX 4070 Ti SUPER first for Direct3D and Vulkan, because it is the primary display's adapter. With High performance the RTX 5070 Ti comes first, and with Power saving the Radeon 780M. The NVIDIA control panel's global "OpenGL rendering GPU" was already the RTX 4070 Ti SUPER (set by the owner that day) and was not changed.

**Settings changed for the session and restored afterwards**, with the before values backed up first and verified after:

| Setting | Before and after | During the session |
|---|---|---|
| `HKCU\Software\Microsoft\DirectX\UserGpuPreferences`: `HD-Player.exe`, `HD-GLCheck.exe` (BlueStacks), `Ld9BoxHeadless.exe`, `C:\LDPlayer\LDPlayer14\dnplayer.exe` | `GpuPreference=2;` (High performance) | `GpuPreference=0;` (Let Windows decide) |
| `bluestacks.conf`, `bst.instance.Pie64_1.gl_win_screen` (the monitor the instance opens on) | `\\.\DISPLAY9` (the Radeon's monitor) | `\\.\DISPLAY1` (the RTX 4070 Ti SUPER's) |

## Laps in the order they ran

| Start | Player and condition | Run · lap | Game frames | Game FPS | Other programs (cores) | Card in Windows' GPU counters |
|---|---|---|---:|---:|---:|---|
| 18:45 | BlueStacks | `stk-blue-profile-dr4070a1` · 1 | 15,505 | 406.69 | 1.17 | RTX 4070 Ti SUPER |
| 18:46 | BlueStacks | `stk-blue-profile-dr4070a1` · 2 | 13,944 | 365.75 | 1.18 | RTX 4070 Ti SUPER |
| 18:49 | v0.27.3, 1600 × 900 | `dr4070a-c16-1` · 1 | 14,238 | 373.43 | 0.97 | RTX 4070 Ti SUPER |
| 18:50 | v0.27.3, 1600 × 900 | `dr4070a-c16-1` · 2 | 15,442 | 405.07 | 1.12 | RTX 4070 Ti SUPER |
| 18:53 | Kemu | `stk-mailbox-rtx-kemu-r4070a1` · 1 | 13,971 | 366.43 | not sampled | RTX 4070 Ti SUPER |
| 18:54 | Kemu | `stk-mailbox-rtx-kemu-r4070a1` · 2 | 14,200 | 372.43 | not sampled | RTX 4070 Ti SUPER |
| 18:57 | v0.27.3, maximised | `dr4070a-cmx-1` · 1 | 14,501 | 380.36 | 1.19 | RTX 4070 Ti SUPER |
| 18:58 | v0.27.3, maximised | `dr4070a-cmx-1` · 2 | 13,461 | 353.08 | 1.15 | RTX 4070 Ti SUPER |
| 19:05 | v0.27.3 copied frames, 1600 × 900 | `dr4070a-s16-1` · 1 | 15,156 | 397.52 | 0.90 | RTX 4070 Ti SUPER |
| 19:06 | v0.27.3 copied frames, 1600 × 900 | `dr4070a-s16-1` · 2 | 14,942 | 391.91 | 0.99 | RTX 4070 Ti SUPER |
| 19:09 | BlueStacks, maximised | `stk-blue-profile-dr4070am1` · 1 | 14,538 | 381.32 | 1.13 | RTX 4070 Ti SUPER |
| 19:10 | BlueStacks, maximised | `stk-blue-profile-dr4070am1` · 2 | 15,479 | 406.01 | 1.21 | RTX 4070 Ti SUPER |
| 19:13 | v0.27.3, 1600 × 900 | `dr4070a-c16-2` · 1 | 15,225 | 399.30 | 1.15 | RTX 4070 Ti SUPER |
| 19:14 | v0.27.3, 1600 × 900 | `dr4070a-c16-2` · 2 | 14,650 | 384.23 | 1.15 | RTX 4070 Ti SUPER |
| 19:18 | Kemu, maximised | `stk-mailbox-rtx-kemu-r4070am1` · 1 | 14,384 | 377.29 | not sampled | RTX 4070 Ti SUPER |
| 19:18 | Kemu, maximised | `stk-mailbox-rtx-kemu-r4070am1` · 2 | 13,105 | 343.73 | not sampled | RTX 4070 Ti SUPER |
| 19:22 | v0.27.3, maximised | `dr4070a-cmx-2` · 1 | 14,466 | 379.41 | 1.11 | RTX 4070 Ti SUPER |
| 19:23 | v0.27.3, maximised | `dr4070a-cmx-2` · 2 | 14,450 | 379.02 | 1.27 | RTX 4070 Ti SUPER |
| 19:27 | LDPlayer 14, maximised | `stk-ld14-dr4070am1` · 1 | 11,826 | 310.19 | 1.38 | RTX 4070 Ti SUPER |
| 19:28 | LDPlayer 14, maximised | `stk-ld14-dr4070am1` · 2 | 11,659 | 305.79 | 1.25 | RTX 4070 Ti SUPER |
| 19:31 | Kemu | `stk-mailbox-rtx-kemu-r4070a2` · 1 | 14,824 | 388.83 | not sampled | RTX 4070 Ti SUPER |
| 19:32 | Kemu | `stk-mailbox-rtx-kemu-r4070a2` · 2 | 14,574 | 382.24 | not sampled | RTX 4070 Ti SUPER |
| 19:35 | v0.27.3, maximised | `dr4070a-cmx-3` · 1 | 13,937 | 365.53 | 1.18 | RTX 4070 Ti SUPER |
| 19:36 | v0.27.3, maximised | `dr4070a-cmx-3` · 2 | 13,906 | 364.73 | 1.12 | RTX 4070 Ti SUPER |
| 19:40 | LDPlayer 14 | `stk-ld14-dr4070a3` · 1 | 11,712 | 307.22 | 1.30 | RTX 4070 Ti SUPER |
| 19:41 | LDPlayer 14 | `stk-ld14-dr4070a3` · 2 | 11,763 | 308.51 | 1.33 | RTX 4070 Ti SUPER |
| 19:45 | v0.27.3, 1600 × 900 | `dr4070a-c16-3` · 1 | 14,635 | 383.86 | 1.06 | RTX 4070 Ti SUPER |
| 19:46 | v0.27.3, 1600 × 900 | `dr4070a-c16-3` · 2 | 14,298 | 375.02 | 1.16 | RTX 4070 Ti SUPER |
| 19:49 | BlueStacks | `stk-blue-profile-dr4070a2` · 1 | 15,184 | 398.27 | 1.06 | RTX 4070 Ti SUPER |
| 19:50 | BlueStacks | `stk-blue-profile-dr4070a2` · 2 | 14,975 | 392.80 | 1.07 | RTX 4070 Ti SUPER |
| 19:53 | v0.27.3 copied frames, 1600 × 900 | `dr4070a-s16-2` · 1 | 14,714 | 385.91 | 0.96 | RTX 4070 Ti SUPER |
| 19:54 | v0.27.3 copied frames, 1600 × 900 | `dr4070a-s16-2` · 2 | 12,746 | 334.31 | 0.98 | RTX 4070 Ti SUPER |
| 20:00 | Kemu, maximised | `stk-mailbox-rtx-kemu-r4070am2` · 1 | 14,987 | 393.09 | not sampled | RTX 4070 Ti SUPER |
| 20:01 | Kemu, maximised | `stk-mailbox-rtx-kemu-r4070am2` · 2 | 14,002 | 367.25 | not sampled | RTX 4070 Ti SUPER |
| 20:04 | v0.27.3, 1600 × 900 | `dr4070a-c16-4` · 1 | 14,146 | 371.04 | 1.09 | RTX 4070 Ti SUPER |
| 20:05 | v0.27.3, 1600 × 900 | `dr4070a-c16-4` · 2 | 14,407 | 377.87 | 0.98 | RTX 4070 Ti SUPER |
| 20:09 | LDPlayer 14, maximised | `stk-ld14-dr4070am2` · 1 | 11,906 | 312.28 | 1.26 | RTX 4070 Ti SUPER |
| 20:10 | LDPlayer 14, maximised | `stk-ld14-dr4070am2` · 2 | 12,032 | 315.61 | 1.29 | RTX 4070 Ti SUPER |
| 20:14 | v0.27.3, maximised | `dr4070a-cmx-4` · 1 | 18,830 | 493.90 | 0.80 | RTX 4070 Ti SUPER |
| 20:15 | v0.27.3, maximised | `dr4070a-cmx-4` · 2 | 19,638 | 515.11 | 0.81 | RTX 4070 Ti SUPER |
| 20:18 | BlueStacks, maximised | `stk-blue-profile-dr4070am2` · 1 | 14,191 | 372.19 | 1.23 | RTX 4070 Ti SUPER |
| 20:19 | BlueStacks, maximised | `stk-blue-profile-dr4070am2` · 2 | 15,286 | 400.97 | 1.09 | RTX 4070 Ti SUPER |
| 20:30 | LDPlayer 14 | `stk-ld14-dr4070b1` · 1 | 11,402 | 299.07 | 1.29 | RTX 4070 Ti SUPER |
| 20:30 | LDPlayer 14 | `stk-ld14-dr4070b1` · 2 | 11,908 | 312.33 | 1.31 | RTX 4070 Ti SUPER |
| 20:34 | v0.27.3, 1600 × 900 | `dr4070b-c16-1` · 1 | 14,932 | 391.63 | 1.07 | RTX 4070 Ti SUPER |
| 20:35 | v0.27.3, 1600 × 900 | `dr4070b-c16-1` · 2 | 14,672 | 384.82 | 1.11 | RTX 4070 Ti SUPER |

| Player and condition | Boots | Laps | Mean | Lowest | Highest | Sample standard deviation |
|---|---:|---:|---:|---:|---:|---:|
| v0.27.3, 1600 × 900 | 5 | 10 | 384.63 | 371.04 | 405.07 | 11.21 |
| v0.27.3, maximised | 4 | 8 | 403.89 | 353.08 | 515.11 | 63.05 |
| BlueStacks | 2 | 4 | 390.88 | 365.75 | 406.69 | 17.70 |
| BlueStacks, maximised | 2 | 4 | 390.12 | 372.19 | 406.01 | 16.01 |
| Kemu | 2 | 4 | 377.48 | 366.43 | 388.83 | 9.98 |
| Kemu, maximised | 2 | 4 | 370.34 | 343.73 | 393.09 | 20.68 |
| LDPlayer 14 | 2 | 4 | 306.78 | 299.07 | 312.33 | 5.58 |
| LDPlayer 14, maximised | 2 | 4 | 310.97 | 305.79 | 315.61 | 4.11 |
| v0.27.3 copied frames, 1600 × 900 | 2 | 4 | 377.41 | 334.31 | 397.52 | 29.12 |

### The picture in the panel was live

The harness captured the client window six times during every lap and compared consecutive captures. In every timed lap of the client, 76–96% of the panel's pixels changed from one capture to the next, and the harness's measure of a panel filled with one colour stayed at or below 0.6%: the panel showed the moving race. Every child-window step reported `Panel: the engine's render surface, inside the client's window; the engine presents straight to the screen and no frame is copied.`

### One maximised boot ran without the compositor

The fourth maximised boot (`dr4070a-cmx-4`, 20:14–20:15) measured 493.90 and 515.11, 25–30% above every other lap of the session. Its window was maximised, its engine surface was 1762 × 992 and its panel captures were live, as in the other three maximised boots. The difference shows in the session's GPU counters. In every other child-window step of the client, `dwm.exe` (the desktop compositor) worked 6–11% on the RTX 4070 Ti SUPER. (In the copied-frames steps the samples show the client's own drawing instead, 5.2–6.1% 3D, and no `dwm.exe` work.) In this boot it did no GPU work at all, and only the engine did. The likely reading is that Windows showed the engine's surface without composing it, by direct or independent flip. The session neither caused nor controlled this, and it was not repeated. The laps are kept in the record, and the means are given with and without them.

## Identities

| Item | RustEmuDroid | BlueStacks | Kemu | LDPlayer 14 |
|---|---|---|---|---|
| Client or player | **published v0.27.3**: release asset `RustEmuDroid-v0.27.3-windows-x86_64.zip`, SHA-256 `60d75cf0450510569c307c0e3e1e3112f7f40888f2beff62bf7ede53acb3a9a0` (the release's asset digest; the release has no separate checksum file), executable SHA-256 `74d1ebabbb053732a8f8874f422d57cc066d2032afedffbff80c7f657a0d69dd`, version string 0.27.3, release commit `2c2f62d` | BlueStacks 5 player 5.22.166.1003, lab instance `Pie64_1` | Kemu v0.7.1 (`Kemu.exe` `e5052772…978a`, QEMU `9b6dd661…d3ea`) | LDPlayer 14.0.36.0, dedicated instance `rustemudroid-bench` (4 CPUs, 8 GB, 1600 × 900 at 240 dpi, 240 FPS, VSync off) |
| Who applied the settings | A lab harness started the client (`ui --play`, English) on a disposable lab profile with `--sdk` pointing at the engine, set the engine environment and the panel path (`RUSTEMUDROID_PANEL=engine-child` for the child-window arms, `frames` for copied frames), and named the RTX 4070 Ti SUPER in the client's graphics card preference. Preferences: Host GPU, 90 Hz. | The operator's preference transaction prepares the instance and puts its preferences back afterwards; the operator installed the QA APK | The operator boots Kemu's own runtime, sets Android to 90 Hz and puts the policy back afterwards | The operator backs up the instance's configuration, sets the values above and restores it by hash afterwards |
| Engine | Android Emulator 37.3.10.0 from the same stage folder as `final2` (stock `emulator.exe` `7476c5d7…9717`, rebuilt QEMU core `fc990b45…b94f`, gfxstream renderer `7d01cde7…085fe`, hashed after the session) | BlueStacks' own engine | Kemu's own engine (user-mode APIC) | LDPlayer's own engine |
| Android image | Official Android 17 Google Play x86-64 image, package revision 7 | Android 9, API 28 | Android 16, API 36 | Android 14, API 34 |
| Game package | QA build of SuperTuxKart 1.5 (version code 328, x86-64), SHA-256 `dbde91eb1451e5f165cbc09b8d1144d13d35283d5f6752cec52704e3e696ff8e` | The operator's profiling build of that package, `f0ef0810…27de`, which Android lists as debuggable; base `dbde91eb…`. No profiler was requested. | `dbde91eb…` | `dbde91eb…` |
| Measurement source | The game's frame report | The game's frame report | The game's frame report | The game's frame report |

**Engine settings in every RustEmuDroid boot**, as in `final2`: `RUSTEMUDROID_QA_WHPX_SYNC_TSC=1`, `RUSTEMUDROID_QA_WHPX_APIC=hv`, `RUSTEMUDROID_QA_VULKAN_CACHED_HOST=1`, `RUSTEMUDROID_QA_VULKAN_CACHED_DEVICE_LOCAL=2`, `RUSTEMUDROID_QA_ASG_SPIN_US=3000`, `RUSTEMUDROID_QA_VCPU_PLACEMENT=sets-high` and `ANDROID_EMULATOR_FEATURES=VulkanNativeSwapchain,-QuickbootFileBacked`. The lab profile holds `hw.gltransport=asg` and the kernel parameters `mitigations=off init_on_alloc=0 transparent_hugepage=always`. The client confirmed each boot in 21.0–22.7 seconds.

## What differs from the RTX 5070 Ti duel (`final2`)

- **The card.** `final2` used the RTX 5070 Ti, an external GPU over Thunderbolt 3, which is now out of the measurements. This session used the RTX 4070 Ti SUPER, on direct PCIe.
- **The monitors.** The RTX 4070 Ti SUPER drives the primary 1920 × 1080 monitor, the Radeon 780M a second monitor above it, and the RTX 5070 Ti stayed connected with no monitor.
- **The driver's OpenGL card.** The NVIDIA control panel's global "OpenGL rendering GPU" was set to the RTX 4070 Ti SUPER by the owner that day, before the session.
- **Our client.** The published v0.27.3 executable instead of the v0.26.0 release candidate. Its graphics card preference names the RTX 4070 Ti SUPER. The reference arm is v0.27.3's own copied-frames path instead of the v0.25.0 build.
- **The peers' cards.** BlueStacks' and LDPlayer's per-app Windows graphics preference went from High performance (`GpuPreference=2`) to Let Windows decide (`GpuPreference=0`) for the session, and Kemu's operator now names the RTX 4070 Ti SUPER. BlueStacks' instance opened on the RTX 4070 Ti SUPER's monitor (all restored afterwards).
- **The owner's VMs.** The owner's everyday emulator stayed closed, with no close or reopen around the BlueStacks and Kemu steps, and the owner's LDPlayer instance was not running.
- **Kemu maximised.** Kemu was really maximised in its maximised steps: the session's window watcher now follows Kemu's QEMU process, which owns its window. In `final2` it never was.
- **Boots.** Two boots per peer condition (one for BlueStacks and Kemu in `final2`), and four or five per RustEmuDroid condition.

## What failed

- **LDPlayer 14's first boot and its retry** (`stk-ld14-dr4070a1`, `stk-ld14-dr4070a2`) refused before booting. LDPlayer's NAT network for the instance was not defined, because with no player running LDPlayer's virtual machine service had no settings file, and the operator's preparation required the network. Its configuration was restored by hash. The operator was then changed to leave the network to LDPlayer when it is not defined, since LDPlayer defines it when it starts the VM. Every later LDPlayer boot ran, and the lost boot was replaced in session `r4070b`.
- **BlueStacks, all four steps:** as in `final2`, the laps completed and each step then ended with exit status 1. The exit dialog could not be confirmed (`Another HWND covers the Rust client`), and the restore refused to run while the player was open. The operator then ended `hd-player.exe` and ran the restore. The receipts record the frame-rate preference as restored, the QA package as removed and the stock game as preserved, with no leftover process.
- **Copied frames, second boot** (`dr4070a-s16-2`): its second lap (334.31) is the slowest RustEmuDroid lap of the session. Afterwards the client did not close on request within 90 seconds, and the harness ended its process tree. Nothing in the owner's installation changed.
- **Not sampled:** the host load during Kemu's laps, the processor frequency during RustEmuDroid's and Kemu's laps, Android presentations in RustEmuDroid, BlueStacks and LDPlayer, physical scanout and input latency.

## What this record does not show

- Other games, scenes or PCs, or the RTX 5070 Ti (see `final2`).
- Why the child-window panel measured below the copied frames in some boots on this card, why the client fell from 443.7 on the RTX 5070 Ti to 384.6 here while BlueStacks rose, or what made one boot run without composition.
- A client applying the engine settings from its own preferences, or the engine that first-time setup installs.
- The Balanced power mode or an idle desktop; Linux.

## Recalculate the results

Game FPS is `1000 × frames / profiled duration in ms` from each lap's report. The means are arithmetic means of the lap values; pooling frames over durations gives the same figures to one decimal. The data file lists:

- every lap, with its frame count, duration, start and end time, game renderer, host load and the SHA-256 of its game report and per-frame profile;
- every step in order, with its exit status, its retry, the load and the emulator or player processes before it, the windows each player showed and on which monitor, and the session's GPU counter samples;
- the card proof of each player, and the settings changed and restored.

[Data, identities and hashes](windows-rtx4070-child-window-panel-peers.json)

The lap files themselves (game reports, per-frame profiles, window captures, engine and client logs) stay on the test PC and are not published with this record.
