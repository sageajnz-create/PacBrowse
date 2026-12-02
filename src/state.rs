use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bookmark {
    pub id: String,
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub folder: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: String,
    pub title: String,
    pub url: String,
    pub visited_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadEntry {
    pub id: String,
    pub filename: String,
    pub url: String,
    pub path: String,
    pub status: String,
    pub started_at: DateTime<Utc>,
    #[serde(default)]
    pub bytes_received: u64,
    #[serde(default)]
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub adblock_enabled: bool,
    pub show_bookmarks_bar: bool,
    pub search_engine: String,
    pub homepage: String,
    pub theme_accent: String,
    pub theme_mode: String,
    pub crt_enabled: bool,
    pub work_mode: bool,
    pub block_popups: bool,
    pub cosmetic_filtering: bool,
    pub leaderboard_endpoint: String,
    pub whitelisted_domains: HashSet<String>,
    pub custom_block_rules: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            adblock_enabled: true,
            show_bookmarks_bar: true,
            search_engine: "google".to_string(),
            homepage: "pacbrowse://newtab".to_string(),
            theme_accent: "arcade".to_string(),
            theme_mode: "dark".to_string(),
            crt_enabled: true,
            work_mode: false,
            block_popups: true,
            cosmetic_filtering: true,
            leaderboard_endpoint: "https://pacbrowse-leaderboard.pacbrowselb.workers.dev".to_string(),
            whitelisted_domains: HashSet::new(),
            custom_block_rules: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeaderboardEntry {
    pub score: u32,
    pub level: u32,
    pub achieved_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PacStyle {
    pub color: String,
    pub hat: String,
    pub trail: String,
}

impl Default for PacStyle {
    fn default() -> Self {
        Self {
            color: "#ffd700".to_string(),
            hat: "none".to_string(),
            trail: "classic".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PacManStats {
    pub player_id: String,
    pub username: Option<String>,
    pub high_score: u32,
    pub games_played: u32,
    pub best_level: u32,
    pub leaderboard: Vec<LeaderboardEntry>,
    pub pac_style: PacStyle,
}

fn generate_player_id() -> String {
    let nanos = Utc::now().timestamp_nanos_opt().unwrap_or(0);
    format!("pb-{:x}", nanos)
}

impl Default for PacManStats {
    fn default() -> Self {
        Self {
            player_id: generate_player_id(),
            username: None,
            high_score: 0,
            games_played: 0,
            best_level: 1,
            leaderboard: Vec::new(),
            pac_style: PacStyle::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PacBrowseSave {
    pub version: u32,
    pub exported_at: DateTime<Utc>,
    pub pacman: PacManStats,
    #[serde(default)]
    pub bookmarks: Vec<Bookmark>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BrowserData {
    pub settings: Settings,
    pub bookmarks: Vec<Bookmark>,
    pub history: Vec<HistoryEntry>,
    pub downloads: Vec<DownloadEntry>,
    pub pacman: PacManStats,
    pub total_ads_blocked: u64,
}

impl BrowserData {
    pub fn app_storage_dir() -> PathBuf {
        if let Ok(exe) = std::env::current_exe()
            && let Some(exe_dir) = exe.parent()
        {
            let candidate_root = if exe_dir.ends_with("debug") || exe_dir.ends_with("release") {
                exe_dir
                    .parent()
                    .and_then(|p| p.parent())
                    .map(|p| p.to_path_buf())
                    .unwrap_or_else(|| exe_dir.to_path_buf())
            } else {
                exe_dir.to_path_buf()
            };
            let dir = candidate_root.join("profiles");
            if fs::create_dir_all(&dir).is_ok() {
                return dir;
            }
        }
        dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("PacBrowse")
    }

    pub fn data_file_path() -> PathBuf {
        Self::app_storage_dir().join("browser_data.json")
    }

    pub fn saves_dir_path() -> PathBuf {
        let dir = Self::app_storage_dir().join("saves");
        let _ = fs::create_dir_all(&dir);
        dir
    }

    pub fn save_file_name(&self) -> String {
        let raw = self.pacman.username.as_deref().unwrap_or("Player").trim();
        let clean: String = raw
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-' || *c == ' ')
            .collect();
        let name = if clean.trim().is_empty() { "Player" } else { clean.trim() };
        format!("{name}.pacbrowse")
    }

    pub fn load() -> Self {
        let path = Self::data_file_path();
        if let Ok(raw) = fs::read_to_string(&path)
            && let Ok(mut data) = serde_json::from_str::<BrowserData>(raw.trim_start_matches('\u{feff}'))
        {
            // Clean up previously auto-seeded default bookmarks if present
            let seeded = ["bm-google", "bm-youtube", "bm-github", "bm-wiki"];
            let had_seeded = data.bookmarks.iter().any(|b| seeded.contains(&b.id.as_str()));
            if had_seeded {
                data.bookmarks.retain(|b| !seeded.contains(&b.id.as_str()));
                data.save();
            }
            if data.pacman.player_id.trim().is_empty() {
                data.pacman.player_id = generate_player_id();
                data.save();
            }
            if data.settings.leaderboard_endpoint.trim().is_empty() {
                data.settings.leaderboard_endpoint =
                    "https://pacbrowse-leaderboard.pacbrowselb.workers.dev".to_string();
                data.save();
            }
            let mut normalized_dl = false;
            for dl in &mut data.downloads {
                if dl.status == "In Progress" || dl.status == "Started" || dl.status == "Paused" {
                    dl.status = "Interrupted".to_string();
                    normalized_dl = true;
                }
            }
            if normalized_dl {
                data.save();
            }
            return data;
        }
        let mut default = Self::default();
        if !cfg!(test)
            && !path.exists()
            && let Some(raw_save) = Self::find_latest_backup_save()
        {
            let _ = default.import_save_json(&raw_save);
            return default;
        }
        default.save();
        default
    }

    fn find_latest_backup_save() -> Option<String> {
        let dir = Self::saves_dir_path();
        let entries = fs::read_dir(dir).ok()?;
        let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("pacbrowse")
                && let Ok(meta) = entry.metadata()
                && let Ok(mtime) = meta.modified()
            {
                if best.as_ref().is_none_or(|(bt, _)| mtime > *bt) {
                    best = Some((mtime, p));
                }
            }
        }
        best.and_then(|(_, p)| fs::read_to_string(p).ok())
    }

    pub fn auto_backup_claimed_profile(&self) {
        if cfg!(test) {
            return;
        }
        let has_claimed = self
            .pacman
            .username
            .as_deref()
            .is_some_and(|u| !u.trim().is_empty());
        if !has_claimed {
            return;
        }
        let backup_path = Self::saves_dir_path().join(self.save_file_name());
        let _ = fs::write(backup_path, self.export_save_json());
    }

    pub fn save(&self) {
        if cfg!(test) {
            return;
        }
        let path = Self::data_file_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(&path, json);
        }
        self.auto_backup_claimed_profile();
    }

    pub fn save_debounced(&self) {
        if cfg!(test) {
            return;
        }
        use std::sync::{Arc, Condvar, Mutex, OnceLock};
        struct SaveSlot {
            pending: Mutex<Option<BrowserData>>,
            cv: Condvar,
        }
        static SAVER: OnceLock<Arc<SaveSlot>> = OnceLock::new();
        let slot = SAVER.get_or_init(|| {
            let s = Arc::new(SaveSlot {
                pending: Mutex::new(None),
                cv: Condvar::new(),
            });
            let worker = s.clone();
            std::thread::spawn(move || {
                loop {
                    let mut guard = worker.pending.lock().unwrap();
                    while guard.is_none() {
                        guard = worker.cv.wait(guard).unwrap();
                    }
                    drop(guard);
                    // Coalesce burst updates (e.g. AdBlocked, rapid URL redirects) off the UI thread
                    std::thread::sleep(std::time::Duration::from_millis(800));
                    let snap = worker.pending.lock().unwrap().take();
                    if let Some(data) = snap {
                        data.save();
                    }
                }
            });
            s
        });
        if let Ok(mut g) = slot.pending.lock() {
            *g = Some(self.clone());
            slot.cv.notify_one();
        }
    }

    pub fn add_history(&mut self, title: String, url: String) {
        if url.starts_with("pacbrowse://") || url.starts_with("about:") || url.is_empty() {
            return;
        }
        // Avoid duplicate consecutive entries
        if let Some(first) = self.history.first() {
            if first.url == url {
                return;
            }
        }
        let clean_title = if title.trim().is_empty() {
            url.clone()
        } else {
            title
        };
        self.history.insert(
            0,
            HistoryEntry {
                id: format!("h-{}", Utc::now().timestamp_millis()),
                title: clean_title,
                url,
                visited_at: Utc::now(),
            },
        );
        if self.history.len() > 2000 {
            self.history.truncate(2000);
        }
        self.save();
    }

    pub fn export_save_json(&self) -> String {
        let save = PacBrowseSave {
            version: 1,
            exported_at: Utc::now(),
            pacman: self.pacman.clone(),
            bookmarks: self.bookmarks.clone(),
        };
        serde_json::to_string_pretty(&save).unwrap_or_else(|_| "{}".to_string())
    }

    pub fn import_save_json(&mut self, raw: &str) -> Result<(), String> {
        let clean = raw.trim_start_matches('\u{feff}').trim();
        let save: PacBrowseSave =
            serde_json::from_str(clean).map_err(|e| format!("Invalid save file: {e}"))?;
        if save.pacman.player_id.trim().is_empty() {
            return Err("Save file is missing a valid player_id".to_string());
        }
        self.pacman = save.pacman;
        if !save.bookmarks.is_empty() {
            for bm in save.bookmarks {
                if !self.bookmarks.iter().any(|existing| existing.url == bm.url) {
                    self.bookmarks.push(bm);
                }
            }
        }
        self.save();
        Ok(())
    }

    pub fn is_bookmarked(&self, url: &str) -> bool {
        self.bookmarks.iter().any(|b| b.url == url)
    }

    pub fn toggle_bookmark(&mut self, title: String, url: String) -> bool {
        if let Some(pos) = self.bookmarks.iter().position(|b| b.url == url) {
            self.bookmarks.remove(pos);
            self.save();
            false
        } else {
            let clean_title = if title.trim().is_empty() {
                url.clone()
            } else {
                title
            };
            self.bookmarks.push(Bookmark {
                id: format!("bm-{}", Utc::now().timestamp_millis()),
                title: clean_title,
                url,
                folder: None,
                created_at: Utc::now(),
            });
            self.save();
            true
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct DetectedBrowser {
    pub id: String,
    pub name: String,
    pub count: usize,
    #[serde(skip_serializing)]
    pub path: PathBuf,
}

fn collect_chromium_bookmarks(node: &serde_json::Value, out: &mut Vec<(String, String)>) {
    if let Some(t) = node.get("type").and_then(|v| v.as_str())
        && t == "url"
        && let Some(url) = node.get("url").and_then(|v| v.as_str())
    {
        let title = node
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or(url)
            .to_string();
        if url.starts_with("http://") || url.starts_with("https://") {
            out.push((title, url.to_string()));
        }
    }
    if let Some(children) = node.get("children").and_then(|v| v.as_array()) {
        for c in children {
            collect_chromium_bookmarks(c, out);
        }
    }
}

pub fn read_chromium_bookmarks(path: &Path) -> Vec<(String, String)> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(raw.trim_start_matches('\u{feff}')) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(roots) = val.get("roots").and_then(|v| v.as_object()) {
        for (_k, root_node) in roots {
            collect_chromium_bookmarks(root_node, &mut out);
        }
    }
    out
}

fn friendly_browser_name(path: &Path) -> (String, String) {
    let full = path.to_string_lossy();
    let lower = full.to_ascii_lowercase().replace('\\', "/");
    let profile_tag = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .filter(|p| *p != "Default" && *p != "Opera Stable" && *p != "Opera GX Stable")
        .map(|p| format!(" ({p})"))
        .unwrap_or_default();

    let (id_base, label) = if lower.contains("/perplexity/comet/") {
        ("comet", "Comet")
    } else if lower.contains("/google/chrome/") || lower.contains("/google-chrome/") || lower.contains("/com.google.chrome/") {
        ("chrome", "Google Chrome")
    } else if lower.contains("/microsoft/edge/") || lower.contains("/microsoft-edge/") || lower.contains("/com.microsoft.edge/") {
        ("edge", "Microsoft Edge")
    } else if lower.contains("/bravesoftware/brave-browser/") || lower.contains("/com.brave.browser/") {
        ("brave", "Brave")
    } else if lower.contains("/opera gx stable/") {
        ("operagx", "Opera GX")
    } else if lower.contains("/opera stable/") || lower.contains("/opera/") {
        ("opera", "Opera")
    } else if lower.contains("/vivaldi/") || lower.contains("/com.vivaldi.vivaldi/") {
        ("vivaldi", "Vivaldi")
    } else if lower.contains("/arc/") {
        ("arc", "Arc")
    } else if lower.contains("/chromium/") || lower.contains("/org.chromium.chromium/") {
        ("chromium", "Chromium")
    } else {
        let fallback = path
            .parent()
            .and_then(|p| p.parent())
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("Browser");
        return (
            format!("other-{}", fallback.to_ascii_lowercase()),
            format!("{fallback}{profile_tag}"),
        );
    };
    (format!("{id_base}{profile_tag}"), format!("{label}{profile_tag}"))
}

fn scan_for_bookmarks(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > 4 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        let p = entry.path();
        if ft.is_file() && name_str == "Bookmarks" {
            out.push(p);
            continue;
        }
        if !ft.is_dir() {
            continue;
        }
        if matches!(
            name_str.as_ref(),
            "Temp"
                | "Packages"
                | "CrashDumps"
                | "Crashpad"
                | "Programs"
                | "D3DSCache"
                | "CEF"
                | "pip"
                | "npm-cache"
                | "Cache"
                | "Code Cache"
                | "GPUCache"
                | "DawnCache"
                | "GrShaderCache"
                | "ShaderCache"
                | "Extensions"
                | "Service Worker"
                | "IndexedDB"
                | "Local Storage"
                | "Session Storage"
                | "blob_storage"
                | "Application Data"
                | "node_modules"
                | ".git"
        ) {
            continue;
        }
        if depth == 0 && name_str == "Microsoft" {
            let edge = p.join("Edge");
            if edge.is_dir() {
                scan_for_bookmarks(&edge, depth + 1, out);
            }
            continue;
        }
        scan_for_bookmarks(&p, depth + 1, out);
    }
}

pub fn detect_installed_browsers() -> Vec<DetectedBrowser> {
    let mut bookmark_files = Vec::new();
    if let Some(local) = dirs::data_local_dir() {
        scan_for_bookmarks(&local, 0, &mut bookmark_files);
    }
    if let Some(roaming) = dirs::data_dir() {
        scan_for_bookmarks(&roaming, 0, &mut bookmark_files);
    }
    #[cfg(target_os = "linux")]
    if let Some(home) = dirs::home_dir() {
        let flatpak = home.join(".var/app");
        if flatpak.is_dir() {
            scan_for_bookmarks(&flatpak, 0, &mut bookmark_files);
        }
    }

    let mut seen_paths = HashSet::new();
    let mut results = Vec::new();
    for path in bookmark_files {
        if !seen_paths.insert(path.clone()) {
            continue;
        }
        let count = read_chromium_bookmarks(&path).len();
        let (id, name) = friendly_browser_name(&path);
        results.push(DetectedBrowser {
            id,
            name,
            count,
            path,
        });
    }
    results.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    results
}

/// Resolves user input from the omnibox or search bar into a navigable URL.
pub fn resolve_omnibox_input(raw: &str, search_engine: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "pacbrowse://newtab".to_string();
    }
    if trimmed.starts_with("pacbrowse://")
        || trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("file://")
        || trimmed.starts_with("about:")
    {
        return trimmed.to_string();
    }

    // Check if it looks like a domain or localhost:port
    let has_spaces = trimmed.contains(' ');
    let looks_like_host = !has_spaces
        && (trimmed.starts_with("localhost")
            || trimmed.starts_with("127.0.0.1")
            || (trimmed.contains('.')
                && !trimmed.starts_with('.')
                && !trimmed.ends_with('.')
                && trimmed
                    .split('.')
                    .last()
                    .map(|tld| tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphanumeric() || c == ':' || c == '/'))
                    .unwrap_or(false)));

    if looks_like_host {
        return format!("https://{trimmed}");
    }

    let encoded: String = url::form_urlencoded::byte_serialize(trimmed.as_bytes()).collect();
    match search_engine {
        "duckduckgo" => format!("https://duckduckgo.com/?q={encoded}"),
        "bing" => format!("https://www.bing.com/search?q={encoded}"),
        "brave" => format!("https://search.brave.com/search?q={encoded}"),
        _ => format!("https://www.google.com/search?q={encoded}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resolve_omnibox_input() {
        assert_eq!(resolve_omnibox_input("", "google"), "pacbrowse://newtab");
        assert_eq!(
            resolve_omnibox_input("example.com", "google"),
            "https://example.com"
        );
        assert_eq!(
            resolve_omnibox_input("https://rust-lang.org", "google"),
            "https://rust-lang.org"
        );
        assert_eq!(
            resolve_omnibox_input("pacman arcade", "google"),
            "https://www.google.com/search?q=pacman+arcade"
        );
        assert_eq!(
            resolve_omnibox_input("localhost:8080", "google"),
            "https://localhost:8080"
        );
    }

    #[test]
    fn test_export_and_import_save() {
        let mut d1 = BrowserData::default();
        d1.pacman.username = Some("PacKing".to_string());
        d1.pacman.high_score = 4200;
        d1.pacman.best_level = 5;
        let json = d1.export_save_json();

        let mut d2 = BrowserData::default();
        assert!(d2.import_save_json(&json).is_ok());
        assert_eq!(d2.pacman.username.as_deref(), Some("PacKing"));
        assert_eq!(d2.pacman.high_score, 4200);
        assert_eq!(d2.pacman.best_level, 5);
        assert_eq!(d2.pacman.player_id, d1.pacman.player_id);
    }

    #[test]
    fn test_detect_installed_browsers_does_not_hang() {
        let start = std::time::Instant::now();
        let browsers = detect_installed_browsers();
        assert!(start.elapsed().as_secs_f32() < 5.0);
        let _ = browsers.len();
    }
}
