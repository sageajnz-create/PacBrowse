package com.pacbrowse.app

import android.view.KeyEvent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ControllerSupportTest {

    @Test
    fun deadzone_filtersNoiseAndScalesFullRange() {
        assertEquals(0f, ControllerSupport.applyDeadzone(0.10f), 0.001f)
        assertEquals(0f, ControllerSupport.applyDeadzone(-0.16f), 0.001f)
        assertEquals(1f, ControllerSupport.applyDeadzone(1.0f), 0.001f)
        assertEquals(-1f, ControllerSupport.applyDeadzone(-1.0f), 0.001f)
        val mid = ControllerSupport.applyDeadzone(0.585f, 0.17f)
        assertTrue(mid > 0.45f && mid < 0.55f)
        val (zeroX, zeroY) = ControllerSupport.applyRadialDeadzone(0.10f, 0.10f, 0.16f)
        assertEquals(0f, zeroX, 0.001f)
        assertEquals(0f, zeroY, 0.001f)
        val (rx, ry) = ControllerSupport.applyRadialDeadzone(0.60f, 0.12f, 0.16f)
        assertTrue(rx > 0f && ry > 0f)
        assertEquals(0.2f, ry / rx, 0.001f)
    }

    @Test
    fun keyMapping_mapsGamepadAndConditionalDpad() {
        assertEquals("a", ControllerSupport.mapKeyCodeToButton(KeyEvent.KEYCODE_BUTTON_A, true))
        assertEquals("start", ControllerSupport.mapKeyCodeToButton(KeyEvent.KEYCODE_BUTTON_START, true))
        assertEquals("dpad_left", ControllerSupport.mapKeyCodeToButton(KeyEvent.KEYCODE_DPAD_LEFT, true))
        assertNull(ControllerSupport.mapKeyCodeToButton(KeyEvent.KEYCODE_DPAD_LEFT, false))
    }

    @Test
    fun remoteKeyMapping_supportsTvRemotesWithoutControllerSource() {
        assertEquals("dpad_up", ControllerSupport.mapRemoteKeyCodeToButton(KeyEvent.KEYCODE_DPAD_UP, false, true))
        assertEquals("a", ControllerSupport.mapRemoteKeyCodeToButton(KeyEvent.KEYCODE_ENTER, false, true))
        assertEquals("a", ControllerSupport.mapRemoteKeyCodeToButton(KeyEvent.KEYCODE_DPAD_CENTER, false, true))
        assertEquals("start", ControllerSupport.mapRemoteKeyCodeToButton(KeyEvent.KEYCODE_MENU, false, true))
        assertEquals("start", ControllerSupport.mapRemoteKeyCodeToButton(KeyEvent.KEYCODE_INFO, false, true))
        assertEquals("x", ControllerSupport.mapRemoteKeyCodeToButton(KeyEvent.KEYCODE_SEARCH, false, true))
        assertEquals("page_up", ControllerSupport.mapRemoteKeyCodeToButton(KeyEvent.KEYCODE_CHANNEL_UP, false, true))
        assertEquals("page_down", ControllerSupport.mapRemoteKeyCodeToButton(KeyEvent.KEYCODE_CHANNEL_DOWN, false, true))
        assertNull(ControllerSupport.mapRemoteKeyCodeToButton(KeyEvent.KEYCODE_DPAD_LEFT, false, false))
    }

    @Test
    fun parseGoogleSuggestJson_extractsSuggestionsSafely() {
        val raw = """["pacbrowse",["pacbrowse github","pacbrowse android","pacbrowse theme"]]"""
        val parsed = ControllerSupport.parseGoogleSuggestJson(raw)
        assertEquals(listOf("pacbrowse github", "pacbrowse android", "pacbrowse theme"), parsed)
        assertEquals(emptyList<String>(), ControllerSupport.parseGoogleSuggestJson("not-json"))
    }

    @Test
    fun buildSyncedSuggestions_combinesBookmarksHistoryAndWeb() {
        val bookmarks = listOf(Bookmark("1", "PacBrowse Repo", "https://github.com/sageajnz-create/PacBrowse", "2026-01-01"))
        val history = listOf(HistoryEntry("GitHub Search", "https://github.com/explore", "2026-01-01"))
        val res = ControllerSupport.buildSyncedSuggestions(
            query = "git",
            source = "omnibox",
            inputType = "url",
            bookmarks = bookmarks,
            history = history,
            webSuggestions = listOf("git clone", "github status")
        )
        assertTrue(res.any { it.badge == "★" && it.value.contains("PacBrowse") })
        assertTrue(res.any { it.badge == "🕒" && it.value.contains("explore") })
        assertTrue(res.any { it.badge == "🔍" && it.value == "git clone" })
        assertTrue(res.any { it.badge == "🌐" && it.value == "https://git.com" })
    }

    @Test
    fun buildSyncedSuggestions_offersEmailSuffixesForEmailInputs() {
        val res = ControllerSupport.buildSyncedSuggestions(
            query = "sage@",
            source = "page",
            inputType = "email",
            bookmarks = emptyList(),
            history = emptyList(),
            webSuggestions = emptyList()
        )
        assertTrue(res.any { it.badge == "✉" && it.value == "sage@gmail.com" })
    }
}
