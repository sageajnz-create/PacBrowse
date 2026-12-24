use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::OnceLock;
use url::Url;

/// Built-in high-confidence ad, tracker, and popup domains.
const BLOCKED_DOMAINS: &[&str] = &[
    // Google Ads & Tracking
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "adservice.google.com",
    "pagead2.googlesyndication.com",
    "tpc.googlesyndication.com",
    "www.google-analytics.com",
    "google-analytics.com",
    "analytics.google.com",
    "googletagmanager.com",
    "googletagservices.com",
    "ads.youtube.com",
    "ade.googlesyndication.com",
    "2mdn.net",
    "s0.2mdn.net",
    // Major Ad Networks & Exchanges
    "adnxs.com",
    "adsrvr.org",
    "amazon-adsystem.com",
    "criteo.com",
    "criteo.net",
    "outbrain.com",
    "taboola.com",
    "pubmatic.com",
    "rubiconproject.com",
    "openx.net",
    "casalemedia.com",
    "indexww.com",
    "lijit.com",
    "rlcdn.com",
    "sharethrough.com",
    "smartadserver.com",
    "sovrn.com",
    "spotxchange.com",
    "teads.tv",
    "triplelift.com",
    "yieldmo.com",
    "33across.com",
    "advertising.com",
    "adroll.com",
    "adform.net",
    "adtechus.com",
    "bidswitch.net",
    "contextweb.com",
    "conversantmedia.com",
    "media.net",
    "mgid.com",
    "revcontent.com",
    "zergnet.com",
    "zemanta.com",
    "gumgum.com",
    "kargo.com",
    "nativo.com",
    "undertone.com",
    "vibrantmedia.com",
    // Popups & Aggressive Ads
    "popads.net",
    "popcash.net",
    "propellerads.com",
    "adsterra.com",
    "exoclick.com",
    "juicyads.com",
    "trafficjunky.net",
    "hilltopads.net",
    "clickadu.com",
    // Social & Analytics Trackers
    "scorecardresearch.com",
    "quantserve.com",
    "quantcount.com",
    "comscore.com",
    "chartbeat.com",
    "hotjar.com",
    "mouseflow.com",
    "fullstory.com",
    "crazyegg.com",
    "mixpanel.com",
    "segment.io",
    "segment.com",
    "amplitude.com",
    "omtrdc.net",
    "demdex.net",
    "krxd.net",
    "bluekai.com",
    "exelator.com",
    "eyeota.net",
    "addthis.com",
    "sharethis.com",
    "ads.twitter.com",
    "analytics.twitter.com",
    "ads-api.twitter.com",
    "analytics.tiktok.com",
    "ads.tiktok.com",
    "ads.linkedin.com",
    "px.ads.linkedin.com",
    "snap.licdn.com",
    "tr.snapchat.com",
    "sc-static.net",
    "bat.bing.com",
    "ad.yahoo.com",
    "ads.yahoo.com",
    "gemini.yahoo.com",
    "moatads.com",
    "doubleverify.com",
    "iasds01.com",
    "adsafeprotected.com",
];

/// High-confidence URL substrings for ad scripts & pixels.
const BLOCKED_PATH_PATTERNS: &[&str] = &[
    "/pagead/",
    "/adserver/",
    "/adservice/",
    "/adsense/",
    "/adsystem/",
    "/ptracking",
    "/api/stats/ads",
    "/api/stats/atr",
    "/youtubei/v1/player/ad_break",
    "/get_midroll_info",
    // NOTE: no "&oad=" here any more. YouTube's differential network probe
    // (a.b_) compares a ctier=L-modified googlevideo media URL against the
    // same URL unmodified; locally short-circuiting the oad= variant while
    // the base URL hits the network is itself a detection signal.
    "adformat=",
    "facebook.com/tr?",
    "connect.facebook.net/signals/",
    "/prebid.js",
    "/prebid.min.js",
    "/gpt.js",
    "/show_ads.js",
    "/adsbygoogle.js",
];

#[cfg(target_os = "linux")]
fn regex_escape_basic(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if matches!(ch, '.' | '?' | '+' | '*' | '^' | '$' | '(' | ')' | '[' | ']' | '{' | '}' | '|' | '\\') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

thread_local! {
    /// One-entry cache: dozens of resource requests share the same top-level
    /// page, so the page URL is parsed (and its host lowercased) once per
    /// navigation instead of on every request.
    static PAGE_HOST_CACHE: RefCell<Option<(String, Option<String>, bool)>> = const { RefCell::new(None) };
}

fn is_youtube_host(host: &str) -> bool {
    host == "youtube.com"
        || host.ends_with(".youtube.com")
        || host == "youtube-nocookie.com"
        || host.ends_with(".youtube-nocookie.com")
}

fn with_cached_page<R>(page_url: &str, f: impl FnOnce(Option<&str>, bool) -> R) -> R {
    PAGE_HOST_CACHE.with(|cache| {
        let mut c = cache.borrow_mut();
        let fresh = !matches!(c.as_ref(), Some((url, _, _)) if url == page_url);
        if fresh {
            let host = Url::parse(page_url)
                .ok()
                .and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase()));
            let is_yt = host.as_deref().is_some_and(is_youtube_host);
            *c = Some((page_url.to_string(), host, is_yt));
        }
        match c.as_ref() {
            Some((_, host, is_yt)) => f(host.as_deref(), *is_yt),
            None => f(None, false),
        }
    })
}

fn page_is_youtube(page_url: &str) -> bool {
    with_cached_page(page_url, |_, is_yt| is_yt)
}

fn page_host_is_whitelisted(page_url: &str, whitelisted: &HashSet<String>) -> bool {
    with_cached_page(page_url, |host, _| {
        host.is_some_and(|h| domain_matches_owned(h, whitelisted))
    })
}

/// Trims, lowercases and drops blank/comment rules. Store the result once
/// (e.g. in `SharedBlockerState`) so the per-request hot path never has to
/// re-normalize the same rules on every request.
/// Serializes a whitelist as a sorted JSON string array for baking into
/// injected scripts (which cannot read live Rust state at document-start).
fn whitelist_json(whitelisted_domains: &HashSet<String>) -> String {
    let mut wl: Vec<String> = whitelisted_domains
        .iter()
        .map(|d| d.trim().to_ascii_lowercase())
        .filter(|d| !d.is_empty())
        .collect();
    wl.sort();
    wl.dedup();
    serde_json::to_string(&wl).unwrap_or_else(|_| "[]".to_string())
}

pub fn normalize_custom_rules(rules: &[String]) -> Vec<String> {
    rules
        .iter()
        .map(|r| r.trim().to_ascii_lowercase())
        .filter(|r| !r.is_empty() && !r.starts_with('!') && !r.starts_with('#'))
        .collect()
}

static BLOCKED_DOMAIN_SET: OnceLock<HashSet<&'static str>> = OnceLock::new();

fn blocked_domain_set() -> &'static HashSet<&'static str> {
    BLOCKED_DOMAIN_SET.get_or_init(|| BLOCKED_DOMAINS.iter().copied().collect())
}

fn domain_matches_set(host: &str, set: &HashSet<&'static str>) -> bool {
    if set.contains(host) {
        return true;
    }
    let mut rest = host;
    while let Some(pos) = rest.find('.') {
        rest = &rest[pos + 1..];
        if set.contains(rest) {
            return true;
        }
    }
    false
}

fn domain_matches_owned(host: &str, set: &HashSet<String>) -> bool {
    if set.contains(host) {
        return true;
    }
    let mut rest = host;
    while let Some(pos) = rest.find('.') {
        rest = &rest[pos + 1..];
        if set.contains(rest) {
            return true;
        }
    }
    false
}

pub struct AdBlocker;

impl AdBlocker {
    /// Returns true if `request_url` should be blocked when `page_url` is the top-level document.
    pub fn should_block(
        enabled: bool,
        request_url: &str,
        page_url: Option<&str>,
        whitelisted_domains: &HashSet<String>,
        custom_rules: &[String],
    ) -> bool {
        let _ab_perf = crate::perf::adblock_span();
        if !enabled {
            return false;
        }
        if request_url.starts_with("pacbrowse://")
            || request_url.starts_with("pacbrowse-chrome://")
            || request_url.starts_with("data:")
            || request_url.starts_with("blob:")
            || request_url.starts_with("about:")
        {
            return false;
        }

        // Check if current top-level page is whitelisted (cached per page URL)
        if !whitelisted_domains.is_empty()
            && let Some(top) = page_url
            && page_host_is_whitelisted(top, whitelisted_domains)
        {
            return false;
        }

        // YouTube's own ad-detection probes must load on YouTube pages: a
        // failed doubleclick /pagead/id fetch or a missing instream
        // ad_status.js global is recorded as tampering in playback
        // attestation (CATSTAT/DCLKSTAT). These endpoints serve no ads.
        if let Some(top) = page_url
            && page_is_youtube(top)
            && (request_url.contains("/pagead/id")
                || request_url.contains("/instream/ad_status.js"))
        {
            return false;
        }

        let parsed = match Url::parse(request_url) {
            Ok(u) => u,
            Err(_) => return false,
        };

        let host_raw = match parsed.host_str() {
            Some(h) => h,
            None => return false,
        };
        // URLs are almost always lowercase already: only allocate when needed.
        let host_owned;
        let host = if host_raw.bytes().any(|b| b.is_ascii_uppercase()) {
            host_owned = host_raw.to_ascii_lowercase();
            host_owned.as_str()
        } else {
            host_raw
        };

        if host == "pacbrowse.localhost" || host.starts_with("pacbrowse.") || host == "pacbrowse-chrome.index.html" {
            return false;
        }

        if let Some(top) = page_url
            && top == request_url
        {
            return false;
        }

        // 1. O(1) Domain match (exact or subdomain)
        if domain_matches_set(host, blocked_domain_set()) {
            return true;
        }

        // 2. Custom user rules (simple domain or substring match).
        //    Rules are expected to be pre-normalized via `normalize_custom_rules`.
        let req_owned;
        let req_lower = if request_url.bytes().any(|b| b.is_ascii_uppercase()) {
            req_owned = request_url.to_ascii_lowercase();
            req_owned.as_str()
        } else {
            request_url
        };
        for rule in custom_rules {
            let r = rule.as_str();
            if r.is_empty() || r.starts_with('!') || r.starts_with('#') {
                continue;
            }
            if host == r
                || (host.len() > r.len() && host.ends_with(r) && host.as_bytes()[host.len() - r.len() - 1] == b'.')
                || req_lower.contains(r)
            {
                return true;
            }
        }

        // 3. Path / script pattern match
        for &pattern in BLOCKED_PATH_PATTERNS {
            if req_lower.contains(pattern) {
                return true;
            }
        }

        false
    }

    /// Generates WebKit Content Blocker JSON rules for Linux/WebKitGTK network-level blocking.
    #[cfg(target_os = "linux")]
    pub fn content_blocker_json(
        whitelisted_domains: &HashSet<String>,
        custom_rules: &[String],
    ) -> String {
        let mut rules: Vec<serde_json::Value> = Vec::new();
        let unless_top: Vec<String> = whitelisted_domains
            .iter()
            .filter(|d| !d.trim().is_empty())
            .map(|d| format!("*{}", d.trim().to_ascii_lowercase()))
            .collect();

        let mut add_rule = |url_filter: String, extra_unless: &[String]| {
            let mut trigger = serde_json::json!({ "url-filter": url_filter });
            if !unless_top.is_empty() || !extra_unless.is_empty() {
                let mut unless: Vec<String> = unless_top.clone();
                unless.extend(extra_unless.iter().cloned());
                trigger["unless-top-url"] = serde_json::json!(unless);
            }
            rules.push(serde_json::json!({
                "trigger": trigger,
                "action": { "type": "block" }
            }));
        };

        for &domain in BLOCKED_DOMAINS {
            let escaped = domain.replace('.', "\\.");
            // Let YouTube's own detection probes load on YouTube pages (see
            // should_block): /pagead/id and instream/ad_status.js live on
            // doubleclick hosts, and their absence is attested as tampering.
            let extra: Vec<String> = if domain == "doubleclick.net" {
                vec![
                    "*youtube.com*".to_string(),
                    "*youtube-nocookie.com*".to_string(),
                ]
            } else {
                Vec::new()
            };
            add_rule(
                format!("^https?://([^/]+\\.)?{escaped}(:[0-9]+)?(/.*)?$"),
                &extra,
            );
        }
        for &pattern in BLOCKED_PATH_PATTERNS {
            let escaped = regex_escape_basic(pattern);
            add_rule(format!(".*{escaped}.*"), &[]);
        }
        for rule in custom_rules {
            let r = rule.trim().to_ascii_lowercase();
            if r.is_empty() || r.starts_with('!') || r.starts_with('#') {
                continue;
            }
            let escaped = regex_escape_basic(&r);
            add_rule(format!(".*{escaped}.*"), &[]);
        }
        serde_json::to_string(&rules).unwrap_or_else(|_| "[]".to_string())
    }

    /// Early DocumentStart scriptlet for YouTube (all platforms).
    ///
    /// Deliberately does NOT patch `JSON.parse` or `Response.prototype.json`:
    /// YouTube's detection suite feeds synthetic ad payloads through both
    /// (j.s_/r.s_ in CATSTAT terms) and flags any stripped key as tampering.
    /// Instead this wraps `fetch` — reading the native Request URL slot so
    /// `data:`-URL bait requests with a spoofed `.url` pass through untouched
    /// (f.i_) — and renames the ad keys in real youtubei player responses,
    /// mirroring uBlock Origin's `$xhr,replace=` rules. Page JSON APIs stay
    /// pristine. The initial-load response is handled with a `window`
    /// accessor (never an Object.prototype trap, o.p_).
    ///
    /// Known ceiling: on SABR sessions the server preroll cross-check (m.p_)
    /// still records the renamed placements; the cosmetic skipper's
    /// seek-once is the fast fallback there.
    pub fn yt_early_prune_script(whitelisted_domains: &HashSet<String>) -> String {
        const JS: &str = r#"
        (function() {
            var host = (location.hostname || '').toLowerCase();
            if (!host) return;
            if (!(host === 'youtube.com' || host.endsWith('.youtube.com') || host === 'youtube-nocookie.com' || host.endsWith('.youtube-nocookie.com'))) return;
            var WL = __WL__;
            for (var i = 0; i < WL.length; i++) {
                var w = WL[i];
                if (w && (host === w || host.endsWith('.' + w))) return;
            }
            if (window.__gcP) return;
            try { Object.defineProperty(window, '__gcP', { value: 1, configurable: true, enumerable: false }); } catch (_) { try { window.__gcP = 1; } catch (__) {} }
            var KEYS = ['adPlacements', 'playerAds', 'adSlots'];
            var prune = function(obj, depth) {
                if (!obj || typeof obj !== 'object' || depth > 8) return obj;
                if ('adPlacements' in obj || 'playerAds' in obj || 'adSlots' in obj) {
                    for (var k = 0; k < KEYS.length; k++) { try { delete obj[KEYS[k]]; } catch (_) {} }
                }
                if (obj.playerResponse && typeof obj.playerResponse === 'object') prune(obj.playerResponse, depth + 1);
                return obj;
            };
            try {
                var stored;
                if ('ytInitialPlayerResponse' in window) { try { stored = prune(window.ytInitialPlayerResponse, 0); } catch (_) {} }
                Object.defineProperty(window, 'ytInitialPlayerResponse', {
                    configurable: true,
                    enumerable: true,
                    get: function() { return stored; },
                    set: function(v) { stored = prune(v, 0); }
                });
            } catch (_) {}
            try {
                var origFetch = window.fetch;
                if (typeof origFetch === 'function') {
                    var nativeFetchStr = '';
                    try { nativeFetchStr = Function.prototype.toString.call(origFetch); } catch (_) {}
                    var reqUrlGet = null;
                    try {
                        var urlDesc = Object.getOwnPropertyDescriptor(Request.prototype, 'url');
                        if (urlDesc && urlDesc.get) reqUrlGet = urlDesc.get;
                    } catch (_) {}
                    var rewriteText = function(txt) {
                        return txt
                            .replace(/"adPlacements"\s*:/g, '"no_ads":')
                            .replace(/"adSlots"\s*:/g, '"no_ads":')
                            .replace(/"playerAds"\s*:/g, '"no_ads":');
                    };
                    var fetchWrapper = function(input, init) {
                        var url = '';
                        try {
                            if (typeof input === 'string') url = input;
                            else if (typeof URL !== 'undefined' && input instanceof URL) url = input.href;
                            else if (input && reqUrlGet) url = reqUrlGet.call(input);
                            else if (input && typeof input.url === 'string') url = input.url;
                        } catch (_) { url = ''; }
                        var p = origFetch.apply(this, arguments);
                        var isPlayer = url && (url.indexOf('youtubei/v1/player') !== -1 || url.indexOf('youtubei/v1/get_watch') !== -1) && (url.indexOf('https://') === 0 || url.charAt(0) === '/');
                        if (!isPlayer) return p;
                        return p.then(function(res) {
                            try {
                                if (!res || res.status !== 200) return res;
                                var ct = 'application/json';
                                try { var h = res.headers && res.headers.get('content-type'); if (h) ct = h; } catch (_) {}
                                return res.text().then(function(txt) {
                                    var nr = new Response(rewriteText(txt), { status: res.status, statusText: res.statusText, headers: { 'Content-Type': ct } });
                                    try { Object.defineProperty(nr, 'url', { value: url }); } catch (_) {}
                                    return nr;
                                });
                            } catch (_) { return res; }
                        });
                    };
                    try { Object.defineProperty(fetchWrapper, 'name', { value: 'fetch', configurable: true }); } catch (_) {}
                    try { Object.defineProperty(fetchWrapper, 'length', { value: origFetch.length, configurable: true }); } catch (_) {}
                    if (nativeFetchStr) {
                        try { Object.defineProperty(fetchWrapper, 'toString', { value: function() { return nativeFetchStr; }, configurable: true, writable: true }); } catch (_) {}
                        // Also cover Function.prototype.toString.call(fetch),
                        // which bypasses the own-property spoof above. The
                        // WeakMap only knows our wrapper; everything else
                        // falls through to the native implementation.
                        try {
                            var natTs = Function.prototype.toString;
                            if (typeof WeakMap !== 'undefined') {
                                var spoofMap = new WeakMap();
                                spoofMap.set(fetchWrapper, nativeFetchStr);
                                var tsWrap = function() { return spoofMap.has(this) ? spoofMap.get(this) : natTs.call(this); };
                                try { Object.defineProperty(tsWrap, 'name', { value: 'toString', configurable: true }); } catch (_) {}
                                try { Object.defineProperty(tsWrap, 'length', { value: 0, configurable: true }); } catch (_) {}
                                try { spoofMap.set(tsWrap, 'function toString() { [native code] }'); } catch (_) {}
                                Function.prototype.toString = tsWrap;
                            }
                        } catch (_) {}
                    }
                    window.fetch = fetchWrapper;
                }
            } catch (_) {}
        })();
        "#;
        JS.replace("__WL__", &whitelist_json(whitelisted_domains))
    }

    /// Cosmetic CSS + YouTube ad-skipper injected into web pages when AdBlock is ON.
    ///
    /// Stealth notes (YouTube fingerprints aggressive cosmetic/skipper
    /// behaviour): no named globals, style id, or DOM marker attributes
    /// (feed cards are tracked in a closure WeakSet). All YouTube selectors
    /// are scoped under `ytd-app` and player queries under `#movie_player`:
    /// YouTube appends bait trees, a fake `<ytd-player>` and an invisible
    /// skip button directly to `document.body`, so unscoped rules/observers
    /// match the bait while scoped ones only ever touch the real app.
    /// The skipper never synthesizes clicks (`isTrusted === false` is itself
    /// flagged) and never touches playback rate; for an ad that slips past
    /// the fetch rewrite it mutes and seeks to the end exactly once — the
    /// fast fallback, accepting the seek telemetry that comes with it.
    pub fn cosmetic_css(whitelisted_domains: &HashSet<String>) -> String {
        const JS: &str = r#"
        (function() {
            if (!/^https?:$/.test(location.protocol)) return;
            var host = (location.hostname || '').toLowerCase();
            var WL = __WL__;
            for (var i = 0; i < WL.length; i++) {
                var w = WL[i];
                if (w && (host === w || host.endsWith('.' + w))) return;
            }
            if (window.__gcC) return;
            try { Object.defineProperty(window, '__gcC', { value: 1, configurable: true, enumerable: false }); } catch (_) { try { window.__gcC = 1; } catch (__) {} }
            const style = document.createElement('style');
            style.textContent = `
                ins.adsbygoogle,
                div[id^="div-gpt-ad"],
                div[id^="google_ads_iframe"],
                iframe[src*="doubleclick.net"],
                iframe[src*="googlesyndication.com"],
                ytd-app ytd-rich-item-renderer:has(ytd-ad-slot-renderer),
                ytd-app ytd-rich-item-renderer:has(.ytd-ad-slot-renderer),
                ytd-app ytd-rich-item-renderer:has(ytw-ad-slot-renderer),
                ytd-app ytd-rich-item-renderer:has(ytd-in-feed-ad-layout-renderer),
                ytd-app ytd-rich-item-renderer:has(ad-badge-view-model),
                ytd-app ytd-rich-item-renderer:has(feed-ad-metadata-view-model),
                ytd-app ytd-rich-section-renderer:has(ytd-statement-banner-renderer),
                ytd-app ytd-rich-section-renderer:has(ytd-ad-slot-renderer),
                ytd-app ytd-ad-slot-renderer,
                ytd-app ytw-ad-slot-renderer,
                ytd-app ytd-in-feed-ad-layout-renderer,
                ytd-app ad-badge-view-model,
                ytd-app feed-ad-metadata-view-model,
                ytd-app ytd-promoted-sparkles-web-renderer,
                ytd-app ytd-display-ad-renderer,
                ytd-app ytd-companion-slot-renderer,
                ytd-app ytd-banner-promo-renderer,
                ytd-app .ytd-ad-slot-renderer,
                ytd-app .ytd-banner-promo-renderer,
                ytd-app #masthead-ad,
                ytd-app form#go-popup,
                .ad-container[data-ad-slot],
                [data-ad-region],
                .taboola-widget,
                .OUTBRAIN {
                    display: none !important;
                    visibility: hidden !important;
                    height: 0 !important;
                    min-height: 0 !important;
                }
                ytd-app #movie_player.ad-showing video.html5-main-video {
                    opacity: 0 !important;
                }
            `;
            (document.head || document.documentElement).appendChild(style);

            if (host === 'youtube.com' || host.endsWith('.youtube.com')) {
                const checked = (typeof WeakSet !== 'undefined') ? new WeakSet() : null;
                const hideYtFeedAds = () => {
                    document.querySelectorAll('ytd-app ytd-rich-item-renderer, ytd-app ytd-compact-video-renderer, ytd-app ytd-video-renderer').forEach(card => {
                        if (checked && checked.has(card)) return;
                        const hasAdTag = card.querySelector('ytd-ad-slot-renderer, ytw-ad-slot-renderer, ytd-in-feed-ad-layout-renderer, ad-badge-view-model, feed-ad-metadata-view-model');
                        let hasSponsoredText = false;
                        if (!hasAdTag) {
                            const spans = card.querySelectorAll('span, badge-shape, .ytd-badge-supported-renderer');
                            for (let i = 0; i < spans.length; i++) {
                                const txt = (spans[i].textContent || '').trim();
                                if (txt === 'Sponsored' || txt.startsWith('Sponsored ·') || txt.startsWith('Sponsored •')) {
                                    hasSponsoredText = true;
                                    break;
                                }
                            }
                        }
                        if (hasAdTag || hasSponsoredText) {
                            card.style.setProperty('display', 'none', 'important');
                            if (checked) checked.add(card);
                        } else if (checked && card.querySelector('a#video-title, a#video-title-link, h3, #meta')) {
                            checked.add(card);
                        }
                    });
                };
                // All player interaction is scoped to the real #movie_player.
                // Decoy players/skip buttons are appended directly to
                // document.body (outside #movie_player), so scoped queries
                // can never touch them. No synthetic clicks: script clicks
                // are isTrusted===false, which the player flags as tampering.
                let lastSeekSrc = '';
                let savedMuted = null;
                let obsRoot = null;
                const skipYtAds = () => {
                    hideYtFeedAds();
                    const root = document.querySelector('#movie_player');
                    if (!root) return;
                    if (root !== obsRoot) {
                        obsRoot = root;
                        try {
                            const obs = new MutationObserver(scheduleSkip);
                            obs.observe(root, { childList: true, subtree: true, attributes: true, attributeFilter: ['class'] });
                        } catch (_) {}
                    }
                    const video = root.querySelector('video.html5-main-video');
                    const isAd = root.classList.contains('ad-showing') || root.classList.contains('ad-interrupting');
                    if (isAd) {
                        if (video) {
                            if (savedMuted === null) savedMuted = video.muted;
                            video.muted = true;
                            if (Number.isFinite(video.duration) && video.duration > 0.5 && video.readyState >= 1) {
                                const src = video.currentSrc || video.src || '';
                                if (src !== lastSeekSrc) {
                                    lastSeekSrc = src;
                                    try { video.currentTime = Math.max(0, video.duration - 0.05); } catch (_) {}
                                }
                            }
                        }
                    } else {
                        lastSeekSrc = '';
                        if (video && savedMuted !== null) {
                            video.muted = savedMuted;
                            savedMuted = null;
                        }
                    }
                };
                hideYtFeedAds();
                setInterval(skipYtAds, 250);
                // React as soon as the player toggles into an ad, instead of
                // waiting for the next interval tick.
                let pendingSkip = null;
                const scheduleSkip = () => {
                    if (pendingSkip) return;
                    pendingSkip = setTimeout(() => { pendingSkip = null; skipYtAds(); }, 60);
                };
            }
        })();
        "#;
        JS.replace("__WL__", &whitelist_json(whitelisted_domains))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_blocks_known_ads() {
        let wl = HashSet::new();
        assert!(AdBlocker::should_block(
            true,
            "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
            Some("https://example.com"),
            &wl,
            &[]
        ));
        assert!(AdBlocker::should_block(
            true,
            "https://securepubads.g.doubleclick.net/tag/js/gpt.js",
            Some("https://example.com"),
            &wl,
            &[]
        ));
        assert!(AdBlocker::should_block(
            true,
            "https://www.youtube.com/youtubei/v1/player/ad_break?key=123",
            Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ"),
            &wl,
            &[]
        ));
    }

    #[test]
    fn test_allows_normal_sites_and_whitelist() {
        let mut wl = HashSet::new();
        assert!(!AdBlocker::should_block(
            true,
            "https://www.google.com/search?q=pacman",
            Some("https://www.google.com/"),
            &wl,
            &[]
        ));

        wl.insert("example.com".to_string());
        assert!(!AdBlocker::should_block(
            true,
            "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
            Some("https://www.example.com/article"),
            &wl,
            &[]
        ));
    }

    #[test]
    fn test_normalize_custom_rules() {
        let raw = vec![
            "  Ads.Example.COM ".to_string(),
            "! comment".to_string(),
            "# comment".to_string(),
            "   ".to_string(),
            "tracker.net".to_string(),
        ];
        assert_eq!(
            normalize_custom_rules(&raw),
            vec!["ads.example.com".to_string(), "tracker.net".to_string()]
        );
    }

    #[test]
    fn test_custom_rules_match_after_normalization() {
        let rules = normalize_custom_rules(&["  Ads.Example.COM ".to_string()]);
        let wl = HashSet::new();
        assert!(AdBlocker::should_block(
            true,
            "https://ads.example.com/banner.js",
            Some("https://example.org"),
            &wl,
            &rules
        ));
    }

    #[test]
    fn test_yt_prune_script_stealthy_and_keeps_heartbeat() {
        let wl = HashSet::new();
        let s = AdBlocker::yt_early_prune_script(&wl);
        // No branded globals an anti-adblock check could look up by name.
        assert!(!s.contains("__pacbrowse"));
        // Heartbeat params must survive: deleting them is itself detected.
        assert!(!s.contains("adBreakHeartbeatParams"));
        assert!(s.contains("'adPlacements', 'playerAds', 'adSlots'"));
        assert!(s.contains("enumerable: false"));
        assert!(!s.contains("window.__pacbrowse"));
        // YouTube feeds synthetic payloads through JSON.parse and
        // Response.prototype.json (j.s_/r.s_): both must stay pristine.
        assert!(!s.contains("JSON.parse ="));
        assert!(!s.contains("Response.prototype.json ="));
        // The toString WeakMap spoof is scoped to the fetch wrapper only.
        assert!(s.contains("spoofMap.set(fetchWrapper, nativeFetchStr)"));
        // Rewriting happens at the fetch layer instead, bypassing data:
        // bait requests via the native Request URL slot (f.i_).
        assert!(s.contains("Object.getOwnPropertyDescriptor(Request.prototype, 'url')"));
        assert!(s.contains("\"adPlacements\""));
        assert!(s.contains("youtubei/v1/player"));
        assert!(s.contains("https://"));
    }

    #[test]
    fn test_yt_prune_script_bakes_whitelist() {
        let mut wl = HashSet::new();
        wl.insert("YouTube.com".to_string());
        let s = AdBlocker::yt_early_prune_script(&wl);
        assert!(s.contains("\"youtube.com\""), "whitelist baked in: {s}");
        assert!(!s.contains("__WL__"));
    }

    #[test]
    fn test_cosmetic_script_no_bait_or_rate_tampering() {
        let s = AdBlocker::cosmetic_css(&HashSet::new());
        assert!(!s.contains("__pacbrowse"));
        assert!(!s.contains("pacbrowse-adblock-cosmetic"));
        assert!(!s.contains("pbAdChecked"));
        assert!(!s.contains("dataset"));
        // No player-surface bait hiding and no telemetered rate tampering.
        assert!(!s.contains("#player-ads"));
        assert!(!s.contains(".ytp-ad-module"));
        assert!(!s.contains("playbackRate"));
        // No synthetic skip clicks (isTrusted === false is itself flagged).
        assert!(!s.contains(".click()"));
        // The anti-adblock popup form itself is what gets hidden.
        assert!(s.contains("form#go-popup"));
        assert!(s.contains("enumerable: false"));
        // YouTube appends bait trees directly to document.body (outside
        // ytd-app): every YouTube selector must be scoped under ytd-app so
        // the bait stays visible while the real app is filtered.
        assert!(s.contains("ytd-app #masthead-ad"));
        assert!(s.contains("ytd-app ytd-ad-slot-renderer"));
        assert!(s.contains("ytd-app form#go-popup"));
        assert!(!s.contains("\n                #masthead-ad,"));
        assert!(!s.contains("\n                ytd-ad-slot-renderer,"));
        // Player interaction scoped to the real #movie_player only, so the
        // body-level decoy player/skip-button baits are never touched.
        assert!(s.contains("#movie_player"));
        assert!(s.contains("querySelector('#movie_player')"));
    }

    #[test]
    fn test_youtube_probe_endpoints_allowed_on_youtube_only() {
        let wl = HashSet::new();
        // Detection probes must load on YouTube pages.
        assert!(!AdBlocker::should_block(
            true,
            "https://googleads.g.doubleclick.net/pagead/id",
            Some("https://www.youtube.com/watch?v=x"),
            &wl,
            &[]
        ));
        assert!(!AdBlocker::should_block(
            true,
            "https://static.doubleclick.net/instream/ad_status.js",
            Some("https://www.youtube.com/watch?v=x"),
            &wl,
            &[]
        ));
        // Same URLs stay blocked on other sites.
        assert!(AdBlocker::should_block(
            true,
            "https://googleads.g.doubleclick.net/pagead/id",
            Some("https://example.com"),
            &wl,
            &[]
        ));
        // googlevideo media with oad= is no longer locally short-circuited
        // (differential ctier network probe): not blocked by pattern.
        assert!(!AdBlocker::should_block(
            true,
            "https://rr1---sn.googlevideo.com/videoplayback?expire=1&oad=abc",
            Some("https://www.youtube.com/watch?v=x"),
            &wl,
            &[]
        ));
    }

    #[test]
    fn test_cosmetic_script_bakes_whitelist() {
        let mut wl = HashSet::new();
        wl.insert("example.com".to_string());
        let s = AdBlocker::cosmetic_css(&wl);
        assert!(s.contains("\"example.com\""), "whitelist baked in: {s}");
        assert!(!s.contains("__WL__"));
    }

    #[test]
    fn test_disabled_blocks_nothing() {
        let wl = HashSet::new();
        assert!(!AdBlocker::should_block(
            false,
            "https://doubleclick.net/ad.js",
            Some("https://example.com"),
            &wl,
            &[]
        ));
    }

    #[test]
    fn test_page_host_cache_switches_youtube_and_whitelist() {
        let empty = HashSet::new();
        let mut wl = HashSet::new();
        wl.insert("example.com".to_string());

        let yt = "https://WWW.YouTube.COM/watch?v=cache1";
        let yt_nocookie = "https://www.youtube-nocookie.com/embed/cache2";
        let ex = "https://sub.example.com/article";
        let other = "https://other.org/page";
        let probe = "https://googleads.g.doubleclick.net/pagead/id";
        let ad = "https://doubleclick.net/ad.js";

        // YouTube probe allowed (cold + cached), non-probe ad still blocked.
        assert!(!AdBlocker::should_block(true, probe, Some(yt), &empty, &[]));
        assert!(!AdBlocker::should_block(true, probe, Some(yt), &empty, &[]));
        assert!(AdBlocker::should_block(true, ad, Some(yt), &empty, &[]));

        // Switching to non-YouTube blocks the probe; switching to youtube-nocookie allows it.
        assert!(AdBlocker::should_block(true, probe, Some(other), &empty, &[]));
        assert!(!AdBlocker::should_block(
            true,
            probe,
            Some(yt_nocookie),
            &empty,
            &[]
        ));

        // None top-level URL blocks the probe.
        assert!(AdBlocker::should_block(true, probe, None, &empty, &[]));

        // Switching between whitelisted, non-whitelisted, and YouTube with a non-empty whitelist.
        assert!(!AdBlocker::should_block(true, ad, Some(ex), &wl, &[]));
        assert!(AdBlocker::should_block(true, ad, Some(other), &wl, &[]));
        assert!(!AdBlocker::should_block(true, probe, Some(yt), &wl, &[]));
        assert!(AdBlocker::should_block(true, ad, Some(yt), &wl, &[]));
        assert!(!AdBlocker::should_block(true, ad, Some(ex), &wl, &[]));
    }

    #[test]
    fn test_cosmetic_script_caches_checked_yt_cards() {
        let s = AdBlocker::cosmetic_css(&HashSet::new());
        assert!(s.contains("const hideYtFeedAds"));
        assert!(s.contains("if (checked && checked.has(card)) return;"));
        assert!(s.contains(
            "else if (checked && card.querySelector('a#video-title, a#video-title-link, h3, #meta'))"
        ));
        assert!(s.matches("checked.add(card);").count() == 2);
        // Stealth guards stay intact.
        assert!(!s.contains("JSON.parse"));
        assert!(!s.contains(".click()"));
        assert!(!s.contains("playbackRate"));
        assert!(s.contains("ytd-app ytd-rich-item-renderer"));
        assert!(s.contains("#movie_player"));
    }
}
