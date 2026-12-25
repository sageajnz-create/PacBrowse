package com.pacbrowse.app

import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.net.URLEncoder
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.UUID

data class PacStyle(
    var color: String = "#FFD700",
    var hat: String = "none",
    var trail: String = "classic"
) {
    fun toJson(): JSONObject = JSONObject()
        .put("color", color)
        .put("hat", hat)
        .put("trail", trail)

    companion object {
        fun fromJson(obj: JSONObject?): PacStyle {
            if (obj == null) return PacStyle()
            return PacStyle(
                color = obj.optString("color", "#FFD700"),
                hat = obj.optString("hat", "none"),
                trail = obj.optString("trail", "classic")
            )
        }
    }
}

data class PacScoreEntry(
    val score: Long,
    val level: Int,
    val date: String,
    val username: String
) {
    fun toJson(): JSONObject = JSONObject()
        .put("score", score)
        .put("level", level)
        .put("date", date)
        .put("username", username)

    companion object {
        fun fromJson(obj: JSONObject): PacScoreEntry = PacScoreEntry(
            score = obj.optLong("score", 0L),
            level = obj.optInt("level", 1),
            date = obj.optString("date", ""),
            username = obj.optString("username", "")
        )
    }
}

data class PacManStats(
    var username: String = "",
    var style: PacStyle = PacStyle(),
    var highScore: Long = 0L,
    var gamesPlayed: Long = 0L,
    var totalDotsEaten: Long = 0L,
    var highestLevel: Int = 1,
    val recentScores: MutableList<PacScoreEntry> = mutableListOf(),
    var playerId: String = "pb-${UUID.randomUUID().toString().replace("-", "").take(12)}"
) {
    fun toJson(): JSONObject = JSONObject()
        .put("player_id", playerId)
        .put("username", username)
        .put("style", style.toJson())
        .put("pac_style", style.toJson())
        .put("high_score", highScore)
        .put("games_played", gamesPlayed)
        .put("total_dots_eaten", totalDotsEaten)
        .put("highest_level", highestLevel)
        .put("best_level", highestLevel)
        .put("recent_scores", JSONArray().apply {
            recentScores.forEach { put(it.toJson()) }
        })
        .put("leaderboard", JSONArray().apply {
            recentScores.forEach { entry ->
                put(
                    JSONObject()
                        .put("score", entry.score)
                        .put("level", entry.level)
                        .put("achieved_at", entry.date)
                )
            }
        })

    companion object {
        fun fromJson(obj: JSONObject?): PacManStats {
            if (obj == null) return PacManStats()
            val scores = mutableListOf<PacScoreEntry>()
            val arr = obj.optJSONArray("recent_scores")
            if (arr != null) {
                for (i in 0 until arr.length()) {
                    arr.optJSONObject(i)?.let { scores.add(PacScoreEntry.fromJson(it)) }
                }
            }
            val parsedId = obj.optString("player_id", "").ifBlank {
                "pb-${UUID.randomUUID().toString().replace("-", "").take(12)}"
            }
            return PacManStats(
                username = obj.optString("username", ""),
                style = PacStyle.fromJson(obj.optJSONObject("pac_style") ?: obj.optJSONObject("style")),
                highScore = obj.optLong("high_score", 0L),
                gamesPlayed = obj.optLong("games_played", 0L),
                totalDotsEaten = obj.optLong("total_dots_eaten", 0L),
                highestLevel = obj.optInt("highest_level", obj.optInt("best_level", 1)),
                recentScores = scores,
                playerId = parsedId
            )
        }
    }
}

data class GameStats(
    var highScore: Long = 0L,
    var gamesPlayed: Long = 0L,
    var bestLevel: Int = 1,
    val recentScores: MutableList<PacScoreEntry> = mutableListOf()
) {
    fun toJson(): JSONObject = JSONObject()
        .put("high_score", highScore)
        .put("games_played", gamesPlayed)
        .put("best_level", bestLevel)
        .put("recent_scores", JSONArray().apply { recentScores.forEach { put(it.toJson()) } })
        .put("leaderboard", JSONArray().apply {
            recentScores.forEach { entry ->
                put(
                    JSONObject()
                        .put("score", entry.score)
                        .put("level", entry.level)
                        .put("achieved_at", entry.date)
                )
            }
        })

    companion object {
        fun fromJson(obj: JSONObject?): GameStats {
            if (obj == null) return GameStats()
            val scores = mutableListOf<PacScoreEntry>()
            val arr = obj.optJSONArray("recent_scores")
            if (arr != null) {
                for (i in 0 until arr.length()) {
                    arr.optJSONObject(i)?.let { scores.add(PacScoreEntry.fromJson(it)) }
                }
            }
            return GameStats(
                highScore = obj.optLong("high_score", 0L),
                gamesPlayed = obj.optLong("games_played", 0L),
                bestLevel = obj.optInt("best_level", obj.optInt("highest_level", 1)),
                recentScores = scores
            )
        }
    }
}

data class Bookmark(
    val id: String,
    var title: String,
    val url: String,
    val createdAt: String,
    var folder: String = ""
) {
    fun toJson(): JSONObject = JSONObject()
        .put("id", id)
        .put("title", title)
        .put("url", url)
        .put("created_at", createdAt)
        .put("folder", folder)

    companion object {
        fun fromJson(obj: JSONObject): Bookmark = Bookmark(
            id = obj.optString("id", UUID.randomUUID().toString()),
            title = obj.optString("title", "Bookmark"),
            url = obj.optString("url", ""),
            createdAt = obj.optString("created_at", ""),
            folder = obj.optString("folder", "")
        )
    }
}

data class HistoryEntry(
    val title: String,
    val url: String,
    val visitedAt: String
) {
    fun toJson(): JSONObject = JSONObject()
        .put("title", title)
        .put("url", url)
        .put("visited_at", visitedAt)

    companion object {
        fun fromJson(obj: JSONObject): HistoryEntry = HistoryEntry(
            title = obj.optString("title", ""),
            url = obj.optString("url", ""),
            visitedAt = obj.optString("visited_at", "")
        )
    }
}

data class DownloadEntry(
    val id: String,
    val url: String,
    var filename: String,
    var path: String,
    var totalBytes: Long = 0L,
    var receivedBytes: Long = 0L,
    var status: String = "in_progress",
    val startedAt: String,
    var systemDownloadId: Long = -1L
) {
    fun toJson(): JSONObject = JSONObject()
        .put("id", id)
        .put("url", url)
        .put("filename", filename)
        .put("path", path)
        .put("total_bytes", totalBytes)
        .put("received_bytes", receivedBytes)
        .put("status", status)
        .put("started_at", startedAt)

    companion object {
        fun fromJson(obj: JSONObject): DownloadEntry = DownloadEntry(
            id = obj.optString("id", UUID.randomUUID().toString()),
            url = obj.optString("url", ""),
            filename = obj.optString("filename", "download"),
            path = obj.optString("path", ""),
            totalBytes = obj.optLong("total_bytes", 0L),
            receivedBytes = obj.optLong("received_bytes", 0L),
            status = obj.optString("status", "completed"),
            startedAt = obj.optString("started_at", "")
        )
    }
}

data class Settings(
    var adblockEnabled: Boolean = true,
    var cosmeticFiltering: Boolean = true,
    var blockPopups: Boolean = true,
    var showBookmarksBar: Boolean = true,
    var searchEngine: String = "google",
    var leaderboardEndpoint: String = DEFAULT_LEADERBOARD_ENDPOINT,
    var themeAccent: String = "arcade",
    var themeMode: String = "dark",
    var crtEnabled: Boolean = true,
    var workMode: Boolean = true,
    var desktopSite: Boolean = false,
    var defaultBrowserPromptDismissed: Boolean = false
) {
    fun toJson(): JSONObject = JSONObject()
        .put("adblock_enabled", adblockEnabled)
        .put("cosmetic_filtering", cosmeticFiltering)
        .put("block_popups", blockPopups)
        .put("show_bookmarks_bar", showBookmarksBar)
        .put("search_engine", searchEngine)
        .put("leaderboard_endpoint", leaderboardEndpoint)
        .put("theme_accent", themeAccent)
        .put("theme_mode", themeMode)
        .put("crt_enabled", crtEnabled)
        .put("work_mode", workMode)
        .put("desktop_site", desktopSite)
        .put("default_browser_prompt_dismissed", defaultBrowserPromptDismissed)

    companion object {
        const val DEFAULT_LEADERBOARD_ENDPOINT = "https://pacbrowse-leaderboard.pacbrowselb.workers.dev"
        private const val LEGACY_BROKEN_LEADERBOARD_ENDPOINT = "https://pacbrowse-leaderboard.pacbrowse.workers.dev"

        fun normalizeLeaderboardEndpoint(raw: String?): String {
            val clean = raw?.trim()?.trimEnd('/').orEmpty()
            return if (clean.isEmpty() || clean == LEGACY_BROKEN_LEADERBOARD_ENDPOINT) {
                DEFAULT_LEADERBOARD_ENDPOINT
            } else {
                clean
            }
        }

        fun fromJson(obj: JSONObject?): Settings {
            if (obj == null) return Settings()
            return Settings(
                adblockEnabled = obj.optBoolean("adblock_enabled", true),
                cosmeticFiltering = obj.optBoolean("cosmetic_filtering", true),
                blockPopups = obj.optBoolean("block_popups", true),
                showBookmarksBar = obj.optBoolean("show_bookmarks_bar", true),
                searchEngine = obj.optString("search_engine", "google"),
                leaderboardEndpoint = normalizeLeaderboardEndpoint(
                    obj.optString("leaderboard_endpoint", DEFAULT_LEADERBOARD_ENDPOINT)
                ),
                themeAccent = obj.optString("theme_accent", "arcade"),
                themeMode = obj.optString("theme_mode", "dark"),
                crtEnabled = obj.optBoolean("crt_enabled", true),
                workMode = obj.optBoolean("work_mode", true),
                desktopSite = obj.optBoolean("desktop_site", false),
                defaultBrowserPromptDismissed = obj.optBoolean("default_browser_prompt_dismissed", false)
            )
        }
    }
}

class BrowserData(
    val settings: Settings = Settings(),
    val bookmarks: MutableList<Bookmark> = defaultBookmarks(),
    val history: MutableList<HistoryEntry> = mutableListOf(),
    val downloads: MutableList<DownloadEntry> = mutableListOf(),
    val whitelist: MutableSet<String> = mutableSetOf(),
    val customRules: MutableList<String> = mutableListOf(),
    var totalAdsBlocked: Long = 0L,
    val pacman: PacManStats = PacManStats(),
    val invaders: GameStats = GameStats(),
    val chess: GameStats = GameStats()
) {
    fun toJson(): JSONObject = JSONObject()
        .put("settings", settings.toJson())
        .put("bookmarks", JSONArray().apply { bookmarks.forEach { put(it.toJson()) } })
        .put("history", JSONArray().apply { history.forEach { put(it.toJson()) } })
        .put("downloads", JSONArray().apply { downloads.forEach { put(it.toJson()) } })
        .put("whitelist", JSONArray().apply { whitelist.forEach { put(it) } })
        .put("custom_rules", JSONArray().apply { customRules.forEach { put(it) } })
        .put("total_ads_blocked", totalAdsBlocked)
        .put("pacman", pacman.toJson())
        .put("invaders", invaders.toJson())
        .put("chess", chess.toJson())

    fun toPacJson(): String = pacman.toJson().toString()

    fun toInvadersJson(): String = invaders.toJson().toString()

    fun toChessJson(): String = chess.toJson().toString()

    fun toThemeJson(arcadeOnly: Boolean = false): String = JSONObject()
        .put("theme_accent", settings.themeAccent)
        .put("theme_mode", settings.themeMode)
        .put("crt_enabled", settings.crtEnabled)
        .put("work_mode", if (arcadeOnly) false else settings.workMode)
        .put("arcade_only", arcadeOnly)
        .toString()

    fun toDownloadsJson(): String = JSONArray().apply {
        downloads.forEach { put(it.toJson()) }
    }.toString()

    fun toSaveJson(): String = JSONObject()
        .put("format", "pacbrowse-save-v1")
        .put("exported_at", nowTimestamp())
        .put("pacman", pacman.toJson())
        .put("invaders", invaders.toJson())
        .put("chess", chess.toJson())
        .put("bookmarks", JSONArray().apply { bookmarks.forEach { put(it.toJson()) } })
        .put("settings", settings.toJson())
        .put("whitelist", JSONArray().apply { whitelist.forEach { put(it) } })
        .put("custom_rules", JSONArray().apply { customRules.forEach { put(it) } })
        .toString(2)

    fun importSaveJson(raw: String): Boolean {
        return try {
            val obj = JSONObject(raw)
            if (obj.optString("format") != "pacbrowse-save-v1") return false
            obj.optJSONObject("pacman")?.let { p ->
                val parsed = PacManStats.fromJson(p)
                pacman.username = parsed.username
                pacman.style = parsed.style
                pacman.highScore = parsed.highScore
                pacman.gamesPlayed = parsed.gamesPlayed
                pacman.totalDotsEaten = parsed.totalDotsEaten
                pacman.highestLevel = parsed.highestLevel
                pacman.recentScores.clear()
                pacman.recentScores.addAll(parsed.recentScores)
            }
            obj.optJSONObject("invaders")?.let { inv ->
                val parsed = GameStats.fromJson(inv)
                invaders.highScore = parsed.highScore
                invaders.gamesPlayed = parsed.gamesPlayed
                invaders.bestLevel = parsed.bestLevel
                invaders.recentScores.clear()
                invaders.recentScores.addAll(parsed.recentScores)
            }
            obj.optJSONObject("chess")?.let { ch ->
                val parsed = GameStats.fromJson(ch)
                chess.highScore = parsed.highScore
                chess.gamesPlayed = parsed.gamesPlayed
                chess.bestLevel = parsed.bestLevel
                chess.recentScores.clear()
                chess.recentScores.addAll(parsed.recentScores)
            }
            obj.optJSONObject("settings")?.let { s ->
                val parsed = Settings.fromJson(s)
                settings.adblockEnabled = parsed.adblockEnabled
                settings.cosmeticFiltering = parsed.cosmeticFiltering
                settings.blockPopups = parsed.blockPopups
                settings.showBookmarksBar = parsed.showBookmarksBar
                settings.searchEngine = parsed.searchEngine
                settings.themeAccent = parsed.themeAccent
                settings.themeMode = parsed.themeMode
                settings.crtEnabled = parsed.crtEnabled
                settings.workMode = parsed.workMode
            }
            obj.optJSONArray("bookmarks")?.let { arr ->
                bookmarks.clear()
                for (i in 0 until arr.length()) {
                    arr.optJSONObject(i)?.let { bookmarks.add(Bookmark.fromJson(it)) }
                }
            }
            obj.optJSONArray("whitelist")?.let { arr ->
                whitelist.clear()
                for (i in 0 until arr.length()) {
                    val v = arr.optString(i)
                    if (v.isNotBlank()) whitelist.add(v)
                }
            }
            obj.optJSONArray("custom_rules")?.let { arr ->
                customRules.clear()
                for (i in 0 until arr.length()) {
                    val v = arr.optString(i)
                    if (v.isNotBlank()) customRules.add(v)
                }
            }
            true
        } catch (_: Exception) {
            false
        }
    }

    fun recordHistory(title: String, url: String) {
        if (url.startsWith("pacbrowse://") || url.isBlank()) return
        if (history.firstOrNull()?.url == url) return
        history.add(0, HistoryEntry(title.ifBlank { url }, url, nowTimestamp()))
        if (history.size > 500) {
            history.subList(500, history.size).clear()
        }
    }

    fun recordPacScore(score: Long, level: Int) {
        pacman.gamesPlayed += 1
        if (score > pacman.highScore) pacman.highScore = score
        if (level > pacman.highestLevel) pacman.highestLevel = level
        if (score > 0) {
            pacman.recentScores.add(
                0,
                PacScoreEntry(
                    score = score,
                    level = level,
                    date = nowDateOnly(),
                    username = pacman.username
                )
            )
            if (pacman.recentScores.size > 15) {
                pacman.recentScores.subList(15, pacman.recentScores.size).clear()
            }
        }
    }

    fun recordInvadersScore(score: Long, level: Int) {
        invaders.gamesPlayed += 1
        if (score > invaders.highScore) invaders.highScore = score
        if (level > invaders.bestLevel) invaders.bestLevel = level
        if (score > 0) {
            invaders.recentScores.add(
                0,
                PacScoreEntry(
                    score = score,
                    level = level,
                    date = nowDateOnly(),
                    username = pacman.username
                )
            )
            if (invaders.recentScores.size > 15) {
                invaders.recentScores.subList(15, invaders.recentScores.size).clear()
            }
        }
    }

    fun recordChessScore(score: Long, level: Int) {
        chess.gamesPlayed += 1
        if (score > chess.highScore) chess.highScore = score
        if (level > chess.bestLevel) chess.bestLevel = level
        if (score > 0) {
            chess.recentScores.add(
                0,
                PacScoreEntry(
                    score = score,
                    level = level,
                    date = nowDateOnly(),
                    username = pacman.username
                )
            )
            if (chess.recentScores.size > 15) {
                chess.recentScores.subList(15, chess.recentScores.size).clear()
            }
        }
    }

    fun isBookmarked(url: String): Boolean = bookmarks.any { it.url == url }

    fun toggleBookmark(title: String, url: String): Boolean {
        val idx = bookmarks.indexOfFirst { it.url == url }
        return if (idx >= 0) {
            bookmarks.removeAt(idx)
            false
        } else {
            bookmarks.add(
                0,
                Bookmark(
                    id = UUID.randomUUID().toString(),
                    title = title.ifBlank { url },
                    url = url,
                    createdAt = nowTimestamp()
                )
            )
            true
        }
    }

    fun saveToFile(file: File) {
        try {
            file.writeText(toJson().toString())
        } catch (_: Exception) {
        }
    }

    companion object {
        fun defaultBookmarks(): MutableList<Bookmark> = mutableListOf(
            Bookmark("1", "GitHub", "https://github.com", nowTimestamp(), ""),
            Bookmark("2", "Wikipedia", "https://en.wikipedia.org", nowTimestamp(), ""),
            Bookmark("3", "DuckDuckGo", "https://duckduckgo.com", nowTimestamp(), "")
        )

        fun loadFromFile(file: File): BrowserData {
            if (!file.exists()) return BrowserData()
            return try {
                val obj = JSONObject(file.readText())
                val settings = Settings.fromJson(obj.optJSONObject("settings"))
                val bookmarks = mutableListOf<Bookmark>()
                obj.optJSONArray("bookmarks")?.let { arr ->
                    for (i in 0 until arr.length()) {
                        arr.optJSONObject(i)?.let { bookmarks.add(Bookmark.fromJson(it)) }
                    }
                }
                val history = mutableListOf<HistoryEntry>()
                obj.optJSONArray("history")?.let { arr ->
                    for (i in 0 until arr.length()) {
                        arr.optJSONObject(i)?.let { history.add(HistoryEntry.fromJson(it)) }
                    }
                }
                val downloads = mutableListOf<DownloadEntry>()
                obj.optJSONArray("downloads")?.let { arr ->
                    for (i in 0 until arr.length()) {
                        arr.optJSONObject(i)?.let { downloads.add(DownloadEntry.fromJson(it)) }
                    }
                }
                val whitelist = mutableSetOf<String>()
                obj.optJSONArray("whitelist")?.let { arr ->
                    for (i in 0 until arr.length()) {
                        val v = arr.optString(i)
                        if (v.isNotBlank()) whitelist.add(v)
                    }
                }
                val customRules = mutableListOf<String>()
                obj.optJSONArray("custom_rules")?.let { arr ->
                    for (i in 0 until arr.length()) {
                        val v = arr.optString(i)
                        if (v.isNotBlank()) customRules.add(v)
                    }
                }
                val totalAdsBlocked = obj.optLong("total_ads_blocked", 0L)
                val pacman = PacManStats.fromJson(obj.optJSONObject("pacman"))
                val invaders = GameStats.fromJson(obj.optJSONObject("invaders"))
                val chess = GameStats.fromJson(obj.optJSONObject("chess"))
                BrowserData(
                    settings = settings,
                    bookmarks = if (bookmarks.isEmpty()) defaultBookmarks() else bookmarks,
                    history = history,
                    downloads = downloads,
                    whitelist = whitelist,
                    customRules = customRules,
                    totalAdsBlocked = totalAdsBlocked,
                    pacman = pacman,
                    invaders = invaders,
                    chess = chess
                )
            } catch (_: Exception) {
                BrowserData()
            }
        }

        fun nowTimestamp(): String =
            SimpleDateFormat("yyyy-MM-dd HH:mm", Locale.US).format(Date())

        fun nowDateOnly(): String =
            SimpleDateFormat("yyyy-MM-dd", Locale.US).format(Date())

        fun resolveOmniboxInput(raw: String, searchEngine: String): String {
            val trimmed = raw.trim()
            if (trimmed.isEmpty()) return "pacbrowse://newtab"
            if (trimmed.startsWith("pacbrowse://") ||
                trimmed.startsWith("http://") ||
                trimmed.startsWith("https://")
            ) {
                return trimmed
            }
            if (trimmed.startsWith("localhost") || trimmed.startsWith("127.0.0.1")) {
                return "http://$trimmed"
            }
            val looksLikeDomain = !trimmed.contains(' ') &&
                trimmed.contains('.') &&
                !trimmed.startsWith('.') &&
                !trimmed.endsWith('.')
            return if (looksLikeDomain) {
                "https://$trimmed"
            } else {
                searchUrl(trimmed, searchEngine)
            }
        }

        fun searchUrl(query: String, engine: String): String {
            val encoded = URLEncoder.encode(query, "UTF-8")
            return when (engine.lowercase(Locale.US)) {
                "duckduckgo" -> "https://duckduckgo.com/?q=$encoded"
                "bing" -> "https://www.bing.com/search?q=$encoded"
                "brave" -> "https://search.brave.com/search?q=$encoded"
                else -> "https://www.google.com/search?q=$encoded"
            }
        }
    }
}
