# PacBrowse

<p align="center">
  <img src="assets/icon.png" alt="PacBrowse Icon" width="96" />
</p>

A blazingly fast, lightweight native web browser built with Rust (`tao` + `wry` — Edge WebView2 on Windows, native Wayland/X11 GTK3 + WebKit2GTK 4.1 on Linux/Bazzite) featuring a built-in old-school Pac-Man arcade game and a one-click Ghost-Shield AdBlocker.

🌐 **Landing Page & Downloads**: https://sageajnz-create.github.io/PacBrowse/

## One-Step Install

### Linux / Bazzite (x86_64)
```bash
curl -fsSL https://raw.githubusercontent.com/sageajnz-create/PacBrowse/main/install.sh | bash
```
Or download [`PacBrowseSetup-linux-x86_64`](https://github.com/sageajnz-create/PacBrowse/releases/latest/download/PacBrowseSetup-linux-x86_64) / [`PacBrowse-linux-x86_64.tar.gz`](https://github.com/sageajnz-create/PacBrowse/releases/latest/download/PacBrowse-linux-x86_64.tar.gz) directly from [Releases](https://github.com/sageajnz-create/PacBrowse/releases/latest).

### Windows 10 / 11 (x64)
```powershell
irm https://raw.githubusercontent.com/sageajnz-create/PacBrowse/main/install.ps1 | iex
```
Or download [`PacBrowseSetup.exe`](https://github.com/sageajnz-create/PacBrowse/releases/latest/download/PacBrowseSetup.exe) directly from [Releases](https://github.com/sageajnz-create/PacBrowse/releases/latest).

## Features

- **Old-School Pac-Man Built-In**:
  - Appears right under the search bar on the New Tab page (`pacbrowse://newtab`) and automatically when offline (`pacbrowse://offline`) with a **Retry** button.
  - **Click to Play**: Use **Arrow Keys** or **WASD** to move, **Space / P** to pause, **R** to restart, **M** to mute/unmute retro Web Audio sound effects, or use the on-screen **D-Pad**.
  - Persistent High Score, customizable Pac-Man style, `.pacbrowse` save export/import, and optional global leaderboard.
- **Full Browser Functionality**:
  - Multi-tab browsing (`Ctrl+T`, `Ctrl+W`, `Ctrl+Shift+T` to reopen closed tabs, `Ctrl+Left`/`Ctrl+Right` to switch tabs).
  - Smart Omnibox (`Esc` / `Ctrl+L` to focus/unfocus) with Google, DuckDuckGo, Bing, and Brave search.
  - Bookmarks bar & Bookmarks manager (`pacbrowse://bookmarks`, `Ctrl+D`), History (`pacbrowse://history`, `Ctrl+H`), Downloads (`pacbrowse://downloads`, `Ctrl+J`), Find in page (`Ctrl+F`), and Zoom (`Ctrl++`, `Ctrl+-`, `Ctrl+0`).
- **Built-in Ghost-Shield AdBlock**:
  - One-click toolbar toggle with live blocked-requests counter.
  - Network-level request blocking + cosmetic ad-slot hiding + YouTube in-page/video ad skipping + per-domain whitelist & custom rules in `pacbrowse://settings`.

## Build from Source

### Linux / Bazzite
See [BAZZITE_SETUP.md](BAZZITE_SETUP.md):
```bash
sudo dnf install -y rust cargo gtk3-devel webkit2gtk4.1-devel libsoup3-devel pkg-config
chmod +x build-linux.sh
./build-linux.sh
```

### Windows
```powershell
cargo build --release --bin pacbrowse
cargo build --release --bin pacbrowse-setup
cargo test
```

## Optional Global Leaderboard Server

Deploy [server/worker.js](server/worker.js) to Cloudflare Workers (free tier):
```bash
cd server
npx wrangler kv namespace create PACBROWSE_KV
# Paste the returned KV id into server/wrangler.toml
npx wrangler deploy
```
Then paste your deployed `https://...workers.dev` URL into **Global Leaderboard Server URL** in `pacbrowse://settings`.
