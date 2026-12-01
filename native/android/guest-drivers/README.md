# Corrected Android graphics drivers

The client places these four libraries in a profile's copy of the Android 17 x86_64 image's vendor partition (`src/android/guest_drivers.rs`):

| File | Replaces | Change |
|---|---|---|
| `x86_64/vulkan.ranchu.so` | `/vendor/lib64/hw/vulkan.ranchu.so` (Vulkan driver) | Clears the descriptor fields that a descriptor type does not use before an update is encoded, and drops image views that no longer exist ([0001](0001-vulkan-encoder-clear-unused-descriptor-fields.patch), [0003](0003-vulkan-encoder-drop-destroyed-image-views.patch)). |
| `x86_64/libOpenglCodecCommon.so` | `/vendor/lib64/libOpenglCodecCommon.so` (OpenGL ES encoder helpers) | Treats RGB/RGBA textures of type `HALF_FLOAT_OES` as colour-renderable when the half-float colour buffer extension is present ([0002](0002-gles-half-float-color-renderable.patch)). |
| `x86_64/libEGL_emulation.so` | `/vendor/lib64/egl/libEGL_emulation.so` (EGL driver) | Accepts `EGL_CONTEXT_FLAGS_KHR` with the value 0 in `eglCreateContext`, and still refuses bits that `EGL_KHR_create_context` does not define ([0004](0004-egl-context-flags-zero.patch)). |
| `x86_64/libGLESv2_emulation.so` | `/vendor/lib64/egl/libGLESv2_emulation.so` (OpenGL ES 2/3 entry library) | Gives 2D array textures created with an ASTC format an RGBA8 (or SRGB8_ALPHA8) format and decodes every ASTC upload into them before it is sent: the engine's translator decodes ASTC for 2D textures only, and a host GPU without ASTC samples the arrays as black ([0005](0005-gles-astc-array-decode.patch)). The decoder is the ASTC decoder of the same guest tree (decompression only). |

[0000](0000-vulkan-device-properties-as-shipped.patch) is not a fix. The driver revision closest to the image's lacks a later change that the image's own driver has. With that change the device is reported as a virtual GPU named after the host driver, without the host's device identifiers. Without it, an application reads different device properties than with the image's driver. [build-vendor-hal-layout.patch](build-vendor-hal-layout.patch) only changes the build: it names the output as the image does.

## Build

`build-guest-drivers.sh` builds the four libraries on Ubuntu 24.04 x86_64. It builds them twice: unchanged (`stock/`, to compare with the image) and with the patches above (`patched/`). The sources, the native toolchain and the build tools are pinned by commit hash or SHA-256. The image's vendor partition is used only for link inputs. The EGL driver and the OpenGL ES 2/3 entry library are built from the GLES/Vulkan guest tree at the platform's 17.0.0_r1 tag: the image's EGL driver carries that revision's log strings, and the render-control encoder both call into has two more entries in the later revision used for the other two libraries.

```sh
# The image's vendor partition: the only partition of the image's vendor.img (GPT, 512-byte sectors).
python3 - vendor.img vendor.erofs <<'EOF'
import struct, sys
d = open(sys.argv[1], 'rb').read()
lba = struct.unpack_from('<Q', d, 512 + 72)[0]
first, last = struct.unpack_from('<QQ', d, lba * 512 + 32)
open(sys.argv[2], 'wb').write(d[first * 512:(last + 1) * 512])
EOF
fsck.erofs --extract=vendor vendor.erofs
./build-guest-drivers.sh vendor out work
sha256sum out/patched/lib64/hw/vulkan.ranchu.so out/patched/lib64/libOpenglCodecCommon.so \
  out/patched/lib64/egl/libEGL_emulation.so out/patched/lib64/egl/libGLESv2_emulation.so   # compare with SHA256SUMS
```

Two builds from empty work directories produced identical files. `verify-fidelity.sh` compares a build with the image's libraries:

- `libOpenglCodecCommon.so` exports the same 343 symbols.
- Its object field offsets are identical.
- `vulkan.ranchu.so` is generated from the same Vulkan registry (1.4.350).
- It does not contain the optional socket transport used for testing, which the image's driver includes.
- `libGLESv2_emulation.so` (unchanged sources) exports the image library's 452 symbols with the same dependencies and the same `.text` size; 468 of its 469 named functions have the same size. The corrected one adds the ASTC uploads, the decoder (not exported) and `libOpenglCodecCommon.so` as a dependency, for the encoder's texture state.
- `libEGL_emulation.so` exports the 191 symbols of the image's driver that do not belong to that optional transport, with the same dependencies. 96.5% of the functions found in both have the same size; the rest are the transport's entry points.

The `test/` folder holds a small vendor disk and ramdisk for the client's unit tests.

## Licences

`licenses/` holds the licence texts of the sources compiled into the libraries; `licenses/README.txt` maps them to the files. `NOTICE` joins them. The client embeds it and writes it next to the corrected files in the profile. The libraries come from projects under the MIT and Apache 2.0 licences, and each patch is offered under the licence of the file it changes.
