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
        retryUrl: String,
        isDefaultBrowser: Boolean = false
    ): WebResourceResponse? {
        val rawPath = when {
            url.startsWith("pacbrowse://") -> url.removePrefix("pacbrowse://").trimStart('/')
            url.startsWith(INTERNAL_ORIGIN) -> url.removePrefix(INTERNAL_ORIGIN).trimStart('/')
            else -> return null
        }
        val path = rawPath.substringBefore('?').substringBefore('#')

        return try {
            if (path.startsWith("sfx/") && path.endsWith(".wav")) {
                if (path.contains("..")) return null
                return try {
                    val stream = assets.open(path)
                    WebResourceResponse(
                        "audio/wav",
                        null,
                        200,
                        "OK",
                        mapOf("Access-Control-Allow-Origin" to "*"),
                        stream
                    )
                } catch (_: Exception) {
                    WebResourceResponse("audio/wav", null, ByteArrayInputStream(ByteArray(0)))
                }
            }

            when (path) {
                "icon.png" -> return openBinaryAsset(assets, "icon.png", "image/png")
                "arcade-bg.jpg" -> return openBinaryAsset(assets, "arcade-bg.jpg", "image/jpeg")
                "favicon.ico" -> return openBinaryAsset(assets, "icon.png", "image/png")
                "chess-backdrop.jpg",
                "chess-emblem.jpg",
                "chess-divider.jpg",
                "chess-victory.jpg" ->
                    return openBinaryAsset(assets, "art/$path", "image/jpeg")
                "zone-1-cyan-nebula.webp",
                "zone-2-solar-forge.webp",
                "zone-3-emerald-expanse.webp",
                "zone-4-crimson-void.webp",
                "zone-5-frostbite-belt.webp" ->
                    return openBinaryAsset(assets, "art/$path", "image/webp")
                "enemy-scout.webp",
                "enemy-armored.webp",
                "enemy-bomber.webp",
                "enemy-boss.webp" ->
                    return openBinaryAsset(assets, "art/$path", "image/webp")
            }

            val html = renderFromLoader(
                path.ifEmpty { "newtab" },
                data,
                retryUrl,
                isDefaultBrowser = isDefaultBrowser
            ) { name ->
                assets.open(name).bufferedReader(StandardCharsets.UTF_8).use { it.readText() }
            }
            val bytes = html.toByteArray(StandardCharsets.UTF_8)
            WebResourceResponse(
                "text/html",
                "UTF-8",
                200,
                "OK",
                mapOf("Cache-Control" to "no-store"),
                ByteArrayInputStream(bytes)
            )
        } catch (t: Throwable) {
            val fallbackHtml = buildFallbackErrorHtml(path, t.message ?: "Asset load error")
            WebResourceResponse(
                "text/html",
                "UTF-8",
                ByteArrayInputStream(fallbackHtml.toByteArray(StandardCharsets.UTF_8))
            )
        }
    }

    private fun openBinaryAsset(
        assets: AssetManager,
        assetName: String,
        mimeType: String
    ): WebResourceResponse {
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
            WebResourceResponse(mimeType, null, ByteArrayInputStream(ByteArray(0)))
        }
    }

    fun renderFromLoader(
        page: String,
        data: BrowserData,
        retryUrl: String,
        isDefaultBrowser: Boolean = false,
        readAsset: (String) -> String
    ): String {
        val rawHtml = when (page) {
            "offline" -> {
                val pacCss = readAsset("pacman.css")
                val pacJs = readAsset("pacman.js")
                val retryJson = JSONObject.quote(retryUrl.ifBlank { "https://www.google.com" })
                readAsset("offline.html")
                    .replace("/*PACMAN_CSS*/", pacCss)
                    .replace("/*PACMAN_JS*/", pacJs)
                    .replace("/*ARCADE_BG_DATA_URI*/", "/arcade-bg.jpg")
                    .replace("/*HIGH_SCORE*/0", data.pacman.highScore.toString())
                    .replace("/*RETRY_URL_JSON*/\"https://www.google.com\"", retryJson)
            }
            "settings", "bookmarks", "history", "downloads" -> {
                val pageJson = JSONObject.quote(page)
                val dataJson = data.toJson().toString()
                readAsset("internal.html")
                    .replace("/*PAGE_NAME_JSON*/\"settings\"", pageJson)
                    .replace("/*BROWSER_DATA_JSON*/{}", dataJson)
                    .replace("/*DETECTED_BROWSERS_JSON*/[]", "[]")
                    .replace("/*EXTENSIONS_SUPPORTED_JSON*/false", "false")
                    .replace("/*IS_DEFAULT_BROWSER_JSON*/false", if (isDefaultBrowser) "true" else "false")
                    .replace("/*EXTENSIONS_JSON*/[]", "[]")
            }
            else -> {
                val arcadeOnly = page == "arcade"
                val pacCss = readAsset("pacman.css")
                val pacJs = readAsset("pacman.js")
                val invadersJs = readAsset("invaders.js")
                val chessJs = readAsset("chess.js")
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
                val themeJson = data.toThemeJson(arcadeOnly = arcadeOnly)
                val chessArtJson = JSONObject()
                    .put("backdrop", "/chess-backdrop.jpg")
                    .put("emblem", "/chess-emblem.jpg")
                    .put("divider", "/chess-divider.jpg")
                    .put("victory", "/chess-victory.jpg")
                    .toString()

                readAsset("newtab.html")
                    .replace("/*PACMAN_CSS*/", pacCss)
                    .replace("/*PACMAN_JS*/", pacJs)
                    .replace("/*INVADERS_JS*/", invadersJs)
                    .replace("/*CHESS_JS*/", chessJs)
                    .replace("/*INVADERS_STATS_JSON*/{}", data.toInvadersJson())
                    .replace("/*CHESS_STATS_JSON*/{}", data.toChessJson())
                    .replace("/*CHESS_ART_JSON*/{}", chessArtJson)
                    .replace("/*ICON_DATA_URI*/", "/icon.png")
                    .replace("/*ARCADE_BG_DATA_URI*/", "/arcade-bg.jpg")
                    .replace("pacbrowse://icon.png", "/icon.png")
                    .replace("pacbrowse://arcade-bg.jpg", "/arcade-bg.jpg")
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

    private fun buildFallbackErrorHtml(page: String, message: String): String = """
        <!DOCTYPE html>
        <html>
        <head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
        <title>PacBrowse</title>
        <style>body{background:#080A14;color:#F1F5F9;font-family:sans-serif;padding:24px;}h2{color:#FFD700;}code{color:#38BDF8;}</style>
        </head>
        <body>
        <h2>PacBrowse Page Unavailable</h2>
        <p>Could not load internal page <code>pacbrowse://${page}</code>.</p>
        <p><code>${message.replace("<", "&lt;")}</code></p>
        </body>
        </html>
    """.trimIndent()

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
