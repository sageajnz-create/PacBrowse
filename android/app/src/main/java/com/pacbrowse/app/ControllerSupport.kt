package com.pacbrowse.app

import android.view.KeyEvent
import org.json.JSONArray
import kotlin.math.abs

data class ControllerThemeColors(
    val isLight: Boolean,
    val surfaceBg: Int,
    val pillBg: Int,
    val btnBg: Int,
    val border: Int,
    val text: Int,
    val muted: Int,
    val accent: Int
)

data class ControllerSuggestion(
    val badge: String,
    val label: String,
    val sublabel: String,
    val value: String,
    val kind: String // "replace" | "append"
)

object ControllerSupport {

    fun applyDeadzone(raw: Float, deadzone: Float = 0.17f): Float {
        val a = abs(raw)
        if (a <= deadzone) return 0f
        val scaled = ((a - deadzone) / (1f - deadzone)).coerceIn(0f, 1f)
        return if (raw < 0f) -scaled else scaled
    }

    fun applyRadialDeadzone(x: Float, y: Float, deadzone: Float = 0.16f): Pair<Float, Float> {
        val mag = kotlin.math.hypot(x, y)
        if (mag <= deadzone || mag < 1e-6f) return 0f to 0f
        val scaled = ((mag - deadzone) / (1f - deadzone)).coerceIn(0f, 1f)
        val f = scaled / mag
        return (x * f) to (y * f)
    }

    fun mapKeyCodeToButton(keyCode: Int, isControllerSource: Boolean): String? = when (keyCode) {
        KeyEvent.KEYCODE_BUTTON_A -> "a"
        KeyEvent.KEYCODE_BUTTON_B -> "b"
        KeyEvent.KEYCODE_BUTTON_X -> "x"
        KeyEvent.KEYCODE_BUTTON_Y -> "y"
        KeyEvent.KEYCODE_BUTTON_L1 -> "lb"
        KeyEvent.KEYCODE_BUTTON_R1 -> "rb"
        KeyEvent.KEYCODE_BUTTON_L2 -> "lt"
        KeyEvent.KEYCODE_BUTTON_R2 -> "rt"
        KeyEvent.KEYCODE_BUTTON_START -> "start"
        KeyEvent.KEYCODE_BUTTON_SELECT -> "select"
        KeyEvent.KEYCODE_BUTTON_THUMBL -> "l3"
        KeyEvent.KEYCODE_BUTTON_THUMBR -> "r3"
        KeyEvent.KEYCODE_DPAD_UP -> if (isControllerSource) "dpad_up" else null
        KeyEvent.KEYCODE_DPAD_DOWN -> if (isControllerSource) "dpad_down" else null
        KeyEvent.KEYCODE_DPAD_LEFT -> if (isControllerSource) "dpad_left" else null
        KeyEvent.KEYCODE_DPAD_RIGHT -> if (isControllerSource) "dpad_right" else null
        KeyEvent.KEYCODE_DPAD_CENTER -> if (isControllerSource) "a" else null
        else -> null
    }

    /**
     * Maps gamepad and Android TV remote keycodes into PacBrowse controller actions.
     * TV remotes frequently emit SOURCE_KEYBOARD instead of SOURCE_DPAD and use
     * KEYCODE_ENTER / KEYCODE_MENU / KEYCODE_CHANNEL_* alongside DPAD keys.
     */
    fun mapRemoteKeyCodeToButton(
        keyCode: Int,
        isControllerSource: Boolean,
        isTvRemoteMode: Boolean
    ): String? {
        mapKeyCodeToButton(keyCode, isControllerSource)?.let { return it }
        if (!isTvRemoteMode) return null
        return when (keyCode) {
            KeyEvent.KEYCODE_DPAD_UP -> "dpad_up"
            KeyEvent.KEYCODE_DPAD_DOWN -> "dpad_down"
            KeyEvent.KEYCODE_DPAD_LEFT -> "dpad_left"
            KeyEvent.KEYCODE_DPAD_RIGHT -> "dpad_right"
            KeyEvent.KEYCODE_DPAD_CENTER,
            KeyEvent.KEYCODE_ENTER,
            KeyEvent.KEYCODE_NUMPAD_ENTER -> "a"
            KeyEvent.KEYCODE_MENU,
            KeyEvent.KEYCODE_INFO,
            KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE -> "start"
            KeyEvent.KEYCODE_SEARCH -> "x"
            KeyEvent.KEYCODE_BOOKMARK -> "bookmark"
            KeyEvent.KEYCODE_CHANNEL_UP,
            KeyEvent.KEYCODE_PAGE_UP -> "page_up"
            KeyEvent.KEYCODE_CHANNEL_DOWN,
            KeyEvent.KEYCODE_PAGE_DOWN -> "page_down"
            else -> null
        }
    }

    fun parseGoogleSuggestJson(body: String): List<String> {
        return try {
            val outer = JSONArray(body)
            val arr = outer.optJSONArray(1) ?: return emptyList()
            buildList {
                for (i in 0 until arr.length()) {
                    val s = arr.optString(i).trim()
                    if (s.isNotEmpty()) add(s)
                }
            }
        } catch (_: Exception) {
            emptyList()
        }
    }

    fun buildSyncedSuggestions(
        query: String,
        source: String,
        inputType: String,
        bookmarks: List<Bookmark>,
        history: List<HistoryEntry>,
        webSuggestions: List<String>
    ): List<ControllerSuggestion> {
        val out = mutableListOf<ControllerSuggestion>()
        val seen = HashSet<String>()
        val q = query.trim()
        val ql = q.lowercase()

        fun addItem(badge: String, label: String, sublabel: String, value: String, kind: String) {
            val key = "$kind:${value.lowercase()}"
            if (seen.add(key)) {
                out.add(ControllerSuggestion(badge, label, sublabel, value, kind))
            }
        }

        if (source == "omnibox") {
            if (ql.isEmpty()) {
                for (b in bookmarks.take(3)) {
                    addItem("★", b.title.ifBlank { b.url }, b.url, b.url, "replace")
                }
                for (h in history.take(4)) {
                    addItem("🕒", h.title.ifBlank { h.url }, h.url, h.url, "replace")
                }
                addItem("🌐", "Google", "google.com", "https://www.google.com", "replace")
                addItem("▶", "YouTube", "youtube.com", "https://www.youtube.com", "replace")
                addItem("⌨", "GitHub", "github.com", "https://github.com", "replace")
                return out.take(10)
            }

            for (b in bookmarks) {
                if (b.title.lowercase().contains(ql) || b.url.lowercase().contains(ql)) {
                    addItem("★", b.title.ifBlank { b.url }, b.url, b.url, "replace")
                    if (out.size >= 4) break
                }
            }
            for (h in history) {
                if (h.title.lowercase().contains(ql) || h.url.lowercase().contains(ql)) {
                    addItem("🕒", h.title.ifBlank { h.url }, h.url, h.url, "replace")
                    if (out.size >= 6) break
                }
            }
            for (ws in webSuggestions) {
                addItem("🔍", ws, "Search", ws, "replace")
                if (out.size >= 10) break
            }
            if (!q.contains(' ') && !q.contains('.')) {
                listOf(".com", ".org", ".net", ".co.nz").forEach { tld ->
                    addItem("🌐", "$q$tld", "Open URL", "https://$q$tld", "replace")
                }
            }
            return out.take(10)
        }

        // Page input mode (search boxes, email fields, forms)
        val isEmail = inputType.lowercase() == "email" || ql.contains('@')
        if (isEmail) {
            val domains = listOf("@gmail.com", "@outlook.com", "@yahoo.com", "@icloud.com")
            if (ql.contains('@')) {
                val atPart = ql.substringAfterLast('@')
                val prefix = q.substringBeforeLast('@')
                domains.filter { it.removePrefix("@").startsWith(atPart) || atPart.isEmpty() }
                    .forEach { d -> addItem("✉", "$prefix$d", "Email", "$prefix$d", "replace") }
            } else {
                domains.forEach { d -> addItem("✉", d, "Append domain", d, "append") }
            }
        }
        for (ws in webSuggestions.take(5)) {
            addItem("🔍", ws, "Suggestion", ws, "replace")
        }
        if (ql.isNotEmpty() && !q.contains(' ') && !q.contains('.') && !isEmail) {
            listOf(".com", ".org", ".co.nz").forEach { tld ->
                addItem("🌐", tld, "Suffix", tld, "append")
            }
        }
        return out.take(10)
    }
}
