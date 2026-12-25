#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[path = "../credential_store.rs"]
#[allow(dead_code)]
mod credential_store;

#[path = "../default_browser.rs"]
#[allow(dead_code)]
mod default_browser;

#[path = "../state.rs"]
#[allow(dead_code)]
mod state;

use chrono::Utc;
use serde::Deserialize;
use state::{detect_installed_browsers, read_chromium_bookmarks};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use wry::WebViewBuilder;

const INSTALLER_HTML: &str = include_str!("../../assets/installer.html");
const ICON_PNG: &[u8] = include_bytes!("../../assets/icon.png");
#[cfg(target_os = "windows")]
const PACBROWSE_EXE: &[u8] = include_bytes!("../../target/release/pacbrowse.exe");
#[cfg(not(target_os = "windows"))]
const PACBROWSE_EXE: &[u8] = include_bytes!("../../target/release/pacbrowse");
const LEADERBOARD_ENDPOINT: &str = "https://pacbrowse-leaderboard.pacbrowselb.workers.dev";

#[cfg(target_os = "windows")]
const BIN_NAME: &str = "pacbrowse.exe";
#[cfg(not(target_os = "windows"))]
const BIN_NAME: &str = "pacbrowse";

#[derive(Debug, Clone)]
enum SetupEvent {
    Ipc(String),
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum SetupIpc {
    SetupReady,
    DragWindow,
    CloseWindow,
    BrowseDir,
    RunInstall {
        install_dir: String,
        create_desktop: bool,
        create_start_menu: bool,
        username: Option<String>,
        import_browsers: Vec<String>,
    },
    Finish {
        launch: bool,
        install_dir: String,
        #[serde(default)]
        set_default: bool,
    },
}

#[derive(serde::Serialize)]
struct BookmarkOut {
    id: String,
    title: String,
    url: String,
    created_at: chrono::DateTime<Utc>,
}

fn load_icon() -> Option<tao::window::Icon> {
    let img = image::load_from_memory(ICON_PNG).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    tao::window::Icon::from_rgba(img.into_raw(), w, h).ok()
}

fn generate_player_id() -> String {
    let nanos = Utc::now().timestamp_nanos_opt().unwrap_or(0);
    format!("pb-{:x}", nanos)
}

fn create_shortcut(target_exe: &Path, link_path: &Path) {
    if let Some(parent) = link_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let ps = format!(
        "$s=(New-Object -COM WScript.Shell).CreateShortcut('{}');$s.TargetPath='{}';$s.WorkingDirectory='{}';$s.IconLocation='{},0';$s.Save()",
        link_path.display().to_string().replace('\'', "''"),
        target_exe.display().to_string().replace('\'', "''"),
        target_exe.parent().unwrap_or(Path::new(".")).display().to_string().replace('\'', "''"),
        target_exe.display().to_string().replace('\'', "''"),
    );
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let _ = Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
}

fn main() {
    let event_loop = EventLoopBuilder::<SetupEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let mut wb = WindowBuilder::new()
        .with_title("GridCade Setup")
        .with_inner_size(LogicalSize::new(560.0, 480.0))
        .with_resizable(false)
        .with_decorations(false);
    if let Some(icon) = load_icon() {
        wb = wb.with_window_icon(Some(icon));
    }
    let window = wb.build(&event_loop).expect("Failed to build setup window");

    let proxy_ipc = proxy.clone();
    let builder = WebViewBuilder::new()
        .with_html(INSTALLER_HTML)
        .with_ipc_handler(move |req| {
            let _ = proxy_ipc.send_event(SetupEvent::Ipc(req.body().to_string()));
        });
    #[cfg(target_os = "linux")]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        let vbox = window.default_vbox().expect("Failed to get GTK vbox");
        builder.build_gtk(vbox)
    }
    .expect("Failed to build setup webview");
    #[cfg(not(target_os = "linux"))]
    let webview = builder.build(&window).expect("Failed to build setup webview");

    let default_dir = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("PacBrowse");
    let player_id = generate_player_id();
    let detected = detect_installed_browsers();

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => *control_flow = ControlFlow::Exit,
            Event::UserEvent(SetupEvent::Ipc(raw)) => {
                if let Ok(msg) = serde_json::from_str::<SetupIpc>(&raw) {
                    match msg {
                        SetupIpc::SetupReady => {
                            let payload = serde_json::json!({
                                "defaultDir": default_dir.display().to_string(),
                                "playerId": player_id,
                                "leaderboardEndpoint": LEADERBOARD_ENDPOINT,
                                "browsers": detected,
                            });
                            let js = format!("window.__onSetupInit && window.__onSetupInit({});", payload);
                            let _ = webview.evaluate_script(&js);
                        }
                        SetupIpc::DragWindow => {
                            let _ = window.drag_window();
                        }
                        SetupIpc::CloseWindow => {
                            *control_flow = ControlFlow::Exit;
                        }
                        SetupIpc::BrowseDir => {
                            if let Some(dir) = rfd::FileDialog::new()
                                .set_title("Choose GridCade Install Folder")
                                .set_directory(&default_dir)
                                .pick_folder()
                            {
                                let d_json = serde_json::to_string(&dir.display().to_string()).unwrap_or_default();
                                let js = format!("window.__onDirPicked && window.__onDirPicked({d_json});");
                                let _ = webview.evaluate_script(&js);
                            }
                        }
                        SetupIpc::RunInstall {
                            install_dir,
                            create_desktop,
                            create_start_menu,
                            username,
                            import_browsers,
                        } => {
                            let target_dir = if install_dir.trim().is_empty() {
                                default_dir.clone()
                            } else {
                                PathBuf::from(install_dir.trim())
                            };
                            let exe_path = target_dir.join(BIN_NAME);
                            let profiles_dir = target_dir.join("profiles");
                            let saves_dir = profiles_dir.join("saves");

                            let res: Result<usize, String> = (|| {
                                fs::create_dir_all(&saves_dir).map_err(|e| e.to_string())?;
                                fs::write(&exe_path, PACBROWSE_EXE).map_err(|e| e.to_string())?;
                                #[cfg(unix)]
                                {
                                    use std::os::unix::fs::PermissionsExt;
                                    let _ = fs::set_permissions(&exe_path, fs::Permissions::from_mode(0o755));
                                    let _ = fs::write(target_dir.join("icon.png"), ICON_PNG);
                                }

                                let mut seen_urls = HashSet::new();
                                let mut bookmarks = Vec::new();
                                let base_ts = Utc::now().timestamp_millis();
                                for b_id in &import_browsers {
                                    if let Some(b) = detected.iter().find(|d| &d.id == b_id) {
                                        for (title, url) in read_chromium_bookmarks(&b.path) {
                                            if seen_urls.insert(url.clone()) {
                                                let idx = bookmarks.len();
                                                bookmarks.push(BookmarkOut {
                                                    id: format!("bm-{}-{}", base_ts, idx),
                                                    title,
                                                    url,
                                                    created_at: Utc::now(),
                                                });
                                            }
                                        }
                                    }
                                }
                                let imported_count = bookmarks.len();
                                let clean_uname = username
                                    .map(|u| u.trim().to_string())
                                    .filter(|u| u.len() >= 2);

                                let pacman_obj = serde_json::json!({
                                    "player_id": player_id,
                                    "username": clean_uname,
                                    "high_score": 0,
                                    "games_played": 0,
                                    "best_level": 1,
                                    "leaderboard": [],
                                    "pac_style": { "color": "#ffd700", "hat": "none", "trail": "classic" }
                                });
                                let browser_data = serde_json::json!({
                                    "settings": {
                                        "adblock_enabled": true,
                                        "show_bookmarks_bar": true,
                                        "search_engine": "google",
                                        "homepage": "pacbrowse://newtab",
                                        "theme_accent": "arcade",
                                        "crt_enabled": true,
                                        "work_mode": false,
                                        "block_popups": true,
                                        "cosmetic_filtering": true,
                                        "leaderboard_endpoint": LEADERBOARD_ENDPOINT,
                                        "whitelisted_domains": [],
                                        "custom_block_rules": []
                                    },
                                    "bookmarks": bookmarks,
                                    "history": [],
                                    "downloads": [],
                                    "pacman": pacman_obj,
                                    "total_ads_blocked": 0
                                });
                                let data_json = serde_json::to_string_pretty(&browser_data)
                                    .map_err(|e| e.to_string())?;
                                fs::write(profiles_dir.join("browser_data.json"), data_json)
                                    .map_err(|e| e.to_string())?;

                                if let Some(ref uname) = clean_uname {
                                    let clean_file: String = uname
                                        .chars()
                                        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-' || *c == ' ')
                                        .collect();
                                    let fname = if clean_file.trim().is_empty() { "Player" } else { clean_file.trim() };
                                    let save_obj = serde_json::json!({
                                        "version": 1,
                                        "exported_at": Utc::now(),
                                        "pacman": pacman_obj,
                                        "bookmarks": bookmarks,
                                    });
                                    let save_json = serde_json::to_string_pretty(&save_obj)
                                        .map_err(|e| e.to_string())?;
                                    fs::write(saves_dir.join(format!("{fname}.pacbrowse")), save_json)
                                        .map_err(|e| e.to_string())?;
                                }

                                if create_desktop && let Some(desk) = dirs::desktop_dir() {
                                    #[cfg(target_os = "windows")]
                                    create_shortcut(&exe_path, &desk.join("GridCade.lnk"));
                                    #[cfg(not(target_os = "windows"))]
                                    {
                                        let desktop_entry = default_browser::format_linux_desktop_entry(
                                            &exe_path,
                                            &target_dir.join("icon.png"),
                                        );
                                        let p = desk.join("GridCade.desktop");
                                        let _ = fs::write(&p, &desktop_entry);
                                        #[cfg(unix)]
                                        {
                                            use std::os::unix::fs::PermissionsExt;
                                            let _ = fs::set_permissions(&p, fs::Permissions::from_mode(0o755));
                                        }
                                    }
                                }
                                if create_start_menu && let Some(roaming) = dirs::data_dir() {
                                    #[cfg(target_os = "windows")]
                                    {
                                        let start_lnk = roaming.join(r"Microsoft\Windows\Start Menu\Programs\GridCade.lnk");
                                        create_shortcut(&exe_path, &start_lnk);
                                    }
                                    #[cfg(not(target_os = "windows"))]
                                    {
                                        let app_dir = roaming.join("applications");
                                        let _ = fs::create_dir_all(&app_dir);
                                        let desktop_entry = default_browser::format_linux_desktop_entry(
                                            &exe_path,
                                            &target_dir.join("icon.png"),
                                        );
                                        let _ = fs::write(app_dir.join(default_browser::LINUX_DESKTOP_ID), desktop_entry);
                                    }
                                }
                                let _ = default_browser::register_as_browser(&exe_path);
                                Ok(imported_count)
                            })();

                            let payload = match res {
                                Ok(imported_count) => serde_json::json!({
                                    "ok": true,
                                    "installDir": target_dir.display().to_string(),
                                    "importedCount": imported_count,
                                }),
                                Err(e) => serde_json::json!({
                                    "ok": false,
                                    "error": e,
                                }),
                            };
                            let js = format!("window.__onInstallDone && window.__onInstallDone({});", payload);
                            let _ = webview.evaluate_script(&js);
                        }
                        SetupIpc::Finish {
                            launch,
                            install_dir,
                            set_default,
                        } => {
                            let target_dir = if install_dir.trim().is_empty() {
                                default_dir.clone()
                            } else {
                                PathBuf::from(install_dir.trim())
                            };
                            let exe_path = target_dir.join(BIN_NAME);
                            if set_default && exe_path.exists() {
                                let _ = default_browser::request_set_default_browser(&exe_path);
                                let data_path = target_dir.join("profiles").join("browser_data.json");
                                if let Ok(raw) = fs::read_to_string(&data_path)
                                    && let Ok(mut val) = serde_json::from_str::<serde_json::Value>(&raw)
                                    && let Some(settings) = val.get_mut("settings").and_then(|v| v.as_object_mut())
                                {
                                    settings.insert(
                                        "default_browser_prompt_dismissed".to_string(),
                                        serde_json::Value::Bool(true),
                                    );
                                    if let Ok(updated) = serde_json::to_string_pretty(&val) {
                                        let _ = fs::write(&data_path, updated);
                                    }
                                }
                            }
                            if launch && exe_path.exists() {
                                let _ = Command::new(exe_path).spawn();
                            }
                            *control_flow = ControlFlow::Exit;
                        }
                    }
                }
            }
            _ => {}
        }
    });
}
