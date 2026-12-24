# GridCade

<p align="center">
  <img src="assets/icon.png" alt="GridCade Icon" width="96" />
</p>

<p align="center">
  <strong>Blazingly fast, lightweight native web browser with built-in Pac-Man, Neon Invaders, Chess &amp; Ghost-Shield AdBlock</strong><br>
  <em>(formerly PacBrowse — internal IDs, <code>pacbrowse://</code> URLs, and <code>.pacbrowse</code> saves remain 100% compatible)</em><br>
  Edge WebView2 on Windows &bull; Native Wayland/X11 GTK3 + WebKit2GTK 4.1 on Linux/Bazzite &bull; Android &amp; Android TV
</p>

<p align="center">
  <img src="docs/showcase.jpg" alt="GridCade Showcase — Pac-Man, Chess, and Neon Invaders" width="720" />
</p>

🌐 **Landing Page & Downloads**: https://sageajnz-create.github.io/PacBrowse/  
📦 **Latest Release**: https://github.com/sageajnz-create/PacBrowse/releases/latest

---

## One-Step Install

### Windows 10 / 11 (x64)
```powershell
irm https://raw.githubusercontent.com/sageajnz-create/PacBrowse/main/install.ps1 | iex
```
Or download [`PacBrowseSetup.exe`](https://github.com/sageajnz-create/PacBrowse/releases/latest/download/PacBrowseSetup.exe) (GUI installer) or [`pacbrowse-windows-x86_64.exe`](https://github.com/sageajnz-create/PacBrowse/releases/latest/download/pacbrowse-windows-x86_64.exe) (portable) from [Releases](https://github.com/sageajnz-create/PacBrowse/releases/latest).

### Linux / Bazzite (x86_64)
```bash
curl -fsSL https://raw.githubusercontent.com/sageajnz-create/PacBrowse/main/install.sh | bash
```
Or download [`PacBrowseSetup-linux-x86_64`](https://github.com/sageajnz-create/PacBrowse/releases/latest/download/PacBrowseSetup-linux-x86_64) or [`PacBrowse-linux-x86_64.tar.gz`](https://github.com/sageajnz-create/PacBrowse/releases/latest/download/PacBrowse-linux-x86_64.tar.gz) from [Releases](https://github.com/sageajnz-create/PacBrowse/releases/latest).

### Android (APK)
Download [`PacBrowse-android.apk`](https://github.com/sageajnz-create/PacBrowse/releases/latest/download/PacBrowse-android.apk) from [Releases](https://github.com/sageajnz-create/PacBrowse/releases/latest) and install it on Android 8.0+ (API 26+), phones, tablets, or **Android TV**. Includes full multi-tab browsing, Ghost-Shield AdBlock, Chrome-style Downloads, touch + D-Pad/controller controls for Pac-Man, Neon Invaders and Chess, 4-channel Sound Mixer, and `.pacbrowse` save import/export (display name **GridCade**, package ID `com.pacbrowse.app` preserved for seamless updates).

---

## Features

### 🕹️ Built-In Arcade Pac-Man (Full Championship Edition DX+ Parity)
- **7 Playable Modes**: `SCORE ATTACK 5m` (default), `SCORE ATTACK 10m`, `TIME TRIAL` (race to clear 10 fruit waves on a centisecond stopwatch), `GHOST COMBO` (40-ghost mega-trains & extra power pellets), `DARKNESS` (dynamic spotlight mask), `FREE MODE` (no timer, infinite lives & recharging bombs), and `CLASSIC` (endless original 1980 rules).
- **10 Curated Courses with Dual-Half Morphing Mazes**: `CHAMPIONSHIP II`, `HIGHWAY` (triple wrap tunnels), `JUNCTION`, `SPIRAL`, `MANHATTAN`, `DUNGEON`, `CHAMPIONSHIP I`, `HALF` (ultra-compact neon arena), `MOUNTAIN`, and `BIG EATER` — each with 6 distinct half-maze patterns (`17×27` grid with invariant ghost house & center spine). Clear one half to launch a comet-arc Side Fruit; eat it to trigger a stereo-panned neon `MapChangeLine` sweep that morphs that half into a fresh pattern.
- **5 Selectable Visual Skins**: `GridCade PCB` (5 animated circuit/ASCII worlds), `Neon DX+` (glowing vector rails & HSV power-up waves), `Retro 1980`, `Chrome Pop`, and `Vector Laser`.
- **4 Dynamic Procedural BGM Tracks + Original WAVs**: `DX+ Electro` (132 → 182 BPM scaling with Speed Rank, overdrive, and frightened loops), `Synthwave`, `Hyper Chip`, and `Classic Sirens` — all routed through the unified **Arcade Options** dropdown alongside CRT Scanlines, Turbo Speed, and mobile Joystick toggle.
- **Complete DX+ Mechanics**: Sleeping emerald ghosts with lightning join tethers, up to 40-ghost breadcrumb trains, analog ghost eye tracking, progressive hit-stop compression (`400 → 3200` chains), Auto-Slow bullet time, Pac-Bombs (`B` / `Shift` / `X`), Wall Sparks with corner-exit speed boosts, Speed Rank `1–50`, and detailed Rank Grade (`S–E`) results cards.

### 🚀 Neon Invaders
- **Full arcade shooter** with escalating waves, bosses (with trailing damage bar), plasma power-ups, heat/overheat management, rapid-kill **streak multipliers** (`×2 / ×3 / ×4`), expanding shockwave rings, muzzle flash blooms, pulsing pickup beacons, and a separate global leaderboard.
- **Painted enemy flock**: Scout, Armored, Dive-bomber and the Cyber-Hen Dreadnought boss load as raster sprites (`assets/art/enemy-*.webp`) over the procedural vector fallback — see [`docs/neon-invaders-enemy-art.md`](docs/neon-invaders-enemy-art.md) for replacement-art prompts and processing.
- **Plays everywhere Pac-Man does**: New Tab and Offline pages, switchable from the arcade tab bar.
- **Keyboard, controller & touch**: Arrows/WASD to move, Space/Z to fire, P/Esc to pause, R to restart; on Android the right side becomes a dedicated **FIRE** button.
- **Android TV ready**: D-pad movement, remote/gamepad support, and auto-fire on TV so a remote alone is enough to play.

### ♟ Chess
- **Full-rules chess against a built-in AI**: castling, en passant, promotion (choose Q/R/B/N), check, checkmate, stalemate, fifty-move, threefold repetition and insufficient-material draws.
- **Three AI levels** (Easy / Normal / Hard) with alpha-beta search, quiescence and position-history awareness - cycle with `D` or the on-screen AI pill.
- **Hand-drawn arcade cabinet visuals & tactile audio**: obsidian-and-gold board, custom vector pieces, gliding motion trails, capture & check rings, smoothly eased material meter, promotion tray, and wood/marble procedural piece acoustics. Optional painted art layers on top with a procedural fallback.
- **Keyboard, D-pad, controller & touch**: click/tap to select and move (drag works too), arrows move the board cursor, `Enter` selects, `P` pauses, `R` restarts, `U` undoes, `H` hints.
- **Separate global leaderboard** and `.pacbrowse` save support alongside Pac-Man and Invaders.

### 🌐 Tidy Dropdown-First Chrome-Parity Browsing
- **Clean Toolbar**: Compact nav bar with Ghost-Shield AdBlock pill (including a live emerald WireGuard VPN dot), pinned extensions & puzzle dropdown, Work/Arcade toggle, Downloads dropdown with live progress ring, and the **GridCade Menu** housing Tabs, Bookmarks, History, Find in Page, WireGuard VPN toggle, Extensions, Appearance, and Settings.
- **Animated Loading Indicator**: Subtle theme-matched shimmer loading bar along the nav bar edge while pages load.
- **Tabs, Split View & Window Rejoin**: Drag tabs to reorder, drop onto another tab for resizable side-by-side **Split Screen**, drag out to pop into a new window, or click **Rejoin** to merge windows back together.
- **Chrome-Style Downloads**: Toolbar downloads dropdown with a live circular progress ring and completion indicator, plus a dismissible **Download Status Bar** with pause, resume, cancel, open file, and show-in-folder actions (`pacbrowse://downloads`, `Ctrl+J`).
- **Smart Omnibox & Bookmarks**: Live suggestions from bookmarks, history, popular sites, and search (`Google`, `DuckDuckGo`, `Bing`, `Brave`), plus draggable bookmark folders (`pacbrowse://bookmarks`, `Ctrl+D`).
- **Work Mode & Themes**: One-click **Work Mode** replaces Pac-Man on New Tab with a clean interactive ASCII backdrop and live clock; includes 5 color themes, **Dark / Light / System** modes, and built-in one-click **Self-Updates**.

### 🛡️ Ghost-Shield AdBlock
- One-click toolbar shield with live blocked-requests counter.
- Network-level request blocking, cosmetic ad-slot hiding, YouTube in-page/video ad skipping, popup blocking, per-domain whitelists, and custom rules in `pacbrowse://settings`.

### 🔌 WireGuard VPN (desktop, bring-your-own-config)
- Paste any WireGuard `.conf` in `pacbrowse://settings` → **Connect VPN** brings up a system-wide, kernel-accelerated tunnel via the OS WireGuard implementation (no servers bundled — use a free-tier config such as Proton VPN free, or your own server).
- Windows uses the WireGuard tunnel service (`wireguard.exe /installtunnelservice`, one UAC prompt), Linux uses `wg-quick` via `pkexec`; the free WireGuard app/tools must be installed once. The private key stays in your local profile. Android: use your OS VPN settings.

### 🔐 Saved Logins (desktop)
- Saved passwords are encrypted at rest with your operating system's credential protection: **DPAPI** on Windows (only your Windows user on that machine can decrypt them) and the **Secret Service keyring** (GNOME Keyring / KWallet, via `secret-tool`) on Linux, where the password lives in the keyring and the profile only keeps a reference.
- Older profiles with plaintext logins in `profiles/browser_data.json` are migrated automatically on first launch: the encrypted store is written and verified before the plaintext file is replaced, and if encryption is unavailable the old file is left untouched and migration retries later. Nothing is uploaded anywhere; logins never leave your machine.

---

## Keyboard Shortcuts

| Action | Shortcut |
|---|---|
| New Tab / Close Tab | `Ctrl+T` / `Ctrl+W` |
| Reopen Closed Tab | `Ctrl+Shift+T` |
| Focus / Unfocus Omnibox | `Ctrl+L` / `Esc` |
| Switch Tabs | `Ctrl+Left` / `Ctrl+Right` |
| Reload | `Ctrl+R` / `F5` |
| Bookmark Page | `Ctrl+D` |
| Find in Page | `Ctrl+F` |
| History / Downloads | `Ctrl+H` / `Ctrl+J` |
| Zoom In / Out / Reset | `Ctrl++` / `Ctrl+-` / `Ctrl+0` |
| Pac-Man Move / Bomb / Pause / Restart / Mute | `WASD` or Arrows / `B` or `Shift` / `Space` or `P` / `R` / `M` |
| Invaders Move / Fire / Pause / Restart | `WASD` or Arrows / `Space` or `Z` / `P` or `Esc` / `R` |
| Chess Select / Move Cursor / Pause / Restart / Undo / Hint | `Enter` / Arrows / `P` or `Esc` / `R` / `U` / `H` |

---

## Verify Your Download

Releases that include `SHA256SUMS.txt` carry SHA-256 hashes for the Windows, Linux, and Android downloads (checksum generation is being added to the release workflow; check the release assets for the file). When it is present, compare your file's hash with the matching line before running it:

- Windows (PowerShell): `Get-FileHash .\PacBrowseSetup.exe -Algorithm SHA256`
- Linux: `sha256sum PacBrowse-linux-x86_64.tar.gz`
- Android: `sha256sum PacBrowse-android.apk`

## Browser Import & Saved Logins

Bookmark import reads bookmarks from browsers already installed on your device. Importing **saved logins is a separate opt-in**: the "Also import saved logins" box on the Bookmarks page is unticked by default, and GridCade only reads a selected browser's login store (for example Firefox `logins.json`/`key4.db` or Chromium `Login Data`) when you tick it. Import happens locally and nothing is uploaded.

Imported and saved credentials are stored in GridCade's local profile (`profiles/browser_data.json` next to the app) encrypted at rest: DPAPI on Windows and the Secret Service keyring on Linux (see Saved Logins above). Still treat the profile folder as sensitive and do not share it. Credentials are not included in `.pacbrowse` arcade save exports.

---

## Build from Source

### Windows
```powershell
cargo build --release --bin pacbrowse
cargo build --release --bin pacbrowse-setup
cargo test
```

### Linux / Bazzite
See [BAZZITE_SETUP.md](BAZZITE_SETUP.md):
```bash
sudo dnf install -y rust cargo gtk3-devel webkit2gtk4.1-devel libsoup3-devel pkg-config
chmod +x build-linux.sh
./build-linux.sh
```

---

## Project Structure

- `src/main.rs` — Window/tab lifecycle, custom `pacbrowse://` & `pacbrowse-chrome://` protocols, split-view layout, IPC, and self-updater
- `src/state.rs` — Persistent `BrowserData` (`settings`, `bookmarks`, `history`, `downloads`, `pacman` stats) & `.pacbrowse` saves
- `src/adblock.rs` — Ghost-Shield network & cosmetic AdBlocker
- `src/platform/` — WebView2 (`windows.rs`) and WebKit2GTK (`linux.rs`) native hooks & download operations
- `src/window_ipc.rs` — Cross-window discovery & tab rejoin IPC
- `src/bin/installer.rs` — Standalone GUI installer (`pacbrowse-setup`)
- `assets/` — Browser chrome UI, New Tab / Offline / Internal pages, Pac-Man engine (`pacman.js`, `pacman.css`), Neon Invaders (`invaders.js`), Chess (`chess.js`), shared controller input (`controller.js`), and 22 kHz arcade WAVs (`assets/sfx/`)
- `android/` — Native Android WebView app for phones, tablets, and Android TV (D-pad/remote + gamepad support)
- `docs/` — GitHub Pages landing site
- `server/` — Optional Cloudflare Worker global leaderboard (`worker.js`, `wrangler.toml`)

## Optional Global Leaderboard Server

Deploy [server/worker.js](server/worker.js) to Cloudflare Workers (free tier):
```bash
cd server
npx wrangler kv namespace create PACBROWSE_KV
# Paste the returned KV id into server/wrangler.toml
npx wrangler deploy
```
Then paste your deployed `https://...workers.dev` URL into **Global Leaderboard Server URL** in `pacbrowse://settings`.
