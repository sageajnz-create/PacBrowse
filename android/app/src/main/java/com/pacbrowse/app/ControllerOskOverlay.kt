package com.pacbrowse.app

import android.content.Context
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.os.Handler
import android.os.SystemClock
import android.text.TextUtils
import android.util.TypedValue
import android.view.Gravity
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.GridLayout
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import android.widget.TextView
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder
import java.util.concurrent.ExecutorService
import java.util.concurrent.atomic.AtomicInteger
import kotlin.math.abs

private fun ctxDp(context: Context, v: Int): Int =
    (v * context.resources.displayMetrics.density).toInt()

private fun ctxDpF(context: Context, v: Float): Float =
    v * context.resources.displayMetrics.density

private fun makePanelBox(
    context: Context,
    fill: Int,
    stroke: Int,
    radiusDp: Float,
    strokeDp: Float
): GradientDrawable = GradientDrawable().apply {
    shape = GradientDrawable.RECTANGLE
    cornerRadius = ctxDpF(context, radiusDp)
    setColor(fill)
    if (strokeDp > 0f) setStroke(ctxDp(context, strokeDp.toInt().coerceAtLeast(1)), stroke)
}

private class StickRepeatHelper(private val onDir: (String) -> Unit) {
    private var lastDir: String? = null
    private var sinceMs = 0L
    private var lastFireMs = 0L

    fun feed(lx: Float, ly: Float) {
        val dir = when {
            abs(lx) > abs(ly) -> when {
                lx > 0.55f -> "dpad_right"
                lx < -0.55f -> "dpad_left"
                else -> null
            }
            else -> when {
                ly > 0.55f -> "dpad_down"
                ly < -0.55f -> "dpad_up"
                else -> null
            }
        }
        val now = SystemClock.uptimeMillis()
        if (dir == null) {
            lastDir = null
        } else if (dir != lastDir) {
            lastDir = dir
            sinceMs = now
            lastFireMs = now
            onDir(dir)
        } else if (now - sinceMs >= 240L && now - lastFireMs >= 110L) {
            lastFireMs = now
            onDir(dir)
        }
    }

    fun reset() {
        lastDir = null
    }
}

class ControllerOskOverlay(
    private val context: Context,
    private val hostContainer: FrameLayout,
    private val mainHandler: Handler,
    private val bgExecutor: ExecutorService,
    private val dataProvider: () -> BrowserData,
    private val themeProvider: () -> ControllerThemeColors,
    private val onSync: (source: String, value: String, submit: Boolean) -> Unit,
    private val onClose: () -> Unit
) {
    private val layers: Map<String, List<List<String>>> = mapOf(
        "lower" to listOf(
            listOf("1", "2", "3", "4", "5", "6", "7", "8", "9", "0"),
            listOf("q", "w", "e", "r", "t", "y", "u", "i", "o", "p"),
            listOf("a", "s", "d", "f", "g", "h", "j", "k", "l", "-"),
            listOf("⇧", "z", "x", "c", "v", "b", "n", "m", ".", "/", "⌫"),
            listOf("Sym", "@", ":", "Space", "Clear", "Go ✓")
        ),
        "upper" to listOf(
            listOf("!", "@", "#", "$", "%", "&", "*", "(", ")", "-"),
            listOf("Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P"),
            listOf("A", "S", "D", "F", "G", "H", "J", "K", "L", "_"),
            listOf("abc", "Z", "X", "C", "V", "B", "N", "M", ".", "/", "⌫"),
            listOf("Sym", "@", ":", "Space", "Clear", "Go ✓")
        ),
        "sym" to listOf(
            listOf("1", "2", "3", "4", "5", "6", "7", "8", "9", "0"),
            listOf("!", "@", "#", "$", "%", "^", "&", "*", "(", ")"),
            listOf("-", "_", "=", "+", "[", "]", "{", "}", "\\", "|"),
            listOf("abc", ";", ":", "'", "\"", ",", ".", "<", ">", "?", "⌫"),
            listOf("/", "~", "_", "Space", "Clear", "Go ✓")
        )
    )

    private var backdropView: FrameLayout? = null
    private var badgeView: TextView? = null
    private var layerTagView: TextView? = null
    private var previewView: TextView? = null
    private var suggScroll: HorizontalScrollView? = null
    private var suggRow: LinearLayout? = null
    private var keysContainer: LinearLayout? = null

    private var currentSource = "omnibox"
    private var currentPlaceholder = ""
    private var currentInputType = "text"
    private var currentValue = ""
    private var currentLayer = "lower"
    private var selRow = 1
    private var selCol = 0
    private var selSuggIdx = 0

    private val keyViews = mutableListOf<List<TextView>>()
    private val suggViews = mutableListOf<TextView>()
    private var suggestions: List<ControllerSuggestion> = emptyList()
    private var webSuggestions: List<String> = emptyList()
    private val queryVersion = AtomicInteger(0)
    private var pendingFetch: Runnable? = null
    private val stickRepeater = StickRepeatHelper { dir -> handleButton(dir, true) }

    val isShowing: Boolean
        get() = backdropView != null

    fun show(source: String, initialValue: String, placeholder: String, inputType: String) {
        dismissInternal(notify = false)
        currentSource = source
        currentValue = initialValue
        currentPlaceholder = placeholder
        currentInputType = inputType
        currentLayer = "lower"
        selRow = 1
        selCol = 0
        selSuggIdx = 0
        webSuggestions = emptyList()
        stickRepeater.reset()

        val pal = themeProvider()
        val backdrop = FrameLayout(context).apply {
            setBackgroundColor(0x9E020612.toInt())
            isClickable = true
            isFocusable = false
            setOnClickListener { dismiss() }
        }

        val card = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            isClickable = true
            setPadding(ctxDp(context, 10), ctxDp(context, 10), ctxDp(context, 10), ctxDp(context, 10))
            background = makePanelBox(context, pal.surfaceBg, pal.border, 16f, 1.5f)
            elevation = ctxDpF(context, 16f)
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT,
                Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL
            ).apply {
                val margin = ctxDp(context, 10)
                setMargins(margin, margin, margin, margin)
            }
        }

        val topBar = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = ctxDp(context, 6) }
        }
        badgeView = TextView(context).apply {
            text = if (source == "omnibox") "SEARCH / URL" else "PAGE INPUT"
            textSize = 10f
            setTypeface(Typeface.MONOSPACE, Typeface.BOLD)
            setTextColor(0xFF04101A.toInt())
            setPadding(ctxDp(context, 8), ctxDp(context, 4), ctxDp(context, 8), ctxDp(context, 4))
            background = makePanelBox(context, pal.accent, pal.accent, 999f, 0f)
        }
        previewView = TextView(context).apply {
            textSize = 14f
            setTypeface(null, Typeface.BOLD)
            setSingleLine(true)
            ellipsize = TextUtils.TruncateAt.START
            setPadding(ctxDp(context, 10), ctxDp(context, 6), ctxDp(context, 10), ctxDp(context, 6))
            background = makePanelBox(context, pal.pillBg, pal.border, 10f, 1f)
            layoutParams = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply {
                marginStart = ctxDp(context, 8)
                marginEnd = ctxDp(context, 8)
            }
        }
        layerTagView = TextView(context).apply {
            text = "abc"
            textSize = 11f
            setTypeface(Typeface.MONOSPACE, Typeface.BOLD)
            setTextColor(pal.muted)
            setPadding(ctxDp(context, 8), ctxDp(context, 4), ctxDp(context, 8), ctxDp(context, 4))
            background = makePanelBox(context, pal.btnBg, pal.border, 8f, 1f)
        }
        topBar.addView(badgeView)
        topBar.addView(previewView)
        topBar.addView(layerTagView)
        card.addView(topBar)

        suggScroll = HorizontalScrollView(context).apply {
            isHorizontalScrollBarEnabled = false
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = ctxDp(context, 6) }
        }
        suggRow = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        suggScroll?.addView(suggRow)
        card.addView(suggScroll)

        keysContainer = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
            )
        }
        card.addView(keysContainer)

        card.addView(TextView(context).apply {
            text = "A Type/Pick · B Close · X Backspace · Y Space · ▲ Suggestions · LT Layer · RT/Start Go"
            textSize = 10f
            setTextColor(pal.muted)
            gravity = Gravity.CENTER
            setPadding(ctxDp(context, 4), ctxDp(context, 6), ctxDp(context, 4), ctxDp(context, 2))
        })

        backdrop.addView(card)
        hostContainer.addView(backdrop)
        backdropView = backdrop

        updatePreview()
        rebuildKeys()
        rebuildSuggestions()
        scheduleWebSuggestFetch()
    }

    fun dismiss() {
        dismissInternal(notify = true)
    }

    private fun dismissInternal(notify: Boolean) {
        pendingFetch?.let { mainHandler.removeCallbacks(it) }
        pendingFetch = null
        queryVersion.incrementAndGet()
        stickRepeater.reset()
        backdropView?.let { hostContainer.removeView(it) }
        backdropView = null
        keyViews.clear()
        suggViews.clear()
        if (notify) onClose()
    }

    fun handleButton(button: String, pressed: Boolean): Boolean {
        if (!isShowing) return false
        if (!pressed) return true
        val rows = layers[currentLayer] ?: layers.getValue("lower")
        when (button) {
            "dpad_left" -> {
                if (selRow == -1) {
                    if (suggestions.isNotEmpty()) selSuggIdx = (selSuggIdx + suggestions.size - 1) % suggestions.size
                } else {
                    val len = rows[selRow].size
                    selCol = (selCol + len - 1) % len
                }
            }
            "dpad_right" -> {
                if (selRow == -1) {
                    if (suggestions.isNotEmpty()) selSuggIdx = (selSuggIdx + 1) % suggestions.size
                } else {
                    val len = rows[selRow].size
                    selCol = (selCol + 1) % len
                }
            }
            "dpad_up" -> {
                if (selRow > 0) {
                    selRow--
                    selCol = selCol.coerceAtMost(rows[selRow].lastIndex)
                } else if (selRow == 0 && suggestions.isNotEmpty()) {
                    selRow = -1
                    selSuggIdx = selSuggIdx.coerceIn(0, suggestions.lastIndex)
                }
            }
            "dpad_down" -> {
                if (selRow == -1) {
                    selRow = 0
                    selCol = selCol.coerceAtMost(rows[0].lastIndex)
                } else if (selRow < rows.lastIndex) {
                    selRow++
                    selCol = selCol.coerceAtMost(rows[selRow].lastIndex)
                }
            }
            "a" -> {
                if (selRow == -1) {
                    suggestions.getOrNull(selSuggIdx)?.let { applySuggestion(it) }
                } else {
                    rows.getOrNull(selRow)?.getOrNull(selCol)?.let { pressKey(it) }
                }
                return true
            }
            "x" -> {
                pressKey("⌫")
                return true
            }
            "y" -> {
                pressKey("Space")
                return true
            }
            "lt" -> {
                currentLayer = when (currentLayer) {
                    "lower" -> "upper"
                    "upper" -> "sym"
                    else -> "lower"
                }
                rebuildKeys()
                return true
            }
            "rt", "start" -> {
                submitAndClose()
                return true
            }
            "b" -> {
                dismiss()
                return true
            }
            else -> return true
        }
        refreshSelectionVisuals()
        return true
    }

    fun handleAnalog(lx: Float, ly: Float) {
        if (!isShowing) return
        stickRepeater.feed(lx, ly)
    }

    private fun pressKey(key: String) {
        when (key) {
            "⇧" -> {
                currentLayer = "upper"
                rebuildKeys()
                return
            }
            "abc" -> {
                currentLayer = "lower"
                rebuildKeys()
                return
            }
            "Sym" -> {
                currentLayer = if (currentLayer == "sym") "lower" else "sym"
                rebuildKeys()
                return
            }
            "⌫" -> {
                if (currentValue.isNotEmpty()) currentValue = currentValue.dropLast(1)
            }
            "Space" -> currentValue += " "
            "Clear" -> currentValue = ""
            "Go ✓" -> {
                submitAndClose()
                return
            }
            else -> currentValue += key
        }
        updatePreview()
        rebuildSuggestions()
        scheduleWebSuggestFetch()
        onSync(currentSource, currentValue, false)
    }

    private fun applySuggestion(item: ControllerSuggestion) {
        currentValue = if (item.kind == "append") currentValue + item.value else item.value
        val shouldSubmit = currentSource == "omnibox"
        onSync(currentSource, currentValue, shouldSubmit)
        if (shouldSubmit) {
            dismiss()
            return
        }
        selRow = 1
        selCol = 0
        updatePreview()
        rebuildSuggestions()
        refreshSelectionVisuals()
    }

    private fun submitAndClose() {
        val value = currentValue
        val src = currentSource
        dismissInternal(notify = true)
        onSync(src, value, true)
    }

    private fun updatePreview() {
        val pal = themeProvider()
        layerTagView?.text = when (currentLayer) {
            "upper" -> "ABC"
            "sym" -> "#+="
            else -> "abc"
        }
        previewView?.let { pv ->
            if (currentValue.isEmpty()) {
                pv.text = currentPlaceholder.ifBlank {
                    if (currentSource == "omnibox") "Type search or URL..." else "Type text..."
                }
                pv.setTextColor(pal.muted)
            } else {
                pv.text = "${currentValue}_"
                pv.setTextColor(pal.text)
            }
        }
    }

    private fun rebuildKeys() {
        val container = keysContainer ?: return
        val rows = layers[currentLayer] ?: layers.getValue("lower")
        val pal = themeProvider()
        container.removeAllViews()
        keyViews.clear()
        if (selRow >= 0) {
            selRow = selRow.coerceIn(0, rows.lastIndex)
            selCol = selCol.coerceIn(0, rows[selRow].lastIndex)
        }

        rows.forEachIndexed { rIdx, rowKeys ->
            val rowLayout = LinearLayout(context).apply {
                orientation = LinearLayout.HORIZONTAL
                layoutParams = LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT,
                    ViewGroup.LayoutParams.WRAP_CONTENT
                ).apply { bottomMargin = ctxDp(context, 4) }
            }
            val rowTvList = mutableListOf<TextView>()
            rowKeys.forEachIndexed { cIdx, keyLabel ->
                val weight = when (keyLabel) {
                    "Space" -> 2.8f
                    "Go ✓" -> 1.9f
                    "⌫", "Clear", "⇧", "abc", "Sym" -> 1.45f
                    else -> 1f
                }
                val tv = TextView(context).apply {
                    text = keyLabel
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, if (keyLabel.length > 2) 12f else 14.5f)
                    setTypeface(null, Typeface.BOLD)
                    gravity = Gravity.CENTER
                    setSingleLine(true)
                    setTextColor(pal.text)
                    setPadding(ctxDp(context, 2), ctxDp(context, 9), ctxDp(context, 2), ctxDp(context, 9))
                    layoutParams = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, weight).apply {
                        if (cIdx > 0) marginStart = ctxDp(context, 4)
                    }
                    setOnClickListener {
                        selRow = rIdx
                        selCol = cIdx
                        pressKey(keyLabel)
                    }
                }
                rowTvList.add(tv)
                rowLayout.addView(tv)
            }
            keyViews.add(rowTvList)
            container.addView(rowLayout)
        }
        refreshSelectionVisuals()
    }

    private fun rebuildSuggestions() {
        val row = suggRow ?: return
        val pal = themeProvider()
        val data = dataProvider()
        suggestions = ControllerSupport.buildSyncedSuggestions(
            query = currentValue,
            source = currentSource,
            inputType = currentInputType,
            bookmarks = data.bookmarks,
            history = data.history,
            webSuggestions = webSuggestions
        )
        row.removeAllViews()
        suggViews.clear()
        if (suggestions.isEmpty()) {
            selSuggIdx = 0
            if (selRow == -1) selRow = 0
            row.addView(TextView(context).apply {
                text = "Start typing for Bookmarks, History & Search suggestions"
                textSize = 11.5f
                setTextColor(pal.muted)
                setPadding(ctxDp(context, 8), ctxDp(context, 6), ctxDp(context, 8), ctxDp(context, 6))
            })
            return
        }
        selSuggIdx = selSuggIdx.coerceIn(0, suggestions.lastIndex)
        suggestions.forEachIndexed { idx, item ->
            val tv = TextView(context).apply {
                text = "${item.badge} ${item.label}"
                textSize = 12f
                maxLines = 1
                ellipsize = TextUtils.TruncateAt.END
                maxWidth = ctxDp(context, 200)
                setPadding(ctxDp(context, 10), ctxDp(context, 6), ctxDp(context, 10), ctxDp(context, 6))
                layoutParams = LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.WRAP_CONTENT,
                    ViewGroup.LayoutParams.WRAP_CONTENT
                ).apply { if (idx > 0) marginStart = ctxDp(context, 6) }
                setOnClickListener {
                    selRow = -1
                    selSuggIdx = idx
                    applySuggestion(item)
                }
            }
            suggViews.add(tv)
            row.addView(tv)
        }
        refreshSelectionVisuals()
    }

    private fun refreshSelectionVisuals() {
        val pal = themeProvider()
        keyViews.forEachIndexed { rIdx, row ->
            val rowLabels = layers[currentLayer]?.getOrNull(rIdx).orEmpty()
            row.forEachIndexed { cIdx, tv ->
                val label = rowLabels.getOrNull(cIdx).orEmpty()
                val active = selRow == rIdx && selCol == cIdx
                val fill = when {
                    active -> pal.accent
                    label == "Go ✓" -> if (pal.isLight) 0xFFDCFCE7.toInt() else 0xFF14352A.toInt()
                    label in setOf("⌫", "Clear", "⇧", "abc", "Sym") -> pal.btnBg
                    else -> pal.pillBg
                }
                val stroke = if (active) pal.accent else pal.border
                tv.background = makePanelBox(context, fill, stroke, 8f, if (active) 2f else 1f)
                tv.setTextColor(
                    when {
                        active -> 0xFF04101A.toInt()
                        label == "Go ✓" -> if (pal.isLight) 0xFF0F766E.toInt() else 0xFF5EEAD4.toInt()
                        else -> pal.text
                    }
                )
            }
        }
        suggViews.forEachIndexed { idx, tv ->
            val active = selRow == -1 && selSuggIdx == idx
            tv.background = makePanelBox(
                context,
                if (active) pal.accent else pal.btnBg,
                if (active) pal.accent else pal.border,
                999f,
                if (active) 2f else 1f
            )
            tv.setTextColor(if (active) 0xFF04101A.toInt() else pal.text)
            if (active) {
                suggScroll?.post {
                    suggScroll?.smoothScrollTo((tv.left - ctxDp(context, 24)).coerceAtLeast(0), 0)
                }
            }
        }
    }

    private fun scheduleWebSuggestFetch() {
        pendingFetch?.let { mainHandler.removeCallbacks(it) }
        val q = currentValue.trim()
        val version = queryVersion.incrementAndGet()
        if (q.length < 2 || q.startsWith("http://") || q.startsWith("https://")) {
            webSuggestions = emptyList()
            return
        }
        val r = Runnable {
            bgExecutor.execute {
                val fetched = try {
                    val url = URL(
                        "https://suggestqueries.google.com/complete/search?client=firefox&q=${
                            URLEncoder.encode(q, "UTF-8")
                        }"
                    )
                    val conn = (url.openConnection() as HttpURLConnection).apply {
                        connectTimeout = 2500
                        readTimeout = 2500
                        setRequestProperty("User-Agent", "Mozilla/5.0")
                    }
                    val body = conn.inputStream.bufferedReader().use { it.readText() }
                    conn.disconnect()
                    ControllerSupport.parseGoogleSuggestJson(body)
                } catch (_: Exception) {
                    emptyList()
                }
                mainHandler.post {
                    if (isShowing && queryVersion.get() == version) {
                        webSuggestions = fetched
                        rebuildSuggestions()
                    }
                }
            }
        }
        pendingFetch = r
        mainHandler.postDelayed(r, 150L)
    }
}

class ControllerCommandOverlay(
    private val context: Context,
    private val hostContainer: FrameLayout,
    private val themeProvider: () -> ControllerThemeColors,
    private val itemsProvider: () -> List<CmdItem>,
    private val onClose: () -> Unit
) {
    data class CmdItem(val icon: String, val label: String, val action: () -> Unit)

    private var backdropView: FrameLayout? = null
    private val tileViews = mutableListOf<LinearLayout>()
    private var currentItems: List<CmdItem> = emptyList()
    private var selIdx = 0
    private val stickRepeater = StickRepeatHelper { dir -> handleButton(dir, true) }

    val isShowing: Boolean
        get() = backdropView != null

    fun show() {
        dismissInternal(notify = false)
        currentItems = itemsProvider()
        selIdx = 0
        stickRepeater.reset()
        val pal = themeProvider()

        val backdrop = FrameLayout(context).apply {
            setBackgroundColor(0x9E020612.toInt())
            isClickable = true
            isFocusable = false
            setOnClickListener { dismiss() }
        }
        val card = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            isClickable = true
            setPadding(ctxDp(context, 14), ctxDp(context, 14), ctxDp(context, 14), ctxDp(context, 14))
            background = makePanelBox(context, pal.surfaceBg, pal.border, 16f, 1.5f)
            elevation = ctxDpF(context, 16f)
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT,
                Gravity.CENTER
            ).apply {
                val m = ctxDp(context, 18)
                setMargins(m, m, m, m)
            }
        }
        card.addView(TextView(context).apply {
            text = "🎮 Controller Command Deck"
            textSize = 15f
            setTypeface(null, Typeface.BOLD)
            setTextColor(pal.accent)
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = ctxDp(context, 10) }
        })

        val cols = if (context.resources.configuration.orientation == android.content.res.Configuration.ORIENTATION_LANDSCAPE) 4 else 3
        val grid = GridLayout(context).apply {
            columnCount = cols
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
            )
        }
        tileViews.clear()
        currentItems.forEachIndexed { idx, item ->
            val tile = LinearLayout(context).apply {
                orientation = LinearLayout.VERTICAL
                gravity = Gravity.CENTER
                setPadding(ctxDp(context, 6), ctxDp(context, 10), ctxDp(context, 6), ctxDp(context, 10))
                layoutParams = GridLayout.LayoutParams().apply {
                    width = 0
                    height = ViewGroup.LayoutParams.WRAP_CONTENT
                    columnSpec = GridLayout.spec(idx % cols, 1f)
                    rowSpec = GridLayout.spec(idx / cols)
                    setMargins(ctxDp(context, 4), ctxDp(context, 4), ctxDp(context, 4), ctxDp(context, 4))
                }
                addView(TextView(context).apply {
                    text = item.icon
                    textSize = 19f
                    gravity = Gravity.CENTER
                })
                addView(TextView(context).apply {
                    text = item.label
                    textSize = 11.5f
                    setTypeface(null, Typeface.BOLD)
                    gravity = Gravity.CENTER
                    setTextColor(pal.text)
                    maxLines = 1
                    ellipsize = TextUtils.TruncateAt.END
                })
                setOnClickListener {
                    dismiss()
                    item.action()
                }
            }
            tileViews.add(tile)
            grid.addView(tile)
        }
        card.addView(grid)
        card.addView(TextView(context).apply {
            text = "D-Pad / Stick Move · A Select · B / Start Close"
            textSize = 10.5f
            setTextColor(pal.muted)
            gravity = Gravity.CENTER
            setPadding(ctxDp(context, 4), ctxDp(context, 10), ctxDp(context, 4), ctxDp(context, 2))
        })

        backdrop.addView(card)
        hostContainer.addView(backdrop)
        backdropView = backdrop
        refreshTiles()
    }

    fun dismiss() {
        dismissInternal(notify = true)
    }

    private fun dismissInternal(notify: Boolean) {
        stickRepeater.reset()
        backdropView?.let { hostContainer.removeView(it) }
        backdropView = null
        tileViews.clear()
        if (notify) onClose()
    }

    fun handleButton(button: String, pressed: Boolean): Boolean {
        if (!isShowing) return false
        if (!pressed) return true
        val cols = if (context.resources.configuration.orientation == android.content.res.Configuration.ORIENTATION_LANDSCAPE) 4 else 3
        val total = currentItems.size
        if (total == 0) {
            dismiss()
            return true
        }
        when (button) {
            "dpad_left" -> selIdx = (selIdx + total - 1) % total
            "dpad_right" -> selIdx = (selIdx + 1) % total
            "dpad_up" -> selIdx = (selIdx - cols).coerceAtLeast(0)
            "dpad_down" -> selIdx = (selIdx + cols).coerceAtMost(total - 1)
            "a" -> {
                val chosen = currentItems.getOrNull(selIdx)
                dismiss()
                chosen?.action?.invoke()
                return true
            }
            "b", "start", "y" -> {
                dismiss()
                return true
            }
        }
        refreshTiles()
        return true
    }

    fun handleAnalog(lx: Float, ly: Float) {
        if (!isShowing) return
        stickRepeater.feed(lx, ly)
    }

    private fun refreshTiles() {
        val pal = themeProvider()
        tileViews.forEachIndexed { idx, tile ->
            val active = idx == selIdx
            tile.background = makePanelBox(
                context,
                if (active) pal.accent else pal.pillBg,
                if (active) pal.accent else pal.border,
                12f,
                if (active) 2f else 1f
            )
            val labelTv = tile.getChildAt(1) as? TextView
            labelTv?.setTextColor(if (active) 0xFF04101A.toInt() else pal.text)
        }
    }
}
