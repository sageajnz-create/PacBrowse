use crate::adblock::AdBlocker;
use crate::events::UserEvent;
use crate::platform::SharedBlockerState;
use gio::glib::translate::ToGlibPtr;
use std::ffi::CString;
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
    WebContextExt, WebViewExt, WebsiteDataManager,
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
}

fn is_whitelisted(page_url: &str, whitelisted: &std::collections::HashSet<String>) -> bool {
    if whitelisted.is_empty() {
        return false;
    }
    let Ok(parsed) = Url::parse(page_url) else {
        return false;
    };
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let host_lower = host.to_ascii_lowercase();
    if whitelisted.contains(&host_lower) {
        return true;
    }
    let mut rest = host_lower.as_str();
    while let Some(pos) = rest.find('.') {
        rest = &rest[pos + 1..];
        if whitelisted.contains(rest) {
            return true;
        }
    }
    false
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
    let (enabled, wl, rules) = shared
        .read()
        .map(|g| {
            (
                g.adblock_enabled,
                g.whitelisted_domains.clone(),
                g.custom_block_rules.clone(),
            )
        })
        .unwrap_or((true, Default::default(), Vec::new()));

    ucm.remove_all_filters();
    let ucm_ptr: *mut webkit2gtk_sys::WebKitUserContentManager = ucm.to_glib_none().0;
    let ucm_key = ucm_ptr as usize;
    YT_PRUNE_SCRIPTS.with(|map| {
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
        AdBlocker::yt_early_prune_script(),
        UserContentInjectedFrames::TopFrame,
        UserScriptInjectionTime::Start,
        &["*://youtube.com/*", "*://*.youtube.com/*"],
        &block_refs,
    );
    ucm.add_script(&yt_script);
    YT_PRUNE_SCRIPTS.with(|map| {
        map.borrow_mut().insert(ucm_key, yt_script);
    });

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

    // 3. Cosmetic AdBlock CSS + YouTube ad-skipper injection on load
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
        let should_inject = shared_nav
            .read()
            .map(|g| {
                g.adblock_enabled
                    && g.cosmetic_filtering
                    && !is_whitelisted(cur_str, &g.whitelisted_domains)
            })
            .unwrap_or(false);
        if should_inject {
            view.run_javascript(
                AdBlocker::cosmetic_css(),
                None::<&gio::Cancellable>,
                |_| {},
            );
        }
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
    popEl.style.cssText = 'position:fixed;z-index:2147483647;background:#0f172a;color:#f8fafc;border:1px solid rgba(96,165,250,0.55);border-radius:10px;padding:4px;box-shadow:0 12px 32px rgba(0,0,0,0.75);font-family:system-ui,sans-serif;font-size:13px;min-width:' + Math.max(220, Math.round(r.width)) + 'px;left:' + Math.round(r.left) + 'px;top:' + Math.round(r.bottom + 4) + 'px;';
    creds.slice(0, 6).forEach(c => {{
      const row = document.createElement('div');
      row.style.cssText = 'padding:7px 10px;border-radius:7px;cursor:pointer;display:flex;align-items:center;justify-content:space-between;gap:10px;';
      row.innerHTML = '<span>🔑 <strong>' + c.u.replace(/[<>&]/g,'') + '</strong></span><span style="opacity:0.65;font-size:11px">' + (c.o || '') + '</span>';
      row.onmouseenter = () => {{ row.style.background = 'rgba(59,130,246,0.28)'; }};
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

    // 5b. HTML5 Video Fullscreen -> hide browser chrome overlay so video truly fills the screen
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
        b"eventbox { background: #1e293b; border-left: 1px solid #334155; border-right: 1px solid #334155; } eventbox:hover { background: #ffd700; }",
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

pub fn sync_chrome_overlay_size(chrome: &WebView, width: f64, height: f64) {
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
    let rect = gtk::cairo::RectangleInt::new(0, 0, shape_w, h);
    let region = gtk::cairo::Region::create_rectangle(&rect);
    if wk.has_window() {
        wk.input_shape_combine_region(Some(&region));
    }
    if let Some(gw) = wk.window() {
        gw.input_shape_combine_region(&region, 0, 0);
    }
    if let Some(parent) = wk.parent() {
        parent.set_size_request(-1, h);
        if parent.has_window() {
            parent.input_shape_combine_region(Some(&region));
        }
        if let Some(gw) = parent.window() {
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
