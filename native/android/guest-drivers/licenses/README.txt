Licence texts for the rebuilt guest graphics libraries
======================================================
(the build script copies the same files from the pinned sources into
<output-dir>/licenses; this folder holds the copies from the pinned revisions)

lib64/hw/vulkan.ranchu.so (Vulkan HAL; stock and patched)
  graphics-driver-tree.LICENSE.txt     licence statement of the graphics driver tree
  graphics-driver-tree.MIT.txt         MIT: Vulkan encoder/driver sources, shared Vulkan
                                       runtime, WSI and util code (most compiled files)
  graphics-driver-tree.Apache-2.0.txt  Apache-2.0: generated encoder/marshalling sources
                                       of the Vulkan encoder; the hash code (BLAKE3,
                                       CC0-1.0 / Apache-2.0 dual licence)
  graphics-driver-tree.BSL-1.0.txt     BSL-1.0: kept for completeness (tree-wide list)
  softfloat.LICENSE.txt                BSD-3-Clause: util/softfloat.c (Berkeley SoftFloat)
  gles-vulkan-guest-tree.LICENSE.txt   Apache-2.0: statically linked helpers of the
                                       GLES/Vulkan guest tree (render-control encoder,
                                       pipe transport, ring buffer, base helpers, logging)
  cxx-library-and-compiler-runtime.NOTICE.txt
                                       Apache-2.0 WITH LLVM-exception: C++ library code
                                       instantiated from headers, compiler-runtime builtins
  c-library-start-files.NOTICE.txt     BSD-2-Clause style: shared-library start/end objects
  drm-library.LICENSE.txt              MIT: DRM library headers (library linked dynamically)
  buffer-allocator-header.LICENSE.txt  BSD-3-Clause: buffer handle header
  zstd-header.LICENSE.txt              BSD-3-Clause: compression library header (library
                                       linked dynamically)
  platform-headers.NOTICE.txt          Apache-2.0: platform headers (cutils, log, base,
                                       hardware, native window)

lib64/libOpenglCodecCommon.so (GLES codec helper library; stock and patched)
  gles-vulkan-guest-tree.LICENSE.txt   Apache-2.0: all compiled sources (codec common,
                                       ETC codec, base helpers, logging)
  cxx-library-and-compiler-runtime.NOTICE.txt
  c-library-start-files.NOTICE.txt
  platform-headers.NOTICE.txt

lib64/egl/libEGL_emulation.so (EGL driver; stock and patched)
  gles-vulkan-guest-tree.LICENSE.txt   Apache-2.0: EGL sources and statically linked
                                       helpers (base helpers, logging, pipe transport)
  graphics-driver-tree.LICENSE.txt     licence statement of the graphics driver tree
  graphics-driver-tree.MIT.txt         MIT: virtual GPU platform code and util code of
                                       the graphics driver tree (statically linked)
  cxx-library-and-compiler-runtime.NOTICE.txt
  c-library-start-files.NOTICE.txt
  drm-library.LICENSE.txt              MIT: DRM library headers (library linked dynamically)
  platform-headers.NOTICE.txt

lib64/egl/libGLESv2_emulation.so (OpenGL ES 2/3 entry library; stock and patched)
  gles-vulkan-guest-tree.LICENSE.txt   Apache-2.0: its sources and statically linked
                                       helpers (base helpers, logging)
  astc-decoder.LICENSE.txt             Apache-2.0: the ASTC decoder of the GLES/Vulkan
                                       guest tree (third_party/astc-encoder, decompression
                                       only; patched variant)
  cxx-library-and-compiler-runtime.NOTICE.txt
  c-library-start-files.NOTICE.txt
  platform-headers.NOTICE.txt

The fix patches are contributions to the respective trees under those trees'
licences (MIT for the Vulkan encoder, Apache-2.0 for the GLES codec library, the
EGL driver and the OpenGL ES entry library).
