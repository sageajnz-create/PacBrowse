package com.pacbrowse.app

import android.content.res.AssetManager
import android.webkit.WebResourceResponse
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayInputStream
import java.nio.charset.StandardCharsets

object PageRenderer {

    const val INTERNAL_ORIGIN = "https://pacbrowse.app"

    private val IPC_SHIM = """
        <script>
        if (!window.ipc) {
            window.ipc = {
                postMessage: function(msg) {
                    if (window.PacBrowseBridge && typeof window.PacBrowseBridge.postMessage === 'function') {
                        window.PacBrowseBridge.postMessage(typeof msg === 'string' ? msg : JSON.stringify(msg));
                    }
                }
            };
        }
        </script>
    """.trimIndent()

    fun toWebViewUrl(url: String): String {
        if (!url.startsWith("pacbrowse://")) return url
        val page = url.removePrefix("pacbrowse://").trimStart('/')
        return if (page.isEmpty()) "$INTERNAL_ORIGIN/newtab" else "$INTERNAL_ORIGIN/$page"
    }

    fun toDisplayUrl(url: String): String {
        if (url.startsWith(INTERNAL_ORIGIN)) {
            val path = url.removePrefix(INTERNAL_ORIGIN).trimStart('/')
            return if (path.isEmpty()) "pacbrowse://newtab" else "pacbrowse://$path"
        }
        return url
    }

    fun isInternalUrl(url: String): Boolean =
        url.startsWith("pacbrowse://") || url.startsWith(INTERNAL_ORIGIN)

    fun interceptInternalRequest(
        url: String,
        assets: AssetManager,
        data: BrowserData,
        retryUrl: String
    ): WebResourceResponse? {
        val path = when {
            url.startsWith("pacbrowse://") -> url.removePrefix("pacbrowse://").trimStart('/')
            url.startsWith(INTERNAL_ORIGIN) -> url.removePrefix(INTERNAL_ORIGIN).trimStart('/')
            else -> return null
        }.substringBefore('?').substringBefore('#')

        if (path.startsWith("sfx/") && path.endsWith(".wav")) {
            val fileName = path.removePrefix("sfx/")
            if (fileName.contains("..") || fileName.contains('/')) return null
            return try {
                val stream = assets.open("sfx/$fileName")
                WebResourceResponse(
                    "audio/wav",
                    null,
                    200,
                    "OK",
                    mapOf("Access-Control-Allow-Origin" to "*"),
                    stream
                )
            } catch (_: Exception) {
                null
            }
        }

        when (path) {
            "icon.png" -> return openBinaryAsset(assets, "icon.png", "image/png")
            "arcade-bg.jpg" -> return openBinaryAsset(assets, "arcade-bg.jpg", "image/jpeg")
            "favicon.ico" -> return openBinaryAsset(assets, "icon.png", "image/png")
        }

        val html = renderHtml(path.ifEmpty { "newtab" }, assets, data, retryUrl)
        val bytes = html.toByteArray(StandardCharsets.UTF_8)
        return WebResourceResponse(
            "text/html",
            "UTF-8",
            200,
            "OK",
            mapOf("Cache-Control" to "no-store"),
            ByteArrayInputStream(bytes)
        )
    }

    private fun openBinaryAsset(
        assets: AssetManager,
        assetName: String,
        mimeType: String
    ): WebResourceResponse? {
        return try {
            val stream = assets.open(assetName)
            WebResourceResponse(
                mimeType,
                null,
                200,
                "OK",
                mapOf("Access-Control-Allow-Origin" to "*"),
                stream
            )
        } catch (_: Exception) {
            null
        }
    }

    private fun readTextAsset(assets: AssetManager, name: String): String {
        return assets.open(name).bufferedReader(StandardCharsets.UTF_8).use { it.readText() }
    }

    fun renderHtml(
        page: String,
        assets: AssetManager,
        data: BrowserData,
        retryUrl: String
    ): String {
        val rawHtml = when (page) {
            "offline" -> {
                val pacCss = readTextAsset(assets, "pacman.css")
                val pacJs = readTextAsset(assets, "pacman.js")
                val retryJson = JSONObject.quote(retryUrl.ifBlank { "https://www.google.com" })
                readTextAsset(assets, "offline.html")
                    .replace("/*PACMAN_CSS*/", pacCss)
                    .replace("/*PACMAN_JS*/", pacJs)
                    .replace("/*HIGH_SCORE*/0", data.pacman.highScore.toString())
                    .replace("/*RETRY_URL_JSON*/\"https://www.google.com\"", retryJson)
            }
            "settings", "bookmarks", "history", "downloads" -> {
                val pageJson = JSONObject.quote(page)
                val dataJson = data.toJson().toString()
                readTextAsset(assets, "internal.html")
                    .replace("/*PAGE_NAME_JSON*/\"settings\"", pageJson)
                    .replace("/*BROWSER_DATA_JSON*/{}", dataJson)
                    .replace("/*DETECTED_BROWSERS_JSON*/[]", "[]")
            }
            else -> {
                val pacCss = readTextAsset(assets, "pacman.css")
                val pacJs = readTextAsset(assets, "pacman.js")
                val bmsJson = JSONArray().apply {
                    data.bookmarks.forEach { put(it.toJson()) }
                }.toString()
                val histJson = JSONArray().apply {
                    data.history.take(80).forEach { put(it.toJson()) }
                }.toString()
                val abJson = JSONObject()
                    .put("enabled", data.settings.adblockEnabled)
                    .put("totalBlocked", data.totalAdsBlocked)
                    .toString()
                val pacJson = data.toPacJson()
                val endpointJson = JSONObject.quote(data.settings.leaderboardEndpoint)
                val themeJson = data.toThemeJson()

                readTextAsset(assets, "newtab.html")
                    .replace("/*PACMAN_CSS*/", pacCss)
                    .replace("/*PACMAN_JS*/", pacJs)
                    .replace("/*HIGH_SCORE*/0", data.pacman.highScore.toString())
                    .replace("/*PACMAN_STATS_JSON*/{}", pacJson)
                    .replace("/*LEADERBOARD_ENDPOINT_JSON*/\"\"", endpointJson)
                    .replace("/*THEME_JSON*/{}", themeJson)
                    .replace("/*BOOKMARKS_JSON*/[]", bmsJson)
                    .replace("/*HISTORY_JSON*/[]", histJson)
                    .replace("/*ADBLOCK_JSON*/{ enabled: true, totalBlocked: 0 }", abJson)
            }
        }

        return injectIpcShim(rawHtml)
    }

    private fun injectIpcShim(html: String): String {
        val headIdx = html.indexOf("<head>", ignoreCase = true)
        return if (headIdx >= 0) {
            val insertAt = headIdx + 6
            html.substring(0, insertAt) + "\n" + IPC_SHIM + "\n" + html.substring(insertAt)
        } else {
            IPC_SHIM + "\n" + html
        }
    }
}
