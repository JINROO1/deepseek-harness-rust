#!/usr/bin/env bash
set -euo pipefail

# Descarga y prepara un minirootfs de Alpine Linux (aarch64) para dsh-proot en Android 15/16.
ALPINE_VERSION="${ALPINE_VERSION:-3.20.3}"
ARCH="${ARCH:-aarch64}"
OUT_DIR="${1:-/home/user/dsh-rust/apps/mobile/src-tauri/assets/rootfs}"

TARBALL="alpine-minirootfs-${ALPINE_VERSION}-${ARCH}.tar.gz"
URL="https://dl-cdn.alpinelinux.org/alpine/v3.20/releases/${ARCH}/${TARBALL}"

mkdir -p "$OUT_DIR"
echo "[prepare-rootfs] Descargando $URL..."
curl -fsSL "$URL" -o "/tmp/${TARBALL}"

echo "[prepare-rootfs] Extrayendo en $OUT_DIR..."
tar -xzf "/tmp/${TARBALL}" -C "$OUT_DIR"
rm -f "/tmp/${TARBALL}"

echo "[prepare-rootfs] Listo: $OUT_DIR"
