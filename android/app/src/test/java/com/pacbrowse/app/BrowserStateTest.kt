package com.pacbrowse.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class BrowserStateTest {

    @Test
    fun resolvesOmniboxInputsCorrectly() {
        assertEquals("pacbrowse://newtab", BrowserData.resolveOmniboxInput("   ", "google"))
        assertEquals("pacbrowse://settings", BrowserData.resolveOmniboxInput("pacbrowse://settings", "google"))
        assertEquals("https://github.com", BrowserData.resolveOmniboxInput("github.com", "google"))
        assertEquals("http://localhost:8080", BrowserData.resolveOmniboxInput("localhost:8080", "google"))
        assertEquals(
            "https://duckduckgo.com/?q=pacbrowse+android",
            BrowserData.resolveOmniboxInput("pacbrowse android", "duckduckgo")
        )
    }

    @Test
    fun exportsAndImportsPacBrowseSave() {
        val original = BrowserData()
        original.pacman.username = "PacDroid"
        original.pacman.highScore = 12400
        original.settings.themeAccent = "cyber"
        original.whitelist.add("example.org")
        val saveJson = original.toSaveJson()

        val restored = BrowserData()
        assertTrue(restored.importSaveJson(saveJson))
        assertEquals("PacDroid", restored.pacman.username)
        assertEquals(12400L, restored.pacman.highScore)
        assertEquals("cyber", restored.settings.themeAccent)
        assertTrue(restored.whitelist.contains("example.org"))

        assertFalse(restored.importSaveJson("{\"format\":\"invalid\"}"))
    }

    @Test
    fun emitsArcadeThemeAndPacStyleMetadata() {
        val data = BrowserData()
        assertTrue(data.settings.workMode)
        val defaultTheme = data.toThemeJson()
        assertTrue(defaultTheme.contains("\"work_mode\":true"))
        assertTrue(defaultTheme.contains("\"arcade_only\":false"))

        val arcadeTheme = data.toThemeJson(arcadeOnly = true)
        assertTrue(arcadeTheme.contains("\"work_mode\":false"))
        assertTrue(arcadeTheme.contains("\"arcade_only\":true"))

        data.pacman.style = PacStyle(color = "#22d3ee", hat = "crown", trail = "rainbow")
        val pacJson = data.toPacJson()
        assertTrue(pacJson.contains("\"pac_style\""))
        assertTrue(pacJson.contains("\"player_id\""))
        assertTrue(pacJson.contains("\"crown\""))
    }

    @Test
    fun migratesLegacyBrokenLeaderboardEndpoint() {
        assertEquals(
            Settings.DEFAULT_LEADERBOARD_ENDPOINT,
            Settings().leaderboardEndpoint
        )
        val legacyJson = org.json.JSONObject()
            .put("leaderboard_endpoint", "https://pacbrowse-leaderboard.pacbrowse.workers.dev")
        assertEquals(
            Settings.DEFAULT_LEADERBOARD_ENDPOINT,
            Settings.fromJson(legacyJson).leaderboardEndpoint
        )
        val customJson = org.json.JSONObject()
            .put("leaderboard_endpoint", "https://custom.example.workers.dev/")
        assertEquals(
            "https://custom.example.workers.dev",
            Settings.fromJson(customJson).leaderboardEndpoint
        )
    }
}
