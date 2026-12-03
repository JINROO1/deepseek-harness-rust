#!/usr/bin/env bash
set -euo pipefail

# Descarga y prepara Ubuntu Base (arm64) para dsh-proot en Android 15/16.
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
UBUNTU_VERSION="${UBUNTU_VERSION:-24.04.3}"
ARCH="${ARCH:-arm64}"
OUT_DIR="${1:-$ROOT_DIR/apps/mobile/src-tauri/assets/rootfs}"

TARBALL="ubuntu-base-${UBUNTU_VERSION}-base-${ARCH}.tar.gz"
URL="https://cdimage.ubuntu.com/ubuntu-base/releases/24.04/release/${TARBALL}"

rm -rf "$OUT_DIR"
mkdir -p "$OUT_DIR"
echo "[prepare-rootfs] Descargando $URL..."
curl -fsSL "$URL" -o "/tmp/${TARBALL}"

echo "[prepare-rootfs] Extrayendo Ubuntu Base en $OUT_DIR..."
if command -v sudo >/dev/null 2>&1; then
  sudo tar --no-same-owner --exclude='dev/*' -xzf "/tmp/${TARBALL}" -C "$OUT_DIR"
else
  tar --no-same-owner --exclude='dev/*' -xzf "/tmp/${TARBALL}" -C "$OUT_DIR"
fi
rm -f "/tmp/${TARBALL}"

echo "[prepare-rootfs] Listo (Ubuntu ${UBUNTU_VERSION} ${ARCH}): $OUT_DIR"
