package com.pacbrowse.app

import android.annotation.SuppressLint
import android.app.DownloadManager
import android.app.UiModeManager
import android.app.role.RoleManager
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.ActivityInfo
import android.content.pm.PackageManager
import android.content.res.ColorStateList
import android.content.res.Configuration
import android.graphics.Color
import android.graphics.drawable.ColorDrawable
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.StateListDrawable
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.provider.Settings
import android.view.Gravity
import android.view.InputDevice
import android.view.KeyEvent
import android.view.LayoutInflater
import android.view.MotionEvent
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
import android.widget.PopupWindow
import android.widget.ProgressBar
import android.widget.ScrollView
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
import java.util.concurrent.atomic.AtomicBoolean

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
    private lateinit var omniboxPill: View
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
    private var pendingUpdateApk: File? = null
    private var currentMutedColor: Int = Color.parseColor("#94A3B8")

    private val mainHandler = Handler(Looper.getMainLooper())
    private val bgExecutor = Executors.newSingleThreadExecutor()

    private val controllerScript: String by lazy {
        assets.open("controller.js").bufferedReader().use { it.readText() }
    }
    private var controllerOsk: ControllerOskOverlay? = null
    private var controllerCmd: ControllerCommandOverlay? = null
    private var ctrlStickLx = 0f
    private var ctrlStickLy = 0f
    private var ctrlStickRx = 0f
    private var ctrlStickRy = 0f
    private var ctrlHatX = 0
    private var ctrlHatY = 0
    private var ctrlLtDown = false
    private var ctrlRtDown = false
    private var ctrlAnalogTickerRunning = false
    private var ctrlHatHoldBtn: String? = null
    private var ctrlHatHoldSince = 0L
    private var ctrlHatLastFire = 0L
    private var lastDpadKeyEventAt = 0L
    private var remoteOkLongPressed = false
    private var tvModeCached: Boolean? = null

    private val analogTickRunnable = object : Runnable {
        override fun run() {
            val activeHatBtn = when {
                ctrlHatY < 0 -> "dpad_up"
                ctrlHatY > 0 -> "dpad_down"
                ctrlHatX < 0 -> "dpad_left"
                ctrlHatX > 0 -> "dpad_right"
                else -> null
            }
            val anyStick = ctrlStickLx != 0f || ctrlStickLy != 0f || ctrlStickRx != 0f || ctrlStickRy != 0f
            if (!anyStick && activeHatBtn == null) {
                ctrlAnalogTickerRunning = false
                return
            }
            if (anyStick) {
                dispatchControllerAnalog(ctrlStickLx, ctrlStickLy, ctrlStickRx, ctrlStickRy, 16)
            }
            if (activeHatBtn != null && activeHatBtn == ctrlHatHoldBtn) {
                val now = SystemClock.uptimeMillis()
                if (now - ctrlHatHoldSince >= 260L && now - ctrlHatLastFire >= 95L) {
                    ctrlHatLastFire = now
                    dispatchControllerButton(activeHatBtn, pressed = true, repeat = true)
                }
            }
            mainHandler.postDelayed(this, 16L)
        }
    }

    private val defaultBrowserLauncher = registerForActivityResult(
        ActivityResultContracts.StartActivityForResult()
    ) {
        val isDef = isDefaultBrowser()
        if (isDef) {
            toast("GridCade is now your default browser!")
        }
        refreshInternalPages()
        pushDefaultBrowserStatusToPages(isDef)
    }

    private val installPermissionLauncher = registerForActivityResult(
        ActivityResultContracts.StartActivityForResult()
    ) {
        val apk = pendingUpdateApk ?: return@registerForActivityResult
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O || packageManager.canRequestPackageInstalls()) {
            pendingUpdateApk = null
            launchApkInstaller(apk)
        } else {
            toast("Enable 'Allow from this source' to install updates automatically")
        }
    }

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
                toast("Imported GridCade save!")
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
            toast("Exported GridCade save!")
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
        val launchWorkMode = savedInstanceState?.getBoolean("pac_work_mode", true) ?: true
        if (data.settings.workMode != launchWorkMode) {
            data.settings.workMode = launchWorkMode
            saveData()
        }

        bindViews()
        setupControllerOverlays()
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
        if (isTvDevice()) {
            currentTab()?.webView?.requestFocus()
        }
        if (externalLaunchUrl == null) {
            mainHandler.postDelayed({ maybePromptDefaultBrowser() }, 700L)
        }
    }

    private fun isDefaultBrowser(): Boolean {
        return try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                val roleManager = getSystemService(RoleManager::class.java)
                if (roleManager != null && roleManager.isRoleAvailable(RoleManager.ROLE_BROWSER)) {
                    return roleManager.isRoleHeld(RoleManager.ROLE_BROWSER)
                }
            }
            val intent = Intent(Intent.ACTION_VIEW, Uri.parse("https://example.com"))
            val resolved = packageManager.resolveActivity(intent, PackageManager.MATCH_DEFAULT_ONLY)
            resolved?.activityInfo?.packageName == packageName
        } catch (_: Throwable) {
            false
        }
    }

    private fun requestSetDefaultBrowser() {
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                val roleManager = getSystemService(RoleManager::class.java)
                if (roleManager != null &&
                    roleManager.isRoleAvailable(RoleManager.ROLE_BROWSER) &&
                    !roleManager.isRoleHeld(RoleManager.ROLE_BROWSER)
                ) {
                    defaultBrowserLauncher.launch(
                        roleManager.createRequestRoleIntent(RoleManager.ROLE_BROWSER)
                    )
                    return
                }
            }
            val settingsIntent = Intent(Settings.ACTION_MANAGE_DEFAULT_APPS_SETTINGS)
            defaultBrowserLauncher.launch(settingsIntent)
        } catch (_: Throwable) {
            try {
                val fallback = Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS).apply {
                    data = Uri.fromParts("package", packageName, null)
                }
                defaultBrowserLauncher.launch(fallback)
            } catch (_: Throwable) {
                toast("Open Android Settings → Apps → Default apps to choose GridCade")
            }
        }
    }

    private fun pushDefaultBrowserStatusToPages(isDefault: Boolean) {
        val msg = if (isDefault) {
            "GridCade is your default browser!"
        } else {
            "Select GridCade in Default browser apps to make it your default."
        }
        val js = "window.__onDefaultBrowserStatus && window.__onDefaultBrowserStatus($isDefault, ${JSONObject.quote(msg)});"
        tabs.forEach { tab ->
            if (tab.url.startsWith("pacbrowse://settings")) {
                tab.webView.evaluateJavascript(js, null)
            }
        }
    }

    private fun maybePromptDefaultBrowser() {
        if (isFinishing || isDestroyed) return
        if (data.settings.defaultBrowserPromptDismissed || isDefaultBrowser()) return
        AlertDialog.Builder(this)
            .setTitle("Make GridCade your default browser?")
            .setMessage("Open web links from other apps directly in GridCade with Ghost-Shield AdBlock.")
            .setPositiveButton("Set as Default") { _, _ ->
                data.settings.defaultBrowserPromptDismissed = true
                saveData()
                requestSetDefaultBrowser()
            }
            .setNegativeButton("Not Now") { _, _ ->
                data.settings.defaultBrowserPromptDismissed = true
                saveData()
            }
            .setCancelable(true)
            .show()
    }

    private fun isTvDevice(): Boolean {
        tvModeCached?.let { return it }
        val uiModeManager = getSystemService(Context.UI_MODE_SERVICE) as? UiModeManager
        val isTvUi = uiModeManager?.currentModeType == Configuration.UI_MODE_TYPE_TELEVISION
        val hasLeanback = packageManager.hasSystemFeature(PackageManager.FEATURE_LEANBACK)
        return (isTvUi || hasLeanback).also { tvModeCached = it }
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
        updateThemeUi()
        pushThemeToPages()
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

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putBoolean("pac_work_mode", data.settings.workMode)
    }

    override fun onPause() {
        super.onPause()
        mainHandler.removeCallbacks(analogTickRunnable)
        ctrlAnalogTickerRunning = false
        ctrlStickLx = 0f
        ctrlStickLy = 0f
        ctrlStickRx = 0f
        ctrlStickRy = 0f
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
        omniboxPill = findViewById(R.id.omnibox_pill)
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
        omniboxInput.setOnFocusChangeListener { _, hasFocus ->
            val pal = resolveThemePalette()
            val stroke = if (hasFocus) pal.accent else pal.border
            val strokeDp = if (hasFocus) 2.5f else 1f
            omniboxPill.background = makeRoundedBox(pal.pillBg, stroke, 19f, strokeDp)
        }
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
                if (controllerOsk?.isShowing == true) {
                    controllerOsk?.dismiss()
                    return
                }
                if (controllerCmd?.isShowing == true) {
                    controllerCmd?.dismiss()
                    return
                }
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

    private fun setupControllerOverlays() {
        val host = findViewById<FrameLayout>(android.R.id.content) ?: return
        controllerOsk = ControllerOskOverlay(
            context = this,
            hostContainer = host,
            mainHandler = mainHandler,
            bgExecutor = bgExecutor,
            dataProvider = { data },
            themeProvider = { resolveControllerThemeColors() },
            onSync = { source, value, submit -> handleControllerOskSync(source, value, submit) },
            onClose = {}
        )
        controllerCmd = ControllerCommandOverlay(
            context = this,
            hostContainer = host,
            themeProvider = { resolveControllerThemeColors() },
            itemsProvider = { buildControllerCommandItems() },
            onClose = {}
        )
    }

    private fun resolveControllerThemeColors(): ControllerThemeColors {
        val p = resolveThemePalette()
        return ControllerThemeColors(
            isLight = p.isLight,
            surfaceBg = p.surfaceBg,
            pillBg = p.pillBg,
            btnBg = p.btnBg,
            border = p.border,
            text = p.text,
            muted = p.muted,
            accent = p.accent
        )
    }

    private fun buildControllerCommandItems(): List<ControllerCommandOverlay.CmdItem> = listOf(
        ControllerCommandOverlay.CmdItem("🔍", "Search / URL") {
            val existing = currentTab()?.url?.takeUnless { it.startsWith("pacbrowse://newtab") }.orEmpty()
            openControllerOsk("omnibox", existing, "Search Google or enter URL...", "url")
        },
        ControllerCommandOverlay.CmdItem("🏠", "Home") {
            if (!data.settings.workMode) setWorkMode(true, showToast = false)
            navigateCurrentTab("pacbrowse://newtab")
        },
        ControllerCommandOverlay.CmdItem("➕", "New Tab") {
            if (!data.settings.workMode) setWorkMode(true, showToast = false)
            createTab("pacbrowse://newtab", select = true)
        },
        ControllerCommandOverlay.CmdItem("📑", "Tabs") {
            if (!data.settings.workMode) setWorkMode(true, showToast = false)
            openTabsSheet()
        },
        ControllerCommandOverlay.CmdItem("⬅", "Back") {
            currentTab()?.webView?.takeIf { it.canGoBack() }?.goBack()
        },
        ControllerCommandOverlay.CmdItem("⟳", "Reload") {
            currentTab()?.webView?.reload()
        },
        ControllerCommandOverlay.CmdItem(
            if (data.settings.workMode) "🕹️" else "💼",
            if (data.settings.workMode) "Arcade" else "Work Mode"
        ) { toggleWorkArcadeMode() },
        ControllerCommandOverlay.CmdItem("⭐", "Bookmarks") {
            if (!data.settings.workMode) setWorkMode(true, showToast = false)
            navigateCurrentTab("pacbrowse://bookmarks")
        },
        ControllerCommandOverlay.CmdItem("🕒", "History") {
            if (!data.settings.workMode) setWorkMode(true, showToast = false)
            navigateCurrentTab("pacbrowse://history")
        },
        ControllerCommandOverlay.CmdItem("⚙", "Settings") {
            if (!data.settings.workMode) setWorkMode(true, showToast = false)
            navigateCurrentTab("pacbrowse://settings")
        },
        ControllerCommandOverlay.CmdItem("🎨", "Theme") { btnThemeCycle.performClick() },
        ControllerCommandOverlay.CmdItem("⋮", "Menu") { btnMenu.performClick() }
    )

    private fun openControllerOsk(source: String, initialValue: String, placeholder: String, inputType: String) {
        controllerCmd?.dismiss()
        controllerOsk?.show(source, initialValue, placeholder, inputType)
    }

    private fun handleControllerOskSync(source: String, value: String, submit: Boolean) {
        if (source == "omnibox") {
            if (!data.settings.workMode && submit) {
                setWorkMode(true, showToast = false)
            }
            omniboxInput.setText(value)
            omniboxInput.setSelection(value.length.coerceAtMost(omniboxInput.text?.length ?: 0))
            if (submit) {
                val resolved = BrowserData.resolveOmniboxInput(value, data.settings.searchEngine)
                navigateCurrentTab(resolved)
                hideKeyboard(omniboxInput)
                omniboxInput.clearFocus()
            }
            return
        }
        val targetView = if (!data.settings.workMode) arcadeWebView else currentTab()?.webView
        val valJson = JSONObject.quote(value)
        targetView?.evaluateJavascript(
            "window.__pacCtrl && window.__pacCtrl.applyOskValue($valJson, $submit);",
            null
        )
    }

    private fun activeControllerWebView(): WebView? =
        if (!data.settings.workMode) arcadeWebView else currentTab()?.webView

    private fun dispatchControllerButton(button: String, pressed: Boolean, repeat: Boolean) {
        if (controllerOsk?.isShowing == true) {
            controllerOsk?.handleButton(button, pressed)
            return
        }
        if (controllerCmd?.isShowing == true) {
            controllerCmd?.handleButton(button, pressed)
            return
        }
        val btnJson = JSONObject.quote(button)
        activeControllerWebView()?.evaluateJavascript(
            "window.__pacCtrl && window.__pacCtrl.handleButton($btnJson, $pressed, $repeat);",
            null
        )
    }

    private fun dispatchControllerAnalog(lx: Float, ly: Float, rx: Float, ry: Float, dtMs: Int) {
        if (controllerOsk?.isShowing == true) {
            controllerOsk?.handleAnalog(lx, ly)
            return
        }
        if (controllerCmd?.isShowing == true) {
            controllerCmd?.handleAnalog(lx, ly)
            return
        }
        activeControllerWebView()?.evaluateJavascript(
            "window.__pacCtrl && window.__pacCtrl.handleAnalog($lx, $ly, $rx, $ry, $dtMs);",
            null
        )
    }

    private fun ensureAnalogTickerRunning() {
        val hasHat = ctrlHatX != 0 || ctrlHatY != 0
        val hasStick = ctrlStickLx != 0f || ctrlStickLy != 0f || ctrlStickRx != 0f || ctrlStickRy != 0f
        if ((hasStick || hasHat) && !ctrlAnalogTickerRunning) {
            ctrlAnalogTickerRunning = true
            mainHandler.postDelayed(analogTickRunnable, 16L)
        }
    }

    private fun focusChromeBarFromWeb() {
        if (!data.settings.workMode) return
        activeControllerWebView()?.evaluateJavascript(
            "window.__pacCtrl && window.__pacCtrl.setActive(false);",
            null
        )
        omniboxInput.requestFocus()
    }

    private fun focusWebViewFromChrome() {
        if (!data.settings.workMode) return
        hideKeyboard(omniboxInput)
        omniboxInput.clearFocus()
        val wv = currentTab()?.webView ?: return
        wv.requestFocus()
        wv.evaluateJavascript(
            "window.__pacCtrl && window.__pacCtrl.focusFromChrome && window.__pacCtrl.focusFromChrome();",
            null
        )
    }

    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        val overlayOpen = controllerOsk?.isShowing == true || controllerCmd?.isShowing == true
        if (event.keyCode == KeyEvent.KEYCODE_BACK && overlayOpen) {
            if (event.action == KeyEvent.ACTION_UP) {
                if (controllerOsk?.isShowing == true) controllerOsk?.dismiss()
                else controllerCmd?.dismiss()
            }
            return true
        }
        val isCtrlSource = event.isFromSource(InputDevice.SOURCE_GAMEPAD) ||
            event.isFromSource(InputDevice.SOURCE_JOYSTICK) ||
            event.isFromSource(InputDevice.SOURCE_DPAD)
        val isTv = isTvDevice()

        if (overlayOpen) {
            val btn = ControllerSupport.mapRemoteKeyCodeToButton(
                event.keyCode,
                isCtrlSource,
                isTvRemoteMode = true
            )
            if (btn != null) {
                when (event.action) {
                    KeyEvent.ACTION_DOWN -> {
                        if (btn.startsWith("dpad_")) lastDpadKeyEventAt = SystemClock.uptimeMillis()
                        dispatchControllerButton(btn, pressed = true, repeat = event.repeatCount > 0)
                        return true
                    }
                    KeyEvent.ACTION_UP -> {
                        if (btn.startsWith("dpad_")) lastDpadKeyEventAt = SystemClock.uptimeMillis()
                        dispatchControllerButton(btn, pressed = false, repeat = false)
                        return true
                    }
                }
            }
            return super.dispatchKeyEvent(event)
        }

        if (findBar.visibility == View.VISIBLE) {
            return super.dispatchKeyEvent(event)
        }

        if (!data.settings.workMode && btnArcadeBrowseToggle.hasFocus()) {
            when (event.keyCode) {
                KeyEvent.KEYCODE_DPAD_DOWN -> {
                    if (event.action == KeyEvent.ACTION_DOWN) {
                        btnArcadeBrowseToggle.clearFocus()
                        arcadeWebView?.let { awv ->
                            awv.requestFocus()
                            awv.evaluateJavascript(
                                "window.__pacCtrl && window.__pacCtrl.focusFromChrome && window.__pacCtrl.focusFromChrome();",
                                null
                            )
                        }
                    }
                    return true
                }
                KeyEvent.KEYCODE_MENU, KeyEvent.KEYCODE_INFO -> {
                    if (event.action == KeyEvent.ACTION_UP) controllerCmd?.show()
                    return true
                }
            }
            return super.dispatchKeyEvent(event)
        }

        if (data.settings.workMode && chromeBar.hasFocus()) {
            when (event.keyCode) {
                KeyEvent.KEYCODE_MENU, KeyEvent.KEYCODE_INFO -> {
                    if (event.action == KeyEvent.ACTION_UP) controllerCmd?.show()
                    return true
                }
                KeyEvent.KEYCODE_SEARCH -> {
                    if (event.action == KeyEvent.ACTION_UP) {
                        val existing = currentTab()?.url?.takeUnless { it.startsWith("pacbrowse://newtab") }.orEmpty()
                        openControllerOsk("omnibox", existing, "Search Google or enter URL...", "url")
                    }
                    return true
                }
                KeyEvent.KEYCODE_DPAD_DOWN -> {
                    if (event.action == KeyEvent.ACTION_DOWN) {
                        focusWebViewFromChrome()
                    }
                    return true
                }
                KeyEvent.KEYCODE_DPAD_CENTER,
                KeyEvent.KEYCODE_ENTER,
                KeyEvent.KEYCODE_NUMPAD_ENTER -> {
                    if (isTv && omniboxInput.hasFocus()) {
                        if (event.action == KeyEvent.ACTION_UP) {
                            val existing = currentTab()?.url?.takeUnless { it.startsWith("pacbrowse://newtab") }.orEmpty()
                            openControllerOsk("omnibox", existing, "Search Google or enter URL...", "url")
                        }
                        return true
                    }
                }
            }
            return super.dispatchKeyEvent(event)
        }

        val btn = ControllerSupport.mapRemoteKeyCodeToButton(event.keyCode, isCtrlSource, isTv)
        if (btn != null && (isCtrlSource || isTv)) {
            val isRemoteOk = isTv && !isCtrlSource && data.settings.workMode && (
                event.keyCode == KeyEvent.KEYCODE_DPAD_CENTER ||
                    event.keyCode == KeyEvent.KEYCODE_ENTER ||
                    event.keyCode == KeyEvent.KEYCODE_NUMPAD_ENTER
                )
            if (isRemoteOk) {
                when (event.action) {
                    KeyEvent.ACTION_DOWN -> {
                        if (event.repeatCount == 0) {
                            remoteOkLongPressed = false
                        } else if (event.repeatCount >= 4 && !remoteOkLongPressed) {
                            remoteOkLongPressed = true
                            controllerCmd?.show()
                        }
                        return true
                    }
                    KeyEvent.ACTION_UP -> {
                        if (remoteOkLongPressed) {
                            remoteOkLongPressed = false
                        } else {
                            dispatchControllerButton("a", pressed = true, repeat = false)
                            dispatchControllerButton("a", pressed = false, repeat = false)
                        }
                        return true
                    }
                }
            }
            when (event.action) {
                KeyEvent.ACTION_DOWN -> {
                    if (btn.startsWith("dpad_")) lastDpadKeyEventAt = SystemClock.uptimeMillis()
                    dispatchControllerButton(btn, pressed = true, repeat = event.repeatCount > 0)
                    return true
                }
                KeyEvent.ACTION_UP -> {
                    if (btn.startsWith("dpad_")) lastDpadKeyEventAt = SystemClock.uptimeMillis()
                    dispatchControllerButton(btn, pressed = false, repeat = false)
                    return true
                }
            }
        }
        return super.dispatchKeyEvent(event)
    }

    override fun dispatchGenericMotionEvent(event: MotionEvent): Boolean {
        val isCtrl = event.isFromSource(InputDevice.SOURCE_JOYSTICK) ||
            event.isFromSource(InputDevice.SOURCE_GAMEPAD)
        if (!isCtrl || event.action != MotionEvent.ACTION_MOVE) {
            return super.dispatchGenericMotionEvent(event)
        }

        val (lx, ly) = ControllerSupport.applyRadialDeadzone(
            event.getAxisValue(MotionEvent.AXIS_X),
            event.getAxisValue(MotionEvent.AXIS_Y)
        )
        ctrlStickLx = lx
        ctrlStickLy = ly
        val rawZ = event.getAxisValue(MotionEvent.AXIS_Z)
        val rawRx = event.getAxisValue(MotionEvent.AXIS_RX)
        val rawRz = event.getAxisValue(MotionEvent.AXIS_RZ)
        val rawRy = event.getAxisValue(MotionEvent.AXIS_RY)
        val (rx, ry) = ControllerSupport.applyRadialDeadzone(
            if (kotlin.math.abs(rawZ) > 0.05f) rawZ else rawRx,
            if (kotlin.math.abs(rawRz) > 0.05f) rawRz else rawRy
        )
        ctrlStickRx = rx
        ctrlStickRy = ry

        val hatX = when {
            event.getAxisValue(MotionEvent.AXIS_HAT_X) < -0.5f -> -1
            event.getAxisValue(MotionEvent.AXIS_HAT_X) > 0.5f -> 1
            else -> 0
        }
        val hatY = when {
            event.getAxisValue(MotionEvent.AXIS_HAT_Y) < -0.5f -> -1
            event.getAxisValue(MotionEvent.AXIS_HAT_Y) > 0.5f -> 1
            else -> 0
        }
        // PS5/BT pads can report DPAD as both HAT axes and key events; prefer key
        // events when seen recently to avoid double moves.
        val hatDpadSuppressed = (SystemClock.uptimeMillis() - lastDpadKeyEventAt) < 300L
        if (hatX != ctrlHatX) {
            if (ctrlHatX < 0) dispatchControllerButton("dpad_left", pressed = false, repeat = false)
            else if (ctrlHatX > 0) dispatchControllerButton("dpad_right", pressed = false, repeat = false)
            ctrlHatX = hatX
            val btn = if (hatX < 0) "dpad_left" else if (hatX > 0) "dpad_right" else null
            if (btn != null && !hatDpadSuppressed) {
                ctrlHatHoldBtn = btn
                ctrlHatHoldSince = SystemClock.uptimeMillis()
                ctrlHatLastFire = ctrlHatHoldSince
                dispatchControllerButton(btn, pressed = true, repeat = false)
            } else if (ctrlHatY == 0) {
                ctrlHatHoldBtn = null
            }
        }
        if (hatY != ctrlHatY) {
            if (ctrlHatY < 0) dispatchControllerButton("dpad_up", pressed = false, repeat = false)
            else if (ctrlHatY > 0) dispatchControllerButton("dpad_down", pressed = false, repeat = false)
            ctrlHatY = hatY
            val btn = if (hatY < 0) "dpad_up" else if (hatY > 0) "dpad_down" else null
            if (btn != null && !hatDpadSuppressed) {
                ctrlHatHoldBtn = btn
                ctrlHatHoldSince = SystemClock.uptimeMillis()
                ctrlHatLastFire = ctrlHatHoldSince
                dispatchControllerButton(btn, pressed = true, repeat = false)
            } else if (ctrlHatX == 0) {
                ctrlHatHoldBtn = null
            }
        }

        val lt = maxOf(
            event.getAxisValue(MotionEvent.AXIS_LTRIGGER),
            event.getAxisValue(MotionEvent.AXIS_BRAKE)
        ) > 0.45f
        val rt = maxOf(
            event.getAxisValue(MotionEvent.AXIS_RTRIGGER),
            event.getAxisValue(MotionEvent.AXIS_GAS)
        ) > 0.45f
        if (lt != ctrlLtDown) {
            ctrlLtDown = lt
            dispatchControllerButton("lt", pressed = lt, repeat = false)
        }
        if (rt != ctrlRtDown) {
            ctrlRtDown = rt
            dispatchControllerButton("rt", pressed = rt, repeat = false)
        }

        dispatchControllerAnalog(ctrlStickLx, ctrlStickLy, ctrlStickRx, ctrlStickRy, 16)
        ensureAnalogTickerRunning()
        return true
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
                    PageRenderer.interceptInternalRequest(
                        reqUrl,
                        assets,
                        data,
                        lastFailedUrl,
                        isDefaultBrowser = isDefaultBrowser()
                    )?.let {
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
                        view?.evaluateJavascript(
                            AdBlocker.cosmeticScript(synchronized(stateLock) { data.whitelist.toSet() }),
                            null
                        )
                    }
                }
                view?.evaluateJavascript(controllerScript, null)
                if (isTvDevice()) {
                    view?.evaluateJavascript("window.__setTvMode && window.__setTvMode(true);", null)
                }
                if (currentTab()?.id == tabId) {
                    updateOmnibox(displayUrl)
                    updateBookmarkStar(displayUrl)
                    if (isTvDevice() && data.settings.workMode && !chromeBar.hasFocus()) {
                        view?.evaluateJavascript(
                            "window.__pacCtrl && window.__pacCtrl.focusFromChrome && window.__pacCtrl.focusFromChrome();",
                            null
                        )
                    }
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
            url.startsWith("pacbrowse://") -> "💠"
            url.startsWith("https://") -> "🔒"
            else -> "🌐"
        }
    }

    private fun updateBookmarkStar(url: String) {
        val marked = data.isBookmarked(url)
        btnBookmark.text = if (marked) "★" else "☆"
        btnBookmark.setTextColor(
            if (marked) Color.parseColor("#FFD700") else currentMutedColor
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

    private data class AndroidThemePalette(
        val isLight: Boolean,
        val pageBg: Int,
        val barBg: Int,
        val surfaceBg: Int,
        val pillBg: Int,
        val btnBg: Int,
        val border: Int,
        val text: Int,
        val muted: Int,
        val accent: Int,
        val arcadePillBg: Int
    )

    private fun canonicalThemeName(raw: String): String = when (raw) {
        "matrix" -> "emerald"
        "amber" -> "crimson"
        "frost" -> "midnight"
        "cyber", "emerald", "crimson", "midnight", "arcade" -> raw
        else -> "arcade"
    }

    private fun isLightModeActive(): Boolean = when (data.settings.themeMode) {
        "light" -> true
        "system" -> (resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_NO
        else -> false
    }

    private fun resolveThemePalette(): AndroidThemePalette {
        val light = isLightModeActive()
        val theme = canonicalThemeName(data.settings.themeAccent)
        return if (!light) {
            when (theme) {
                "cyber" -> AndroidThemePalette(
                    isLight = false,
                    pageBg = Color.parseColor("#080414"),
                    barBg = Color.parseColor("#100926"),
                    surfaceBg = Color.parseColor("#160D33"),
                    pillBg = Color.parseColor("#0B061C"),
                    btnBg = Color.parseColor("#1B1040"),
                    border = Color.parseColor("#55F472B6"),
                    text = Color.parseColor("#F1F5F9"),
                    muted = Color.parseColor("#A5B4FC"),
                    accent = Color.parseColor("#F472B6"),
                    arcadePillBg = Color.parseColor("#BA100926")
                )
                "emerald" -> AndroidThemePalette(
                    isLight = false,
                    pageBg = Color.parseColor("#030B07"),
                    barBg = Color.parseColor("#071710"),
                    surfaceBg = Color.parseColor("#0B2117"),
                    pillBg = Color.parseColor("#05120C"),
                    btnBg = Color.parseColor("#0E291D"),
                    border = Color.parseColor("#5534D399"),
                    text = Color.parseColor("#ECFDF5"),
                    muted = Color.parseColor("#6EE7B7"),
                    accent = Color.parseColor("#34D399"),
                    arcadePillBg = Color.parseColor("#BA071710")
                )
                "crimson" -> AndroidThemePalette(
                    isLight = false,
                    pageBg = Color.parseColor("#100508"),
                    barBg = Color.parseColor("#1B0910"),
                    surfaceBg = Color.parseColor("#240D15"),
                    pillBg = Color.parseColor("#12060A"),
                    btnBg = Color.parseColor("#2D101B"),
                    border = Color.parseColor("#55FB7185"),
                    text = Color.parseColor("#FFF1F2"),
                    muted = Color.parseColor("#FDA4AF"),
                    accent = Color.parseColor("#FB7185"),
                    arcadePillBg = Color.parseColor("#BA1B0910")
                )
                "midnight" -> AndroidThemePalette(
                    isLight = false,
                    pageBg = Color.parseColor("#09090B"),
                    barBg = Color.parseColor("#111115"),
                    surfaceBg = Color.parseColor("#18181D"),
                    pillBg = Color.parseColor("#0C0C10"),
                    btnBg = Color.parseColor("#202028"),
                    border = Color.parseColor("#5538BDF8"),
                    text = Color.parseColor("#F8FAFC"),
                    muted = Color.parseColor("#94A3B8"),
                    accent = Color.parseColor("#38BDF8"),
                    arcadePillBg = Color.parseColor("#BA111115")
                )
                else -> AndroidThemePalette(
                    isLight = false,
                    pageBg = Color.parseColor("#080A14"),
                    barBg = Color.parseColor("#090E1C"),
                    surfaceBg = Color.parseColor("#0D1426"),
                    pillBg = Color.parseColor("#070B16"),
                    btnBg = Color.parseColor("#141930"),
                    border = Color.parseColor("#4D60A5FA"),
                    text = Color.parseColor("#F1F5F9"),
                    muted = Color.parseColor("#94A3B8"),
                    accent = Color.parseColor("#FFD700"),
                    arcadePillBg = Color.parseColor("#BA0B1224")
                )
            }
        } else {
            when (theme) {
                "cyber" -> AndroidThemePalette(
                    isLight = true,
                    pageBg = Color.parseColor("#FAF5FF"),
                    barBg = Color.parseColor("#F3E8FF"),
                    surfaceBg = Color.parseColor("#F5D0FE"),
                    pillBg = Color.parseColor("#FFFFFF"),
                    btnBg = Color.parseColor("#FFFFFF"),
                    border = Color.parseColor("#55DB2777"),
                    text = Color.parseColor("#0F172A"),
                    muted = Color.parseColor("#475569"),
                    accent = Color.parseColor("#DB2777"),
                    arcadePillBg = Color.parseColor("#BA100926")
                )
                "emerald" -> AndroidThemePalette(
                    isLight = true,
                    pageBg = Color.parseColor("#ECFDF5"),
                    barBg = Color.parseColor("#D1FAE5"),
                    surfaceBg = Color.parseColor("#E6F9F0"),
                    pillBg = Color.parseColor("#FFFFFF"),
                    btnBg = Color.parseColor("#FFFFFF"),
                    border = Color.parseColor("#55059669"),
                    text = Color.parseColor("#0F172A"),
                    muted = Color.parseColor("#475569"),
                    accent = Color.parseColor("#059669"),
                    arcadePillBg = Color.parseColor("#BA071710")
                )
                "crimson" -> AndroidThemePalette(
                    isLight = true,
                    pageBg = Color.parseColor("#FFF1F2"),
                    barBg = Color.parseColor("#FFE4E6"),
                    surfaceBg = Color.parseColor("#FFEBF0"),
                    pillBg = Color.parseColor("#FFFFFF"),
                    btnBg = Color.parseColor("#FFFFFF"),
                    border = Color.parseColor("#55E11D48"),
                    text = Color.parseColor("#0F172A"),
                    muted = Color.parseColor("#475569"),
                    accent = Color.parseColor("#E11D48"),
                    arcadePillBg = Color.parseColor("#BA1B0910")
                )
                "midnight" -> AndroidThemePalette(
                    isLight = true,
                    pageBg = Color.parseColor("#F0F9FF"),
                    barBg = Color.parseColor("#E0F2FE"),
                    surfaceBg = Color.parseColor("#EBF6FE"),
                    pillBg = Color.parseColor("#FFFFFF"),
                    btnBg = Color.parseColor("#FFFFFF"),
                    border = Color.parseColor("#550284C7"),
                    text = Color.parseColor("#0F172A"),
                    muted = Color.parseColor("#475569"),
                    accent = Color.parseColor("#0284C7"),
                    arcadePillBg = Color.parseColor("#BA111115")
                )
                else -> AndroidThemePalette(
                    isLight = true,
                    pageBg = Color.parseColor("#FEFCE8"),
                    barBg = Color.parseColor("#FEF3C7"),
                    surfaceBg = Color.parseColor("#FEF9C3"),
                    pillBg = Color.parseColor("#FFFFFF"),
                    btnBg = Color.parseColor("#FFFFFF"),
                    border = Color.parseColor("#55D97706"),
                    text = Color.parseColor("#0F172A"),
                    muted = Color.parseColor("#475569"),
                    accent = Color.parseColor("#D97706"),
                    arcadePillBg = Color.parseColor("#BA0B1224")
                )
            }
        }
    }

    private fun makeRoundedBox(
        fillColor: Int,
        strokeColor: Int,
        radiusDp: Float,
        strokeDp: Float = 1f
    ): GradientDrawable {
        val density = resources.displayMetrics.density.coerceAtLeast(1f)
        return GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            setColor(fillColor)
            setStroke((strokeDp * density).toInt().coerceAtLeast(1), strokeColor)
            cornerRadius = radiusDp * density
        }
    }

    private fun makeFocusableBox(
        fillColor: Int,
        strokeColor: Int,
        focusStrokeColor: Int,
        radiusDp: Float,
        focusFillColor: Int = fillColor
    ): StateListDrawable {
        val focused = makeRoundedBox(focusFillColor, focusStrokeColor, radiusDp, 2.5f)
        val normal = makeRoundedBox(fillColor, strokeColor, radiusDp, 1f)
        return StateListDrawable().apply {
            addState(intArrayOf(android.R.attr.state_focused), focused)
            addState(intArrayOf(android.R.attr.state_selected), focused)
            addState(intArrayOf(), normal)
        }
    }

    private fun cycleTheme() {
        val order = listOf("arcade", "cyber", "emerald", "crimson", "midnight")
        val cur = canonicalThemeName(data.settings.themeAccent)
        val idx = order.indexOf(cur)
        val next = order[(idx + 1) % order.size]
        data.settings.themeAccent = next
        saveData()
        updateThemeUi()
        pushThemeToPages()
        val label = when (next) {
            "cyber" -> "Cyber Neon"
            "emerald" -> "Retro Matrix"
            "crimson" -> "Ghost Crimson"
            "midnight" -> "Stealth Slate"
            else -> "Classic Arcade"
        }
        toast("Theme: $label")
    }

    private fun updateThemeUi() {
        val pal = resolveThemePalette()
        currentMutedColor = pal.muted

        rootLayout.setBackgroundColor(pal.pageBg)
        chromeBar.setBackgroundColor(pal.barBg)
        findBar.setBackgroundColor(pal.surfaceBg)
        webViewContainer.setBackgroundColor(pal.pageBg)

        val omniStroke = if (omniboxInput.hasFocus()) pal.accent else pal.border
        val omniStrokeDp = if (omniboxInput.hasFocus()) 2.5f else 1f
        omniboxPill.background = makeRoundedBox(pal.pillBg, omniStroke, 19f, omniStrokeDp)
        omniboxInput.setTextColor(pal.text)
        omniboxInput.setHintTextColor(pal.muted)

        btnShieldWrap.background = makeFocusableBox(Color.TRANSPARENT, Color.TRANSPARENT, pal.accent, 10f, pal.btnBg)
        btnBookmark.background = makeFocusableBox(Color.TRANSPARENT, Color.TRANSPARENT, pal.accent, 10f, pal.btnBg)
        btnThemeCycle.background = makeFocusableBox(pal.btnBg, pal.border, pal.accent, 10f)
        btnModeToggle.background = makeFocusableBox(pal.btnBg, pal.border, pal.accent, 10f)
        btnDownloadsWrap.background = makeFocusableBox(pal.btnBg, pal.border, pal.accent, 10f)
        btnTabs.background = makeFocusableBox(pal.btnBg, pal.border, pal.accent, 10f)
        btnMenu.background = makeFocusableBox(Color.TRANSPARENT, Color.TRANSPARENT, pal.accent, 10f, pal.btnBg)
        btnTabs.setTextColor(pal.text)
        btnMenu.setTextColor(pal.text)
        findViewById<TextView>(R.id.btn_downloads_icon)?.setTextColor(pal.text)

        findInput.setTextColor(pal.text)
        findInput.setHintTextColor(pal.muted)
        findCount.setTextColor(pal.muted)
        (findPrev as? TextView)?.setTextColor(pal.text)
        (findNext as? TextView)?.setTextColor(pal.text)

        pageProgress.progressTintList = ColorStateList.valueOf(pal.accent)
        pageProgress.progressBackgroundTintList = ColorStateList.valueOf(pal.barBg)
        btnThemeCycle.setTextColor(pal.accent)

        val borderStroke = if (pal.isLight) Color.parseColor("#5538BDF8") else pal.border
        btnArcadeBrowseToggle.background = makeFocusableBox(pal.arcadePillBg, borderStroke, pal.accent, 999f)

        currentTab()?.let { updateBookmarkStar(it.url) } ?: updateBookmarkStar("")

        @Suppress("DEPRECATION")
        window.statusBarColor = pal.barBg
        @Suppress("DEPRECATION")
        window.navigationBarColor = pal.pageBg
        val insetsController = WindowInsetsControllerCompat(window, window.decorView)
        insetsController.isAppearanceLightStatusBars = pal.isLight
        insetsController.isAppearanceLightNavigationBars = pal.isLight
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
            val modeLabel = if (work) {
                if (isTvDevice()) "Browse Mode (Landscape)" else "Browse Mode (Portrait)"
            } else {
                "Arcade Mode (Fullscreen)"
            }
            toast(modeLabel)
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
        btnModeToggle.text = if (work) "🕹️" else "💼"
        btnModeToggle.contentDescription =
            if (work) "Switch to Arcade Mode" else "Switch to Work Mode"
        val tv = isTvDevice()
        requestedOrientation = if (work && !tv) {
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
                    PageRenderer.interceptInternalRequest(
                        reqUrl,
                        assets,
                        data,
                        lastFailedUrl,
                        isDefaultBrowser = isDefaultBrowser()
                    )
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

            override fun onPageCommitVisible(view: WebView?, url: String?) {
                // Reveal as soon as the page commits a visible frame; the early
                // THEME_JSON boot script has already applied arcade-only classes.
                if (!data.settings.workMode && view === arcadeWebView) {
                    view?.visibility = View.VISIBLE
                }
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
                view?.evaluateJavascript(
                    "window.__onInvadersProfileUpdated && window.__onInvadersProfileUpdated(${data.toInvadersJson()});",
                    null
                )
                view?.evaluateJavascript(
                    "window.__onChessProfileUpdated && window.__onChessProfileUpdated(${data.toChessJson()});",
                    null
                )
                view?.evaluateJavascript(controllerScript, null)
                if (isTvDevice()) {
                    view?.evaluateJavascript("window.__setTvMode && window.__setTvMode(true);", null)
                }
                if (!data.settings.workMode && view === arcadeWebView) {
                    view?.visibility = View.VISIBLE
                }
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
            // Keep hidden until onPageFinished applies arcade-only state to avoid
            // a brief flash of the wrong (default landing) screen.
            wv.visibility = View.INVISIBLE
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
                    (if (isTvDevice()) "window.__setTvMode && window.__setTvMode(true);" else "") +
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

        val pal = resolveThemePalette()
        tabs.forEachIndexed { idx, tab ->
            val row = layoutInflater.inflate(R.layout.item_tab, list, false)
            val titleTv = row.findViewById<TextView>(R.id.tab_title)
            val urlTv = row.findViewById<TextView>(R.id.tab_url)
            val closeBtn = row.findViewById<TextView>(R.id.tab_close)

            row.isClickable = true
            row.isFocusable = true
            row.background = makeFocusableBox(pal.surfaceBg, pal.border, pal.accent, 10f, pal.btnBg)
            closeBtn.isClickable = true
            closeBtn.isFocusable = true
            closeBtn.background = makeFocusableBox(Color.TRANSPARENT, Color.TRANSPARENT, pal.accent, 8f, pal.btnBg)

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
        val pal = resolveThemePalette()
        val density = resources.displayMetrics.density.coerceAtLeast(1f)
        fun dp(v: Int): Int = (v * density).toInt()

        val menuWidth = (resources.displayMetrics.widthPixels - dp(20)).coerceAtMost(dp(276))
        val container = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            background = GradientDrawable().apply {
                shape = GradientDrawable.RECTANGLE
                setColor(pal.barBg)
                setStroke(dp(1), pal.border)
                cornerRadius = 16f * density
            }
            setPadding(dp(10), dp(10), dp(10), dp(10))
            elevation = 14f * density
        }

        val popup = PopupWindow(
            ScrollView(this).apply {
                isVerticalScrollBarEnabled = false
                addView(container)
            },
            menuWidth,
            ViewGroup.LayoutParams.WRAP_CONTENT,
            true
        ).apply {
            isOutsideTouchable = true
            setBackgroundDrawable(ColorDrawable(Color.TRANSPARENT))
            elevation = 14f * density
        }

        val tab = currentTab()
        val canBack = tab?.webView?.canGoBack() == true
        val canFwd = tab?.webView?.canGoForward() == true

        // Top quick-action strip
        val quickRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
            )
        }
        fun addQuickBtn(icon: String, desc: String, enabled: Boolean = true, onClick: () -> Unit) {
            val tv = TextView(this).apply {
                text = icon
                contentDescription = desc
                textSize = 15f
                gravity = Gravity.CENTER
                alpha = if (enabled) 1.0f else 0.35f
                setTextColor(pal.text)
                background = makeFocusableBox(pal.btnBg, pal.border, pal.accent, 10f)
                layoutParams = LinearLayout.LayoutParams(0, dp(36), 1f).apply {
                    marginStart = dp(2)
                    marginEnd = dp(2)
                }
                isClickable = enabled
                isFocusable = enabled
                if (enabled) {
                    setOnClickListener {
                        popup.dismiss()
                        onClick()
                    }
                }
            }
            quickRow.addView(tv)
        }
        addQuickBtn("◀", "Back", canBack) { tab?.webView?.goBack() }
        addQuickBtn("▶", "Forward", canFwd) { tab?.webView?.goForward() }
        addQuickBtn("↻", "Reload", true) { tab?.webView?.reload() }
        addQuickBtn("＋", "New Tab", true) { createTab("pacbrowse://newtab", select = true) }
        addQuickBtn("↗", "Share", true) {
            val url = tab?.url ?: return@addQuickBtn
            val shareIntent = Intent(Intent.ACTION_SEND).apply {
                type = "text/plain"
                putExtra(Intent.EXTRA_SUBJECT, tab.title)
                putExtra(Intent.EXTRA_TEXT, url)
            }
            startActivity(Intent.createChooser(shareIntent, "Share link"))
        }
        container.addView(quickRow)

        fun addDivider() {
            container.addView(View(this).apply {
                setBackgroundColor(pal.border)
                layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(1)).apply {
                    topMargin = dp(8)
                    bottomMargin = dp(6)
                }
            })
        }

        fun addMenuRow(
            icon: String,
            label: String,
            badge: String? = null,
            badgeActive: Boolean = false,
            highlightAccent: Boolean = false,
            onClick: () -> Unit
        ) {
            val row = LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                setPadding(dp(10), dp(9), dp(10), dp(9))
                background = makeFocusableBox(
                    if (highlightAccent) pal.surfaceBg else Color.TRANSPARENT,
                    if (highlightAccent) pal.border else Color.TRANSPARENT,
                    pal.accent,
                    10f,
                    pal.btnBg
                )
                layoutParams = LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT,
                    ViewGroup.LayoutParams.WRAP_CONTENT
                ).apply { topMargin = dp(2) }
                isClickable = true
                isFocusable = true
                setOnClickListener {
                    popup.dismiss()
                    onClick()
                }
            }
            row.addView(TextView(this).apply {
                text = icon
                textSize = 14f
                gravity = Gravity.CENTER
                layoutParams = LinearLayout.LayoutParams(dp(26), ViewGroup.LayoutParams.WRAP_CONTENT)
            })
            row.addView(TextView(this).apply {
                text = label
                textSize = 13.5f
                setTextColor(if (highlightAccent) pal.accent else pal.text)
                if (highlightAccent) setTypeface(null, android.graphics.Typeface.BOLD)
                layoutParams = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply {
                    marginStart = dp(8)
                }
            })
            if (badge != null) {
                row.addView(TextView(this).apply {
                    text = badge
                    textSize = 10.5f
                    setTypeface(null, android.graphics.Typeface.BOLD)
                    setTextColor(if (badgeActive) pal.accent else pal.muted)
                    setPadding(dp(8), dp(2), dp(8), dp(2))
                    background = makeRoundedBox(pal.btnBg, if (badgeActive) pal.accent else pal.border, 999f)
                })
            }
            container.addView(row)
        }

        addDivider()
        addMenuRow("★", "Bookmarks") { navigateCurrentTab("pacbrowse://bookmarks") }
        addMenuRow("🕒", "History") { navigateCurrentTab("pacbrowse://history") }
        addMenuRow("⬇", "Downloads") { navigateCurrentTab("pacbrowse://downloads") }
        addMenuRow("🔍", "Find in Page") { toggleFindBar(true) }
        addMenuRow(
            "🖥",
            "Desktop Site",
            badge = if (data.settings.desktopSite) "ON" else "OFF",
            badgeActive = data.settings.desktopSite
        ) {
            data.settings.desktopSite = !data.settings.desktopSite
            saveData()
            tabs.forEach { applyDesktopMode(it.webView, data.settings.desktopSite) }
            tab?.webView?.reload()
            toast(if (data.settings.desktopSite) "Desktop mode ON" else "Mobile mode ON")
        }
        addMenuRow(
            if (data.settings.workMode) "🕹️" else "💼",
            if (data.settings.workMode) "Switch to Arcade Mode" else "Switch to Work Mode",
            highlightAccent = true
        ) { toggleWorkArcadeMode() }
        addMenuRow("⚙", "Settings") { navigateCurrentTab("pacbrowse://settings") }

        addDivider()
        val saveRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = dp(4) }
        }
        fun addPillAction(label: String, onClick: () -> Unit) {
            saveRow.addView(TextView(this).apply {
                text = label
                textSize = 12f
                gravity = Gravity.CENTER
                setTextColor(pal.text)
                setPadding(dp(6), dp(8), dp(6), dp(8))
                background = makeFocusableBox(pal.btnBg, pal.border, pal.accent, 10f)
                isClickable = true
                isFocusable = true
                layoutParams = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f).apply {
                    marginStart = dp(2)
                    marginEnd = dp(2)
                }
                setOnClickListener {
                    popup.dismiss()
                    onClick()
                }
            })
        }
        addPillAction("💾 Export Save") { exportSaveLauncher.launch("PacBrowse-Save.pacbrowse") }
        addPillAction("📂 Import Save") { importSaveLauncher.launch(arrayOf("*/*")) }
        container.addView(saveRow)

        addMenuRow("⬆", "Check for Updates", badge = "v${BuildConfig.VERSION_NAME}", badgeActive = true) {
            checkForUpdates()
        }

        popup.showAsDropDown(anchor, -(menuWidth - anchor.width), dp(6))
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
                var directApkUrl: String? = null
                val assetsArr = json.optJSONArray("assets")
                if (assetsArr != null) {
                    for (i in 0 until assetsArr.length()) {
                        val asset = assetsArr.optJSONObject(i) ?: continue
                        if (asset.optString("name") == "PacBrowse-android.apk") {
                            val dl = asset.optString("browser_download_url")
                            if (dl.isNotBlank()) directApkUrl = dl
                            break
                        }
                    }
                }
                val latest = tag.removePrefix("v")
                val current = BuildConfig.VERSION_NAME

                mainHandler.post {
                    if (latest.isNotBlank() && isNewerVersion(latest, current)) {
                        if (directApkUrl != null) {
                            AlertDialog.Builder(this)
                                .setTitle("Update Available ($tag)")
                                .setMessage("You are running v$current. PacBrowse $tag is ready to download and install automatically.")
                                .setPositiveButton("Update Now") { _, _ ->
                                    downloadAndInstallUpdate(directApkUrl, tag)
                                }
                                .setNegativeButton("Later", null)
                                .show()
                        } else {
                            AlertDialog.Builder(this)
                                .setTitle("Update Available ($tag)")
                                .setMessage("You are running v$current. PacBrowse $tag is available on GitHub.")
                                .setPositiveButton("Open Release") { _, _ ->
                                    navigateCurrentTab(htmlUrl)
                                }
                                .setNegativeButton("Later", null)
                                .show()
                        }
                    } else {
                        toast("PacBrowse v$current is up to date!")
                    }
                }
            } catch (e: Exception) {
                mainHandler.post { toast("Update check failed: ${e.message}") }
            }
        }
    }

    private fun openRedirectingConnection(startUrl: String): HttpURLConnection {
        var currentUrl = startUrl
        repeat(6) {
            val conn = (URL(currentUrl).openConnection() as HttpURLConnection).apply {
                instanceFollowRedirects = false
                connectTimeout = 15000
                readTimeout = 30000
                setRequestProperty("User-Agent", "PacBrowse-Android/${BuildConfig.VERSION_NAME}")
            }
            val code = conn.responseCode
            if (code in 300..399) {
                val loc = conn.getHeaderField("Location")
                conn.disconnect()
                if (loc.isNullOrBlank()) throw IllegalStateException("Redirect missing Location")
                currentUrl = URL(URL(currentUrl), loc).toString()
            } else {
                if (code !in 200..299) {
                    conn.disconnect()
                    throw IllegalStateException("HTTP $code downloading update")
                }
                return conn
            }
        }
        throw IllegalStateException("Too many redirects downloading update")
    }

    private fun downloadAndInstallUpdate(apkUrl: String, tag: String) {
        val density = resources.displayMetrics.density.coerceAtLeast(1f)
        val pad = (20 * density).toInt()
        val box = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(pad, pad, pad, pad / 2)
        }
        val statusText = TextView(this).apply {
            text = "Downloading PacBrowse $tag…"
            textSize = 14f
        }
        val bar = ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal).apply {
            isIndeterminate = true
            max = 100
            setPadding(0, (12 * density).toInt(), 0, 0)
        }
        box.addView(statusText)
        box.addView(bar)

        val cancelled = AtomicBoolean(false)
        val progressDialog = AlertDialog.Builder(this)
            .setTitle("Updating PacBrowse")
            .setView(box)
            .setCancelable(false)
            .setNegativeButton("Cancel") { d, _ ->
                cancelled.set(true)
                d.dismiss()
            }
            .show()

        bgExecutor.execute {
            val updatesDir = File(cacheDir, "updates").apply { mkdirs() }
            updatesDir.listFiles()?.forEach { old -> old.delete() }
            val safeTag = tag.replace(Regex("[^A-Za-z0-9._-]"), "_")
            val tmpFile = File(updatesDir, "PacBrowse-$safeTag.apk.tmp")
            val destFile = File(updatesDir, "PacBrowse-$safeTag.apk")
            try {
                val conn = openRedirectingConnection(apkUrl)
                val total = conn.contentLengthLong
                var downloaded = 0L
                var lastUiBytes = 0L

                conn.inputStream.use { input ->
                    tmpFile.outputStream().use { output ->
                        val buf = ByteArray(16 * 1024)
                        while (!cancelled.get()) {
                            val read = input.read(buf)
                            if (read <= 0) break
                            output.write(buf, 0, read)
                            downloaded += read
                            if (downloaded - lastUiBytes >= 131072L) {
                                lastUiBytes = downloaded
                                val pct = if (total > 0L) ((downloaded * 100L) / total).toInt().coerceIn(0, 100) else -1
                                val mbDone = String.format("%.1f", downloaded / (1024.0 * 1024.0))
                                mainHandler.post {
                                    if (!cancelled.get()) {
                                        if (pct >= 0) {
                                            val mbTot = String.format("%.1f", total / (1024.0 * 1024.0))
                                            bar.isIndeterminate = false
                                            bar.progress = pct
                                            statusText.text = "Downloading PacBrowse $tag… $pct% ($mbDone / $mbTot MB)"
                                        } else {
                                            statusText.text = "Downloading PacBrowse $tag… $mbDone MB"
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                conn.disconnect()

                if (cancelled.get()) {
                    tmpFile.delete()
                    return@execute
                }
                if (tmpFile.length() < 1024L) {
                    tmpFile.delete()
                    throw IllegalStateException("Downloaded APK is empty")
                }
                if (destFile.exists()) destFile.delete()
                if (!tmpFile.renameTo(destFile)) {
                    throw IllegalStateException("Could not finalize update file")
                }
                mainHandler.post {
                    if (progressDialog.isShowing) progressDialog.dismiss()
                    promptInstallApk(destFile)
                }
            } catch (e: Exception) {
                tmpFile.delete()
                mainHandler.post {
                    if (progressDialog.isShowing) progressDialog.dismiss()
                    if (!cancelled.get()) {
                        toast("Update download failed: ${e.message}")
                    }
                }
            }
        }
    }

    private fun promptInstallApk(apkFile: File) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && !packageManager.canRequestPackageInstalls()) {
            pendingUpdateApk = apkFile
            AlertDialog.Builder(this)
                .setTitle("Allow App Installs")
                .setMessage("To install updates automatically, allow PacBrowse to install unknown apps, then press Back.")
                .setPositiveButton("Open Settings") { _, _ ->
                    try {
                        val intent = Intent(
                            Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                            Uri.parse("package:$packageName")
                        )
                        installPermissionLauncher.launch(intent)
                    } catch (_: Exception) {
                        toast("Enable Unknown Sources for PacBrowse in TV Settings > Security & Restrictions")
                    }
                }
                .setNegativeButton("Cancel") { _, _ ->
                    pendingUpdateApk = null
                }
                .show()
            return
        }
        launchApkInstaller(apkFile)
    }

    private fun launchApkInstaller(apkFile: File) {
        try {
            val uri = FileProvider.getUriForFile(this, "$packageName.fileprovider", apkFile)
            val intent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(uri, "application/vnd.android.package-archive")
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            startActivity(intent)
        } catch (e: Exception) {
            toast("Could not start installer: ${e.message}")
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

    private fun pushInvadersToPages() {
        val js = "window.__onInvadersProfileUpdated && window.__onInvadersProfileUpdated(${data.toInvadersJson()});"
        tabs.forEach { if (PageRenderer.isInternalUrl(it.url)) it.webView.evaluateJavascript(js, null) }
        arcadeWebView?.evaluateJavascript(js, null)
    }

    private fun pushChessToPages() {
        val js = "window.__onChessProfileUpdated && window.__onChessProfileUpdated(${data.toChessJson()});"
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
            "prev_tab" -> if (tabs.size > 1) {
                switchToTab((activeTabIndex + tabs.size - 1) % tabs.size)
            }
            "next_tab" -> if (tabs.size > 1) {
                switchToTab((activeTabIndex + 1) % tabs.size)
            }
            "controller_open_osk" -> {
                val src = obj.optString("source", "omnibox")
                val rawVal = obj.optString("value", "")
                val initVal = if (src == "omnibox" && rawVal.startsWith("pacbrowse://newtab")) "" else rawVal
                val ph = obj.optString("placeholder", "")
                val inputType = obj.optString("input_type", "text")
                openControllerOsk(src, initVal, ph, inputType)
            }
            "controller_command_menu" -> {
                controllerCmd?.show()
            }
            "focus_chrome_bar" -> {
                focusChromeBarFromWeb()
            }
            "focus_arcade_work_btn" -> {
                if (!data.settings.workMode && btnArcadeBrowseToggle.visibility == View.VISIBLE) {
                    arcadeWebView?.evaluateJavascript(
                        "window.__pacCtrl && window.__pacCtrl.setActive(false);",
                        null
                    )
                    btnArcadeBrowseToggle.requestFocus()
                }
            }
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
            "set_default_browser" -> {
                data.settings.defaultBrowserPromptDismissed = true
                saveData()
                requestSetDefaultBrowser()
            }
            "pacman_score" -> {
                val score = obj.optLong("score", 0L)
                val level = obj.optInt("level", 1)
                data.recordPacScore(score, level)
                saveData()
                pushPacToPages()
            }
            "invaders_score" -> {
                val score = obj.optLong("score", 0L)
                val level = obj.optInt("level", 1)
                data.recordInvadersScore(score, level)
                saveData()
                pushInvadersToPages()
            }
            "chess_score" -> {
                val score = obj.optLong("score", 0L)
                val level = obj.optInt("level", 1)
                data.recordChessScore(score, level)
                saveData()
                pushChessToPages()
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
            "set_crt" -> {
                data.settings.crtEnabled = obj.optBoolean("enabled", !data.settings.crtEnabled)
                saveData()
                pushThemeToPages()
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
