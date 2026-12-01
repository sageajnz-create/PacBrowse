#!/usr/bin/env bash
set -euo pipefail

echo "=== PacBrowse Linux / Bazzite Builder ==="
echo "Checking dependencies (gtk3, webkit2gtk-4.1, rustc/cargo)..."

if ! command -v cargo >/dev/null 2>&1; then
    echo "Rust/Cargo not found. On Bazzite, run inside a Fedora toolbox/distrobox:"
    echo "  toolbox enter   # or distrobox enter"
    echo "  sudo dnf install -y rust cargo gtk3-devel webkit2gtk4.1-devel libsoup3-devel pkg-config"
    exit 1
fi

if ! pkg-config --exists webkit2gtk-4.1 gtk+-3.0; then
    echo "Missing GTK3 / WebKit2GTK 4.1 dev libraries."
    echo "On Fedora / Bazzite toolbox run:"
    echo "  sudo dnf install -y gtk3-devel webkit2gtk4.1-devel libsoup3-devel pkg-config"
    exit 1
fi

echo "Building PacBrowse browser (release)..."
cargo build --release --bin pacbrowse

echo "Building PacBrowse all-in-one setup (release)..."
cargo build --release --bin pacbrowse-setup

mkdir -p dist
cp target/release/pacbrowse-setup dist/PacBrowseSetup-linux-x86_64
chmod +x dist/PacBrowseSetup-linux-x86_64

PKG_DIR="dist/pacbrowse-linux-pkg"
rm -rf "$PKG_DIR"
mkdir -p "$PKG_DIR"
cp target/release/pacbrowse "$PKG_DIR/pacbrowse"
cp target/release/pacbrowse-setup "$PKG_DIR/PacBrowseSetup"
cp assets/icon.png "$PKG_DIR/icon.png"
chmod +x "$PKG_DIR/pacbrowse" "$PKG_DIR/PacBrowseSetup"
tar -czf dist/PacBrowse-linux-x86_64.tar.gz -C "$PKG_DIR" .
rm -rf "$PKG_DIR"

echo ""
echo "Done! Linux artifacts created:"
echo "  dist/PacBrowseSetup-linux-x86_64   (all-in-one GUI installer)"
echo "  dist/PacBrowse-linux-x86_64.tar.gz (portable archive)"
