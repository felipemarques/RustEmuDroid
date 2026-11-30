# SuperTuxKart Vulkan Mailbox on the RTX 4070 Ti SUPER: the published v0.33.0 client

On November 30, 2026 between 14:52 and 15:19 (local time, UTC−3), the Windows test PC ran the **published v0.33.0 RustEmuDroid client** alone, alternating a 1600 × 900 panel and a maximised window, three boots each. No other emulator or player ran in this session. It repeats the RustEmuDroid part of [the series of November 29 with v0.29.0](windows-rtx4070-v0290-peers.md) on the same card, with the same game package, replay and panel path.

| Condition | Laps (game FPS) | Mean | Against v0.29.0 on Nov 29 |
|---|---|---:|---:|
| v0.33.0, 1600 × 900 panel | 554.98 · 560.64, 574.81 · 558.56, 571.63 · 571.07 (3 boots, 6 laps) | **565.3** | 514.7 → +9.8% |
| v0.33.0, window maximised | 493.76 · 554.63, 567.02 · 543.29, 492.05 · 529.81 (3 boots, 6 laps) | **530.1** | 503.1 → +5.4% |

Each mean is the mean of the lap values. At 1600 × 900 the laps ranged 554.98–574.81 (sample standard deviation 8.22); maximised 492.05–567.02 (31.33).

**What it does not show.** It has no peers: BlueStacks, Kemu and LDPlayer 14 were not run in this session, so it says nothing new about the comparison with them. The two days also differ in more than the client: the monitors ran at 120 Hz on November 30 and at 100 Hz on November 29, and the corrected Android graphics drivers (on by default since v0.31.0) were on, while the v0.29.0 series ran without them. The gain is therefore not attributable to one change. It is one game, one replay and one PC, with three boots per condition.

## Workload and conditions

SuperTuxKart 1.5's built-in Black Forest replay at High with Vulkan, game VSync off (Mailbox, uncapped), at 1600 × 900 and 100% render scale in Android, four vCPUs, Android's display at 90 Hz. Game FPS is the frame count of the game's own frame report divided by its profiled duration. Each step is one cold boot with one warm-up lap, which is not counted, and two timed laps. Every step turned the Windows Best performance power mode on for itself and put the previous mode back after it.

**The PC.** Ryzen 9 8945HS, GeForce RTX 4070 Ti SUPER connected directly over PCIe and driving the primary 1920 × 1080 monitor (`\\.\DISPLAY1`), the integrated Radeon 780M driving a second 1920 × 1080 monitor above it (`\\.\DISPLAY5`). Windows listed both at **120 Hz** before and after every step (100 Hz on November 29).

**Order.** One session (`duel0330 p330b`) held the benchmark lock for its whole length: 1600 × 900, maximised, 1600 × 900, maximised, 1600 × 900, maximised, 55 seconds apart. Every step exited normally with two timed laps. No emulator or player process was running before or after any step. The whole machine used 0.28–0.35 host cores before each step; other programs used 0.46–0.63 host cores during the timed laps.

**Card.** The client's graphics card preference named the RTX 4070 Ti SUPER. Windows' GPU counters showed the engine's QEMU process at 7.9–17.8% 3D on the RTX 4070 Ti SUPER in every step.

**Presentation trace.** PresentMon traced the presents of all processes for 90 seconds in every step, overlapping the timed laps. In every boot, 98.71–98.85% of the engine's presents (`qemu-system-x86_64.exe`, 90 per second) were *Hardware Composed: Independent Flip* and the rest *Composed: Flip*, as with v0.29.0 (98.7–99.0%). The client's own window presented about 14 times a second as *Composed: Copy with GPU GDI*. The trace ran without elevation, so Windows' compositor was listed as an unknown process and its present rate is not reported.

**The picture in the panel was live.** The harness captured the client window during every lap: 80–96% of the panel's pixels changed between consecutive captures, and the measure of a one-colour panel stayed at or below 1.8%.

## Laps in the order they ran

| Step | Condition | Warm-up (not counted) | Lap 1 | Lap 2 | Other programs (cores) |
|---|---|---:|---:|---:|---|
| `dp330b-c16-1` | 1600 × 900 | 567.67 | 554.98 | 560.64 | 0.50 · 0.46 |
| `dp330b-cmx-1` | maximised | 541.31 | 493.76 | 554.63 | 0.46 · 0.49 |
| `dp330b-c16-2` | 1600 × 900 | 601.40 | 574.81 | 558.56 | 0.47 · 0.63 |
| `dp330b-cmx-2` | maximised | 539.55 | 567.02 | 543.29 | 0.48 · 0.51 |
| `dp330b-c16-3` | 1600 × 900 | 547.04 | 571.63 | 571.07 | 0.47 · 0.47 |
| `dp330b-cmx-3` | maximised | 561.82 | 492.05 | 529.81 | 0.49 · 0.52 |

## Identities

| Item | Value |
|---|---|
| Client | **published v0.33.0**: release asset `RustEmuDroid-v0.33.0-windows-x86_64.zip`, SHA-256 `0c6794eafbc06e8cdab154e05578cdde93d7e533558b2dd66a59d9596156add0` (matches the release's asset digest), executable SHA-256 `da474e71fd0a93f688cdb4e1a80ee88969830ea37d6297a092d26838ea618608`, file version 0.33.0, release commit `69fce92` |
| How it ran | A lab harness (`client_try_ad.py`) started the client (`ui --play`, English) on a disposable lab profile with `--sdk` pointing at the engine stage, with the same engine environment, `RUSTEMUDROID_PANEL=engine-child` and preferences Host GPU, 90 Hz and the RTX 4070 Ti SUPER as graphics card. The preferences did not set the corrected Android graphics drivers, so the client's default (on) applied. |
| Engine, Android image, game | The lab engine stage used for the lab series, the official Android 17 Google Play x86-64 image (through the stage's system-images folder), the QA build of SuperTuxKart 1.5 (version code 328, x86-64). The engine's version line and hashes were not re-read for this record. |
| Measurement source | The game's frame report |

## Recalculate the results

Game FPS is `1000 × frames / profiled duration in ms` from each lap's report; the means are arithmetic means of the lap values. The data file lists every step with its laps, host load, Windows' screen list before and after, GPU counter samples and the present-mode shares of its trace with the SHA-256 of the trace. [Data and hashes](windows-rtx4070-v0330-client.json)

The lap files themselves (game reports, window captures, presentation traces, engine and client logs) stay on the test PC and are not published with this record.
