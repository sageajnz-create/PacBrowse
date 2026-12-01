#!/usr/bin/env bash
set -euo pipefail

REPO="sageajnz-create/PacBrowse"
SETUP_URL="https://github.com/${REPO}/releases/latest/download/PacBrowseSetup-linux-x86_64"
TAR_URL="https://github.com/${REPO}/releases/latest/download/PacBrowse-linux-x86_64.tar.gz"

echo "=== PacBrowse One-Step Installer (Linux / Bazzite) ==="

ensure_runtime_deps() {
    local bin_path="$1"
    if ! command -v ldd >/dev/null 2>&1; then
        return 0
    fi
    if ! ldd "$bin_path" 2>/dev/null | grep -q "not found"; then
        return 0
    fi

    echo "Missing required GTK3 / WebKit2GTK 4.1 runtime libraries:"
    ldd "$bin_path" 2>/dev/null | grep "not found" || true
    echo "Installing runtime prerequisites..."

    if command -v apt-get >/dev/null 2>&1; then
        sudo apt-get update
        sudo apt-get install -y libwebkit2gtk-4.1-0 libgtk-3-0 libsoup-3.0-0
    elif command -v pacman >/dev/null 2>&1; then
        sudo pacman -S --needed --noconfirm webkit2gtk-4.1 gtk3 libsoup3
    elif command -v zypper >/dev/null 2>&1; then
        sudo zypper install -y libwebkit2gtk-4_1-0 libgtk-3-0 libsoup-3_0-0
    elif command -v dnf >/dev/null 2>&1 && ! command -v rpm-ostree >/dev/null 2>&1; then
        sudo dnf install -y webkit2gtk4.1 gtk3 libsoup3
    elif command -v rpm-ostree >/dev/null 2>&1; then
        echo "Immutable Fedora/OSTree detected. Install missing runtime libraries with:"
        echo "  rpm-ostree install webkit2gtk4.1 gtk3 libsoup3"
        exit 1
    else
        echo "Unsupported package manager. Please install WebKit2GTK 4.1, GTK3, and libsoup3 manually."
        exit 1
    fi
}

if [ -n "${DISPLAY:-}" ] || [ -n "${WAYLAND_DISPLAY:-}" ]; then
    TMP_SETUP="/tmp/PacBrowseSetup-linux-x86_64"
    echo "Downloading PacBrowse Setup..."
    curl -fL --progress-bar "$SETUP_URL" -o "$TMP_SETUP"
    chmod +x "$TMP_SETUP"
    ensure_runtime_deps "$TMP_SETUP"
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
    ensure_runtime_deps "$INSTALL_DIR/pacbrowse"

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
