#!/usr/bin/env bash
set -euo pipefail

# Compilación cruzada para Android 15/16 (aarch64-linux-android)
# Requiere Android NDK r27+ con soporte de alineación de página de 16 KB.
#
#   scripts/build-android.sh         -> cargo check (16 KB page size)
#   scripts/build-android.sh --apk   -> APK de depuración con Tauri v2
#                                       (requiere NDK_HOME/ANDROID_NDK_HOME, ANDROID_HOME y Java 21)

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

if ! command -v rustup >/dev/null 2>&1; then
  # shellcheck disable=SC1091
  source "$HOME/.cargo/env"
fi

rustup target add aarch64-linux-android

if [ "${1:-}" = "--apk" ]; then
  if [ -z "${NDK_HOME:-}" ] && [ -z "${ANDROID_NDK_HOME:-}" ]; then
    echo "[build-android] Define NDK_HOME (o ANDROID_NDK_HOME) apuntando al Android NDK r27+." >&2
    exit 1
  fi

  echo "[build-android] Generando APK (Tauri v2, aarch64, debug, 16 KB page size)..."
  cd "$ROOT_DIR/apps/mobile"
  npm ci

  # El CLI de Tauri sólo reenvía PATH (no CC_*) al proceso de Cargo, y cc-rs
  # autodetecta el compilador de Android buscando `aarch64-linux-android*-clang`
  # en el PATH (necesario para ring/rustls).
  NDK_DIR="${NDK_HOME:-${ANDROID_NDK_HOME:-}}"
  NDK_BIN="$NDK_DIR/toolchains/llvm/prebuilt/linux-x86_64/bin"
  if [ -d "$NDK_BIN" ]; then
    export PATH="$NDK_BIN:$PATH"
  else
    echo "[build-android] Aviso: no se encontró $NDK_BIN; los crates con código C pueden fallar." >&2
  fi

  # 16 KB page size: se añade a los link-args que genera el CLI de Tauri.
  # CARGO_ENCODED_RUSTFLAGS tiene prioridad sobre CARGO_TARGET_*_RUSTFLAGS en Cargo.
  export CARGO_ENCODED_RUSTFLAGS="-Clink-arg=-landroid"$'\x1f'"-Clink-arg=-llog"$'\x1f'"-Clink-arg=-lOpenSLES"$'\x1f'"-C"$'\x1f'"link-arg=-Wl,-z,max-page-size=16384"

  npx tauri android init --ci --skip-targets-install
  npx tauri android build --target aarch64 --debug --apk --ci

  apk="$(find src-tauri/gen/android/app/build/outputs/apk -name '*.apk' | sort | sed -n '1p')"
  echo "[build-android] APK: $ROOT_DIR/apps/mobile/$apk"
  exit 0
fi

export RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
echo "[build-android] Verificando compilación para aarch64-linux-android (16KB page size)..."
cd "$ROOT_DIR"

# cc-rs autodetecta el compilador de Android por PATH (ring/rustls).
NDK_DIR="${NDK_HOME:-${ANDROID_NDK_HOME:-}}"
NDK_BIN="$NDK_DIR/toolchains/llvm/prebuilt/linux-x86_64/bin"
if [ -d "$NDK_BIN" ]; then
  export PATH="$NDK_BIN:$PATH"
fi

cargo check --target aarch64-linux-android -p dsh-core -p dsh-agent -p dsh-plugin-host -p dsh-proot -p dsh-mcp
