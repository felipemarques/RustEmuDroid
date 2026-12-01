# ASTC textures in 2D arrays decoded inside Android

This release adds a fourth corrected library to the Android graphics drivers that v0.31.0 places in profiles with the Android 17 x86-64 image: Android's OpenGL ES 2/3 entry library. Games that keep ASTC-compressed textures in 2D array textures showed them black with Android's own OpenGL ES driver; a shooter (`com.netease.newspike`) drew the ground of its maps black. With the correction they are drawn. The engine, the system partition, the game profile table and the client's settings are unchanged.

## What was wrong

The engine's OpenGL ES translator turns ASTC data into RGBA8 for 2D textures, because the host's graphics card has no ASTC. It does not do that for uploads into 2D array textures (`glCompressedTexImage3D`, `glCompressedTexSubImage3D`): the data reaches the host driver unchanged, and the texture samples as black. A test app on the guest showed it for every way of uploading:

| ASTC 4x4, 8x8 and 8x8 sRGB, 60×44, 3 layers | Android's own driver, before | Android's own driver, corrected | ANGLE (Vulkan), before and after |
|---|---|---|---|
| 2D array, one `glCompressedTexImage3D` | black (0,0,0,255) | every texel equal to the encoder's own decoding (sRGB within 1 step) | within 1 step |
| 2D array, `glTexStorage3D` + `glCompressedTexSubImage3D` (all layers, per layer, a block rectangle, an edge block) | black | same as above | within 1 step |
| 2D array from a pixel unpack buffer, at an offset | black | same as above | within 1 step |
| Unpack parameters set by the app (alignment 8, row length 7, skip 3) | kept | kept, and the upload is unaffected | kept |
| Wrong data size | `GL_INVALID_VALUE` | `GL_INVALID_VALUE` | `GL_INVALID_VALUE` |
| 2D texture (decoded by the engine) | correct | correct | correct |

Games on ANGLE were not affected: ANGLE draws through Vulkan, whose ASTC images the engine decodes for arrays too. That is why the shooter is on ANGLE in the built-in table since v0.32.0.

## What changed

- **The corrected entry library.** For a 2D array texture created with an ASTC format (`glCompressedTexImage3D` or `glTexStorage3D`), it asks the host for an RGBA8 texture instead (SRGB8_ALPHA8 for the sRGB formats), and it decodes every ASTC upload into such a texture inside Android, at most 4 MiB of decoded texels per upload, before it is sent. The decoder is the ASTC decoder that the same Android graphics sources already carry for the engine (decompression only, Apache 2.0). 2D, cube map and 3D textures keep their usual paths, and so do apps on ANGLE.
- **Where it goes.** The client writes it into the profile's copy of the vendor disk as `/lib64/egl/libGLESv2_emulation.so`, next to the three libraries of v0.31.0 and v0.33.0, in the same way. It applies only to the image of build CE2A.260420.051.A2 that the client recognises by the SHA-256 of its `ramdisk.img` and `vendor.img`. Profiles that already have the copy get it rewritten at the next start, because the libraries changed.
- **How it is built.** `native/android/guest-drivers/build-guest-drivers.sh` now builds four libraries, the new one from the GLES/Vulkan guest sources at the platform's 17.0.0_r1 tag, like the EGL driver. Built from unchanged sources, it exports the same 452 symbols as the image's library, needs the same libraries, and has the same code size; 468 of its 469 named functions have the same size. Two builds from empty folders gave identical files, and the three libraries of v0.31.0 and v0.33.0 kept their hashes.
- **Turning it off** works as before: **Settings → Graphics → Corrected Android graphics drivers**, or `RUSTEMUDROID_GUEST_DRIVERS=0`.

## Cost

Decoding happens on the processor of the app that uploads the texture. In the test app a 1024×1024 array of 8 layers in ASTC 8x8 took 176 ms to upload with the corrected library, where the image's library took 1.4 ms to send data that then drew black, and ANGLE took 4 to 7 ms. Games that upload many array textures may load a little longer. Drawing is not affected: the host then samples plain RGBA8 textures.

## Live results

These runs used the Windows test PC with the dedicated graphics card, the Android 17 Google Play image, the unchanged engine 37.3.10, 1600×900 at 60 Hz, and the store test profile with guest accounts. "Before" was the client of v0.35.0, "after" a build of this code. The shooter was put on Android's own OpenGL ES driver with a user `game-profiles.json` entry (`gles_driver: native`). In the guest, `/vendor/lib64/egl/libGLESv2_emulation.so` had the expected SHA-256.

| The shooter (`com.netease.newspike`), its training ground | Before | After |
|---|---|---|
| Ground | black (walls, sky, targets and weapon drawn) | sand drawn |
| FPS, three windows of 15 s (Android presentations) | 59.9, 59.9, 60.0 | 59.9, 59.8, 59.9 |

Other games, opened with this build to check that nothing else changed: a battle royale (`com.dts.freefireth`, Android's own driver) reached its lobby at 59.8 FPS; another battle royale (`com.tencent.ig`) on Android's own driver reached its lobby at 27.9 FPS (the game holds 30 there); the football game (`jp.konami.pesam`) on ANGLE reached its title at 30.0 FPS. The kart racing replay of the benchmarks ran its laps with this build.

The built-in table keeps the shooter on ANGLE: both drivers now draw it, at the same frame rate.
