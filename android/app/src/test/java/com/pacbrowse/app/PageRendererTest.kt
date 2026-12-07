package com.pacbrowse.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

class PageRendererTest {

    @Test
    fun convertsInternalUrlsBackAndForth() {
        assertEquals("https://pacbrowse.app/newtab", PageRenderer.toWebViewUrl("pacbrowse://newtab"))
        assertEquals("https://pacbrowse.app/arcade", PageRenderer.toWebViewUrl("pacbrowse://arcade"))
        assertEquals(
            "https://pacbrowse.app/newtab?customize=pac",
            PageRenderer.toWebViewUrl("pacbrowse://newtab?customize=pac")
        )
        assertEquals("pacbrowse://settings", PageRenderer.toDisplayUrl("https://pacbrowse.app/settings"))
        assertEquals("pacbrowse://arcade", PageRenderer.toDisplayUrl("https://pacbrowse.app/arcade"))
        assertTrue(PageRenderer.isInternalUrl("https://pacbrowse.app/newtab"))
        assertTrue(PageRenderer.isInternalUrl("https://pacbrowse.app/arcade"))
        assertFalse(PageRenderer.isInternalUrl("https://example.com"))
    }

    @Test
    fun rendersSharedAssetsAndInjectsIpcShim() {
        // Gradle unit test runs with working directory at android/app
        val candidates = listOf(File("../../assets"), File("assets"), File("../assets"))
        val assetsRoot = candidates.firstOrNull { File(it, "newtab.html").exists() }
            ?: error("Could not locate shared assets folder from ${File(".").absolutePath}")

        assertTrue(File(assetsRoot, "sfx/eat_dot_0.wav").exists())
        assertTrue(File(assetsRoot, "sfx/start.wav").exists())
        assertTrue(File(assetsRoot, "icon.png").exists())
        assertTrue(File(assetsRoot, "arcade-bg.jpg").exists())

        val data = BrowserData()
        val loader: (String) -> String = { name -> File(assetsRoot, name).readText() }

        val newtab = PageRenderer.renderFromLoader("newtab", data, "", loader)
        assertTrue(newtab.contains("PacBrowseBridge.postMessage"))
        assertFalse(newtab.contains("/*ICON_DATA_URI*/"))
        assertFalse(newtab.contains("/*ARCADE_BG_DATA_URI*/"))
        assertFalse(newtab.contains("/*PACMAN_JS*/"))
        assertFalse(newtab.contains("/*PACMAN_CSS*/"))
        assertFalse(newtab.contains("/*PACMAN_STATS_JSON*/{}"))
        assertFalse(newtab.contains("/*CHESS_JS*/"))
        assertFalse(newtab.contains("/*CHESS_STATS_JSON*/{}"))
        assertTrue(newtab.contains("\"arcade_only\":false"))

        val arcade = PageRenderer.renderFromLoader("arcade", data, "", loader)
        assertTrue(arcade.contains("PacBrowseBridge.postMessage"))
        assertFalse(arcade.contains("/*ICON_DATA_URI*/"))
        assertFalse(arcade.contains("/*ARCADE_BG_DATA_URI*/"))
        assertFalse(arcade.contains("/*PACMAN_JS*/"))
        assertFalse(arcade.contains("/*PACMAN_CSS*/"))
        assertFalse(arcade.contains("/*CHESS_JS*/"))
        assertFalse(arcade.contains("/*CHESS_STATS_JSON*/{}"))
        assertFalse(arcade.contains("/*CHESS_ART_JSON*/{}"))
        assertTrue(File(assetsRoot, "art/chess-backdrop.jpg").exists())
        assertTrue(File(assetsRoot, "art/chess-emblem.jpg").exists())
        assertTrue(File(assetsRoot, "art/enemy-scout.webp").exists())
        assertTrue(File(assetsRoot, "art/enemy-boss.webp").exists())
        assertTrue(arcade.contains("\"arcade_only\":true"))
        assertTrue(arcade.contains("\"work_mode\":false"))

        val offline = PageRenderer.renderFromLoader("offline", data, "https://example.com", loader)
        assertTrue(offline.contains("https://example.com"))
        assertFalse(offline.contains("/*PACMAN_JS*/"))
        assertFalse(offline.contains("/*ARCADE_BG_DATA_URI*/"))

        val settings = PageRenderer.renderFromLoader("settings", data, "", loader)
        assertTrue(settings.contains("PacBrowseBridge.postMessage"))
        assertFalse(settings.contains("/*BROWSER_DATA_JSON*/{}"))
    }
}
