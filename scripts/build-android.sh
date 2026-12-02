#!/usr/bin/env bash
set -euo pipefail

# Compilación cruzada para Android 15/16 (aarch64-linux-android)
# Requiere Android NDK r27+ con soporte de alineación de página de 16 KB.

if ! command -v rustup >/dev/null 2>&1; then
  source "$HOME/.cargo/env"
fi

rustup target add aarch64-linux-android

export RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
echo "[build-android] Verificando compilación para aarch64-linux-android (16KB page size)..."
cd /home/user/dsh-rust
cargo check --target aarch64-linux-android -p dsh-core -p dsh-agent -p dsh-plugin-host -p dsh-proot -p dsh-mcp
