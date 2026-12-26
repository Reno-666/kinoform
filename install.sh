#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PREFIX="${HOME}/.local"
BIN_DIR="${PREFIX}/bin"
APP_DIR="${PREFIX}/share/applications"
ICON_DIR="${PREFIX}/share/icons/hicolor"

echo "==> Building Kinoform (release)..."
cargo build --release --manifest-path "${ROOT_DIR}/Cargo.toml"

echo "==> Installing binary to ${BIN_DIR}/kinoform"
mkdir -p "${BIN_DIR}" "${APP_DIR}"
install -m 755 "${ROOT_DIR}/target/release/kinoform" "${BIN_DIR}/kinoform"

echo "==> Installing application icons..."
mkdir -p "${ICON_DIR}/scalable/apps"
install -m 644 "${ROOT_DIR}/assets/icons/kinoform.svg" "${ICON_DIR}/scalable/apps/kinoform.svg"
for size in 16 32 48 64 128 256 512; do
  if [[ -f "${ROOT_DIR}/assets/icons/hicolor/${size}x${size}/apps/kinoform.png" ]]; then
    mkdir -p "${ICON_DIR}/${size}x${size}/apps"
    install -m 644 "${ROOT_DIR}/assets/icons/hicolor/${size}x${size}/apps/kinoform.png" \
      "${ICON_DIR}/${size}x${size}/apps/kinoform.png"
  fi
done

echo "==> Installing desktop entry..."
sed "s|Exec=kinoform|Exec=${BIN_DIR}/kinoform|g" "${ROOT_DIR}/assets/kinoform.desktop" > "${APP_DIR}/kinoform.desktop"
chmod 644 "${APP_DIR}/kinoform.desktop"

command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "${APP_DIR}" || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -f -t "${ICON_DIR}" || true

echo ""
echo "Kinoform installed successfully!"
echo "  Launch desktop app : ${BIN_DIR}/kinoform"
echo "  Run MCP server     : ${BIN_DIR}/kinoform --mcp"
echo "  Run in browser     : ${BIN_DIR}/kinoform --web"
