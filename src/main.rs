#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod adblock;
mod browser_import;
mod credential_store;
mod default_browser;
mod diagnostics;
mod events;
mod extension_id;
mod extensions;
mod fullscreen;
mod gamepad;
mod perf;
mod platform;
mod side_panel;
mod split_view;
mod state;
mod vpn;
mod window_ipc;

use chrono::Utc;
use events::UserEvent;
use platform::SharedBlockerState;
use serde::Deserialize;
use state::{Bookmark, BrowserData, DownloadEntry, LeaderboardEntry, resolve_omnibox_input};
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock, RwLock};
use tao::dpi::{LogicalPosition, LogicalSize};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{Window, WindowBuilder};
use wry::http::{Response, StatusCode};
use wry::{Rect, WebContext, WebView, WebViewBuilder};

const CHROME_HTML: &str = include_str!("../assets/chrome.html");

/// The split-view divider strip (Windows and other non-Linux
/// platforms; Linux draws a native GTK divider instead). A thin
/// WebView filled with this page sits in the gap between the two
/// panes: themed to match the chrome (deep navy, gold accent on
/// hover/drag), with a dotted grip so it reads as draggable. The
/// host pushes the current geometry in via `__dividerGeom`; the page
/// reports drags back over IPC as absolute left-edge positions and
/// lets the host do the ratio math (`split_view::ratio_for_left`).
/// Double-click resets to an even split.
const SPLIT_DIVIDER_HTML: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<style>
    html, body {
        margin: 0; padding: 0; height: 100%; overflow: hidden;
    }
    body {
        box-sizing: border-box;
        background: #0e1014;
        border-left: 1px solid rgba(232, 226, 212, 0.14);
        border-right: 1px solid rgba(232, 226, 212, 0.14);
        cursor: ew-resize;
        display: flex; align-items: center; justify-content: center;
        -webkit-user-select: none; user-select: none;
        touch-action: none;
    }
    body:hover, body.drag { background: #1e222a; }
    .grip { display: flex; flex-direction: column; gap: 5px; align-items: center; }
    .grip i {
        width: 2px; height: 2px; border-radius: 50%;
        background: #999182; display: block;
    }
    body:hover .grip i, body.drag .grip i { background: #52b8ae; }
</style>
</head>
<body>
<div class="grip"><i></i><i></i><i></i><i></i><i></i></div>
<script>
    var geom = { x: 0, avail: 0 };
    window.__dividerGeom = function(x, avail) { geom.x = x; geom.avail = avail; };
    var dragging = false, grab = 0;
    var rafId = 0, pendingX = null;
    function post(o) { if (window.ipc) window.ipc.postMessage(JSON.stringify(o)); }
    function flushDrag() {
        rafId = 0;
        if (pendingX === null) return;
        var x = pendingX;
        pendingX = null;
        post({ type: 'split_drag', left: geom.x + (x - grab), avail: geom.avail });
    }
    document.addEventListener('pointerdown', function(e) {
        if (e.button !== 0) return;
        dragging = true;
        grab = e.clientX;
        pendingX = null;
        if (rafId) { cancelAnimationFrame(rafId); rafId = 0; }
        document.body.classList.add('drag');
        if (document.body.setPointerCapture) {
            try { document.body.setPointerCapture(e.pointerId); } catch (err) {}
        }
        e.preventDefault();
    });
    document.addEventListener('pointermove', function(e) {
        if (!dragging) return;
        pendingX = e.clientX;
        if (!rafId) {
            if (window.requestAnimationFrame) {
                rafId = window.requestAnimationFrame(flushDrag);
            } else {
                flushDrag();
            }
        }
    });
    function endDrag(e) {
        if (!dragging) return;
        dragging = false;
        document.body.classList.remove('drag');
        if (rafId) { cancelAnimationFrame(rafId); rafId = 0; }
        if (e && e.type === 'pointerup' && typeof e.clientX === 'number' && (pendingX !== null || e.clientX !== grab)) {
            pendingX = e.clientX;
        }
        flushDrag();
    }
    document.addEventListener('pointerup', endDrag);
    document.addEventListener('pointercancel', endDrag);
    document.addEventListener('dblclick', function() { post({ type: 'split_reset' }); });
</script>
</body>
</html>
"##;
/// Work-mode ASCII backdrop. Two variants ship in the binary:
/// `assets/newtab.html` = simplified/low-lag (this Linux Mint build), and
/// `assets/newtab.detailed.html` = original detailed rendering.
#[cfg(target_os = "linux")]
const NEWTAB_SIMPLE_HTML: &str = include_str!("../assets/newtab.html");
const NEWTAB_DETAILED_HTML: &str = include_str!("../assets/newtab.detailed.html");

/// Detailed ASCII for Windows, Android, and Bazzite; simplified ASCII for this
/// Linux Mint build and other Linux systems.
#[cfg(not(target_os = "linux"))]
fn newtab_html() -> &'static str {
    NEWTAB_DETAILED_HTML
}

#[cfg(target_os = "linux")]
fn newtab_html() -> &'static str {
    if is_bazzite() {
        NEWTAB_DETAILED_HTML
    } else {
        NEWTAB_SIMPLE_HTML
    }
}

#[cfg(target_os = "linux")]
fn is_bazzite() -> bool {
    let s = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let id = s
        .lines()
        .find_map(|l| l.strip_prefix("ID="))
        .unwrap_or("")
        .trim_matches('"')
        .to_ascii_lowercase();
    let like = s
        .lines()
        .find_map(|l| l.strip_prefix("ID_LIKE="))
        .unwrap_or("")
        .trim_matches('"')
        .to_ascii_lowercase();
    id == "bazzite" || id.contains("bazzite") || like.contains("bazzite")
}
const OFFLINE_HTML: &str = include_str!("../assets/offline.html");
const INTERNAL_HTML: &str = include_str!("../assets/internal.html");
const PACMAN_CSS: &str = include_str!("../assets/pacman.css");
const PACMAN_JS: &str = include_str!("../assets/pacman.js");
const INVADERS_JS: &str = include_str!("../assets/invaders.js");
const CHESS_JS: &str = include_str!("../assets/chess.js");
const CONTROLLER_JS: &str = include_str!("../assets/controller.js");
const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");
const ICON_ICO: &[u8] = include_bytes!("../assets/icon.ico");
const ARCADE_BG_JPG: &[u8] = include_bytes!("../assets/arcade-bg.jpg");
const ZONE_1_WEBP: &[u8] = include_bytes!("../assets/art/zone-1-cyan-nebula.webp");
const ZONE_2_WEBP: &[u8] = include_bytes!("../assets/art/zone-2-solar-forge.webp");
const ZONE_3_WEBP: &[u8] = include_bytes!("../assets/art/zone-3-emerald-expanse.webp");
const ZONE_4_WEBP: &[u8] = include_bytes!("../assets/art/zone-4-crimson-void.webp");
const ZONE_5_WEBP: &[u8] = include_bytes!("../assets/art/zone-5-frostbite-belt.webp");
const CHESS_BACKDROP_JPG: &[u8] = include_bytes!("../assets/art/chess-backdrop.jpg");
const CHESS_EMBLEM_JPG: &[u8] = include_bytes!("../assets/art/chess-emblem.jpg");
const CHESS_DIVIDER_JPG: &[u8] = include_bytes!("../assets/art/chess-divider.jpg");
const CHESS_VICTORY_JPG: &[u8] = include_bytes!("../assets/art/chess-victory.jpg");
const ENEMY_SCOUT_WEBP: &[u8] = include_bytes!("../assets/art/enemy-scout.webp");
const ENEMY_ARMORED_WEBP: &[u8] = include_bytes!("../assets/art/enemy-armored.webp");
const ENEMY_BOMBER_WEBP: &[u8] = include_bytes!("../assets/art/enemy-bomber.webp");
const ENEMY_BOSS_WEBP: &[u8] = include_bytes!("../assets/art/enemy-boss.webp");

const SHORTCUT_INIT_SCRIPT: &str = r#"
(function() {
    if (window.__pacbrowseShortcuts) return;
    window.__pacbrowseShortcuts = true;
    window.addEventListener('keydown', function(e) {
        if (e.key === 'F11' && !e.ctrlKey && !e.altKey && !e.metaKey) {
            // True fullscreen, like other browsers. The host puts the
            // window itself into borderless fullscreen; the page never
            // sees the key. Injected into tab pages AND the chrome UI,
            // so F11 works whichever of them has focus.
            e.preventDefault();
            window.ipc.postMessage(JSON.stringify({ type: 'shortcut', action: 'toggle_fullscreen' }));
            return;
        }
        if (e.key === 'Escape' && !e.ctrlKey && !e.altKey && !e.metaKey) {
            const p = location.protocol || '';
            const h = location.hostname || '';
            const isChrome = p === 'pacbrowse-chrome:' || h === 'pacbrowse-chrome.index.html';
            const isNewTab = (p === 'pacbrowse:' && h === 'newtab') || h.startsWith('pacbrowse.newtab');
            const isArcade = (p === 'pacbrowse:' && h === 'arcade') || h.startsWith('pacbrowse.arcade');
            if (!isChrome && !isNewTab && !isArcade) {
                window.ipc.postMessage(JSON.stringify({ type: 'shortcut', action: 'escape_focus' }));
            }
            return;
        }
        if (!e.ctrlKey && !e.altKey && e.key !== 'F5') return;
        const k = e.key.toLowerCase();
        let action = null;
        if (e.key === 'F5' || (e.ctrlKey && k === 'r')) action = 'reload';
        else if (e.ctrlKey && e.shiftKey && k === 't') action = 'reopen_tab';
        else if (e.ctrlKey && k === 't') action = 'new_tab';
        else if (e.ctrlKey && k === 'w') action = 'close_tab';
        else if (e.ctrlKey && k === 'l') action = 'focus_omnibox';
        else if (e.ctrlKey && k === 'f') action = 'open_find';
        else if (e.ctrlKey && k === 'h') action = 'open_history';
        else if (e.ctrlKey && k === 'j') action = 'open_downloads';
        else if (e.ctrlKey && k === 'd') action = 'toggle_bookmark';
        else if (e.ctrlKey && !e.shiftKey && !e.altKey && e.key === ',') action = 'open_settings';
        else if (e.ctrlKey && e.shiftKey && k === 'e') action = 'open_extensions_panel';
        else if (e.altKey && e.shiftKey && k === 's') action = 'toggle_adblock';
        else if (e.altKey && !e.ctrlKey && !e.shiftKey && k === 'w') action = 'toggle_work_mode';
        else if (e.ctrlKey && e.key === 'ArrowLeft') action = 'prev_tab';
        else if (e.ctrlKey && e.key === 'ArrowRight') action = 'next_tab';
        else if (e.ctrlKey && (k === '=' || k === '+')) action = 'zoom_in';
        else if (e.ctrlKey && k === '-') action = 'zoom_out';
        else if (e.ctrlKey && k === '0') action = 'zoom_reset';
        if (action) {
            e.preventDefault();
            window.ipc.postMessage(JSON.stringify({ type: 'shortcut', action: action }));
        }
    }, true);
})();
"#;

const WEBSTORE_INSTALL_SCRIPT: &str = r#"
(function() {
    if (window.__pacbrowseWebstore) return;
    const host = location.hostname || '';
    const isCws = host === 'chromewebstore.google.com' || (host === 'chrome.google.com' && location.pathname.startsWith('/webstore'));
    if (!isCws) return;
    window.__pacbrowseWebstore = true;

    let lastExtId = null;
    let installing = false;

    function currentExtId() {
        const parts = (location.pathname || '').split('/').filter(Boolean);
        for (let i = parts.length - 1; i >= 0; i--) {
            if (/^[a-p]{32}$/i.test(parts[i])) return parts[i].toLowerCase();
        }
        return null;
    }

    function ensureBanner() {
        const extId = currentExtId();
        let bar = document.getElementById('pb-cws-bar');
        if (!extId) {
            if (bar) bar.remove();
            lastExtId = null;
            return;
        }
        if (lastExtId !== extId) {
            lastExtId = extId;
            installing = false;
            if (bar) bar.remove();
            bar = null;
        }
        if (!bar) {
            bar = document.createElement('div');
            bar.id = 'pb-cws-bar';
            bar.style.cssText = 'position:fixed;bottom:18px;right:18px;z-index:2147483647;display:flex;align-items:center;gap:10px;padding:10px 14px;border-radius:4px;background:rgba(22,25,31,0.97);border:1px solid rgba(82,184,174,0.48);box-shadow:2px 2px 0 rgba(0,0,0,0.6);font-family:Bahnschrift,Trebuchet MS,sans-serif;color:#e8e2d4;font-size:13px;';
            const btn = document.createElement('button');
            btn.id = 'pb-cws-install-btn';
            btn.type = 'button';
            btn.textContent = '🧩 Add to GridCade';
            btn.style.cssText = 'background:#df7d44;color:#0c0d10;border:none;border-radius:3px;padding:7px 14px;font-size:13px;font-weight:700;cursor:pointer;white-space:nowrap;font-family:Bahnschrift,Trebuchet MS,sans-serif;';
            const msg = document.createElement('span');
            msg.id = 'pb-cws-status';
            msg.style.cssText = 'max-width:280px;font-size:12px;color:#999182;line-height:1.3;';
            msg.textContent = 'Install directly via GridCade';
            btn.addEventListener('click', () => {
                if (installing) return;
                installing = true;
                btn.disabled = true;
                btn.textContent = '⏳ Installing...';
                msg.style.color = '#52b8ae';
                msg.textContent = 'Downloading & unpacking .crx...';
                window.ipc.postMessage(JSON.stringify({ type: 'install_webstore_extension', input: extId }));
            });
            bar.appendChild(btn);
            bar.appendChild(msg);
            (document.body || document.documentElement).appendChild(bar);
        }

        // Also place a matching inline button beside disabled "Add to Chrome" button if present
        const buttons = document.querySelectorAll('button');
        for (const b of buttons) {
            if (b.id === 'pb-cws-install-btn' || b.dataset.pbCwsAttached) continue;
            const txt = (b.textContent || '').trim().toLowerCase();
            if (txt === 'add to chrome' || txt === 'add to brave' || txt === 'get') {
                b.dataset.pbCwsAttached = '1';
                const inlineBtn = document.createElement('button');
                inlineBtn.type = 'button';
                inlineBtn.textContent = '🧩 Add to GridCade';
                inlineBtn.style.cssText = 'margin-left:10px;background:#df7d44;color:#0c0d10;border:none;border-radius:3px;padding:10px 18px;font-size:14px;font-weight:700;cursor:pointer;box-shadow:2px 2px 0 rgba(0,0,0,0.6);font-family:Bahnschrift,Trebuchet MS,sans-serif;';
                inlineBtn.addEventListener('click', (e) => {
                    e.preventDefault();
                    e.stopPropagation();
                    const barBtn = document.getElementById('pb-cws-install-btn');
                    if (barBtn) barBtn.click();
                });
                if (b.parentElement) b.parentElement.appendChild(inlineBtn);
                break;
            }
        }
    }

    window.__onPacWebstoreInstallStatus = function(ok, message) {
        installing = false;
        const btn = document.getElementById('pb-cws-install-btn');
        const msg = document.getElementById('pb-cws-status');
        if (btn) {
            btn.disabled = false;
            btn.textContent = ok ? '✓ Installed in GridCade' : '🧩 Retry Install';
        }
        if (msg) {
            msg.style.color = ok ? '#6ee7b7' : '#fda4af';
            msg.textContent = message || (ok ? 'Installed!' : 'Install failed');
        }
    };

    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', ensureBanner);
    } else {
        ensureBanner();
    }
    const obs = new MutationObserver(() => ensureBanner());
    obs.observe(document.documentElement, { childList: true, subtree: true });
    setInterval(ensureBanner, 900);
})();
"#;

struct Tab {
    id: u64,
    title: String,
    url: String,
    blocked_count: u64,
    zoom: f64,
    webview: WebView,
}

#[derive(Clone, serde::Serialize)]
struct SplitGroup {
    left_id: u64,
    right_id: u64,
    ratio: f64,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum IpcMsg {
    Navigate { url: String },
    NavBack,
    NavForward,
    NavReload,
    /// Sent by the injected history hook when an SPA changes the address
    /// without a real navigation. The host validates the origin before use.
    UrlChanged { url: String },
    NewTab { url: Option<String> },
    CloseTab { id: u64 },
    SwitchTab { id: u64 },
    DetachTab { id: u64 },
    SplitTabs { source_id: u64, target_id: u64 },
    UnsplitTab { id: u64 },
    SwapSplit { id: u64 },
    SetSplitRatio { ratio: f64 },
    ReorderTab {
        source_id: u64,
        target_id: u64,
        #[serde(default)]
        after: bool,
    },
    QueryWindows,
    RejoinTab {
        tab_id: Option<u64>,
        target_pid: u32,
    },
    RestoreSession,
    DismissRestoreSession,
    SetDefaultBrowser,
    DismissDefaultBrowserPrompt,
    ToggleBookmark,
    ToggleAdblock,
    FindBarToggled { open: bool },
    OpenSettingsPopup,
    CloseSettingsPopup,
    OpenDownloadsPopup,
    CloseDownloadsPopup,
    ResizeSettingsPopup { width: f64, height: f64 },
    OmniboxDropdown {
        extra_height: u32,
        #[serde(default)]
        x: Option<f64>,
        #[serde(default)]
        y: Option<f64>,
        #[serde(default)]
        w: Option<f64>,
        #[serde(default)]
        h: Option<f64>,
    },
    FindText { query: String, backwards: bool },
    PacmanScore { score: u32, level: u32 },
    InvadersScore { score: u32, level: u32 },
    ChessScore { score: u32, level: u32 },
    ClaimUsername { username: String },
    SaveToDocuments,
    LoadFromDocuments,
    FocusTab,
    ToggleWorkMode,
    SetCrt { enabled: bool },
    UpdateSettings {
        adblock_enabled: bool,
        cosmetic_filtering: bool,
        block_popups: bool,
        show_bookmarks_bar: bool,
        search_engine: String,
        #[serde(default)]
        leaderboard_endpoint: Option<String>,
        #[serde(default)]
        theme_accent: Option<String>,
        #[serde(default)]
        theme_mode: Option<String>,
        #[serde(default)]
        crt_enabled: Option<bool>,
        #[serde(default)]
        work_mode: Option<bool>,
        #[serde(default)]
        diagnostics_remote_debugging: Option<bool>,
        #[serde(default)]
        diagnostics_chrome_user_agent: Option<bool>,
    },
    UpdatePacStyle {
        color: String,
        hat: String,
        trail: String,
    },
    WhitelistAdd { domain: String },
    WhitelistRemove { domain: String },
    SaveCustomRules { rules: Vec<String> },
    SetVpn {
        enabled: bool,
        #[serde(default)]
        config: Option<String>,
    },
    AddBookmark { title: String, url: String },
    DeleteBookmark { id: String },
    InstallUpdate {
        url: String,
        #[serde(default)]
        is_setup_exe: bool,
    },
    MoveBookmark {
        source_id: String,
        target_id: String,
        mode: String,
        #[serde(default)]
        folder_name: Option<String>,
        #[serde(default)]
        source_folder: Option<String>,
    },
    SetBookmarkFolder {
        id: String,
        folder: Option<String>,
    },
    RenameBookmark {
        id: String,
        title: String,
    },
    RenameBookmarkFolder {
        old_name: String,
        new_name: String,
    },
    UngroupBookmarkFolder {
        folder: String,
    },
    ImportBrowserBookmarks {
        browser_ids: Vec<String>,
        /// Saved-login import is opt-in only; absent/false means bookmarks only.
        #[serde(default)]
        include_logins: bool,
    },
    SaveCredential {
        origin: String,
        username: String,
        password: String,
    },
    ImportPasswordsCsv { csv: String },
    DeleteCredential { id: String },
    ClearHistory,
    ClearDownloads,
    DownloadBarToggled { open: bool },
    OpenDownloadFile { path: String },
    ShowDownloadInFolder { path: String },
    CancelDownload { id: String },
    PauseDownload { id: String },
    ResumeDownload { id: String },
    RemoveDownload { id: String },
    DragWindow,
    MinimizeWindow,
    MaximizeWindow,
    ToggleFullscreen,
    CloseWindow,
    ChromeReady,
    Shortcut { action: String },
    GetExtensions,
    AddExtension,
    InstallWebstoreExtension { input: String },
    InstallExtensionArchive,
    ToggleExtension { id: String, enabled: bool },
    RemoveExtension { id: String },
    PinExtension { id: String, pinned: bool },
    OpenExtensionPopup { id: String },
    OpenExtensionOptions { id: String },
    CloseExtensionPopup,
    ControllerOpenOsk {
        source: Option<String>,
        value: Option<String>,
        placeholder: Option<String>,
        input_type: Option<String>,
    },
    ControllerOskSync {
        value: String,
        #[serde(default)]
        submit: bool,
    },
    ControllerCommandMenu,
    PrevTab,
    NextTab,
    LoadSfx { name: String },
}

fn collect_session_urls(tabs: &[Tab]) -> Vec<String> {
    tabs.iter()
        .map(|t| {
            // Prefer the live document URL: SPAs (YouTube, etc.) change the
            // address through the History API, which never fires a navigation
            // event, so `t.url` can be stale (e.g. the homepage instead of the
            // video actually being watched).
            let live = t.webview.url().unwrap_or_default();
            let url = if live.is_empty() || live == "about:blank" {
                t.url.clone()
            } else {
                live
            };
            normalize_display_url(&url)
        })
        .filter(|u| !u.is_empty() && u != "about:blank")
        .collect()
}

fn save_last_session(data: &Arc<RwLock<BrowserData>>, tabs: &[Tab]) {
    let urls = collect_session_urls(tabs);
    let mut g = data.write().unwrap();
    g.last_session = urls;
    g.save();
}

fn set_tab_controller_focused(tab: &Tab, focused: bool) {
    let js = format!(
        "window.__pacCtrl && window.__pacCtrl.setHostFocused && window.__pacCtrl.setHostFocused({focused});"
    );
    let _ = tab.webview.evaluate_script(&js);
}

fn sync_controller_tab_states(tabs: &[Tab], active_tab_id: u64, window_focused: bool) {
    for t in tabs {
        set_tab_controller_focused(t, window_focused && t.id == active_tab_id);
    }
}

fn refresh_controller_focus(
    window: &Window,
    tabs: &[Tab],
    active_tab_id: u64,
    ctrl_host_focused: &mut bool,
) {
    *ctrl_host_focused = platform::is_window_focused(window);
    sync_controller_tab_states(tabs, active_tab_id, *ctrl_host_focused);
}

#[allow(clippy::too_many_arguments)]
fn switch_relative_tab(
    window: &Window,
    chrome: &WebView,
    tabs: &[Tab],
    active_tab_id: &mut u64,
    active_tab_atomic: &std::sync::atomic::AtomicU64,
    split_groups: &[SplitGroup],
    data: &BrowserData,
    find_bar_open: bool,
    dl_bar_open: bool,
    forward: bool,
) {
    if tabs.len() > 1
        && let Some(pos) = tabs.iter().position(|t| t.id == *active_tab_id)
    {
        let next_pos = if forward {
            (pos + 1) % tabs.len()
        } else {
            (pos + tabs.len() - 1) % tabs.len()
        };
        *active_tab_id = tabs[next_pos].id;
        active_tab_atomic.store(*active_tab_id, std::sync::atomic::Ordering::Relaxed);
        let ch = chrome_height(
            data,
            find_bar_open,
            dl_bar_open,
            DEFAULT_BROWSER_BAR_OPEN.load(std::sync::atomic::Ordering::Relaxed),
        );
        invalidate_divider_z();
        layout_views(window, chrome, tabs, *active_tab_id, split_groups, ch, 0);
        sync_chrome_ui(chrome, tabs, *active_tab_id, split_groups, data);
        sync_controller_tab_states(tabs, *active_tab_id, platform::is_window_focused(window));
        let _ = tabs[next_pos].webview.focus();
    }
}

fn extract_pacbrowse_page<'a>(host: &'a str, path: &'a str) -> &'a str {
    let trimmed_path = path.trim_matches('/');
    if !trimmed_path.is_empty() {
        trimmed_path.split('/').next().unwrap_or("newtab")
    } else {
        let h = host.strip_prefix("pacbrowse.").unwrap_or(host);
        if h.is_empty() || h == "localhost" {
            "newtab"
        } else {
            h
        }
    }
}

fn to_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((triple >> 6) & 0x3F) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(triple & 0x3F) as usize] as char } else { '=' });
    }
    out
}

fn icon_data_uri() -> &'static str {
    static CELL: OnceLock<String> = OnceLock::new();
    CELL.get_or_init(|| format!("data:image/png;base64,{}", to_base64(ICON_PNG)))
}

fn arcade_bg_data_uri() -> &'static str {
    static CELL: OnceLock<String> = OnceLock::new();
    CELL.get_or_init(|| format!("data:image/jpeg;base64,{}", to_base64(ARCADE_BG_JPG)))
}

/// Optional painted chess art, injected into `assets/chess.js` as data URIs.
/// Every drawing in the game falls back to its procedural look when a key is
/// missing, so the art stays purely cosmetic.
fn chess_art_json() -> &'static str {
    static CELL: OnceLock<String> = OnceLock::new();
    CELL.get_or_init(|| {
        serde_json::json!({
            "backdrop": format!("data:image/jpeg;base64,{}", to_base64(CHESS_BACKDROP_JPG)),
            "emblem": format!("data:image/jpeg;base64,{}", to_base64(CHESS_EMBLEM_JPG)),
            "divider": format!("data:image/jpeg;base64,{}", to_base64(CHESS_DIVIDER_JPG)),
            "victory": format!("data:image/jpeg;base64,{}", to_base64(CHESS_VICTORY_JPG)),
        })
        .to_string()
    })
}

fn to_webview_url(url: &str) -> String {
    #[cfg(target_os = "windows")]
    if let Some(rest) = url.strip_prefix("pacbrowse://") {
        let split_at = rest.find(['?', '#']).unwrap_or(rest.len());
        let page = rest[..split_at].trim_matches('/');
        let suffix = &rest[split_at..];
        return format!("http://pacbrowse.{page}/{suffix}");
    }
    url.to_string()
}

/// True when both URLs share scheme, host and port. Used to accept SPA URL
/// updates from a page only while it stays on the origin it actually loaded.
fn same_origin(claimed: &str, current: &str) -> bool {
    match (url::Url::parse(claimed), url::Url::parse(current)) {
        (Ok(a), Ok(b)) => a.origin() == b.origin(),
        _ => false,
    }
}

fn normalize_display_url(raw: &str) -> String {
    for prefix in ["http://", "https://"] {
        if let Some(after_scheme) = raw.strip_prefix(prefix) {
            if let Some(rest) = after_scheme.strip_prefix("pacbrowse.localhost/") {
                return format!("pacbrowse://{}", rest.trim_end_matches('/'));
            }
            if let Some(rest) = after_scheme.strip_prefix("pacbrowse.") {
                let page = rest.split('/').next().unwrap_or("newtab");
                if !page.is_empty() {
                    return format!("pacbrowse://{page}");
                }
            }
        }
    }
    raw.to_string()
}

fn load_app_icon() -> Option<tao::window::Icon> {
    let img = image::load_from_memory(ICON_PNG).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    tao::window::Icon::from_rgba(img.into_raw(), w, h).ok()
}

fn prebaked_offline_base() -> &'static str {
    static BASE: OnceLock<String> = OnceLock::new();
    BASE.get_or_init(|| {
        OFFLINE_HTML
            .replace("/*PACMAN_CSS*/", PACMAN_CSS)
            .replace("/*PACMAN_JS*/", PACMAN_JS)
            .replace("/*ARCADE_BG_DATA_URI*/", arcade_bg_data_uri())
    })
}

fn prebaked_newtab_base() -> &'static str {
    static BASE: OnceLock<String> = OnceLock::new();
    BASE.get_or_init(|| {
        let _s = perf::span("prebaked_newtab_base");
        newtab_html()
            .replace("/*PACMAN_CSS*/", PACMAN_CSS)
            .replace("/*PACMAN_JS*/", PACMAN_JS)
            .replace("/*INVADERS_JS*/", INVADERS_JS)
            .replace("/*CHESS_JS*/", CHESS_JS)
            .replace("/*ICON_DATA_URI*/", icon_data_uri())
            .replace("/*ARCADE_BG_DATA_URI*/", arcade_bg_data_uri())
    })
}

fn lookup_sfx_wav(path: &str) -> Option<&'static [u8]> {
    let name = path.trim_matches('/').strip_prefix("sfx/")?;
    Some(match name {
        "credit.wav" => include_bytes!("../assets/sfx/credit.wav"),
        "death_0.wav" => include_bytes!("../assets/sfx/death_0.wav"),
        "death_1.wav" => include_bytes!("../assets/sfx/death_1.wav"),
        "eat_dot_0.wav" => include_bytes!("../assets/sfx/eat_dot_0.wav"),
        "eat_dot_1.wav" => include_bytes!("../assets/sfx/eat_dot_1.wav"),
        "eat_fruit.wav" => include_bytes!("../assets/sfx/eat_fruit.wav"),
        "eat_ghost.wav" => include_bytes!("../assets/sfx/eat_ghost.wav"),
        "extend.wav" => include_bytes!("../assets/sfx/extend.wav"),
        "eyes.wav" => include_bytes!("../assets/sfx/eyes.wav"),
        "eyes_firstloop.wav" => include_bytes!("../assets/sfx/eyes_firstloop.wav"),
        "fright.wav" => include_bytes!("../assets/sfx/fright.wav"),
        "fright_firstloop.wav" => include_bytes!("../assets/sfx/fright_firstloop.wav"),
        "intermission.wav" => include_bytes!("../assets/sfx/intermission.wav"),
        "siren0.wav" => include_bytes!("../assets/sfx/siren0.wav"),
        "siren0_firstloop.wav" => include_bytes!("../assets/sfx/siren0_firstloop.wav"),
        "siren1.wav" => include_bytes!("../assets/sfx/siren1.wav"),
        "siren1_firstloop.wav" => include_bytes!("../assets/sfx/siren1_firstloop.wav"),
        "siren2.wav" => include_bytes!("../assets/sfx/siren2.wav"),
        "siren2_firstloop.wav" => include_bytes!("../assets/sfx/siren2_firstloop.wav"),
        "siren3.wav" => include_bytes!("../assets/sfx/siren3.wav"),
        "siren3_firstloop.wav" => include_bytes!("../assets/sfx/siren3_firstloop.wav"),
        "siren4.wav" => include_bytes!("../assets/sfx/siren4.wav"),
        "siren4_firstloop.wav" => include_bytes!("../assets/sfx/siren4_firstloop.wav"),
        "start.wav" => include_bytes!("../assets/sfx/start.wav"),
        // Neon Invaders arcade samples
        "invaders/shoot.wav" => include_bytes!("../assets/sfx/invaders/shoot.wav"),
        "invaders/invaderkilled.wav" => include_bytes!("../assets/sfx/invaders/invaderkilled.wav"),
        "invaders/explosion.wav" => include_bytes!("../assets/sfx/invaders/explosion.wav"),
        "invaders/fastinvader1.wav" => include_bytes!("../assets/sfx/invaders/fastinvader1.wav"),
        "invaders/fastinvader2.wav" => include_bytes!("../assets/sfx/invaders/fastinvader2.wav"),
        "invaders/fastinvader3.wav" => include_bytes!("../assets/sfx/invaders/fastinvader3.wav"),
        "invaders/fastinvader4.wav" => include_bytes!("../assets/sfx/invaders/fastinvader4.wav"),
        "invaders/ufo_highpitch.wav" => include_bytes!("../assets/sfx/invaders/ufo_highpitch.wav"),
        "invaders/ufo_lowpitch.wav" => include_bytes!("../assets/sfx/invaders/ufo_lowpitch.wav"),
        _ => return None,
    })
}

/// Raster art embedded in the binary and served through `pacbrowse://<name>`.
fn lookup_art(name: &str) -> Option<(&'static [u8], &'static str)> {
    Some(match name {
        "arcade-bg.jpg" => (ARCADE_BG_JPG, "image/jpeg"),
        "zone-1-cyan-nebula.webp" => (ZONE_1_WEBP, "image/webp"),
        "zone-2-solar-forge.webp" => (ZONE_2_WEBP, "image/webp"),
        "zone-3-emerald-expanse.webp" => (ZONE_3_WEBP, "image/webp"),
        "zone-4-crimson-void.webp" => (ZONE_4_WEBP, "image/webp"),
        "zone-5-frostbite-belt.webp" => (ZONE_5_WEBP, "image/webp"),
        "enemy-scout.webp" => (ENEMY_SCOUT_WEBP, "image/webp"),
        "enemy-armored.webp" => (ENEMY_ARMORED_WEBP, "image/webp"),
        "enemy-bomber.webp" => (ENEMY_BOMBER_WEBP, "image/webp"),
        "enemy-boss.webp" => (ENEMY_BOSS_WEBP, "image/webp"),
        _ => return None,
    })
}

const DETECTED_BROWSERS_TTL: std::time::Duration = std::time::Duration::from_secs(60);
static DETECTED_BROWSERS_CACHE: OnceLock<
    std::sync::Mutex<Option<(std::time::Instant, Vec<state::DetectedBrowser>)>>,
> = OnceLock::new();
static DETECTED_BROWSERS_REFRESHING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn detected_browsers_cache()
-> &'static std::sync::Mutex<Option<(std::time::Instant, Vec<state::DetectedBrowser>)>> {
    DETECTED_BROWSERS_CACHE.get_or_init(|| std::sync::Mutex::new(None))
}

struct BrowserRefreshGuard;
impl Drop for BrowserRefreshGuard {
    fn drop(&mut self) {
        DETECTED_BROWSERS_REFRESHING.store(false, std::sync::atomic::Ordering::Release);
    }
}

fn refresh_detected_browsers_async() {
    if DETECTED_BROWSERS_REFRESHING
        .compare_exchange(
            false,
            true,
            std::sync::atomic::Ordering::AcqRel,
            std::sync::atomic::Ordering::Relaxed,
        )
        .is_err()
    {
        return;
    }
    std::thread::spawn(|| {
        let _guard = BrowserRefreshGuard;
        let detected = state::detect_installed_browsers();
        if let Ok(mut cache) = detected_browsers_cache().lock() {
            *cache = Some((std::time::Instant::now(), detected));
        }
    });
}

fn get_detected_browsers_cached() -> Vec<state::DetectedBrowser> {
    if let Ok(cache) = detected_browsers_cache().lock()
        && let Some((updated_at, list)) = cache.as_ref()
    {
        let out = list.clone();
        let stale = updated_at.elapsed() >= DETECTED_BROWSERS_TTL;
        drop(cache);
        if stale {
            refresh_detected_browsers_async();
        }
        return out;
    }
    // Cold miss before startup warm finishes: scan synchronously so Settings
    // and Bookmarks never render an empty browser list, then seed the cache.
    let detected = state::detect_installed_browsers();
    if let Ok(mut cache) = detected_browsers_cache().lock() {
        *cache = Some((std::time::Instant::now(), detected.clone()));
    }
    detected
}

fn render_custom_page(
    page: &str,
    data: &BrowserData,
    retry_url: &str,
    extensions: &[platform::BrowserExtensionInfo],
) -> Response<Cow<'static, [u8]>> {
    let _s = perf::span_with("render_custom_page", page);
    if page == "favicon.ico" {
        return Response::builder()
            .status(StatusCode::OK)
            .header("Content-Type", "image/x-icon")
            .body(Cow::Borrowed(ICON_ICO))
            .unwrap();
    }
    if page == "icon.png" {
        return Response::builder()
            .status(StatusCode::OK)
            .header("Content-Type", "image/png")
            .body(Cow::Borrowed(ICON_PNG))
            .unwrap();
    }
    if let Some((bytes, mime)) = lookup_art(page) {
        return Response::builder()
            .status(StatusCode::OK)
            .header("Content-Type", mime)
            .body(Cow::Borrowed(bytes))
            .unwrap();
    }
    let html = match page {
        "offline" => {
            let retry_json = serde_json::to_string(retry_url).unwrap_or_else(|_| "\"https://www.google.com\"".to_string());
            prebaked_offline_base()
                .replace("/*HIGH_SCORE*/0", &data.pacman.high_score.to_string())
                .replace("/*RETRY_URL_JSON*/\"https://www.google.com\"", &retry_json)
        }
        "settings" | "bookmarks" | "history" | "downloads" => {
            let page_json = serde_json::to_string(page).unwrap_or_else(|_| "\"settings\"".to_string());
            let data_json = serde_json::to_string(data).unwrap_or_else(|_| "{}".to_string());
            let browsers_json = if page == "bookmarks" || page == "settings" {
                let detected = {
                    let _s_db = perf::span("render.detect_browsers");
                    get_detected_browsers_cached()
                };
                serde_json::to_string(&detected)
                    .unwrap_or_else(|_| "[]".to_string())
            } else {
                "[]".to_string()
            };
            let ext_supported_json = if platform::extensions_supported() { "true" } else { "false" };
            let ext_json = serde_json::to_string(extensions).unwrap_or_else(|_| "[]".to_string());
            let is_default_json = if default_browser::is_default_browser() { "true" } else { "false" };
            INTERNAL_HTML
                .replace("/*PAGE_NAME_JSON*/\"settings\"", &page_json)
                .replace("/*BROWSER_DATA_JSON*/{}", &data_json)
                .replace("/*DETECTED_BROWSERS_JSON*/[]", &browsers_json)
                .replace("/*EXTENSIONS_SUPPORTED_JSON*/false", ext_supported_json)
                .replace("/*IS_DEFAULT_BROWSER_JSON*/false", is_default_json)
                .replace("/*EXTENSIONS_JSON*/[]", &ext_json)
        }
        _ => {
            let bms_json = serde_json::to_string(&data.bookmarks).unwrap_or_else(|_| "[]".to_string());
            let hist_json = serde_json::to_string(&data.history.iter().take(80).collect::<Vec<_>>()).unwrap_or_else(|_| "[]".to_string());
            let ab_json = serde_json::json!({
                "enabled": data.settings.adblock_enabled,
                "totalBlocked": data.total_ads_blocked,
            })
            .to_string();
            let pac_json = serde_json::to_string(&data.pacman).unwrap_or_else(|_| "{}".to_string());
            let invaders_json = serde_json::to_string(&data.invaders).unwrap_or_else(|_| "{}".to_string());
            let chess_json = serde_json::to_string(&data.chess).unwrap_or_else(|_| "{}".to_string());
            let endpoint_json = serde_json::to_string(&data.settings.leaderboard_endpoint)
                .unwrap_or_else(|_| "\"\"".to_string());
            let theme_json = serde_json::json!({
                "theme_accent": data.settings.theme_accent,
                "theme_mode": data.settings.theme_mode,
                "crt_enabled": data.settings.crt_enabled,
                "work_mode": data.settings.work_mode,
            })
            .to_string();
            let restore_json = {
                let urls: Vec<&String> = data.pending_restore_session.iter()
                    .filter(|u| !u.is_empty() && *u != "about:blank")
                    .collect();
                let dominated_by_single_newtab = urls.len() == 1 && urls[0] == "pacbrowse://newtab";
                if urls.is_empty() || dominated_by_single_newtab {
                    "[]".to_string()
                } else {
                    serde_json::to_string(&urls).unwrap_or_else(|_| "[]".to_string())
                }
            };
            prebaked_newtab_base()
                .replace("/*HIGH_SCORE*/0", &data.pacman.high_score.to_string())
                .replace("/*PACMAN_STATS_JSON*/{}", &pac_json)
                .replace("/*INVADERS_STATS_JSON*/{}", &invaders_json)
                .replace("/*CHESS_STATS_JSON*/{}", &chess_json)
                .replace("/*CHESS_ART_JSON*/{}", chess_art_json())
                .replace("/*LEADERBOARD_ENDPOINT_JSON*/\"\"", &endpoint_json)
                .replace("/*THEME_JSON*/{}", &theme_json)
                .replace("/*RESTORE_SESSION_JSON*/[]", &restore_json)
                .replace("/*BOOKMARKS_JSON*/[]", &bms_json)
                .replace("/*HISTORY_JSON*/[]", &hist_json)
                .replace("/*ADBLOCK_JSON*/{ enabled: true, totalBlocked: 0 }", &ab_json)
        }
    };

    Response::builder()
        .status(StatusCode::OK)
        .header("Content-Type", "text/html; charset=utf-8")
        .body(Cow::Owned(html.into_bytes()))
        .unwrap()
}

struct WebViewHost<'a> {
    #[allow(dead_code)]
    window: &'a Window,
    #[cfg(target_os = "linux")]
    gtk_container: &'a gtk::Container,
}

impl<'a> WebViewHost<'a> {
    fn build(&self, builder: WebViewBuilder<'_>) -> wry::Result<WebView> {
        #[cfg(target_os = "linux")]
        {
            use wry::WebViewBuilderExtUnix;
            builder.build_gtk(self.gtk_container)
        }
        #[cfg(not(target_os = "linux"))]
        {
            builder.build_as_child(self.window)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_tab_webview(
    host: &WebViewHost<'_>,
    web_context: &mut WebContext,
    tab_id: u64,
    initial_url: &str,
    bounds: Rect,
    data: &Arc<RwLock<BrowserData>>,
    retry_urls: &Arc<RwLock<HashMap<u64, String>>>,
    shared_blocker: &Arc<RwLock<SharedBlockerState>>,
    proxy: &EventLoopProxy<UserEvent>,
    register_pacbrowse_protocol: bool,
    active_tab_atomic: &Arc<std::sync::atomic::AtomicU64>,
    extensions: &Arc<RwLock<Vec<platform::BrowserExtensionInfo>>>,
) -> Option<WebView> {
    let data_proto = data.clone();
    let retry_proto = retry_urls.clone();
    let active_proto = active_tab_atomic.clone();
    let ext_proto = extensions.clone();
    let proxy_title = proxy.clone();
    let proxy_url = proxy.clone();
    let proxy_ipc = proxy.clone();
    let proxy_nav = proxy.clone();
    let shared_nav = shared_blocker.clone();

    let initial_webview_url = to_webview_url(initial_url);
    let mut builder = WebViewBuilder::new_with_web_context(web_context)
        .with_background_color((12, 13, 16, 255))
        .with_bounds(bounds)
        .with_autoplay(true)
        .with_url(&initial_webview_url)
        .with_initialization_script(SHORTCUT_INIT_SCRIPT)
        .with_initialization_script(WEBSTORE_INSTALL_SCRIPT)
        .with_initialization_script(CONTROLLER_JS);
    #[cfg(target_os = "windows")]
    {
        use wry::WebViewBuilderExtWindows;
        builder = builder.with_browser_extensions_enabled(true);
        // wry installs its own NewWindowRequested handler that marks every
        // popup as handled (killing window.opener) unless we provide one.
        // This is the hook that decides Allow (real popup), Deny or tab.
        let shared_pop = shared_blocker.clone();
        let proxy_pop = proxy.clone();
        builder = builder.with_new_window_req_handler(move |uri, _features| {
            // OAuth / SSO popups must stay real popups so the provider can
            // hand the token back to the opener script. `about:blank` is
            // included because Google Identity Services opens a blank popup
            // first and navigates it from the opener; WebView2 only raises
            // this event after user activation.
            if uri == "about:blank" || platform::is_auth_popup_url(&uri) {
                return wry::NewWindowResponse::Allow;
            }
            let (block_popups, adblock_on, wl, rules, page_url) = shared_pop
                .read()
                .map(|g| {
                    (
                        g.block_popups,
                        g.adblock_enabled,
                        g.whitelisted_domains.clone(),
                        g.custom_block_rules.clone(),
                        g.tab_urls.get(&tab_id).cloned(),
                    )
                })
                .unwrap_or((true, true, Default::default(), Vec::new(), None));
            if block_popups
                && adblock::AdBlocker::should_block(adblock_on, &uri, page_url.as_deref(), &wl, &rules)
            {
                let _ = proxy_pop.send_event(UserEvent::AdBlocked { tab_id });
            } else {
                let _ = proxy_pop.send_event(UserEvent::OpenNewTab { url: uri });
            }
            wry::NewWindowResponse::Deny
        });
    }
    if register_pacbrowse_protocol {
        builder = builder.with_custom_protocol("pacbrowse".to_string(), move |_webview_id, request| {
            let path = request.uri().path();
            if let Some(wav) = lookup_sfx_wav(path) {
                return Response::builder()
                    .status(StatusCode::OK)
                    .header("Content-Type", "audio/wav")
                    .header("Access-Control-Allow-Origin", "*")
                    .header("Cache-Control", "public, max-age=31536000, immutable")
                    .body(Cow::Borrowed(wav))
                    .unwrap();
            }
            let host = request.uri().host().unwrap_or("");
            let page = extract_pacbrowse_page(host, path);
            let guard = data_proto.read().unwrap();
            let cur_id = active_proto.load(std::sync::atomic::Ordering::Relaxed);
            let retry = retry_proto
                .read()
                .ok()
                .and_then(|m| m.get(&cur_id).or_else(|| m.get(&tab_id)).cloned())
                .unwrap_or_else(|| "https://www.google.com".to_string());
            let mut exts = ext_proto.read().map(|g| g.clone()).unwrap_or_default();
            merge_extension_pins(&mut exts, &guard);
            let resp = render_custom_page(page, &guard, &retry, &exts);
            drop(guard);
            // Keep `pending_restore_session` in memory until the user clicks
            // Restore or Dismiss: clearing it here made the Restore button a
            // no-op. It is already cleared in the saved profile at startup, so
            // it can't re-prompt after a relaunch.
            resp
        });
    }
    let builder = builder
        .with_document_title_changed_handler(move |title| {
            let _ = proxy_title.send_event(UserEvent::PageTitleChanged { tab_id, title });
        })
        .with_navigation_handler(move |url| {
            let clean = normalize_display_url(&url);
            {
                let _bw = perf::blocker_write_span();
                if let Ok(mut g) = shared_nav.write() {
                    g.tab_urls.insert(tab_id, clean.clone());
                }
            }
            let _ = proxy_nav.send_event(UserEvent::PageUrlChanged { tab_id, url: clean });
            true
        })
        .with_on_page_load_handler(move |event, url| {
            if matches!(event, wry::PageLoadEvent::Finished) {
                let clean = normalize_display_url(&url);
                let _ = proxy_url.send_event(UserEvent::PageUrlChanged { tab_id, url: clean });
            }
        })
        .with_initialization_script(
            r#"
            (() => {
                try {
                    if (window.__pacUrlWatch) return;
                    window.__pacUrlWatch = true;
                    const ping = () => {
                        try {
                            if (window.ipc && typeof window.ipc.postMessage === 'function') {
                                window.ipc.postMessage(JSON.stringify({ type: 'url_changed', url: location.href }));
                            }
                        } catch (_) {}
                    };
                    for (const m of ['pushState', 'replaceState']) {
                        const orig = history[m];
                        if (typeof orig !== 'function') continue;
                        history[m] = function () {
                            const r = orig.apply(this, arguments);
                            ping();
                            return r;
                        };
                    }
                    window.addEventListener('popstate', ping);
                    window.addEventListener('hashchange', ping);
                } catch (_) {}
            })();
            "#,
        )
        .with_ipc_handler(move |req| {
            let _ = proxy_ipc.send_event(UserEvent::PageIpc {
                tab_id,
                raw: req.body().to_string(),
            });
        });
    let webview = match host.build(builder) {
        Ok(wv) => wv,
        Err(e) => {
            // No panic on the tab-creation path: extension clicks
            // (popup fallback, options, side panel) all land here, and
            // a failed controller creation must degrade to "no new
            // tab", never take the whole browser down.
            eprintln!("failed to build tab webview for {initial_url}: {e}");
            return None;
        }
    };

    platform::install_tab_hooks(&webview, tab_id, shared_blocker.clone(), proxy.clone());
    if let Ok(g) = data.read() {
        platform::set_webview_color_scheme(&webview, &g.settings.theme_mode);
    }
    Some(webview)
}

/// Merges persisted toolbar pins into an extension list before it is
/// cached or pushed to the chrome / settings UIs.
fn merge_extension_pins(
    list: &mut [platform::BrowserExtensionInfo],
    data: &BrowserData,
) {
    for info in list.iter_mut() {
        info.pinned = data.settings.is_extension_pinned(&info.id);
    }
}

/// Bounds of the extension action-popup overlay: a Chrome-sized panel
/// (360px wide, up to 480px tall) anchored under the nav bar at the
/// right edge of the window.
fn ext_popup_rect(window: &Window, chrome_h: u32) -> Rect {
    let (win_w, win_h) = platform::window_logical_size(window);
    let w = 360.0f64.min((win_w - 16.0).max(200.0));
    let h = 480.0f64.min((win_h - chrome_h as f64 - 16.0).max(160.0));
    Rect {
        position: LogicalPosition::new((win_w - w - 12.0).max(0.0), chrome_h as f64 + 4.0).into(),
        size: LogicalSize::new(w, h).into(),
    }
}

/// Builds the extension popup overlay webview with a BLANK page.
///
/// wry's `build_as_child` creates the WebView2 controller
/// synchronously: it blocks the event-loop thread until the runtime
/// hands the controller back. Doing that inside a click handler with
/// a `chrome-extension://` page as the initial load can stall the
/// whole UI indefinitely (Windows reports the app "not responding")
/// when the extension's service worker is slow to spin up. So the
/// overlay is only ever built blank (see the warm-up in the
/// ExtensionsUpdated handler) and extension pages are reached via
/// `load_url`, an async navigation that cannot block the UI thread.
fn build_ext_popup_overlay(
    host: &WebViewHost,
    web_context: &mut WebContext,
    proxy: &EventLoopProxy<UserEvent>,
    rect: Rect,
) -> Result<WebView, String> {
    let proxy_newwin = proxy.clone();
    // No IPC handler: extension pages must not reach ChromeIpc.
    #[allow(unused_mut)]
    let mut builder = WebViewBuilder::new_with_web_context(web_context)
        .with_bounds(rect)
        .with_visible(false)
        .with_url("about:blank");
    #[cfg(target_os = "windows")]
    {
        use wry::WebViewBuilderExtWindows;
        builder = builder.with_browser_extensions_enabled(true);
        // Links a popup opens in a new window become tabs instead of
        // dying in the overlay.
        builder = builder.with_new_window_req_handler(move |uri, _features| {
            if uri.starts_with("http://") || uri.starts_with("https://") {
                let _ = proxy_newwin.send_event(UserEvent::OpenNewTab { url: uri });
            }
            wry::NewWindowResponse::Deny
        });
    }
    #[cfg(not(target_os = "windows"))]
    let _ = proxy_newwin;
    host.build(builder).map_err(|e| e.to_string())
}

thread_local! {
    /// The docked side-panel WebView, warmed up blank in the
    /// ExtensionsUpdated handler (never built in a click handler, for
    /// the same freeze reason as the popup overlay) and reached only
    /// via `load_url`. Kept in a thread-local so `layout_views` —
    /// which is called from many places that do not own the panel —
    /// can position it on every relayout. The event loop and layout
    /// all run on this thread.
    static SIDE_PANEL_WV: std::cell::RefCell<Option<WebView>> = const { std::cell::RefCell::new(None) };
    /// Whether the side panel is currently docked open. Separate from
    /// the WebView's own visibility so layout can reserve space for it
    /// before/without touching the WebView.
    static SIDE_PANEL_OPEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The split-view divider strip WebView (non-Linux only; Linux
    /// draws a native GTK divider). Built once at startup, hidden
    /// unless a split is active, and positioned by `layout_views` in
    /// the gap between the panes, exactly like the side panel.
    static SPLIT_DIVIDER_WV: std::cell::RefCell<Option<WebView>> = const { std::cell::RefCell::new(None) };
    /// Last geometry pushed into the divider page as
    /// `(left_w, avail_w)` (rounded), so `layout_views` only pays an
    /// `evaluate_script` when the divider actually moved.
    static SPLIT_DIVIDER_GEOM: std::cell::Cell<Option<(i64, i64)>> = const { std::cell::Cell::new(None) };
    static LAYOUT_CACHE: std::cell::RefCell<LayoutCache> = std::cell::RefCell::new(LayoutCache::new());
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct AppliedWvState {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    visible: bool,
}

impl AppliedWvState {
    const EPS: f64 = 0.01;

    fn rect_eq(&self, x: f64, y: f64, width: f64, height: f64) -> bool {
        (self.x - x).abs() <= Self::EPS
            && (self.y - y).abs() <= Self::EPS
            && (self.width - width).abs() <= Self::EPS
            && (self.height - height).abs() <= Self::EPS
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct ApplyActions {
    set_bounds: bool,
    set_visible: bool,
}

fn plan_slot_show(
    slot: &mut Option<AppliedWvState>,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> ApplyActions {
    match slot {
        Some(prev) => {
            let (set_bounds, next_rect) = if prev.rect_eq(x, y, width, height) {
                (false, (prev.x, prev.y, prev.width, prev.height))
            } else {
                (true, (x, y, width, height))
            };
            let set_visible = !prev.visible;
            *slot = Some(AppliedWvState {
                x: next_rect.0,
                y: next_rect.1,
                width: next_rect.2,
                height: next_rect.3,
                visible: true,
            });
            ApplyActions {
                set_bounds,
                set_visible,
            }
        }
        None => {
            *slot = Some(AppliedWvState {
                x,
                y,
                width,
                height,
                visible: true,
            });
            ApplyActions {
                set_bounds: true,
                set_visible: true,
            }
        }
    }
}

fn plan_slot_hide(slot: &mut Option<AppliedWvState>) -> ApplyActions {
    match slot {
        Some(prev) => {
            let set_visible = prev.visible;
            prev.visible = false;
            ApplyActions {
                set_bounds: false,
                set_visible,
            }
        }
        None => {
            // NaN sentinel guarantees a never-positioned hidden slot cannot
            // falsely match a subsequent show at (0, 0, 0, 0).
            *slot = Some(AppliedWvState {
                x: f64::NAN,
                y: f64::NAN,
                width: f64::NAN,
                height: f64::NAN,
                visible: false,
            });
            ApplyActions {
                set_bounds: false,
                set_visible: true,
            }
        }
    }
}

#[derive(Debug, Default)]
struct LayoutCache {
    chrome: Option<AppliedWvState>,
    tabs: HashMap<u64, AppliedWvState>,
    side_panel: Option<AppliedWvState>,
    divider: Option<AppliedWvState>,
    divider_z_dirty: bool,
    scale_factor: Option<f64>,
}

impl LayoutCache {
    fn new() -> Self {
        Self::default()
    }

    fn invalidate(&mut self) {
        self.chrome = None;
        self.tabs.clear();
        self.side_panel = None;
        self.divider = None;
        self.divider_z_dirty = true;
    }

    fn invalidate_divider_z(&mut self) {
        self.divider_z_dirty = true;
    }

    fn update_scale_factor(&mut self, scale_factor: f64) -> bool {
        let changed = match self.scale_factor {
            Some(prev) => (prev - scale_factor).abs() > 1e-4,
            None => true,
        };
        self.scale_factor = Some(scale_factor);
        changed
    }

    fn plan_chrome_show(&mut self, x: f64, y: f64, width: f64, height: f64) -> ApplyActions {
        plan_slot_show(&mut self.chrome, x, y, width, height)
    }

    fn plan_chrome_hide(&mut self) -> ApplyActions {
        plan_slot_hide(&mut self.chrome)
    }

    fn plan_tab_show(&mut self, id: u64, x: f64, y: f64, width: f64, height: f64) -> ApplyActions {
        let mut slot = self.tabs.get(&id).copied();
        let actions = plan_slot_show(&mut slot, x, y, width, height);
        if let Some(state) = slot {
            self.tabs.insert(id, state);
        }
        actions
    }

    fn plan_tab_hide(&mut self, id: u64) -> ApplyActions {
        let mut slot = self.tabs.get(&id).copied();
        let actions = plan_slot_hide(&mut slot);
        if let Some(state) = slot {
            self.tabs.insert(id, state);
        }
        actions
    }

    fn remove_tab(&mut self, id: u64) {
        self.tabs.remove(&id);
    }

    fn plan_side_panel_show(&mut self, x: f64, y: f64, width: f64, height: f64) -> ApplyActions {
        plan_slot_show(&mut self.side_panel, x, y, width, height)
    }

    fn plan_side_panel_hide(&mut self) -> ApplyActions {
        plan_slot_hide(&mut self.side_panel)
    }

    /// Returns `(actions, bring_to_front)` for showing the split divider.
    fn plan_divider_show(
        &mut self,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    ) -> (ApplyActions, bool) {
        let actions = plan_slot_show(&mut self.divider, x, y, width, height);
        let raise = actions.set_bounds || actions.set_visible || self.divider_z_dirty;
        self.divider_z_dirty = false;
        (actions, raise)
    }

    fn plan_divider_hide(&mut self) -> ApplyActions {
        self.divider_z_dirty = false;
        plan_slot_hide(&mut self.divider)
    }
}

fn invalidate_layout_cache() {
    LAYOUT_CACHE.with(|c| c.borrow_mut().invalidate());
}

fn invalidate_divider_z() {
    LAYOUT_CACHE.with(|c| c.borrow_mut().invalidate_divider_z());
}

fn side_panel_has_webview() -> bool {
    SIDE_PANEL_WV.with(|c| c.borrow().is_some())
}

fn side_panel_is_open() -> bool {
    SIDE_PANEL_OPEN.with(|c| c.get())
}

/// Closes the docked panel: clears the open flag and hides the
/// WebView. The caller relayouts so the tab content reclaims the
/// width. The WebView itself is kept alive (blank-warm for next use).
fn close_side_panel_view() {
    SIDE_PANEL_OPEN.with(|c| c.set(false));
    SIDE_PANEL_WV.with(|c| {
        if let Some(wv) = c.borrow().as_ref() {
            let _ = wv.set_visible(false);
        }
    });
    invalidate_layout_cache();
}

/// Remembers the split ratio in Settings (debounced save) so new
/// splits open where the user left the divider, across restarts.
/// Only writes when the value actually changed, so a drag does not
/// queue a save per pointer move.
fn persist_split_ratio(data: &Arc<RwLock<BrowserData>>, ratio: f64) {
    let mut g = data.write().unwrap();
    if (g.settings.split_ratio - ratio).abs() > f64::EPSILON {
        g.settings.split_ratio = ratio;
        let _sd = perf::save_debounced_clone_span();
        g.save_debounced();
    }
}

/// Serves the split divider page over its own custom protocol, the
/// same way the chrome page is served. The divider used to be the
/// app's only `with_html` WebView — and the only one that never
/// painted at runtime (v0.3.10 click-test: no strip, no dots, drags
/// went nowhere), while every URL-loaded WebView in the app paints.
/// Factored out of the builder so a unit test can pin the exact
/// bytes the protocol hands the strip.
#[cfg(not(target_os = "linux"))]
fn divider_protocol_response() -> Response<Cow<'static, [u8]>> {
    Response::builder()
        .status(StatusCode::OK)
        .header("Content-Type", "text/html; charset=utf-8")
        .body(Cow::Borrowed(SPLIT_DIVIDER_HTML.as_bytes()))
        .unwrap()
}

/// Where a divider build failure is recorded (see the build site in
/// `run`): the app data dir, next to the WebView profile. The
/// release GUI has no visible stderr, so without this file a failed
/// build would leave no trace at all.
#[cfg(not(target_os = "linux"))]
fn divider_error_path() -> std::path::PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("PacBrowse")
        .join("divider-error.txt")
}

/// Handles IPC from the split divider page: drag moves arrive as
/// absolute left-edge positions (the page knows the divider's
/// current geometry because the host pushes it in), are converted to
/// a ratio with the pure `split_view` math, and then take exactly
/// the same path as a Linux GTK divider drag (`ResizeSplit` clamps,
/// relayouts, persists, and updates the chrome ratio label). A
/// double-click on the strip resets to an even split.
#[cfg(not(target_os = "linux"))]
fn handle_split_divider_ipc(body: &str, proxy: &EventLoopProxy<UserEvent>) {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(body) else {
        return;
    };
    match v.get("type").and_then(|t| t.as_str()) {
        Some("split_drag") => {
            let (Some(left), Some(avail)) = (
                v.get("left").and_then(|n| n.as_f64()),
                v.get("avail").and_then(|n| n.as_f64()),
            ) else {
                return;
            };
            let ratio = split_view::ratio_for_left(avail, left);
            let _ = proxy.send_event(UserEvent::ResizeSplit { ratio });
        }
        Some("split_reset") => {
            let _ = proxy.send_event(UserEvent::ResizeSplit {
                ratio: split_view::DEFAULT_RATIO,
            });
        }
        _ => {}
    }
}

/// Positions the split divider WebView in the gap between the panes
/// (or hides it). `geom` is `(left_w, avail_w)` when a split is on
/// screen; `None` hides the strip. Called from `layout_views` on
/// every relayout, mirroring the side panel block there.
#[cfg(not(target_os = "linux"))]
fn position_split_divider(geom: Option<(f64, f64)>, y: f64, h: f64) {
    SPLIT_DIVIDER_WV.with(|c| {
        let borrowed = c.borrow();
        let Some(wv) = borrowed.as_ref() else {
            return;
        };
        match geom {
            Some((left_w, avail_w)) => {
                let (actions, need_raise) = LAYOUT_CACHE.with(|lc| {
                    lc.borrow_mut()
                        .plan_divider_show(left_w, y, split_view::DIVIDER_WIDTH, h)
                });
                if actions.set_bounds {
                    let _ = wv.set_bounds(Rect {
                        position: LogicalPosition::new(left_w, y).into(),
                        size: LogicalSize::new(split_view::DIVIDER_WIDTH, h).into(),
                    });
                }
                if actions.set_visible {
                    let _ = wv.set_visible(true);
                }
                // The strip is built before every tab WebView, so in
                // child-window z-order it starts underneath them and
                // can end up painted over / unhittable; raise it
                // whenever it is shown, moved, resized, or its z-order
                // is invalidated.
                if need_raise {
                    platform::bring_to_front(wv);
                }
                let key = (left_w.round() as i64, avail_w.round() as i64);
                if SPLIT_DIVIDER_GEOM.with(|g| g.get()) != Some(key) {
                    SPLIT_DIVIDER_GEOM.with(|g| g.set(Some(key)));
                    let js = format!(
                        "window.__dividerGeom && window.__dividerGeom({left_w}, {avail_w});"
                    );
                    let _ = wv.evaluate_script(&js);
                }
            }
            None => {
                let actions = LAYOUT_CACHE.with(|lc| lc.borrow_mut().plan_divider_hide());
                if actions.set_visible {
                    let _ = wv.set_visible(false);
                }
                SPLIT_DIVIDER_GEOM.with(|g| g.set(None));
            }
        }
    });
}

/// Bounds of the docked side panel for the current window size, as a
/// wry `Rect`. Falls back to a small hidden rect when the window is
/// too small to host a panel.
fn side_panel_rect(window: &Window, chrome_h: u32) -> Rect {
    let (win_w, win_h) = platform::window_logical_size(window);
    match side_panel::panel_rect(win_w, win_h, chrome_h as f64, true, side_panel::DEFAULT_WIDTH) {
        Some((x, y, w, h)) => Rect {
            position: LogicalPosition::new(x, y).into(),
            size: LogicalSize::new(w, h).into(),
        },
        None => Rect {
            position: LogicalPosition::new(0.0, chrome_h as f64).into(),
            size: LogicalSize::new(200.0, 200.0).into(),
        },
    }
}

/// Builds the docked side-panel webview with a BLANK page, exactly
/// like the popup overlay: same shared WebContext/profile, browser
/// extensions enabled on Windows, no IPC handler (extension pages
/// must not reach ChromeIpc). Unlike the overlay it is NOT dismissed
/// on focus loss — it docks on the window beside whatever tab is
/// active, and closes only when its extension's toolbar button is
/// clicked again (or the extension is removed).
fn build_side_panel_webview(
    host: &WebViewHost,
    web_context: &mut WebContext,
    proxy: &EventLoopProxy<UserEvent>,
    rect: Rect,
) -> Result<WebView, String> {
    let proxy_newwin = proxy.clone();
    #[allow(unused_mut)]
    let mut builder = WebViewBuilder::new_with_web_context(web_context)
        .with_bounds(rect)
        .with_visible(false)
        .with_url("about:blank");
    #[cfg(target_os = "windows")]
    {
        use wry::WebViewBuilderExtWindows;
        builder = builder.with_browser_extensions_enabled(true);
        builder = builder.with_new_window_req_handler(move |uri, _features| {
            if uri.starts_with("http://") || uri.starts_with("https://") {
                let _ = proxy_newwin.send_event(UserEvent::OpenNewTab { url: uri });
            }
            wry::NewWindowResponse::Deny
        });
    }
    #[cfg(not(target_os = "windows"))]
    let _ = proxy_newwin;
    host.build(builder).map_err(|e| e.to_string())
}

fn chrome_height(data: &BrowserData, find_open: bool, dl_bar_open: bool, default_bar_open: bool) -> u32 {
    let mut h = 40 + 44; // custom titlebar + nav bar
    if data.settings.show_bookmarks_bar && !data.bookmarks.is_empty() {
        h += 30;
    }
    if find_open {
        h += 36;
    }
    if dl_bar_open {
        h += 42;
    }
    if default_bar_open {
        h += 38;
    }
    h
}

static FULLSCREEN_ACTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static CHROME_HIDDEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static DEFAULT_BROWSER_BAR_OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
thread_local! {
    static CHROME_DROPDOWN_RECT: std::cell::Cell<Option<(f64, f64, f64, f64)>> = const { std::cell::Cell::new(None) };
}

#[cfg(target_os = "linux")]
thread_local! {
    static SETTINGS_POPUP: std::cell::RefCell<Option<(gtk::Window, WebView)>> = const { std::cell::RefCell::new(None) };
}

#[cfg(target_os = "linux")]
thread_local! {
    static DOWNLOADS_POPUP: std::cell::RefCell<Option<(gtk::Window, WebView)>> = const { std::cell::RefCell::new(None) };
}

/// Downloads dropdown rendered in its own opaque popup window.
#[cfg(target_os = "linux")]
fn open_downloads_popup(window: &Window, web_context: &mut WebContext, proxy: &EventLoopProxy<UserEvent>) {
    use gtk::prelude::*;
    use wry::WebViewBuilderExtUnix;

    DOWNLOADS_POPUP.with(|p| {
        if let Some((w, _)) = p.borrow_mut().take() { w.close(); }
    });

    let popup = gtk::Window::new(gtk::WindowType::Popup);
    popup.set_title("Downloads");
    popup.set_decorated(false);
    popup.set_resizable(false);
    popup.set_size_request(380, 200);
    popup.set_app_paintable(true);
    if let Some(screen) = gdk::Screen::default() {
        if let Some(visual) = screen.rgba_visual() { popup.set_visual(Some(&visual)); }
    }
    let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
    popup.add(&container);

    let (ww, _wh) = platform::window_logical_size(window);
    popup.move_((ww as i32 - 380 - 10).max(0), 88);

    let proxy_popup = proxy.clone();
    let builder = WebViewBuilder::new_with_web_context(web_context)
        .with_bounds(Rect {
            position: LogicalPosition::new(0.0, 0.0).into(),
            size: LogicalSize::new(380.0, 200.0).into(),
        })
        .with_transparent(true)
        .with_url("pacbrowse-chrome://index.html?popup=downloads")
        .with_initialization_script(SHORTCUT_INIT_SCRIPT)
        .with_ipc_handler(move |req| {
            let _ = proxy_popup.send_event(UserEvent::ChromeIpc(req.body().to_string()));
        });

    match builder.build_gtk(&container.upcast::<gtk::Container>()) {
        Ok(wv) => { popup.connect_leave_notify_event(|w, _| { use gtk::prelude::*; w.close(); gtk::glib::Propagation::Stop }); popup.connect_destroy(|_| DOWNLOADS_POPUP.with(|p| *p.borrow_mut() = None)); popup.show_all(); DOWNLOADS_POPUP.with(|p| *p.borrow_mut() = Some((popup, wv))); }
        Err(e) => { eprintln!("failed to open downloads popup: {e}"); popup.close(); }
    }
}

#[cfg(target_os = "linux")]
fn toggle_downloads_popup(window: &Window, web_context: &mut WebContext, proxy: &EventLoopProxy<UserEvent>) {
    let open = DOWNLOADS_POPUP.with(|p| p.borrow().is_some());
    if open {
        close_downloads_popup();
    } else {
        open_downloads_popup(window, web_context, proxy);
    }
}

#[cfg(target_os = "linux")]
fn close_downloads_popup() {
    use gtk::prelude::*;
    DOWNLOADS_POPUP.with(|p| { if let Some((w, _)) = p.borrow_mut().take() { w.close(); } });
}

/// Settings dropdown rendered in its own opaque popup window instead of a
/// transparent chrome webview expanded over the page, which flashed on repaint.
#[cfg(target_os = "linux")]
fn open_settings_popup(window: &Window, web_context: &mut WebContext, proxy: &EventLoopProxy<UserEvent>) {
    use gtk::prelude::*;
    use wry::WebViewBuilderExtUnix;

    SETTINGS_POPUP.with(|p| {
        if let Some((w, _)) = p.borrow_mut().take() {
            w.close();
        }
    });

    let popup = gtk::Window::new(gtk::WindowType::Popup);
    popup.set_title("Settings");
    popup.set_decorated(false);
    popup.set_resizable(false);
    popup.set_size_request(560, 200);
    popup.set_app_paintable(true);
    if let Some(screen) = gdk::Screen::default() {
        if let Some(visual) = screen.rgba_visual() {
            popup.set_visual(Some(&visual));
        }
    }
    let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
    popup.add(&container);

    let (ww, _wh) = platform::window_logical_size(window);
    // popup width is 560; right-align it just off the screen edge.
    popup.move_((ww as i32 - 560).max(0), 88);

    let proxy_popup = proxy.clone();
    let builder = WebViewBuilder::new_with_web_context(web_context)
        .with_bounds(Rect {
            position: LogicalPosition::new(0.0, 0.0).into(),
            size: LogicalSize::new(560.0, 200.0).into(),
        })
        .with_transparent(true)
        .with_url("pacbrowse-chrome://index.html?popup=settings")
        .with_initialization_script(SHORTCUT_INIT_SCRIPT)
        .with_ipc_handler(move |req| {
            let _ = proxy_popup.send_event(UserEvent::ChromeIpc(req.body().to_string()));
        });

    match builder.build_gtk(&container.upcast::<gtk::Container>()) {
        Ok(wv) => {
            // Close when the mouse/control leaves the popup box; clear state on destroy.
            popup.connect_leave_notify_event(|w, _| { use gtk::prelude::*; w.close(); gtk::glib::Propagation::Stop });
            popup.connect_destroy(|_| SETTINGS_POPUP.with(|p| *p.borrow_mut() = None));
            popup.show_all();
            SETTINGS_POPUP.with(|p| *p.borrow_mut() = Some((popup, wv)));
        }
        Err(e) => {
            eprintln!("failed to open settings popup: {e}");
            popup.close();
        }
    }
}

#[cfg(target_os = "linux")]
fn resize_settings_popup(width: f64, height: f64) {
    use gtk::prelude::*;
    let w = width.round().max(100.0) as i32;
    let h = height.round().max(80.0) as i32;
    SETTINGS_POPUP.with(|p| {
        if let Some((win, wv)) = p.borrow().as_ref() {
            win.set_size_request(w, h);
            win.resize(w, h);
            let _ = wv.set_bounds(Rect {
                position: LogicalPosition::new(0.0, 0.0).into(),
                size: LogicalSize::new(w as f64, h as f64).into(),
            });
        }
    });
}

#[cfg(target_os = "linux")]
fn toggle_settings_popup(window: &Window, web_context: &mut WebContext, proxy: &EventLoopProxy<UserEvent>) {
    let open = SETTINGS_POPUP.with(|p| p.borrow().is_some());
    if open {
        close_settings_popup();
    } else {
        open_settings_popup(window, web_context, proxy);
    }
}

#[cfg(target_os = "linux")]
fn close_settings_popup() {
    use gtk::prelude::*;
    SETTINGS_POPUP.with(|p| {
        if let Some((w, _)) = p.borrow_mut().take() {
            w.close();
        }
    });
}

fn layout_views(
    window: &Window,
    chrome: &WebView,
    tabs: &[Tab],
    active_tab_id: u64,
    split_groups: &[SplitGroup],
    chrome_h: u32,
    dropdown_extra: u32,
) {
    let _lv_perf = perf::layout_views_span();
    let (win_w, win_h) = platform::window_logical_size(window);
    let is_fs = FULLSCREEN_ACTIVE.load(std::sync::atomic::Ordering::Relaxed);
    let ch = if is_fs { 0.0 } else { chrome_h as f64 };
    let chrome_total_h = if is_fs {
        0.0
    } else {
        ((chrome_h + dropdown_extra) as f64).min(win_h)
    };
    let content_h = (win_h - ch).max(100.0);

    let prev_hidden = CHROME_HIDDEN.swap(is_fs, std::sync::atomic::Ordering::Relaxed);
    if is_fs {
        let actions = LAYOUT_CACHE.with(|lc| lc.borrow_mut().plan_chrome_hide());
        if actions.set_visible || !prev_hidden {
            let _ = chrome.set_visible(false);
            platform::set_chrome_overlay_visible(chrome, false);
        }
    } else {
        let actions = LAYOUT_CACHE.with(|lc| lc.borrow_mut().plan_chrome_show(0.0, 0.0, win_w, chrome_total_h));
        if actions.set_visible || prev_hidden {
            let _ = chrome.set_visible(true);
            platform::set_chrome_overlay_visible(chrome, true);
        }
        if actions.set_bounds {
            let _ = chrome.set_bounds(Rect {
                position: LogicalPosition::new(0.0, 0.0).into(),
                size: LogicalSize::new(win_w, chrome_total_h).into(),
            });
        }
        let dropdown_rect = CHROME_DROPDOWN_RECT.with(|c| c.get());
        platform::sync_chrome_overlay_size(chrome, win_w, chrome_total_h, chrome_h, dropdown_rect);
    }

    // When the extension side panel is docked, tab/split content only
    // gets the width left of it (panel + gap reserved at the right
    // edge). The chrome bar still spans the full window width above.
    // Fullscreen overrides the dock: content takes the whole window
    // and the panel hides, but its open flag is left untouched, so
    // exiting fullscreen docks it again exactly as it was.
    let panel_open = side_panel_is_open() && !is_fs;
    let avail_w = side_panel::content_width(win_w, panel_open, side_panel::DEFAULT_WIDTH);

    let active_split = split_groups
        .iter()
        .find(|sg| sg.left_id == active_tab_id || sg.right_id == active_tab_id);

    // Geometry for the WebView divider strip (non-Linux), filled in
    // when a split is laid out below.
    let mut divider_geom: Option<(f64, f64)> = None;
    if let Some(sg) = active_split {
        let (left_w, right_x, right_w) = split_view::pane_geometry(avail_w, sg.ratio);

        for tab in tabs {
            if tab.id == sg.left_id {
                let actions = LAYOUT_CACHE.with(|lc| lc.borrow_mut().plan_tab_show(tab.id, 0.0, ch, left_w, content_h));
                if actions.set_visible {
                    let _ = tab.webview.set_visible(true);
                }
                if actions.set_bounds {
                    let _ = tab.webview.set_bounds(Rect {
                        position: LogicalPosition::new(0.0, ch).into(),
                        size: LogicalSize::new(left_w, content_h).into(),
                    });
                }
            } else if tab.id == sg.right_id {
                let actions = LAYOUT_CACHE.with(|lc| lc.borrow_mut().plan_tab_show(tab.id, right_x, ch, right_w, content_h));
                if actions.set_visible {
                    let _ = tab.webview.set_visible(true);
                }
                if actions.set_bounds {
                    let _ = tab.webview.set_bounds(Rect {
                        position: LogicalPosition::new(right_x, ch).into(),
                        size: LogicalSize::new(right_w, content_h).into(),
                    });
                }
            } else {
                let actions = LAYOUT_CACHE.with(|lc| lc.borrow_mut().plan_tab_hide(tab.id));
                if actions.set_visible {
                    let _ = tab.webview.set_visible(false);
                }
            }
        }
        platform::update_split_divider(true, left_w, ch, content_h, avail_w);
        // Fullscreen hides the divider strip like the rest of the
        // chrome; the split itself keeps its ratio underneath.
        if !is_fs {
            divider_geom = Some((left_w, avail_w));
        }
    } else {
        for tab in tabs {
            let is_active = tab.id == active_tab_id;
            if is_active {
                let actions = LAYOUT_CACHE.with(|lc| lc.borrow_mut().plan_tab_show(tab.id, 0.0, ch, avail_w, content_h));
                if actions.set_visible {
                    let _ = tab.webview.set_visible(true);
                }
                if actions.set_bounds {
                    let _ = tab.webview.set_bounds(Rect {
                        position: LogicalPosition::new(0.0, ch).into(),
                        size: LogicalSize::new(avail_w, content_h).into(),
                    });
                }
            } else {
                let actions = LAYOUT_CACHE.with(|lc| lc.borrow_mut().plan_tab_hide(tab.id));
                if actions.set_visible {
                    let _ = tab.webview.set_visible(false);
                }
            }
        }
        platform::update_split_divider(false, 0.0, ch, content_h, avail_w);
    }
    #[cfg(target_os = "linux")]
    let _ = divider_geom;
    #[cfg(not(target_os = "linux"))]
    position_split_divider(divider_geom, ch, content_h);
    // Position the docked side panel (or keep it hidden). It docks on
    // the window, not on a tab, so it survives tab switches and is
    // repositioned by every relayout, resizes included. It is never
    // hidden by the popup overlay's focus-loss dismissal.
    SIDE_PANEL_WV.with(|c| {
        if let Some(wv) = c.borrow().as_ref() {
            match side_panel::panel_rect(win_w, win_h, ch, panel_open, side_panel::DEFAULT_WIDTH) {
                Some((x, y, w, h)) => {
                    let actions = LAYOUT_CACHE.with(|lc| lc.borrow_mut().plan_side_panel_show(x, y, w, h));
                    if actions.set_bounds {
                        let _ = wv.set_bounds(Rect {
                            position: LogicalPosition::new(x, y).into(),
                            size: LogicalSize::new(w, h).into(),
                        });
                    }
                    if actions.set_visible {
                        let _ = wv.set_visible(true);
                    }
                }
                None => {
                    let actions = LAYOUT_CACHE.with(|lc| lc.borrow_mut().plan_side_panel_hide());
                    if actions.set_visible {
                        let _ = wv.set_visible(false);
                    }
                }
            }
        }
    });
    if dropdown_extra > 0 {
        platform::bring_to_front(chrome);
        // Ensure the split divider re-raises once the dropdown closes.
        invalidate_divider_z();
    }
}

thread_local! {
    /// Last payload pushed to the chrome webview, so identical re-renders are
    /// skipped. Reset on ChromeReady so a reloaded chrome page always gets the
    /// current state.
    static LAST_CHROME_UI_JS: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

fn sync_chrome_ui(
    chrome: &WebView,
    tabs: &[Tab],
    active_tab_id: u64,
    split_groups: &[SplitGroup],
    data: &BrowserData,
) {
    let active_tab = tabs.iter().find(|t| t.id == active_tab_id);
    let active_url = active_tab.map(|t| t.url.as_str()).unwrap_or("");
    let active_blocked = active_tab.map(|t| t.blocked_count).unwrap_or(0);
    let is_bookmarked = data.is_bookmarked(active_url);

    let tab_summaries: Vec<serde_json::Value> = tabs
        .iter()
        .map(|t| {
            serde_json::json!({
                "id": t.id,
                "title": t.title,
                "url": t.url,
            })
        })
        .collect();

    let payload = serde_json::json!({
        "appVersion": env!("CARGO_PKG_VERSION"),
        "platform": std::env::consts::OS,
        "tabs": tab_summaries,
        "splitGroups": split_groups,
        "activeTabId": active_tab_id,
        "activeUrl": active_url,
        "isBookmarked": is_bookmarked,
        "adblockEnabled": data.settings.adblock_enabled,
        "activeBlockedCount": active_blocked,
        "totalBlocked": data.total_ads_blocked,
        "settings": data.settings,
        "username": data.pacman.username,
        "pacStyle": data.pacman.pac_style,
        "showBookmarksBar": data.settings.show_bookmarks_bar,
        "bookmarks": data.bookmarks,
        "history": data.history.iter().take(80).collect::<Vec<_>>(),
        "downloads": data.downloads.iter().take(40).collect::<Vec<_>>(),
        "defaultBrowserBarOpen": DEFAULT_BROWSER_BAR_OPEN.load(std::sync::atomic::Ordering::Relaxed),
    });

    let js = format!("window.renderChrome && window.renderChrome({});", payload);
    let changed = LAST_CHROME_UI_JS.with(|last| {
        let mut last = last.borrow_mut();
        if last.as_deref() == Some(js.as_str()) {
            false
        } else {
            *last = Some(js.clone());
            true
        }
    });
    if changed {
        let _ = chrome.evaluate_script(&js);
    }
    // Also sync any open popups (settings/downloads) built from the same chrome.html.
    sync_popups(&js);
}

fn sync_popups(js: &str) {
    #[cfg(target_os = "linux")]
    {
        SETTINGS_POPUP.with(|p| {
            if let Some((_, wv)) = p.borrow().as_ref() {
                let _ = wv.evaluate_script(js);
            }
        });
        DOWNLOADS_POPUP.with(|p| {
            if let Some((_, wv)) = p.borrow().as_ref() {
                let _ = wv.evaluate_script(js);
            }
        });
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = js;
    }
}

fn sync_downloads_ui(chrome: &WebView, data: &BrowserData, dl_bar_open: bool) {
    let payload = serde_json::json!({
        "downloads": data.downloads.iter().take(40).collect::<Vec<_>>(),
        "dlBarOpen": dl_bar_open,
    });
    let js = format!("window.__onDownloadsUpdated && window.__onDownloadsUpdated({});", payload);
    let _ = chrome.evaluate_script(&js);
    // keep an open downloads popup in sync
    #[cfg(target_os = "linux")]
    DOWNLOADS_POPUP.with(|p| {
        if let Some((_, wv)) = p.borrow().as_ref() {
            let _ = wv.evaluate_script(&js);
        }
    });
}

fn refresh_other_windows_async(proxy: &EventLoopProxy<UserEvent>) {
    let p = proxy.clone();
    std::thread::spawn(move || {
        let list = window_ipc::list_other_windows();
        let _ = p.send_event(UserEvent::OtherWindows(list));
    });
}

fn publish_self_window(ipc_port: Option<u16>, tabs: &[Tab], active_tab_id: u64) {
    if let Some(port) = ipc_port {
        let title = tabs
            .iter()
            .find(|t| t.id == active_tab_id)
            .map(|t| t.title.as_str())
            .unwrap_or("GridCade");
        window_ipc::publish_self(port, title, tabs.len());
    }
}

fn sync_shared_blocker(shared: &Arc<RwLock<SharedBlockerState>>, data: &BrowserData) {
    let _bw = perf::blocker_write_span();
    if let Ok(mut g) = shared.write() {
        g.adblock_enabled = data.settings.adblock_enabled;
        g.block_popups = data.settings.block_popups;
        g.cosmetic_filtering = data.settings.cosmetic_filtering;
        g.whitelisted_domains = data.settings.whitelisted_domains.clone();
        g.custom_block_rules = adblock::normalize_custom_rules(&data.settings.custom_block_rules);
    }
}

fn cleanup_update_residuals() {
    let tmp = std::env::temp_dir();
    for name in [
        "pacbrowse-update.tar.gz",
        "pacbrowse-update.exe",
        "PacBrowseSetup-update.exe",
    ] {
        let _ = std::fs::remove_file(tmp.join(name));
    }
    let _ = std::fs::remove_dir_all(tmp.join("pacbrowse-update-extract"));

    if let Ok(exe_path) = std::env::current_exe()
        && let Some(exe_dir) = exe_path.parent()
        && let Ok(entries) = std::fs::read_dir(exe_dir)
    {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() || path == exe_path {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_lowercase();
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase())
                .unwrap_or_default();
            let is_residual = matches!(ext.as_str(), "old" | "bak" | "tmp" | "new")
                || name.starts_with("pacbrowse-update")
                || name.starts_with("pacbrowse-old")
                || name.starts_with("pacbrowse.old")
                || name.starts_with("pacbrowsesetup-update");
            if is_residual {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
}

fn perform_self_update(url: &str, is_setup_exe: bool) -> Result<(), String> {
    cleanup_update_residuals();
    #[cfg(target_os = "linux")]
    {
        let _ = is_setup_exe;
        use std::os::unix::fs::PermissionsExt;
        let exe_path = std::env::current_exe().map_err(|e| e.to_string())?;
        let exe_dir = exe_path
            .parent()
            .ok_or_else(|| "Missing executable parent directory".to_string())?;
        let tmp_tar = std::env::temp_dir().join("pacbrowse-update.tar.gz");
        let tmp_dir = std::env::temp_dir().join("pacbrowse-update-extract");
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;

        let status = std::process::Command::new("curl")
            .args(["-fL", "-sS", url, "-o"])
            .arg(&tmp_tar)
            .status()
            .map_err(|e| format!("Failed to run curl: {e}"))?;
        if !status.success() {
            let _ = std::fs::remove_file(&tmp_tar);
            let _ = std::fs::remove_dir_all(&tmp_dir);
            return Err("Failed to download update archive".to_string());
        }

        let untar = std::process::Command::new("tar")
            .arg("-xzf")
            .arg(&tmp_tar)
            .arg("-C")
            .arg(&tmp_dir)
            .status()
            .map_err(|e| format!("Failed to extract update: {e}"))?;
        if !untar.success() {
            let _ = std::fs::remove_file(&tmp_tar);
            let _ = std::fs::remove_dir_all(&tmp_dir);
            return Err("Failed to extract update archive".to_string());
        }

        let new_bin = tmp_dir.join("pacbrowse");
        if !new_bin.exists() {
            let _ = std::fs::remove_file(&tmp_tar);
            let _ = std::fs::remove_dir_all(&tmp_dir);
            return Err("Update archive missing pacbrowse binary".to_string());
        }
        let staged_bin = exe_dir.join("pacbrowse.new");
        std::fs::copy(&new_bin, &staged_bin).map_err(|e| format!("Failed to stage binary: {e}"))?;
        std::fs::set_permissions(&staged_bin, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("Failed to chmod binary: {e}"))?;
        std::fs::rename(&staged_bin, &exe_path)
            .map_err(|e| format!("Failed to replace binary: {e}"))?;

        let new_icon = tmp_dir.join("icon.png");
        if new_icon.exists() {
            let _ = std::fs::copy(&new_icon, exe_dir.join("icon.png"));
        }
        let _ = std::fs::remove_file(&tmp_tar);
        let _ = std::fs::remove_dir_all(&tmp_dir);
        cleanup_update_residuals();

        std::process::Command::new(&exe_path)
            .spawn()
            .map_err(|e| format!("Updated, but failed to relaunch: {e}"))?;
        Ok(())
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let exe_path = std::env::current_exe().map_err(|e| e.to_string())?;
        let tmp_file = std::env::temp_dir().join(if is_setup_exe {
            "PacBrowseSetup-update.exe"
        } else {
            "pacbrowse-update.exe"
        });
        let dl_cmd = format!(
            "Invoke-WebRequest -Uri '{}' -OutFile '{}' -UseBasicParsing",
            url.replace('\'', "''"),
            tmp_file.display().to_string().replace('\'', "''")
        );
        let status = std::process::Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &dl_cmd])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map_err(|e| format!("Download failed: {e}"))?;
        if !status.success() || !tmp_file.exists() {
            return Err("Failed to download Windows update".to_string());
        }
        if is_setup_exe {
            std::process::Command::new(&tmp_file)
                .spawn()
                .map_err(|e| format!("Failed to launch setup: {e}"))?;
            return Ok(());
        }
        let pid = std::process::id();
        let exe_dir_str = exe_path
            .parent()
            .map(|p| p.display().to_string())
            .unwrap_or_default()
            .replace('\'', "''");
        let swap_cmd = format!(
            "while (Get-Process -Id {} -ErrorAction SilentlyContinue) {{ Start-Sleep -Milliseconds 150 }}; Move-Item -Force '{}' '{}'; Get-ChildItem -Path '{}' -File -ErrorAction SilentlyContinue | Where-Object {{ $_.Extension -in '.old','.bak','.tmp','.new' }} | Remove-Item -Force -ErrorAction SilentlyContinue; Start-Process '{}'",
            pid,
            tmp_file.display().to_string().replace('\'', "''"),
            exe_path.display().to_string().replace('\'', "''"),
            exe_dir_str,
            exe_path.display().to_string().replace('\'', "''"),
        );
        std::process::Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &swap_cmd])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Failed to schedule update swap: {e}"))?;
        Ok(())
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = (url, is_setup_exe);
        Err("Auto-update is not supported on this OS".to_string())
    }
}

fn resolve_cli_url(arg: &str, search_engine: &str) -> String {
    let s = arg.trim();
    if s.starts_with("http://")
        || s.starts_with("https://")
        || s.starts_with("pacbrowse://")
        || s.starts_with("file://")
    {
        return s.to_string();
    }
    let p = std::path::Path::new(s);
    if p.exists()
        && let Ok(abs) = std::fs::canonicalize(p)
        && let Ok(u) = url::Url::from_file_path(abs)
    {
        return u.to_string();
    }
    resolve_omnibox_input(s, search_engine)
}

fn main() {
    perf::mark("startup.begin", "");
    if let Some(arg) = std::env::args()
        .skip(1)
        .find(|a| !a.starts_with("--") && !a.trim().is_empty())
    {
        let others = window_ipc::list_other_windows();
        if let Some(win) = others.first() {
            let url = resolve_cli_url(&arg, "google");
            if window_ipc::send_tabs_to_window(win.pid, vec![url]).is_ok() {
                return;
            }
        }
    }
    std::thread::spawn(cleanup_update_residuals);
    std::thread::spawn(|| {
        if let Ok(exe) = std::env::current_exe() {
            let _ = default_browser::register_as_browser(&exe);
        }
    });
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    gamepad::start_gamepad_thread(proxy.clone());

    let app_icon = {
        let _s = perf::span("startup.load_icon");
        load_app_icon()
    };
    let window_builder = WindowBuilder::new()
        .with_title("GridCade")
        .with_decorations(false)
        .with_visible(false)
        .with_maximized(true)
        .with_window_icon(app_icon)
        .with_inner_size(LogicalSize::new(1280.0, 840.0))
        .with_min_inner_size(LogicalSize::new(640.0, 480.0));

    let window = window_builder
        .build(&event_loop)
        .expect("Failed to create window");

    let mut initial_data = {
        let _s = perf::span("startup.load_data");
        BrowserData::load()
    };
    // Cold-launch restore: capture previous session for a one-time prompt, then
    // clear the persisted field so it isn't re-offered until the next exit/crash.
    initial_data.pending_restore_session = std::mem::take(&mut initial_data.last_session);
    {
        let _s = perf::span("startup.initial_save");
        initial_data.save();
    }
    // Pairing diagnostics (Windows/WebView2 only, see `diagnostics`):
    // when a diagnostics toggle is on, hand the runtime its extra
    // browser arguments through the environment BEFORE the WebContext
    // — and with it the WebView2 environment — is created below; the
    // runtime reads the variable once, at environment creation. Both
    // toggles off (the default) returns `None` and the environment is
    // left exactly as found.
    #[cfg(target_os = "windows")]
    {
        let existing = std::env::var(diagnostics::ENV_VAR).ok();
        if let Some(args) = diagnostics::build_browser_args(
            existing.as_deref(),
            initial_data.settings.diagnostics_remote_debugging,
            initial_data.settings.diagnostics_chrome_user_agent,
        ) {
            // SAFETY: this runs before any WebView2 environment or
            // webview exists in the process, the value is a plain
            // string built by `build_browser_args`, and nothing else
            // in the process writes this variable.
            unsafe { std::env::set_var(diagnostics::ENV_VAR, args) };
        }
    }
    let shared_blocker = Arc::new(RwLock::new(SharedBlockerState {
        adblock_enabled: initial_data.settings.adblock_enabled,
        block_popups: initial_data.settings.block_popups,
        cosmetic_filtering: initial_data.settings.cosmetic_filtering,
        whitelisted_domains: initial_data.settings.whitelisted_domains.clone(),
        custom_block_rules: adblock::normalize_custom_rules(&initial_data.settings.custom_block_rules),
        tab_urls: HashMap::new(),
        saved_credentials: initial_data
            .saved_credentials
            .iter()
            .map(|c| (c.origin.clone(), c.username.clone(), c.password.clone()))
            .collect(),
    }));

    let mut default_browser_bar_open = !initial_data.settings.default_browser_prompt_dismissed
        && !default_browser::is_default_browser();
    DEFAULT_BROWSER_BAR_OPEN.store(default_browser_bar_open, std::sync::atomic::Ordering::Relaxed);

    let data = Arc::new(RwLock::new(initial_data));
    let retry_urls = Arc::new(RwLock::new(HashMap::<u64, String>::new()));

    let data_dir = dirs::data_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("PacBrowse")
        .join("webview_profile");
    let mut web_context = WebContext::new(Some(data_dir));

    let init_ch = {
        let g = data.read().unwrap();
        chrome_height(&g, false, false, default_browser_bar_open)
    };

    #[cfg(target_os = "linux")]
    let (chrome_container, tab_container) = {
        use tao::platform::unix::WindowExtUnix;
        let vbox = window.default_vbox().expect("Failed to get GTK vbox");
        platform::linux::setup_overlay_containers(vbox, proxy.clone())
    };

    let chrome_host = WebViewHost {
        window: &window,
        #[cfg(target_os = "linux")]
        gtk_container: &chrome_container,
    };
    let init_host = WebViewHost {
        window: &window,
        #[cfg(target_os = "linux")]
        gtk_container: &tab_container,
    };

    let proxy_chrome = proxy.clone();
    #[allow(unused_mut)]
    let mut chrome_builder = WebViewBuilder::new_with_web_context(&mut web_context)
        .with_bounds(Rect {
            position: LogicalPosition::new(0.0, 0.0).into(),
            size: LogicalSize::new(1280.0, init_ch as f64).into(),
        })
        .with_custom_protocol("pacbrowse-chrome".to_string(), |_id, _req| {
            Response::builder()
                .status(StatusCode::OK)
                .header("Content-Type", "text/html; charset=utf-8")
                .body(Cow::Borrowed(CHROME_HTML.as_bytes()))
                .unwrap()
        })
        .with_url("pacbrowse-chrome://index.html")
        .with_initialization_script(SHORTCUT_INIT_SCRIPT)
        .with_ipc_handler(move |req| {
            let _ = proxy_chrome.send_event(UserEvent::ChromeIpc(req.body().to_string()));
        });
    // No transparent chrome: a transparent webview clearing on repaint over the page
    // is what caused grey/see-through flicker. Keep chrome opaque; GTK shaping then
    // reveals the page behind the menu without any transparent-over-page pixels.
    chrome_builder = chrome_builder.with_transparent(true);
    #[cfg(target_os = "windows")]
    {
        use wry::WebViewBuilderExtWindows;
        chrome_builder = chrome_builder.with_browser_extensions_enabled(true);
    }
    let chrome_webview = {
        let _s = perf::span("startup.chrome_webview_build");
        chrome_host.build(chrome_builder)
    }
    .expect("Failed to build chrome WebView");

    // Split-view divider strip (non-Linux; Linux draws a native GTK
    // divider in its overlay). Built once here — never inside a
    // click handler — hidden, and positioned by layout_views in the
    // gap whenever a split is active. Its IPC takes the same
    // ResizeSplit path as the Linux divider drag. The page is served
    // over a custom protocol and loaded by URL, exactly like the
    // chrome page: the previous `with_html` build was the app's only
    // WebView that never painted at runtime. Browser extensions are
    // enabled on Windows like every other builder on this shared
    // WebContext: without the flag, WebView2 refused to create the
    // divider's controller at all (HRESULT 0x8007139F, surfaced via
    // divider-error.txt at the v0.3.11 launch).
    #[cfg(not(target_os = "linux"))]
    {
        let proxy_divider = proxy.clone();
        #[allow(unused_mut)]
        let mut divider_builder = WebViewBuilder::new_with_web_context(&mut web_context)
            .with_bounds(Rect {
                position: LogicalPosition::new(0.0, init_ch as f64).into(),
                size: LogicalSize::new(split_view::DIVIDER_WIDTH, 200.0).into(),
            })
            .with_visible(false)
            .with_background_color((14, 16, 20, 255))
            .with_custom_protocol("pacbrowse-divider".to_string(), |_id, _req| {
                divider_protocol_response()
            })
            .with_url("pacbrowse-divider://index.html")
            .with_ipc_handler(move |req| {
                handle_split_divider_ipc(req.body(), &proxy_divider);
            });
        #[cfg(target_os = "windows")]
        {
            use wry::WebViewBuilderExtWindows;
            divider_builder = divider_builder.with_browser_extensions_enabled(true);
        }
        let divider_res = {
            let _s = perf::span("startup.split_divider_build");
            init_host.build(divider_builder)
        };
        match divider_res {
            Ok(wv) => {
                SPLIT_DIVIDER_WV.with(|c| *c.borrow_mut() = Some(wv));
                // Clear any earlier failure report so the file's
                // presence means the latest start failed to build it.
                let _ = std::fs::remove_file(divider_error_path());
            }
            Err(e) => {
                eprintln!("failed to build split divider WebView: {e}");
                let _ = std::fs::write(divider_error_path(), format!("{e}\n"));
            }
        }
    }

    let extensions_dir = dirs::data_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("PacBrowse")
        .join("extensions");
    let cached_extensions: Arc<RwLock<Vec<platform::BrowserExtensionInfo>>> =
        Arc::new(RwLock::new(Vec::new()));
    {
        let _s = perf::span("startup.sync_extensions_call");
        platform::sync_extensions_folder(&chrome_webview, &extensions_dir, proxy.clone());
    }
    #[cfg(target_os = "linux")]
    if std::env::var_os("PACBROWSE_DEBUG_CONSOLE").is_some() {
        use webkit2gtk::{SettingsExt, WebViewExt};
        use wry::WebViewExtUnix;
        if let Some(s) = WebViewExt::settings(&chrome_webview.webview()) {
            s.set_enable_write_console_messages_to_stdout(true);
        }
    }

    let mut next_tab_id: u64 = 1;
    let first_tab_id = next_tab_id;
    next_tab_id += 1;
    let active_tab_atomic = Arc::new(std::sync::atomic::AtomicU64::new(first_tab_id));

    let first_rect = Rect {
        position: LogicalPosition::new(0.0, init_ch as f64).into(),
        size: LogicalSize::new(1280.0, 840.0 - init_ch as f64).into(),
    };

    let initial_url = std::env::args()
        .skip(1)
        .find(|a| !a.starts_with("--") && !a.trim().is_empty())
        .map(|s| {
            let g = data.read().unwrap();
            resolve_cli_url(&s, &g.settings.search_engine)
        })
        .unwrap_or_else(|| "pacbrowse://newtab".to_string());

    let first_webview = {
        let _s = perf::span("startup.first_webview_build");
        build_tab_webview(
            &init_host,
            &mut web_context,
            first_tab_id,
            &initial_url,
            first_rect,
            &data,
            &retry_urls,
            &shared_blocker,
            &proxy,
            true,
            &active_tab_atomic,
            &cached_extensions,
        )
    }
    .expect("Failed to build initial tab WebView");

    let mut tabs = vec![Tab {
        id: first_tab_id,
        title: if initial_url == "pacbrowse://newtab" { "New Tab".to_string() } else { initial_url.clone() },
        url: initial_url,
        blocked_count: 0,
        zoom: 1.0,
        webview: first_webview,
    }];
    let mut active_tab_id = first_tab_id;
    let mut split_groups: Vec<SplitGroup> = Vec::new();
    let mut closed_urls: Vec<String> = Vec::new();
    let mut find_bar_open = false;
    let mut dl_bar_open = false;
    let mut dropdown_extra: u32 = 0;
    // Extension action-popup overlay webview, created lazily on first
    // use and reused (hidden) between opens. `ext_popup_for` holds the
    // extension id currently shown; empty means hidden.
    let mut ext_popup: Option<WebView> = None;
    let mut ext_popup_for: String = String::new();
    // Extension id whose side panel is currently docked; empty means
    // no panel is open. The panel WebView itself lives in the
    // SIDE_PANEL_WV thread-local (see build_side_panel_webview).
    let mut side_panel_for: String = String::new();
    // Re-entrancy guard for the popup-open path (see OpenExtensionPopup).
    let mut ext_popup_busy = false;
    let mut ctrl_host_focused = false;
    let ipc_port = window_ipc::start_listener(proxy.clone());
    publish_self_window(ipc_port, &tabs, active_tab_id);

    {
        let g = data.read().unwrap();
        LAYOUT_CACHE.with(|c| {
            c.borrow_mut().update_scale_factor(window.scale_factor());
        });
        layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, init_ch, 0);
        sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
    }
    {
        let _s = perf::span("startup.save_last_session");
        save_last_session(&data, &tabs);
    }

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                save_last_session(&data, &tabs);
                window_ipc::cleanup_self();
                window.set_visible(false);
                perf::flush_counters();
                *control_flow = ControlFlow::Exit;
            }
            Event::WindowEvent {
                event: WindowEvent::Focused(focused_ev),
                ..
            } => {
                if !focused_ev && !ext_popup_for.is_empty() {
                    // Extension popups dismiss when the app loses focus,
                    // like Chrome's. The docked side panel deliberately
                    // does NOT: it stays docked on the window until its
                    // extension's toolbar button is clicked again.
                    if let Some(wv) = &ext_popup {
                        let _ = wv.set_visible(false);
                    }
                    ext_popup_for.clear();
                    invalidate_layout_cache();
                }
                if focused_ev {
                    publish_self_window(ipc_port, &tabs, active_tab_id);
                    refresh_other_windows_async(&proxy);
                }
                let now_focused = platform::is_window_focused(&window);
                if now_focused != ctrl_host_focused {
                    ctrl_host_focused = now_focused;
                    sync_controller_tab_states(&tabs, active_tab_id, now_focused);
                }
            }
            Event::WindowEvent {
                event:
                    WindowEvent::Resized(_)
                    | WindowEvent::ScaleFactorChanged { .. },
                ..
            } => {
                let sf = window.scale_factor();
                LAYOUT_CACHE.with(|c| {
                    let mut cache = c.borrow_mut();
                    cache.update_scale_factor(sf);
                    cache.invalidate();
                });
                let ch = {
                    let g = data.read().unwrap();
                    chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open)
                };
                layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, dropdown_extra);
            }
            Event::WindowEvent {
                event: WindowEvent::Moved(_),
                ..
            } => {
                // Ordinary moves on the same monitor keep identical logical
                // rects; only relayout when the window crosses DPI scales.
                let sf = window.scale_factor();
                let sf_changed = LAYOUT_CACHE.with(|c| {
                    let mut cache = c.borrow_mut();
                    if cache.update_scale_factor(sf) {
                        cache.invalidate();
                        true
                    } else {
                        false
                    }
                });
                if sf_changed {
                    let ch = {
                        let g = data.read().unwrap();
                        chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open)
                    };
                    layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, dropdown_extra);
                }
            }
            Event::UserEvent(ue) => match ue {
                UserEvent::Gamepad(ev) => {
                    let focused = platform::is_window_focused(&window);
                    if !focused {
                        if ctrl_host_focused {
                            ctrl_host_focused = false;
                            sync_controller_tab_states(&tabs, active_tab_id, false);
                        }
                    } else {
                        let just_focused = !ctrl_host_focused;
                        if just_focused {
                            ctrl_host_focused = true;
                            sync_controller_tab_states(&tabs, active_tab_id, true);
                        }
                        let suppress_carryover = just_focused
                            && matches!(
                                ev,
                                gamepad::GamepadEvent::Button { repeat: true, .. }
                                    | gamepad::GamepadEvent::Button { pressed: false, .. }
                            );
                        if !suppress_carryover {
                            let ev_json = serde_json::to_string(&ev).unwrap_or_default();
                            let dispatch_to_chrome = dropdown_extra > 0
                                || matches!(ev, gamepad::GamepadEvent::ConnectionChanged { .. });
                            if dispatch_to_chrome && !ev_json.is_empty() {
                                let js = format!(
                                    "window.__pacChromeCtrl && window.__pacChromeCtrl.onEvent({ev_json});"
                                );
                                let _ = chrome_webview.evaluate_script(&js);
                            }
                            if dropdown_extra == 0
                                && let Some(t) = tabs.iter().find(|t| t.id == active_tab_id)
                            {
                                match ev {
                                    gamepad::GamepadEvent::Button { button, pressed, repeat } => {
                                        let btn_json = serde_json::to_string(&button)
                                            .unwrap_or_else(|_| "\"\"".to_string());
                                        let js = format!(
                                            "window.__pacCtrl && window.__pacCtrl.handleButton({btn_json}, {pressed}, {repeat});"
                                        );
                                        let _ = t.webview.evaluate_script(&js);
                                    }
                                    gamepad::GamepadEvent::Analog { lx, ly, rx, ry, dt_ms } => {
                                        let js = format!(
                                            "window.__pacCtrl && window.__pacCtrl.handleAnalog({lx}, {ly}, {rx}, {ry}, {dt_ms});"
                                        );
                                        let _ = t.webview.evaluate_script(&js);
                                    }
                                    gamepad::GamepadEvent::ConnectionChanged { .. } => {}
                                }
                            }
                        }
                    }
                }
                UserEvent::Relayout => {
                    let ch = {
                        let g = data.read().unwrap();
                        chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open)
                    };
                    layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, dropdown_extra);
                }
                UserEvent::FullscreenChanged { fullscreen } => {
                    // The one apply path for every fullscreen driver:
                    // F11 / titlebar button / Esc (via the shortcut
                    // arms) and page HTML5 fullscreen requests (via
                    // the platform hooks). Duplicate reports resolve
                    // to a no-op so drivers can't fight each other.
                    let action = if fullscreen {
                        fullscreen::FullscreenAction::Enter
                    } else {
                        fullscreen::FullscreenAction::Exit
                    };
                    let current = FULLSCREEN_ACTIVE.load(std::sync::atomic::Ordering::Relaxed);
                    if let Some(target) = fullscreen::resolve(current, action) {
                        FULLSCREEN_ACTIVE.store(target, std::sync::atomic::Ordering::Relaxed);
                        // True fullscreen: the window itself goes
                        // borderless on its current monitor, not just
                        // the content filling a windowed frame.
                        // Clearing it restores the pre-fullscreen
                        // placement (maximised stays maximised).
                        window.set_fullscreen(if target {
                            Some(tao::window::Fullscreen::Borderless(None))
                        } else {
                            None
                        });
                        if target {
                            dropdown_extra = 0;
                            CHROME_DROPDOWN_RECT.with(|c| c.set(None));
                            // The extension popup overlay never
                            // floats over fullscreen content.
                            if !ext_popup_for.is_empty() {
                                if let Some(wv) = &ext_popup {
                                    let _ = wv.set_visible(false);
                                }
                                ext_popup_for.clear();
                            }
                        }
                        let ch = {
                            let g = data.read().unwrap();
                            chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open)
                        };
                        invalidate_layout_cache();
                        layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, dropdown_extra);
                    }
                }
                UserEvent::PageTitleChanged { tab_id, title } => {
                    let clean_title = if title.trim().is_empty() {
                        "New Tab".to_string()
                    } else {
                        title
                    };
                    let mut tab_url = None;
                    if let Some(t) = tabs.iter_mut().find(|t| t.id == tab_id) {
                        t.title = clean_title.clone();
                        tab_url = Some(t.url.clone());
                    }
                    let mut g = data.write().unwrap();
                    if let Some(ref u) = tab_url
                        && !u.starts_with("pacbrowse://")
                        && let Some(entry) = g.history.iter_mut().find(|h| &h.url == u)
                    {
                        entry.title = clean_title;
                        let _sd = perf::save_debounced_clone_span();
                        g.save_debounced();
                    }
                    sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                    publish_self_window(ipc_port, &tabs, active_tab_id);
                }
                UserEvent::PageUrlChanged { tab_id, url } => {
                    let mut title_for_hist = url.clone();
                    if let Some(t) = tabs.iter_mut().find(|t| t.id == tab_id) {
                        if t.url != url {
                            t.blocked_count = 0;
                            t.title = if url == "pacbrowse://newtab" {
                                "New Tab".to_string()
                            } else if let Ok(parsed) = url::Url::parse(&url) {
                                parsed
                                    .host_str()
                                    .map(|h| h.trim_start_matches("www.").to_string())
                                    .unwrap_or_else(|| url.clone())
                            } else {
                                url.clone()
                            };
                        }
                        t.url = url.clone();
                        title_for_hist = t.title.clone();
                        set_tab_controller_focused(
                            t,
                            platform::is_window_focused(&window) && tab_id == active_tab_id,
                        );
                    }
                    {
                        let mut g = data.write().unwrap();
                        g.add_history(title_for_hist, url);
                        sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                    }
                    save_last_session(&data, &tabs);
                }
                UserEvent::AdBlocked { tab_id } => {
                    let _ab_h = perf::adblock_handler_span();
                    let mut active_count = None;
                    if let Some(t) = tabs.iter_mut().find(|t| t.id == tab_id) {
                        t.blocked_count += 1;
                        if tab_id == active_tab_id {
                            active_count = Some(t.blocked_count);
                        }
                    }
                    let mut g = data.write().unwrap();
                    g.total_ads_blocked += 1;
                    {
                        let _sd = perf::save_debounced_clone_span();
                        g.save_debounced();
                    }
                    if let Some(cnt) = active_count {
                        let js = format!("window.__onAdblockCount && window.__onAdblockCount({cnt});");
                        let _ = chrome_webview.evaluate_script(&js);
                    }
                }
                UserEvent::NavigationOffline { tab_id, failed_url } => {
                    if let Ok(mut map) = retry_urls.write() {
                        map.insert(tab_id, failed_url);
                    }
                    if let Some(t) = tabs.iter_mut().find(|t| t.id == tab_id) {
                        t.url = "pacbrowse://offline".to_string();
                        t.title = "No Internet — Pac-Man".to_string();
                        let _ = t.webview.load_url(&to_webview_url("pacbrowse://offline"));
                    }
                    let g = data.read().unwrap();
                    sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                }
                UserEvent::OpenNewTab { url } => {
                    let _s_open = perf::span_with(
                        "tab.open_new",
                        if url.starts_with("pacbrowse://") {
                            url.as_str()
                        } else {
                            "external"
                        },
                    );
                    let id = next_tab_id;
                    next_tab_id += 1;
                    let ch = {
                        let g = data.read().unwrap();
                        chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open)
                    };
                    let rect = Rect {
                        position: LogicalPosition::new(0.0, ch as f64).into(),
                        size: LogicalSize::new(1280.0, 720.0).into(),
                    };
                    let tab_host = WebViewHost {
                        window: &window,
                        #[cfg(target_os = "linux")]
                        gtk_container: &tab_container,
                    };
                    let wv = match {
                        let _s_bw = perf::span("tab.build_webview");
                        build_tab_webview(
                            &tab_host,
                            &mut web_context,
                            id,
                            &url,
                            rect,
                            &data,
                            &retry_urls,
                            &shared_blocker,
                            &proxy,
                            cfg!(target_os = "windows"),
                            &active_tab_atomic,
                            &cached_extensions,
                        )
                    } {
                        Some(wv) => wv,
                        None => {
                            // Controller creation failed; skip the tab
                            // instead of panicking (see build_tab_webview).
                            return;
                        }
                    };
                    let is_newtab = url == "pacbrowse://newtab";
                    tabs.push(Tab {
                        id,
                        title: "New Tab".to_string(),
                        url,
                        blocked_count: 0,
                        zoom: 1.0,
                        webview: wv,
                    });
                    active_tab_id = id;
                    active_tab_atomic.store(active_tab_id, std::sync::atomic::Ordering::Relaxed);
                    dropdown_extra = 0;
                    CHROME_DROPDOWN_RECT.with(|c| c.set(None));let g = data.read().unwrap();
                    publish_self_window(ipc_port, &tabs, active_tab_id);
                    {
                        let _s_lv = perf::span("tab.layout_views");
                        invalidate_divider_z();
                        layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, 0);
                    }
                    {
                        let _s_sc = perf::span("tab.sync_chrome_ui");
                        sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                    }
                    drop(g);
                    refresh_controller_focus(&window, &tabs, active_tab_id, &mut ctrl_host_focused);
                    if is_newtab {
                        let _ = chrome_webview.evaluate_script("window.focusOmnibox && window.focusOmnibox()");
                    }
                    {
                        let _s_ss = perf::span("tab.save_last_session");
                        save_last_session(&data, &tabs);
                    }
                }
                UserEvent::DownloadStarted {
                    id,
                    filename,
                    url,
                    path,
                    total_bytes,
                } => {
                    let mut g = data.write().unwrap();
                    g.downloads.insert(
                        0,
                        DownloadEntry {
                            id,
                            filename,
                            url,
                            path,
                            status: "In Progress".to_string(),
                            started_at: Utc::now(),
                            bytes_received: 0,
                            total_bytes,
                        },
                    );
                    if g.downloads.len() > 100 {
                        g.downloads.truncate(100);
                    }
                    g.save();
                    dl_bar_open = true;
                    let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                    layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, dropdown_extra);
                    sync_downloads_ui(&chrome_webview, &g, dl_bar_open);
                }
                UserEvent::DownloadProgress {
                    id,
                    bytes_received,
                    total_bytes,
                } => {
                    let mut g = data.write().unwrap();
                    if let Some(entry) = g.downloads.iter_mut().find(|d| d.id == id) {
                        entry.bytes_received = bytes_received;
                        if total_bytes > 0 {
                            entry.total_bytes = total_bytes;
                        }
                    }
                    sync_downloads_ui(&chrome_webview, &g, dl_bar_open);
                }
                UserEvent::DownloadStateChanged {
                    id,
                    status,
                    bytes_received,
                    total_bytes,
                    path,
                } => {
                    let mut g = data.write().unwrap();
                    if let Some(entry) = g.downloads.iter_mut().find(|d| d.id == id) {
                        entry.status = status;
                        entry.bytes_received = bytes_received;
                        if total_bytes > 0 {
                            entry.total_bytes = total_bytes;
                        }
                        if let Some(p) = path
                            && !p.is_empty()
                        {
                            entry.filename = std::path::Path::new(&p)
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or(&entry.filename)
                                .to_string();
                            entry.path = p;
                        }
                    }
                    g.save();
                    sync_downloads_ui(&chrome_webview, &g, dl_bar_open);
                    let dl_json = serde_json::to_string(&g.downloads).unwrap_or_else(|_| "[]".to_string());
                    for t in &tabs {
                        if t.url.starts_with("pacbrowse://downloads") {
                            let js = format!("window.__onDownloadsPageUpdated && window.__onDownloadsPageUpdated({dl_json});");
                            let _ = t.webview.evaluate_script(&js);
                        }
                    }
                }
                UserEvent::UpdateStatus { ok, message } => {
                    if ok {
                        window_ipc::cleanup_self();
                        window.set_visible(false);
                        perf::flush_counters();
                        *control_flow = ControlFlow::Exit;
                    } else {
                        let msg_json = serde_json::to_string(&message)
                            .unwrap_or_else(|_| "\"Update failed\"".to_string());
                        let js = format!("window.__onUpdateStatus && window.__onUpdateStatus(false, {msg_json});");
                        let _ = chrome_webview.evaluate_script(&js);
                    }
                }
                UserEvent::FocusWindow => {
                    window.set_minimized(false);
                    window.set_visible(true);
                    window.set_focus();
                    publish_self_window(ipc_port, &tabs, active_tab_id);
                    refresh_controller_focus(&window, &tabs, active_tab_id, &mut ctrl_host_focused);
                }
                UserEvent::OtherWindows(list) => {
                    let list_json = serde_json::to_string(&list).unwrap_or_else(|_| "[]".to_string());
                    let js = format!("window.__onOtherWindows && window.__onOtherWindows({list_json});");
                    let _ = chrome_webview.evaluate_script(&js);
                }
                UserEvent::ExtensionsUpdated(mut list) => {
                    static EXT_UPDATED_FIRST: std::sync::atomic::AtomicBool =
                        std::sync::atomic::AtomicBool::new(false);
                    if !EXT_UPDATED_FIRST.swap(true, std::sync::atomic::Ordering::Relaxed)
                        && perf::enabled()
                    {
                        perf::mark(
                            "startup.extensions_updated_first",
                            &format!("count={}", list.len()),
                        );
                    }
                    {
                        let g = data.read().unwrap();
                        merge_extension_pins(&mut list, &g);
                    }
                    if let Ok(mut guard) = cached_extensions.write() {
                        *guard = list.clone();
                    }
                    // Warm up the popup overlay NOW, with a blank page,
                    // instead of building its WebView2 controller inside
                    // a toolbar click later: controller creation is
                    // synchronous and blocks this event loop, and doing
                    // it with an extension page as the first load is the
                    // freeze path (see build_ext_popup_overlay). Only
                    // native (WebView2) extensions with a real popup
                    // need the overlay at all.
                    if ext_popup.is_none()
                        && list.iter().any(|e| e.mode == "native" && !e.popup_path.is_empty())
                    {
                        let rect = {
                            let g = data.read().unwrap();
                            ext_popup_rect(&window, chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open))
                        };
                        let popup_host = WebViewHost {
                            window: &window,
                            #[cfg(target_os = "linux")]
                            gtk_container: &tab_container,
                        };
                        match build_ext_popup_overlay(&popup_host, &mut web_context, &proxy, rect) {
                            Ok(wv) => {
                                let _ = wv.set_visible(false);
                                ext_popup = Some(wv);
                            }
                            Err(e) => {
                                eprintln!("extension popup overlay warm-up failed: {e}");
                            }
                        }
                    }
                    // Same warm-up for the docked side panel: built
                    // blank here, never in a click handler, for any
                    // native extension that declares a side panel
                    // (side-panel-only extensions like Muse need it
                    // even though they have no popup at all).
                    if !side_panel_has_webview()
                        && list.iter().any(|e| e.mode == "native" && !e.side_panel_path.is_empty())
                    {
                        let rect = {
                            let g = data.read().unwrap();
                            side_panel_rect(&window, chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open))
                        };
                        let panel_host = WebViewHost {
                            window: &window,
                            #[cfg(target_os = "linux")]
                            gtk_container: &tab_container,
                        };
                        match build_side_panel_webview(&panel_host, &mut web_context, &proxy, rect) {
                            Ok(wv) => {
                                let _ = wv.set_visible(false);
                                SIDE_PANEL_WV.with(|c| *c.borrow_mut() = Some(wv));
                                invalidate_layout_cache();
                            }
                            Err(e) => {
                                eprintln!("extension side panel warm-up failed: {e}");
                            }
                        }
                    }
                    for t in &tabs {
                        platform::refresh_extensions(&t.webview);
                    }
                    let list_json = serde_json::to_string(&list).unwrap_or_else(|_| "[]".to_string());
                    let js = format!("window.__onExtensionsUpdated && window.__onExtensionsUpdated({list_json});");
                    // The chrome webview renders the toolbar pins and the
                    // extensions panel; settings tabs render the manager.
                    let _ = chrome_webview.evaluate_script(&js);
                    for t in &tabs {
                        if t.url.starts_with("pacbrowse://settings") {
                            let _ = t.webview.evaluate_script(&js);
                        }
                    }
                }
                UserEvent::DefaultBrowserStatus { is_default, message } => {
                    let msg_json = serde_json::to_string(&message).unwrap_or_else(|_| "\"\"".to_string());
                    let js = format!(
                        "window.__onDefaultBrowserStatus && window.__onDefaultBrowserStatus({is_default}, {msg_json});"
                    );
                    for t in &tabs {
                        if t.url.starts_with("pacbrowse://settings") {
                            let _ = t.webview.evaluate_script(&js);
                        }
                    }
                }
                UserEvent::ExtensionStatus { ok, message } => {
                    let msg_json = serde_json::to_string(&message).unwrap_or_else(|_| "\"\"".to_string());
                    let settings_js = format!("window.__onExtensionStatus && window.__onExtensionStatus({ok}, {msg_json});");
                    let cws_js = format!("window.__onPacWebstoreInstallStatus && window.__onPacWebstoreInstallStatus({ok}, {msg_json});");
                    // Toolbar actions (disabled pin, popup failures) happen
                    // in the chrome webview, so it needs the toast too.
                    let _ = chrome_webview.evaluate_script(&settings_js);
                    for t in &tabs {
                        if t.url.starts_with("pacbrowse://settings") {
                            let _ = t.webview.evaluate_script(&settings_js);
                        } else if t.url.contains("chromewebstore.google.com") || t.url.contains("chrome.google.com/webstore") {
                            let _ = t.webview.evaluate_script(&cws_js);
                        }
                    }
                }
                UserEvent::VpnStatus { ok, message, enabled } => {
                    // Reconcile the persisted flag with what actually happened
                    // (failed connect => off, failed disconnect => still on).
                    let applied = if ok { enabled } else { !enabled };
                    {
                        let mut g = data.write().unwrap();
                        if g.settings.vpn_enabled != applied {
                            g.settings.vpn_enabled = applied;
                            g.save();
                        }
                    }
                    // Refresh the toolbar (VPN pill) from reconciled settings,
                    // then deliver the status message to chrome + Settings page.
                    {
                        let g = data.read().unwrap();
                        sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                    }
                    let msg_json = serde_json::to_string(&message).unwrap_or_else(|_| "\"\"".to_string());
                    let js = format!("window.__onVpnStatus && window.__onVpnStatus({ok}, {msg_json});");
                    let _ = chrome_webview.evaluate_script(&js);
                    for t in &tabs {
                        if t.url.starts_with("pacbrowse://settings") {
                            let _ = t.webview.evaluate_script(&js);
                        }
                    }
                }
                UserEvent::DefaultBrowserStatus { is_default, message } => {
                    let msg_json = serde_json::to_string(&message).unwrap_or_else(|_| "\"\"".to_string());
                    let js = format!(
                        "window.__onDefaultBrowserStatus && window.__onDefaultBrowserStatus({is_default}, {msg_json});"
                    );
                    for t in &tabs {
                        if t.url.starts_with("pacbrowse://settings") {
                            let _ = t.webview.evaluate_script(&js);
                        }
                    }
                }
                UserEvent::ExtensionUnpacked {
                    id,
                    unpacked_dir,
                    info,
                } => {
                    platform::register_unpacked_extension(
                        &chrome_webview,
                        &id,
                        &unpacked_dir,
                        &info,
                        proxy.clone(),
                    );
                }
                UserEvent::ResizeSplit { ratio } => {
                    let clamped = split_view::clamp_ratio(ratio);
                    if let Some(sg) = split_groups
                        .iter_mut()
                        .find(|sg| sg.left_id == active_tab_id || sg.right_id == active_tab_id)
                    {
                        let sr_start = perf::start();
                        sg.ratio = clamped;
                        {
                            let _s_pr = perf::span("split.persist_ratio");
                            persist_split_ratio(&data, clamped);
                        }
                        let g = data.read().unwrap();
                        let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                        {
                            let _s_lv = perf::span("split.layout_views");
                            layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, dropdown_extra);
                        }
                        let js = format!("window.__onSplitRatio && window.__onSplitRatio({clamped});");
                        let _ = chrome_webview.evaluate_script(&js);
                        if let Some(t) = sr_start {
                            let dur = t.elapsed();
                            perf::record("split.resize", dur, "");
                            perf::inc_split_resize(dur.as_micros().min(u64::MAX as u128) as u64);
                            perf::maybe_flush_counters();
                        }
                    }
                }
                ue @ (UserEvent::ChromeIpc(_) | UserEvent::PageIpc { .. }) => {
                    let (raw, page_tab_id) = match ue {
                        UserEvent::ChromeIpc(raw) => (raw, None),
                        UserEvent::PageIpc { tab_id, raw } => (raw, Some(tab_id)),
                        _ => return,
                    };
                    let Ok(msg) = serde_json::from_str::<IpcMsg>(&raw) else {
                        return;
                    };
                    // SPA URL update: only trust it when it stays on the same
                    // origin as the page actually loaded in that tab, so a page
                    // can never spoof the address bar onto another site.
                    if let Some(tid) = page_tab_id
                        && let IpcMsg::UrlChanged { url } = &msg
                    {
                        let claimed = normalize_display_url(url);
                        let mut accepted = false;
                        if let Some(t) = tabs.iter_mut().find(|t| t.id == tid) {
                            let current = t.webview.url().unwrap_or_else(|_| t.url.clone());
                            if same_origin(&claimed, &current) && claimed != t.url {
                                t.url = claimed.clone();
                                accepted = true;
                            }
                        }
                        if accepted {
                            {
                                let _bw = perf::blocker_write_span();
                                if let Ok(mut g) = shared_blocker.write() {
                                    g.tab_urls.insert(tid, claimed);
                                }
                            }
                            let g = data.read().unwrap();
                            sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                        }
                        return;
                    }
                    match msg {
                        // Handled above for page IPC (origin-checked); chrome IPC never sends it.
                        IpcMsg::UrlChanged { .. } => {}
                        IpcMsg::Navigate { url } => {
                            let resolved = {
                                let g = data.read().unwrap();
                                resolve_omnibox_input(&url, &g.settings.search_engine)
                            };
                            if let Some(t) = tabs.iter_mut().find(|t| t.id == active_tab_id) {
                                t.url = resolved.clone();
                                t.blocked_count = 0;
                                let _ = t.webview.load_url(&to_webview_url(&resolved));
                            }
                            let g = data.read().unwrap();
                            sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                        }
                        IpcMsg::NavBack => {
                            if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id) {
                                let _ = t.webview.evaluate_script("history.back()");
                            }
                        }
                        IpcMsg::NavForward => {
                            if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id) {
                                let _ = t.webview.evaluate_script("history.forward()");
                            }
                        }
                        IpcMsg::NavReload => {
                            dropdown_extra = 0;
                            CHROME_DROPDOWN_RECT.with(|c| c.set(None));let g = data.read().unwrap();
                            let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                            layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, 0);
                            if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id) {
                                let _ = t.webview.evaluate_script("location.reload()");
                            }
                        }
                        IpcMsg::NewTab { url } => {
                            let target = match url {
                                Some(raw) => {
                                    let g = data.read().unwrap();
                                    resolve_omnibox_input(&raw, &g.settings.search_engine)
                                }
                                None => "pacbrowse://newtab".to_string(),
                            };
                            let _ = proxy.send_event(UserEvent::OpenNewTab { url: target });
                        }
                        IpcMsg::SwitchTab { id } => {
                            if tabs.iter().any(|t| t.id == id) {
                                let _s = perf::span("tab.switch");
                                if !ext_popup_for.is_empty() {
                                    if let Some(wv) = &ext_popup {
                                        let _ = wv.set_visible(false);
                                    }
                                    ext_popup_for.clear();
                                    invalidate_layout_cache();
                                }
                                active_tab_id = id;
                                active_tab_atomic.store(active_tab_id, std::sync::atomic::Ordering::Relaxed);
                                dropdown_extra = 0;
                                CHROME_DROPDOWN_RECT.with(|c| c.set(None));let g = data.read().unwrap();
                                let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                                invalidate_divider_z();
                                layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, 0);
                                sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                                refresh_controller_focus(&window, &tabs, active_tab_id, &mut ctrl_host_focused);
                                if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id) {
                                    let _ = t.webview.focus();
                                }
                            }
                        }
                        IpcMsg::CloseTab { id } => {
                            if let Some(pos) = tabs.iter().position(|t| t.id == id) {
                                let _s = perf::span("tab.close");
                                let removed = tabs.remove(pos);
                                LAYOUT_CACHE.with(|c| c.borrow_mut().remove_tab(id));
                                closed_urls.push(removed.url);
                                split_groups.retain(|sg| sg.left_id != id && sg.right_id != id);
                                if tabs.is_empty() {
                                    save_last_session(&data, &tabs);
                                    window_ipc::cleanup_self();
                                    window.set_visible(false);
                                    perf::flush_counters();
                                    *control_flow = ControlFlow::Exit;
                                    return;
                                } else if active_tab_id == id {
                                    let next_idx = pos.min(tabs.len() - 1);
                                    active_tab_id = tabs[next_idx].id;
                                    active_tab_atomic.store(active_tab_id, std::sync::atomic::Ordering::Relaxed);
                                }
                                dropdown_extra = 0;
                                CHROME_DROPDOWN_RECT.with(|c| c.set(None));let g = data.read().unwrap();
                                let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                                layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, 0);
                                sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                                drop(g);
                                refresh_controller_focus(&window, &tabs, active_tab_id, &mut ctrl_host_focused);
                                if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id) {
                                    let _ = t.webview.focus();
                                }
                                save_last_session(&data, &tabs);
                            }
                        }
                        IpcMsg::DetachTab { id } => {
                            if tabs.len() > 1
                                && let Some(pos) = tabs.iter().position(|t| t.id == id)
                                && let Ok(exe) = std::env::current_exe()
                            {
                                let url = tabs[pos].url.clone();
                                if std::process::Command::new(exe).arg(&url).spawn().is_ok() {
                                    tabs.remove(pos);
                                    LAYOUT_CACHE.with(|c| c.borrow_mut().remove_tab(id));
                                    split_groups.retain(|sg| sg.left_id != id && sg.right_id != id);
                                    if active_tab_id == id {
                                        let next_idx = pos.min(tabs.len() - 1);
                                        active_tab_id = tabs[next_idx].id;
                                        active_tab_atomic.store(active_tab_id, std::sync::atomic::Ordering::Relaxed);
                                    }
                                    let g = data.read().unwrap();
                                    let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                                    layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, 0);
                                    sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                                    refresh_controller_focus(&window, &tabs, active_tab_id, &mut ctrl_host_focused);
                                    if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id) {
                                        let _ = t.webview.focus();
                                    }
                                }
                            }
                        }
                        IpcMsg::SplitTabs { source_id, target_id } => {
                            if source_id != target_id
                                && tabs.iter().any(|t| t.id == source_id)
                                && tabs.iter().any(|t| t.id == target_id)
                            {
                                let _s = perf::span("split.tabs");
                                split_groups.retain(|sg| {
                                    sg.left_id != source_id
                                        && sg.right_id != source_id
                                        && sg.left_id != target_id
                                        && sg.right_id != target_id
                                });
                                if let Some(src_pos) = tabs.iter().position(|t| t.id == source_id) {
                                    let src_tab = tabs.remove(src_pos);
                                    if let Some(tgt_pos) = tabs.iter().position(|t| t.id == target_id) {
                                        tabs.insert(tgt_pos + 1, src_tab);
                                    } else {
                                        tabs.push(src_tab);
                                    }
                                }
                                let stored_ratio = {
                                    let g = data.read().unwrap();
                                    split_view::clamp_ratio(g.settings.split_ratio)
                                };
                                split_groups.push(SplitGroup {
                                    left_id: target_id,
                                    right_id: source_id,
                                    ratio: stored_ratio,
                                });
                                active_tab_id = source_id;
                                active_tab_atomic.store(active_tab_id, std::sync::atomic::Ordering::Relaxed);
                                dropdown_extra = 0;
                                CHROME_DROPDOWN_RECT.with(|c| c.set(None));let g = data.read().unwrap();
                                let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                                invalidate_divider_z();
                                layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, 0);
                                sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                                refresh_controller_focus(&window, &tabs, active_tab_id, &mut ctrl_host_focused);
                            }
                        }
                        IpcMsg::UnsplitTab { id } => {
                            let _s = perf::span("split.unsplit");
                            split_groups.retain(|sg| sg.left_id != id && sg.right_id != id);
                            let g = data.read().unwrap();
                            let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                            layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, dropdown_extra);
                            sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                        }
                        IpcMsg::SwapSplit { id } => {
                            if let Some(sg) = split_groups
                                .iter_mut()
                                .find(|sg| sg.left_id == id || sg.right_id == id)
                            {
                                let _s = perf::span("split.swap");
                                std::mem::swap(&mut sg.left_id, &mut sg.right_id);
                                sg.ratio = split_view::clamp_ratio(1.0 - sg.ratio);
                                persist_split_ratio(&data, sg.ratio);
                                let left = sg.left_id;
                                let right = sg.right_id;
                                if let Some(l_pos) = tabs.iter().position(|t| t.id == left)
                                    && let Some(r_pos) = tabs.iter().position(|t| t.id == right)
                                    && r_pos < l_pos
                                {
                                    tabs.swap(l_pos, r_pos);
                                }
                                let g = data.read().unwrap();
                                let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                                invalidate_divider_z();
                                layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, dropdown_extra);
                                sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                            }
                        }
                        IpcMsg::SetSplitRatio { ratio } => {
                            let clamped = split_view::clamp_ratio(ratio);
                            if let Some(sg) = split_groups
                                .iter_mut()
                                .find(|sg| sg.left_id == active_tab_id || sg.right_id == active_tab_id)
                            {
                                let sr_start = perf::start();
                                sg.ratio = clamped;
                                {
                                    let _s_pr = perf::span("split.persist_ratio");
                                    persist_split_ratio(&data, clamped);
                                }
                                let g = data.read().unwrap();
                                let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                                {
                                    let _s_lv = perf::span("split.layout_views");
                                    layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, dropdown_extra);
                                }
                                if let Some(t) = sr_start {
                                    let dur = t.elapsed();
                                    perf::record("split.resize", dur, "");
                                    perf::inc_split_resize(dur.as_micros().min(u64::MAX as u128) as u64);
                                    perf::maybe_flush_counters();
                                }
                            }
                        }
                        IpcMsg::ReorderTab { source_id, target_id, after } => {
                            if source_id != target_id
                                && let Some(src_pos) = tabs.iter().position(|t| t.id == source_id)
                            {
                                // Unsplit if dragging a tab out of a split pair unless reordering within same pair
                                let same_pair = split_groups.iter().any(|sg| {
                                    (sg.left_id == source_id && sg.right_id == target_id)
                                        || (sg.right_id == source_id && sg.left_id == target_id)
                                });
                                if !same_pair {
                                    split_groups.retain(|sg| sg.left_id != source_id && sg.right_id != source_id);
                                }
                                let moved = tabs.remove(src_pos);
                                if let Some(tgt_pos) = tabs.iter().position(|t| t.id == target_id) {
                                    let insert_idx = if after { tgt_pos + 1 } else { tgt_pos };
                                    tabs.insert(insert_idx.min(tabs.len()), moved);
                                } else {
                                    tabs.push(moved);
                                }
                                let g = data.read().unwrap();
                                let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                                invalidate_divider_z();
                                layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, 0);
                                sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                            }
                        }
                        IpcMsg::QueryWindows => {
                            refresh_other_windows_async(&proxy);
                        }
                        IpcMsg::RejoinTab { tab_id, target_pid } => {
                            let urls: Vec<String> = match tab_id {
                                Some(id) => tabs.iter().filter(|t| t.id == id).map(|t| t.url.clone()).collect(),
                                None => tabs.iter().map(|t| t.url.clone()).collect(),
                            };
                            if !urls.is_empty() && window_ipc::send_tabs_to_window(target_pid, urls).is_ok() {
                                if let Some(id) = tab_id {
                                    if let Some(pos) = tabs.iter().position(|t| t.id == id) {
                                        tabs.remove(pos);
                                        LAYOUT_CACHE.with(|c| c.borrow_mut().remove_tab(id));
                                        split_groups.retain(|sg| sg.left_id != id && sg.right_id != id);
                                    }
                                    if tabs.is_empty() {
                                        window_ipc::cleanup_self();
                                        window.set_visible(false);
                                        perf::flush_counters();
                                        *control_flow = ControlFlow::Exit;
                                        return;
                                    }
                                    if active_tab_id == id {
                                        active_tab_id = tabs[0].id;
                                        active_tab_atomic.store(active_tab_id, std::sync::atomic::Ordering::Relaxed);
                                    }
                                    publish_self_window(ipc_port, &tabs, active_tab_id);
                                    let g = data.read().unwrap();
                                    let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                                    layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, 0);
                                    sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                                    refresh_controller_focus(&window, &tabs, active_tab_id, &mut ctrl_host_focused);
                                } else {
                                    window_ipc::cleanup_self();
                                    window.set_visible(false);
                                    perf::flush_counters();
                                    *control_flow = ControlFlow::Exit;
                                }
                            }
                        }
                        IpcMsg::RestoreSession => {
                            let urls: Vec<String> = {
                                let mut g = data.write().unwrap();
                                let u = g.pending_restore_session.clone();
                                g.pending_restore_session.clear();
                                g.last_session.clear();
                                g.save();
                                u
                            };
                            if !urls.is_empty() {
                                let single_newtab = tabs.len() == 1
                                    && tabs[0].url == "pacbrowse://newtab";
                                for (i, url) in urls.into_iter().enumerate() {
                                    if i == 0 && single_newtab {
                                        if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id) {
                                            let _ = t.webview.load_url(&to_webview_url(&url));
                                        }
                                    } else {
                                        let _ = proxy.send_event(UserEvent::OpenNewTab { url });
                                    }
                                }
                            }
                        }
                        IpcMsg::DismissRestoreSession => {
                            let mut g = data.write().unwrap();
                            g.pending_restore_session.clear();
                            g.last_session.clear();
                            g.save();
                        }
                        IpcMsg::SetDefaultBrowser => {
                            default_browser_bar_open = false;
                            DEFAULT_BROWSER_BAR_OPEN
                                .store(false, std::sync::atomic::Ordering::Relaxed);
                            let mut g = data.write().unwrap();
                            if !g.settings.default_browser_prompt_dismissed {
                                g.settings.default_browser_prompt_dismissed = true;
                                g.save();
                            }
                            let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                            layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, dropdown_extra);
                            sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                            drop(g);
                            let proxy_db = proxy.clone();
                            std::thread::spawn(move || {
                                let message = match std::env::current_exe() {
                                    Ok(exe) => match default_browser::request_set_default_browser(&exe) {
                                        Ok(m) => m,
                                        Err(e) => e,
                                    },
                                    Err(e) => format!("Could not locate executable: {e}"),
                                };
                                let is_default = default_browser::is_default_browser();
                                let _ = proxy_db.send_event(UserEvent::DefaultBrowserStatus {
                                    is_default,
                                    message,
                                });
                            });
                        }
                        IpcMsg::DismissDefaultBrowserPrompt => {
                            default_browser_bar_open = false;
                            DEFAULT_BROWSER_BAR_OPEN
                                .store(false, std::sync::atomic::Ordering::Relaxed);
                            let mut g = data.write().unwrap();
                            g.settings.default_browser_prompt_dismissed = true;
                            g.save();
                            let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                            layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, dropdown_extra);
                            sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                        }
                        IpcMsg::ToggleBookmark => {
                            if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id) {
                                let mut g = data.write().unwrap();
                                g.toggle_bookmark(t.title.clone(), t.url.clone());
                                let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                                layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, 0);
                                sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                            }
                        }
                        IpcMsg::ToggleAdblock => {
                            let (enabled, total) = {
                                let mut g = data.write().unwrap();
                                g.settings.adblock_enabled = !g.settings.adblock_enabled;
                                g.save();
                                sync_shared_blocker(&shared_blocker, &g);
                                sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                                (g.settings.adblock_enabled, g.total_ads_blocked)
                            };
                            for t in &tabs {
                                platform::refresh_adblock(&t.webview, &shared_blocker);
                                if t.url == "pacbrowse://newtab" {
                                    let js = format!(
                                        "window.__onAdblockUpdated && window.__onAdblockUpdated({enabled}, {total});"
                                    );
                                    let _ = t.webview.evaluate_script(&js);
                                }
                            }
                        }
                        IpcMsg::FindBarToggled { open } => {
                            find_bar_open = open;
                            let g = data.read().unwrap();
                            let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                            layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, 0);
                        }
                        IpcMsg::OpenSettingsPopup => {
                            #[cfg(target_os = "linux")]
                            toggle_settings_popup(&window, &mut web_context, &proxy);
                        }
                        IpcMsg::CloseSettingsPopup => {
                            #[cfg(target_os = "linux")]
                            close_settings_popup();
                        }
                        IpcMsg::OpenDownloadsPopup => {
                            #[cfg(target_os = "linux")]
                            toggle_downloads_popup(&window, &mut web_context, &proxy);
                        }
                        IpcMsg::CloseDownloadsPopup => {
                            #[cfg(target_os = "linux")]
                            close_downloads_popup();
                        }
                        IpcMsg::ResizeSettingsPopup { width, height } => {
                            #[cfg(target_os = "linux")]
                            resize_settings_popup(width, height);
                            #[cfg(not(target_os = "linux"))]
                            let _ = (width, height);
                        }
                        IpcMsg::OmniboxDropdown { extra_height, x, y, w, h } => {
                            dropdown_extra = extra_height.min(4000);
                            let rect = match (x, y, w, h) {
                                (Some(x), Some(y), Some(w), Some(h)) if dropdown_extra > 0 && w > 0.0 && h > 0.0 => Some((x, y, w, h)),
                                _ => None,
                            };
                            let g = data.read().unwrap();
                            let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                            if let Some((_, ry, _, rh)) = rect {
                                let needed = ((ry + rh + 8.0) as u32).saturating_sub(ch);
                                dropdown_extra = dropdown_extra.max(needed).min(4000);
                            }
                            CHROME_DROPDOWN_RECT.with(|c| c.set(rect));
                            layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, dropdown_extra);
                        }
                        IpcMsg::FindText { query, backwards } => {
                            if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id) {
                                let q_json = serde_json::to_string(&query).unwrap_or_else(|_| "\"\"".to_string());
                                let js = format!(
                                    "window.find({q_json}, false, {backwards}, true, false, false, false);"
                                );
                                let _ = t.webview.evaluate_script(&js);
                            }
                        }
                        IpcMsg::PacmanScore { score, level } => {
                            let mut g = data.write().unwrap();
                            if score > g.pacman.high_score {
                                g.pacman.high_score = score;
                            }
                            if level > g.pacman.best_level {
                                g.pacman.best_level = level;
                            }
                            g.pacman.games_played += 1;
                            if score >= 2000 {
                                g.pacman.leaderboard.push(LeaderboardEntry {
                                    score,
                                    level,
                                    achieved_at: Utc::now(),
                                });
                                g.pacman.leaderboard.sort_by_key(|a| std::cmp::Reverse(a.score));
                                g.pacman.leaderboard.truncate(5);
                            }
                            g.save();
                            let pac_json = serde_json::to_string(&g.pacman).unwrap_or_else(|_| "{}".to_string());
                            drop(g);
                            let js = format!("window.__onProfileUpdated && window.__onProfileUpdated({});", pac_json);
                            for t in &tabs {
                                if t.url.starts_with("pacbrowse://newtab")
                                    || t.url.starts_with("pacbrowse://arcade")
                                    || t.url.starts_with("pacbrowse://offline")
                                    || t.url.starts_with("pacbrowse://settings")
                                {
                                    let _ = t.webview.evaluate_script(&js);
                                }
                            }
                        }
                        IpcMsg::InvadersScore { score, level } => {
                            let mut g = data.write().unwrap();
                            if score > g.invaders.high_score {
                                g.invaders.high_score = score;
                            }
                            if level > g.invaders.best_level {
                                g.invaders.best_level = level;
                            }
                            g.invaders.games_played += 1;
                            if score >= 500 {
                                g.invaders.leaderboard.push(LeaderboardEntry {
                                    score,
                                    level,
                                    achieved_at: Utc::now(),
                                });
                                g.invaders.leaderboard.sort_by_key(|a| std::cmp::Reverse(a.score));
                                g.invaders.leaderboard.truncate(5);
                            }
                            g.save();
                            let inv_json = serde_json::to_string(&g.invaders).unwrap_or_else(|_| "{}".to_string());
                            drop(g);
                            let js = format!("window.__onInvadersProfileUpdated && window.__onInvadersProfileUpdated({});", inv_json);
                            for t in &tabs {
                                if t.url.starts_with("pacbrowse://newtab")
                                    || t.url.starts_with("pacbrowse://arcade")
                                    || t.url.starts_with("pacbrowse://settings")
                                {
                                    let _ = t.webview.evaluate_script(&js);
                                }
                            }
                        }
                        IpcMsg::ChessScore { score, level } => {
                            let mut g = data.write().unwrap();
                            if score > g.chess.high_score {
                                g.chess.high_score = score;
                            }
                            if level > g.chess.best_level {
                                g.chess.best_level = level;
                            }
                            g.chess.games_played += 1;
                            if score >= 500 {
                                g.chess.leaderboard.push(LeaderboardEntry {
                                    score,
                                    level,
                                    achieved_at: Utc::now(),
                                });
                                g.chess.leaderboard.sort_by_key(|a| std::cmp::Reverse(a.score));
                                g.chess.leaderboard.truncate(5);
                            }
                            g.save();
                            let chess_json = serde_json::to_string(&g.chess).unwrap_or_else(|_| "{}".to_string());
                            drop(g);
                            let js = format!("window.__onChessProfileUpdated && window.__onChessProfileUpdated({});", chess_json);
                            for t in &tabs {
                                if t.url.starts_with("pacbrowse://newtab")
                                    || t.url.starts_with("pacbrowse://arcade")
                                    || t.url.starts_with("pacbrowse://settings")
                                {
                                    let _ = t.webview.evaluate_script(&js);
                                }
                            }
                        }
                        IpcMsg::ClaimUsername { username } => {
                            let clean: String = username
                                .trim()
                                .chars()
                                .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                                .take(20)
                                .collect();
                            if clean.len() >= 2 {
                                let mut g = data.write().unwrap();
                                g.pacman.username = Some(clean.clone());
                                g.save();
                                sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                                let pac_json = serde_json::to_string(&g.pacman).unwrap_or_else(|_| "{}".to_string());
                                if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id) {
                                    if t.url.starts_with("pacbrowse://settings") {
                                        let _ = t.webview.evaluate_script("location.reload()");
                                    } else {
                                        let js = format!("window.__onProfileUpdated && window.__onProfileUpdated({});", pac_json);
                                        let _ = t.webview.evaluate_script(&js);
                                    }
                                }
                            }
                        }
                        IpcMsg::FocusTab => {
                            dropdown_extra = 0;
                            CHROME_DROPDOWN_RECT.with(|c| c.set(None));let g = data.read().unwrap();
                            let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                            layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, 0);
                            if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id) {
                                let _ = t.webview.focus();
                            }
                        }
                        IpcMsg::SaveToDocuments => {
                            let (dir, filename, save_json) = {
                                let g = data.read().unwrap();
                                (
                                    BrowserData::saves_dir_path(),
                                    g.save_file_name(),
                                    g.export_save_json(),
                                )
                            };
                            let file_path = dir.join(&filename);
                            let res = std::fs::write(&file_path, save_json);
                            #[cfg(target_os = "windows")]
                            if res.is_ok() {
                                use std::os::windows::process::CommandExt;
                                let arg = format!("/select,\"{}\"", file_path.display());
                                let _ = std::process::Command::new("explorer.exe")
                                    .raw_arg(&arg)
                                    .spawn();
                            }
                            #[cfg(target_os = "linux")]
                            if res.is_ok()
                                && let Some(parent) = file_path.parent()
                            {
                                let _ = std::process::Command::new("xdg-open")
                                    .arg(parent)
                                    .spawn();
                            }
                            if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id) {
                                let msg = match res {
                                    Ok(()) => format!("Saved {filename} in profiles\\saves"),
                                    Err(e) => format!("Could not save: {e}"),
                                };
                                let msg_json = serde_json::to_string(&msg).unwrap_or_else(|_| "\"Saved\"".to_string());
                                let js = format!("window.__onSaveStatus && window.__onSaveStatus({msg_json});");
                                let _ = t.webview.evaluate_script(&js);
                            }
                        }
                        IpcMsg::LoadFromDocuments => {
                            let dir = BrowserData::saves_dir_path();
                            let picked = rfd::FileDialog::new()
                                .set_title("Load GridCade Save")
                                .set_directory(&dir)
                                .add_filter("GridCade Save", &["pacbrowse", "json"])
                                .pick_file();
                            if let Some(path) = picked {
                                let res = match std::fs::read_to_string(&path) {
                                    Ok(raw_json) => {
                                        let mut g = data.write().unwrap();
                                        let r = g.import_save_json(&raw_json);
                                        if r.is_ok() {
                                            let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                                            layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, 0);
                                            sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                                        }
                                        r
                                    }
                                    Err(e) => Err(format!("Could not read file: {e}")),
                                };
                                if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id) {
                                    match res {
                                        Ok(()) => {
                                            let _ = t.webview.evaluate_script("location.reload()");
                                        }
                                        Err(err) => {
                                            let err_json = serde_json::to_string(&err).unwrap_or_else(|_| "\"Invalid save\"".to_string());
                                            let js = format!("window.__onSaveStatus && window.__onSaveStatus({err_json});");
                                            let _ = t.webview.evaluate_script(&js);
                                        }
                                    }
                                }
                            }
                        }
                        IpcMsg::GetExtensions => {
                            platform::list_extensions(&chrome_webview, proxy.clone());
                        }
                        IpcMsg::AddExtension => {
                            let picked = rfd::FileDialog::new()
                                .set_title("Select Unpacked Chrome Extension Folder")
                                .pick_folder();
                            if let Some(folder) = picked {
                                platform::add_extension(
                                    &chrome_webview,
                                    &folder,
                                    &extensions_dir,
                                    proxy.clone(),
                                );
                            }
                        }
                        IpcMsg::InstallWebstoreExtension { input } => {
                            if let Some(ext_id) = extensions::parse_webstore_extension_id(&input) {
                                let dir = extensions_dir.clone();
                                let proxy_ext = proxy.clone();
                                std::thread::spawn(move || {
                                    match extensions::download_and_unpack_webstore_extension(&ext_id, &dir) {
                                        Ok((unpacked_dir, info)) => {
                                            let _ = proxy_ext.send_event(UserEvent::ExtensionUnpacked {
                                                id: ext_id,
                                                unpacked_dir,
                                                info,
                                            });
                                        }
                                        Err(err) => {
                                            let _ = proxy_ext.send_event(UserEvent::ExtensionStatus {
                                                ok: false,
                                                message: err,
                                            });
                                        }
                                    }
                                });
                            } else {
                                let _ = proxy.send_event(UserEvent::ExtensionStatus {
                                    ok: false,
                                    message: "Enter a valid Chrome Web Store extension URL or 32-character extension ID.".to_string(),
                                });
                            }
                        }
                        IpcMsg::InstallExtensionArchive => {
                            let picked = rfd::FileDialog::new()
                                .set_title("Select Chrome Extension (.crx or .zip)")
                                .add_filter("Chrome Extension", &["crx", "zip"])
                                .pick_file();
                            if let Some(archive_path) = picked {
                                let dir = extensions_dir.clone();
                                let proxy_ext = proxy.clone();
                                std::thread::spawn(move || {
                                    match extensions::install_archive_file(&archive_path, &dir) {
                                        Ok((id, unpacked_dir, info)) => {
                                            let _ = proxy_ext.send_event(UserEvent::ExtensionUnpacked {
                                                id,
                                                unpacked_dir,
                                                info,
                                            });
                                        }
                                        Err(err) => {
                                            let _ = proxy_ext.send_event(UserEvent::ExtensionStatus {
                                                ok: false,
                                                message: err,
                                            });
                                        }
                                    }
                                });
                            }
                        }
                        IpcMsg::ToggleExtension { id, enabled } => {
                            platform::set_extension_enabled(&chrome_webview, &id, enabled, proxy.clone());
                        }
                        IpcMsg::RemoveExtension { id } => {
                            // A removed extension must not stay pinned or
                            // keep its popup overlay alive.
                            if ext_popup_for == id {
                                if let Some(wv) = &ext_popup {
                                    let _ = wv.set_visible(false);
                                }
                                ext_popup_for.clear();
                                invalidate_layout_cache();
                            }
                            // Nor keep its side panel docked.
                            if side_panel_for == id {
                                close_side_panel_view();
                                side_panel_for.clear();
                                let ch = {
                                    let g = data.read().unwrap();
                                    chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open)
                                };
                                layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, dropdown_extra);
                            }
                            {
                                let mut g = data.write().unwrap();
                                if g.settings.is_extension_pinned(&id) {
                                    g.settings.set_extension_pinned(&id, false);
                                    g.save();
                                }
                            }
                            platform::remove_extension(&chrome_webview, &id, proxy.clone());
                        }
                        IpcMsg::PinExtension { id, pinned } => {
                            {
                                let mut g = data.write().unwrap();
                                g.settings.set_extension_pinned(&id, pinned);
                                g.save();
                            }
                            // Re-push the cached list with fresh pin flags
                            // so toolbar, panel and manager update in
                            // place — no page reload needed.
                            let mut list = cached_extensions
                                .read()
                                .map(|g| g.clone())
                                .unwrap_or_default();
                            {
                                let g = data.read().unwrap();
                                merge_extension_pins(&mut list, &g);
                            }
                            if let Ok(mut guard) = cached_extensions.write() {
                                *guard = list.clone();
                            }
                            let list_json = serde_json::to_string(&list).unwrap_or_else(|_| "[]".to_string());
                            let js = format!("window.__onExtensionsUpdated && window.__onExtensionsUpdated({list_json});");
                            let _ = chrome_webview.evaluate_script(&js);
                            for t in &tabs {
                                if t.url.starts_with("pacbrowse://settings") {
                                    let _ = t.webview.evaluate_script(&js);
                                }
                            }
                        }
                        IpcMsg::OpenExtensionPopup { id } => {
                            // Re-entrancy guard: wry/WebView2 calls on
                            // this path can pump the Windows message
                            // queue, which can deliver a second click's
                            // IPC before the first open finishes.
                            // Interleaved show/hide calls on the overlay
                            // are a freeze risk, so a click that arrives
                            // mid-open is dropped.
                            if ext_popup_busy {
                                // dropped: an open for a previous click is in flight
                            } else {
                            ext_popup_busy = true;
                            // Clicking the same extension again closes its
                            // docked side panel, like Chrome.
                            if side_panel_for == id {
                                close_side_panel_view();
                                side_panel_for.clear();
                                let ch = {
                                    let g = data.read().unwrap();
                                    chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open)
                                };
                                layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, dropdown_extra);
                            } else if ext_popup_for == id {
                                if let Some(wv) = &ext_popup {
                                    let _ = wv.set_visible(false);
                                }
                                ext_popup_for.clear();
                                invalidate_layout_cache();
                            } else {
                                let info = cached_extensions
                                    .read()
                                    .ok()
                                    .and_then(|g| {
                                        g.iter().find(|e| e.id == id).cloned()
                                    });
                                match info {
                                    Some(info) if !info.enabled => {
                                        let _ = proxy.send_event(UserEvent::ExtensionStatus {
                                            ok: false,
                                            message: format!(
                                                "'{}' is turned off. Enable it from the extensions panel to use it.",
                                                info.name
                                            ),
                                        });
                                    }
                                    Some(info) => {
                                        // Only native WebView2 (Windows) can
                                        // load chrome-extension:// pages.
                                        // Linux enriches popup/options paths
                                        // for display, but WebKitGTK has no
                                        // such scheme, so fall back to the
                                        // details/manager tab there instead
                                        // of a blank overlay.
                                        let target = if cfg!(target_os = "windows")
                                            && info.mode == "native"
                                        {
                                            extensions::resolve_open_target(
                                                &info.popup_path,
                                                &info.side_panel_path,
                                                &info.options_page,
                                            )
                                        } else {
                                            extensions::ExtensionOpenTarget::Details
                                        };
                                        match target {
                                            extensions::ExtensionOpenTarget::Details => {
                                                // No popup and no options
                                                // page: the management view
                                                // is the details surface. Open
                                                // it in a new tab rather than
                                                // navigating the current page
                                                // away.
                                                let _ = proxy.send_event(UserEvent::OpenNewTab {
                                                    url: "pacbrowse://settings#extensions".to_string(),
                                                });
                                            }
                                            extensions::ExtensionOpenTarget::SidePanel(rel) => {
                                                if let Some(wv) = &ext_popup {
                                                    let _ = wv.set_visible(false);
                                                }
                                                ext_popup_for.clear();
                                                // Dock the panel page in the
                                                // side-panel WebView beside
                                                // the active tab. The panel
                                                // WebView was warmed up
                                                // blank in the
                                                // ExtensionsUpdated handler,
                                                // so this is only a
                                                // load_url — no controller
                                                // work on the click path.
                                                // Crucially the panel page
                                                // is NOT the active tab: a
                                                // real host tab stays
                                                // active beside it, which
                                                // is the context side-panel
                                                // extensions expect (as a
                                                // full tab, Muse's panel
                                                // had no host tab to
                                                // connect to and stalled on
                                                // "Couldn't connect").
                                                if side_panel_has_webview() {
                                                    let url = format!(
                                                        "chrome-extension://{}/{rel}",
                                                        info.id
                                                    );
                                                    SIDE_PANEL_WV.with(|c| {
                                                        if let Some(wv) = c.borrow().as_ref() {
                                                            let _ = wv.load_url(&url);
                                                        }
                                                    });
                                                    SIDE_PANEL_OPEN.with(|c| c.set(true));
                                                    side_panel_for = info.id.clone();
                                                    let ch = {
                                                        let g = data.read().unwrap();
                                                        chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open)
                                                    };
                                                    invalidate_layout_cache();
                                                    layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, dropdown_extra);
                                                    SIDE_PANEL_WV.with(|c| {
                                                        if let Some(wv) = c.borrow().as_ref() {
                                                            let _ = wv.focus();
                                                        }
                                                    });
                                                } else {
                                                    // The panel WebView was
                                                    // not warmed up (warm-up
                                                    // failed). Never build a
                                                    // WebView2 controller
                                                    // synchronously inside
                                                    // this click handler —
                                                    // fall back to the v0.3.2
                                                    // tab behaviour and say
                                                    // so.
                                                    let _ = proxy.send_event(UserEvent::ExtensionStatus {
                                                        ok: true,
                                                        message: format!(
                                                            "'{}' is a side-panel extension; opening its panel in a tab.",
                                                            info.name
                                                        ),
                                                    });
                                                    let _ = proxy.send_event(UserEvent::OpenNewTab {
                                                        url: format!(
                                                            "chrome-extension://{}/{rel}",
                                                            info.id
                                                        ),
                                                    });
                                                }
                                            }
                                            extensions::ExtensionOpenTarget::Options(rel) => {
                                                if !ext_popup_for.is_empty() {
                                                    if let Some(wv) = &ext_popup {
                                                        let _ = wv.set_visible(false);
                                                    }
                                                    ext_popup_for.clear();
                                                    invalidate_layout_cache();
                                                }
                                                // Options pages get a full-size
                                                // tab, not the popup-sized box.
                                                let _ = proxy.send_event(UserEvent::OpenNewTab {
                                                    url: format!(
                                                        "chrome-extension://{}/{rel}",
                                                        info.id
                                                    ),
                                                });
                                            }
                                            extensions::ExtensionOpenTarget::Popup(rel) => {
                                                let url = format!("chrome-extension://{}/{rel}", info.id);
                                                let ch = {
                                                    let g = data.read().unwrap();
                                                    chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open)
                                                };
                                                let rect = ext_popup_rect(&window, ch);
                                                if let Some(wv) = &ext_popup {
                                                    let _ = wv.set_bounds(rect);
                                                    let _ = wv.load_url(&url);
                                                    let _ = wv.set_visible(true);
                                                    platform::bring_to_front(wv);
                                                    ext_popup_for = info.id.clone();
                                                    invalidate_layout_cache();
                                                } else {
                                                    // The overlay was not warmed
                                                    // up (warm-up failed, or the
                                                    // list arrived without this
                                                    // extension in it). Never
                                                    // build a WebView2
                                                    // controller synchronously
                                                    // inside this click handler
                                                    // with an extension page as
                                                    // its first load — that is
                                                    // the freeze this arm used
                                                    // to risk. Fall back to a
                                                    // normal tab (the app's
                                                    // proven creation path) and
                                                    // say so.
                                                    let _ = proxy.send_event(UserEvent::ExtensionStatus {
                                                        ok: false,
                                                        message: format!(
                                                            "Opening '{}' in a tab instead of the popup overlay.",
                                                            info.name
                                                        ),
                                                    });
                                                    let _ = proxy.send_event(UserEvent::OpenNewTab {
                                                        url: url.clone(),
                                                    });
                                                }
                                            }
                                        }
                                    }
                                    None => {}
                                }
                            }
                            ext_popup_busy = false;
                            }
                        }
                        IpcMsg::OpenExtensionOptions { id } => {
                            if !ext_popup_for.is_empty() {
                                if let Some(wv) = &ext_popup {
                                    let _ = wv.set_visible(false);
                                }
                                ext_popup_for.clear();
                                invalidate_layout_cache();
                            }
                            let info = cached_extensions
                                .read()
                                .ok()
                                .and_then(|g| g.iter().find(|e| e.id == id).cloned());
                            if let Some(info) = info {
                                let rel = info
                                    .options_page
                                    .trim()
                                    .trim_start_matches('/')
                                    .to_string();
                                if !info.enabled {
                                    let _ = proxy.send_event(UserEvent::ExtensionStatus {
                                        ok: false,
                                        message: format!(
                                            "'{}' is turned off. Enable it to open its options.",
                                            info.name
                                        ),
                                    });
                                } else if !rel.is_empty()
                                    && cfg!(target_os = "windows")
                                    && info.mode == "native"
                                {
                                    let _ = proxy.send_event(UserEvent::OpenNewTab {
                                        url: format!("chrome-extension://{}/{rel}", info.id),
                                    });
                                } else {
                                    // No options page, or this platform
                                    // cannot load chrome-extension://
                                    // pages (Linux/WebKitGTK): details tab.
                                    if !rel.is_empty() {
                                        let _ = proxy.send_event(UserEvent::ExtensionStatus {
                                            ok: false,
                                            message: format!(
                                                "Options pages for '{}' need Windows/WebView2; opening extension details instead.",
                                                info.name
                                            ),
                                        });
                                    }
                                    let _ = proxy.send_event(UserEvent::OpenNewTab {
                                        url: "pacbrowse://settings#extensions".to_string(),
                                    });
                                }
                            }
                        }
                        IpcMsg::CloseExtensionPopup => {
                            if !ext_popup_for.is_empty() {
                                if let Some(wv) = &ext_popup {
                                    let _ = wv.set_visible(false);
                                }
                                ext_popup_for.clear();
                                invalidate_layout_cache();
                            }
                        }
                        IpcMsg::ToggleWorkMode | IpcMsg::SetCrt { .. } => {
                            let theme_json = {
                                let mut g = data.write().unwrap();
                                match msg {
                                    IpcMsg::SetCrt { enabled } => g.settings.crt_enabled = enabled,
                                    IpcMsg::ToggleWorkMode => g.settings.work_mode = !g.settings.work_mode,
                                    _ => {}
                                }
                                g.save();
                                sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                                serde_json::json!({
                                    "theme_accent": g.settings.theme_accent,
                                    "theme_mode": g.settings.theme_mode,
                                    "crt_enabled": g.settings.crt_enabled,
                                    "work_mode": g.settings.work_mode,
                                })
                                .to_string()
                            };
                            let js = format!("window.__applyTheme && window.__applyTheme({});", theme_json);
                            for t in &tabs {
                                if t.url.starts_with("pacbrowse://") {
                                    let _ = t.webview.evaluate_script(&js);
                                }
                            }
                        }
                        IpcMsg::UpdateSettings {
                            adblock_enabled,
                            cosmetic_filtering,
                            block_popups,
                            show_bookmarks_bar,
                            search_engine,
                            leaderboard_endpoint,
                            theme_accent,
                            theme_mode,
                            crt_enabled,
                            work_mode,
                            diagnostics_remote_debugging,
                            diagnostics_chrome_user_agent,
                        } => {
                            let mut g = data.write().unwrap();
                            g.settings.adblock_enabled = adblock_enabled;
                            g.settings.cosmetic_filtering = cosmetic_filtering;
                            g.settings.block_popups = block_popups;
                            g.settings.show_bookmarks_bar = show_bookmarks_bar;
                            g.settings.search_engine = search_engine;
                            if let Some(ep) = leaderboard_endpoint {
                                g.settings.leaderboard_endpoint = ep.trim().trim_end_matches('/').to_string();
                            }
                            if let Some(theme) = theme_accent {
                                g.settings.theme_accent = theme;
                            }
                            if let Some(mode) = theme_mode {
                                g.settings.theme_mode = mode;
                            }
                            if let Some(crt) = crt_enabled {
                                g.settings.crt_enabled = crt;
                            }
                            if let Some(wm) = work_mode {
                                g.settings.work_mode = wm;
                            }
                            // Diagnostics toggles are restart-required:
                            // they are only read at startup (see the
                            // WebView2 environment setup in `main`), so
                            // storing them here is the whole job.
                            if let Some(diag) = diagnostics_remote_debugging {
                                g.settings.diagnostics_remote_debugging = diag;
                            }
                            if let Some(ua) = diagnostics_chrome_user_agent {
                                g.settings.diagnostics_chrome_user_agent = ua;
                            }
                            g.save();
                            sync_shared_blocker(&shared_blocker, &g);
                            let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                            layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, dropdown_extra);
                            sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                            let theme_json = serde_json::json!({
                                "theme_accent": g.settings.theme_accent,
                                "theme_mode": g.settings.theme_mode,
                                "crt_enabled": g.settings.crt_enabled,
                                "work_mode": g.settings.work_mode,
                            })
                            .to_string();
                            let js = format!("window.__applyTheme && window.__applyTheme({});", theme_json);
                            for t in &tabs {
                                platform::refresh_adblock(&t.webview, &shared_blocker);
                                platform::set_webview_color_scheme(&t.webview, &g.settings.theme_mode);
                                if t.url.starts_with("pacbrowse://") {
                                    let _ = t.webview.evaluate_script(&js);
                                }
                            }
                        }
                        IpcMsg::UpdatePacStyle { color, hat, trail } => {
                            let mut g = data.write().unwrap();
                            g.pacman.pac_style = state::PacStyle {
                                color: if color.trim().is_empty() { "#ffd700".to_string() } else { color },
                                hat: if hat.trim().is_empty() { "none".to_string() } else { hat },
                                trail: if trail.trim().is_empty() { "classic".to_string() } else { trail },
                            };
                            g.save();
                            sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                            let pac_json = serde_json::to_string(&g.pacman).unwrap_or_else(|_| "{}".to_string());
                            let js = format!("window.__onProfileUpdated && window.__onProfileUpdated({});", pac_json);
                            for t in &tabs {
                                platform::refresh_adblock(&t.webview, &shared_blocker);
                                platform::set_webview_color_scheme(&t.webview, &g.settings.theme_mode);
                                if t.url.starts_with("pacbrowse://") {
                                    let _ = t.webview.evaluate_script(&js);
                                }
                            }
                        }
                        IpcMsg::WhitelistAdd { domain } => {
                            let mut g = data.write().unwrap();
                            g.settings
                                .whitelisted_domains
                                .insert(domain.trim().to_ascii_lowercase());
                            g.save();
                            sync_shared_blocker(&shared_blocker, &g);
                            // Re-bake document-start scripts with the new
                            // whitelist before reloading, or the reload would
                            // still run the old prune/cosmetic on this domain.
                            for t in &tabs {
                                platform::refresh_adblock(&t.webview, &shared_blocker);
                            }
                            if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id) {
                                let _ = t.webview.evaluate_script("location.reload()");
                            }
                        }
                        IpcMsg::WhitelistRemove { domain } => {
                            let mut g = data.write().unwrap();
                            g.settings
                                .whitelisted_domains
                                .remove(&domain.trim().to_ascii_lowercase());
                            g.save();
                            sync_shared_blocker(&shared_blocker, &g);
                            for t in &tabs {
                                platform::refresh_adblock(&t.webview, &shared_blocker);
                            }
                            if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id) {
                                let _ = t.webview.evaluate_script("location.reload()");
                            }
                        }
                        IpcMsg::SaveCustomRules { rules } => {
                            let mut g = data.write().unwrap();
                            g.settings.custom_block_rules = rules;
                            g.save();
                            sync_shared_blocker(&shared_blocker, &g);
                        }
                        IpcMsg::SetVpn { enabled, config } => {
                            let config_text = config.unwrap_or_default();
                            {
                                let mut g = data.write().unwrap();
                                g.settings.vpn_wireguard_config = config_text.clone();
                                g.settings.vpn_enabled = enabled;
                                g.save();
                            }
                            // Tunnel bring-up can block on an elevation prompt;
                            // run it off the event-loop thread and report back.
                            let proxy_vpn = proxy.clone();
                            std::thread::spawn(move || {
                                let (ok, message) =
                                    match platform::set_vpn(enabled, &config_text) {
                                        Ok(m) => (true, m),
                                        Err(e) => (false, e),
                                    };
                                let _ = proxy_vpn.send_event(UserEvent::VpnStatus {
                                    ok,
                                    message,
                                    enabled,
                                });
                            });
                        }
                        IpcMsg::AddBookmark { title, url } => {
                            let mut g = data.write().unwrap();
                            let resolved = resolve_omnibox_input(&url, &g.settings.search_engine);
                            g.bookmarks.push(Bookmark {
                                id: format!("bm-{}", Utc::now().timestamp_millis()),
                                title,
                                url: resolved,
                                folder: None,
                                created_at: Utc::now(),
                            });
                            g.save();
                            let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                            layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, dropdown_extra);
                            sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                            if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id) {
                                let _ = t.webview.evaluate_script("location.reload()");
                            }
                        }
                        IpcMsg::DeleteBookmark { id } => {
                            let mut g = data.write().unwrap();
                            g.bookmarks.retain(|b| b.id != id);
                            g.save();
                            let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                            layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, dropdown_extra);
                            sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                            if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id) {
                                let _ = t.webview.evaluate_script("location.reload()");
                            }
                        }
                        IpcMsg::MoveBookmark {
                            source_id,
                            target_id,
                            mode,
                            folder_name,
                            source_folder,
                        } => {
                            if source_id != target_id {
                                let mut g = data.write().unwrap();
                                if let Some(ref sf) = source_folder {
                                    // Move all bookmarks in the dragged folder together
                                    let mut moved = Vec::new();
                                    let mut remaining = Vec::with_capacity(g.bookmarks.len());
                                    for b in g.bookmarks.drain(..) {
                                        if b.folder.as_deref() == Some(sf.as_str()) {
                                            moved.push(b);
                                        } else {
                                            remaining.push(b);
                                        }
                                    }
                                    if let Some(tgt_idx) = remaining.iter().position(|b| b.id == target_id) {
                                        if mode == "group" {
                                            let chosen = folder_name
                                                .map(|s| s.trim().to_string())
                                                .filter(|s| !s.is_empty())
                                                .or_else(|| remaining[tgt_idx].folder.clone())
                                                .unwrap_or_else(|| sf.clone());
                                            remaining[tgt_idx].folder = Some(chosen.clone());
                                            for m in &mut moved {
                                                m.folder = Some(chosen.clone());
                                            }
                                            let insert_at = tgt_idx + 1;
                                            remaining.splice(insert_at..insert_at, moved);
                                        } else {
                                            let insert_at = if mode == "after" { tgt_idx + 1 } else { tgt_idx };
                                            remaining.splice(insert_at..insert_at, moved);
                                        }
                                    } else {
                                        remaining.extend(moved);
                                    }
                                    g.bookmarks = remaining;
                                    g.save();
                                    sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                                } else if let Some(src_idx) = g.bookmarks.iter().position(|b| b.id == source_id) {
                                    let mut item = g.bookmarks.remove(src_idx);
                                    if let Some(tgt_idx) = g.bookmarks.iter().position(|b| b.id == target_id) {
                                        if mode == "group" {
                                            let target_folder = g.bookmarks[tgt_idx].folder.clone();
                                            let chosen = folder_name
                                                .map(|s| s.trim().to_string())
                                                .filter(|s| !s.is_empty())
                                                .or(target_folder)
                                                .unwrap_or_else(|| "New Folder".to_string());
                                            g.bookmarks[tgt_idx].folder = Some(chosen.clone());
                                            item.folder = Some(chosen);
                                            g.bookmarks.insert(tgt_idx + 1, item);
                                        } else {
                                            item.folder = g.bookmarks[tgt_idx].folder.clone();
                                            let insert_at = if mode == "after" { tgt_idx + 1 } else { tgt_idx };
                                            g.bookmarks.insert(insert_at, item);
                                        }
                                    } else {
                                        g.bookmarks.push(item);
                                    }
                                    g.save();
                                    sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                                    if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id)
                                        && t.url.starts_with("pacbrowse://bookmarks")
                                    {
                                        let _ = t.webview.evaluate_script("location.reload()");
                                    }
                                }
                            }
                        }
                        IpcMsg::SetBookmarkFolder { id, folder } => {
                            let mut g = data.write().unwrap();
                            if let Some(b) = g.bookmarks.iter_mut().find(|b| b.id == id) {
                                b.folder = folder.map(|f| f.trim().to_string()).filter(|f| !f.is_empty());
                                g.save();
                                sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                                if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id)
                                    && t.url.starts_with("pacbrowse://bookmarks")
                                {
                                    let _ = t.webview.evaluate_script("location.reload()");
                                }
                            }
                        }
                        IpcMsg::RenameBookmark { id, title } => {
                            let clean = title.trim().to_string();
                            if !clean.is_empty() {
                                let mut g = data.write().unwrap();
                                if let Some(b) = g.bookmarks.iter_mut().find(|b| b.id == id) {
                                    b.title = clean;
                                    g.save();
                                    sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                                    if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id)
                                        && t.url.starts_with("pacbrowse://bookmarks")
                                    {
                                        let _ = t.webview.evaluate_script("location.reload()");
                                    }
                                }
                            }
                        }
                        IpcMsg::RenameBookmarkFolder { old_name, new_name } => {
                            let clean = new_name.trim().to_string();
                            if !clean.is_empty() {
                                let mut g = data.write().unwrap();
                                for b in &mut g.bookmarks {
                                    if b.folder.as_deref() == Some(old_name.as_str()) {
                                        b.folder = Some(clean.clone());
                                    }
                                }
                                g.save();
                                sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                                if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id)
                                    && t.url.starts_with("pacbrowse://bookmarks")
                                {
                                    let _ = t.webview.evaluate_script("location.reload()");
                                }
                            }
                        }
                        IpcMsg::UngroupBookmarkFolder { folder } => {
                            let mut g = data.write().unwrap();
                            for b in &mut g.bookmarks {
                                if b.folder.as_deref() == Some(folder.as_str()) {
                                    b.folder = None;
                                }
                            }
                            g.save();
                            sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                            if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id)
                                && t.url.starts_with("pacbrowse://bookmarks")
                            {
                                let _ = t.webview.evaluate_script("location.reload()");
                            }
                        }
                        IpcMsg::ImportBrowserBookmarks { browser_ids, include_logins } => {
                            let detected = state::detect_installed_browsers();
                            let mut g = data.write().unwrap();
                            let mut seen: std::collections::HashSet<String> =
                                g.bookmarks.iter().map(|b| b.url.clone()).collect();
                            let mut added = 0usize;
                            let mut added_creds = 0usize;
                            let ts = Utc::now().timestamp_millis();
                            for id in &browser_ids {
                                if let Some(b) = detected.iter().find(|d| &d.id == id) {
                                    for (title, url) in state::read_chromium_bookmarks(&b.path) {
                                        if seen.insert(url.clone()) {
                                            added += 1;
                                            g.bookmarks.push(Bookmark {
                                                id: format!("bm-{}-{}", ts, added),
                                                title,
                                                url,
                                                folder: None,
                                                created_at: Utc::now(),
                                            });
                                        }
                                    }
                                    if include_logins {
                                        for (origin, username, password) in browser_import::read_browser_logins(&b.path) {
                                            let before = g.saved_credentials.len();
                                            g.upsert_credential(origin, username, password);
                                            if g.saved_credentials.len() > before {
                                                added_creds += 1;
                                            }
                                        }
                                    }
                                }
                            }
                            if added > 0 || added_creds > 0 {
                                g.save();
                            }
                            if added_creds > 0 {
                                let _bw = perf::blocker_write_span();
                                if let Ok(mut sb) = shared_blocker.write() {
                                    sb.saved_credentials = g
                                        .saved_credentials
                                        .iter()
                                        .map(|c| (c.origin.clone(), c.username.clone(), c.password.clone()))
                                        .collect();
                                }
                            }
                            sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                            if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id) {
                                let js = format!(
                                    "window.__onImportResult && window.__onImportResult({added}, {added_creds});"
                                );
                                let _ = t.webview.evaluate_script(&js);
                            }
                        }
                        IpcMsg::SaveCredential { origin, username, password } => {
                            let mut g = data.write().unwrap();
                            g.upsert_credential(origin, username, password);
                            {
                                let _sd = perf::save_debounced_clone_span();
                                g.save_debounced();
                            }
                            let _bw = perf::blocker_write_span();
                            if let Ok(mut sb) = shared_blocker.write() {
                                sb.saved_credentials = g
                                    .saved_credentials
                                    .iter()
                                    .map(|c| (c.origin.clone(), c.username.clone(), c.password.clone()))
                                    .collect();
                            }
                        }
                        IpcMsg::ImportPasswordsCsv { csv } => {
                            let mut g = data.write().unwrap();
                            let added = g.import_credentials_csv(&csv);
                            {
                                let _bw = perf::blocker_write_span();
                                if let Ok(mut sb) = shared_blocker.write() {
                                    sb.saved_credentials = g
                                        .saved_credentials
                                        .iter()
                                        .map(|c| (c.origin.clone(), c.username.clone(), c.password.clone()))
                                        .collect();
                                }
                            }
                            if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id) {
                                let js = format!(
                                    "window.__onPasswordImportResult && window.__onPasswordImportResult({});",
                                    added
                                );
                                let _ = t.webview.evaluate_script(&js);
                            }
                        }
                        IpcMsg::DeleteCredential { id } => {
                            let mut g = data.write().unwrap();
                            g.delete_credential(&id);
                            g.save();
                            {
                                let _bw = perf::blocker_write_span();
                                if let Ok(mut sb) = shared_blocker.write() {
                                    sb.saved_credentials = g
                                        .saved_credentials
                                        .iter()
                                        .map(|c| (c.origin.clone(), c.username.clone(), c.password.clone()))
                                        .collect();
                                }
                            }
                            if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id)
                                && t.url.starts_with("pacbrowse://settings")
                            {
                                let _ = t.webview.evaluate_script("location.reload()");
                            }
                        }
                        IpcMsg::ClearHistory => {
                            let mut g = data.write().unwrap();
                            g.history.clear();
                            g.save();
                            if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id) {
                                let _ = t.webview.evaluate_script("location.reload()");
                            }
                        }
                        IpcMsg::ClearDownloads => {
                            let mut g = data.write().unwrap();
                            g.downloads.retain(|d| d.status == "In Progress" || d.status == "Paused");
                            g.save();
                            if g.downloads.is_empty() {
                                dl_bar_open = false;
                            }
                            let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                            layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, dropdown_extra);
                            sync_downloads_ui(&chrome_webview, &g, dl_bar_open);
                            if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id)
                                && t.url.starts_with("pacbrowse://downloads")
                            {
                                let _ = t.webview.evaluate_script("location.reload()");
                            }
                        }
                        IpcMsg::DownloadBarToggled { open } => {
                            dl_bar_open = open;
                            let g = data.read().unwrap();
                            let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                            layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, dropdown_extra);
                            sync_downloads_ui(&chrome_webview, &g, dl_bar_open);
                        }
                        IpcMsg::OpenDownloadFile { path } => {
                            platform::open_download_file(&path);
                        }
                        IpcMsg::ShowDownloadInFolder { path } => {
                            platform::show_in_folder(&path);
                        }
                        IpcMsg::CancelDownload { id } => {
                            platform::cancel_download(&id);
                            let mut g = data.write().unwrap();
                            if let Some(entry) = g.downloads.iter_mut().find(|d| d.id == id) {
                                entry.status = "Cancelled".to_string();
                            }
                            g.save();
                            sync_downloads_ui(&chrome_webview, &g, dl_bar_open);
                        }
                        IpcMsg::PauseDownload { id } => {
                            platform::pause_download(&id);
                        }
                        IpcMsg::ResumeDownload { id } => {
                            platform::resume_download(&id);
                        }
                        IpcMsg::RemoveDownload { id } => {
                            let mut g = data.write().unwrap();
                            g.downloads.retain(|d| d.id != id);
                            g.save();
                            if g.downloads.is_empty() {
                                dl_bar_open = false;
                            }
                            let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                            layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, dropdown_extra);
                            sync_downloads_ui(&chrome_webview, &g, dl_bar_open);
                            let dl_json = serde_json::to_string(&g.downloads).unwrap_or_else(|_| "[]".to_string());
                            for t in &tabs {
                                if t.url.starts_with("pacbrowse://downloads") {
                                    let js = format!("window.__onDownloadsPageUpdated && window.__onDownloadsPageUpdated({dl_json});");
                                    let _ = t.webview.evaluate_script(&js);
                                }
                            }
                        }
                        IpcMsg::DragWindow => {
                            let _ = window.drag_window();
                        }
                        IpcMsg::MinimizeWindow => {
                            window.set_minimized(true);
                        }
                        IpcMsg::MaximizeWindow => {
                            window.set_maximized(!window.is_maximized());
                            if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id) {
                                let _ = t.webview.focus();
                            }
                        }
                        IpcMsg::ToggleFullscreen => {
                            // Same single apply path as F11 and page
                            // fullscreen requests: the FullscreenChanged
                            // handler owns the window state change.
                            let current = FULLSCREEN_ACTIVE
                                .load(std::sync::atomic::Ordering::Relaxed);
                            if let Some(target) = fullscreen::resolve(
                                current,
                                fullscreen::FullscreenAction::Toggle,
                            ) {
                                let _ = proxy.send_event(UserEvent::FullscreenChanged {
                                    fullscreen: target,
                                });
                            }
                        }
                        IpcMsg::CloseWindow => {
                            window_ipc::cleanup_self();
                            window.set_visible(false);
                            perf::flush_counters();
                            *control_flow = ControlFlow::Exit;
                        }
                        IpcMsg::InstallUpdate { url, is_setup_exe } => {
                            let valid = url.starts_with("https://github.com/sageajnz-create/PacBrowse/")
                                || url.starts_with("https://objects.githubusercontent.com/");
                            if !valid {
                                let _ = proxy.send_event(UserEvent::UpdateStatus {
                                    ok: false,
                                    message: "Invalid update URL".to_string(),
                                });
                            } else {
                                let proxy_upd = proxy.clone();
                                std::thread::spawn(move || {
                                    let res = perform_self_update(&url, is_setup_exe);
                                    match res {
                                        Ok(()) => {
                                            let _ = proxy_upd.send_event(UserEvent::UpdateStatus {
                                                ok: true,
                                                message: "Restarting...".to_string(),
                                            });
                                        }
                                        Err(e) => {
                                            let _ = proxy_upd.send_event(UserEvent::UpdateStatus {
                                                ok: false,
                                                message: e,
                                            });
                                        }
                                    }
                                });
                            }
                        }
                        IpcMsg::ControllerOpenOsk {
                            source,
                            value,
                            placeholder,
                            input_type,
                        } => {
                            dropdown_extra = 3200;
                            let g = data.read().unwrap();
                            let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                            layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, dropdown_extra);
                            let _ = chrome_webview.focus();
                            let payload = serde_json::json!({
                                "source": source.unwrap_or_else(|| "omnibox".to_string()),
                                "value": value.unwrap_or_default(),
                                "placeholder": placeholder.unwrap_or_default(),
                                "input_type": input_type.unwrap_or_else(|| "text".to_string()),
                            });
                            let _ = chrome_webview.evaluate_script(&format!(
                                "window.__pacChromeCtrl && window.__pacChromeCtrl.openOsk({payload});"
                            ));
                        }
                        IpcMsg::ControllerOskSync { value, submit } => {
                            if submit {
                                dropdown_extra = 0;
                                CHROME_DROPDOWN_RECT.with(|c| c.set(None));let g = data.read().unwrap();
                                let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                                layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, 0);
                            }
                            if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id) {
                                let val_json = serde_json::to_string(&value).unwrap_or_else(|_| "\"\"".to_string());
                                let _ = t.webview.evaluate_script(&format!(
                                    "window.__pacCtrl && window.__pacCtrl.applyOskValue({val_json}, {submit});"
                                ));
                                if submit {
                                    let _ = t.webview.focus();
                                }
                            }
                        }
                        IpcMsg::ControllerCommandMenu => {
                            dropdown_extra = 3200;
                            let g = data.read().unwrap();
                            let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                            layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, dropdown_extra);
                            let _ = chrome_webview.focus();
                            let _ = chrome_webview.evaluate_script(
                                "window.__pacChromeCtrl && window.__pacChromeCtrl.openCommandMenu();"
                            );
                        }
                        IpcMsg::PrevTab | IpcMsg::NextTab => {
                            let forward = matches!(msg, IpcMsg::NextTab);
                            dropdown_extra = 0;
                            CHROME_DROPDOWN_RECT.with(|c| c.set(None));let g = data.read().unwrap();
                            switch_relative_tab(
                                &window,
                                &chrome_webview,
                                &tabs,
                                &mut active_tab_id,
                                &active_tab_atomic,
                                &split_groups,
                                &g,
                                find_bar_open,
                                dl_bar_open,
                                forward,
                            );
                        }
                        IpcMsg::LoadSfx { name } => {
                            let valid = !name.is_empty()
                                && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
                            if valid && let Some(wav) = lookup_sfx_wav(&format!("/sfx/{name}.wav")) {
                                let name_json = serde_json::to_string(&name).unwrap_or_else(|_| "\"\"".to_string());
                                let b64_json = serde_json::to_string(&to_base64(wav)).unwrap_or_else(|_| "\"\"".to_string());
                                let js = format!(
                                    "window.__onPacSfxData && window.__onPacSfxData({name_json}, {b64_json});"
                                );
                                for t in &tabs {
                                    if t.url.starts_with("pacbrowse://newtab")
                                        || t.url.starts_with("pacbrowse://offline")
                                        || t.url.starts_with("pacbrowse://arcade")
                                    {
                                        let _ = t.webview.evaluate_script(&js);
                                    }
                                }
                            }
                        }
                        IpcMsg::ChromeReady => {
                            LAST_CHROME_UI_JS.with(|last| *last.borrow_mut() = None);
                            invalidate_layout_cache();
                            let g = data.read().unwrap();
                            let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                            layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, dropdown_extra);
                            sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                            window.set_visible(true);
                            static CHROME_READY_MARKED: std::sync::atomic::AtomicBool =
                                std::sync::atomic::AtomicBool::new(false);
                            if !CHROME_READY_MARKED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                                perf::mark("startup.chrome_ready", "");
                                refresh_detected_browsers_async();
                            }
                            refresh_controller_focus(&window, &tabs, active_tab_id, &mut ctrl_host_focused);
                            refresh_other_windows_async(&proxy);
                            std::thread::spawn(window_ipc::broadcast_refresh_windows);
                            let mut seen_hosts = std::collections::HashSet::new();
                            for bm in g.bookmarks.iter().take(12) {
                                if let Ok(u) = url::Url::parse(&bm.url)
                                    && let Some(h) = u.host_str()
                                    && seen_hosts.insert(h.to_string())
                                {
                                    platform::prefetch_dns(&chrome_webview, h);
                                }
                            }
                        }
                        IpcMsg::Shortcut { action } => match action.as_str() {
                            "new_tab" => {
                                let _ = proxy.send_event(UserEvent::OpenNewTab {
                                    url: "pacbrowse://newtab".to_string(),
                                });
                            }
                            "close_tab" => {
                                let _ = proxy.send_event(UserEvent::ChromeIpc(
                                    serde_json::json!({ "type": "close_tab", "id": active_tab_id })
                                        .to_string(),
                                ));
                            }
                            "reopen_tab" => {
                                if let Some(u) = closed_urls.pop() {
                                    let _ = proxy.send_event(UserEvent::OpenNewTab { url: u });
                                }
                            }
                            "focus_omnibox" => {
                                let _ = chrome_webview.focus();
                                let _ = chrome_webview.evaluate_script("window.focusOmnibox && window.focusOmnibox()");
                            }
                            "toggle_fullscreen" => {
                                // F11, from a page or the chrome UI (the
                                // shortcut init script is injected into
                                // both). Applied by the FullscreenChanged
                                // handler, the one owner of the state.
                                let current = FULLSCREEN_ACTIVE
                                    .load(std::sync::atomic::Ordering::Relaxed);
                                if let Some(target) = fullscreen::resolve(
                                    current,
                                    fullscreen::FullscreenAction::Toggle,
                                ) {
                                    let _ = proxy.send_event(UserEvent::FullscreenChanged {
                                        fullscreen: target,
                                    });
                                }
                            }
                            "escape_focus" => {
                                // Esc exits true fullscreen, like other
                                // browsers. When a page element is in
                                // HTML5 fullscreen the engine usually
                                // consumes Esc itself and reports the
                                // exit through the platform hook; if the
                                // key does reach this script, exiting
                                // here is still correct and the later
                                // platform event resolves to a no-op.
                                if FULLSCREEN_ACTIVE.load(std::sync::atomic::Ordering::Relaxed) {
                                    let _ = proxy.send_event(UserEvent::FullscreenChanged {
                                        fullscreen: false,
                                    });
                                } else if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id) {
                                    if t.url.starts_with("pacbrowse://newtab") || t.url.starts_with("pacbrowse://arcade") {
                                        let _ = t.webview.focus();
                                        let _ = t.webview.evaluate_script("window.__focusHomeSearch && window.__focusHomeSearch()");
                                    } else {
                                        let _ = chrome_webview.focus();
                                        let _ = chrome_webview.evaluate_script("window.focusOmnibox && window.focusOmnibox()");
                                    }
                                }
                            }
                            "open_find" => {
                                let _ = chrome_webview.evaluate_script("window.openFindBar && window.openFindBar()");
                            }
                            "reload" => {
                                dropdown_extra = 0;
                                CHROME_DROPDOWN_RECT.with(|c| c.set(None));let g = data.read().unwrap();
                                let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                                layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, 0);
                                if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id) {
                                    let _ = t.webview.evaluate_script("location.reload()");
                                }
                            }
                            "open_history" => {
                                let _ = proxy.send_event(UserEvent::OpenNewTab {
                                    url: "pacbrowse://history".to_string(),
                                });
                            }
                            "open_downloads" => {
                                let _ = proxy.send_event(UserEvent::OpenNewTab {
                                    url: "pacbrowse://downloads".to_string(),
                                });
                            }
                            "open_settings" => {
                                if let Some(t) = tabs.iter().find(|t| t.url.starts_with("pacbrowse://settings")) {
                                    let _ = proxy.send_event(UserEvent::ChromeIpc(
                                        serde_json::json!({ "type": "switch_tab", "id": t.id })
                                            .to_string(),
                                    ));
                                } else {
                                    let _ = proxy.send_event(UserEvent::OpenNewTab {
                                        url: "pacbrowse://settings".to_string(),
                                    });
                                }
                            }
                            "open_extensions_panel" => {
                                let _ = chrome_webview.evaluate_script(
                                    "window.__openExtPanelFromShortcut && window.__openExtPanelFromShortcut();",
                                );
                            }
                            "toggle_adblock" => {
                                let _ = proxy.send_event(UserEvent::ChromeIpc(
                                    serde_json::json!({ "type": "toggle_adblock" }).to_string(),
                                ));
                            }
                            "toggle_work_mode" => {
                                let _ = proxy.send_event(UserEvent::ChromeIpc(
                                    serde_json::json!({ "type": "toggle_work_mode" }).to_string(),
                                ));
                            }
                            "toggle_bookmark" => {
                                if let Some(t) = tabs.iter().find(|t| t.id == active_tab_id) {
                                    let mut g = data.write().unwrap();
                                    g.toggle_bookmark(t.title.clone(), t.url.clone());
                                    let ch = chrome_height(&g, find_bar_open, dl_bar_open, default_browser_bar_open);
                                    layout_views(&window, &chrome_webview, &tabs, active_tab_id, &split_groups, ch, 0);
                                    sync_chrome_ui(&chrome_webview, &tabs, active_tab_id, &split_groups, &g);
                                }
                            }
                            "prev_tab" | "next_tab" => {
                                let g = data.read().unwrap();
                                switch_relative_tab(
                                    &window,
                                    &chrome_webview,
                                    &tabs,
                                    &mut active_tab_id,
                                    &active_tab_atomic,
                                    &split_groups,
                                    &g,
                                    find_bar_open,
                                    dl_bar_open,
                                    action == "next_tab",
                                );
                            }
                            "zoom_in" | "zoom_out" | "zoom_reset" => {
                                if let Some(t) = tabs.iter_mut().find(|t| t.id == active_tab_id) {
                                    t.zoom = match action.as_str() {
                                        "zoom_in" => (t.zoom + 0.1).min(2.5),
                                        "zoom_out" => (t.zoom - 0.1).max(0.5),
                                        _ => 1.0,
                                    };
                                    platform::set_zoom(&t.webview, t.zoom);
                                }
                            }
                            _ => {}
                        },
                    }
                }
            },
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_auth_popup_detection() {
        // Google Identity Services / OAuth popups must stay real popups.
        assert!(platform::is_auth_popup_url(
            "https://accounts.google.com/gsi/select?client_id=x&ux_mode=popup"
        ));
        assert!(platform::is_auth_popup_url(
            "https://accounts.google.com/o/oauth2/v2/auth?client_id=x"
        ));
        assert!(platform::is_auth_popup_url(
            "https://login.microsoftonline.com/common/oauth2/v2.0/authorize"
        ));
        assert!(platform::is_auth_popup_url("https://github.com/login/oauth/authorize"));
        assert!(platform::is_auth_popup_url("https://example.com/oauth/callback"));
        // Ordinary popups still become tabs.
        assert!(!platform::is_auth_popup_url("https://example.com/article"));
        assert!(!platform::is_auth_popup_url("https://github.com/sageajnz-create/PacBrowse"));
        assert!(!platform::is_auth_popup_url("about:blank"));
        assert!(!platform::is_auth_popup_url("not a url"));
    }

    #[test]
    fn test_same_origin_for_spa_url_updates() {
        // Same origin, different path/query: accepted (e.g. YouTube video).
        assert!(same_origin(
            "https://www.youtube.com/watch?v=abc123",
            "https://www.youtube.com/"
        ));
        assert!(same_origin("https://example.com/a", "https://example.com/b"));
        // Cross-origin claims are rejected.
        assert!(!same_origin("https://evil.com/", "https://example.com/"));
        assert!(!same_origin("http://example.com/", "https://example.com/"));
        assert!(!same_origin("https://sub.example.com/", "https://example.com/"));
        assert!(!same_origin("not a url", "https://example.com/"));
    }

    #[test]
    fn test_extract_pacbrowse_page() {
        assert_eq!(extract_pacbrowse_page("pacbrowse.settings", "/"), "settings");
        assert_eq!(extract_pacbrowse_page("pacbrowse.bookmarks", "/"), "bookmarks");
        assert_eq!(extract_pacbrowse_page("pacbrowse.history", "/"), "history");
        assert_eq!(extract_pacbrowse_page("pacbrowse.downloads", "/"), "downloads");
        assert_eq!(extract_pacbrowse_page("pacbrowse.localhost", "/settings"), "settings");
        assert_eq!(extract_pacbrowse_page("newtab", ""), "newtab");
    }

    #[cfg(not(target_os = "linux"))]
    #[test]
    fn test_divider_protocol_serves_divider_html() {
        // The divider strip's whole UI rides on this response: the
        // custom protocol must hand the page the divider HTML bytes.
        let resp = divider_protocol_response();
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(resp.body().as_ref(), SPLIT_DIVIDER_HTML.as_bytes());
    }

    #[test]
    fn test_normalize_display_url() {
        assert_eq!(normalize_display_url("http://pacbrowse.settings/"), "pacbrowse://settings");
        assert_eq!(normalize_display_url("https://pacbrowse.localhost/history/"), "pacbrowse://history");
        assert_eq!(normalize_display_url("https://example.com"), "https://example.com");
    }

    #[test]
    fn test_default_bookmarks_empty_and_bar_collapsed() {
        let data = BrowserData::default();
        assert!(data.bookmarks.is_empty());
        assert_eq!(chrome_height(&data, false, false, false), 84);
        assert_eq!(chrome_height(&data, true, false, false), 120);
        assert_eq!(chrome_height(&data, false, true, false), 126);
        assert_eq!(chrome_height(&data, false, false, true), 122);
    }

    #[test]
    fn test_to_webview_url() {
        #[cfg(target_os = "windows")]
        assert_eq!(to_webview_url("pacbrowse://settings"), "http://pacbrowse.settings/");
        assert_eq!(to_webview_url("https://www.google.com"), "https://www.google.com");
    }

    #[test]
    fn test_sfx_assets_embedded() {
        let names = [
            "credit.wav", "death_0.wav", "death_1.wav", "eat_dot_0.wav", "eat_dot_1.wav",
            "eat_fruit.wav", "eat_ghost.wav", "extend.wav", "eyes.wav", "eyes_firstloop.wav",
            "fright.wav", "fright_firstloop.wav", "intermission.wav", "siren0.wav",
            "siren0_firstloop.wav", "siren1.wav", "siren1_firstloop.wav", "siren2.wav",
            "siren2_firstloop.wav", "siren3.wav", "siren3_firstloop.wav", "siren4.wav",
            "siren4_firstloop.wav", "start.wav",
        ];
        for n in names {
            let bytes = lookup_sfx_wav(&format!("/sfx/{n}")).expect(n);
            assert!(bytes.starts_with(b"RIFF"), "{n} should be RIFF WAV");
        }
        assert!(lookup_sfx_wav("/sfx/missing.wav").is_none());
    }

    #[test]
    fn test_layout_cache_skips_unchanged_and_applies_moved_or_resized() {
        let mut cache = LayoutCache::new();
        assert_eq!(
            cache.plan_chrome_show(0.0, 0.0, 1280.0, 84.0),
            ApplyActions {
                set_bounds: true,
                set_visible: true,
            }
        );
        // Identical rect and tiny sub-0.01 drift are skipped.
        assert_eq!(
            cache.plan_chrome_show(0.0, 0.0, 1280.0, 84.0),
            ApplyActions {
                set_bounds: false,
                set_visible: false,
            }
        );
        assert_eq!(
            cache.plan_chrome_show(0.005, -0.004, 1280.009, 83.995),
            ApplyActions {
                set_bounds: false,
                set_visible: false,
            }
        );
        // Move or resize beyond 0.01 px reapplies bounds only.
        assert_eq!(
            cache.plan_chrome_show(0.0, 0.0, 1280.5, 84.0),
            ApplyActions {
                set_bounds: true,
                set_visible: false,
            }
        );
        assert_eq!(
            cache.plan_tab_show(1, 0.0, 84.0, 1280.0, 636.0),
            ApplyActions {
                set_bounds: true,
                set_visible: true,
            }
        );
        assert_eq!(
            cache.plan_tab_show(1, 0.0, 84.0, 1280.0, 636.0),
            ApplyActions {
                set_bounds: false,
                set_visible: false,
            }
        );
        assert_eq!(
            cache.plan_tab_show(1, 10.0, 84.0, 1270.0, 636.0),
            ApplyActions {
                set_bounds: true,
                set_visible: false,
            }
        );
        // Divider skips bounds, visibility, and z-raise when unchanged.
        assert_eq!(
            cache.plan_divider_show(640.0, 84.0, 6.0, 636.0),
            (
                ApplyActions {
                    set_bounds: true,
                    set_visible: true,
                },
                true
            )
        );
        assert_eq!(
            cache.plan_divider_show(640.0, 84.0, 6.0, 636.0),
            (
                ApplyActions {
                    set_bounds: false,
                    set_visible: false,
                },
                false
            )
        );
    }

    #[test]
    fn test_layout_cache_visibility_toggles_and_invalidate() {
        let mut cache = LayoutCache::new();
        assert_eq!(
            cache.plan_tab_show(7, 0.0, 84.0, 1280.0, 636.0),
            ApplyActions {
                set_bounds: true,
                set_visible: true,
            }
        );
        // First hide toggles visibility only; second hide is a no-op.
        assert_eq!(
            cache.plan_tab_hide(7),
            ApplyActions {
                set_bounds: false,
                set_visible: true,
            }
        );
        assert_eq!(
            cache.plan_tab_hide(7),
            ApplyActions {
                set_bounds: false,
                set_visible: false,
            }
        );
        // Re-showing at the same rect toggles visibility without set_bounds.
        assert_eq!(
            cache.plan_tab_show(7, 0.0, 84.0, 1280.0, 636.0),
            ApplyActions {
                set_bounds: false,
                set_visible: true,
            }
        );
        // Side panel starts unpositioned; hiding records hidden and never
        // falsely matches a zero rect on a later show.
        assert_eq!(
            cache.plan_side_panel_hide(),
            ApplyActions {
                set_bounds: false,
                set_visible: true,
            }
        );
        assert_eq!(
            cache.plan_side_panel_hide(),
            ApplyActions {
                set_bounds: false,
                set_visible: false,
            }
        );
        assert_eq!(
            cache.plan_side_panel_show(0.0, 0.0, 0.0, 0.0),
            ApplyActions {
                set_bounds: true,
                set_visible: true,
            }
        );
        // Divider z-order invalidation raises without touching bounds/visibility.
        assert_eq!(
            cache.plan_divider_show(640.0, 84.0, 6.0, 636.0),
            (
                ApplyActions {
                    set_bounds: true,
                    set_visible: true,
                },
                true
            )
        );
        cache.invalidate_divider_z();
        assert_eq!(
            cache.plan_divider_show(640.0, 84.0, 6.0, 636.0),
            (
                ApplyActions {
                    set_bounds: false,
                    set_visible: false,
                },
                true
            )
        );
        // Full invalidation forces reapply across every slot.
        cache.invalidate();
        assert_eq!(
            cache.plan_tab_show(7, 0.0, 84.0, 1280.0, 636.0),
            ApplyActions {
                set_bounds: true,
                set_visible: true,
            }
        );
        assert_eq!(
            cache.plan_divider_show(640.0, 84.0, 6.0, 636.0),
            (
                ApplyActions {
                    set_bounds: true,
                    set_visible: true,
                },
                true
            )
        );
    }

    #[test]
    fn test_layout_cache_remove_tab_and_scale_factor() {
        let mut cache = LayoutCache::new();
        cache.plan_tab_show(42, 0.0, 84.0, 1280.0, 636.0);
        assert!(cache.tabs.contains_key(&42));
        cache.remove_tab(42);
        assert!(!cache.tabs.contains_key(&42));
        // After pruning, showing the same id again reapplies bounds & visibility.
        assert_eq!(
            cache.plan_tab_show(42, 0.0, 84.0, 1280.0, 636.0),
            ApplyActions {
                set_bounds: true,
                set_visible: true,
            }
        );
        assert!(cache.update_scale_factor(1.0));
        assert!(!cache.update_scale_factor(1.0));
        assert!(cache.update_scale_factor(1.5));
    }

    #[test]
    fn test_invaders_sfx_and_art_embedded() {
        let invaders_sfx = [
            "invaders/shoot.wav",
            "invaders/invaderkilled.wav",
            "invaders/explosion.wav",
            "invaders/fastinvader1.wav",
            "invaders/fastinvader2.wav",
            "invaders/fastinvader3.wav",
            "invaders/fastinvader4.wav",
            "invaders/ufo_highpitch.wav",
            "invaders/ufo_lowpitch.wav",
        ];
        for n in invaders_sfx {
            let bytes = lookup_sfx_wav(&format!("/sfx/{n}")).expect(n);
            assert!(bytes.starts_with(b"RIFF"), "{n} should be RIFF WAV");
        }

        let invaders_art = [
            "zone-1-cyan-nebula.webp",
            "zone-2-solar-forge.webp",
            "zone-3-emerald-expanse.webp",
            "zone-4-crimson-void.webp",
            "zone-5-frostbite-belt.webp",
            "enemy-scout.webp",
            "enemy-armored.webp",
            "enemy-bomber.webp",
            "enemy-boss.webp",
        ];
        for name in invaders_art {
            let (bytes, mime) = lookup_art(name).expect(name);
            assert_eq!(mime, "image/webp", "{name} should have image/webp mime");
            assert!(bytes.starts_with(b"RIFF"), "{name} should be RIFF WebP");
        }
        assert!(lookup_art("missing.webp").is_none());

        let chess_art: serde_json::Value =
            serde_json::from_str(chess_art_json()).expect("chess_art_json should be valid JSON");
        for key in ["backdrop", "divider", "emblem", "victory"] {
            let uri = chess_art
                .get(key)
                .and_then(|v| v.as_str())
                .unwrap_or_else(|| panic!("chess_art_json missing key `{key}`"));
            assert!(
                uri.starts_with("data:image/jpeg;base64,") && uri.len() > 64,
                "chess_art_json[{key}] should be a non-empty JPEG data URI"
            );
        }
    }

    #[test]
    fn test_newtab_templates_parity_and_placeholders() {
        let placeholders = [
            "/*ADBLOCK_JSON*/",
            "/*ARCADE_BG_DATA_URI*/",
            "/*BOOKMARKS_JSON*/",
            "/*CHESS_JS*/",
            "/*CHESS_STATS_JSON*/",
            "/*HIGH_SCORE*/",
            "/*HISTORY_JSON*/",
            "/*ICON_DATA_URI*/",
            "/*INVADERS_JS*/",
            "/*INVADERS_STATS_JSON*/",
            "/*LEADERBOARD_ENDPOINT_JSON*/",
            "/*PACMAN_CSS*/",
            "/*PACMAN_JS*/",
            "/*PACMAN_STATS_JSON*/",
            "/*RESTORE_SESSION_JSON*/",
            "/*THEME_JSON*/",
        ];
        let templates = [
            ("assets/newtab.html", include_str!("../assets/newtab.html")),
            (
                "assets/newtab.detailed.html",
                include_str!("../assets/newtab.detailed.html"),
            ),
        ];
        for (name, html) in templates {
            for token in placeholders {
                assert!(html.contains(token), "{name} missing placeholder {token}");
            }
            for marker in [
                "arcade-fire-btn",
                "__setTvMode",
                "daily-run-chip",
                "tab-best",
            ] {
                assert!(html.contains(marker), "{name} missing parity marker `{marker}`");
            }
            assert!(
                !html.contains("Segoe UI"),
                "{name} must not reference legacy `Segoe UI`"
            );
            assert!(
                !html.to_ascii_lowercase().contains("#fefce8"),
                "{name} must not reference legacy `#fefce8`"
            );
        }
    }

    #[test]
    fn test_chrome_html_contracts() {
        for id in [
            "btn-extensions",
            "pinned-exts",
            "ext-panel",
            "split-pill",
            "pm-find",
            "pm-debug-targets",
            "btn-adblock",
            "btn-update",
        ] {
            let attr = format!("id=\"{id}\"");
            assert!(CHROME_HTML.contains(&attr), "CHROME_HTML missing {attr}");
        }
        assert!(
            CHROME_HTML.contains("function closeOtherPopups("),
            "CHROME_HTML must define closeOtherPopups"
        );
        assert!(
            CHROME_HTML.contains("__openExtPanelFromShortcut"),
            "CHROME_HTML must define __openExtPanelFromShortcut"
        );
        assert!(
            !CHROME_HTML.contains("0.1.34"),
            "CHROME_HTML must not contain stale 0.1.34 fallback string"
        );
        let html_body_idx = CHROME_HTML
            .find("html, body {")
            .expect("CHROME_HTML missing `html, body {` rule");
        let html_body_block = &CHROME_HTML[html_body_idx..];
        let close_brace = html_body_block
            .find('}')
            .expect("unclosed `html, body {` CSS block");
        assert!(
            html_body_block[..close_brace].contains("background: transparent;"),
            "CHROME_HTML must keep `html, body` transparent"
        );
    }

    #[test]
    fn test_internal_html_trust_and_diagnostics_contracts() {
        for id in [
            "set-diag-debug",
            "set-diag-chrome-ua",
            "extensions-card",
            "vpn-config",
            "wl-list",
            "custom-rules",
            "set-lb-endpoint",
        ] {
            let attr = format!("id=\"{id}\"");
            assert!(INTERNAL_HTML.contains(&attr), "INTERNAL_HTML missing {attr}");
        }

        let marker = "id=\"bm-import-logins\"";
        let pos = INTERNAL_HTML
            .find(marker)
            .expect("INTERNAL_HTML missing bm-import-logins checkbox");
        let tag_start = INTERNAL_HTML[..pos]
            .rfind('<')
            .expect("bm-import-logins must be inside an HTML tag");
        let tag_end = INTERNAL_HTML[pos..]
            .find('>')
            .map(|offset| pos + offset + 1)
            .expect("unclosed bm-import-logins tag");
        let tag = &INTERNAL_HTML[tag_start..tag_end];
        assert!(
            tag.to_ascii_lowercase().starts_with("<input"),
            "bm-import-logins should be an <input> element, got: {tag}"
        );
        assert!(
            !tag.to_ascii_lowercase().contains("checked"),
            "bm-import-logins must stay unchecked by default (opt-in trust invariant), got: {tag}"
        );
    }

    #[test]
    fn test_shortcuts_script_actions_handled() {
        for action in [
            "open_settings",
            "open_extensions_panel",
            "toggle_adblock",
            "toggle_work_mode",
            "focus_omnibox",
        ] {
            assert!(
                SHORTCUT_INIT_SCRIPT.contains(action),
                "SHORTCUT_INIT_SCRIPT missing action `{action}`"
            );
        }
        assert!(
            !SHORTCUT_INIT_SCRIPT.contains("e.key === '/'")
                && !SHORTCUT_INIT_SCRIPT.contains("k === '/'"),
            "SHORTCUT_INIT_SCRIPT must not bind `/` to focus search"
        );
    }

    #[test]
    fn test_readme_disclosure_intact() {
        let readme = include_str!("../README.md");
        for required in ["unticked by default", "SHA256SUMS.txt", "DPAPI"] {
            assert!(
                readme.contains(required),
                "README.md missing required disclosure text `{required}`"
            );
        }
        assert!(
            !readme.contains("checksum generation is being added"),
            "README.md must not contain outdated `checksum generation is being added` text"
        );
    }
}
