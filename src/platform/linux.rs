use crate::adblock::AdBlocker;
use crate::events::UserEvent;
use crate::extensions::{
    ExtensionManifestInfo, copy_dir_recursive, load_locales_json, parse_manifest,
};
use crate::platform::{BrowserExtensionInfo, SharedBlockerState, extensions_dir_path};
use gio::glib::translate::ToGlibPtr;
use serde::{Deserialize, Serialize};
use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, RwLock,
    atomic::{AtomicBool, Ordering},
};
use tao::event_loop::EventLoopProxy;
use url::Url;
use webkit2gtk::{
    CacheModel, DownloadExt, LoadEvent, MemoryPressureSettings, NavigationAction,
    NavigationPolicyDecisionExt, PolicyDecisionExt, SettingsExt, URIRequestExt,
    UserContentInjectedFrames, UserContentManagerExt, UserScript, UserScriptInjectionTime,
    UserStyleLevel, UserStyleSheet, WebContextExt, WebViewExt, WebsiteDataManager,
};
use gtk::prelude::*;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use wry::{WebView, WebViewExtUnix};

static DOWNLOAD_HOOKED: AtomicBool = AtomicBool::new(false);
static CONTEXT_TUNED: AtomicBool = AtomicBool::new(false);
static DL_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

thread_local! {
    static ACTIVE_DOWNLOADS: std::cell::RefCell<std::collections::HashMap<String, webkit2gtk::Download>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    static YT_PRUNE_SCRIPTS: std::cell::RefCell<std::collections::HashMap<usize, UserScript>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    static COSMETIC_SCRIPTS: std::cell::RefCell<std::collections::HashMap<usize, UserScript>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    static EXT_SCRIPTS: std::cell::RefCell<std::collections::HashMap<usize, Vec<UserScript>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    static EXT_STYLES: std::cell::RefCell<std::collections::HashMap<usize, Vec<UserStyleSheet>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

fn filter_id_for(wl: &std::collections::HashSet<String>, rules: &[String]) -> String {
    let mut hasher = DefaultHasher::new();
    let mut wl_sorted: Vec<&str> = wl.iter().map(|s| s.as_str()).collect();
    wl_sorted.sort_unstable();
    wl_sorted.hash(&mut hasher);
    rules.hash(&mut hasher);
    // Include version/rules salt so built-in rule updates invalidate cached bytecode
    "v2".hash(&mut hasher);
    format!("pacbrowse-adblock-{:x}", hasher.finish())
}

struct FilterLoadCtx {
    ucm_ptr: *mut webkit2gtk_sys::WebKitUserContentManager,
    c_id: CString,
    wl: std::collections::HashSet<String>,
    rules: Vec<String>,
}

unsafe extern "C" fn on_filter_loaded(
    store_obj: *mut glib::gobject_ffi::GObject,
    res: *mut gio::ffi::GAsyncResult,
    user_data: glib::ffi::gpointer,
) {
    let store = store_obj as *mut webkit2gtk_sys::WebKitUserContentFilterStore;
    let ctx = unsafe { Box::from_raw(user_data as *mut FilterLoadCtx) };
    let mut err: *mut glib::ffi::GError = std::ptr::null_mut();
    let filter = unsafe {
        webkit2gtk_sys::webkit_user_content_filter_store_load_finish(store, res, &mut err)
    };
    if !err.is_null() {
        unsafe { glib::ffi::g_error_free(err) };
    }
    if !filter.is_null() {
        unsafe {
            webkit2gtk_sys::webkit_user_content_manager_add_filter(ctx.ucm_ptr, filter);
            webkit2gtk_sys::webkit_user_content_filter_unref(filter);
            glib::gobject_ffi::g_object_unref(ctx.ucm_ptr as *mut _);
            glib::gobject_ffi::g_object_unref(store as *mut _);
        }
    } else {
        // Cache miss: compile JSON bytecode once and cache on disk
        let json = AdBlocker::content_blocker_json(&ctx.wl, &ctx.rules);
        let gbytes = glib::Bytes::from(json.as_bytes());
        let bytes_ptr: *mut glib::ffi::GBytes = gbytes.to_glib_none().0;
        unsafe {
            webkit2gtk_sys::webkit_user_content_filter_store_save(
                store,
                ctx.c_id.as_ptr(),
                bytes_ptr,
                std::ptr::null_mut(),
                Some(on_filter_saved),
                ctx.ucm_ptr as glib::ffi::gpointer,
            );
        }
    }
}

unsafe extern "C" fn on_filter_saved(
    store_obj: *mut glib::gobject_ffi::GObject,
    res: *mut gio::ffi::GAsyncResult,
    user_data: glib::ffi::gpointer,
) {
    let store = store_obj as *mut webkit2gtk_sys::WebKitUserContentFilterStore;
    let ucm_ptr = user_data as *mut webkit2gtk_sys::WebKitUserContentManager;
    let mut err: *mut glib::ffi::GError = std::ptr::null_mut();
    let filter = unsafe {
        webkit2gtk_sys::webkit_user_content_filter_store_save_finish(store, res, &mut err)
    };
    if !filter.is_null() {
        unsafe {
            webkit2gtk_sys::webkit_user_content_manager_add_filter(ucm_ptr, filter);
            webkit2gtk_sys::webkit_user_content_filter_unref(filter);
        }
    }
    if !err.is_null() {
        unsafe { glib::ffi::g_error_free(err) };
    }
    unsafe {
        glib::gobject_ffi::g_object_unref(ucm_ptr as *mut _);
        glib::gobject_ffi::g_object_unref(store as *mut _);
    }
}

fn apply_content_blocker(wk: &webkit2gtk::WebView, shared: &Arc<RwLock<SharedBlockerState>>) {
    let Some(ucm) = wk.user_content_manager() else {
        return;
    };
    let (enabled, cosmetic, wl, rules) = shared
        .read()
        .map(|g| {
            (
                g.adblock_enabled,
                g.cosmetic_filtering,
                g.whitelisted_domains.clone(),
                g.custom_block_rules.clone(),
            )
        })
        .unwrap_or((true, true, Default::default(), Vec::new()));

    ucm.remove_all_filters();
    let ucm_ptr: *mut webkit2gtk_sys::WebKitUserContentManager = ucm.to_glib_none().0;
    let ucm_key = ucm_ptr as usize;
    YT_PRUNE_SCRIPTS.with(|map| {
        if let Some(prev) = map.borrow_mut().remove(&ucm_key) {
            ucm.remove_script(&prev);
        }
    });
    COSMETIC_SCRIPTS.with(|map| {
        if let Some(prev) = map.borrow_mut().remove(&ucm_key) {
            ucm.remove_script(&prev);
        }
    });
    if !enabled {
        return;
    }

    let mut block_patterns: Vec<String> = Vec::new();
    for d in &wl {
        let clean = d.trim().to_ascii_lowercase();
        if !clean.is_empty() {
            block_patterns.push(format!("*://{clean}/*"));
            block_patterns.push(format!("*://*.{clean}/*"));
        }
    }
    let block_refs: Vec<&str> = block_patterns.iter().map(|s| s.as_str()).collect();
    let yt_script = UserScript::new(
        &AdBlocker::yt_early_prune_script(&wl),
        UserContentInjectedFrames::TopFrame,
        UserScriptInjectionTime::Start,
        &["*://youtube.com/*", "*://*.youtube.com/*"],
        &block_refs,
    );
    ucm.add_script(&yt_script);
    YT_PRUNE_SCRIPTS.with(|map| {
        map.borrow_mut().insert(ucm_key, yt_script);
    });

    // Cosmetic CSS/skipper also at document-start now (was post-load
    // run_javascript on Committed/Finished, after YouTube had already
    // initialised its ad state). Whitelisted domains are excluded both by
    // the script's own baked-in check and by block_refs here.
    if cosmetic {
        let cosmetic_script = UserScript::new(
            &AdBlocker::cosmetic_css(&wl),
            UserContentInjectedFrames::TopFrame,
            UserScriptInjectionTime::Start,
            &["http://*/*", "https://*/*"],
            &block_refs,
        );
        ucm.add_script(&cosmetic_script);
        COSMETIC_SCRIPTS.with(|map| {
            map.borrow_mut().insert(ucm_key, cosmetic_script);
        });
    }

    let store_dir = dirs::cache_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"))
        .join("PacBrowse")
        .join("content_filters");
    let _ = std::fs::create_dir_all(&store_dir);

    let Ok(c_path) = CString::new(store_dir.to_string_lossy().as_bytes()) else {
        return;
    };
    let Ok(c_id) = CString::new(filter_id_for(&wl, &rules)) else {
        return;
    };

    unsafe {
        let store = webkit2gtk_sys::webkit_user_content_filter_store_new(c_path.as_ptr());
        if store.is_null() {
            return;
        }
        glib::gobject_ffi::g_object_ref(ucm_ptr as *mut _);
        let ctx = Box::new(FilterLoadCtx {
            ucm_ptr,
            c_id: c_id.clone(),
            wl,
            rules,
        });
        webkit2gtk_sys::webkit_user_content_filter_store_load(
            store,
            c_id.as_ptr(),
            std::ptr::null_mut(),
            Some(on_filter_loaded),
            Box::into_raw(ctx) as glib::ffi::gpointer,
        );
    }
}

fn tune_web_context(wk: &webkit2gtk::WebView) {
    if CONTEXT_TUNED.swap(true, Ordering::SeqCst) {
        return;
    }
    if let Some(ctx) = WebViewExt::context(wk) {
        ctx.set_cache_model(CacheModel::DocumentBrowser);
        let mut mp = MemoryPressureSettings::new();
        mp.set_memory_limit(512);
        mp.set_strict_threshold(0.85);
        mp.set_conservative_threshold(0.65);
        mp.set_poll_interval(5.0);
        mp.set_kill_threshold(0.0);
        WebsiteDataManager::set_memory_pressure_settings(&mut mp);
    }
}

pub fn prefetch_dns(webview: &WebView, host: &str) {
    let wk = webview.webview();
    tune_web_context(&wk);
    if let Some(ctx) = WebViewExt::context(&wk) {
        ctx.prefetch_dns(host);
    }
}

pub fn install_tab_hooks(
    webview: &WebView,
    tab_id: u64,
    shared: Arc<RwLock<SharedBlockerState>>,
    proxy: EventLoopProxy<UserEvent>,
) {
    let wk = webview.webview();
    tune_web_context(&wk);

    if let Some(settings) = WebViewExt::settings(&wk) {
        settings.set_enable_smooth_scrolling(true);
        settings.set_javascript_can_open_windows_automatically(false);
        settings.set_enable_webaudio(true);
        settings.set_media_playback_requires_user_gesture(false);
        if std::env::var_os("PACBROWSE_DEBUG_CONSOLE").is_some() {
            settings.set_enable_write_console_messages_to_stdout(true);
        }
    }

    // 1. Network-level WebKit Content Blocker
    apply_content_blocker(&wk, &shared);
    apply_linux_extensions(&wk);

    // 2. Subresource counter for AdBlock badge
    let shared_req = shared.clone();
    let proxy_req = proxy.clone();
    wk.connect_resource_load_started(move |_view, _resource, request| {
        let Some(req_url) = request.uri() else {
            return;
        };
        let should_block = shared_req
            .read()
            .map(|g| {
                let page_url = g.tab_urls.get(&tab_id).map(|s| s.as_str());
                AdBlocker::should_block(
                    g.adblock_enabled,
                    req_url.as_str(),
                    page_url,
                    &g.whitelisted_domains,
                    &g.custom_block_rules,
                )
            })
            .unwrap_or(false);
        if should_block {
            let _ = proxy_req.send_event(UserEvent::AdBlocked { tab_id });
        }
    });

    // 3. Credential autofill on load (cosmetic/prune are document-start scripts)
    let shared_nav = shared.clone();
    wk.connect_load_changed(move |view, event| {
        if !matches!(event, LoadEvent::Committed | LoadEvent::Finished) {
            return;
        }
        let Some(cur_url) = view.uri() else {
            return;
        };
        let cur_str = cur_url.as_str();
        if !cur_str.starts_with("http://") && !cur_str.starts_with("https://") {
            return;
        }
        // Cosmetic CSS/skipper + YouTube prune are document-start user
        // scripts installed by apply_content_blocker, not injected here.
        if matches!(event, LoadEvent::Finished)
            && let Ok(parsed_uri) = Url::parse(cur_str)
            && let Some(host) = parsed_uri.host_str()
        {
            let host_lower = host.to_ascii_lowercase();
            let is_google_auth = host_lower == "accounts.google.com"
                || host_lower.ends_with(".google.com")
                || host_lower == "google.com"
                || host_lower.ends_with(".youtube.com")
                || host_lower == "youtube.com";
            let matched_json = shared_nav
                .read()
                .map(|g| {
                    let list: Vec<serde_json::Value> = g
                        .saved_credentials
                        .iter()
                        .filter(|(orig, _, _)| {
                            let o = orig.as_str();
                            if o.is_empty() {
                                return false;
                            }
                            if host_lower == o
                                || host_lower.ends_with(&format!(".{o}"))
                                || o.ends_with(&format!(".{host_lower}"))
                            {
                                return true;
                            }
                            is_google_auth
                                && (o == "google.com"
                                    || o.ends_with(".google.com")
                                    || o == "youtube.com"
                                    || o.ends_with(".youtube.com"))
                        })
                        .map(|(orig, u, p)| serde_json::json!({ "u": u, "p": p, "o": orig }))
                        .collect();
                    serde_json::to_string(&list).unwrap_or_else(|_| "[]".to_string())
                })
                .unwrap_or_else(|_| "[]".to_string());
            let autofill_js = format!(
                r#"(function(){{
  if(window.__pbCredHooked) return; window.__pbCredHooked = true;
  const creds = {matched_json};
  const setVal = (el, val) => {{
    if(!el) return;
    const setter = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value')?.set;
    if(setter) setter.call(el, val); else el.value = val;
    el.dispatchEvent(new Event('input', {{ bubbles: true }}));
    el.dispatchEvent(new Event('change', {{ bubbles: true }}));
  }};
  const getUserEl = () => document.querySelector('input[type="email"], input[autocomplete="username"], input[name*="user" i], input[name*="email" i], input[id*="identifier" i]');
  const getPassEl = () => document.querySelector('input[type="password"]');
  let popEl = null;
  const hidePop = () => {{ if(popEl) {{ popEl.remove(); popEl = null; }} }};
  const showPop = (anchor) => {{
    if(!creds.length || !anchor) return;
    hidePop();
    const r = anchor.getBoundingClientRect();
    if(r.width < 20 || r.height < 10) return;
    popEl = document.createElement('div');
    popEl.style.cssText = 'position:fixed;z-index:2147483647;background:#16191f;color:#e8e2d4;border:1px solid rgba(232,226,212,0.16);border-radius:4px;padding:4px;box-shadow:2px 2px 0 rgba(0,0,0,0.6);font-family:Bahnschrift,Trebuchet MS,sans-serif;font-size:13px;min-width:' + Math.max(220, Math.round(r.width)) + 'px;left:' + Math.round(r.left) + 'px;top:' + Math.round(r.bottom + 4) + 'px;';
    creds.slice(0, 6).forEach(c => {{
      const row = document.createElement('div');
      row.style.cssText = 'padding:7px 10px;border-radius:3px;cursor:pointer;display:flex;align-items:center;justify-content:space-between;gap:10px;';
      row.innerHTML = '<span>🔑 <strong>' + c.u.replace(/[<>&]/g,'') + '</strong></span><span style="opacity:0.65;font-size:11px">' + (c.o || '') + '</span>';
      row.onmouseenter = () => {{ row.style.background = 'rgba(82,184,174,0.2)'; }};
      row.onmouseleave = () => {{ row.style.background = 'transparent'; }};
      row.onmousedown = (ev) => {{
        ev.preventDefault();
        const u = getUserEl();
        const p = getPassEl();
        if(u && c.u) setVal(u, c.u);
        if(p && c.p) setVal(p, c.p);
        hidePop();
      }};
      popEl.appendChild(row);
    }});
    document.body.appendChild(popEl);
  }};
  const tryAuto = () => {{
    if(!creds.length) return;
    const c = creds[0];
    const u = getUserEl();
    const p = getPassEl();
    if(u && !u.value && c.u) setVal(u, c.u);
    if(p && !p.value && c.p) setVal(p, c.p);
  }};
  tryAuto();
  setTimeout(tryAuto, 550);
  if(creds.length) {{
    const mo = new MutationObserver(() => tryAuto());
    mo.observe(document.documentElement, {{ childList: true, subtree: true }});
    setTimeout(() => mo.disconnect(), 8000);
  }}
  document.addEventListener('focusin', (e) => {{
    const t = e.target;
    if(t && t.tagName === 'INPUT' && (t.type === 'password' || t.type === 'email' || (t.autocomplete || '').includes('user') || /user|email|identifier/i.test((t.name||'') + (t.id||'')))) {{
      showPop(t);
    }}
  }}, true);
  document.addEventListener('focusout', () => setTimeout(hidePop, 180), true);
  const capture = () => {{
    const p = getPassEl();
    const u = getUserEl() || document.querySelector('input[type="text"]');
    if(u && u.value && !p) {{
      try {{ sessionStorage.setItem('__pb_pending_user', u.value.trim()); }} catch(_){{}}
    }}
    if(p && p.value) {{
      let user = (u && u.value) ? u.value.trim() : '';
      if(!user) {{ try {{ user = sessionStorage.getItem('__pb_pending_user') || ''; }} catch(_){{}} }}
      if(user && window.ipc && window.ipc.postMessage) {{
        window.ipc.postMessage(JSON.stringify({{ type: 'save_credential', origin: location.hostname, username: user, password: p.value }}));
      }}
    }}
  }};
  document.addEventListener('submit', capture, true);
  document.addEventListener('change', (e) => {{
    if(e.target && e.target.tagName === 'INPUT') capture();
  }}, true);
}})();"#,
            );
            view.run_javascript(&autofill_js, None::<&gio::Cancellable>, |_| {});
        }
    });

    // 4. Offline / network error detection
    let proxy_fail = proxy.clone();
    wk.connect_load_failed(move |_view, _event, failing_uri, error| {
        if let Some(err) = error.kind::<webkit2gtk::NetworkError>()
            && matches!(err, webkit2gtk::NetworkError::Cancelled)
        {
            return false;
        }
        let failed_url = failing_uri.to_string();
        if !failed_url.contains("pacbrowse") && !failed_url.starts_with("about:") {
            let _ = proxy_fail.send_event(UserEvent::NavigationOffline {
                tab_id,
                failed_url,
            });
            return true;
        }
        false
    });

    // 5. NewWindowRequested -> open target="_blank" in a new PacBrowse tab (or block ad popups)
    let shared_pop = shared.clone();
    let proxy_pop = proxy.clone();
    wk.connect_create(move |view, action: &NavigationAction| {
        let target_url = action
            .request()
            .and_then(|r| r.uri())
            .map(|u| u.to_string())
            .unwrap_or_default();
        if target_url.is_empty() || target_url == "about:blank" {
            let popup = webkit2gtk::WebView::with_related_view(view);
            let popup_shared = shared_pop.clone();
            let popup_proxy = proxy_pop.clone();
            let handled = std::rc::Rc::new(std::cell::Cell::new(false));
            let handled_nav = handled.clone();
            let popup_ref = popup.clone();
            popup.connect_decide_policy(move |_pv, decision, dtype| {
                if handled_nav.get() {
                    return false;
                }
                if matches!(dtype, webkit2gtk::PolicyDecisionType::NavigationAction)
                    && let Some(nav) = decision.downcast_ref::<webkit2gtk::NavigationPolicyDecision>()
                    && let Some(act) = nav.navigation_action()
                    && let Some(req) = act.request()
                    && let Some(uri) = req.uri()
                {
                    let u = uri.to_string();
                    if u.starts_with("http://") || u.starts_with("https://") {
                        handled_nav.set(true);
                        decision.ignore();
                        let (block_popups, adblock_on, wl, rules, page_url) = popup_shared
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
                            && AdBlocker::should_block(adblock_on, &u, page_url.as_deref(), &wl, &rules)
                        {
                            let _ = popup_proxy.send_event(UserEvent::AdBlocked { tab_id });
                        } else {
                            let _ = popup_proxy.send_event(UserEvent::OpenNewTab { url: u });
                        }
                        let pv_close = popup_ref.clone();
                        glib::idle_add_local_once(move || unsafe {
                            pv_close.destroy();
                        });
                        return true;
                    }
                }
                false
            });
            return Some(popup.upcast());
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
            && AdBlocker::should_block(adblock_on, &target_url, page_url.as_deref(), &wl, &rules)
        {
            let _ = proxy_pop.send_event(UserEvent::AdBlocked { tab_id });
            return None;
        }
        let _ = proxy_pop.send_event(UserEvent::OpenNewTab { url: target_url });
        None
    });

    // 5b. HTML5 fullscreen (video / page requestFullscreen) -> the
    //     main loop's FullscreenChanged handler puts the window into
    //     true borderless fullscreen and hides the chrome; these
    //     signals are the page-request source on Linux (WebView2's
    //     ContainsFullScreenElementChanged is the Windows source).
    let proxy_fs_enter = proxy.clone();
    wk.connect_enter_fullscreen(move |_v| {
        let _ = proxy_fs_enter.send_event(UserEvent::FullscreenChanged { fullscreen: true });
        false
    });
    let proxy_fs_leave = proxy.clone();
    wk.connect_leave_fullscreen(move |_v| {
        let _ = proxy_fs_leave.send_event(UserEvent::FullscreenChanged { fullscreen: false });
        false
    });

    // 6. Download tracking (once per shared WebContext)
    if !DOWNLOAD_HOOKED.swap(true, Ordering::SeqCst)
        && let Some(ctx) = WebViewExt::context(&wk)
    {
        let proxy_dl = proxy.clone();
        ctx.connect_download_started(move |_ctx, download| {
            let url = download
                .request()
                .and_then(|r| r.uri())
                .map(|u| u.to_string())
                .unwrap_or_default();
            let seq = DL_SEQ.fetch_add(1, Ordering::Relaxed);
            let dl_id = format!("dl-{}-{seq}", chrono::Utc::now().timestamp_millis());

            ACTIVE_DOWNLOADS.with(|map| {
                map.borrow_mut().insert(dl_id.clone(), download.clone());
            });

            let received = Arc::new(std::sync::atomic::AtomicU64::new(0));
            let failed = Arc::new(AtomicBool::new(false));
            let last_emit_ms = Arc::new(std::sync::atomic::AtomicI64::new(0));

            let proxy_dest = proxy_dl.clone();
            let id_dest = dl_id.clone();
            download.connect_decide_destination(move |dl, suggested| {
                let dl_dir = dirs::download_dir().unwrap_or_else(|| std::path::PathBuf::from("."));
                let base = std::path::Path::new(suggested)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("download");
                let ext = std::path::Path::new(suggested)
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|e| format!(".{e}"))
                    .unwrap_or_default();
                let mut dest = dl_dir.join(suggested);
                let mut counter = 1usize;
                while dest.exists() {
                    dest = dl_dir.join(format!("{base} ({counter}){ext}"));
                    counter += 1;
                }
                let path_str = dest.to_string_lossy().to_string();
                let filename = dest
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("download")
                    .to_string();
                dl.set_destination(&format!("file://{path_str}"));
                let _ = proxy_dest.send_event(UserEvent::DownloadStarted {
                    id: id_dest.clone(),
                    filename,
                    url: url.clone(),
                    path: path_str,
                    total_bytes: 0,
                });
                true
            });

            let proxy_prog = proxy_dl.clone();
            let id_prog = dl_id.clone();
            let recv_prog = received.clone();
            download.connect_received_data(move |dl, chunk_len| {
                let total_recv = recv_prog.fetch_add(chunk_len, Ordering::Relaxed) + chunk_len;
                let now_ms = chrono::Utc::now().timestamp_millis();
                let prev = last_emit_ms.load(Ordering::Relaxed);
                if now_ms - prev >= 100 {
                    last_emit_ms.store(now_ms, Ordering::Relaxed);
                    let pct = dl.estimated_progress();
                    let est_total = if pct > 0.01 && pct <= 1.0 {
                        (total_recv as f64 / pct).round() as u64
                    } else {
                        0
                    };
                    let _ = proxy_prog.send_event(UserEvent::DownloadProgress {
                        id: id_prog.clone(),
                        bytes_received: total_recv,
                        total_bytes: est_total,
                    });
                }
            });

            let failed_flag = failed.clone();
            download.connect_failed(move |_dl, _err| {
                failed_flag.store(true, Ordering::Relaxed);
            });

            let proxy_fin = proxy_dl.clone();
            let id_fin = dl_id;
            let recv_fin = received;
            let failed_fin = failed;
            download.connect_finished(move |dl| {
                ACTIVE_DOWNLOADS.with(|map| {
                    map.borrow_mut().remove(&id_fin);
                });
                let is_failed = failed_fin.load(Ordering::Relaxed);
                let recv_bytes = recv_fin.load(Ordering::Relaxed);
                let dest_path = dl
                    .destination()
                    .map(|d| d.to_string())
                    .map(|s| s.strip_prefix("file://").unwrap_or(&s).to_string());
                let file_len = dest_path
                    .as_deref()
                    .and_then(|p| std::fs::metadata(p).ok())
                    .map(|m| m.len())
                    .unwrap_or(recv_bytes);
                let final_bytes = file_len.max(recv_bytes);
                let _ = proxy_fin.send_event(UserEvent::DownloadStateChanged {
                    id: id_fin.clone(),
                    status: if is_failed { "Failed" } else { "Completed" }.to_string(),
                    bytes_received: final_bytes,
                    total_bytes: final_bytes,
                    path: dest_path,
                });
            });
        });
    }
}

pub fn cancel_download(id: &str) {
    ACTIVE_DOWNLOADS.with(|map| {
        if let Some(dl) = map.borrow().get(id) {
            dl.cancel();
        }
    });
}

pub fn open_download_file(path: &str) {
    if path.trim().is_empty() {
        return;
    }
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
}

pub fn show_in_folder(path: &str) {
    if path.trim().is_empty() {
        return;
    }
    let target = std::path::Path::new(path)
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string());
    let _ = std::process::Command::new("xdg-open").arg(target).spawn();
}

pub fn refresh_adblock(webview: &WebView, shared: &Arc<RwLock<SharedBlockerState>>) {
    apply_content_blocker(&webview.webview(), shared);
}

fn find_in_path(prog: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join(prog))
        .find(|p| p.is_file())
}

/// Brings the system-wide WireGuard tunnel up/down with `wg-quick` via
/// `pkexec` (polkit agent prompt). See `platform::set_vpn`.
pub fn apply_vpn(enabled: bool, conf_path: &Path) -> Result<String, String> {
    if find_in_path("wg-quick").is_none() {
        return Err(
            "wireguard-tools is not installed. Install it once, e.g. \
             `sudo dnf install wireguard-tools` (Fedora/Bazzite) or \
             `sudo apt install wireguard-tools` (Debian/Ubuntu), then retry."
                .to_string(),
        );
    }
    let verb = if enabled { "up" } else { "down" };
    if find_in_path("pkexec").is_none() {
        return Err(format!(
            "pkexec is not available, so GridCade cannot prompt for admin rights. \
             Run `sudo wg-quick {verb} {}` in a terminal instead.",
            conf_path.display()
        ));
    }
    let out = std::process::Command::new("pkexec")
        .args(["wg-quick", verb, &conf_path.to_string_lossy()])
        .output()
        .map_err(|e| format!("Failed to run wg-quick: {e}"))?;
    if out.status.success() {
        return Ok(if enabled {
            "VPN connected — all device traffic now routes through your \
             WireGuard tunnel."
                .to_string()
        } else {
            "VPN disconnected.".to_string()
        });
    }
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let detail = combined
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .last()
        .unwrap_or("")
        .chars()
        .take(260)
        .collect::<String>();
    Err(format!(
        "wg-quick {verb} failed{} — is the config valid and wireguard-tools installed?",
        if detail.is_empty() {
            String::new()
        } else {
            format!(": {detail}")
        }
    ))
}

pub fn set_webview_color_scheme(_webview: &WebView, mode: &str) {
    if let Some(settings) = gtk::Settings::default() {
        settings.set_gtk_application_prefer_dark_theme(mode == "dark");
    }
}

pub fn bring_to_front(webview: &WebView) {
    let wk = webview.webview();
    if let Some(gdk_win) = wk.window() {
        gdk_win.raise();
    }
}

thread_local! {
    static CHROME_OVERLAY_SIZE: std::cell::Cell<(i32, i32)> = const { std::cell::Cell::new((1280, 114)) };
    static OVERLAY_ALLOC_SIZE: std::cell::Cell<(i32, i32)> = const { std::cell::Cell::new((0, 0)) };
    static CHROME_WIDGET_PTR: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static SPLIT_DIVIDER: std::cell::RefCell<Option<(gtk::EventBox, gtk::Fixed)>> = const { std::cell::RefCell::new(None) };
    static SPLIT_WIN_W: std::cell::Cell<f64> = const { std::cell::Cell::new(1280.0) };
}

unsafe extern "C" fn on_get_child_position(
    overlay: *mut gtk::ffi::GtkOverlay,
    widget: *mut gtk::ffi::GtkWidget,
    allocation: *mut gdk::ffi::GdkRectangle,
    _user_data: glib::ffi::gpointer,
) -> glib::ffi::gboolean {
    if widget as usize == CHROME_WIDGET_PTR.with(|c| c.get()) && !allocation.is_null() {
        let (w, h) = CHROME_OVERLAY_SIZE.with(|c| c.get());
        let ov_w = if overlay.is_null() {
            0
        } else {
            unsafe { gtk::ffi::gtk_widget_get_allocated_width(overlay as *mut gtk::ffi::GtkWidget) }
        };
        let actual_w = if ov_w > 1 { ov_w } else { w.max(1) };
        unsafe {
            (*allocation).x = 0;
            (*allocation).y = 0;
            (*allocation).width = actual_w;
            (*allocation).height = h.max(1);
        }
        return 1;
    }
    0
}

pub fn setup_overlay_containers(
    vbox: &gtk::Box,
    proxy: EventLoopProxy<UserEvent>,
) -> (gtk::Container, gtk::Container) {
    let overlay = gtk::Overlay::new();
    let tab_fixed = gtk::Fixed::new();
    let tab_viewport = gtk::Viewport::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
    tab_viewport.set_shadow_type(gtk::ShadowType::None);
    tab_viewport.add(&tab_fixed);
    let tab_scroll = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
    tab_scroll.set_policy(gtk::PolicyType::External, gtk::PolicyType::External);
    tab_scroll.set_shadow_type(gtk::ShadowType::None);
    tab_scroll.add(&tab_viewport);
    let chrome_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
    chrome_box.set_valign(gtk::Align::Start);
    CHROME_WIDGET_PTR.with(|c| c.set(chrome_box.as_ptr() as usize));

    overlay.add(&tab_scroll);
    overlay.add_overlay(&chrome_box);
    vbox.pack_start(&overlay, true, true, 0);

    let proxy_alloc = proxy.clone();
    overlay.connect_size_allocate(move |_ov, alloc| {
        let w = alloc.width();
        let h = alloc.height();
        if w > 1 && h > 1 {
            let prev = OVERLAY_ALLOC_SIZE.with(|c| c.replace((w, h)));
            if prev != (w, h) {
                let _ = proxy_alloc.send_event(UserEvent::Relayout);
            }
        }
    });

    // Draggable 6px vertical split-screen divider inside tab_fixed
    let divider = gtk::EventBox::new();
    divider.set_visible_window(true);
    divider.add_events(
        gdk::EventMask::BUTTON_PRESS_MASK
            | gdk::EventMask::BUTTON_RELEASE_MASK
            | gdk::EventMask::POINTER_MOTION_MASK,
    );
    let css = gtk::CssProvider::new();
    let _ = css.load_from_data(
        b"eventbox { background: #0e1014; border-left: 1px solid rgba(232,226,212,0.16); border-right: 1px solid rgba(232,226,212,0.16); } eventbox:hover { background: #52b8ae; }",
    );
    divider
        .style_context()
        .add_provider(&css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    divider.connect_realize(|w| {
        if let Some(gw) = w.window() {
            let disp = gw.display();
            if let Some(cur) = gdk::Cursor::from_name(&disp, "col-resize") {
                gw.set_cursor(Some(&cur));
            }
        }
    });
    let dragging = std::rc::Rc::new(std::cell::Cell::new(false));
    let drag_press = dragging.clone();
    divider.connect_button_press_event(move |_w, _ev| {
        drag_press.set(true);
        glib::Propagation::Stop
    });
    let drag_rel = dragging.clone();
    divider.connect_button_release_event(move |_w, _ev| {
        drag_rel.set(false);
        glib::Propagation::Stop
    });
    let tab_fixed_ref = tab_fixed.clone();
    divider.connect_motion_notify_event(move |_w, ev| {
        if !dragging.get() {
            return glib::Propagation::Proceed;
        }
        let win_w = SPLIT_WIN_W.with(|c| c.get()).max(320.0);
        let win_x = tab_fixed_ref
            .toplevel()
            .and_then(|t| t.window())
            .map(|gw| gw.origin().1 as f64)
            .unwrap_or(0.0);
        let rel_x = ev.root().0 - win_x;
        let ratio = (rel_x / win_w).clamp(0.2, 0.8);
        let _ = proxy.send_event(UserEvent::ResizeSplit { ratio });
        glib::Propagation::Stop
    });
    divider.set_size_request(6, 100);
    tab_fixed.put(&divider, 0, 0);

    let sig = CString::new("get-child-position").unwrap();
    let overlay_ptr: *mut gtk::ffi::GtkOverlay = overlay.to_glib_none().0;
    unsafe {
        let cb: unsafe extern "C" fn(
            *mut gtk::ffi::GtkOverlay,
            *mut gtk::ffi::GtkWidget,
            *mut gdk::ffi::GdkRectangle,
            glib::ffi::gpointer,
        ) -> glib::ffi::gboolean = on_get_child_position;
        glib::gobject_ffi::g_signal_connect_data(
            overlay_ptr as *mut glib::gobject_ffi::GObject,
            sig.as_ptr(),
            Some(std::mem::transmute::<_, unsafe extern "C" fn()>(cb)),
            std::ptr::null_mut(),
            None,
            0,
        );
    }

    overlay.show_all();
    divider.hide();
    SPLIT_DIVIDER.with(|cell| {
        *cell.borrow_mut() = Some((divider, tab_fixed.clone()));
    });
    (
        chrome_box.upcast::<gtk::Container>(),
        tab_fixed.upcast::<gtk::Container>(),
    )
}

pub fn update_split_divider(visible: bool, x: f64, y: f64, h: f64, win_w: f64) {
    SPLIT_WIN_W.with(|c| c.set(win_w));
    SPLIT_DIVIDER.with(|cell| {
        if let Some((ref divider, ref tab_fixed)) = *cell.borrow() {
            if visible {
                divider.set_size_request(6, h.round().max(40.0) as i32);
                tab_fixed.move_(divider, x.round() as i32, y.round() as i32);
                divider.show();
            } else {
                divider.hide();
            }
        }
    });
}

pub fn window_logical_size(window: &tao::window::Window) -> (f64, f64) {
    let scale = window.scale_factor();
    let phys = window.inner_size();
    let win_w = (phys.width as f64 / scale).max(320.0);
    let win_h = (phys.height as f64 / scale).max(240.0);
    let alloc = OVERLAY_ALLOC_SIZE.with(|c| c.get());
    if alloc.0 > 1 && alloc.1 > 1 {
        return (win_w.min(alloc.0 as f64).max(320.0), win_h.min(alloc.1 as f64).max(240.0));
    }
    (win_w, win_h)
}

pub fn sync_chrome_overlay_size(chrome: &WebView, width: f64, height: f64, chrome_h: u32, dropdown_rect: Option<(f64,f64,f64,f64)>) {
    let wk = chrome.webview();
    let w = width.round().max(1.0) as i32;
    let h = height.round().max(1.0) as i32;
    CHROME_OVERLAY_SIZE.with(|c| c.set((w, h)));
    wk.set_size_request(-1, h);
    let shape_w = wk
        .parent()
        .and_then(|p| p.parent())
        .map(|ov| ov.allocated_width())
        .filter(|aw| *aw > 1)
        .unwrap_or(w);

    // When a dropdown is open, the transparent chrome overlay expands over the page.
    // Shaping to only the top bar + dropdown rect keeps the menu visible while letting
    // the page WebView show through the rest, avoiding transparent-clear flicker.
    let top_h = (chrome_h as i32).max(1).min(h);
    let mut region = gtk::cairo::Region::create_rectangle(&gtk::cairo::RectangleInt::new(
        0, 0, shape_w, top_h,
    ));
    if let Some((dx, dy, dw, dh)) = dropdown_rect {
        let x = dx.floor().max(0.0) as i32;
        let y = dy.floor().max(0.0) as i32;
        let rw = dw.ceil().max(1.0) as i32;
        let rh = dh.ceil().max(1.0) as i32;
        let y = y.min(h.saturating_sub(1));
        let rw = rw.min(shape_w.saturating_sub(x));
        let rh = rh.min(h.saturating_sub(y));
        if rw > 0 && rh > 0 {
            let dr = gtk::cairo::RectangleInt::new(x, y, rw, rh);
            let _ = region.union_rectangle(&dr);
        }
    } else if h > top_h {
        // Fallback for callers that don't send a rect: preserve the full-width strip.
        let dr = gtk::cairo::RectangleInt::new(0, top_h, shape_w, h - top_h);
        let _ = region.union_rectangle(&dr);
    }

    if wk.has_window() {
        wk.shape_combine_region(Some(&region));
        wk.input_shape_combine_region(Some(&region));
    }
    if let Some(gw) = wk.window() {
        gw.shape_combine_region(Some(&region), 0, 0);
        gw.input_shape_combine_region(&region, 0, 0);
    }
    if let Some(parent) = wk.parent() {
        parent.set_size_request(-1, h);
        if parent.has_window() {
            parent.shape_combine_region(Some(&region));
            parent.input_shape_combine_region(Some(&region));
        }
        if let Some(gw) = parent.window() {
            gw.shape_combine_region(Some(&region), 0, 0);
            gw.input_shape_combine_region(&region, 0, 0);
        }
        parent.queue_resize();
        if let Some(overlay) = parent.parent() {
            overlay.queue_resize();
        }
    }
    wk.queue_resize();
}

pub fn set_chrome_overlay_visible(chrome: &WebView, visible: bool) {
    let wk = chrome.webview();
    if visible {
        wk.show();
        if let Some(parent) = wk.parent() {
            parent.show();
        }
    } else {
        wk.hide();
        if let Some(parent) = wk.parent() {
            parent.hide();
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct LinuxExtensionRecord {
    id: String,
    name: String,
    version: String,
    path: String,
    enabled: bool,
    has_content_scripts: bool,
    has_background: bool,
    has_side_panel: bool,
    has_action: bool,
}

fn linux_extensions_state_file() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("PacBrowse")
        .join("extensions_linux.json")
}

fn load_linux_records() -> Vec<LinuxExtensionRecord> {
    let path = linux_extensions_state_file();
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_linux_records(records: &[LinuxExtensionRecord]) {
    let path = linux_extensions_state_file();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(records) {
        let _ = std::fs::write(&path, json);
    }
}

fn to_browser_ext_info(rec: &LinuxExtensionRecord) -> BrowserExtensionInfo {
    let (mode, note) = if rec.has_content_scripts {
        if rec.has_background || rec.has_side_panel || rec.has_action {
            (
                "content_scripts".to_string(),
                "Content scripts active on matching pages; Chrome background/sidePanel APIs require Windows or Chromium.".to_string(),
            )
        } else {
            (
                "content_scripts".to_string(),
                "Content scripts & styles active on matching pages.".to_string(),
            )
        }
    } else {
        (
            "unsupported_apis".to_string(),
            "Uses Chrome background/sidePanel/action APIs not supported by WebKit2GTK 4.1 on Linux.".to_string(),
        )
    };
    let mut info = BrowserExtensionInfo {
        id: rec.id.clone(),
        name: rec.name.clone(),
        enabled: rec.enabled,
        version: rec.version.clone(),
        mode,
        note,
        description: String::new(),
        icon_data_uri: String::new(),
        popup_path: String::new(),
        options_page: String::new(),
        side_panel_path: String::new(),
        pinned: false,
    };
    // Linux records know their on-disk folder, so the UI details
    // (description, icon, popup, options) come straight from it.
    crate::platform::enrich_extension_info(&mut info, Path::new(&rec.path));
    info
}

fn all_browser_ext_infos(records: &[LinuxExtensionRecord]) -> Vec<BrowserExtensionInfo> {
    records.iter().map(to_browser_ext_info).collect()
}

fn record_from_manifest(
    id: String,
    unpacked_dir: &Path,
    info: &ExtensionManifestInfo,
    enabled: bool,
) -> LinuxExtensionRecord {
    LinuxExtensionRecord {
        id,
        name: info.name.clone(),
        version: info.version.clone(),
        path: unpacked_dir.to_string_lossy().to_string(),
        enabled,
        has_content_scripts: !info.content_scripts.is_empty(),
        has_background: info.has_background,
        has_side_panel: info.has_side_panel,
        has_action: info.has_action,
    }
}

fn expand_match_pattern(pat: &str) -> Vec<String> {
    let p = pat.trim();
    if p == "<all_urls>" {
        return vec!["http://*/*".to_string(), "https://*/*".to_string()];
    }
    if let Some(rest) = p.strip_prefix("*://") {
        return vec![format!("http://{rest}"), format!("https://{rest}")];
    }
    if p.starts_with("http://") || p.starts_with("https://") {
        return vec![p.to_string()];
    }
    Vec::new()
}

fn safe_ext_file(ext_dir: &Path, rel: &str) -> Option<String> {
    let clean_rel = rel.trim_start_matches('/');
    if clean_rel.contains("..") {
        return None;
    }
    let full = ext_dir.join(clean_rel);
    if !full.is_file() {
        return None;
    }
    std::fs::read_to_string(&full).ok()
}

fn build_linux_ext_shim(ext_id: &str, ext_name: &str, ext_ver: &str, locales_json: &str) -> String {
    let id_json = serde_json::to_string(ext_id).unwrap_or_else(|_| "\"ext\"".to_string());
    let name_json = serde_json::to_string(ext_name).unwrap_or_else(|_| "\"Extension\"".to_string());
    let ver_json = serde_json::to_string(ext_ver).unwrap_or_else(|_| "\"1.0\"".to_string());
    format!(
        r#"const __pbMsgs = {locales_json};
const __pbPrefix = "__pb_ext_" + {id_json} + "_";
const __pbStorageArea = {{
    get: function(keys, cb) {{
        const out = {{}};
        try {{
            if (keys == null) {{
                for (let i = 0; i < localStorage.length; i++) {{
                    const k = localStorage.key(i);
                    if (k && k.startsWith(__pbPrefix)) {{
                        out[k.slice(__pbPrefix.length)] = JSON.parse(localStorage.getItem(k));
                    }}
                }}
            }} else if (typeof keys === "string") {{
                const raw = localStorage.getItem(__pbPrefix + keys);
                if (raw !== null) out[keys] = JSON.parse(raw);
            }} else if (Array.isArray(keys)) {{
                keys.forEach(k => {{
                    const raw = localStorage.getItem(__pbPrefix + k);
                    if (raw !== null) out[k] = JSON.parse(raw);
                }});
            }} else if (typeof keys === "object") {{
                Object.keys(keys).forEach(k => {{
                    const raw = localStorage.getItem(__pbPrefix + k);
                    out[k] = raw !== null ? JSON.parse(raw) : keys[k];
                }});
            }}
        }} catch (_) {{}}
        if (typeof cb === "function") cb(out);
        return Promise.resolve(out);
    }},
    set: function(items, cb) {{
        try {{
            if (items && typeof items === "object") {{
                Object.keys(items).forEach(k => {{
                    localStorage.setItem(__pbPrefix + k, JSON.stringify(items[k]));
                }});
            }}
        }} catch (_) {{}}
        if (typeof cb === "function") cb();
        return Promise.resolve();
    }},
    remove: function(keys, cb) {{
        try {{
            (Array.isArray(keys) ? keys : [keys]).forEach(k => localStorage.removeItem(__pbPrefix + k));
        }} catch (_) {{}}
        if (typeof cb === "function") cb();
        return Promise.resolve();
    }},
    clear: function(cb) {{
        if (typeof cb === "function") cb();
        return Promise.resolve();
    }}
}};
const __pbNoopEvent = {{ addListener: function() {{}}, removeListener: function() {{}}, hasListener: function() {{ return false; }} }};
const chrome = Object.assign({{}}, window.chrome || {{}}, {{
    runtime: {{
        id: {id_json},
        getManifest: function() {{ return {{ name: {name_json}, version: {ver_json} }}; }},
        getURL: function(p) {{ return String(p || ""); }},
        sendMessage: function() {{ return Promise.resolve(undefined); }},
        onMessage: __pbNoopEvent,
        lastError: null
    }},
    i18n: {{
        getMessage: function(k) {{
            const e = __pbMsgs && (__pbMsgs[k] || __pbMsgs[Object.keys(__pbMsgs || {{}}).find(x => x.toLowerCase() === String(k).toLowerCase())]);
            return (e && e.message) ? e.message : "";
        }},
        getUILanguage: function() {{ return navigator.language || "en"; }}
    }},
    storage: {{
        local: __pbStorageArea,
        sync: __pbStorageArea,
        session: __pbStorageArea,
        onChanged: __pbNoopEvent
    }}
}});"#
    )
}

fn apply_linux_extensions(wk: &webkit2gtk::WebView) {
    let Some(ucm) = wk.user_content_manager() else {
        return;
    };
    let ucm_ptr: *mut webkit2gtk_sys::WebKitUserContentManager = ucm.to_glib_none().0;
    let ucm_key = ucm_ptr as usize;

    EXT_SCRIPTS.with(|map| {
        if let Some(prev) = map.borrow_mut().remove(&ucm_key) {
            for s in prev {
                ucm.remove_script(&s);
            }
        }
    });
    EXT_STYLES.with(|map| {
        if let Some(prev) = map.borrow_mut().remove(&ucm_key) {
            for st in prev {
                ucm.remove_style_sheet(&st);
            }
        }
    });

    let records = load_linux_records();
    let mut new_scripts = Vec::new();
    let mut new_styles = Vec::new();

    for rec in records {
        if !rec.enabled || !rec.has_content_scripts {
            continue;
        }
        let ext_dir = PathBuf::from(&rec.path);
        let Ok(manifest) = parse_manifest(&ext_dir, &rec.id) else {
            continue;
        };
        let locales_json = load_locales_json(&ext_dir);
        let shim = build_linux_ext_shim(&rec.id, &manifest.name, &manifest.version, &locales_json);

        for rule in manifest.content_scripts {
            let mut allow_list: Vec<String> = rule
                .matches
                .iter()
                .flat_map(|m| expand_match_pattern(m))
                .collect();
            allow_list.sort();
            allow_list.dedup();
            if allow_list.is_empty() {
                continue;
            }
            let mut block_list: Vec<String> = rule
                .exclude_matches
                .iter()
                .flat_map(|m| expand_match_pattern(m))
                .collect();
            block_list.push("pacbrowse://*".to_string());
            block_list.push("pacbrowse-chrome://*".to_string());
            block_list.push("http://pacbrowse.*/*".to_string());
            block_list.push("https://pacbrowse.*/*".to_string());

            let allow_refs: Vec<&str> = allow_list.iter().map(|s| s.as_str()).collect();
            let block_refs: Vec<&str> = block_list.iter().map(|s| s.as_str()).collect();
            let frames = if rule.all_frames {
                UserContentInjectedFrames::AllFrames
            } else {
                UserContentInjectedFrames::TopFrame
            };
            let inj_time = if rule.run_at == "document_start" {
                UserScriptInjectionTime::Start
            } else {
                UserScriptInjectionTime::End
            };

            for css_rel in &rule.css {
                if let Some(css_src) = safe_ext_file(&ext_dir, css_rel) {
                    let sheet = UserStyleSheet::new(
                        &css_src,
                        frames,
                        UserStyleLevel::User,
                        &allow_refs,
                        &block_refs,
                    );
                    ucm.add_style_sheet(&sheet);
                    new_styles.push(sheet);
                }
            }

            if !rule.js.is_empty() {
                let mut combined_js = String::from("(function(){\n");
                combined_js.push_str(&shim);
                combined_js.push('\n');
                let mut has_any = false;
                for js_rel in &rule.js {
                    if let Some(js_src) = safe_ext_file(&ext_dir, js_rel) {
                        combined_js.push_str(&js_src);
                        combined_js.push('\n');
                        has_any = true;
                    }
                }
                combined_js.push_str("})();");
                if has_any {
                    let script = UserScript::new(
                        &combined_js,
                        frames,
                        inj_time,
                        &allow_refs,
                        &block_refs,
                    );
                    ucm.add_script(&script);
                    new_scripts.push(script);
                }
            }
        }
    }

    EXT_SCRIPTS.with(|map| {
        map.borrow_mut().insert(ucm_key, new_scripts);
    });
    EXT_STYLES.with(|map| {
        map.borrow_mut().insert(ucm_key, new_styles);
    });
}

pub fn refresh_extensions(webview: &WebView) {
    let wk = webview.webview();
    apply_linux_extensions(&wk);
}

pub fn sync_extensions_folder(_webview: &WebView, dir: &Path, proxy: EventLoopProxy<UserEvent>) {
    let _ = std::fs::create_dir_all(dir);
    let mut records = load_linux_records();
    let mut changed = false;

    // Prune deleted directories and re-parse existing ones
    let before = records.len();
    records.retain(|r| Path::new(&r.path).join("manifest.json").exists());
    if records.len() != before {
        changed = true;
    }

    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() || !path.join("manifest.json").exists() {
                continue;
            }
            let path_str = path.to_string_lossy().to_string();
            if records.iter().any(|r| r.path == path_str) {
                continue;
            }
            let fallback_id = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("extension")
                .to_string();
            if let Ok(info) = parse_manifest(&path, &fallback_id) {
                records.push(record_from_manifest(fallback_id, &path, &info, true));
                changed = true;
            }
        }
    }
    if changed {
        save_linux_records(&records);
    }
    let _ = proxy.send_event(UserEvent::ExtensionsUpdated(all_browser_ext_infos(&records)));
}

pub fn list_extensions(_webview: &WebView, proxy: EventLoopProxy<UserEvent>) {
    let records = load_linux_records();
    let _ = proxy.send_event(UserEvent::ExtensionsUpdated(all_browser_ext_infos(&records)));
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
    let folder_name = folder
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("extension")
        .to_string();
    let target_dir = if folder.starts_with(extensions_dir) {
        folder.to_path_buf()
    } else {
        let _ = std::fs::create_dir_all(extensions_dir);
        let dest = extensions_dir.join(&folder_name);
        if dest.exists() {
            let _ = std::fs::remove_dir_all(&dest);
        }
        if let Err(e) = copy_dir_recursive(folder, &dest) {
            let _ = proxy.send_event(UserEvent::ExtensionStatus {
                ok: false,
                message: format!("Could not copy extension folder: {e}"),
            });
            return;
        }
        dest
    };
    match parse_manifest(&target_dir, &folder_name) {
        Ok(info) => register_unpacked_extension(webview, &folder_name, &target_dir, &info, proxy),
        Err(e) => {
            let _ = proxy.send_event(UserEvent::ExtensionStatus { ok: false, message: e });
        }
    }
}

pub fn register_unpacked_extension(
    _webview: &WebView,
    id: &str,
    unpacked_dir: &Path,
    info: &ExtensionManifestInfo,
    proxy: EventLoopProxy<UserEvent>,
) {
    let mut records = load_linux_records();
    let rec = record_from_manifest(id.to_string(), unpacked_dir, info, true);
    if let Some(existing) = records.iter_mut().find(|r| r.id == id) {
        *existing = rec.clone();
    } else {
        records.push(rec.clone());
    }
    save_linux_records(&records);

    let msg = if !info.content_scripts.is_empty() {
        if info.has_background || info.has_side_panel || info.has_action {
            format!(
                "Installed '{}' (content scripts active; Chrome sidePanel/background APIs require Windows/Chromium).",
                info.name
            )
        } else {
            format!("Installed '{}' (content scripts active).", info.name)
        }
    } else {
        format!(
            "Unpacked '{}', but it relies on Chrome background/sidePanel/action APIs not supported by WebKit2GTK 4.1 on Linux.",
            info.name
        )
    };

    let _ = proxy.send_event(UserEvent::ExtensionStatus {
        ok: !info.content_scripts.is_empty(),
        message: msg,
    });
    let _ = proxy.send_event(UserEvent::ExtensionsUpdated(all_browser_ext_infos(&records)));
}

pub fn set_extension_enabled(
    _webview: &WebView,
    id: &str,
    enabled: bool,
    proxy: EventLoopProxy<UserEvent>,
) {
    let mut records = load_linux_records();
    if let Some(rec) = records.iter_mut().find(|r| r.id == id) {
        rec.enabled = enabled;
        save_linux_records(&records);
    }
    let _ = proxy.send_event(UserEvent::ExtensionsUpdated(all_browser_ext_infos(&records)));
}

pub fn remove_extension(_webview: &WebView, id: &str, proxy: EventLoopProxy<UserEvent>) {
    let mut records = load_linux_records();
    let ext_root = extensions_dir_path();
    if let Some(pos) = records.iter().position(|r| r.id == id) {
        let removed = records.remove(pos);
        let p = PathBuf::from(&removed.path);
        if p.starts_with(&ext_root) {
            let _ = std::fs::remove_dir_all(&p);
        }
        save_linux_records(&records);
    }
    let _ = proxy.send_event(UserEvent::ExtensionsUpdated(all_browser_ext_infos(&records)));
}
