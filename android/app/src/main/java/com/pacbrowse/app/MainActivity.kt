package com.pacbrowse.app

import android.annotation.SuppressLint
import android.app.DownloadManager
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.ActivityInfo
import android.content.res.ColorStateList
import android.content.res.Configuration
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.os.Handler
import android.os.Looper
import android.view.KeyEvent
import android.view.LayoutInflater
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.webkit.CookieManager
import android.webkit.JavascriptInterface
import android.webkit.RenderProcessGoneDetail
import android.webkit.URLUtil
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Button
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.PopupMenu
import android.widget.ProgressBar
import android.widget.TextView
import android.widget.Toast
import androidx.activity.OnBackPressedCallback
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AlertDialog
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.FileProvider
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.webkit.WebViewCompat
import com.google.android.material.bottomsheet.BottomSheetDialog
import org.json.JSONObject
import java.io.ByteArrayInputStream
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors

class MainActivity : AppCompatActivity() {

    private data class TabEntry(
        val id: String,
        val webView: WebView,
        var url: String = "pacbrowse://newtab",
        var title: String = "New Tab",
        var sessionBlocked: Int = 0
    )

    private data class ClosedTabInfo(
        val url: String,
        val title: String
    )

    private lateinit var dataFile: File
    private lateinit var data: BrowserData

    private lateinit var rootLayout: View
    private lateinit var chromeBar: View
    private lateinit var webViewContainer: FrameLayout
    private lateinit var btnArcadeBrowseToggle: TextView
    private lateinit var omniboxInput: EditText
    private lateinit var omniboxLock: TextView
    private lateinit var btnBookmark: TextView
    private lateinit var btnShieldWrap: View
    private lateinit var btnShieldIcon: TextView
    private lateinit var shieldBadge: TextView
    private lateinit var btnDownloadsWrap: View
    private lateinit var downloadsBadge: TextView
    private lateinit var btnThemeCycle: TextView
    private lateinit var btnModeToggle: TextView
    private lateinit var btnTabs: TextView
    private lateinit var btnMenu: TextView
    private lateinit var pageProgress: ProgressBar

    private lateinit var findBar: View
    private lateinit var findInput: EditText
    private lateinit var findCount: TextView
    private lateinit var findPrev: View
    private lateinit var findNext: View
    private lateinit var findClose: View

    private val tabs = mutableListOf<TabEntry>()
    private val tabUrls = ConcurrentHashMap<String, String>()
    private val stateLock = Any()
    private val closedTabs = mutableListOf<ClosedTabInfo>()
    private var activeTabIndex = -1
    @Volatile
    private var lastFailedUrl = "https://www.google.com"

    private var fileUploadCallback: ValueCallback<Array<Uri>>? = null
    private var arcadeWebView: WebView? = null
    private var lastCutoutInsets: Insets = Insets.NONE
    private var downloadsSheetDialog: BottomSheetDialog? = null
    private var downloadsListLayout: LinearLayout? = null
    private var downloadsEmptyView: View? = null

    private val mainHandler = Handler(Looper.getMainLooper())
    private val bgExecutor = Executors.newSingleThreadExecutor()

    private val fileChooserLauncher = registerForActivityResult(
        ActivityResultContracts.StartActivityForResult()
    ) { result ->
        val uris = WebChromeClient.FileChooserParams.parseResult(result.resultCode, result.data)
        fileUploadCallback?.onReceiveValue(uris)
        fileUploadCallback = null
    }

    private val importSaveLauncher = registerForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri ->
        if (uri == null) return@registerForActivityResult
        try {
            val content = contentResolver.openInputStream(uri)?.bufferedReader()?.use { it.readText() }
            if (!content.isNullOrBlank() && data.importSaveJson(content)) {
                saveData()
                refreshInternalPages()
                toast("Imported PacBrowse save!")
            } else {
                toast("Invalid .pacbrowse save file")
            }
        } catch (e: Exception) {
            toast("Import failed: ${e.message}")
        }
    }

    private val exportSaveLauncher = registerForActivityResult(
        ActivityResultContracts.CreateDocument("application/json")
    ) { uri ->
        if (uri == null) return@registerForActivityResult
        try {
            contentResolver.openOutputStream(uri)?.use { out ->
                out.write(data.toSaveJson().toByteArray())
            }
            toast("Exported PacBrowse save!")
        } catch (e: Exception) {
            toast("Export failed: ${e.message}")
        }
    }

    private val downloadPoller = object : Runnable {
        override fun run() {
            val changed = pollActiveDownloads()
            if (changed) {
                updateDownloadsBadge()
                refreshDownloadsSheetIfOpen()
                pushDownloadsToPages()
            }
            if (data.downloads.any { it.status == "in_progress" }) {
                mainHandler.postDelayed(this, 600)
            }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        WindowCompat.setDecorFitsSystemWindows(window, false)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            window.attributes = window.attributes.apply {
                layoutInDisplayCutoutMode =
                    WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
            }
        }
        WindowCompat.getInsetsController(window, window.decorView).apply {
            isAppearanceLightStatusBars = false
            isAppearanceLightNavigationBars = false
        }
        setContentView(R.layout.activity_main)

        dataFile = File(filesDir, "pacbrowse_data.json")
        data = BrowserData.loadFromFile(dataFile)

        bindViews()
        setupWindowInsets()
        setupListeners()
        setupBackNavigation()

        val externalLaunchUrl = intent?.dataString?.takeIf {
            it.startsWith("http://") || it.startsWith("https://")
        }
        if (externalLaunchUrl != null && !data.settings.workMode) {
            data.settings.workMode = true
            saveData()
        }

        createTab(externalLaunchUrl ?: "pacbrowse://newtab", select = true)
        updateShieldUi()
        updateDownloadsBadge()
        updateThemeUi()
        applyOrientationAndModeUi()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        val url = intent.dataString ?: return
        if (url.startsWith("http://") || url.startsWith("https://")) {
            if (!data.settings.workMode) {
                setWorkMode(true, showToast = false)
            }
            createTab(url, select = true)
        }
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        ViewCompat.requestApplyInsets(rootLayout)
        if (!data.settings.workMode) {
            applyFullscreenSystemBars(fullscreen = true)
        }
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus && !data.settings.workMode) {
            applyFullscreenSystemBars(fullscreen = true)
        }
    }

    override fun onResume() {
        super.onResume()
        if (!data.settings.workMode) {
            arcadeWebView?.onResume()
            arcadeWebView?.evaluateJavascript(
                "window.__enterAndroidArcade && window.__enterAndroidArcade();",
                null
            )
            applyFullscreenSystemBars(fullscreen = true)
        }
    }

    override fun onPause() {
        super.onPause()
        if (!data.settings.workMode) {
            arcadeWebView?.evaluateJavascript(
                "window.__pauseForBrowse && window.__pauseForBrowse();",
                null
            )
            arcadeWebView?.onPause()
        }
        saveData()
    }

    override fun onDestroy() {
        mainHandler.removeCallbacksAndMessages(null)
        tabs.forEach { it.webView.destroy() }
        arcadeWebView?.destroy()
        arcadeWebView = null
        bgExecutor.shutdownNow()
        super.onDestroy()
    }

    private fun bindViews() {
        rootLayout = findViewById(R.id.root_layout)
        chromeBar = findViewById(R.id.chrome_bar)
        webViewContainer = findViewById(R.id.webview_container)
        btnArcadeBrowseToggle = findViewById(R.id.btn_arcade_browse_toggle)
        omniboxInput = findViewById(R.id.omnibox_input)
        omniboxLock = findViewById(R.id.omnibox_lock)
        btnBookmark = findViewById(R.id.btn_bookmark)
        btnShieldWrap = findViewById(R.id.btn_shield_wrap)
        btnShieldIcon = findViewById(R.id.btn_shield_icon)
        shieldBadge = findViewById(R.id.shield_badge)
        btnDownloadsWrap = findViewById(R.id.btn_downloads_wrap)
        downloadsBadge = findViewById(R.id.downloads_badge)
        btnThemeCycle = findViewById(R.id.btn_theme_cycle)
        btnModeToggle = findViewById(R.id.btn_mode_toggle)
        btnTabs = findViewById(R.id.btn_tabs)
        btnMenu = findViewById(R.id.btn_menu)
        pageProgress = findViewById(R.id.page_progress)

        findBar = findViewById(R.id.find_bar)
        findInput = findViewById(R.id.find_input)
        findCount = findViewById(R.id.find_count)
        findPrev = findViewById(R.id.find_prev)
        findNext = findViewById(R.id.find_next)
        findClose = findViewById(R.id.find_close)
    }

    private fun setupWindowInsets() {
        ViewCompat.setOnApplyWindowInsetsListener(rootLayout) { _, insets ->
            lastCutoutInsets = insets.getInsets(WindowInsetsCompat.Type.displayCutout())
            if (data.settings.workMode) {
                val barsAndIme = insets.getInsets(
                    WindowInsetsCompat.Type.systemBars() or
                        WindowInsetsCompat.Type.ime() or
                        WindowInsetsCompat.Type.displayCutout()
                )
                rootLayout.setPadding(
                    barsAndIme.left,
                    barsAndIme.top,
                    barsAndIme.right,
                    barsAndIme.bottom
                )
            } else {
                rootLayout.setPadding(0, 0, 0, 0)
            }
            updateArcadeSafeAreaUi()
            insets
        }
    }

    private fun updateArcadeSafeAreaUi() {
        val density = resources.displayMetrics.density.coerceAtLeast(1f)
        val lp = btnArcadeBrowseToggle.layoutParams as? FrameLayout.LayoutParams
        if (lp != null) {
            val marginStart = lastCutoutInsets.left + (8 * density).toInt()
            val marginTop = lastCutoutInsets.top + (6 * density).toInt()
            if (lp.marginStart != marginStart || lp.topMargin != marginTop) {
                lp.marginStart = marginStart
                lp.topMargin = marginTop
                btnArcadeBrowseToggle.layoutParams = lp
            }
        }
        if (!data.settings.workMode) {
            val l = (lastCutoutInsets.left / density).toInt()
            val t = (lastCutoutInsets.top / density).toInt()
            val r = (lastCutoutInsets.right / density).toInt()
            val b = (lastCutoutInsets.bottom / density).toInt()
            arcadeWebView?.evaluateJavascript(
                "window.__setAndroidSafeInsets && window.__setAndroidSafeInsets($l,$t,$r,$b);",
                null
            )
        }
    }

    private fun setupListeners() {
        omniboxInput.setOnEditorActionListener { _, actionId, event ->
            if (actionId == EditorInfo.IME_ACTION_GO ||
                (event?.keyCode == KeyEvent.KEYCODE_ENTER && event.action == KeyEvent.ACTION_DOWN)
            ) {
                val resolved = BrowserData.resolveOmniboxInput(
                    omniboxInput.text.toString(),
                    data.settings.searchEngine
                )
                navigateCurrentTab(resolved)
                hideKeyboard(omniboxInput)
                omniboxInput.clearFocus()
                true
            } else {
                false
            }
        }

        btnBookmark.setOnClickListener {
            val tab = currentTab() ?: return@setOnClickListener
            val added = data.toggleBookmark(tab.title, tab.url)
            saveData()
            updateBookmarkStar(tab.url)
            toast(if (added) "Bookmarked!" else "Removed bookmark")
        }

        btnShieldWrap.setOnClickListener {
            data.settings.adblockEnabled = !data.settings.adblockEnabled
            saveData()
            updateShieldUi()
            pushAdblockToPages()
            currentTab()?.webView?.reload()
            toast(if (data.settings.adblockEnabled) "Ghost-Shield ON" else "Ghost-Shield OFF")
        }

        btnDownloadsWrap.setOnClickListener { openDownloadsSheet() }
        btnThemeCycle.setOnClickListener { cycleTheme() }
        btnModeToggle.setOnClickListener { toggleWorkArcadeMode() }
        btnArcadeBrowseToggle.setOnClickListener { setWorkMode(true, showToast = false) }
        btnTabs.setOnClickListener { openTabsSheet() }
        btnMenu.setOnClickListener { showOverflowMenu(it) }

        findInput.setOnEditorActionListener { _, _, _ ->
            currentTab()?.webView?.findAllAsync(findInput.text.toString())
            true
        }
        findPrev.setOnClickListener { currentTab()?.webView?.findNext(false) }
        findNext.setOnClickListener { currentTab()?.webView?.findNext(true) }
        findClose.setOnClickListener { toggleFindBar(false) }
    }

    private fun setupBackNavigation() {
        onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() {
                if (!data.settings.workMode) {
                    setWorkMode(true, showToast = false)
                    return
                }
                if (findBar.visibility == View.VISIBLE) {
                    toggleFindBar(false)
                    return
                }
                val tab = currentTab()
                if (tab != null && tab.webView.canGoBack()) {
                    tab.webView.goBack()
                } else if (tabs.size > 1) {
                    closeTab(activeTabIndex)
                } else {
                    isEnabled = false
                    onBackPressedDispatcher.onBackPressed()
                }
            }
        })
    }

    private fun currentTab(): TabEntry? = tabs.getOrNull(activeTabIndex)

    @SuppressLint("SetJavaScriptEnabled")
    private fun createWebViewForTab(tabId: String): WebView {
        val wv = WebView(this)
        wv.layoutParams = FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.MATCH_PARENT
        )
        wv.setBackgroundColor(Color.parseColor("#080A14"))

        val s = wv.settings
        s.javaScriptEnabled = true
        s.domStorageEnabled = true
        s.databaseEnabled = true
        s.mediaPlaybackRequiresUserGesture = false
        s.useWideViewPort = true
        s.loadWithOverviewMode = true
        s.builtInZoomControls = true
        s.displayZoomControls = false
        s.setSupportMultipleWindows(true)
        s.mixedContentMode = WebSettings.MIXED_CONTENT_COMPATIBILITY_MODE
        applyDesktopMode(wv, data.settings.desktopSite)

        CookieManager.getInstance().setAcceptThirdPartyCookies(wv, true)
        wv.addJavascriptInterface(PacBrowseBridge(tabId), "PacBrowseBridge")

        wv.setFindListener { activeMatchOrdinal, numberOfMatches, isDoneCounting ->
            if (isDoneCounting) {
                val current = if (numberOfMatches > 0) activeMatchOrdinal + 1 else 0
                findCount.text = "$current/$numberOfMatches"
            }
        }

        wv.setDownloadListener { url, userAgent, contentDisposition, mimeType, contentLength ->
            handleDownload(url, userAgent, contentDisposition, mimeType, contentLength)
        }

        wv.webViewClient = object : WebViewClient() {
            override fun shouldInterceptRequest(
                view: WebView?,
                request: WebResourceRequest?
            ): WebResourceResponse? {
                return try {
                    val reqUrl = request?.url?.toString() ?: return null
                    PageRenderer.interceptInternalRequest(reqUrl, assets, data, lastFailedUrl)?.let {
                        return it
                    }

                    val currentUrl = tabUrls[tabId] ?: ""
                    val pageHost = AdBlocker.extractHost(currentUrl)
                    val blocked = synchronized(stateLock) {
                        AdBlocker.shouldBlock(
                            data.settings.adblockEnabled,
                            reqUrl,
                            pageHost,
                            data.whitelist.toSet(),
                            data.customRules.toList()
                        )
                    }
                    if (blocked) {
                        mainHandler.post {
                            data.totalAdsBlocked += 1
                            tabs.find { it.id == tabId }?.let { it.sessionBlocked += 1 }
                            updateShieldUi()
                        }
                        WebResourceResponse(
                            "text/plain",
                            "UTF-8",
                            ByteArrayInputStream(ByteArray(0))
                        )
                    } else {
                        null
                    }
                } catch (_: Throwable) {
                    null
                }
            }

            override fun onRenderProcessGone(
                view: WebView?,
                detail: RenderProcessGoneDetail?
            ): Boolean {
                val idx = tabs.indexOfFirst { it.id == tabId }
                if (idx >= 0) {
                    val old = tabs[idx]
                    val targetUrl = old.url
                    webViewContainer.removeView(old.webView)
                    old.webView.destroy()
                    try {
                        val fresh = createWebViewForTab(tabId)
                        tabs[idx] = TabEntry(id = tabId, webView = fresh, url = targetUrl)
                        tabUrls[tabId] = targetUrl
                        webViewContainer.addView(fresh)
                        if (idx == activeTabIndex) {
                            fresh.visibility = View.VISIBLE
                        } else {
                            fresh.visibility = View.GONE
                        }
                        fresh.loadUrl(PageRenderer.toWebViewUrl(targetUrl))
                    } catch (t: Throwable) {
                        showWebViewRecoveryCard(t)
                    }
                }
                return true
            }

            override fun shouldOverrideUrlLoading(
                view: WebView?,
                request: WebResourceRequest?
            ): Boolean {
                val reqUrl = request?.url?.toString() ?: return false
                if (reqUrl.startsWith("pacbrowse://")) {
                    view?.loadUrl(PageRenderer.toWebViewUrl(reqUrl))
                    return true
                }
                if (!reqUrl.startsWith("http://") && !reqUrl.startsWith("https://") &&
                    !reqUrl.startsWith("about:") && !reqUrl.startsWith("data:")
                ) {
                    try {
                        startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(reqUrl)))
                    } catch (_: Exception) {
                    }
                    return true
                }
                return false
            }

            override fun onPageStarted(view: WebView?, url: String?, favicon: android.graphics.Bitmap?) {
                val tab = tabs.find { it.id == tabId } ?: return
                val displayUrl = PageRenderer.toDisplayUrl(url ?: "pacbrowse://newtab")
                tab.url = displayUrl
                tabUrls[tabId] = displayUrl
                tab.sessionBlocked = 0
                if (currentTab()?.id == tabId) {
                    updateOmnibox(displayUrl)
                    updateShieldUi()
                }
            }

            override fun onPageFinished(view: WebView?, url: String?) {
                val tab = tabs.find { it.id == tabId } ?: return
                val displayUrl = PageRenderer.toDisplayUrl(url ?: "pacbrowse://newtab")
                tab.url = displayUrl
                tabUrls[tabId] = displayUrl
                tab.title = view?.title?.takeIf { it.isNotBlank() } ?: displayUrl
                if (!PageRenderer.isInternalUrl(displayUrl)) {
                    data.recordHistory(tab.title, displayUrl)
                    saveData()
                    if (data.settings.adblockEnabled && data.settings.cosmeticFiltering) {
                        view?.evaluateJavascript(AdBlocker.cosmeticScript(), null)
                    }
                }
                if (currentTab()?.id == tabId) {
                    updateOmnibox(displayUrl)
                    updateBookmarkStar(displayUrl)
                }
            }

            override fun onReceivedError(
                view: WebView?,
                request: WebResourceRequest?,
                error: WebResourceError?
            ) {
                if (request?.isForMainFrame == true) {
                    val failed = request.url?.toString() ?: ""
                    if (!PageRenderer.isInternalUrl(failed)) {
                        lastFailedUrl = failed
                        view?.loadUrl(PageRenderer.toWebViewUrl("pacbrowse://offline"))
                    }
                }
            }
        }

        wv.webChromeClient = object : WebChromeClient() {
            override fun onProgressChanged(view: WebView?, newProgress: Int) {
                if (currentTab()?.id != tabId) return
                if (newProgress in 1..99) {
                    pageProgress.visibility = View.VISIBLE
                    pageProgress.progress = newProgress
                } else {
                    pageProgress.visibility = View.GONE
                }
            }

            override fun onReceivedTitle(view: WebView?, title: String?) {
                val tab = tabs.find { it.id == tabId } ?: return
                if (!title.isNullOrBlank()) tab.title = title
            }

            override fun onCreateWindow(
                view: WebView?,
                isDialog: Boolean,
                isUserGesture: Boolean,
                resultMsg: android.os.Message?
            ): Boolean {
                if (data.settings.blockPopups && !isUserGesture) {
                    data.totalAdsBlocked += 1
                    updateShieldUi()
                    return false
                }
                val href = view?.hitTestResult?.extra
                if (!href.isNullOrBlank()) {
                    createTab(href, select = true)
                    return false
                }
                return false
            }

            override fun onShowFileChooser(
                webView: WebView?,
                filePathCallback: ValueCallback<Array<Uri>>?,
                fileChooserParams: FileChooserParams?
            ): Boolean {
                fileUploadCallback?.onReceiveValue(null)
                fileUploadCallback = filePathCallback
                return try {
                    val intent = fileChooserParams?.createIntent() ?: Intent(Intent.ACTION_GET_CONTENT).apply {
                        addCategory(Intent.CATEGORY_OPENABLE)
                        type = "*/*"
                    }
                    fileChooserLauncher.launch(intent)
                    true
                } catch (_: Exception) {
                    fileUploadCallback = null
                    false
                }
            }
        }

        return wv
    }

    private fun createTab(url: String, select: Boolean) {
        val id = UUID.randomUUID().toString()
        val wv = try {
            createWebViewForTab(id)
        } catch (t: Throwable) {
            showWebViewRecoveryCard(t)
            return
        }
        val entry = TabEntry(id = id, webView = wv, url = url)
        tabs.add(entry)
        tabUrls[id] = url
        webViewContainer.addView(wv)
        wv.loadUrl(PageRenderer.toWebViewUrl(url))
        if (select) {
            switchToTab(tabs.lastIndex)
        } else {
            wv.visibility = View.GONE
        }
        updateTabsCountBadge()
    }

    private fun showWebViewRecoveryCard(error: Throwable) {
        val wvPkg = try {
            WebViewCompat.getCurrentWebViewPackage(this)
        } catch (_: Throwable) {
            null
        }
        val pkgSummary = if (wvPkg != null) {
            "Active WebView provider: ${wvPkg.packageName} (${wvPkg.versionName ?: "unknown"})"
        } else {
            "No active Android System WebView provider detected."
        }
        val panel = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(48, 64, 48, 48)
            setBackgroundColor(Color.parseColor("#080A14"))
        }
        val title = TextView(this).apply {
            text = "WebView Initialization Issue"
            textSize = 20f
            setTextColor(Color.parseColor("#FFD700"))
        }
        val body = TextView(this).apply {
            text = "$pkgSummary\n\nError: ${error.message ?: error.javaClass.simpleName}\n\nTry updating or restarting Android System WebView, then tap Retry."
            textSize = 14f
            setTextColor(Color.parseColor("#CBD5E1"))
            setPadding(0, 24, 0, 32)
        }
        val retryBtn = Button(this).apply {
            text = "Retry Launch"
            setOnClickListener {
                arcadeWebView = null
                webViewContainer.removeAllViews()
                createTab("pacbrowse://newtab", select = true)
                applyOrientationAndModeUi()
            }
        }
        val playBtn = Button(this).apply {
            text = "Open Android System WebView in Play Store"
            setOnClickListener {
                try {
                    startActivity(
                        Intent(
                            Intent.ACTION_VIEW,
                            Uri.parse("https://play.google.com/store/apps/details?id=com.google.android.webview")
                        )
                    )
                } catch (_: Exception) {
                }
            }
        }
        panel.addView(title)
        panel.addView(body)
        panel.addView(retryBtn)
        panel.addView(playBtn)
        arcadeWebView = null
        webViewContainer.removeAllViews()
        webViewContainer.addView(panel)
    }

    private fun switchToTab(index: Int) {
        if (index !in tabs.indices) return
        activeTabIndex = index
        tabs.forEachIndexed { idx, tab ->
            tab.webView.visibility =
                if (data.settings.workMode && idx == index) View.VISIBLE else View.GONE
        }
        val active = tabs[index]
        updateOmnibox(active.url)
        updateBookmarkStar(active.url)
        updateShieldUi()
        updateTabsCountBadge()
    }

    private fun closeTab(index: Int) {
        if (index !in tabs.indices) return
        val removed = tabs.removeAt(index)
        tabUrls.remove(removed.id)
        closedTabs.add(0, ClosedTabInfo(removed.url, removed.title))
        if (closedTabs.size > 15) closedTabs.removeAt(closedTabs.lastIndex)
        webViewContainer.removeView(removed.webView)
        removed.webView.destroy()

        if (tabs.isEmpty()) {
            createTab("pacbrowse://newtab", select = true)
        } else {
            val nextIdx = (index.coerceAtMost(tabs.lastIndex)).coerceAtLeast(0)
            switchToTab(nextIdx)
        }
    }

    private fun navigateCurrentTab(url: String) {
        val tab = currentTab() ?: return
        tab.url = url
        tabUrls[tab.id] = url
        tab.webView.loadUrl(PageRenderer.toWebViewUrl(url))
        updateOmnibox(url)
    }

    private fun updateOmnibox(url: String) {
        if (omniboxInput.hasFocus()) return
        omniboxInput.setText(url)
        omniboxLock.text = when {
            url.startsWith("pacbrowse://") -> "🟡"
            url.startsWith("https://") -> "🔒"
            else -> "🌐"
        }
    }

    private fun updateBookmarkStar(url: String) {
        val marked = data.isBookmarked(url)
        btnBookmark.text = if (marked) "★" else "☆"
        btnBookmark.setTextColor(
            Color.parseColor(if (marked) "#FFD700" else "#94A3B8")
        )
    }

    private fun updateShieldUi() {
        val enabled = data.settings.adblockEnabled
        val tabBlocked = currentTab()?.sessionBlocked ?: 0
        btnShieldIcon.alpha = if (enabled) 1.0f else 0.45f
        shieldBadge.text = if (tabBlocked > 99) "99+" else tabBlocked.toString()
        shieldBadge.backgroundTintList = ColorStateList.valueOf(
            Color.parseColor(if (enabled) "#22C55E" else "#64748B")
        )
    }

    private fun updateTabsCountBadge() {
        btnTabs.text = tabs.size.toString()
    }

    private fun cycleTheme() {
        val order = listOf("arcade", "cyber", "matrix", "amber", "frost")
        val idx = order.indexOf(data.settings.themeAccent)
        val next = order[(idx + 1) % order.size]
        data.settings.themeAccent = next
        saveData()
        updateThemeUi()
        pushThemeToPages()
        val label = next.replaceFirstChar { it.uppercase() }
        toast("Theme: $label")
    }

    private fun updateThemeUi() {
        val accentHex = when (data.settings.themeAccent) {
            "cyber" -> "#F472B6"
            "matrix" -> "#34D399"
            "amber" -> "#FB923C"
            "frost" -> "#BAE6FD"
            else -> "#38BDF8"
        }
        val color = Color.parseColor(accentHex)
        pageProgress.progressTintList = ColorStateList.valueOf(color)
        btnThemeCycle.setTextColor(color)
    }

    private fun toggleWorkArcadeMode() {
        setWorkMode(!data.settings.workMode, showToast = false)
    }

    private fun setWorkMode(work: Boolean, showToast: Boolean = false) {
        if (data.settings.workMode == work) return
        data.settings.workMode = work
        saveData()
        applyOrientationAndModeUi()
        pushWorkModeToPages()
        if (showToast) {
            toast(if (work) "Browse Mode (Portrait)" else "Arcade Mode (Fullscreen)")
        }
    }

    private fun applyFullscreenSystemBars(fullscreen: Boolean) {
        val controller = WindowCompat.getInsetsController(window, window.decorView)
        if (fullscreen) {
            window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            controller.systemBarsBehavior =
                WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            controller.hide(WindowInsetsCompat.Type.systemBars())
        } else {
            window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            controller.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_DEFAULT
            controller.show(WindowInsetsCompat.Type.systemBars())
        }
    }

    private fun applyOrientationAndModeUi() {
        val work = data.settings.workMode
        btnModeToggle.text = if (work) "💼" else "🕹️"
        btnModeToggle.contentDescription =
            if (work) "Switch to Arcade Mode" else "Switch to Browse Mode"
        requestedOrientation = if (work) {
            ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
        } else {
            ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
        }
        applyFullscreenSystemBars(fullscreen = !work)

        if (work) {
            chromeBar.visibility = View.VISIBLE
            btnArcadeBrowseToggle.visibility = View.GONE
            exitArcadeSurface()
            currentTab()?.webView?.let { wv ->
                wv.visibility = View.VISIBLE
                wv.onResume()
            }
        } else {
            hideKeyboard(omniboxInput)
            omniboxInput.clearFocus()
            if (findBar.visibility == View.VISIBLE) {
                toggleFindBar(false)
            }
            downloadsSheetDialog?.dismiss()
            chromeBar.visibility = View.GONE
            pageProgress.visibility = View.GONE
            btnArcadeBrowseToggle.visibility = View.VISIBLE
            tabs.forEach { tab ->
                tab.webView.visibility = View.GONE
                tab.webView.onPause()
            }
            enterArcadeSurface()
        }
        ViewCompat.requestApplyInsets(rootLayout)
    }

    @SuppressLint("SetJavaScriptEnabled")
    private fun createArcadeWebView(): WebView {
        val wv = WebView(this)
        wv.layoutParams = FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.MATCH_PARENT
        )
        wv.setBackgroundColor(Color.parseColor("#080A14"))
        val s = wv.settings
        s.javaScriptEnabled = true
        s.domStorageEnabled = true
        s.databaseEnabled = true
        s.mediaPlaybackRequiresUserGesture = false
        s.useWideViewPort = true
        s.loadWithOverviewMode = true
        s.builtInZoomControls = false
        s.displayZoomControls = false
        wv.addJavascriptInterface(PacBrowseBridge("__arcade__"), "PacBrowseBridge")
        wv.webChromeClient = WebChromeClient()
        wv.webViewClient = object : WebViewClient() {
            override fun shouldInterceptRequest(
                view: WebView?,
                request: WebResourceRequest?
            ): WebResourceResponse? {
                return try {
                    val reqUrl = request?.url?.toString() ?: return null
                    PageRenderer.interceptInternalRequest(reqUrl, assets, data, lastFailedUrl)
                } catch (_: Throwable) {
                    null
                }
            }

            override fun shouldOverrideUrlLoading(
                view: WebView?,
                request: WebResourceRequest?
            ): Boolean {
                val reqUrl = request?.url?.toString() ?: return false
                if (reqUrl.startsWith("pacbrowse://arcade") ||
                    reqUrl.startsWith("${PageRenderer.INTERNAL_ORIGIN}/arcade")
                ) {
                    return false
                }
                setWorkMode(true, showToast = false)
                navigateCurrentTab(reqUrl)
                return true
            }

            override fun onPageFinished(view: WebView?, url: String?) {
                updateArcadeSafeAreaUi()
                view?.evaluateJavascript(
                    "window.__applyTheme && window.__applyTheme(${data.toThemeJson(arcadeOnly = true)});",
                    null
                )
                view?.evaluateJavascript(
                    "window.__onProfileUpdated && window.__onProfileUpdated(${data.toPacJson()});",
                    null
                )
            }

            override fun onRenderProcessGone(
                view: WebView?,
                detail: RenderProcessGoneDetail?
            ): Boolean {
                arcadeWebView?.let { old ->
                    webViewContainer.removeView(old)
                    old.destroy()
                }
                arcadeWebView = null
                if (!data.settings.workMode) {
                    enterArcadeSurface()
                }
                return true
            }
        }
        return wv
    }

    private fun enterArcadeSurface() {
        val existing = arcadeWebView
        if (existing == null) {
            val wv = try {
                createArcadeWebView()
            } catch (t: Throwable) {
                showWebViewRecoveryCard(t)
                return
            }
            arcadeWebView = wv
            webViewContainer.addView(wv)
            wv.loadUrl(PageRenderer.toWebViewUrl("pacbrowse://arcade"))
        } else {
            existing.visibility = View.VISIBLE
            existing.onResume()
            existing.bringToFront()
            updateArcadeSafeAreaUi()
            existing.evaluateJavascript(
                "window.__applyTheme && window.__applyTheme(${data.toThemeJson(arcadeOnly = true)});" +
                    "window.__onProfileUpdated && window.__onProfileUpdated(${data.toPacJson()});" +
                    "window.__enterAndroidArcade && window.__enterAndroidArcade();",
                null
            )
        }
    }

    private fun exitArcadeSurface() {
        arcadeWebView?.let { wv ->
            wv.evaluateJavascript("window.__pauseForBrowse && window.__pauseForBrowse();", null)
            wv.visibility = View.GONE
            wv.onPause()
        }
    }

    private fun updateDownloadsBadge() {
        val active = data.downloads.count { it.status == "in_progress" }
        val total = data.downloads.size
        if (active > 0) {
            downloadsBadge.visibility = View.VISIBLE
            downloadsBadge.text = active.toString()
            downloadsBadge.backgroundTintList = ColorStateList.valueOf(Color.parseColor("#38BDF8"))
        } else if (total > 0) {
            downloadsBadge.visibility = View.VISIBLE
            downloadsBadge.text = total.coerceAtMost(99).toString()
            downloadsBadge.backgroundTintList = ColorStateList.valueOf(Color.parseColor("#22C55E"))
        } else {
            downloadsBadge.visibility = View.GONE
        }
    }

    private fun toggleFindBar(show: Boolean) {
        if (show) {
            findBar.visibility = View.VISIBLE
            findInput.requestFocus()
        } else {
            findBar.visibility = View.GONE
            currentTab()?.webView?.clearMatches()
            findCount.text = "0/0"
            hideKeyboard(findInput)
        }
    }

    private fun applyDesktopMode(wv: WebView, desktop: Boolean) {
        val defaultUa = WebSettings.getDefaultUserAgent(this)
        wv.settings.userAgentString = if (desktop) {
            defaultUa.replace("Mobile", "").replace("Android", "X11; Linux x86_64")
        } else {
            defaultUa
        }
        wv.settings.useWideViewPort = true
        wv.settings.loadWithOverviewMode = true
    }

    private fun openTabsSheet() {
        val dialog = BottomSheetDialog(this)
        val view = layoutInflater.inflate(R.layout.sheet_tabs, null)
        val list = view.findViewById<LinearLayout>(R.id.tabs_list)
        val btnNew = view.findViewById<Button>(R.id.btn_new_tab)
        val btnReopen = view.findViewById<Button>(R.id.btn_reopen_tab)

        btnReopen.isEnabled = closedTabs.isNotEmpty()
        btnReopen.setOnClickListener {
            val last = closedTabs.removeFirstOrNull() ?: return@setOnClickListener
            createTab(last.url, select = true)
            dialog.dismiss()
        }

        btnNew.setOnClickListener {
            createTab("pacbrowse://newtab", select = true)
            dialog.dismiss()
        }

        tabs.forEachIndexed { idx, tab ->
            val row = layoutInflater.inflate(R.layout.item_tab, list, false)
            val titleTv = row.findViewById<TextView>(R.id.tab_title)
            val urlTv = row.findViewById<TextView>(R.id.tab_url)
            val closeBtn = row.findViewById<TextView>(R.id.tab_close)

            titleTv.text = if (idx == activeTabIndex) "● ${tab.title}" else tab.title
            urlTv.text = tab.url
            if (idx == activeTabIndex) {
                titleTv.setTextColor(Color.parseColor("#38BDF8"))
            }

            row.setOnClickListener {
                switchToTab(idx)
                dialog.dismiss()
            }
            closeBtn.setOnClickListener {
                closeTab(idx)
                dialog.dismiss()
                if (tabs.isNotEmpty()) openTabsSheet()
            }
            list.addView(row)
        }

        dialog.setContentView(view)
        dialog.show()
    }

    private fun openDownloadsSheet() {
        val dialog = BottomSheetDialog(this)
        val view = layoutInflater.inflate(R.layout.sheet_downloads, null)
        downloadsListLayout = view.findViewById(R.id.downloads_list)
        downloadsEmptyView = view.findViewById(R.id.dl_empty)
        val btnClear = view.findViewById<Button>(R.id.btn_dl_clear)
        val btnAll = view.findViewById<Button>(R.id.btn_dl_page)

        btnClear.setOnClickListener {
            data.downloads.clear()
            saveData()
            updateDownloadsBadge()
            refreshDownloadsSheetIfOpen()
            pushDownloadsToPages()
        }
        btnAll.setOnClickListener {
            navigateCurrentTab("pacbrowse://downloads")
            dialog.dismiss()
        }

        dialog.setOnDismissListener {
            downloadsSheetDialog = null
            downloadsListLayout = null
            downloadsEmptyView = null
        }

        downloadsSheetDialog = dialog
        refreshDownloadsSheetIfOpen()
        dialog.setContentView(view)
        dialog.show()
    }

    private fun refreshDownloadsSheetIfOpen() {
        val list = downloadsListLayout ?: return
        val empty = downloadsEmptyView ?: return
        list.removeAllViews()
        if (data.downloads.isEmpty()) {
            empty.visibility = View.VISIBLE
            return
        }
        empty.visibility = View.GONE

        for (dl in data.downloads.toList()) {
            val row = layoutInflater.inflate(R.layout.item_download, list, false)
            val nameTv = row.findViewById<TextView>(R.id.dl_filename)
            val statusTv = row.findViewById<TextView>(R.id.dl_status)
            val openBtn = row.findViewById<Button>(R.id.dl_open)
            val removeBtn = row.findViewById<TextView>(R.id.dl_remove)
            val progress = row.findViewById<ProgressBar>(R.id.dl_progress)

            nameTv.text = dl.filename
            val pct = if (dl.totalBytes > 0) ((dl.receivedBytes * 100) / dl.totalBytes).toInt().coerceIn(0, 100) else 0
            statusTv.text = when (dl.status) {
                "completed" -> "Completed • ${formatBytes(dl.totalBytes.coerceAtLeast(dl.receivedBytes))}"
                "failed" -> "Failed"
                else -> "Downloading $pct% • ${formatBytes(dl.receivedBytes)}"
            }
            progress.visibility = if (dl.status == "in_progress") View.VISIBLE else View.GONE
            progress.isIndeterminate = dl.totalBytes <= 0
            progress.progress = pct

            openBtn.isEnabled = dl.status == "completed"
            openBtn.setOnClickListener { openDownloadedFile(dl.path) }
            removeBtn.setOnClickListener {
                data.downloads.removeAll { it.id == dl.id }
                saveData()
                updateDownloadsBadge()
                refreshDownloadsSheetIfOpen()
                pushDownloadsToPages()
            }
            list.addView(row)
        }
    }

    private fun showOverflowMenu(anchor: View) {
        val popup = PopupMenu(this, anchor)
        val menu = popup.menu
        menu.add(0, 1, 0, "Back")
        menu.add(0, 2, 1, "Forward")
        menu.add(0, 3, 2, "Reload")
        menu.add(0, 4, 3, "New Tab")
        menu.add(0, 5, 4, "Bookmarks")
        menu.add(0, 6, 5, "History")
        menu.add(0, 7, 6, "Downloads")
        menu.add(0, 8, 7, "Find in Page")
        menu.add(0, 9, 8, if (data.settings.desktopSite) "✓ Desktop Site" else "Desktop Site")
        menu.add(0, 10, 9, if (data.settings.workMode) "🕹️ Arcade Mode" else "💼 Browse Mode")
        menu.add(0, 11, 10, "Settings")
        menu.add(0, 12, 11, "Share Page")
        menu.add(0, 13, 12, "Export Save (.pacbrowse)")
        menu.add(0, 14, 13, "Import Save (.pacbrowse)")
        menu.add(0, 15, 14, "Check for Updates")

        popup.setOnMenuItemClickListener { item ->
            val tab = currentTab()
            when (item.itemId) {
                1 -> tab?.webView?.takeIf { it.canGoBack() }?.goBack()
                2 -> tab?.webView?.takeIf { it.canGoForward() }?.goForward()
                3 -> tab?.webView?.reload()
                4 -> createTab("pacbrowse://newtab", select = true)
                5 -> navigateCurrentTab("pacbrowse://bookmarks")
                6 -> navigateCurrentTab("pacbrowse://history")
                7 -> navigateCurrentTab("pacbrowse://downloads")
                8 -> toggleFindBar(true)
                9 -> {
                    data.settings.desktopSite = !data.settings.desktopSite
                    saveData()
                    tabs.forEach { applyDesktopMode(it.webView, data.settings.desktopSite) }
                    tab?.webView?.reload()
                    toast(if (data.settings.desktopSite) "Desktop mode ON" else "Mobile mode ON")
                }
                10 -> toggleWorkArcadeMode()
                11 -> navigateCurrentTab("pacbrowse://settings")
                12 -> {
                    val url = tab?.url ?: return@setOnMenuItemClickListener true
                    val shareIntent = Intent(Intent.ACTION_SEND).apply {
                        type = "text/plain"
                        putExtra(Intent.EXTRA_SUBJECT, tab.title)
                        putExtra(Intent.EXTRA_TEXT, url)
                    }
                    startActivity(Intent.createChooser(shareIntent, "Share link"))
                }
                13 -> exportSaveLauncher.launch("PacBrowse-Save.pacbrowse")
                14 -> importSaveLauncher.launch(arrayOf("*/*"))
                15 -> checkForUpdates()
            }
            true
        }
        popup.show()
    }

    private fun handleDownload(
        url: String,
        userAgent: String?,
        contentDisposition: String?,
        mimeType: String?,
        contentLength: Long
    ) {
        val filename = URLUtil.guessFileName(url, contentDisposition, mimeType)
        val dm = getSystemService(Context.DOWNLOAD_SERVICE) as DownloadManager
        val request = DownloadManager.Request(Uri.parse(url)).apply {
            setTitle(filename)
            setDescription("Downloading with PacBrowse")
            if (!userAgent.isNullOrBlank()) addRequestHeader("User-Agent", userAgent)
            val cookies = CookieManager.getInstance().getCookie(url)
            if (!cookies.isNullOrBlank()) addRequestHeader("Cookie", cookies)
            setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED)
            setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, filename)
        }

        val dlId = try {
            dm.enqueue(request)
        } catch (e: Exception) {
            toast("Download failed: ${e.message}")
            return
        }

        val destFile = File(
            Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS),
            filename
        )
        val entry = DownloadEntry(
            id = UUID.randomUUID().toString(),
            url = url,
            filename = filename,
            path = destFile.absolutePath,
            totalBytes = contentLength.coerceAtLeast(0L),
            receivedBytes = 0L,
            status = "in_progress",
            startedAt = BrowserData.nowTimestamp(),
            systemDownloadId = dlId
        )
        data.downloads.add(0, entry)
        saveData()
        updateDownloadsBadge()
        pushDownloadsToPages()
        toast("Downloading $filename…")
        mainHandler.removeCallbacks(downloadPoller)
        mainHandler.postDelayed(downloadPoller, 500)
    }

    private fun pollActiveDownloads(): Boolean {
        val dm = getSystemService(Context.DOWNLOAD_SERVICE) as DownloadManager
        var changed = false
        for (dl in data.downloads) {
            if (dl.status != "in_progress" || dl.systemDownloadId < 0) continue
            val query = DownloadManager.Query().setFilterById(dl.systemDownloadId)
            dm.query(query)?.use { c ->
                if (c.moveToFirst()) {
                    val statusIdx = c.getColumnIndex(DownloadManager.COLUMN_STATUS)
                    val totalIdx = c.getColumnIndex(DownloadManager.COLUMN_TOTAL_SIZE_BYTES)
                    val soFarIdx = c.getColumnIndex(DownloadManager.COLUMN_BYTES_DOWNLOADED_SO_FAR)
                    val localUriIdx = c.getColumnIndex(DownloadManager.COLUMN_LOCAL_URI)
                    val sysStatus = if (statusIdx >= 0) c.getInt(statusIdx) else DownloadManager.STATUS_RUNNING
                    val total = if (totalIdx >= 0) c.getLong(totalIdx) else dl.totalBytes
                    val soFar = if (soFarIdx >= 0) c.getLong(soFarIdx) else dl.receivedBytes
                    val localUri = if (localUriIdx >= 0) c.getString(localUriIdx) else null
                    if (!localUri.isNullOrBlank()) {
                        Uri.parse(localUri).path?.let { dl.path = it }
                    }
                    if (total > 0) dl.totalBytes = total
                    dl.receivedBytes = soFar
                    dl.status = when (sysStatus) {
                        DownloadManager.STATUS_SUCCESSFUL -> "completed"
                        DownloadManager.STATUS_FAILED -> "failed"
                        else -> "in_progress"
                    }
                    changed = true
                }
            }
        }
        if (changed) saveData()
        return changed
    }

    private fun openDownloadedFile(path: String) {
        val file = File(path)
        if (!file.exists()) {
            toast("File not found")
            return
        }
        try {
            val uri = FileProvider.getUriForFile(this, "$packageName.fileprovider", file)
            val mime = contentResolver.getType(uri) ?: "*/*"
            val intent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(uri, mime)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            startActivity(Intent.createChooser(intent, "Open with"))
        } catch (e: Exception) {
            toast("Cannot open file: ${e.message}")
        }
    }

    private fun checkForUpdates() {
        toast("Checking GitHub releases…")
        bgExecutor.execute {
            try {
                val conn = (URL("https://api.github.com/repos/sageajnz-create/PacBrowse/releases/latest")
                    .openConnection() as HttpURLConnection).apply {
                    requestMethod = "GET"
                    setRequestProperty("Accept", "application/vnd.github+json")
                    setRequestProperty("User-Agent", "PacBrowse-Android/${BuildConfig.VERSION_NAME}")
                    connectTimeout = 8000
                    readTimeout = 8000
                }
                val body = conn.inputStream.bufferedReader().use { it.readText() }
                val json = JSONObject(body)
                val tag = json.optString("tag_name", "")
                val htmlUrl = json.optString("html_url", "https://github.com/sageajnz-create/PacBrowse/releases")
                var apkUrl = htmlUrl
                val assetsArr = json.optJSONArray("assets")
                if (assetsArr != null) {
                    for (i in 0 until assetsArr.length()) {
                        val asset = assetsArr.optJSONObject(i) ?: continue
                        if (asset.optString("name") == "PacBrowse-android.apk") {
                            val dl = asset.optString("browser_download_url")
                            if (dl.isNotBlank()) apkUrl = dl
                            break
                        }
                    }
                }
                val latest = tag.removePrefix("v")
                val current = BuildConfig.VERSION_NAME

                mainHandler.post {
                    if (latest.isNotBlank() && isNewerVersion(latest, current)) {
                        AlertDialog.Builder(this)
                            .setTitle("Update Available ($tag)")
                            .setMessage("You are running v$current. PacBrowse $tag is available on GitHub.")
                            .setPositiveButton("Download") { _, _ ->
                                navigateCurrentTab(apkUrl)
                            }
                            .setNegativeButton("Later", null)
                            .show()
                    } else {
                        toast("PacBrowse v$current is up to date!")
                    }
                }
            } catch (e: Exception) {
                mainHandler.post { toast("Update check failed: ${e.message}") }
            }
        }
    }

    private fun isNewerVersion(latest: String, current: String): Boolean {
        val lParts = latest.split('.').map { it.takeWhile { c -> c.isDigit() }.toIntOrNull() ?: 0 }
        val cParts = current.split('.').map { it.takeWhile { c -> c.isDigit() }.toIntOrNull() ?: 0 }
        val maxLen = maxOf(lParts.size, cParts.size)
        for (i in 0 until maxLen) {
            val l = lParts.getOrElse(i) { 0 }
            val c = cParts.getOrElse(i) { 0 }
            if (l != c) return l > c
        }
        return false
    }

    private fun refreshInternalPages() {
        tabs.forEach { tab ->
            if (PageRenderer.isInternalUrl(tab.url)) {
                tab.webView.reload()
            }
        }
        arcadeWebView?.reload()
    }

    private fun pushPacToPages() {
        val js = "window.__onProfileUpdated && window.__onProfileUpdated(${data.toPacJson()});"
        tabs.forEach { if (PageRenderer.isInternalUrl(it.url)) it.webView.evaluateJavascript(js, null) }
        arcadeWebView?.evaluateJavascript(js, null)
    }

    private fun pushAdblockToPages() {
        val js = "window.__onAdblockUpdated && window.__onAdblockUpdated(${data.settings.adblockEnabled}, ${data.totalAdsBlocked});"
        tabs.forEach { if (PageRenderer.isInternalUrl(it.url)) it.webView.evaluateJavascript(js, null) }
    }

    private fun pushWorkModeToPages() {
        val js = "window.__applyTheme && window.__applyTheme(${data.toThemeJson(arcadeOnly = false)});"
        tabs.forEach { if (PageRenderer.isInternalUrl(it.url)) it.webView.evaluateJavascript(js, null) }
    }

    private fun pushThemeToPages() {
        val js = "window.__applyTheme && window.__applyTheme(${data.toThemeJson(arcadeOnly = false)});"
        tabs.forEach { if (PageRenderer.isInternalUrl(it.url)) it.webView.evaluateJavascript(js, null) }
        val arcadeJs = "window.__applyTheme && window.__applyTheme(${data.toThemeJson(arcadeOnly = true)});"
        arcadeWebView?.evaluateJavascript(arcadeJs, null)
    }

    private fun pushDownloadsToPages() {
        val js = "window.__onDownloadsPageUpdated && window.__onDownloadsPageUpdated(${data.toDownloadsJson()});"
        tabs.forEach { if (PageRenderer.isInternalUrl(it.url)) it.webView.evaluateJavascript(js, null) }
    }

    private fun saveData() {
        data.saveToFile(dataFile)
    }

    private fun hideKeyboard(view: View) {
        val imm = getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager
        imm.hideSoftInputFromWindow(view.windowToken, 0)
    }

    private fun formatBytes(bytes: Long): String {
        if (bytes < 1024) return "$bytes B"
        val kb = bytes / 1024.0
        if (kb < 1024) return String.format("%.1f KB", kb)
        val mb = kb / 1024.0
        return String.format("%.2f MB", mb)
    }

    private fun toast(msg: String) {
        Toast.makeText(this, msg, Toast.LENGTH_SHORT).show()
    }

    inner class PacBrowseBridge(private val tabId: String) {
        @JavascriptInterface
        fun postMessage(raw: String) {
            mainHandler.post { handleIpcMessage(tabId, raw) }
        }
    }

    private fun handleIpcMessage(tabId: String, raw: String) {
        val obj = try {
            JSONObject(raw)
        } catch (_: Exception) {
            return
        }
        val cmd = obj.optString("type").ifBlank { obj.optString("cmd") }
        when (cmd) {
            "navigate" -> {
                val url = BrowserData.resolveOmniboxInput(
                    obj.optString("url"),
                    data.settings.searchEngine
                )
                if (tabId == "__arcade__") {
                    setWorkMode(true, showToast = false)
                    navigateCurrentTab(url)
                    return
                }
                val tab = tabs.find { it.id == tabId } ?: return
                tab.url = url
                tabUrls[tabId] = url
                tab.webView.loadUrl(PageRenderer.toWebViewUrl(url))
                if (currentTab()?.id == tabId) updateOmnibox(url)
            }
            "nav_back" -> currentTab()?.webView?.takeIf { it.canGoBack() }?.goBack()
            "nav_forward" -> currentTab()?.webView?.takeIf { it.canGoForward() }?.goForward()
            "nav_reload" -> currentTab()?.webView?.reload()
            "toggle_bookmark" -> {
                val tab = currentTab() ?: return
                data.toggleBookmark(tab.title, tab.url)
                saveData()
                updateBookmarkStar(tab.url)
            }
            "new_tab" -> {
                val url = obj.optString("url").ifBlank { "pacbrowse://newtab" }
                if (tabId == "__arcade__") {
                    setWorkMode(true, showToast = false)
                }
                createTab(url, select = true)
            }
            "pacman_score" -> {
                val score = obj.optLong("score", 0L)
                val level = obj.optInt("level", 1)
                data.recordPacScore(score, level)
                saveData()
                pushPacToPages()
            }
            "claim_username" -> {
                val name = obj.optString("username").trim().take(20)
                if (name.isNotEmpty()) {
                    data.pacman.username = name
                    saveData()
                    pushPacToPages()
                }
            }
            "update_pac_style" -> {
                data.pacman.style.color = obj.optString("color", data.pacman.style.color)
                data.pacman.style.hat = obj.optString("hat", data.pacman.style.hat)
                data.pacman.style.trail = obj.optString("trail", data.pacman.style.trail)
                saveData()
                pushPacToPages()
            }
            "toggle_adblock" -> {
                data.settings.adblockEnabled = !data.settings.adblockEnabled
                saveData()
                updateShieldUi()
                pushAdblockToPages()
            }
            "toggle_work_mode" -> {
                toggleWorkArcadeMode()
            }
            "update_settings" -> {
                data.settings.adblockEnabled = obj.optBoolean("adblock_enabled", data.settings.adblockEnabled)
                data.settings.cosmeticFiltering = obj.optBoolean("cosmetic_filtering", data.settings.cosmeticFiltering)
                data.settings.blockPopups = obj.optBoolean("block_popups", data.settings.blockPopups)
                data.settings.showBookmarksBar = obj.optBoolean("show_bookmarks_bar", data.settings.showBookmarksBar)
                data.settings.searchEngine = obj.optString("search_engine", data.settings.searchEngine)
                if (obj.has("leaderboard_endpoint")) {
                    data.settings.leaderboardEndpoint = obj.optString("leaderboard_endpoint", data.settings.leaderboardEndpoint)
                }
                if (obj.has("theme_accent")) {
                    data.settings.themeAccent = obj.optString("theme_accent", data.settings.themeAccent)
                }
                if (obj.has("theme_mode")) {
                    data.settings.themeMode = obj.optString("theme_mode", data.settings.themeMode)
                }
                if (obj.has("crt_enabled")) {
                    data.settings.crtEnabled = obj.optBoolean("crt_enabled", data.settings.crtEnabled)
                }
                if (obj.has("work_mode")) {
                    data.settings.workMode = obj.optBoolean("work_mode", data.settings.workMode)
                }
                saveData()
                updateShieldUi()
                updateThemeUi()
                applyOrientationAndModeUi()
                pushAdblockToPages()
                pushThemeToPages()
            }
            "whitelist_add" -> {
                val dom = obj.optString("domain").trim().lowercase().removePrefix("www.")
                if (dom.isNotEmpty()) {
                    synchronized(stateLock) { data.whitelist.add(dom) }
                    saveData()
                    refreshInternalPages()
                }
            }
            "whitelist_remove" -> {
                val dom = obj.optString("domain").trim().lowercase().removePrefix("www.")
                synchronized(stateLock) { data.whitelist.remove(dom) }
                saveData()
                refreshInternalPages()
            }
            "save_custom_rules" -> {
                val rulesArr = obj.optJSONArray("rules")
                val parsed = if (rulesArr != null) {
                    (0 until rulesArr.length())
                        .map { rulesArr.optString(it).trim() }
                        .filter { it.isNotEmpty() }
                } else {
                    obj.optString("rules").lines().map { it.trim() }.filter { it.isNotEmpty() }
                }
                synchronized(stateLock) {
                    data.customRules.clear()
                    data.customRules.addAll(parsed)
                }
                saveData()
            }
            "add_bookmark" -> {
                val title = obj.optString("title")
                val url = obj.optString("url")
                if (url.isNotBlank() && !data.isBookmarked(url)) {
                    data.toggleBookmark(title, url)
                    saveData()
                    refreshInternalPages()
                }
            }
            "delete_bookmark" -> {
                val id = obj.optString("id")
                data.bookmarks.removeAll { it.id == id }
                saveData()
                currentTab()?.let { updateBookmarkStar(it.url) }
                refreshInternalPages()
            }
            "rename_bookmark" -> {
                val id = obj.optString("id")
                val title = obj.optString("title").trim()
                if (title.isNotEmpty()) {
                    data.bookmarks.find { it.id == id }?.title = title
                    saveData()
                    refreshInternalPages()
                }
            }
            "set_bookmark_folder" -> {
                val id = obj.optString("id")
                val folder = obj.optString("folder").trim()
                data.bookmarks.find { it.id == id }?.folder = folder
                saveData()
                refreshInternalPages()
            }
            "clear_history" -> {
                data.history.clear()
                saveData()
                refreshInternalPages()
            }
            "clear_downloads" -> {
                data.downloads.clear()
                saveData()
                updateDownloadsBadge()
                pushDownloadsToPages()
            }
            "remove_download" -> {
                val id = obj.optString("id")
                data.downloads.removeAll { it.id == id }
                saveData()
                updateDownloadsBadge()
                pushDownloadsToPages()
            }
            "open_download_file" -> {
                val path = obj.optString("path")
                openDownloadedFile(path)
            }
            "save_to_documents" -> {
                exportSaveLauncher.launch("PacBrowse-Save.pacbrowse")
            }
            "load_from_documents" -> {
                importSaveLauncher.launch(arrayOf("*/*"))
            }
        }
    }
}
