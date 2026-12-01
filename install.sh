#!/usr/bin/env bash
set -euo pipefail

REPO="sageajnz-create/PacBrowse"
SETUP_URL="https://github.com/${REPO}/releases/latest/download/PacBrowseSetup-linux-x86_64"
TAR_URL="https://github.com/${REPO}/releases/latest/download/PacBrowse-linux-x86_64.tar.gz"

echo "=== PacBrowse One-Step Installer (Linux / Bazzite) ==="

ensure_runtime_deps() {
    local bin_path="$1"
    local need_deps=0
    if command -v ldd >/dev/null 2>&1 && ldd "$bin_path" 2>/dev/null | grep -q "not found"; then
        echo "Missing required GTK3 / WebKit2GTK 4.1 runtime libraries:"
        ldd "$bin_path" 2>/dev/null | grep "not found" || true
        need_deps=1
    elif command -v gst-inspect-1.0 >/dev/null 2>&1 && ! gst-inspect-1.0 fakevideosink >/dev/null 2>&1; then
        echo "Missing GStreamer media/audio plugins for WebKit2GTK..."
        need_deps=1
    fi
    if [ "$need_deps" -eq 0 ]; then
        return 0
    fi

    echo "Installing runtime prerequisites..."

    if command -v apt-get >/dev/null 2>&1; then
        sudo apt-get update
        sudo apt-get install -y libwebkit2gtk-4.1-0 libgtk-3-0 libsoup-3.0-0 gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-plugins-bad
    elif command -v pacman >/dev/null 2>&1; then
        sudo pacman -S --needed --noconfirm webkit2gtk-4.1 gtk3 libsoup3 gst-plugins-base gst-plugins-good gst-plugins-bad
    elif command -v zypper >/dev/null 2>&1; then
        sudo zypper install -y libwebkit2gtk-4_1-0 libgtk-3-0 libsoup-3_0-0 gstreamer-plugins-base gstreamer-plugins-good gstreamer-plugins-bad
    elif command -v dnf >/dev/null 2>&1 && ! command -v rpm-ostree >/dev/null 2>&1; then
        sudo dnf install -y webkit2gtk4.1 gtk3 libsoup3 gstreamer1-plugins-base gstreamer1-plugins-good gstreamer1-plugins-bad-free
    elif command -v rpm-ostree >/dev/null 2>&1; then
        echo "Immutable Fedora/OSTree detected. Install missing runtime libraries with:"
        echo "  rpm-ostree install webkit2gtk4.1 gtk3 libsoup3"
        exit 1
    else
        echo "Unsupported package manager. Please install WebKit2GTK 4.1, GTK3, and libsoup3 manually."
        exit 1
    fi
}

INSTALL_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/PacBrowse"

if [ -f "$INSTALL_DIR/profiles/browser_data.json" ] && [ -f "$INSTALL_DIR/pacbrowse" ]; then
    TMP_TAR="/tmp/PacBrowse-linux-x86_64.tar.gz"
    echo "Existing PacBrowse install detected at $INSTALL_DIR — updating in-place (preserving profiles/)..."
    curl -fL --progress-bar "$TAR_URL" -o "$TMP_TAR"
    tar -xzf "$TMP_TAR" -C "$INSTALL_DIR" ./pacbrowse ./icon.png 2>/dev/null || tar -xzf "$TMP_TAR" -C "$INSTALL_DIR" pacbrowse icon.png
    chmod +x "$INSTALL_DIR/pacbrowse"
    rm -f "$TMP_TAR"
    ensure_runtime_deps "$INSTALL_DIR/pacbrowse"
    echo "Updated PacBrowse! Your claimed profile and bookmarks were preserved."
elif [ -n "${DISPLAY:-}" ] || [ -n "${WAYLAND_DISPLAY:-}" ]; then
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
