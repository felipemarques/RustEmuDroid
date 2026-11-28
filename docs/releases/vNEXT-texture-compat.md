# RustEmuDroid vNEXT (draft): Vulkan games with compressed textures reach their menu

On Windows, a Vulkan game that ended the whole engine about 20 seconds after it started now reaches its title menu. Two requests that such games make are now handled by a small compatibility layer that the client places between the engine and the Vulkan loader. The engine, the Android images and existing profiles are unchanged.

**What was reported.** A Vulkan game for ARM64 devices ended the engine process 20 to 26 seconds after it was launched, on the stock engine 37.3.10 and on the cache engine, with either graphics card of the test PC and in every panel mode. The engine stopped with an integer division by zero inside the graphics driver.

**What was wrong.** Two separate problems, the second hidden behind the first.

1. **Compressed textures.** Android games ship textures in compressed formats that desktop graphics cards usually cannot sample. The engine decodes those textures itself. But when a game asks how much memory an image in such a format needs, the engine first passes the original description to the graphics driver and only afterwards replaces the answer with the one for its decoded copy. The driver of the test PC divides by zero on that description, and the engine ends. The game asked about such an image (a 6×6 block format) while loading.
2. **Pipelines asked to return early.** With the engine kept alive, the game itself stopped 24 seconds after launch with its own check failing (`PSO->VulkanPipeline == 0`) and went back to Home. A game may ask for a pipeline only if it can be made without compiling shaders; the driver then answers "compile required" and makes no pipeline. Android's Vulkan driver in the system image still hands the game a pipeline handle for that answer, so the game finds a pipeline where it expects none.

No switch of the stock engine avoids the first problem: the engine always offers those formats to Android, whatever `-feature`, `advancedFeatures.ini` or the environment says. The `VulkanAstcLdrEmulation` feature can be turned off, and the engine logs it as off, but the game still ends the engine at the same place in the driver. The boot parameter that hides one compressed format from Android only concerns OpenGL ES, and the stock engine already sets it.

**What changes.** The stock engine reads `ANDROID_EMU_VK_LOADER_PATH`, the file it loads as the Vulkan loader. On Windows the client now points it at a small library of its own, built from `native/windows/vulkan_guard.c` and embedded in `rustemudroid.exe`. The library passes every call on to the engine's real Vulkan loader, except:

- **The memory question about a compressed image the card cannot sample:** the driver is asked about an uncompressed image of the same size instead. The engine discards the driver's answer for these formats anyway and uses the one for its decoded copy, so what Android sees does not change.
- **A pipeline requested only if no compilation is needed:** the request is dropped, so the pipeline is always compiled and the game gets a real one at the first request. The game may take a little longer over such a pipeline; it no longer stops.

Details:

- It applies on Windows, to the stock engine and the engines built from it, in every GPU mode. It is not used with another runtime, or when `ANDROID_EMU_VK_LOADER_PATH` is already set in the client's environment (that value is passed on unchanged).
- The library is written to the `lib` folder of the Android profile, under a name that carries a hash of its contents. Libraries of other client versions that no boot used for 30 days are removed from there.
- A library that cannot be written never stops the boot: **Technical details** say why, in the three languages.
- `RUSTEMUDROID_VULKAN_GUARD=0` in the client's environment starts the engine without the layer, as before.
- The engine log shows one line, beginning with `vulkan guard:`, for each compressed format answered and the first pipeline compiled instead.

**Where it was verified.** On the Windows test PC (disposable Android 17 profile, the graphics card whose monitor is the main one, Settings panel), installing the game afresh for each run and watching it for up to 240 seconds:

| Run | Engine | Layer | Engine process | Game |
|---|---|---|---|---|
| Before | stock 37.3.10 | none | ended after 18 s (division by zero in the driver) | — |
| `-VulkanAstcLdrEmulation` through `ANDROID_EMULATOR_FEATURES` | stock | none | ended after 23 s, same place | — |
| Texture part only (library given by hand) | stock | memory question | stayed up | stopped after 24 s on its own pipeline check, back to Home |
| Both parts (library given by hand) | stock | both | stayed up | title menu |
| Through this client, 1 | stock | both | stayed up | title menu, then its first level |
| Through this client, 2 | stock | both | stayed up | title menu |
| Through this client, 3 | cache 37.3.10 | both | stayed up | title menu |

Textures, text and the menu looked right in every screenshot. The engine log showed `vulkan guard:` lines for the 6×6 block format (sRGB and linear) and for the first pipeline compiled instead.

A Vulkan racing game that needs neither change (the project's QA replay, Vulkan Mailbox in the game, two replays per run) ran at the same frame rate with and without the layer: 59.97 and 63.32 FPS with it, 60.87 and 63.18 FPS without (`RUSTEMUDROID_VULKAN_GUARD=0`). Its engine log had no `vulkan guard:` line, so nothing was changed for it. The Home screen showed normally in every run.

**Not verified.** An uncapped frame-rate comparison: on this profile the replay ran at about 60 FPS either way, so a cost below that pace would not show (the layer only adds work when a game makes one of the two requests). A card that can sample these compressed formats (the layer then passes the question on unchanged). A client started without administrator rights (the test client ran with them; the engine loads the file the same way). The Linux client is not changed.

**Tests.** The offline tests cover when the layer applies (Windows, the stock engine, no loader of the user's own, the switch), the engine getting the installed library, a profile folder that cannot be written, a build without the library (in the three languages), reusing the installed file and removing old leftovers.

**Checks.** `cargo fmt --check` clean; `cargo test --locked --release --features ui`: 366 passed, 0 failed, 32 ignored; `cargo build --locked --release --features ui` without warnings. The runs through the client above used a build of the same sources before two last edits (comments and the build script's way of passing the compiler's environment); the library source is the same.
