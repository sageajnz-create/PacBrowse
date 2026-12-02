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
}
