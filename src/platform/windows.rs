use crate::adblock::AdBlocker;
use crate::events::UserEvent;
use crate::platform::{BrowserExtensionInfo, SharedBlockerState};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use tao::event_loop::EventLoopProxy;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    AddScriptToExecuteOnDocumentCreatedCompletedHandler, BrowserExtensionEnableCompletedHandler,
    BrowserExtensionRemoveCompletedHandler, BytesReceivedChangedEventHandler,
    ContainsFullScreenElementChangedEventHandler, DownloadStartingEventHandler,
    NavigationCompletedEventHandler, ProfileAddBrowserExtensionCompletedHandler,
    ProfileGetBrowserExtensionsCompletedHandler, StateChangedEventHandler,
    WebResourceRequestedEventHandler, take_pwstr,
};
use windows::core::{BOOL, HSTRING, Interface, PWSTR, w};
use wry::{WebView, WebViewExtWindows};

thread_local! {
    static ACTIVE_DOWNLOADS: std::cell::RefCell<std::collections::HashMap<String, ICoreWebView2DownloadOperation>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    /// Registration ids of the document-start AdBlock scripts, keyed by the
    /// underlying ICoreWebView2 object pointer, so refresh can remove and
    /// re-register them with fresh enabled/whitelist state.
    static DOC_SCRIPT_IDS: std::cell::RefCell<std::collections::HashMap<usize, String>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// (Re)registers the document-start scripts (YouTube player-response prune +
/// cosmetic CSS/skipper) with the current blocker state baked in. Runs before
/// any page script on every navigation, unlike the old post-load
/// NavigationCompleted injection which YouTube's own scripts had already
/// beaten. Called from `install_tab_hooks` and on every AdBlock toggle /
/// settings save / whitelist change via `platform::refresh_adblock`.
pub fn refresh_adblock(webview: &WebView, shared: &Arc<RwLock<SharedBlockerState>>) {
    let controller = webview.controller();
    let core: ICoreWebView2 = unsafe {
        match controller.CoreWebView2() {
            Ok(c) => c,
            Err(_) => return,
        }
    };
    let key = core.as_raw() as usize;
    if let Some(old_id) = DOC_SCRIPT_IDS.with(|m| m.borrow_mut().remove(&key)) {
        unsafe {
            let _ = core.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(old_id.as_str()));
        }
    }
    let (enabled, cosmetic, wl) = shared
        .read()
        .map(|g| {
            (
                g.adblock_enabled,
                g.cosmetic_filtering,
                g.whitelisted_domains.clone(),
            )
        })
        .unwrap_or((true, true, Default::default()));
    if !enabled {
        return;
    }
    let mut script = AdBlocker::yt_early_prune_script(&wl);
    if cosmetic {
        script.push_str(&AdBlocker::cosmetic_css(&wl));
    }
    // NOTE: webview2-com converts PCWSTR completed-handler args to owned
    // Strings (see ClosureArg for PCWSTR) — `id` here is already a String.
    // Casting its buffer to PWSTR and freeing it with CoTaskMemFree was heap
    // corruption (0xC0000374) on first tab creation.
    let handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(
        move |res, id| {
            if res.is_ok() && !id.is_empty() {
                DOC_SCRIPT_IDS.with(|m| {
                    m.borrow_mut().insert(key, id);
                });
            }
            Ok(())
        },
    ));
    unsafe {
        let _ =
            core.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(script.as_str()), &handler);
    }
}
fn find_wireguard_exe() -> Option<std::path::PathBuf> {
    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Ok(base) = std::env::var(var) {
            let p = std::path::Path::new(&base)
                .join("WireGuard")
                .join("wireguard.exe");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    if let Ok(path) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path) {
            let p = dir.join("wireguard.exe");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn vpn_service_running() -> bool {
    let svc = format!("WireGuardTunnel${}", crate::vpn::TUNNEL_NAME);
    match std::process::Command::new("sc").args(["query", &svc]).output() {
        Ok(o) => {
            o.status.success()
                && String::from_utf8_lossy(&o.stdout).contains("RUNNING")
        }
        Err(_) => false,
    }
}

/// Runs wireguard.exe elevated (UAC prompt) and waits for it. The tunnel
/// service install/uninstall both require admin.
fn run_wireguard_elevated(exe: &std::path::Path, args: &[&str]) -> Result<(), String> {
    let esc = |s: &str| s.replace('\'', "''");
    let arg_list = args
        .iter()
        .map(|a| format!("'{}'", esc(a)))
        .collect::<Vec<_>>()
        .join(",");
    let ps = format!(
        "$p = Start-Process -FilePath '{}' -ArgumentList {} -Verb RunAs -Wait -PassThru; exit $p.ExitCode",
        esc(&exe.to_string_lossy()),
        arg_list
    );
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
        .output()
        .map_err(|e| format!("Failed to launch WireGuard: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    let detail = err
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .last()
        .unwrap_or("")
        .chars()
        .take(220)
        .collect::<String>();
    Err(if detail.is_empty() {
        format!(
            "WireGuard exited with code {} (was the admin prompt declined?)",
            out.status.code().unwrap_or(-1)
        )
    } else {
        detail
    })
}

/// Brings the system-wide WireGuard tunnel up/down via the WireGuard tunnel
/// service (`wireguard.exe /installtunnelservice`). See `platform::set_vpn`.
pub fn apply_vpn(enabled: bool, conf_path: &std::path::Path) -> Result<String, String> {
    if enabled && vpn_service_running() {
        return Ok(
            "WireGuard VPN is already connected. Disconnect first, then reconnect \
             to apply config edits."
                .to_string(),
        );
    }
    if !enabled && !vpn_service_running() {
        return Ok("VPN is already off.".to_string());
    }
    let exe = find_wireguard_exe().ok_or_else(|| {
        "WireGuard is not installed. Install it once (free) from \
         https://www.wireguard.com/install/ then try connecting again."
            .to_string()
    })?;
    if enabled {
        let conf = conf_path.to_string_lossy();
        run_wireguard_elevated(&exe, &["/installtunnelservice", &conf])
            .map_err(|e| format!("VPN connect failed: {e}"))?;
        Ok(
            "VPN connected — all device traffic now routes through your \
             WireGuard tunnel."
                .to_string(),
        )
    } else {
        run_wireguard_elevated(&exe, &["/uninstalltunnelservice", crate::vpn::TUNNEL_NAME])
            .map_err(|e| format!("VPN disconnect failed: {e}"))?;
        Ok("VPN disconnected.".to_string())
    }
}

static DL_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

pub fn install_tab_hooks(
    webview: &WebView,
    tab_id: u64,
    shared: Arc<RwLock<SharedBlockerState>>,
    proxy: EventLoopProxy<UserEvent>,
) {
    let controller = webview.controller();
    let core: ICoreWebView2 = unsafe {
        match controller.CoreWebView2() {
            Ok(c) => c,
            Err(_) => return,
        }
    };

    // Enable built-in password saving and form autofill so logins persist seamlessly
    unsafe {
        if let Ok(settings) = core.Settings()
            && let Ok(settings4) = settings.cast::<ICoreWebView2Settings4>()
        {
            let _ = settings4.SetIsGeneralAutofillEnabled(true);
            let _ = settings4.SetIsPasswordAutosaveEnabled(true);
        }
    }

    // 0. Document-start AdBlock scripts (YouTube prune + cosmetic), registered
    //    before any page script runs. Re-registered on toggle via refresh_adblock.
    refresh_adblock(webview, &shared);

    // 1. AdBlock WebResourceRequested filter
    unsafe {
        let _ = core.AddWebResourceRequestedFilter(w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL);
        let mut token = 0i64;
        let shared_req = shared.clone();
        let proxy_req = proxy.clone();
        let env: Option<ICoreWebView2Environment> = core
            .cast::<ICoreWebView2_2>()
            .ok()
            .and_then(|c2| c2.Environment().ok());

        let handler = WebResourceRequestedEventHandler::create(Box::new(move |_sender, args| {
            let _req_perf = crate::perf::req_span();
            let Some(args) = args else { return Ok(()) };
            let Ok(req) = args.Request() else { return Ok(()) };
            let mut uri_ptr = PWSTR::null();
            if req.Uri(&mut uri_ptr).is_err() {
                return Ok(());
            }
            let req_url = take_pwstr(uri_ptr);

            let should_block = {
                if let Ok(guard) = shared_req.read() {
                    let page_url = guard.tab_urls.get(&tab_id).map(|s| s.as_str());
                    AdBlocker::should_block(
                        guard.adblock_enabled,
                        &req_url,
                        page_url,
                        &guard.whitelisted_domains,
                        &guard.custom_block_rules,
                    )
                } else {
                    false
                }
            };

            // Unbranded empty 204, not a 403 naming the blocker: the status
            // line is visible to page JS (e.g. a fetch of the blocked URL),
            // and a branded reason phrase is a unique fingerprint.
            if should_block
                && let Some(ref env_ref) = env
                && let Ok(resp) = env_ref.CreateWebResourceResponse(
                    None,
                    204,
                    w!(""),
                    w!("Content-Type: text/plain"),
                )
            {
                let _ = args.SetResponse(Some(&resp));
                let _ = proxy_req.send_event(UserEvent::AdBlocked { tab_id });
            }
            Ok(())
        }));
        let _ = core.add_WebResourceRequested(&handler, &mut token);
    }

    // 2. NavigationCompleted -> detect offline / network errors & inject cosmetic CSS
    unsafe {
        let mut token = 0i64;
        let shared_nav = shared.clone();
        let proxy_nav = proxy.clone();
        let handler = NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
            let Some(args) = args else { return Ok(()) };
            let mut is_success = windows::core::BOOL(1);
            let _ = args.IsSuccess(&mut is_success);

            if !is_success.as_bool() {
                let mut err = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                let _ = args.WebErrorStatus(&mut err);
                let offline_err = matches!(
                    err,
                    COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED
                        | COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED
                        | COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT
                        | COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE
                        | COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT
                );
                if offline_err {
                    let tracked_url = shared_nav
                        .read()
                        .ok()
                        .and_then(|g| g.tab_urls.get(&tab_id).cloned());
                    let failed_url = tracked_url
                        .or_else(|| {
                            sender.and_then(|s| {
                                let mut p = PWSTR::null();
                                s.Source(&mut p).ok().map(|_| take_pwstr(p))
                            })
                        })
                        .unwrap_or_else(|| "https://www.google.com".to_string());

                    if !failed_url.contains("pacbrowse") && !failed_url.starts_with("about:") {
                        let _ = proxy_nav.send_event(UserEvent::NavigationOffline {
                            tab_id,
                            failed_url,
                        });
                    }
                }
            }
            // Cosmetic CSS + YouTube prune/skipper are injected at document
            // start via AddScriptToExecuteOnDocumentCreated (see
            // refresh_adblock), not here: post-load injection let YouTube's
            // own scripts initialise their ad state first.
            Ok(())
        }));
        let _ = core.add_NavigationCompleted(&handler, &mut token);
    }

    // 3. New window requests are handled by wry's `with_new_window_req_handler`
    //    (set in `build_tab_webview`), which can allow real popups for OAuth.

    // 4. DownloadStarting -> suppress default WebView2 UI & track downloads in PacBrowse
    unsafe {
        if let Ok(core4) = core.cast::<ICoreWebView2_4>() {
            let mut token = 0i64;
            let proxy_dl = proxy.clone();
            let handler = DownloadStartingEventHandler::create(Box::new(move |_sender, args| {
                let Some(args) = args else { return Ok(()) };
                let _ = args.SetHandled(true);

                let mut path_ptr = PWSTR::null();
                let path = if args.ResultFilePath(&mut path_ptr).is_ok() {
                    take_pwstr(path_ptr)
                } else {
                    String::new()
                };
                let Ok(op) = args.DownloadOperation() else {
                    return Ok(());
                };
                let url = {
                    let mut u = PWSTR::null();
                    op.Uri(&mut u)
                        .ok()
                        .map(|_| take_pwstr(u))
                        .unwrap_or_default()
                };
                let mut total_i64 = 0i64;
                let _ = op.TotalBytesToReceive(&mut total_i64);
                let total_bytes = total_i64.max(0) as u64;

                let filename = std::path::Path::new(&path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("download")
                    .to_string();

                let seq = DL_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let dl_id = format!("dl-{}-{seq}", chrono::Utc::now().timestamp_millis());

                ACTIVE_DOWNLOADS.with(|map| {
                    map.borrow_mut().insert(dl_id.clone(), op.clone());
                });

                let _ = proxy_dl.send_event(UserEvent::DownloadStarted {
                    id: dl_id.clone(),
                    filename,
                    url,
                    path,
                    total_bytes,
                });

                let last_emit_ms = Arc::new(std::sync::atomic::AtomicI64::new(0));
                let proxy_prog = proxy_dl.clone();
                let id_prog = dl_id.clone();
                let mut tok_bytes = 0i64;
                let _ = op.add_BytesReceivedChanged(
                    &BytesReceivedChangedEventHandler::create(Box::new(move |dl_op, _| {
                        let Some(dl_op) = dl_op else { return Ok(()) };
                        let mut recv_i64 = 0i64;
                        let mut tot_i64 = 0i64;
                        let _ = dl_op.BytesReceived(&mut recv_i64);
                        let _ = dl_op.TotalBytesToReceive(&mut tot_i64);
                        let recv = recv_i64.max(0) as u64;
                        let tot = tot_i64.max(0) as u64;
                        let now_ms = chrono::Utc::now().timestamp_millis();
                        let prev = last_emit_ms.load(std::sync::atomic::Ordering::Relaxed);
                        if now_ms - prev >= 100 || (tot > 0 && recv >= tot) {
                            last_emit_ms.store(now_ms, std::sync::atomic::Ordering::Relaxed);
                            let _ = proxy_prog.send_event(UserEvent::DownloadProgress {
                                id: id_prog.clone(),
                                bytes_received: recv,
                                total_bytes: tot,
                            });
                        }
                        Ok(())
                    })),
                    &mut tok_bytes,
                );

                let proxy_state = proxy_dl.clone();
                let id_state = dl_id;
                let mut tok_state = 0i64;
                let _ = op.add_StateChanged(
                    &StateChangedEventHandler::create(Box::new(move |dl_op, _| {
                        let Some(dl_op) = dl_op else { return Ok(()) };
                        let mut state = COREWEBVIEW2_DOWNLOAD_STATE::default();
                        let _ = dl_op.State(&mut state);
                        let mut recv_i64 = 0i64;
                        let mut tot_i64 = 0i64;
                        let _ = dl_op.BytesReceived(&mut recv_i64);
                        let _ = dl_op.TotalBytesToReceive(&mut tot_i64);
                        let recv = recv_i64.max(0) as u64;
                        let tot = tot_i64.max(0) as u64;

                        let mut reason = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
                        let _ = dl_op.InterruptReason(&mut reason);

                        let (status, remove_active) = if state == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS {
                            ("In Progress".to_string(), false)
                        } else if state == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
                            ("Completed".to_string(), true)
                        } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED {
                            ("Paused".to_string(), false)
                        } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED {
                            ("Cancelled".to_string(), true)
                        } else {
                            ("Failed".to_string(), true)
                        };

                        if remove_active {
                            ACTIVE_DOWNLOADS.with(|map| {
                                map.borrow_mut().remove(&id_state);
                            });
                        }

                        let final_path = {
                            let mut p = PWSTR::null();
                            dl_op.ResultFilePath(&mut p).ok().map(|_| take_pwstr(p))
                        };

                        let _ = proxy_state.send_event(UserEvent::DownloadStateChanged {
                            id: id_state.clone(),
                            status,
                            bytes_received: recv,
                            total_bytes: if tot > 0 { tot } else { recv },
                            path: final_path,
                        });
                        Ok(())
                    })),
                    &mut tok_state,
                );

                Ok(())
            }));
            let _ = core4.add_DownloadStarting(&handler, &mut token);
        }
    }

    // 5. HTML5 fullscreen (video / page requestFullscreen) -> true
    //    window fullscreen. wry has no surface for this, so hook
    //    WebView2's ContainsFullScreenElementChanged on the core
    //    directly, like the other tab hooks. This only REPORTS the
    //    page's element-fullscreen transitions (reading the new value
    //    back from the core on each event); the main loop's
    //    FullscreenChanged handler owns the state and drives the
    //    window. WebKitGTK's enter/leave-fullscreen signals are the
    //    Linux equivalent.
    unsafe {
        let mut token = 0i64;
        let proxy_fs = proxy.clone();
        let handler =
            ContainsFullScreenElementChangedEventHandler::create(Box::new(move |sender, _args| {
                if let Some(sender) = sender {
                    let mut contains = windows::core::BOOL(0);
                    if sender.ContainsFullScreenElement(&mut contains).is_ok() {
                        let _ = proxy_fs.send_event(UserEvent::FullscreenChanged {
                            fullscreen: contains.as_bool(),
                        });
                    }
                }
                Ok(())
            }));
        let _ = core.add_ContainsFullScreenElementChanged(&handler, &mut token);
    }
}

pub fn cancel_download(id: &str) {
    ACTIVE_DOWNLOADS.with(|map| {
        if let Some(op) = map.borrow().get(id) {
            unsafe {
                let _ = op.Cancel();
            }
        }
    });
}

pub fn pause_download(id: &str) {
    ACTIVE_DOWNLOADS.with(|map| {
        if let Some(op) = map.borrow().get(id) {
            unsafe {
                let _ = op.Pause();
            }
        }
    });
}

pub fn resume_download(id: &str) {
    ACTIVE_DOWNLOADS.with(|map| {
        if let Some(op) = map.borrow().get(id) {
            unsafe {
                let _ = op.Resume();
            }
        }
    });
}

pub fn open_download_file(path: &str) {
    if path.trim().is_empty() {
        return;
    }
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    let _ = std::process::Command::new("cmd")
        .args(["/C", "start", "", path])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

pub fn show_in_folder(path: &str) {
    if path.trim().is_empty() {
        return;
    }
    use std::os::windows::process::CommandExt;
    let p = std::path::Path::new(path);
    if p.exists() {
        let escaped = path.replace('"', "");
        let _ = std::process::Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{escaped}\""))
            .spawn();
    } else if let Some(parent) = p.parent() {
        let _ = std::process::Command::new("explorer.exe")
            .arg(parent)
            .spawn();
    }
}

pub fn set_zoom(webview: &WebView, zoom: f64) {
    let controller = webview.controller();
    unsafe {
        let _ = controller.SetZoomFactor(zoom);
    }
}

pub fn set_webview_color_scheme(webview: &WebView, mode: &str) {
    let controller = webview.controller();
    unsafe {
        if let Ok(core) = controller.CoreWebView2()
            && let Ok(core13) = core.cast::<ICoreWebView2_13>()
            && let Ok(profile) = core13.Profile()
        {
            let scheme = match mode {
                "light" => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT,
                "dark" => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK,
                _ => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_AUTO,
            };
            let _ = profile.SetPreferredColorScheme(scheme);
        }
    }
}

pub fn bring_to_front(webview: &WebView) {
    let _btf_perf = crate::perf::bring_to_front_span();
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
    };
    let controller = webview.controller();
    unsafe {
        let mut hwnd = HWND::default();
        if controller.ParentWindow(&mut hwnd).is_ok() && !hwnd.0.is_null() {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOP),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}

pub fn is_window_focused(window: &tao::window::Window) -> bool {
    use tao::platform::windows::WindowExtWindows;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GA_ROOTOWNER, GetAncestor, GetForegroundWindow, IsChild, IsIconic, IsWindowVisible,
    };
    let my_hwnd = HWND(window.hwnd() as *mut std::ffi::c_void);
    if my_hwnd.0.is_null() {
        return false;
    }
    unsafe {
        if !IsWindowVisible(my_hwnd).as_bool() || IsIconic(my_hwnd).as_bool() {
            return false;
        }
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return false;
        }
        fg == my_hwnd
            || IsChild(my_hwnd, fg).as_bool()
            || GetAncestor(fg, GA_ROOTOWNER) == my_hwnd
    }
}

fn profile7(webview: &WebView) -> Option<ICoreWebView2Profile7> {
    let controller = webview.controller();
    unsafe {
        let core = controller.CoreWebView2().ok()?;
        let core13 = core.cast::<ICoreWebView2_13>().ok()?;
        let profile = core13.Profile().ok()?;
        profile.cast::<ICoreWebView2Profile7>().ok()
    }
}

/// Edge ships two component extensions inside every WebView2 profile
/// (Microsoft Clipboard Extension and the Microsoft Edge PDF Viewer).
/// `GetBrowserExtensions` returns them alongside user-installed extensions,
/// but they are not user extensions: they cannot be removed or toggled, and
/// listing them in Settings makes the feature look broken. Hide them.
fn is_builtin_component_extension(id: &str) -> bool {
    matches!(
        id,
        // Microsoft Clipboard Extension
        "dgiklkfkllikcanfonkcabmbdfmgleag"
        // Microsoft Edge PDF Viewer
        | "mhjfbmdgcfjbbpaeojofohoefgiehjai"
    )
}

fn read_extension_info(ext: &ICoreWebView2BrowserExtension) -> Option<BrowserExtensionInfo> {
    unsafe {
        let mut id_ptr = PWSTR::null();
        ext.Id(&mut id_ptr).ok()?;
        let id = take_pwstr(id_ptr);

        let mut name_ptr = PWSTR::null();
        let name = if ext.Name(&mut name_ptr).is_ok() {
            take_pwstr(name_ptr)
        } else {
            id.clone()
        };

        let mut enabled_bool = BOOL(0);
        let _ = ext.IsEnabled(&mut enabled_bool);
        Some(BrowserExtensionInfo {
            id,
            name,
            enabled: enabled_bool.as_bool(),
            version: String::new(),
            mode: "native".to_string(),
            note: "Native WebView2 Chrome/Edge runtime".to_string(),
            description: String::new(),
            icon_data_uri: String::new(),
            popup_path: String::new(),
            options_page: String::new(),
            side_panel_path: String::new(),
            pinned: false,
        })
    }
}

/// The on-disk extensions folder (same path main.rs syncs at startup).
fn extensions_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("PacBrowse")
        .join("extensions")
}

/// WebView2's extension objects expose only id/name/enabled, so the UI
/// details (description, icon, popup, options, version) come from the
/// on-disk manifests. Folders are matched to profile extensions by
/// RESOLVED name — the same matching `sync_extensions_folder` uses,
/// because raw manifest names are often `__MSG_...__` placeholders.
fn enrich_extension_items(items: &mut [BrowserExtensionInfo], dir: &Path) {
    let _s = crate::perf::span("ext.enrich_items");
    let mut by_name: std::collections::HashMap<String, PathBuf> =
        std::collections::HashMap::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() || !path.join("manifest.json").exists() {
                continue;
            }
            if let Ok(info) = crate::extensions::parse_manifest(&path, "") {
                by_name.insert(info.name.to_lowercase(), path);
            }
        }
    }
    for item in items.iter_mut() {
        if let Some(folder) = by_name.get(&item.name.to_lowercase()) {
            crate::platform::enrich_extension_info(item, folder);
        }
    }
}

fn list_extensions_from_profile(
    profile: ICoreWebView2Profile7,
    proxy: EventLoopProxy<UserEvent>,
) {
    unsafe {
        let handler = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(
            move |res, list| {
                let mut items = Vec::new();
                if res.is_ok()
                    && let Some(list) = list
                {
                    let mut count = 0u32;
                    if list.Count(&mut count).is_ok() {
                        for idx in 0..count {
                            if let Ok(ext) = list.GetValueAtIndex(idx)
                                && let Some(info) = read_extension_info(&ext)
                                && !is_builtin_component_extension(&info.id)
                            {
                                items.push(info);
                            }
                        }
                    }
                }
                enrich_extension_items(&mut items, &extensions_dir());
                let _ = proxy.send_event(UserEvent::ExtensionsUpdated(items));
                Ok(())
            },
        ));
        let _ = profile.GetBrowserExtensions(&handler);
    }
}

pub fn sync_extensions_folder(webview: &WebView, dir: &Path, proxy: EventLoopProxy<UserEvent>) {
    let _ = std::fs::create_dir_all(dir);
    let Some(profile) = profile7(webview) else {
        let _ = proxy.send_event(UserEvent::ExtensionsUpdated(Vec::new()));
        return;
    };
    let dir_owned = dir.to_path_buf();
    let profile_list = profile.clone();
    unsafe {
        let handler = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(
            move |res, list| {
                let _s = crate::perf::span("ext.sync_callback");
                let mut existing_names = std::collections::HashSet::new();
                // (lowercased name, registered ID, extension object) for
                // every profile extension, so a folder whose extension is
                // registered under the WRONG ID can be migrated below.
                let mut existing_exts: Vec<(
                    String,
                    String,
                    ICoreWebView2BrowserExtension,
                )> = Vec::new();
                let mut items = Vec::new();
                if res.is_ok()
                    && let Some(list) = list
                {
                    let mut count = 0u32;
                    if list.Count(&mut count).is_ok() {
                        for idx in 0..count {
                            if let Ok(ext) = list.GetValueAtIndex(idx)
                                && let Some(info) = read_extension_info(&ext)
                                && !is_builtin_component_extension(&info.id)
                            {
                                existing_names.insert(info.name.to_lowercase());
                                existing_exts.push((
                                    info.name.to_lowercase(),
                                    info.id.clone(),
                                    ext,
                                ));
                                items.push(info);
                            }
                        }
                    }
                }

                let mut added_any = false;
                if let Ok(entries) = std::fs::read_dir(&dir_owned) {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        let manifest = path.join("manifest.json");
                        if !path.is_dir() || !manifest.exists() {
                            continue;
                        }
                        // Repair pass: extensions unpacked from a store
                        // .crx before keys were stamped have no manifest
                        // "key", so the runtime registered them under a
                        // self-assigned ID instead of their store ID —
                        // and ID-allowlisting servers (muse.ai) refuse
                        // them. Recover the key (re-downloads the .crx
                        // header for store-ID folders; one-time, the key
                        // persists in the manifest afterwards).
                        {
                            let _s = crate::perf::span_with(
                                "ext.repair_key",
                                path.file_name().and_then(|n| n.to_str()).unwrap_or(""),
                            );
                            let _ = crate::extensions::repair_extension_key(&path);
                        }
                        let expected_id = crate::extensions::expected_extension_id(&path);
                        // The ID the folder will derive on (re)load —
                        // only set when it carries a manifest key.
                        let keyed_id = crate::extensions::manifest_key_id(&path);
                        // Compare RESOLVED names: WebView2 reports the
                        // localized extension name, while manifest.json often
                        // only contains a "__MSG_...__" placeholder. Using the
                        // raw name made every localized extension look "new"
                        // on every launch. parse_manifest resolves __MSG_
                        // names from _locales the same way.
                        let manifest_name = crate::extensions::parse_manifest(&path, "")
                            .ok()
                            .map(|info| info.name.to_lowercase());
                        if let Some(ref mname) = manifest_name
                            && existing_names.contains(mname)
                        {
                            // Already registered — unless under the wrong
                            // ID, in which case migrate: remove the stale
                            // registration, then re-add the (now keyed)
                            // folder so it comes back under its real ID.
                            // Gated on the folder actually carrying a key:
                            // without one a re-add would derive the same
                            // ID again, churning the registration on every
                            // launch (e.g. when the repair re-download
                            // failed because the machine was offline).
                            let wrong_id_ext = keyed_id.as_ref().and_then(|keyed| {
                                existing_exts
                                    .iter()
                                    .find(|(name, id, _)| name == mname && id != keyed)
                            });
                            if wrong_id_ext.is_none()
                                && keyed_id.is_none()
                                && let (Some(expected), Some((_, registered_id, _))) = (
                                    &expected_id,
                                    existing_exts.iter().find(|(name, _, _)| name == mname),
                                )
                                && expected != registered_id
                            {
                                eprintln!(
                                    "pacbrowse: extension {} is registered under {registered_id}, expected {expected}, but no manifest key is available to migrate it",
                                    path.display()
                                );
                            }
                            if let Some((_, _, ext)) = wrong_id_ext {
                                let ext_remove = ext.clone();
                                let prof_rm = profile_list.clone();
                                let proxy_rm = proxy.clone();
                                let path_rm = path.clone();
                                let rm_h = BrowserExtensionRemoveCompletedHandler::create(
                                    Box::new(move |_res| {
                                        let path_hs = HSTRING::from(path_rm.as_os_str());
                                        let prof_done = prof_rm.clone();
                                        let proxy_done = proxy_rm.clone();
                                        let path_done = path_rm.clone();
                                        let add_h =
                                            ProfileAddBrowserExtensionCompletedHandler::create(
                                                Box::new(move |res, _ext| {
                                                    if let Err(err) = res {
                                                        let _ = proxy_done.send_event(
                                                            UserEvent::ExtensionStatus {
                                                                ok: false,
                                                                message: format!(
                                                                    "Failed to re-register extension from {} under its real ID: {err}",
                                                                    path_done.display()
                                                                ),
                                                            },
                                                        );
                                                    }
                                                    list_extensions_from_profile(
                                                        prof_done.clone(),
                                                        proxy_done.clone(),
                                                    );
                                                    Ok(())
                                                }),
                                            );
                                        let _ = prof_rm.AddBrowserExtension(&path_hs, &add_h);
                                        Ok(())
                                    }),
                                );
                                let _ = ext_remove.Remove(&rm_h);
                                added_any = true;
                            }
                            continue;
                        }
                        let path_hs = HSTRING::from(path.as_os_str());
                        let proxy_done = proxy.clone();
                        let prof_done = profile_list.clone();
                        let path_done = path.clone();
                        let add_h = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(
                            move |res, _ext| {
                                if let Err(err) = res {
                                    let _ = proxy_done.send_event(UserEvent::ExtensionStatus {
                                        ok: false,
                                        message: format!(
                                            "Failed to load extension from {}: {err}",
                                            path_done.display()
                                        ),
                                    });
                                }
                                list_extensions_from_profile(prof_done.clone(), proxy_done.clone());
                                Ok(())
                            },
                        ));
                        match profile_list.AddBrowserExtension(&path_hs, &add_h) {
                            Ok(()) => added_any = true,
                            Err(err) => {
                                let _ = proxy.send_event(UserEvent::ExtensionStatus {
                                    ok: false,
                                    message: format!(
                                        "Failed to register extension {}: {err}",
                                        path.display()
                                    ),
                                });
                            }
                        }
                    }
                }
                if !added_any {
                    enrich_extension_items(&mut items, &dir_owned);
                    let _ = proxy.send_event(UserEvent::ExtensionsUpdated(items));
                }
                Ok(())
            },
        ));
        let _ = profile.GetBrowserExtensions(&handler);
    }
}

pub fn list_extensions(webview: &WebView, proxy: EventLoopProxy<UserEvent>) {
    if let Some(profile) = profile7(webview) {
        list_extensions_from_profile(profile, proxy);
    } else {
        let _ = proxy.send_event(UserEvent::ExtensionsUpdated(Vec::new()));
    }
}

pub fn add_extension(
    webview: &WebView,
    folder: &Path,
    extensions_dir: &Path,
    proxy: EventLoopProxy<UserEvent>,
) {
    if !folder.join("manifest.json").exists() {
        let _ = proxy.send_event(UserEvent::ExtensionStatus {
            ok: false,
            message: "Selected folder must contain a Chrome extension manifest.json.".to_string(),
        });
        return;
    }
    let Some(profile) = profile7(webview) else {
        let _ = proxy.send_event(UserEvent::ExtensionStatus {
            ok: false,
            message: "WebView2 extension profile API is unavailable on this runtime.".to_string(),
        });
        return;
    };

    let target_dir = if folder.starts_with(extensions_dir) {
        folder.to_path_buf()
    } else {
        let _ = std::fs::create_dir_all(extensions_dir);
        let folder_name = folder
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("extension");
        let dest = extensions_dir.join(folder_name);
        if dest.exists() {
            let _ = std::fs::remove_dir_all(&dest);
        }
        match crate::extensions::copy_dir_recursive(folder, &dest) {
            Ok(()) => dest,
            Err(e) => {
                let _ = proxy.send_event(UserEvent::ExtensionStatus {
                    ok: false,
                    message: format!("Could not copy extension folder: {e}"),
                });
                return;
            }
        }
    };

    let path_hs = HSTRING::from(target_dir.as_os_str());
    let profile_refresh = profile.clone();
    let proxy_cb = proxy.clone();
    unsafe {
        let handler = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(
            move |res, ext| {
                match res {
                    Ok(()) => {
                        let name = ext
                            .as_ref()
                            .and_then(read_extension_info)
                            .map(|i| i.name)
                            .unwrap_or_else(|| "Extension".to_string());
                        let _ = proxy_cb.send_event(UserEvent::ExtensionStatus {
                            ok: true,
                            message: format!("Loaded extension: {name}"),
                        });
                        list_extensions_from_profile(profile_refresh.clone(), proxy_cb.clone());
                    }
                    Err(err) => {
                        let _ = proxy_cb.send_event(UserEvent::ExtensionStatus {
                            ok: false,
                            message: format!("Failed to load extension: {err}"),
                        });
                    }
                }
                Ok(())
            },
        ));
        if let Err(err) = profile.AddBrowserExtension(&path_hs, &handler) {
            let _ = proxy.send_event(UserEvent::ExtensionStatus {
                ok: false,
                message: format!("Failed to register extension: {err}"),
            });
        }
    }
}

pub fn register_unpacked_extension(
    webview: &WebView,
    _id: &str,
    unpacked_dir: &Path,
    _info: &crate::extensions::ExtensionManifestInfo,
    proxy: EventLoopProxy<UserEvent>,
) {
    let ext_root = unpacked_dir.parent().unwrap_or(unpacked_dir);
    add_extension(webview, unpacked_dir, ext_root, proxy);
}

pub fn set_extension_enabled(
    webview: &WebView,
    id: &str,
    enabled: bool,
    proxy: EventLoopProxy<UserEvent>,
) {
    let Some(profile) = profile7(webview) else { return };
    let target_id = id.to_string();
    let profile_refresh = profile.clone();
    unsafe {
        let handler = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(
            move |res, list| {
                if res.is_ok()
                    && let Some(list) = list
                {
                    let mut count = 0u32;
                    if list.Count(&mut count).is_ok() {
                        for idx in 0..count {
                            if let Ok(ext) = list.GetValueAtIndex(idx)
                                && let Some(info) = read_extension_info(&ext)
                                && info.id == target_id
                            {
                                let prof_done = profile_refresh.clone();
                                let proxy_done = proxy.clone();
                                let en_h = BrowserExtensionEnableCompletedHandler::create(
                                    Box::new(move |_| {
                                        list_extensions_from_profile(
                                            prof_done.clone(),
                                            proxy_done.clone(),
                                        );
                                        Ok(())
                                    }),
                                );
                                let _ = ext.Enable(enabled, &en_h);
                                break;
                            }
                        }
                    }
                }
                Ok(())
            },
        ));
        let _ = profile.GetBrowserExtensions(&handler);
    }
}

pub fn remove_extension(webview: &WebView, id: &str, proxy: EventLoopProxy<UserEvent>) {
    let Some(profile) = profile7(webview) else { return };
    let target_id = id.to_string();
    let profile_refresh = profile.clone();
    unsafe {
        let handler = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(
            move |res, list| {
                if res.is_ok()
                    && let Some(list) = list
                {
                    let mut count = 0u32;
                    if list.Count(&mut count).is_ok() {
                        for idx in 0..count {
                            if let Ok(ext) = list.GetValueAtIndex(idx)
                                && let Some(info) = read_extension_info(&ext)
                                && info.id == target_id
                            {
                                let prof_done = profile_refresh.clone();
                                let proxy_done = proxy.clone();
                                let rm_h = BrowserExtensionRemoveCompletedHandler::create(
                                    Box::new(move |_| {
                                        list_extensions_from_profile(
                                            prof_done.clone(),
                                            proxy_done.clone(),
                                        );
                                        Ok(())
                                    }),
                                );
                                let _ = ext.Remove(&rm_h);
                                break;
                            }
                        }
                    }
                }
                Ok(())
            },
        ));
        let _ = profile.GetBrowserExtensions(&handler);
    }
}
