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

    /// Early DocumentStart scriptlet for YouTube that strips ad schedules before playback starts.
    #[cfg(target_os = "linux")]
    pub fn yt_early_prune_script() -> &'static str {
        r#"
        (function() {
            if (window.__pacbrowseYtPruned) return;
            window.__pacbrowseYtPruned = true;
            const prune = (obj) => {
                if (!obj || typeof obj !== 'object') return obj;
                if ('adPlacements' in obj) delete obj.adPlacements;
                if ('playerAds' in obj) delete obj.playerAds;
                if ('adSlots' in obj) delete obj.adSlots;
                if ('adBreakHeartbeatParams' in obj) delete obj.adBreakHeartbeatParams;
                if (obj.playerResponse && typeof obj.playerResponse === 'object') {
                    prune(obj.playerResponse);
                }
                return obj;
            };
            try {
                let _ytInit = prune(window.ytInitialPlayerResponse);
                Object.defineProperty(window, 'ytInitialPlayerResponse', {
                    configurable: true,
                    get: () => _ytInit,
                    set: (v) => { _ytInit = prune(v); }
                });
            } catch (_) {}
            try {
                const origParse = JSON.parse;
                JSON.parse = function() {
                    return prune(origParse.apply(this, arguments));
                };
            } catch (_) {}
            try {
                const origJson = Response.prototype.json;
                Response.prototype.json = function() {
                    return origJson.apply(this, arguments).then(prune);
                };
            } catch (_) {}
        })();
        "#
    }

    /// Cosmetic CSS + YouTube ad-skipper injected into web pages when AdBlock is ON.
    pub fn cosmetic_css() -> &'static str {
        r#"
        (function() {
            if (window.__pacbrowseAdblockCss) return;
            window.__pacbrowseAdblockCss = true;
            const style = document.createElement('style');
            style.id = 'pacbrowse-adblock-cosmetic';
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
                #player-ads,
                .ytp-ad-overlay-container,
                .ytp-ad-text-overlay,
                .ytp-ad-module,
                .ytp-ad-player-overlay,
                .ytp-ad-player-overlay-layout,
                .ytp-ad-image-overlay,
                .ytp-ad-progress-list,
                .ytp-ad-survey,
                .ytp-ad-action-interstitial,
                .ytp-ad-companion-slot,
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

            if (location.hostname.includes('youtube.com')) {
                let wasAd = false;
                let lastAdSeekSrc = '';
                let lastAdSeekMs = 0;
                const hideYtFeedAds = () => {
                    document.querySelectorAll('ytd-rich-item-renderer, ytd-compact-video-renderer, ytd-video-renderer').forEach(card => {
                        if (card.dataset.pbAdChecked === '1' && card.style.display === 'none') return;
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
                            card.dataset.pbAdChecked = '1';
                        }
                    });
                };
                let savedMuted = null;
                const skipYtAds = () => {
                    hideYtFeedAds();
                    const player = document.querySelector('.html5-video-player');
                    const video = document.querySelector('video.html5-main-video');
                    const isAd = player && (player.classList.contains('ad-showing') || player.classList.contains('ad-interrupting'));
                    if (isAd) {
                        wasAd = true;
                        const skipBtn = document.querySelector('.ytp-ad-skip-button, .ytp-skip-ad-button, .ytp-ad-skip-button-modern, button[class*="skip-button"]');
                        if (skipBtn) skipBtn.click();
                        if (video) {
                            if (savedMuted === null) savedMuted = video.muted;
                            video.muted = true;
                            const src = video.currentSrc || video.src || '';
                            const now = Date.now();
                            const canSeek = Number.isFinite(video.duration) && video.duration > 0.5 && video.readyState >= 1;
                            if (canSeek && ((src && src !== lastAdSeekSrc) || now - lastAdSeekMs > 400)) {
                                lastAdSeekSrc = src;
                                lastAdSeekMs = now;
                                try { video.currentTime = Math.max(0, video.duration - 0.05); } catch (_) {}
                            }
                            // Fallback for ads that refuse seeking: run them out fast.
                            if (video.playbackRate !== 16) {
                                try { video.playbackRate = 16; } catch (_) {}
                            }
                        }
                    } else if (wasAd) {
                        wasAd = false;
                        lastAdSeekSrc = '';
                        if (video) {
                            try { video.playbackRate = 1; } catch (_) {}
                            if (savedMuted !== null) {
                                video.muted = savedMuted;
                                savedMuted = null;
                            }
                        }
                    }
                };
                hideYtFeedAds();
                setInterval(skipYtAds, 150);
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
        "#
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
