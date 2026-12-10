package com.pacbrowse.app

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class AdBlockerTest {

    @Test
    fun blocksKnownAdDomainsAndSubdomains() {
        val wl = emptySet<String>()
        assertTrue(
            AdBlocker.shouldBlock(
                enabled = true,
                urlStr = "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
                pageHost = "example.com",
                whitelist = wl,
                customRules = emptyList()
            )
        )
        assertTrue(
            AdBlocker.shouldBlock(
                enabled = true,
                urlStr = "https://sub.doubleclick.net/pixel",
                pageHost = "example.com",
                whitelist = wl,
                customRules = emptyList()
            )
        )
    }

    @Test
    fun respectsWhitelistAndDisabledFlag() {
        val wl = setOf("example.com")
        assertFalse(
            AdBlocker.shouldBlock(
                enabled = true,
                urlStr = "https://doubleclick.net/ad.js",
                pageHost = "www.example.com",
                whitelist = wl,
                customRules = emptyList()
            )
        )
        assertFalse(
            AdBlocker.shouldBlock(
                enabled = false,
                urlStr = "https://doubleclick.net/ad.js",
                pageHost = "other.com",
                whitelist = emptySet(),
                customRules = emptyList()
            )
        )
    }

    @Test
    fun blocksCustomRulesAndPathPatterns() {
        assertTrue(
            AdBlocker.shouldBlock(
                enabled = true,
                urlStr = "https://cdn.example.org/tracker/custom-banner.js",
                pageHost = "example.org",
                whitelist = emptySet(),
                customRules = listOf("||custom-banner.js^")
            )
        )
        assertTrue(
            AdBlocker.shouldBlock(
                enabled = true,
                urlStr = "https://www.youtube.com/youtubei/v1/player/ad_break?key=1",
                pageHost = "www.youtube.com",
                whitelist = emptySet(),
                customRules = emptyList()
            )
        )
        assertFalse(
            AdBlocker.shouldBlock(
                enabled = true,
                urlStr = "https://pacbrowse.app/sfx/waka.wav",
                pageHost = "pacbrowse.app",
                whitelist = emptySet(),
                customRules = emptyList()
            )
        )
    }

    @Test
    fun youtubeProbeEndpointsAllowedOnYoutubeOnly() {
        val wl = emptySet<String>()
        assertFalse(
            AdBlocker.shouldBlock(
                enabled = true,
                urlStr = "https://googleads.g.doubleclick.net/pagead/id",
                pageHost = "www.youtube.com",
                whitelist = wl,
                customRules = emptyList()
            )
        )
        assertFalse(
            AdBlocker.shouldBlock(
                enabled = true,
                urlStr = "https://static.doubleclick.net/instream/ad_status.js",
                pageHost = "www.youtube.com",
                whitelist = wl,
                customRules = emptyList()
            )
        )
        assertTrue(
            AdBlocker.shouldBlock(
                enabled = true,
                urlStr = "https://googleads.g.doubleclick.net/pagead/id",
                pageHost = "example.com",
                whitelist = wl,
                customRules = emptyList()
            )
        )
    }

    @Test
    fun cosmeticScriptIsStealthyAndBakesWhitelist() {
        val s = AdBlocker.cosmeticScript(setOf("youtube.com"))
        // No named globals / telemetered tampering a page-side check could spot.
        // No synthetic clicks (isTrusted === false is itself flagged).
        assertFalse(s.contains("__pacbrowse"))
        assertFalse(s.contains("playbackRate"))
        assertFalse(s.contains(".click()"))
        assertTrue(s.contains("\"youtube.com\""))
        assertTrue(s.contains("form#go-popup"))
        assertTrue(s.contains("enumerable: false"))
        // Bait-safe scoping: selectors under ytd-app, player under #movie_player.
        assertTrue(s.contains("ytd-app #masthead-ad"))
        assertTrue(s.contains("querySelector('#movie_player')"))
    }
}
