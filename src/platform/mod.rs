#[cfg(target_os = "windows")]
pub mod windows;
#[cfg(target_os = "linux")]
pub mod linux;

use crate::events::UserEvent;
use std::collections::HashSet;
use std::sync::{Arc, RwLock};
use tao::event_loop::EventLoopProxy;
use wry::WebView;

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

pub fn refresh_adblock(webview: &WebView, shared: &Arc<RwLock<SharedBlockerState>>) {
    #[cfg(target_os = "linux")]
    linux::refresh_adblock(webview, shared);

    #[cfg(not(target_os = "linux"))]
    {
        let _ = (webview, shared);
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

pub fn sync_chrome_overlay_size(chrome: &WebView, width: f64, height: f64) {
    #[cfg(target_os = "linux")]
    linux::sync_chrome_overlay_size(chrome, width, height);

    #[cfg(not(target_os = "linux"))]
    {
        let _ = (chrome, width, height);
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
