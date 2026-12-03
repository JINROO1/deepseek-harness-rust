#!/usr/bin/env bash
set -euo pipefail

# Compila PRoot (v5.1.107.104) y su loader para Android arm64-v8a con alineación de
# páginas de 16 KB (Android 15/16) y los instala como `libproot.so` y
# `libproot_loader.so` en `apps/mobile/src-tauri/gen/android/app/src/main/jniLibs/arm64-v8a/`.

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
NDK_HOME="${NDK_HOME:-${ANDROID_NDK_HOME:-}}"
if [ -z "$NDK_HOME" ]; then
  echo "ERROR: NDK_HOME / ANDROID_NDK_HOME no está definido" >&2
  exit 1
fi

TOOLCHAIN="$NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
CC="$TOOLCHAIN/aarch64-linux-android24-clang"
AR="$TOOLCHAIN/llvm-ar"
STRIP="$TOOLCHAIN/llvm-strip"
OBJCOPY="$TOOLCHAIN/llvm-objcopy"
OBJDUMP="$TOOLCHAIN/llvm-objdump"
READELF="$TOOLCHAIN/llvm-readelf"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

echo ">>> Descargando termux/proot v5.1.107.104..."
curl -fsSL "https://github.com/termux/proot/archive/refs/tags/v5.1.107.104.tar.gz" -o "$WORK/proot.tar.gz"
tar -xzf "$WORK/proot.tar.gz" -C "$WORK"
PROOT_SRC="$WORK/proot-5.1.107.104"

echo ">>> Descargando talloc y libandroid-shmem (fuentes autocontenidos)..."
curl -fsSL "https://github.com/LinuxDroidapp/proot/archive/refs/heads/master.tar.gz" -o "$WORK/deps.tar.gz"
tar -xzf "$WORK/deps.tar.gz" -C "$WORK"
DEPS_SRC="$WORK/proot-master/third_party"

mkdir -p "$WORK/sysroot/lib" "$WORK/sysroot/include"

echo ">>> Compilando libtalloc.a..."
"$CC" -fPIC -O2 -D_GNU_SOURCE -D__STDC_WANT_LIB_EXT1__=1 \
  -DTALLOC_BUILD_VERSION_MAJOR=2 -DTALLOC_BUILD_VERSION_MINOR=5 -DTALLOC_BUILD_VERSION_RELEASE=0 \
  -Wno-implicit-function-declaration -Wno-incompatible-function-pointer-types \
  -I"$DEPS_SRC/talloc" -c "$DEPS_SRC/talloc/talloc.c" -o "$WORK/talloc.o"
"$AR" rcs "$WORK/sysroot/lib/libtalloc.a" "$WORK/talloc.o"
cp "$DEPS_SRC/talloc/talloc.h" "$WORK/sysroot/include/"

echo ">>> Compilando libandroid-shmem.a..."
"$CC" -fPIC -O2 -D_PATH_TMP=\"/data/data/com.dsh.mobile/cache/\" \
  -Wno-implicit-function-declaration -Wno-incompatible-function-pointer-types \
  -I"$DEPS_SRC/libandroid-shmem" -c "$DEPS_SRC/libandroid-shmem/shmem.c" -o "$WORK/shmem.o"
"$AR" rcs "$WORK/sysroot/lib/libandroid-shmem.a" "$WORK/shmem.o"

echo ">>> Compilando proot + loader (arm64, 16 KB page size)..."
cd "$PROOT_SRC/src"

make -j"$(nproc)" -f GNUmakefile \
  CC="$CC" \
  LD="$CC" \
  AR="$AR" \
  STRIP="$STRIP" \
  OBJCOPY="$OBJCOPY" \
  OBJDUMP="$OBJDUMP" \
  PROOT_WITH_LIBANDROID_SHMEM=true \
  PROOT_UNBUNDLE_LOADER="/data/data/com.dsh.mobile/lib" \
  CPPFLAGS="-D_FILE_OFFSET_BITS=64 -D_GNU_SOURCE -DARG_MAX=131072 -DVERSION=\\\"5.1.107.104\\\" -DWITH_LIBANDROID_SHMEM -DPROOT_UNBUNDLE_LOADER=\\\"/data/data/com.dsh.mobile/lib\\\" -I. -I$WORK/sysroot/include" \
  CFLAGS="-Wall -Wextra -O2 -Wno-implicit-function-declaration -Wno-incompatible-function-pointer-types" \
  LOADER_LDFLAGS="-static -nostdlib -Wl,--build-id=none,--rosegment,-Ttext=0x5400000000,-z,noexecstack,-z,max-page-size=16384" \
  LDFLAGS="-L$WORK/sysroot/lib -ltalloc -landroid-shmem -llog -landroid -Wl,-z,noexecstack -Wl,-z,max-page-size=16384"

OUT_DIR="$ROOT_DIR/apps/mobile/src-tauri/gen/android/app/src/main/jniLibs/arm64-v8a"
mkdir -p "$OUT_DIR"
cp "$PROOT_SRC/src/proot" "$OUT_DIR/libproot.so"
cp "$PROOT_SRC/src/loader/loader" "$OUT_DIR/libproot_loader.so"
"$STRIP" "$OUT_DIR/libproot.so" "$OUT_DIR/libproot_loader.so" || true
chmod 0755 "$OUT_DIR/libproot.so" "$OUT_DIR/libproot_loader.so"

echo ">>> Verificando alineación 16 KB:"
for bin in "$OUT_DIR/libproot.so" "$OUT_DIR/libproot_loader.so"; do
  aligns="$("$READELF" -lW "$bin" | awk '$1=="LOAD"{print $NF}' | sort -u | tr '\n' ' ')"
  echo "  $(basename "$bin"): LOAD align = $aligns"
  for a in $aligns; do
    if [ "$((a))" -lt 16384 ]; then
      echo "ERROR: $(basename "$bin") tiene un segmento LOAD con align=$a (< 16384)" >&2
      exit 1
    fi
  done
done
