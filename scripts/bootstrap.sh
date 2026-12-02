#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

if ! command -v cargo >/dev/null 2>&1; then
  if [ -f "$HOME/.cargo/env" ]; then
    # shellcheck disable=SC1091
    source "$HOME/.cargo/env"
  fi
fi

if ! command -v cargo >/dev/null 2>&1; then
  echo "[bootstrap] Installing Rust toolchain (minimal)..."
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
  # shellcheck disable=SC1091
  source "$HOME/.cargo/env"
fi

echo "[bootstrap] Rust version: $(rustc --version)"
cd "$ROOT_DIR"
# dsh-mobile-tauri se excluye: el crate de Tauri requiere las librerías de
# escritorio (GTK/WebKit) que no están disponibles en un host Linux mínimo.
cargo test --workspace --exclude dsh-mobile-tauri
