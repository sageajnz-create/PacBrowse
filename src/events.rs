#[derive(Debug, Clone)]
pub enum UserEvent {
    ChromeIpc(String),
    PageIpc(String),
    PageTitleChanged { tab_id: u64, title: String },
    PageUrlChanged { tab_id: u64, url: String },
    AdBlocked { tab_id: u64 },
    NavigationOffline { tab_id: u64, failed_url: String },
    OpenNewTab { url: String },
    DownloadStarted { filename: String, url: String, path: String },
    UpdateStatus { ok: bool, message: String },
    ResizeSplit { ratio: f64 },
    FocusWindow,
    OtherWindows(Vec<crate::window_ipc::WindowInfo>),
}
