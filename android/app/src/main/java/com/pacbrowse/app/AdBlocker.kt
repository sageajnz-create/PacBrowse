package com.pacbrowse.app

import java.net.URI
import java.util.Locale

object AdBlocker {

    private val BLOCKED_DOMAINS: Set<String> = hashSetOf(
        // Major Ad Networks & Exchanges
        "doubleclick.net",
        "googlesyndication.com",
        "googleadservices.com",
        "google-analytics.com",
        "googletagmanager.com",
        "googletagservices.com",
        "adservice.google.com",
        "pagead2.googlesyndication.com",
        "tpc.googlesyndication.com",
        "adsensecustomsearchads.com",
        "2mdn.net",
        "adnxs.com",
        "adsrvr.org",
        "adform.net",
        "adroll.com",
        "advertising.com",
        "adtechus.com",
        "adtech.de",
        "amazon-adsystem.com",
        "assoc-amazon.com",
        "bidswitch.net",
        "casalemedia.com",
        "criteo.com",
        "criteo.net",
        "demdex.net",
        "dotomi.com",
        "epom.com",
        "everesttech.net",
        "exoclick.com",
        "exosrv.com",
        "flashtalking.com",
        "indexww.com",
        "iponweb.net",
        "juicyads.com",
        "lijit.com",
        "liveintent.com",
        "mathtag.com",
        "mediamath.com",
        "media.net",
        "mgid.com",
        "moatads.com",
        "mookie1.com",
        "openx.net",
        "outbrain.com",
        "outbrainimg.com",
        "pubmatic.com",
        "revcontent.com",
        "richaudience.com",
        "rlcdn.com",
        "rtmark.net",
        "rubiconproject.com",
        "sharethrough.com",
        "simpli.fi",
        "sitescout.com",
        "smartadserver.com",
        "sonobi.com",
        "spotxchange.com",
        "spotx.tv",
        "stackadapt.com",
        "steelhousemedia.com",
        "taboola.com",
        "tapad.com",
        "teads.tv",
        "thetradedesk.com",
        "tidaltv.com",
        "trafficjunky.net",
        "tremorhub.com",
        "tribalfusion.com",
        "triplelift.com",
        "turn.com",
        "undertone.com",
        "yieldlab.net",
        "yieldmo.com",
        "zemanta.com",
        "zergnet.com",
        "zedo.com",
        // Popups / Popunders / Malvertising
        "popads.net",
        "popcash.net",
        "propellerads.com",
        "propellerclick.com",
        "adcash.com",
        "hilltopads.net",
        "clickadu.com",
        "adsterra.com",
        "adsterratools.com",
        "a-ads.com",
        "bitmedia.io",
        "coinzilla.com",
        "pushengage.com",
        "pushwoosh.com",
        "onesignal.com",
        // Trackers & Fingerprinting & Telemetry
        "scorecardresearch.com",
        "quantserve.com",
        "quantcount.com",
        "chartbeat.com",
        "chartbeat.net",
        "hotjar.com",
        "hotjar.io",
        "fullstory.com",
        "mouseflow.com",
        "crazyegg.com",
        "luckyorange.com",
        "mixpanel.com",
        "mxpnl.com",
        "segment.io",
        "segment.com",
        "amplitude.com",
        "heapanalytics.com",
        "kissmetrics.com",
        "optimizely.com",
        "omtrdc.net",
        "2o7.net",
        "newrelic.com",
        "nr-data.net",
        "bugsnag.com",
        "sentry.io",
        "clarity.ms",
        "branch.io",
        "app.link",
        "appsflyer.com",
        "adjust.com",
        "kochava.com",
        "singular.net",
        "tenjin.io",
        "bluekai.com",
        "krxd.net",
        "exelator.com",
        "eyeota.net",
        "lotame.com",
        "crwdcntrl.net",
        "agkn.com",
        "addthis.com",
        "sharethis.com",
        // Social / Ad Pixels
        "connect.facebook.net",
        "pixel.facebook.com",
        "an.facebook.com",
        "ads-twitter.com",
        "analytics.twitter.com",
        "static.ads-twitter.com",
        "ads.linkedin.com",
        "px.ads.linkedin.com",
        "snap.licdn.com",
        "sc-static.net",
        "tr.snapchat.com",
        "ads.pinterest.com",
        "ct.pinterest.com",
        "analytics.tiktok.com",
        "ads.tiktok.com",
        "ads.reddit.com",
        "events.redditmedia.com",
        "alb.reddit.com",
        "ads.yahoo.com",
        "gemini.yahoo.com",
        "bat.bing.com",
        "c.bing.com",
        "ads.msn.com",
        // Video & YouTube / Streaming Ad Servers
        "imasdk.googleapis.com",
        "s0.2mdn.net",
        "static.doubleclick.net",
        "ad.doubleclick.net",
        "stats.g.doubleclick.net",
        "m.doubleclick.net",
        "mediavisor.doubleclick.net",
        "fundingchoicesmessages.google.com",
        "fwmrm.net",
        "innovid.com",
        "serving-sys.com",
        "sizmek.com",
        "springserve.com",
        "aniview.com",
        "vidoomy.com",
        "connatix.com",
        "jwpltx.com",
        // Mobile / In-App Ad SDKs
        "applovin.com",
        "applvn.com",
        "unityads.unity3d.com",
        "vungle.com",
        "chartboost.com",
        "inmobi.com",
        "mopub.com",
        "ironsrc.com",
        "smaato.net",
        "fyber.com",
        "tapjoy.com",
        "adcolony.com"
    )

    private val BLOCKED_PATH_PATTERNS: List<String> = listOf(
        "/pagead/",
        "/aclk?",
        "/pcs/activeview",
        "/ptracking",
        "/api/stats/ads",
        "/youtubei/v1/player/ad_break",
        "/get_midroll_info",
        "/ad_data_204",
        "/adsid/",
        "/gtag/js",
        "/gtm.js",
        "/fbevents.js",
        "/prebid",
        "/hb.js",
        "adserver.",
        "adsystem.",
        "banner_ad",
        "popunder",
        "clicktrack"
    )

    fun extractHost(urlStr: String): String {
        return try {
            val host = URI(urlStr).host ?: return ""
            host.lowercase(Locale.US).trimEnd('.')
        } catch (_: Exception) {
            ""
        }
    }

    fun shouldBlock(
        enabled: Boolean,
        urlStr: String,
        pageHost: String,
        whitelist: Set<String>,
        customRules: List<String>
    ): Boolean {
        if (!enabled) return false
        if (urlStr.startsWith("pacbrowse://") ||
            urlStr.startsWith("data:") ||
            urlStr.startsWith("blob:") ||
            urlStr.startsWith("about:")
        ) {
            return false
        }

        val pageHostLower = pageHost.lowercase(Locale.US).removePrefix("www.")
        if (pageHostLower.isNotEmpty() && whitelist.contains(pageHostLower)) {
            return false
        }

        val reqHost = extractHost(urlStr)
        if (reqHost.isNotEmpty()) {
            var cur = reqHost
            while (true) {
                if (BLOCKED_DOMAINS.contains(cur)) return true
                val dotIdx = cur.indexOf('.')
                if (dotIdx < 0) break
                cur = cur.substring(dotIdx + 1)
            }
        }

        val lowerUrl = urlStr.lowercase(Locale.US)
        if (BLOCKED_PATH_PATTERNS.any { lowerUrl.contains(it) }) {
            return true
        }

        for (rule in customRules) {
            val trimmed = rule.trim()
            if (trimmed.isEmpty() || trimmed.startsWith('!') || trimmed.startsWith('#')) {
                continue
            }
            val cleaned = trimmed
                .removePrefix("||")
                .trimEnd('^', '*')
                .lowercase(Locale.US)
            if (cleaned.isNotEmpty() && lowerUrl.contains(cleaned)) {
                return true
            }
        }

        return false
    }

    fun cosmeticScript(): String = """
        (function() {
            if (window.__pacbrowseCosmeticInjected) return;
            window.__pacbrowseCosmeticInjected = true;
            const css = `
                ins.adsbygoogle,
                .adsbygoogle,
                div[id^="google_ads_"],
                div[id^="div-gpt-ad"],
                iframe[src*="doubleclick.net"],
                iframe[src*="googlesyndication.com"],
                iframe[id^="google_ads_"],
                .ad-banner, .ad-container, .ad-wrapper, .ad-slot, .ad-unit,
                .sponsored-content, .sponsored-post, .taboola-container,
                #taboola-below-article-thumbnails, #outbrain_widget_0,
                .OUTBRAIN, .ob-widget, [data-ad-slot], [data-ad-client],
                ytd-ad-slot-renderer, ytd-promoted-sparkles-web-renderer,
                ytd-display-ad-renderer, ytd-banner-promo-renderer,
                ytd-in-feed-ad-layout-renderer, #masthead-ad,
                .ytd-mealbar-promo-renderer, tp-yt-paper-dialog:has(yt-mealbar-promo-renderer)
                { display: none !important; visibility: hidden !important; height: 0 !important; min-height: 0 !important; }
            `;
            const style = document.createElement('style');
            style.textContent = css;
            (document.head || document.documentElement).appendChild(style);

            if (location.hostname.includes('youtube.com')) {
                let wasAd = false;
                const hideYtFeedAds = () => {
                    document.querySelectorAll('ytd-ad-slot-renderer, ytd-in-feed-ad-layout-renderer, ytd-promoted-sparkles-web-renderer, ytd-display-ad-renderer, #masthead-ad').forEach(el => {
                        el.style.display = 'none';
                    });
                };
                const skipYtAds = () => {
                    const player = document.querySelector('#movie_player, .html5-video-player');
                    const video = document.querySelector('video.html5-main-video');
                    const isAd = player && (player.classList.contains('ad-showing') || player.classList.contains('ad-interrupting'));
                    if (isAd) {
                        wasAd = true;
                        const skipBtn = document.querySelector('.ytp-ad-skip-button, .ytp-skip-ad-button, .ytp-ad-skip-button-modern, button[class*="skip-button"]');
                        if (skipBtn) skipBtn.click();
                        if (video) {
                            video.muted = true;
                            if (Number.isFinite(video.duration) && video.duration > 0) {
                                video.currentTime = video.duration;
                            } else {
                                video.playbackRate = 16;
                            }
                        }
                    } else if (wasAd && video) {
                        wasAd = false;
                        video.playbackRate = 1;
                        video.muted = false;
                    }
                };
                hideYtFeedAds();
                setInterval(skipYtAds, 250);
                try {
                    const obs = new MutationObserver(() => hideYtFeedAds());
                    obs.observe(document.documentElement, { childList: true, subtree: true });
                } catch (_) {}
            }
        })();
    """.trimIndent()
}
