#[cfg(target_os = "windows")]
pub mod windows;
#[cfg(target_os = "linux")]
pub mod linux;

use crate::events::UserEvent;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use tao::event_loop::EventLoopProxy;
use wry::WebView;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserExtensionInfo {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub note: String,
    /// Localized manifest description ("" when the manifest has none).
    #[serde(default)]
    pub description: String,
    /// Toolbar icon as a `data:` URI ("" when no icon file is usable;
    /// the UI falls back to a letter tile).
    #[serde(default)]
    pub icon_data_uri: String,
    /// Action popup page relative to the extension root ("" = none).
    #[serde(default)]
    pub popup_path: String,
    /// Options page relative to the extension root ("" = none).
    #[serde(default)]
    pub options_page: String,
    /// Side panel page (`side_panel.default_path`) relative to the
    /// extension root ("" = none). The only UI surface of
    /// side-panel-only extensions such as Muse from Meta.
    #[serde(default)]
    pub side_panel_path: String,
    /// Pinned to the toolbar. Not known by the platform layer; merged
    /// from profile settings in main.rs before the list reaches the UI.
    #[serde(default)]
    pub pinned: bool,
}

/// Fills the UI detail fields of `info` (description, icon, popup,
/// options) from the extension's on-disk folder. Missing or unparsable
/// manifests leave the fields empty rather than failing the listing.
pub fn enrich_extension_info(info: &mut BrowserExtensionInfo, ext_dir: &Path) {
    let details = crate::extensions::extension_ui_details(ext_dir, &info.id);
    info.description = details.description;
    info.icon_data_uri = details.icon_data_uri;
    info.popup_path = details.popup_path;
    info.options_page = details.options_page;
    info.side_panel_path = details.side_panel_path;
    // Backfill the version from the manifest when the platform API did
    // not report one (WebView2's extension object has no version).
    if info.version.is_empty()
        && let Ok(manifest) = crate::extensions::parse_manifest(ext_dir, &info.id)
    {
        info.version = manifest.version;
    }
}

#[derive(Debug, Clone)]
pub struct SharedBlockerState {
    pub adblock_enabled: bool,
    pub block_popups: bool,
    pub cosmetic_filtering: bool,
    pub whitelisted_domains: HashSet<String>,
    pub custom_block_rules: Vec<String>,
    pub tab_urls: std::collections::HashMap<u64, String>,
    pub saved_credentials: Vec<(String, String, String)>,
}

/// True for popups that belong to an OAuth / SSO flow. These must be opened as
/// real popup windows (with `window.opener` preserved) instead of being turned
/// into tabs, or the provider can never hand the token back to the opener.
pub fn is_auth_popup_url(url: &str) -> bool {
    let Ok(u) = url::Url::parse(url) else {
        return false;
    };
    let host = u.host_str().unwrap_or("").to_ascii_lowercase();
    let path = u.path().to_ascii_lowercase();
    let known_host = matches!(
        host.as_str(),
        "accounts.google.com"
            | "accounts.youtube.com"
            | "login.microsoftonline.com"
            | "login.live.com"
            | "appleid.apple.com"
            | "id.twitch.tv"
    ) || (host == "github.com" && path.starts_with("/login/oauth"))
        || (host.ends_with("facebook.com") && path.contains("/oauth"))
        || (host == "discord.com" && path.starts_with("/oauth"))
        || (host == "twitter.com" && path.contains("/oauth"))
        || host == "api.twitter.com"
        || (host == "twitch.tv" && path.contains("/oauth"));
    known_host
        || path.contains("/oauth")
        || path.contains("/gsi/")
        || path.contains("/sso/")
}

pub fn install_tab_hooks(
    webview: &WebView,
    tab_id: u64,
    shared: Arc<RwLock<SharedBlockerState>>,
    proxy: EventLoopProxy<UserEvent>,
) {
    #[cfg(target_os = "windows")]
    windows::install_tab_hooks(webview, tab_id, shared, proxy);

    #[cfg(target_os = "linux")]
    linux::install_tab_hooks(webview, tab_id, shared, proxy);

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = (webview, tab_id, shared, proxy);
    }
}

pub fn set_zoom(webview: &WebView, zoom: f64) {
    #[cfg(target_os = "windows")]
    windows::set_zoom(webview, zoom);

    #[cfg(not(target_os = "windows"))]
    {
        let _ = webview.zoom(zoom);
    }
}

pub fn set_webview_color_scheme(webview: &WebView, mode: &str) {
    #[cfg(target_os = "windows")]
    windows::set_webview_color_scheme(webview, mode);

    #[cfg(target_os = "linux")]
    linux::set_webview_color_scheme(webview, mode);

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = (webview, mode);
    }
}

pub fn bring_to_front(webview: &WebView) {
    #[cfg(target_os = "windows")]
    windows::bring_to_front(webview);

    #[cfg(target_os = "linux")]
    linux::bring_to_front(webview);

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = webview;
    }
}

pub fn is_window_focused(window: &tao::window::Window) -> bool {
    #[cfg(target_os = "windows")]
    {
        windows::is_window_focused(window)
    }

    #[cfg(not(target_os = "windows"))]
    {
        window.is_visible() && window.is_focused()
    }
}

pub fn refresh_adblock(webview: &WebView, shared: &Arc<RwLock<SharedBlockerState>>) {
    #[cfg(target_os = "windows")]
    windows::refresh_adblock(webview, shared);

    #[cfg(target_os = "linux")]
    linux::refresh_adblock(webview, shared);

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = (webview, shared);
    }
}

/// Where the imported WireGuard config lives (contains a private key, so it
/// is written owner-only on Unix and kept inside the profile storage dir).
pub fn vpn_config_path() -> PathBuf {
    crate::state::BrowserData::app_storage_dir().join(format!("{}.conf", crate::vpn::TUNNEL_NAME))
}

#[cfg(unix)]
fn write_private_file(path: &Path, contents: &str) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    f.write_all(contents.as_bytes())
}

#[cfg(not(unix))]
fn write_private_file(path: &Path, contents: &str) -> std::io::Result<()> {
    std::fs::write(path, contents)
}

/// Connects/disconnects the system WireGuard tunnel from the pasted config.
/// Returns a user-facing status message. Blocking (may prompt for elevation),
/// so callers should run it off the event-loop thread.
pub fn set_vpn(enabled: bool, config: &str) -> Result<String, String> {
    let path = vpn_config_path();
    if enabled {
        crate::vpn::validate_wireguard_config(config)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Cannot create VPN config folder: {e}"))?;
        }
        write_private_file(&path, config)
            .map_err(|e| format!("Cannot write VPN config: {e}"))?;
    }
    apply_vpn(enabled, &path)
}

fn apply_vpn(enabled: bool, conf_path: &Path) -> Result<String, String> {
    #[cfg(target_os = "windows")]
    {
        return windows::apply_vpn(enabled, conf_path);
    }
    #[cfg(target_os = "linux")]
    {
        return linux::apply_vpn(enabled, conf_path);
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = (enabled, conf_path);
        Err("WireGuard tunnels are supported on Windows and Linux in GridCade; \
             use your OS VPN settings on this platform."
            .to_string())
    }
}

pub fn window_logical_size(window: &tao::window::Window) -> (f64, f64) {
    #[cfg(target_os = "linux")]
    {
        linux::window_logical_size(window)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let scale = window.scale_factor();
        let phys = window.inner_size();
        (
            (phys.width as f64 / scale).max(320.0),
            (phys.height as f64 / scale).max(240.0),
        )
    }
}

pub fn sync_chrome_overlay_size(
    chrome: &WebView,
    width: f64,
    height: f64,
    chrome_h: u32,
    dropdown_rect: Option<(f64, f64, f64, f64)>,
) {
    #[cfg(target_os = "linux")]
    linux::sync_chrome_overlay_size(chrome, width, height, chrome_h, dropdown_rect);

    #[cfg(not(target_os = "linux"))]
    {
        let _ = (chrome, width, height, chrome_h, dropdown_rect);
    }
}

pub fn set_chrome_overlay_visible(chrome: &WebView, visible: bool) {
    #[cfg(target_os = "linux")]
    linux::set_chrome_overlay_visible(chrome, visible);

    #[cfg(not(target_os = "linux"))]
    {
        let _ = chrome.set_visible(visible);
    }
}

pub fn update_split_divider(visible: bool, x: f64, y: f64, h: f64, win_w: f64) {
    #[cfg(target_os = "linux")]
    linux::update_split_divider(visible, x, y, h, win_w);

    #[cfg(not(target_os = "linux"))]
    {
        let _ = (visible, x, y, h, win_w);
    }
}

pub fn prefetch_dns(webview: &WebView, host: &str) {
    #[cfg(target_os = "linux")]
    linux::prefetch_dns(webview, host);

    #[cfg(not(target_os = "linux"))]
    {
        let _ = (webview, host);
    }
}

pub fn cancel_download(id: &str) {
    #[cfg(target_os = "windows")]
    windows::cancel_download(id);

    #[cfg(target_os = "linux")]
    linux::cancel_download(id);

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = id;
    }
}

pub fn pause_download(id: &str) {
    #[cfg(target_os = "windows")]
    windows::pause_download(id);

    #[cfg(not(target_os = "windows"))]
    {
        let _ = id;
    }
}

pub fn resume_download(id: &str) {
    #[cfg(target_os = "windows")]
    windows::resume_download(id);

    #[cfg(not(target_os = "windows"))]
    {
        let _ = id;
    }
}

pub fn open_download_file(path: &str) {
    #[cfg(target_os = "windows")]
    windows::open_download_file(path);

    #[cfg(target_os = "linux")]
    linux::open_download_file(path);

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = path;
    }
}

pub fn show_in_folder(path: &str) {
    #[cfg(target_os = "windows")]
    windows::show_in_folder(path);

    #[cfg(target_os = "linux")]
    linux::show_in_folder(path);

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = path;
    }
}

pub fn extensions_supported() -> bool {
    cfg!(any(target_os = "windows", target_os = "linux"))
}

#[cfg(target_os = "linux")]
pub fn extensions_dir_path() -> std::path::PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("PacBrowse")
        .join("extensions")
}

pub fn sync_extensions_folder(webview: &WebView, dir: &Path, proxy: EventLoopProxy<UserEvent>) {
    #[cfg(target_os = "windows")]
    windows::sync_extensions_folder(webview, dir, proxy);

    #[cfg(target_os = "linux")]
    linux::sync_extensions_folder(webview, dir, proxy);

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = (webview, dir, proxy);
    }
}

pub fn list_extensions(webview: &WebView, proxy: EventLoopProxy<UserEvent>) {
    #[cfg(target_os = "windows")]
    windows::list_extensions(webview, proxy);

    #[cfg(target_os = "linux")]
    linux::list_extensions(webview, proxy);

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = webview;
        let _ = proxy.send_event(UserEvent::ExtensionsUpdated(Vec::new()));
    }
}

pub fn add_extension(
    webview: &WebView,
    folder: &Path,
    extensions_dir: &Path,
    proxy: EventLoopProxy<UserEvent>,
) {
    #[cfg(target_os = "windows")]
    windows::add_extension(webview, folder, extensions_dir, proxy);

    #[cfg(target_os = "linux")]
    linux::add_extension(webview, folder, extensions_dir, proxy);

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = (webview, folder, extensions_dir);
        let _ = proxy.send_event(UserEvent::ExtensionStatus {
            ok: false,
            message: "Extensions are only supported on Windows and Linux.".to_string(),
        });
    }
}

pub fn register_unpacked_extension(
    webview: &WebView,
    id: &str,
    unpacked_dir: &Path,
    info: &crate::extensions::ExtensionManifestInfo,
    proxy: EventLoopProxy<UserEvent>,
) {
    #[cfg(target_os = "windows")]
    windows::register_unpacked_extension(webview, id, unpacked_dir, info, proxy);

    #[cfg(target_os = "linux")]
    linux::register_unpacked_extension(webview, id, unpacked_dir, info, proxy);

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = (webview, id, unpacked_dir, info, proxy);
    }
}

pub fn set_extension_enabled(
    webview: &WebView,
    id: &str,
    enabled: bool,
    proxy: EventLoopProxy<UserEvent>,
) {
    #[cfg(target_os = "windows")]
    windows::set_extension_enabled(webview, id, enabled, proxy);

    #[cfg(target_os = "linux")]
    linux::set_extension_enabled(webview, id, enabled, proxy);

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = (webview, id, enabled, proxy);
    }
}

pub fn remove_extension(webview: &WebView, id: &str, proxy: EventLoopProxy<UserEvent>) {
    #[cfg(target_os = "windows")]
    windows::remove_extension(webview, id, proxy);

    #[cfg(target_os = "linux")]
    linux::remove_extension(webview, id, proxy);

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = (webview, id, proxy);
    }
}

pub fn refresh_extensions(webview: &WebView) {
    #[cfg(target_os = "linux")]
    linux::refresh_extensions(webview);

    #[cfg(not(target_os = "linux"))]
    {
        let _ = webview;
    }
}
