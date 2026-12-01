#!/usr/bin/env bash
set -euo pipefail

REPO="sageajnz-create/PacBrowse"
SETUP_URL="https://github.com/${REPO}/releases/latest/download/PacBrowseSetup-linux-x86_64"
TAR_URL="https://github.com/${REPO}/releases/latest/download/PacBrowse-linux-x86_64.tar.gz"

echo "=== PacBrowse One-Step Installer (Linux / Bazzite) ==="

if [ -n "${DISPLAY:-}" ] || [ -n "${WAYLAND_DISPLAY:-}" ]; then
    TMP_SETUP="/tmp/PacBrowseSetup-linux-x86_64"
    echo "Downloading PacBrowse Setup..."
    curl -fL --progress-bar "$SETUP_URL" -o "$TMP_SETUP"
    chmod +x "$TMP_SETUP"
    echo "Launching PacBrowse Setup..."
    exec "$TMP_SETUP"
else
    INSTALL_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/PacBrowse"
    APP_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
    TMP_TAR="/tmp/PacBrowse-linux-x86_64.tar.gz"

    echo "No display detected; installing headlessly to $INSTALL_DIR..."
    mkdir -p "$INSTALL_DIR/profiles/saves" "$APP_DIR"
    curl -fL --progress-bar "$TAR_URL" -o "$TMP_TAR"
    tar -xzf "$TMP_TAR" -C "$INSTALL_DIR"
    chmod +x "$INSTALL_DIR/pacbrowse"
    rm -f "$TMP_TAR"

    cat > "$APP_DIR/pacbrowse.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=PacBrowse
Exec=$INSTALL_DIR/pacbrowse
Icon=$INSTALL_DIR/icon.png
Categories=Network;WebBrowser;
Terminal=false
EOF
    echo "Installed PacBrowse to $INSTALL_DIR"
fi
