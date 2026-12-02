use crate::adblock::AdBlocker;
use crate::events::UserEvent;
use crate::platform::SharedBlockerState;
use std::sync::{Arc, RwLock};
use tao::event_loop::EventLoopProxy;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    BytesReceivedChangedEventHandler, DownloadStartingEventHandler,
    NavigationCompletedEventHandler, NewWindowRequestedEventHandler, StateChangedEventHandler,
    WebResourceRequestedEventHandler, take_pwstr,
};
use windows::core::{HSTRING, Interface, PWSTR, w};
use wry::{WebView, WebViewExtWindows};

thread_local! {
    static ACTIVE_DOWNLOADS: std::cell::RefCell<std::collections::HashMap<String, ICoreWebView2DownloadOperation>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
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

            if should_block
                && let Some(ref env_ref) = env
                && let Ok(resp) = env_ref.CreateWebResourceResponse(
                    None,
                    403,
                    w!("Blocked by PacBrowse AdBlock"),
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
            } else if let Some(s) = sender {
                // Inject cosmetic AdBlock CSS if enabled
                let inject = shared_nav
                    .read()
                    .map(|g| g.adblock_enabled && g.cosmetic_filtering)
                    .unwrap_or(false);
                if inject {
                    let mut p = PWSTR::null();
                    if s.Source(&mut p).is_ok() {
                        let cur_url = take_pwstr(p);
                        if cur_url.starts_with("http://") || cur_url.starts_with("https://") {
                            let script = HSTRING::from(AdBlocker::cosmetic_css());
                            let _ = s.ExecuteScript(&script, None);
                        }
                    }
                }
            }
            Ok(())
        }));
        let _ = core.add_NavigationCompleted(&handler, &mut token);
    }

    // 3. NewWindowRequested -> open target="_blank" in a new PacBrowse tab (or block ad popups)
    unsafe {
        let mut token = 0i64;
        let shared_pop = shared.clone();
        let proxy_pop = proxy.clone();
        let handler = NewWindowRequestedEventHandler::create(Box::new(move |_sender, args| {
            let Some(args) = args else { return Ok(()) };
            let mut uri_ptr = PWSTR::null();
            if args.Uri(&mut uri_ptr).is_err() {
                return Ok(());
            }
            let target_url = take_pwstr(uri_ptr);
            let _ = args.SetHandled(true);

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

            let is_ad = AdBlocker::should_block(
                adblock_on,
                &target_url,
                page_url.as_deref(),
                &wl,
                &rules,
            );
            if block_popups && is_ad {
                let _ = proxy_pop.send_event(UserEvent::AdBlocked { tab_id });
                return Ok(());
            }

            let _ = proxy_pop.send_event(UserEvent::OpenNewTab { url: target_url });
            Ok(())
        }));
        let _ = core.add_NewWindowRequested(&handler, &mut token);
    }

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
