#!/usr/bin/env bash
# Reproducible build of the four guest graphics libraries of an x86_64 guest
# system image (platform release 17, vendor partition): the Vulkan hardware
# module in lib64/hw, the GLES codec helper library in lib64, and the EGL
# driver and the OpenGL ES 2/3 entry library in lib64/egl.
#
# Two variants are produced from the same pinned sources:
#   stock/    unmodified sources (a rebuild of what the image ships)
#   patched/  the same plus the fix patches kept next to this script (0001-0005)
#
# usage: build-guest-drivers.sh <extracted-vendor-dir> <output-dir> [work-dir]
#   <extracted-vendor-dir>  the image's vendor partition, extracted. Only its
#                           lib64/*.so files are used, and only as link inputs.
#   <output-dir>            receives stock/ and patched/ trees and SHA256SUMS
#   [work-dir]              scratch space (default: <output-dir>/../gd-work)
# environment:
#   DL_CACHE=<dir>  optional cache for the toolchain archives (sha256-checked)
#   JOBS=<n>        parallel compile jobs (default 8)
#   SKIP_APT=1      do not try to install host packages
#
# Everything downloaded is pinned by commit hash or sha256. The script never
# touches anything outside <output-dir> and [work-dir] (except apt, see below).
set -euo pipefail
export LC_ALL=C LANG=C TZ=UTC
umask 022

HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
[ $# -ge 2 ] || { echo "usage: $0 <extracted-vendor-dir> <output-dir> [work-dir]" >&2; exit 2; }
VENDOR=$(cd "$1" && pwd)
mkdir -p "$2"; OUT=$(cd "$2" && pwd)
W=${3:-$(dirname "$OUT")/gd-work}; mkdir -p "$W"; W=$(cd "$W" && pwd)
JOBS=${JOBS:-8}
DL=${DL_CACHE:-$W/dl}; mkdir -p "$DL"

# ---------------------------------------------------------------------------
# Pins
# ---------------------------------------------------------------------------
AOSP=https://android.googlesource.com
# native toolchain r30 (compiler, linker, C library headers and stubs)
NDK_URL=https://dl.google.com/android/repository/android-ndk-r30-linux.zip
NDK_SHA256=753611f410d002cfcd3f3dc2ef49aad532089d3180b436c060a90bf0fcb64df2
NDK_DIR=android-ndk-r30
# build system (the distribution's own package is too old for the driver tree)
MESON_URL=http://archive.ubuntu.com/ubuntu/pool/universe/m/meson/meson_1.10.1-1ubuntu2_all.deb
MESON_SHA256=854f70286df0fa259e9e6c2c18cdfeb41276dc3afa4356f2a2605439baf31d5f

# graphics driver sources, chosen by comparing against the image's binaries:
#  - driver tree: the encoder must be generated from the same Vulkan registry
#    as the image's (1.4.350: same set of VK_* names in the binary); this is
#    the last internal-main commit with that registry (2026-06-10), reachable
#    from a public dev branch
#  - GLES/Vulkan guest tree: the public dev-branch snapshot whose build-number
#    range contains the image's (codec library sources equal the 17.0.0_r1 tag's)
#  - EGL driver and OpenGL ES 2/3 entry library: the GLES/Vulkan guest tree at
#    the platform release tag 17.0.0_r1. The image's EGL driver predates later
#    changes of the dev branch (its log strings are the tag's), and the
#    libraries both call into without a stable interface (system, GLES2 and
#    render-control encoders) are laid out as at the tag: the later tree adds
#    two render-control entries.
MESA_REV=8d9c583ad959c0e5d9f254e7b4090bc34d142b79      # external/mesa3d
GFX_REV=04d0287b04f72d908c621a919fa2ea5c563b1a66       # hardware/google/gfxstream
GFXEGL_REV=b46f0d4b4545def09bdf30651d4bf848b2ba0c34    # hardware/google/gfxstream (17.0.0_r1)
# platform headers (release tag 17.0.0_r1)
CORE_REV=545d2487e38192a2ce25040897ced877cf6b4f53      # system/core
LOGGING_REV=d35ba620451b28512f46ebb5421f783fd77968d5   # system/logging
LIBBASE_REV=fef4173e19d97cd4b4fc09a06bccbf800d0d3937   # system/libbase
NATIVE_REV=ae266dcb706d083868578cfedce381ef44488a07    # frameworks/native
LIBHW_REV=97ee3e33ec5ba48c0eca8341ed377ac4497a0678     # hardware/libhardware
LIBDRM_REV=12b44e2c3b5186a7e84a5f21830b077cb8587861    # external/libdrm
ZSTD_REV=3c0442c12d0f0b612a8869754a3fdf22bf16ef33      # external/zstd
MINIGBM_REV=ce79bbee67b3e2ea7abb110e1415e9ceceaa6471   # external/minigbm
BIONIC_REV=06356e41c5ed7b12220b24c05ba4fdb873b126a7    # bionic (crt objects)
# the platform C++ library headers of the compiler release the image used
CLANGPB_REV=29182889399818f97baa65ea238c80e8117981eb   # prebuilts/clang/host/linux-x86
CLANG_PLAT=clang-r584948b

PLATFORM_SDK=37
VENDOR_API=202604
TRIPLE=x86_64-linux-android$PLATFORM_SDK

log() { printf '\n=== %s\n' "$*" >&2; }
die() { printf 'error: %s\n' "$*" >&2; exit 1; }

# ---------------------------------------------------------------------------
# Host packages
# ---------------------------------------------------------------------------
host_packages() {
  local pkgs="git curl ca-certificates unzip xz-utils python3 python3-mako python3-yaml
              python3-setuptools python3-packaging ninja-build pkgconf binutils patch gcc g++"
  local missing=""
  for p in $pkgs; do dpkg -s "$p" >/dev/null 2>&1 || missing="$missing $p"; done
  if [ -n "$missing" ]; then
    [ -z "${SKIP_APT:-}" ] || die "missing host packages:$missing"
    log "installing host packages:$missing"
    DEBIAN_FRONTEND=noninteractive apt-get update -q
    DEBIAN_FRONTEND=noninteractive apt-get install -y -q --no-install-recommends $missing
  fi
}

# ---------------------------------------------------------------------------
# Downloads
# ---------------------------------------------------------------------------
fetch_file() { # url sha256 -> prints path
  local f="$DL/$(basename "$1")"
  if [ ! -s "$f" ] || ! echo "$2  $f" | sha256sum -c --quiet - 2>/dev/null; then
    curl -fL --retry 3 -o "$f.part" "$1" >&2
    mv "$f.part" "$f"
  fi
  echo "$2  $f" | sha256sum -c --quiet - || die "sha256 mismatch for $1"
  echo "$f"
}

fetch_git() { # dir url rev [sparse patterns...]
  local dir=$1 url=$2 rev=$3; shift 3
  if [ -d "$dir/.git" ] && [ "$(git -C "$dir" rev-parse -q --verify HEAD 2>/dev/null)" = "$rev" ]; then
    if [ $# -gt 0 ] && [ "$(printf '%s\n' "$@")" != "$(cat "$dir/.git/info/sparse-checkout")" ]; then
      printf '%s\n' "$@" > "$dir/.git/info/sparse-checkout"
      git -C "$dir" read-tree -mu HEAD
    fi
    return 0
  fi
  log "fetching $url @ $rev"
  rm -rf "$dir"; git init -q "$dir"
  git -C "$dir" remote add origin "$url"
  if [ $# -gt 0 ]; then
    git -C "$dir" config core.sparseCheckout true
    printf '%s\n' "$@" > "$dir/.git/info/sparse-checkout"
    git -C "$dir" fetch -q --depth=1 --filter=blob:none origin "$rev"
  else
    git -C "$dir" fetch -q --depth=1 origin "$rev"
  fi
  git -C "$dir" -c advice.detachedHead=false checkout -q FETCH_HEAD
  [ "$(git -C "$dir" rev-parse HEAD)" = "$rev" ] || die "checkout of $url failed"
}

fetch_all() {
  local G=$W/git
  mkdir -p "$G"
  fetch_git "$G/mesa3d"    "$AOSP/platform/external/mesa3d" "$MESA_REV"
  fetch_git "$G/gfxstream" "$AOSP/platform/hardware/google/gfxstream" "$GFX_REV"
  fetch_git "$G/gfxstream-egl" "$AOSP/platform/hardware/google/gfxstream" "$GFXEGL_REV"
  fetch_git "$G/core"      "$AOSP/platform/system/core" "$CORE_REV" \
    /libcutils/include/ /libutils/include/ /libutils/binder/include/ /libsystem/include/ \
    /libsync/include/ /libsync/libsync.map.txt
  fetch_git "$G/logging"   "$AOSP/platform/system/logging" "$LOGGING_REV" \
    /liblog/include/ /liblog/include_vndk/ /liblog/NOTICE
  fetch_git "$G/libbase"   "$AOSP/platform/system/libbase" "$LIBBASE_REV" /include/ /NOTICE
  fetch_git "$G/native"    "$AOSP/platform/frameworks/native" "$NATIVE_REV" \
    /libs/nativewindow/include/ /libs/nativewindow/libnativewindow.map.txt \
    /libs/nativewindow/NOTICE /libs/nativebase/include/ /libs/arect/include/ \
    /vulkan/include/ /NOTICE
  fetch_git "$G/libhardware" "$AOSP/platform/hardware/libhardware" "$LIBHW_REV" /include/ /include_all/ /NOTICE
  fetch_git "$G/libdrm"    "$AOSP/platform/external/libdrm" "$LIBDRM_REV" \
    '/*.h' /include/drm/ /meson.build /LICENSE /NOTICE /MODULE_LICENSE_MIT
  fetch_git "$G/zstd"      "$AOSP/platform/external/zstd" "$ZSTD_REV" \
    /lib/zstd.h /lib/zdict.h /lib/zstd_errors.h /LICENSE /NOTICE
  fetch_git "$G/minigbm"   "$AOSP/platform/external/minigbm" "$MINIGBM_REV" \
    /cros_gralloc/cros_gralloc_handle.h /LICENSE /NOTICE
  fetch_git "$G/bionic"    "$AOSP/platform/bionic" "$BIONIC_REV" \
    /libc/arch-common/bionic/ '/libc/private/bionic_asm*' /libc/NOTICE
  fetch_git "$G/clangpb"   "$AOSP/platform/prebuilts/clang/host/linux-x86" "$CLANGPB_REV" \
    "/$CLANG_PLAT/include/c++/" "/$CLANG_PLAT/android_libc++/platform/x86_64/" "/$CLANG_PLAT/NOTICE"
}

# ---------------------------------------------------------------------------
# Toolchain
# ---------------------------------------------------------------------------
setup_tools() {
  local T=$W/tools
  mkdir -p "$T"
  if [ ! -x "$T/$NDK_DIR/toolchains/llvm/prebuilt/linux-x86_64/bin/clang" ]; then
    local z; z=$(fetch_file "$NDK_URL" "$NDK_SHA256")
    log "unpacking the native toolchain"
    rm -rf "$T/$NDK_DIR"; unzip -q "$z" -d "$T"
  fi
  if [ ! -d "$T/meson/usr/lib/python3/dist-packages/mesonbuild" ]; then
    local d; d=$(fetch_file "$MESON_URL" "$MESON_SHA256")
    rm -rf "$T/meson"; dpkg-deb -x "$d" "$T/meson"
  fi
  LLVM=$T/$NDK_DIR/toolchains/llvm/prebuilt/linux-x86_64
  NDK_SYSROOT=$LLVM/sysroot
  CC=$LLVM/bin/clang; CXX=$LLVM/bin/clang++
  AR=$LLVM/bin/llvm-ar; NM=$LLVM/bin/llvm-nm; STRIP=$LLVM/bin/llvm-strip
  OBJCOPY=$LLVM/bin/llvm-objcopy
  CLANG_RES=$("$CC" -print-resource-dir)
  BUILTINS=$CLANG_RES/lib/linux/libclang_rt.builtins-x86_64-android.a
  [ -f "$BUILTINS" ] || die "compiler runtime not found"
  MESON=(env PYTHONPATH="$T/meson/usr/lib/python3/dist-packages" python3 -m mesonbuild.mesonmain)
  CXXV1=$W/git/clangpb/$CLANG_PLAT/include/c++/v1
  CXXSITE=$W/git/clangpb/$CLANG_PLAT/android_libc++/platform/x86_64/include/c++/v1
  CXXDEMANGLE=$W/git/clangpb/$CLANG_PLAT/android_libc++/platform/x86_64/lib/libc++demangle.a
}

# ---------------------------------------------------------------------------
# Sysroot overlay: C library headers of the toolchain, platform crt objects
# built from the C library sources, and link stubs.
# ---------------------------------------------------------------------------
gen_stub() { # out.so soname mapfile [versioned:0/1] [extra-symbol...]
  local out=$1 soname=$2 map=$3 versioned=$4; shift 4
  local d; d=$(mktemp -d)
  python3 -I - "$map" "$versioned" "$d" "$@" <<'PY'
import re, sys
mapf, versioned, d = sys.argv[1], sys.argv[2] == "1", sys.argv[3]
extra = sys.argv[4:]
syms, vers, cur = [], [], None
for line in open(mapf):
    line = line.split("#", 1)[0].strip() if not line.strip().startswith("#") else ""
    m = re.match(r"^([A-Za-z0-9_]+)\s*\{", line)
    if m:
        cur = m.group(1); vers.append(cur); continue
    m = re.match(r"^([A-Za-z_][A-Za-z0-9_]*)\s*;", line)
    if m and m.group(1) not in ("global", "local") and cur:
        syms.append((cur, m.group(1)))
names = sorted({s for _, s in syms} | set(extra))
with open(d + "/stub.c", "w") as f:
    for n in names:
        f.write("void %s(void) {}\n" % n)
with open(d + "/stub.map", "w") as f:
    if versioned:
        for v in vers:
            f.write("%s { global: %s local: *; };\n" % (v, " ".join(s + ";" for vv, s in syms if vv == v)))
    else:
        f.write("{ global: *; };\n")
PY
  "$CC" --target=$TRIPLE -fPIC -shared -nostdlib -fuse-ld=lld -Wl,--no-undefined-version \
    -Wl,-soname,"$soname" -Wl,--version-script,"$d/stub.map" "$d/stub.c" -o "$out"
  rm -rf "$d"
}

make_sysroot() {
  local S=$W/sysroot L
  L=$S/usr/lib/x86_64-linux-android/$PLATFORM_SDK
  rm -rf "$S"; mkdir -p "$L" "$S/usr"
  ln -s "$NDK_SYSROOT/usr/include" "$S/usr/include"
  local B=$W/git/bionic/libc t=$W/tmp/crt
  rm -rf "$t"; mkdir -p "$t"
  local cf=(--target=$TRIPLE -O2 -fPIC -ffunction-sections -fdata-sections -fno-short-enums
            -funwind-tables -fstack-protector-strong -I"$B" -I"$B/arch-common/bionic")
  "$CC" "${cf[@]}" -DPLATFORM_SDK_VERSION=$PLATFORM_SDK -c "$B/arch-common/bionic/crtbrand.S" -o "$t/crtbrand.o"
  "$CC" "${cf[@]}" -c "$B/arch-common/bionic/crtbegin_so.c" -o "$t/crtbegin_so_c.o"
  "$CC" "${cf[@]}" -c "$B/arch-common/bionic/crt_pad_segment.S" -o "$t/crt_pad_segment.o"
  "$CC" "${cf[@]}" -c "$B/arch-common/bionic/crtend_so.S" -o "$L/crtend_so.o"
  "$LLVM/bin/ld.lld" -r "$t/crtbegin_so_c.o" "$t/crtbrand.o" "$t/crt_pad_segment.o" -o "$L/crtbegin_so.o"
  # executable start files are only needed by the configure checks
  for o in crtbegin_dynamic.o crtbegin_static.o crtend_android.o; do
    cp "$NDK_SYSROOT/usr/lib/x86_64-linux-android/$PLATFORM_SDK/$o" "$L/"
  done
  # C library and logging/sync stubs come with the toolchain
  for l in libc libm libdl liblog; do
    cp "$NDK_SYSROOT/usr/lib/x86_64-linux-android/$PLATFORM_SDK/$l.so" "$L/"
  done
  # the fence library's vendor-facing interface (with symbol versions)
  gen_stub "$L/libsync.so" libsync.so "$W/git/core/libsync/libsync.map.txt" 1
  # the window/buffer library is linked through its vendor-facing interface,
  # which is a superset of the public one and carries no symbol versions
  gen_stub "$L/libnativewindow.so" libnativewindow.so \
    "$W/git/native/libs/nativewindow/libnativewindow.map.txt" 0
  # vendor libraries of the image (link inputs only)
  for l in libc++ libbase libcutils libutils libhardware libdrm libzstd libOpenglSystemCommon \
           lib_renderControl_enc libGLESv2_enc; do
    [ -f "$VENDOR/lib64/$l.so" ] || die "missing $VENDOR/lib64/$l.so"
    cp "$VENDOR/lib64/$l.so" "$L/"
  done
  SYSROOT=$S
  LIBDIR=$L
}

# ---------------------------------------------------------------------------
# Common compile/link flags (mirroring the platform build for a 64-bit vendor
# module with the default thin LTO).
# ---------------------------------------------------------------------------
setup_flags() { # variant
  local v=$1 SRC=$W/src/$v G=$W/git
  PREFIX_MAP=(
    -ffile-prefix-map="$SRC/mesa3d"=external/mesa3d
    -ffile-prefix-map="$SRC/gfxstream"=hardware/google/gfxstream
    -ffile-prefix-map="$SRC/gfxstream-egl"=hardware/google/gfxstream
    -ffile-prefix-map="$W/build/$v"=out
    -ffile-prefix-map="$G/core"=system/core
    -ffile-prefix-map="$G/logging"=system/logging
    -ffile-prefix-map="$G/libbase"=system/libbase
    -ffile-prefix-map="$G/native"=frameworks/native
    -ffile-prefix-map="$G/libhardware"=hardware/libhardware
    -ffile-prefix-map="$G/libdrm"=external/libdrm
    -ffile-prefix-map="$G/zstd"=external/zstd
    -ffile-prefix-map="$G/minigbm"=external/minigbm
    -ffile-prefix-map="$G/clangpb"=prebuilts/clang/host/linux-x86
    -ffile-prefix-map="$NDK_SYSROOT"=bionic
    -ffile-prefix-map="$W/tools/$NDK_DIR"=prebuilts/ndk
  )
  ARCH_FLAGS=(-m64 -march=x86-64 -mssse3 -msse4 -msse4.1 -msse4.2 -mpopcnt)
  COMMON_FLAGS=(
    --target=$TRIPLE --sysroot="$SYSROOT" -fPIC "${ARCH_FLAGS[@]}"
    -O2 -DANDROID -DNDEBUG -UDEBUG -D__compiler_offsetof=__builtin_offsetof
    -D__ANDROID_UNAVAILABLE_SYMBOLS_ARE_WEAK__ -faddrsig -ffp-contract=off -fno-exceptions
    -fno-strict-aliasing -fmessage-length=0 -no-canonical-prefixes -ftrivial-auto-var-init=zero
    -ffunction-sections -fdata-sections -fno-short-enums -funwind-tables -Wa,--noexecstack
    -D_FORTIFY_SOURCE=3 -fstack-protector-strong -fstack-clash-protection
    -D__BIONIC_NO_PAGE_SIZE_MACRO
    -D__ANDROID_VNDK__ -D__ANDROID_VENDOR__ -D__ANDROID_VENDOR_API__=$VENDOR_API
    -flto=thin -fsplit-lto-unit
    -w "${PREFIX_MAP[@]}"
  )
  CXX_ONLY=(-fno-rtti -fvisibility-inlines-hidden -D_LIBCPP_ENABLE_THREAD_SAFETY_ANNOTATIONS
            -nostdinc++ -isystem "$CXXSITE" -isystem "$CXXV1")
  LINK_FLAGS=(
    --target=$TRIPLE --sysroot="$SYSROOT" -fuse-ld=lld -nostdlib++ --unwindlib=none
    -Wl,--gc-sections
    -Wl,-z,noexecstack -Wl,-z,relro -Wl,-z,now -Wl,--build-id=md5 -Wl,--fatal-warnings
    -Wl,--no-undefined-version -Wl,--exclude-libs,libgcc.a -Wl,--exclude-libs,libgcc_stripped.a
    -Wl,--exclude-libs,libunwind_llvm.a -Wl,--exclude-libs,libunwind.a -Wl,--icf=safe
    -Wl,--no-undefined -Wl,-z,separate-loadable-segments -Wl,-z,max-page-size=16384
    -Wl,--pack-dyn-relocs=android+relr -Wl,--use-android-relr-tags -m64
    -flto=thin -fsplit-lto-unit -Wl,-plugin-opt,-import-instr-limit=5
    -Wl,--exclude-libs=libclang_rt.builtins-x86_64-android.a
  )
  # include sets of the platform libraries (vendor-facing variants)
  INC_CUTILS=(-I"$G/core/libcutils/include" -I"$G/core/libsystem/include")
  INC_UTILS=(-I"$G/core/libutils/include")
  INC_LOG=(-I"$G/logging/liblog/include_vndk")
  INC_BASE=(-I"$G/libbase/include")
  INC_NW=(-I"$G/native/libs/nativewindow/include" -I"$G/native/libs/nativebase/include"
          -I"$G/native/libs/arect/include")
  INC_HW=(-I"$G/libhardware/include")
  INC_SYNC=(-I"$G/core/libsync/include")
  INC_DRM=(-I"$G/libdrm" -I"$G/libdrm/include/drm")
}

# ---------------------------------------------------------------------------
# Source trees per variant (exported without VCS metadata, so the driver's
# version string carries no commit id, exactly like the image)
# ---------------------------------------------------------------------------
export_sources() { # variant
  local v=$1 D=$W/src/$1
  rm -rf "$D"; mkdir -p "$D/mesa3d" "$D/gfxstream" "$D/gfxstream-egl"
  git -C "$W/git/mesa3d" archive --format=tar HEAD | tar -x -C "$D/mesa3d"
  git -C "$W/git/gfxstream" archive --format=tar HEAD | tar -x -C "$D/gfxstream"
  git -C "$W/git/gfxstream-egl" archive --format=tar HEAD | tar -x -C "$D/gfxstream-egl"
  # build-system adaptation (not a functional change): see the patch header
  patch -d "$D/mesa3d" -p1 -s < "$HERE/build-vendor-hal-layout.patch"
  # how the image's own driver presents the device (not a fix; matches the shipped binary)
  patch -d "$D/mesa3d" -p1 -s < "$HERE/0000-vulkan-device-properties-as-shipped.patch"
  # some revisions also carry checked-in copies of the encoder sources that the
  # build generates from the registry; like the hermetic build, use the
  # generated ones only (otherwise both copies get included)
  local enc=$D/mesa3d/src/gfxstream/guest/vulkan_enc f
  for f in $(sed -n "/output *: *\[/,/\]/p" "$enc/meson.build" | grep -oE "'[A-Za-z0-9_.]+\.(h|cpp|c)'" | tr -d "'"); do
    rm -f "$enc/$f"
  done
  if [ "$v" = patched ]; then
    patch -d "$D/mesa3d" -p1 -s < "$HERE/0001-vulkan-encoder-clear-unused-descriptor-fields.patch"
    patch -d "$D/mesa3d" -p1 -s < "$HERE/0003-vulkan-encoder-drop-destroyed-image-views.patch"
    patch -d "$D/gfxstream" -p1 -s < "$HERE/0002-gles-half-float-color-renderable.patch"
    patch -d "$D/gfxstream-egl" -p1 -s < "$HERE/0004-egl-context-flags-zero.patch"
    patch -d "$D/gfxstream-egl" -p1 -s < "$HERE/0005-gles-astc-array-decode.patch"
  fi
}

# ---------------------------------------------------------------------------
# Small ninja generator for the libraries built outside the driver's own build
# ---------------------------------------------------------------------------
nj_begin() { # file
  NJ=$1
  {
    echo "ninja_required_version = 1.10"
    echo "rule cc"
    echo "  command = $CC -MD -MF \$out.d \$flags -c \$in -o \$out"
    echo "  depfile = \$out.d"
    echo "  deps = gcc"
    echo "rule cxx"
    echo "  command = $CXX -MD -MF \$out.d \$flags -c \$in -o \$out"
    echo "  depfile = \$out.d"
    echo "  deps = gcc"
    echo "rule ar"
    echo "  command = rm -f \$out && $AR crsD \$out \$in"
    echo "rule link"
    echo "  command = $CXX \$ldflags -o \$out \$in \$libs"
  } > "$NJ"
}
q() { local a out=""; for a in "$@"; do out+=" $(printf '%q' "$a" | sed 's/\$/$$/g')"; done; echo "$out"; }
nj_lib() { # name objdir srcdir lang(c|cxx) "flags..." -- srcs...
  local name=$1 od=$2 sd=$3; shift 3
  local -a fl=(); while [ "$1" != "--" ]; do fl+=("$1"); shift; done; shift
  local objs="" s o rule
  for s in "$@"; do
    o="$od/${s%.*}.o"
    case "$s" in *.c) rule=cc ;; *) rule=cxx ;; esac
    # sources are named relative to the build directory: the compiler records the
    # name in the LTO bitcode, which must not depend on where the work dir lives
    echo "build $o: $rule $(realpath -m --relative-to="$(dirname "$NJ")" "$sd/$s")" >> "$NJ"
    echo "  flags =$(q "${fl[@]}")" >> "$NJ"
    objs+=" $o"
  done
  if [ "${name##*.}" = a ]; then
    echo "build $name: ar$objs" >> "$NJ"
  else
    NJ_OBJS=$objs
  fi
}

# ---------------------------------------------------------------------------
# The GLES codec helper library and the static helpers shared with the Vulkan
# module (mirrors the upstream build files of the codec library, its ETC codec,
# base/thread helpers, logging, pipe transport and render-control encoder)
# ---------------------------------------------------------------------------
gen_aux_ninja() { # variant
  local v=$1 G=$W/src/$1/gfxstream M=$W/src/$1/mesa3d B=$W/build/$1/aux
  mkdir -p "$B"
  nj_begin "$B/build.ninja"
  local -a C=("${COMMON_FLAGS[@]}") CXXF=(-std=gnu++20 "${CXX_ONLY[@]}") CF=(-std=gnu23)
  local -a GFXDEF=(-DGFXSTREAM -DUSING_ANDROID_BP -D_FILE_OFFSET_BITS=64
    -DVK_GFXSTREAM_STRUCTURE_TYPE_EXT -DGFXSTREAM_ENABLE_GUEST_GOLDFISH=1
    -DGFXSTREAM_ENABLE_HOST_GLES=1 -DANDROID_API_LEVEL=$PLATFORM_SDK -DANDROID_STRICT)
  local -a GUESTDEF=("${GFXDEF[@]}" -DVK_USE_PLATFORM_ANDROID_KHR)
  local -a GFXHDR=(-I"$G" -I"$G/host" -I"$G/host/gl" -I"$G/host/vulkan" -I"$G/host/include"
                   -I"$G/third_party/vulkan/include")
  local -a EMU_INC=(-I"$G/guest/android-emu")
  local -a LOGGING_INC=(-I"$G/common/logging/include")
  local -a OCC_INC=(-I"$G/guest/OpenglCodecCommon/include" -I"$G/guest/OpenglCodecCommon"
                    -I"$G/third_party/opengl/include")

  # ETC texture codec (static)
  nj_lib "$B/libgfxstream_etc.a" "$B/etc" "$G/common/etc" \
    "${C[@]}" -DANDROID_STRICT "${CXXF[@]}" -I"$G/common/etc" -I"$G/common/etc/include" -- etc.cpp
  # logging (static)
  nj_lib "$B/libgfxstream_common_logging.a" "$B/logging" "$G/common/logging" \
    "${C[@]}" "${GFXDEF[@]}" "${CXXF[@]}" -I"$G/common/logging" "${LOGGING_INC[@]}" "${GFXHDR[@]}" \
    "${INC_LOG[@]}" "${INC_NW[@]}" -- logging.cpp
  # base and thread helpers (static)
  local -a EMUF=("${C[@]}" "${GUESTDEF[@]}" -DLOG_TAG=\"androidemu\" -Wno-missing-field-initializers
                 -fvisibility=default -fstrict-aliasing "${EMU_INC[@]}" "${GFXHDR[@]}"
                 "${INC_CUTILS[@]}" "${INC_UTILS[@]}" "${INC_LOG[@]}" "${INC_NW[@]}")
  nj_lib "$B/libgfxstream_androidemu_static.a" "$B/emu" "$G/guest/android-emu" \
    "${EMUF[@]}" "${CXXF[@]}" -- \
    aemu/base/AlignedBuf.cpp aemu/base/Path.cpp aemu/base/Pool.cpp aemu/base/StringFormat.cpp \
    aemu/base/Process.cpp aemu/base/synchronization/AndroidMessageChannel.cpp \
    aemu/base/threads/AndroidFunctorThread.cpp aemu/base/threads/AndroidThreadStore.cpp \
    aemu/base/threads/AndroidThread_pthread.cpp aemu/base/threads/AndroidWorkPool.cpp \
    aemu/base/Tracing.cpp
  # ring buffer (static)
  nj_lib "$B/libringbuffer.a" "$B/ringbuffer" "$G/guest/android-emu" \
    "${EMUF[@]}" "${CF[@]}" -- aemu/base/ring_buffer.c
  # pipe transport (static)
  nj_lib "$B/libqemupipe.a" "$B/pipe" "$G/guest/qemupipe" \
    "${C[@]}" -DANDROID_STRICT "${CXXF[@]}" -I"$G/guest/qemupipe" -I"$G/guest/qemupipe/include" \
    -I"$G/guest/qemupipe/include-types" "${INC_LOG[@]}" -- qemu_pipe_common.cpp qemu_pipe_guest.cpp
  # render control encoder (static)
  nj_lib "$B/libgfxstream_rcEnc_static.a" "$B/rcenc" "$G/guest/renderControl_enc" \
    "${C[@]}" "${GUESTDEF[@]}" "${CXXF[@]}" -I"$G/guest/renderControl_enc" -Wno-unused-function \
    -I"$G/guest/include" -I"$M/src/gfxstream/guest/iostream/include" \
    -I"$M/src/gfxstream/guest/platform/include" -I"$M/src" -I"$M/include" \
    -I"$M/src/gfxstream/guest/connection-manager" -I"$M/src/gfxstream/guest/GoldfishAddressSpace/include" \
    -I"$M/src/gfxstream/aemu/include" "${EMU_INC[@]}" "${LOGGING_INC[@]}" "${OCC_INC[@]}" \
    "${GFXHDR[@]}" "${INC_BASE[@]}" "${INC_LOG[@]}" "${INC_CUTILS[@]}" "${INC_NW[@]}" "${INC_DRM[@]}" -- \
    renderControl_client_context.cpp renderControl_enc.cpp renderControl_entry.cpp \
    ExtendedRenderControl.cpp GfxStreamRenderControl.cpp GfxStreamRenderControlConnection.cpp

  # libOpenglCodecCommon.so
  nj_lib occ "$B/occ" "$G/guest/OpenglCodecCommon" \
    "${C[@]}" "${GUESTDEF[@]}" "${CXXF[@]}" -DLOG_TAG=\"eglCodecCommon\" -Wno-unused-private-field \
    -I"$G/guest/OpenglCodecCommon" "${OCC_INC[@]}" -I"$G/guest/include" \
    -I"$M/src/gfxstream/guest/iostream/include" "${GFXHDR[@]}" -I"$G/common/etc/include" \
    "${EMU_INC[@]}" "${LOGGING_INC[@]}" "${INC_CUTILS[@]}" "${INC_LOG[@]}" "${INC_UTILS[@]}" \
    "${INC_NW[@]}" -- \
    ChecksumCalculator.cpp EncoderDebug.cpp GLClientState.cpp GLESTextureUtils.cpp \
    GLSharedGroup.cpp glUtils.cpp IndexRangeCache.cpp
  local L=$LIBDIR
  {
    echo "build $B/libOpenglCodecCommon.so.unstripped: link$NJ_OBJS | $B/libgfxstream_etc.a $B/libgfxstream_androidemu_static.a $B/libgfxstream_common_logging.a"
    echo "  ldflags =$(q "${LINK_FLAGS[@]}" -shared -Wl,-soname,libOpenglCodecCommon.so)"
    echo "  libs =$(q "$B/libgfxstream_etc.a" "$B/libgfxstream_androidemu_static.a" \
      "$B/libgfxstream_common_logging.a" "$CXXDEMANGLE" "$L/libcutils.so" "$L/libutils.so" \
      "$L/liblog.so" "$L/libnativewindow.so" "$L/libc++.so" "$L/libc.so" "$L/libm.so" "$L/libdl.so")"
  } >> "$NJ"
}

# ---------------------------------------------------------------------------
# The EGL driver (mirrors the upstream build file of the EGL library at the
# release tag: its sources, the static helpers it links, and the virtual GPU
# platform code of the driver tree, which the Vulkan HAL's build compiles and
# this link takes from there) and the OpenGL ES 2/3 entry library (its one
# source; in the patched variant also the ASTC array uploads and the ASTC
# decoder of the same tree). Run after build_mesa.
# ---------------------------------------------------------------------------
gen_egl_ninja() { # variant
  local v=$1 G=$W/src/$1/gfxstream-egl M=$W/src/$1/mesa3d B=$W/build/$1/egl MB=$W/build/$1/mesa
  mkdir -p "$B"
  nj_begin "$B/build.ninja"
  local -a C=("${COMMON_FLAGS[@]}") CXXF=(-std=gnu++20 "${CXX_ONLY[@]}") CF=(-std=gnu23)
  local -a GFXDEF=(-DGFXSTREAM -DUSING_ANDROID_BP -D_FILE_OFFSET_BITS=64
    -DVK_GFXSTREAM_STRUCTURE_TYPE_EXT -DGFXSTREAM_ENABLE_GUEST_GOLDFISH=1
    -DGFXSTREAM_ENABLE_HOST_GLES=1 -DANDROID_API_LEVEL=$PLATFORM_SDK -DANDROID_STRICT)
  local -a GUESTDEF=("${GFXDEF[@]}" -DVK_USE_PLATFORM_ANDROID_KHR)
  local -a GFXHDR=(-I"$G" -I"$G/host" -I"$G/host/gl" -I"$G/host/vulkan" -I"$G/host/include"
                   -I"$G/third_party/vulkan/include")
  local -a EMU_INC=(-I"$G/guest/android-emu")
  local -a LOGGING_INC=(-I"$G/common/logging/include")
  local -a BASE_INC=(-I"$G/common/base/include")
  local -a OCC_INC=(-I"$G/guest/OpenglCodecCommon/include" -I"$G/guest/OpenglCodecCommon"
                    -I"$G/third_party/opengl/include")

  # logging (static)
  nj_lib "$B/libgfxstream_common_logging.a" "$B/logging" "$G/common/logging" \
    "${C[@]}" "${GFXDEF[@]}" "${CXXF[@]}" -I"$G/common/logging" "${LOGGING_INC[@]}" "${GFXHDR[@]}" \
    "${INC_LOG[@]}" "${INC_NW[@]}" -- logging.cpp
  # common base helpers (static)
  nj_lib "$B/libgfxstream_common_base.a" "$B/base" "$G/common/base" \
    "${C[@]}" "${GFXDEF[@]}" "${CXXF[@]}" -DHAVE_MEMFD_CREATE "${BASE_INC[@]}" "${LOGGING_INC[@]}" \
    "${GFXHDR[@]}" "${INC_LOG[@]}" "${INC_CUTILS[@]}" "${INC_NW[@]}" -- \
    AlignedBuf.cpp CpuTime.cpp FileUtils.cpp MessageChannel.cpp PathUtils.cpp SharedMemory_posix.cpp \
    StringFormat.cpp System.cpp Tracing.cpp Thread_pthread.cpp UdmabufCreator_linux.cpp
  # base and thread helpers (static)
  local -a EMUF=("${C[@]}" "${GUESTDEF[@]}" -DLOG_TAG=\"androidemu\" -Wno-missing-field-initializers
                 -fvisibility=default -fstrict-aliasing "${EMU_INC[@]}" "${GFXHDR[@]}"
                 "${INC_CUTILS[@]}" "${INC_UTILS[@]}" "${INC_LOG[@]}" "${INC_NW[@]}")
  nj_lib "$B/libgfxstream_androidemu_static.a" "$B/emu" "$G/guest/android-emu" \
    "${EMUF[@]}" "${CXXF[@]}" -- \
    aemu/base/AlignedBuf.cpp aemu/base/Path.cpp aemu/base/Pool.cpp aemu/base/StringFormat.cpp \
    aemu/base/Process.cpp aemu/base/synchronization/AndroidMessageChannel.cpp \
    aemu/base/threads/AndroidFunctorThread.cpp aemu/base/threads/AndroidThreadStore.cpp \
    aemu/base/threads/AndroidThread_pthread.cpp aemu/base/threads/AndroidWorkPool.cpp \
    aemu/base/Tracing.cpp
  nj_lib "$B/libgfxstream_androidemu_c.a" "$B/emu" "$G/guest/android-emu" \
    "${EMUF[@]}" "${CF[@]}" -- android/utils/debug.c
  # pipe transport (static; at the tag it logs through the common logging)
  nj_lib "$B/libqemupipe.a" "$B/pipe" "$G/guest/qemupipe" \
    "${C[@]}" "${GFXDEF[@]}" -DGFXSTREAM_USE_COMMON_LOGGING "${CXXF[@]}" -I"$G/guest/qemupipe" \
    -I"$G/guest/qemupipe/include" -I"$G/guest/qemupipe/include-types" "${LOGGING_INC[@]}" \
    "${GFXHDR[@]}" "${INC_LOG[@]}" -- qemu_pipe_common.cpp qemu_pipe_guest.cpp

  # The GLES2 encoder's header includes the header generated from its program
  # binary message, whose type appears there only in a method declaration. The
  # EGL driver uses the encoder's inline accessors and never that type, so a
  # forward declaration stands in for the generated header.
  mkdir -p "$B/gen"
  printf '%s\n' '#pragma once' \
    'namespace gfxstream { namespace guest { namespace gles2 { class ProgramBinaryInfo; } } }' \
    > "$B/gen/ProgramBinary.pb.h"

  # libEGL_emulation.so
  nj_lib egl "$B/obj" "$G/guest/egl" \
    "${C[@]}" "${GUESTDEF[@]}" "${CXXF[@]}" -DGL_GLEXT_PROTOTYPES -DEGL_EGLEXT_PROTOTYPES \
    -DLOG_TAG=\"EGL_emulation\" -DWITH_GLES2 -I"$G/guest/egl" -I"$B/gen" \
    -I"$M/src/gfxstream/guest/android/include" \
    -I"$G/guest/OpenglSystemCommon" -I"$G/guest/GLESv2_enc" -I"$G/guest/GLESv1_enc" \
    -I"$G/guest/renderControl_enc" -I"$G/guest/include" -I"$G/guest/qemupipe/include" \
    -I"$G/guest/qemupipe/include-types" "${OCC_INC[@]}" "${EMU_INC[@]}" "${LOGGING_INC[@]}" \
    "${BASE_INC[@]}" "${GFXHDR[@]}" \
    -I"$M/src/gfxstream/guest/platform/include" -I"$M/src/gfxstream/guest/iostream/include" \
    -I"$M/src/gfxstream/guest/connection-manager" -I"$M/src/gfxstream/guest/GoldfishAddressSpace/include" \
    -I"$M/src/gfxstream/aemu/include" -I"$M/src" -I"$M/include" \
    "${INC_CUTILS[@]}" "${INC_UTILS[@]}" "${INC_LOG[@]}" "${INC_BASE[@]}" "${INC_NW[@]}" \
    "${INC_HW[@]}" "${INC_SYNC[@]}" "${INC_DRM[@]}" -- \
    eglDisplay.cpp egl.cpp ClientAPIExts.cpp
  local L=$LIBDIR P=$MB/src/gfxstream/guest/platform U=$MB/src/util
  local -a STATIC=("$B/libgfxstream_androidemu_static.a" "$B/libgfxstream_androidemu_c.a"
    "$B/libgfxstream_common_base.a" "$B/libgfxstream_common_logging.a" "$B/libqemupipe.a")
  local -a PLATFORM=("$P/libplatform_virtgpu.a" "$P/drm/libplatform_virtgpu_drm.a"
    "$P/kumquat/libplatform_virtgpu_kumquat.a" "$U/libmesa_util.a" "$MB/src/c11/impl/libmesa_util_c11.a"
    "$U/blake3/libblake3.a" "$U/libmesa_util_clflush.a" "$U/libmesa_util_clflushopt.a"
    "$U/libmesa_util_simd.a")
  {
    echo "build $B/libEGL_emulation.so.unstripped: link$NJ_OBJS | ${STATIC[*]}"
    echo "  ldflags =$(q "${LINK_FLAGS[@]}" -shared -Wl,-soname,libEGL_emulation.so)"
    # shared libraries in the order the image's driver lists them (DT_NEEDED)
    echo "  libs =$(q -Wl,--start-group "${STATIC[@]}" "${PLATFORM[@]}" -Wl,--end-group "$CXXDEMANGLE" \
      "$L/libdrm.so" "$W/build/$v/aux/libOpenglCodecCommon.so.unstripped" "$L/libOpenglSystemCommon.so" \
      "$L/libcutils.so" "$L/libhardware.so" "$L/liblog.so" "$L/libnativewindow.so" "$L/libsync.so" \
      "$L/libc++.so" "$L/libc.so" "$L/libm.so" "$L/libdl.so")"
  } >> "$NJ"

  # ASTC decoder of the tree (static, decompression only). Built in both
  # variants; only the patched entry library links it.
  local -a ASTC_SRC=(astcenc_block_sizes.cpp astcenc_color_unquantize.cpp
    astcenc_decompress_symbolic.cpp astcenc_entry.cpp astcenc_image.cpp
    astcenc_integer_sequence.cpp astcenc_mathlib.cpp astcenc_mathlib_softfloat.cpp
    astcenc_partition_tables.cpp astcenc_percentile_tables.cpp
    astcenc_platform_isa_detection.cpp astcenc_quantization.cpp astcenc_symbolic_physical.cpp
    astcenc_weight_quant_xfer_tables.cpp)
  nj_lib "$B/libgfxstream_astcenc_decompress.a" "$B/astcenc" "$G/third_party/astc-encoder/Source" \
    "${C[@]}" "${CXXF[@]}" -DASTCENC_DECOMPRESS_ONLY -DASTCENC_SSE=42 -DASTCENC_AVX=0 \
    -DASTCENC_POPCNT=1 -DASTCENC_F16C=0 -DASTCENC_NEON=0 -- "${ASTC_SRC[@]}"

  # libGLESv2_emulation.so
  local -a GL2_SRC=(gl2.cpp)
  [ -f "$G/guest/GLESv2/AstcArrayUploads.cpp" ] && GL2_SRC+=(AstcArrayUploads.cpp)
  nj_lib gl2 "$B/gl2" "$G/guest/GLESv2" \
    "${C[@]}" "${GUESTDEF[@]}" "${CXXF[@]}" -DGL_GLEXT_PROTOTYPES -DLOG_TAG=\"GLESv2_emulation\" \
    -I"$G/guest/GLESv2" -I"$B/gen" -I"$G/guest/egl" -I"$G/guest/OpenglSystemCommon" \
    -I"$G/guest/GLESv2_enc" -I"$G/guest/renderControl_enc" -I"$G/guest/include" \
    -I"$G/guest/qemupipe/include" -I"$G/guest/qemupipe/include-types" \
    -I"$G/third_party/astc-encoder/Source" "${OCC_INC[@]}" "${EMU_INC[@]}" "${LOGGING_INC[@]}" \
    "${BASE_INC[@]}" "${GFXHDR[@]}" \
    -I"$M/src/gfxstream/guest/android/include" \
    -I"$M/src/gfxstream/guest/platform/include" -I"$M/src/gfxstream/guest/iostream/include" \
    -I"$M/src/gfxstream/guest/connection-manager" -I"$M/src/gfxstream/guest/GoldfishAddressSpace/include" \
    -I"$M/src/gfxstream/aemu/include" -I"$M/src" -I"$M/include" \
    "${INC_CUTILS[@]}" "${INC_UTILS[@]}" "${INC_LOG[@]}" "${INC_BASE[@]}" "${INC_NW[@]}" \
    "${INC_HW[@]}" "${INC_SYNC[@]}" "${INC_DRM[@]}" -- "${GL2_SRC[@]}"
  local -a GL2_STATIC=("$B/libgfxstream_androidemu_static.a" "$B/libgfxstream_common_logging.a")
  # the patched library also reads the encoder's texture state (codec helper library)
  local -a GL2_OCC=()
  if [ ${#GL2_SRC[@]} -gt 1 ]; then
    GL2_STATIC+=("$B/libgfxstream_astcenc_decompress.a")
    GL2_OCC=("$W/build/$v/aux/libOpenglCodecCommon.so.unstripped")
  fi
  {
    echo "build $B/libGLESv2_emulation.so.unstripped: link$NJ_OBJS | ${GL2_STATIC[*]}"
    echo "  ldflags =$(q "${LINK_FLAGS[@]}" -shared -Wl,-soname,libGLESv2_emulation.so \
      -Wl,--exclude-libs,libgfxstream_astcenc_decompress.a)"
    # shared libraries in the order the image's library lists them (DT_NEEDED)
    echo "  libs =$(q "${GL2_STATIC[@]}" "$CXXDEMANGLE" "$L/libOpenglSystemCommon.so" \
      "$L/lib_renderControl_enc.so" "$L/libGLESv2_enc.so" "${GL2_OCC[@]}" "$L/liblog.so" \
      "$L/libnativewindow.so" "$L/libc++.so" "$L/libc.so" "$L/libm.so" "$L/libdl.so")"
  } >> "$NJ"
}

# ---------------------------------------------------------------------------
# Strip like the platform build: drop everything, then embed a compressed
# symbol table of local functions (".gnu_debugdata") for symbolization.
# ---------------------------------------------------------------------------
strip_minidebug() { # in out
  local in=$1 out=$2 t; t=$(mktemp -d)
  "$NM" -D "$in" --format=posix --defined-only 2>/dev/null | awk '{print $1}' | sort > "$t/dyn"
  "$NM" "$in" --format=posix --defined-only | awk '$2=="T"||$2=="t"||$2=="D"{print $1}' | sort > "$t/func"
  comm -13 "$t/dyn" "$t/func" > "$t/keep"; echo >> "$t/keep"
  "$OBJCOPY" --only-keep-debug "$in" "$t/dbg"
  "$OBJCOPY" --rename-section .debug_frame=saved_debug_frame "$t/dbg" "$t/mini"
  "$OBJCOPY" -S --remove-section .gdb_index --remove-section .comment --keep-symbols="$t/keep" "$t/mini"
  "$OBJCOPY" --rename-section saved_debug_frame=.debug_frame "$t/mini"
  xz -9 --threads=1 --block-size=64k -c "$t/mini" > "$t/mini.xz"
  "$STRIP" --strip-all --remove-section=.comment "$in" -o "$t/stripped"
  "$OBJCOPY" --add-section .gnu_debugdata="$t/mini.xz" "$t/stripped" "$out"
  rm -rf "$t"
}

# ---------------------------------------------------------------------------
# The Vulkan HAL, with the driver tree's own build system
# ---------------------------------------------------------------------------
write_pc() { # variant
  local v=$1 PC=$W/build/$1/pkgconfig G=$W/src/$1/gfxstream A=$W/build/$1/aux GG=$W/git
  rm -rf "$PC"; mkdir -p "$PC"
  local f n drmver zstdver
  drmver=$(sed -n "s/^ *version *: *'\([0-9.]*\)'.*/\1/p" "$GG/libdrm/meson.build" | head -1)
  zstdver=$(awk '/#define ZSTD_VERSION_(MAJOR|MINOR|RELEASE) /{v=v (v?".":"") $3} END{print v}' "$GG/zstd/lib/zstd.h")
  [ -n "$drmver" ] && [ -n "$zstdver" ] || die "cannot read library versions"
  for f in "$HERE"/pkgconfig/*.pc.in; do
    n=$(basename "$f" .in)
    sed -e "s|@GFX@|$G|g" -e "s|@AUX@|$A|g" -e "s|@LIB@|$LIBDIR|g" -e "s|@GIT@|$GG|g" \
        -e "s|@SDK@|$PLATFORM_SDK|g" -e "s|@DRMVER@|$drmver|g" -e "s|@ZSTDVER@|$zstdver|g" \
        "$f" > "$PC/$n"
  done
}

write_cross() { # variant
  local v=$1 X=$W/build/$1/cross.ini
  arr() { local a out="" sep=""; for a in "$@"; do out+="$sep'${a//\'/\\\'}'"; sep=", "; done; echo "[$out]"; }
  {
    echo "[binaries]"
    echo "c = $(arr "$CC")"
    echo "cpp = $(arr "$CXX")"
    echo "ar = '$AR'"
    echo "nm = '$NM'"
    echo "strip = '$STRIP'"
    echo "pkg-config = '/usr/bin/pkg-config'"
    echo "[built-in options]"
    echo "c_args = $(arr "${COMMON_FLAGS[@]}")"
    echo "cpp_args = $(arr "${COMMON_FLAGS[@]}" "${CXX_ONLY[@]}")"
    echo "c_link_args = $(arr "${LINK_FLAGS[@]}")"
    # shared libraries in the order the image's driver lists them (DT_NEEDED)
    echo "cpp_link_args = $(arr "${LINK_FLAGS[@]}" "$W/build/$v/aux/libOpenglCodecCommon.so.unstripped" \
      "$LIBDIR/libbase.so" "$LIBDIR/libdrm.so" "$LIBDIR/libzstd.so" "$LIBDIR/libcutils.so" \
      "$LIBDIR/libhardware.so" "$LIBDIR/liblog.so" "$LIBDIR/libnativewindow.so" "$LIBDIR/libsync.so" \
      "$LIBDIR/libc++.so" "$LIBDIR/libc.so" "$LIBDIR/libm.so" "$LIBDIR/libdl.so" "$CXXDEMANGLE")"
    echo "[properties]"
    echo "pkg_config_libdir = '$W/build/$v/pkgconfig'"
    echo "needs_exe_wrapper = true"
    cat "$HERE/cross-x86_64-android.ini"
  } > "$X"
}

build_mesa() { # variant
  local v=$1 B=$W/build/$1/mesa
  write_pc "$v"; write_cross "$v"
  local re=""
  [ -f "$B/build.ninja" ] && re=--reconfigure   # incremental re-run of the same work dir
  "${MESON[@]}" setup $re "$B" "$W/src/$v/mesa3d" --cross-file "$W/build/$v/cross.ini" \
    $(grep -v '^#' "$HERE/driver-tree-options.txt") >&2
  ninja -C "$B" -j"$JOBS" src/gfxstream/guest/vulkan/vulkan.ranchu.so >&2
}

# ---------------------------------------------------------------------------
# Licence texts that go with the outputs (see licenses/README.txt here)
# ---------------------------------------------------------------------------
collect_licenses() {
  local L=$OUT/licenses S=$W/src/stock G=$W/git
  rm -rf "$L"; mkdir -p "$L"
  cp "$S/mesa3d/LICENSE"                 "$L/graphics-driver-tree.LICENSE.txt"
  for f in MIT Apache-2.0 BSL-1.0; do cp "$S/mesa3d/licenses/$f" "$L/graphics-driver-tree.$f.txt"; done
  # licence header of the bundled floating-point emulation code
  awk 'NR>1 && /\*\//{print; exit} {print}' "$S/mesa3d/src/util/softfloat.c" > "$L/softfloat.LICENSE.txt"
  cp "$S/gfxstream/LICENSE"              "$L/gles-vulkan-guest-tree.LICENSE.txt"
  cp "$S/gfxstream-egl/third_party/astc-encoder/LICENSE" "$L/astc-decoder.LICENSE.txt"
  cp "$G/clangpb/$CLANG_PLAT/NOTICE"     "$L/cxx-library-and-compiler-runtime.NOTICE.txt"
  cp "$G/bionic/libc/NOTICE"             "$L/c-library-start-files.NOTICE.txt"
  cp "$G/libdrm/LICENSE"                "$L/drm-library.LICENSE.txt"
  cp "$G/minigbm/LICENSE"                "$L/buffer-allocator-header.LICENSE.txt"
  cp "$G/zstd/LICENSE"                   "$L/zstd-header.LICENSE.txt"
  cp "$G/native/NOTICE"                  "$L/platform-headers.NOTICE.txt"
  cp "$HERE/licenses/README.txt"         "$L/README.txt"
}

# ---------------------------------------------------------------------------
# Optional machine-wide lock held only while compiling (BUILD_LOCK=<file>): the
# file is created exclusively; if it exists, wait and retry every 30 s. It is
# removed afterwards only if it still holds our own text.
LOCK_TEXT=""
lock_acquire() {
  [ -n "${BUILD_LOCK:-}" ] || return 0
  LOCK_TEXT="guest-drivers build started $(date -u +%Y-%m-%dT%H:%M:%SZ)"
  until ( set -o noclobber; printf '%s' "$LOCK_TEXT" > "$BUILD_LOCK" ) 2>/dev/null; do
    echo "lock $BUILD_LOCK busy, retrying in 30 s" >&2; sleep 30
    LOCK_TEXT="guest-drivers build started $(date -u +%Y-%m-%dT%H:%M:%SZ)"
  done
}
lock_release() {
  [ -n "${BUILD_LOCK:-}" ] && [ -n "$LOCK_TEXT" ] || return 0
  if [ "$(cat "$BUILD_LOCK" 2>/dev/null)" = "$LOCK_TEXT" ]; then rm -f "$BUILD_LOCK"; fi
  LOCK_TEXT=""
}
trap lock_release EXIT

main() {
  host_packages
  fetch_all
  setup_tools
  lock_acquire
  make_sysroot
  lock_release
  for v in stock patched; do
    log "variant: $v"
    # exported sources carry commit-time mtimes, so an old build tree would not
    # notice a revision change: rebuild from scratch whenever the inputs differ
    local stamp
    stamp=$(cat "${BASH_SOURCE[0]}" "$HERE"/*.patch "$HERE"/*.txt "$HERE"/*.ini "$HERE"/pkgconfig/* | sha256sum)
    if [ "$(cat "$W/build/$v/.inputs" 2>/dev/null)" != "$stamp" ]; then
      rm -rf "$W/build/$v"; mkdir -p "$W/build/$v"
    fi
    export_sources "$v"
    setup_flags "$v"
    gen_aux_ninja "$v"
    lock_acquire
    ninja -C "$W/build/$v/aux" -j"$JOBS" >&2
    build_mesa "$v"
    gen_egl_ninja "$v"
    ninja -C "$W/build/$v/egl" -j"$JOBS" >&2
    lock_release
    mkdir -p "$OUT/$v/lib64/hw" "$OUT/$v/lib64/egl"
    strip_minidebug "$W/build/$v/aux/libOpenglCodecCommon.so.unstripped" "$OUT/$v/lib64/libOpenglCodecCommon.so"
    strip_minidebug "$W/build/$v/mesa/src/gfxstream/guest/vulkan/vulkan.ranchu.so" "$OUT/$v/lib64/hw/vulkan.ranchu.so"
    strip_minidebug "$W/build/$v/egl/libEGL_emulation.so.unstripped" "$OUT/$v/lib64/egl/libEGL_emulation.so"
    strip_minidebug "$W/build/$v/egl/libGLESv2_emulation.so.unstripped" "$OUT/$v/lib64/egl/libGLESv2_emulation.so"
    echo "$stamp" > "$W/build/$v/.inputs"
  done
  collect_licenses
  (cd "$OUT" && find stock patched -type f -name '*.so' | sort | xargs sha256sum > SHA256SUMS)
  cat "$OUT/SHA256SUMS"
}

main "$@"; exit $?
