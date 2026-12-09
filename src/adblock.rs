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
    "&oad=",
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
    static PAGE_HOST_CACHE: RefCell<Option<(String, Option<String>)>> = const { RefCell::new(None) };
}

fn page_host_is_whitelisted(page_url: &str, whitelisted: &HashSet<String>) -> bool {
    PAGE_HOST_CACHE.with(|cache| {
        let mut c = cache.borrow_mut();
        let fresh = !matches!(c.as_ref(), Some((url, _)) if url == page_url);
        if fresh {
            let host = Url::parse(page_url)
                .ok()
                .and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase()));
            *c = Some((page_url.to_string(), host));
        }
        c.as_ref()
            .and_then(|(_, host)| host.as_deref())
            .is_some_and(|h| domain_matches_owned(h, whitelisted))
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

        let mut add_rule = |url_filter: String| {
            let mut trigger = serde_json::json!({ "url-filter": url_filter });
            if !unless_top.is_empty() {
                trigger["unless-top-url"] = serde_json::json!(unless_top);
            }
            rules.push(serde_json::json!({
                "trigger": trigger,
                "action": { "type": "block" }
            }));
        };

        for &domain in BLOCKED_DOMAINS {
            let escaped = domain.replace('.', "\\.");
            add_rule(format!("^https?://([^/]+\\.)?{escaped}(:[0-9]+)?(/.*)?$"));
        }
        for &pattern in BLOCKED_PATH_PATTERNS {
            let escaped = regex_escape_basic(pattern);
            add_rule(format!(".*{escaped}.*"));
        }
        for rule in custom_rules {
            let r = rule.trim().to_ascii_lowercase();
            if r.is_empty() || r.starts_with('!') || r.starts_with('#') {
                continue;
            }
            let escaped = regex_escape_basic(&r);
            add_rule(format!(".*{escaped}.*"));
        }
        serde_json::to_string(&rules).unwrap_or_else(|_| "[]".to_string())
    }

    /// Early DocumentStart scriptlet for YouTube (all platforms) that strips
    /// ad schedules before playback starts.
    ///
    /// Mirrors uBlock Origin's player-response handling: remove
    /// `adPlacements`/`playerAds`/`adSlots` so no in-player ad break ever
    /// starts, but deliberately keep `adBreakHeartbeatParams` intact (its
    /// absence is itself a server-side anomaly signal). The wrapped natives
    /// (`JSON.parse`, `Response.prototype.json`, `Function.prototype.toString`)
    /// are spoofed back to their native `name`/`length`/source, and the
    /// install guard is a non-enumerable property rather than a named global,
    /// so page scripts cannot trivially fingerprint the hooks.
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
            var seen = (typeof WeakSet !== 'undefined') ? new WeakSet() : null;
            var prune = function(obj, depth) {
                if (!obj || typeof obj !== 'object' || depth > 8) return obj;
                if (seen) { if (seen.has(obj)) return obj; seen.add(obj); }
                if ('adPlacements' in obj || 'playerAds' in obj || 'adSlots' in obj) {
                    for (var k = 0; k < KEYS.length; k++) { try { delete obj[KEYS[k]]; } catch (_) {} }
                }
                if (obj.playerResponse && typeof obj.playerResponse === 'object') prune(obj.playerResponse, depth + 1);
                return obj;
            };
            var natToString = Function.prototype.toString;
            var spoofed = (typeof WeakMap !== 'undefined') ? new WeakMap() : null;
            var spoof = function(fn, nativeFn) {
                if (!fn || !nativeFn) return fn;
                try { Object.defineProperty(fn, 'name', { value: nativeFn.name, configurable: true }); } catch (_) {}
                try { Object.defineProperty(fn, 'length', { value: nativeFn.length, configurable: true }); } catch (_) {}
                if (spoofed) { try { spoofed.set(fn, natToString.call(nativeFn)); } catch (_) {} }
                return fn;
            };
            if (spoofed) {
                try {
                    var tsWrapper = function() { return spoofed.has(this) ? spoofed.get(this) : natToString.call(this); };
                    try { Object.defineProperty(tsWrapper, 'name', { value: 'toString', configurable: true }); } catch (_) {}
                    try { Object.defineProperty(tsWrapper, 'length', { value: 0, configurable: true }); } catch (_) {}
                    try { spoofed.set(tsWrapper, 'function toString() { [native code] }'); } catch (_) {}
                    Function.prototype.toString = tsWrapper;
                } catch (_) {}
            }
            try {
                var origParse = JSON.parse;
                var parseWrapper = function(text, reviver) { return prune(origParse.call(JSON, text, reviver), 0); };
                JSON.parse = spoof(parseWrapper, origParse);
            } catch (_) {}
            try {
                if (typeof Response !== 'undefined' && Response.prototype && typeof Response.prototype.json === 'function') {
                    var origJson = Response.prototype.json;
                    var jsonWrapper = function() {
                        var self = this;
                        return origJson.call(self).then(function(v) { return prune(v, 0); });
                    };
                    Response.prototype.json = spoof(jsonWrapper, origJson);
                }
            } catch (_) {}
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
        })();
        "#;
        JS.replace("__WL__", &whitelist_json(whitelisted_domains))
    }

    /// Cosmetic CSS + YouTube ad-skipper injected into web pages when AdBlock is ON.
    ///
    /// Stealth notes (YouTube fingerprints aggressive cosmetic/skipper
    /// behaviour): no named globals, style id, or DOM marker attributes
    /// (feed cards are tracked in a closure WeakSet); the player ad surface
    /// (`#player-ads`, `.ytp-ad-*` overlays) is deliberately NOT hidden while
    /// an ad is showing — that hidden-but-present state is the classic bait
    /// check, and the document-start prune above stops in-player ads from
    /// starting at all. The skipper only clicks the real skip button, or
    /// seeks an unskippable slipped-through ad to its end exactly once: no
    /// mute toggling, no playback-rate tampering, no repeated seeks, all of
    /// which are reported in playback telemetry.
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
                ytd-rich-item-renderer:has(ytd-ad-slot-renderer),
                ytd-rich-item-renderer:has(.ytd-ad-slot-renderer),
                ytd-rich-item-renderer:has(ytw-ad-slot-renderer),
                ytd-rich-item-renderer:has(ytd-in-feed-ad-layout-renderer),
                ytd-rich-item-renderer:has(ad-badge-view-model),
                ytd-rich-item-renderer:has(feed-ad-metadata-view-model),
                ytd-rich-section-renderer:has(ytd-statement-banner-renderer),
                ytd-rich-section-renderer:has(ytd-ad-slot-renderer),
                ytd-ad-slot-renderer,
                ytw-ad-slot-renderer,
                ytd-in-feed-ad-layout-renderer,
                ad-badge-view-model,
                feed-ad-metadata-view-model,
                ytd-promoted-sparkles-web-renderer,
                ytd-display-ad-renderer,
                ytd-companion-slot-renderer,
                ytd-banner-promo-renderer,
                .ytd-ad-slot-renderer,
                .ytd-banner-promo-renderer,
                #masthead-ad,
                form#go-popup,
                .ad-container[data-ad-slot],
                [data-ad-region],
                .taboola-widget,
                .OUTBRAIN {
                    display: none !important;
                    visibility: hidden !important;
                    height: 0 !important;
                    min-height: 0 !important;
                }
            `;
            (document.head || document.documentElement).appendChild(style);

            if (host === 'youtube.com' || host.endsWith('.youtube.com')) {
                const checked = (typeof WeakSet !== 'undefined') ? new WeakSet() : null;
                const hideYtFeedAds = () => {
                    document.querySelectorAll('ytd-rich-item-renderer, ytd-compact-video-renderer, ytd-video-renderer').forEach(card => {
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
                        }
                    });
                };
                let lastSeekSrc = '';
                const skipYtAds = () => {
                    hideYtFeedAds();
                    const player = document.querySelector('.html5-video-player');
                    if (!player || !(player.classList.contains('ad-showing') || player.classList.contains('ad-interrupting'))) {
                        lastSeekSrc = '';
                        return;
                    }
                    const skipBtn = document.querySelector('.ytp-ad-skip-button, .ytp-skip-ad-button, .ytp-ad-skip-button-modern');
                    if (skipBtn) { skipBtn.click(); return; }
                    // Unskippable ad that slipped past the prune: seek to the
                    // end once. No mute/rate tampering — those are telemetered.
                    const video = document.querySelector('video.html5-main-video');
                    if (video && Number.isFinite(video.duration) && video.duration > 0.5 && video.readyState >= 1) {
                        const src = video.currentSrc || video.src || '';
                        if (src !== lastSeekSrc) {
                            lastSeekSrc = src;
                            try { video.currentTime = Math.max(0, video.duration - 0.05); } catch (_) {}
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
                try {
                    const obs = new MutationObserver(scheduleSkip);
                    obs.observe(document.documentElement, { childList: true, subtree: true, attributes: true, attributeFilter: ['class'] });
                } catch (_) {}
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
        // Wrapped natives are spoofed back to native name/length/source.
        assert!(s.contains("Function.prototype.toString"));
        assert!(s.contains("nativeFn.name"));
        assert!(s.contains("enumerable: false"));
        assert!(!s.contains("window.__pacbrowse"));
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
        // The anti-adblock popup form itself is what gets hidden.
        assert!(s.contains("form#go-popup"));
        assert!(s.contains("enumerable: false"));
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
}
