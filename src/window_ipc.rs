use crate::events::UserEvent;
use crate::state::BrowserData;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tao::event_loop::EventLoopProxy;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowInfo {
    pub pid: u32,
    pub port: u16,
    pub title: String,
    pub tab_count: usize,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum WindowCmd {
    AdoptTabs { urls: Vec<String> },
    RefreshWindows,
}

fn windows_dir() -> PathBuf {
    let dir = BrowserData::app_storage_dir().join("windows");
    let _ = fs::create_dir_all(&dir);
    dir
}

fn descriptor_path(pid: u32) -> PathBuf {
    windows_dir().join(format!("{pid}.json"))
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn start_listener(proxy: EventLoopProxy<UserEvent>) -> Option<u16> {
    let listener = TcpListener::bind("127.0.0.1:0").ok()?;
    let port = listener.local_addr().ok()?.port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            if reader.read_line(&mut line).is_ok()
                && let Ok(cmd) = serde_json::from_str::<WindowCmd>(line.trim())
            {
                match cmd {
                    WindowCmd::AdoptTabs { urls } => {
                        for url in urls {
                            let _ = proxy.send_event(UserEvent::OpenNewTab { url });
                        }
                        let _ = proxy.send_event(UserEvent::FocusWindow);
                    }
                    WindowCmd::RefreshWindows => {
                        let list = list_other_windows();
                        let _ = proxy.send_event(UserEvent::OtherWindows(list));
                    }
                }
            }
        }
    });
    Some(port)
}

pub fn publish_self(port: u16, title: &str, tab_count: usize) {
    let pid = std::process::id();
    let info = WindowInfo {
        pid,
        port,
        title: title.to_string(),
        tab_count,
        updated_at: now_secs(),
    };
    if let Ok(json) = serde_json::to_string(&info) {
        let _ = fs::write(descriptor_path(pid), json);
    }
}

pub fn broadcast_refresh_windows() {
    let my_pid = std::process::id();
    let Ok(entries) = fs::read_dir(windows_dir()) else {
        return;
    };
    let Ok(payload) = serde_json::to_string(&WindowCmd::RefreshWindows) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(info) = serde_json::from_str::<WindowInfo>(&raw) else {
            continue;
        };
        if info.pid == my_pid {
            continue;
        }
        let addr = format!("127.0.0.1:{}", info.port);
        if let Ok(addr_parsed) = addr.parse()
            && let Ok(mut stream) =
                TcpStream::connect_timeout(&addr_parsed, Duration::from_millis(50))
        {
            let _ = writeln!(stream, "{payload}");
        }
    }
}

pub fn cleanup_self() {
    let _ = fs::remove_file(descriptor_path(std::process::id()));
    broadcast_refresh_windows();
}

pub fn list_other_windows() -> Vec<WindowInfo> {
    let my_pid = std::process::id();
    let Ok(entries) = fs::read_dir(windows_dir()) else {
        return Vec::new();
    };
    let mut others = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(info) = serde_json::from_str::<WindowInfo>(&raw) else {
            let _ = fs::remove_file(&path);
            continue;
        };
        if info.pid == my_pid {
            continue;
        }
        // Probe loopback port briefly to prune dead/crashed windows automatically
        let addr = format!("127.0.0.1:{}", info.port);
        if let Ok(addr_parsed) = addr.parse() {
            if TcpStream::connect_timeout(&addr_parsed, Duration::from_millis(80)).is_ok() {
                others.push(info);
            } else {
                let _ = fs::remove_file(&path);
            }
        }
    }
    others.sort_by_key(|w| std::cmp::Reverse(w.updated_at));
    others
}

pub fn send_tabs_to_window(target_pid: u32, urls: Vec<String>) -> Result<(), String> {
    let raw = fs::read_to_string(descriptor_path(target_pid))
        .map_err(|_| "Target window is no longer open".to_string())?;
    let info: WindowInfo =
        serde_json::from_str(&raw).map_err(|_| "Invalid target window descriptor".to_string())?;
    let addr = format!("127.0.0.1:{}", info.port);
    let addr_parsed: std::net::SocketAddr = addr.parse().map_err(|e| format!("{e}"))?;
    let mut stream = TcpStream::connect_timeout(&addr_parsed, Duration::from_millis(300))
        .map_err(|_| "Could not connect to target window".to_string())?;
    let payload = serde_json::to_string(&WindowCmd::AdoptTabs { urls }).map_err(|e| format!("{e}"))?;
    writeln!(stream, "{payload}").map_err(|e| format!("{e}"))?;
    Ok(())
}
