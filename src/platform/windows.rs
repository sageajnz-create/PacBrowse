use crate::adblock::AdBlocker;
use crate::events::UserEvent;
use crate::platform::SharedBlockerState;
use std::sync::{Arc, RwLock};
use tao::event_loop::EventLoopProxy;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    DownloadStartingEventHandler, NavigationCompletedEventHandler, NewWindowRequestedEventHandler,
    WebResourceRequestedEventHandler, take_pwstr,
};
use windows::core::{HSTRING, Interface, PWSTR, w};
use wry::{WebView, WebViewExtWindows};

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

    // 4. DownloadStarting -> record downloads in BrowserData
    unsafe {
        if let Ok(core4) = core.cast::<ICoreWebView2_4>() {
            let mut token = 0i64;
            let proxy_dl = proxy.clone();
            let handler = DownloadStartingEventHandler::create(Box::new(move |_sender, args| {
                let Some(args) = args else { return Ok(()) };
                let mut path_ptr = PWSTR::null();
                let path = if args.ResultFilePath(&mut path_ptr).is_ok() {
                    take_pwstr(path_ptr)
                } else {
                    String::new()
                };
                let url = args
                    .DownloadOperation()
                    .ok()
                    .and_then(|op| {
                        let mut u = PWSTR::null();
                        op.Uri(&mut u).ok().map(|_| take_pwstr(u))
                    })
                    .unwrap_or_default();

                let filename = std::path::Path::new(&path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("download")
                    .to_string();

                let _ = proxy_dl.send_event(UserEvent::DownloadStarted {
                    filename,
                    url,
                    path,
                });
                Ok(())
            }));
            let _ = core4.add_DownloadStarting(&handler, &mut token);
        }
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
