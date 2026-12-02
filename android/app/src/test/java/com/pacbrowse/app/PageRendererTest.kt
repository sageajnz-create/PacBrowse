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
        assertEquals(
            "https://pacbrowse.app/newtab?customize=pac",
            PageRenderer.toWebViewUrl("pacbrowse://newtab?customize=pac")
        )
        assertEquals("pacbrowse://settings", PageRenderer.toDisplayUrl("https://pacbrowse.app/settings"))
        assertTrue(PageRenderer.isInternalUrl("https://pacbrowse.app/newtab"))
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
        assertFalse(newtab.contains("/*PACMAN_JS*/"))
        assertFalse(newtab.contains("/*PACMAN_CSS*/"))
        assertFalse(newtab.contains("/*PACMAN_STATS_JSON*/{}"))

        val offline = PageRenderer.renderFromLoader("offline", data, "https://example.com", loader)
        assertTrue(offline.contains("https://example.com"))
        assertFalse(offline.contains("/*PACMAN_JS*/"))

        val settings = PageRenderer.renderFromLoader("settings", data, "", loader)
        assertTrue(settings.contains("PacBrowseBridge.postMessage"))
        assertFalse(settings.contains("/*BROWSER_DATA_JSON*/{}"))
    }
}
