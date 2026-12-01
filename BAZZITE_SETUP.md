# PacBrowse — Bazzite / Linux Build & Packaging Handoff

When opening this project from **Bazzite**, everything is already configured to build the Linux browser binary and all-in-one GUI installer.

## Quick Build (in Bazzite)
Because Bazzite has an immutable host filesystem, build inside a Fedora `toolbox` or `distrobox`:

```bash
toolbox enter   # or: distrobox enter
sudo dnf install -y rust cargo gtk3-devel webkit2gtk4.1-devel libsoup3-devel pkg-config
chmod +x build-linux.sh
./build-linux.sh
```

## Outputs
`build-linux.sh` will compile `pacbrowse` and `pacbrowse-setup` in release mode and generate:
- `dist/PacBrowseSetup-linux-x86_64` — all-in-one themed GUI installer (embeds `pacbrowse`, detects `~/.config` & Flatpak `~/.var/app` browsers for bookmark import, creates `.desktop` shortcuts)
- `dist/PacBrowse-linux-x86_64.tar.gz` — portable Linux archive (`pacbrowse`, `PacBrowseSetup`, `icon.png`)

## Notes for the Agent in Bazzite
- Verify `cargo test` passes on Linux.
- Ensure `dist/PacBrowseSetup-linux-x86_64` and `dist/PacBrowse-linux-x86_64.tar.gz` are built cleanly, and test launching `PacBrowseSetup-linux-x86_64`.
- Keep the user's personal `profiles/` directory excluded from any packaged release.
