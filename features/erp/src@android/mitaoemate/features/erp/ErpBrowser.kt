package mitaoemate.features.erp

import android.annotation.SuppressLint
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.graphics.Bitmap
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.Uri
import android.net.http.SslError
import android.os.SystemClock
import android.view.MotionEvent
import android.view.ViewConfiguration
import android.view.ViewGroup
import android.webkit.CookieManager
import android.webkit.RenderProcessGoneDetail
import android.webkit.SslErrorHandler
import android.webkit.URLUtil
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.runtime.*
import androidx.webkit.WebMessageCompat
import androidx.webkit.WebSettingsCompat
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import java.io.ByteArrayInputStream
import kotlin.math.abs
import org.json.JSONArray
import kotlinx.coroutines.launch
import mitaoemate.core.WebSession
import mitaoemate.data.AppScope
import mitaoemate.data.DocDownloadBlockedException
import mitaoemate.data.Docs
import mitaoemate.data.ErpCookies
import mitaoemate.data.attempt
import mitaoemate.observability.Log
import mitaoemate.platform.isPaymentLikeExternalUrl
import mitaoemate.platform.isSafeExternalUrl
import mitaoemate.ui.ToastTone
import mitaoemate.ui.showToast

/** Owns the ERP WebView instance and its in-page navigation history. */
@Suppress("LargeClass") // One WebView owner: client, navigation and bridge state share its lifecycle.
@Stable
internal class ErpBrowser(
    private val onLoginPage: () -> Unit,
    private val onAuthenticated: () -> Unit,
    private val onLost: () -> Unit,
) : ErpBrowserController {
    var view: WebView? = null
        private set
    override var progress by mutableIntStateOf(0)
        private set
    override var pageLoading by mutableStateOf(true)
        private set
    var requests by mutableIntStateOf(0)
        private set
    override var hasContent by mutableStateOf(false)
        private set
    override var error by mutableStateOf<String?>(null)
        private set
    override var page by mutableStateOf<ErpPage?>(null)
        private set
    override var address by mutableStateOf<ErpAddress?>(null)
        private set
    override var canStepBack by mutableStateOf(false)
        private set
    override var dark = false
    override var compact = true
    override var desktop = false
    override var flow: String? = null
    override var reloading by mutableStateOf(false)
        private set
    override var onPull: (Float) -> Unit = {}
    override var onPullEnd: (Float) -> Unit = {}
    private var innerAtTop = true
    override var onVisit: (ErpPage) -> Unit = {}
    private var sidebar: List<ErpPage>? = null

    private val history = mutableListOf<ErpPage>()
    private var restoring: String? = null
    private var menuRequest: String? = null
    private var menuTarget: String? = null
    private var menuSequence = 0
    private var startUrl: String? = null
    private var pageStart = 0L
    private var reopen: ErpPage? = null
    // A reopen armed for the Home load open()/reload() is about to make; a
    // manual Home instead clears the reopen, so a stale target from a failed
    // reload cannot yank the student off the Home they just asked for.
    private var reopenArmedHome = false
    // A payment refusal whose notice must survive the step back (or Home) that follows it:
    // that navigation's onPageStarted would otherwise clear the error before it is read.
    private var blockedNotice: String? = null
    // The off-ERP URL a recovery step back (or Home) was last taken for, so a page that
    // redirects away again and again stops with the notice instead of looping.
    private var blockedRecoveryUrl: String? = null
    private var assets: ErpAssets? = null
    private var userAgent = ""
    // Bumped by every explicit navigation and menu visit, so an async script callback
    // (Home, Back, sidebar) from before the student moved on cannot act on the new page.
    private var navEpoch = 0
    private var backPending = false
    private var backSequence = 0
    private var pendingOpen = false
    // The document whose ready report anchored activity reporting: a delayed
    // activity/login report from the previous document (its fetch landing
    // after the student moved on) must not move requests or trigger a
    // re-login on the page that replaced it. Cleared at every page start;
    // reports before the new document's ready still count, as they may be
    // that document's own load activity.
    private var activityDocId: String? = null
    // False on a WebView too old for the origin-restricted bridge: menu
    // clicks still work, but no result ever reports back.
    private var bridgeSupported = false

    override val busy get() = pageLoading || requests > 0

    /**
     * The one web view, made on first use. A host recreated around it (nav transitions move the
     * screen) gets the same view and page back.
     */
    fun create(context: Context, background: Int): WebView {
        view?.let {
            (it.parent as? ViewGroup)?.removeView(it)
            it.setBackgroundColor(background)
            return it
        }
        val created = make(context, background)
        // open() arrived before any view existed: load the session now instead of
        // leaving a blank view that nothing will ever navigate.
        if (pendingOpen) {
            pendingOpen = false
            home(reload = true)
        }
        return created
    }

    @SuppressLint("SetJavaScriptEnabled", "ClickableViewAccessibility")
    @Suppress("DEPRECATION") // allowFileAccessFromFileURLs/saveFormData: still honoured, set off explicitly
    private fun make(context: Context, background: Int): WebView = WebView(context).apply {
        // Enable chrome://inspect in debug builds only.
        WebView.setWebContentsDebuggingEnabled(context.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0)
        // AndroidView's default WRAP_CONTENT puts the WebView in its wrap-content height mode, where
        // CSS `100vh` is 0: ERP's whole page (`#page_outline.vh-100`) collapses to nothing.
        layoutParams = ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
        setBackgroundColor(background)
        settings.apply {
            javaScriptEnabled = true
            domStorageEnabled = true
            cacheMode = WebSettings.LOAD_DEFAULT
            // ERP's viewport tag decides the width (desktop mode rewrites it); pinch zoom for its tables.
            useWideViewPort = true
            loadWithOverviewMode = true
            builtInZoomControls = true
            displayZoomControls = false
            setSupportMultipleWindows(false)
            // ERP is https-only and never needs local files, form-data persistence,
            // popups, geolocation or mixed content. The file chooser is refused
            // while submit is disabled (onShowFileChooser below).
            allowFileAccess = false
            allowFileAccessFromFileURLs = false
            allowUniversalAccessFromFileURLs = false
            saveFormData = false
            javaScriptCanOpenWindowsAutomatically = false
            mediaPlaybackRequiresUserGesture = true
            setGeolocationEnabled(false)
            mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
            safeBrowsingEnabled = true
            // Dark pages are the injected invert filter's job; Chromium/OEM
            // algorithmic darkening on top of it would double-invert the page.
            if (WebViewFeature.isFeatureSupported(WebViewFeature.ALGORITHMIC_DARKENING)) {
                WebSettingsCompat.setAlgorithmicDarkeningAllowed(this, false)
            }
        }
        // Third-party cookies are off by default; say so, so a future default
        // change cannot start sending them from ERP's cross-origin frames.
        CookieManager.getInstance().setAcceptThirdPartyCookies(this, false)
        userAgent = settings.userAgentString
        assets = ErpAssets(context.cacheDir)
        installBridge()
        webViewClient = Client()
        webChromeClient = object : WebChromeClient() {
            override fun onProgressChanged(view: WebView, newProgress: Int) {
                if (this@ErpBrowser.view !== view) return
                this@ErpBrowser.progress = newProgress.coerceIn(0, 100)
            }

            override fun onShowFileChooser(view: WebView, callback: ValueCallback<Array<Uri>>, params: FileChooserParams): Boolean {
                // No file chooser while submit is disabled: choosing a file is
                // an upload's first step (ErpWriteGuard.kt), so the chooser is
                // answered cancelled and the write notice shows on ERP's page.
                // A cross-origin frame or a page off ERP gets a silent cancel.
                callback.onReceiveValue(null)
                if (this@ErpBrowser.view === view && view.url?.let { isErp(Uri.parse(it)) } == true) {
                    writeBlocked("file chooser")
                }
                return true
            }
        }
        var startX = 0f
        var startY = 0f
        var pulling = false
        val slop = ViewConfiguration.get(context).scaledTouchSlop
        fun stopPull() {
            if (pulling) onPullEnd(0f)
            pulling = false
        }
        // Taps and scrolls still reach the page; only a downward drag that starts at the very top
        // pulls. A second finger (pinch zoom) or a sideways drag (a wide table) is the page's.
        setOnTouchListener { _, event ->
            when (event.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    startX = event.x
                    startY = event.y
                    pulling = !canScrollVertically(-1) && innerAtTop && !reloading
                }
                MotionEvent.ACTION_POINTER_DOWN -> stopPull()
                MotionEvent.ACTION_MOVE -> if (pulling) {
                    val dx = abs(event.x - startX)
                    val dy = event.y - startY
                    if (dx > slop && dx > dy) stopPull() else onPull((dy - slop).coerceAtLeast(0f))
                }
                MotionEvent.ACTION_UP -> if (pulling) onPullEnd(event.y - startY - slop).also { pulling = false }
                MotionEvent.ACTION_CANCEL -> stopPull()
            }
            false
        }
        // Downloads outlive the screen: hand them the application context, never
        // the (possibly finishing) activity this view was created with.
        val appContext = context.applicationContext
        setDownloadListener { url, userAgent, disposition, mime, _ -> download(appContext, url, userAgent, disposition, mime) }
        view = this
    }

    override fun destroy() {
        startUrl?.let(ErpCookies::syncFromWebView)
        // The old session must not be loadable again by a later home()/create()
        // on this controller; open() installs the next one.
        startUrl = null
        pendingOpen = false
        backPending = false
        backSequence++
        restoring = null
        view?.let { web ->
            if (WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)) {
                WebViewCompat.removeWebMessageListener(web, "mitaoemate")
            }
            // destroy() requires the view out of the hierarchy, and no callback
            // (page, progress, download, touch) may fire into a dead controller.
            web.stopLoading()
            (web.parent as? ViewGroup)?.removeView(web)
            web.webViewClient = WebViewClient()
            web.webChromeClient = null
            web.setDownloadListener(null)
            web.setOnTouchListener(null)
            web.destroy()
        }
        view = null
        bridgeSupported = false
        assets = null
        userAgent = ""
        hasContent = false
        pageLoading = true
        requests = 0
        progress = 0
        reloading = false
        error = null
        menuRequest = null
        menuTarget = null
        activityDocId = null
        sidebar = null
        canStepBack = false
        address = null
        blockedNotice = null
        blockedRecoveryUrl = null
        reopenArmedHome = false
        innerAtTop = true
        purgeBlockedPages()
    }

    /**
     * Drops any payment page from the in-memory history, current page and reopen slot, so one
     * recorded before the exclusion can never be stepped back to or reopened. Stored recents
     * are purged in Rust (`erp_recent`) and filtered again where they are shown.
     */
    private fun purgeBlockedPages() {
        history.removeAll(::isBlockedPage)
        if (page?.let(::isBlockedPage) == true) page = null
        if (reopen?.let(::isBlockedPage) == true) reopen = null
    }

    /**
     * A menu page is blocked by its title or by its route: a payment endpoint
     * behind an innocuous label ("Fees") is still a payment page. Menu urls are
     * data-url values, usually relative, so resolve them against ERP first.
     */
    // The common guard's route check, not a copy: the copy here did not trim,
    // so a padded menu url was judged by a different route than search/recents.
    private fun paymentLikeMenuUrl(url: String): Boolean = isPaymentLikeErpMenuUrl(url)

    private fun writeLikeMenuUrl(url: String): Boolean = isWriteLikeErpMenuUrl(url)

    private fun isBlockedPage(page: ErpPage): Boolean =
        isBlockedErpPage(page) || paymentLikeMenuUrl(page.url)

    /**
     * A menu url is ERP-relative or an ERP https url, bounded like every
     * other menu url here. Anything else (`javascript:`, an off-ERP https
     * link planted in a data-url) is never listed, recorded or opened.
     */
    private fun isMenuUrl(url: String): Boolean {
        if (url.isEmpty() || url.length > 2048) return false
        // Protocol-relative and backslash forms resolve off ERP in a
        // browser even though they carry no scheme to check.
        if (url.startsWith("//") || url.any { it == '\\' || it.code <= 0x20 || it.code == 0x7f }) return false
        val colon = url.indexOf(':')
        val scheme = if (colon > 0 && url.take(colon).none { it == '/' || it == '?' || it == '#' }) {
            url.take(colon).lowercase()
        } else {
            ""
        }
        if (scheme.isEmpty()) return true
        return scheme in setOf("http", "https") && isErp(Uri.parse(url))
    }

    /** Cancels a pending wait-for-menu script so it cannot click after Home/reload. */
    private fun cancelMenuWait() {
        val current = view ?: return
        if (current.url?.let { isErp(Uri.parse(it)) } == true) {
            current.evaluateJavascript("window.__mateMenuObserver && window.__mateMenuObserver()", null)
        }
    }

    /** Refuses a payment route: the notice shows and the student stays where they are. */
    private fun paymentBlocked(what: String) {
        Log.warn(SRC, "payment blocked", flow, mapOf("route" to what))
        error = ERP_PAYMENT_NOTICE
    }

    /** Refuses a write action while submit is disabled, with the write notice. */
    private fun writeBlocked(what: String) {
        Log.warn(SRC, "write blocked", flow, mapOf("route" to what))
        error = ERP_WRITE_NOTICE
    }

    /**
     * The notice for a refused page/url: payment first, then write. A page
     * that is both (an exam-fee application) keeps the payment notice.
     */
    private fun blockedNoticeFor(title: String, url: String): String =
        if (isBlockedErpTitle(title) || paymentLikeMenuUrl(url)) {
            ERP_PAYMENT_NOTICE
        } else {
            ERP_WRITE_NOTICE
        }

    override fun open(session: WebSession) {
        // The session producer is trusted, but the start page is still checked
        // before cookies are synced or anything loads: ERP https only, never a
        // payment route, never a userinfo-disguised host.
        if (!isErp(Uri.parse(session.startUrl)) || isPaymentLikeErpUrl(session.startUrl) ||
            isWriteLikeErpUrl(session.startUrl)
        ) {
            // The refused session replaces nothing loadable: an earlier
            // session's start page (and its pending reopen) must not stay
            // reachable through the notice's Open Home after this refusal.
            startUrl = null
            reopen = null
            pendingOpen = false
            Log.warn(SRC, "refused start url", flow, mapOf("host" to Uri.parse(session.startUrl).host.orEmpty()))
            pageLoading = false
            reloading = false
            error = "ERP couldn't be opened. Go back and try again."
            return
        }
        startUrl = session.startUrl
        // Push the lightweight jar's session into WebView's CookieManager lazily on first open.
        ErpCookies.syncToWebView(session.startUrl)
        // Signed in again: back to the page shown, not Home — never a payment page.
        purgeBlockedPages()
        reopen = page
        reopenArmedHome = true
        pendingOpen = view == null
        home(reload = true)
    }

    override fun home(reload: Boolean) {
        val view = view ?: return
        val start = startUrl
        if (start == null || !isErp(Uri.parse(start)) || isPaymentLikeErpUrl(start)) {
            startUrl = null
            pageLoading = false
            reloading = false
            error = "ERP couldn't be opened. Go back and try again."
            return
        }
        cancelMenuWait()
        menuRequest = null
        menuTarget = null
        restoring = null
        // Only the Home load open()/reload() armed may reopen the page shown;
        // every other Home is the student asking for Home itself.
        if (reload && reopenArmedHome) reopenArmedHome = false else {
            reopen = null
            reopenArmedHome = false
        }
        val epoch = ++navEpoch
        error = null
        if (!reload) {
            val askedUrl = view.url
            view.evaluateJavascript(ErpScripts.HOME) { opened ->
                // A menu visit (epoch) or a full-document move (URL) in between
                // wins over this stale Home result.
                if (this.view !== view || epoch != navEpoch || view.url != askedUrl) return@evaluateJavascript
                if (opened == "true") visited("", "") else home(reload = true)
            }
            return
        }
        history.clear()
        history += ErpPage("", "")
        page = null
        sidebar = null
        stepBack()
        view.loadUrl(start)
    }

    /**
     * Loads the document again. ERP shows its pages in place, so that is Home: the page shown
     * opens again once it is back, and the title stays meanwhile.
     */
    override fun reload() {
        val view = view ?: return
        error = null
        reloading = true
        purgeBlockedPages()
        reopen = page
        cancelMenuWait()
        menuRequest = null
        menuTarget = null
        restoring = null
        navEpoch++
        history.clear()
        history += ErpPage("", "")
        sidebar = null
        stepBack()
        // Reloading re-sends the current request — a POST included. Only an ERP
        // page may be re-sent; anything else (a stopped departure, a payment
        // route, about:blank) goes Home instead of being requested again.
        val current = view.url
        if (current == null || !isErp(Uri.parse(current)) || isPaymentLikeErpUrl(current)) {
            reopenArmedHome = true
            home(reload = true)
        } else {
            reopenArmedHome = false
            view.reload()
        }
    }

    override fun applyPreferences() {
        view?.evaluateJavascript(ErpScripts.preferences(dark, compact, desktop), null)
    }

    /** Injects the bridge shim, activity observer, and view preferences (idempotent per document). */
    private fun inject(view: WebView) {
        view.evaluateJavascript(ErpScripts.BRIDGE, null)
        view.evaluateJavascript(ErpScripts.ACTIVITY, null)
        view.evaluateJavascript(ErpScripts.SCROLL, null)
        applyPreferences()
    }

    private fun stepBack() {
        canStepBack = history.size >= 2 || previousDocument() != null
    }

    /**
     * Steps (negative) back to the web view's previous document, when it is another ERP page. Earlier loads of the same
     * page (the start page loaded again, a reload) and the login page don't count: Home is the root.
     */
    private fun previousDocument(): Int? {
        val list = view?.copyBackForwardList() ?: return null
        val currentUrl = list.currentItem?.url
        val current = currentUrl?.let { Uri.parse(it) }
        // Skip login, payment and off-ERP entries entirely: stepping back must
        // never land on any of them, even one recorded before the exclusion.
        // Same-path duplicates of the current ERP page don't count either; from
        // off ERP, the first ERP page back counts whatever its path.
        val index = (list.currentIndex - 1 downTo 0).firstOrNull { i ->
            val url = list.getItemAtIndex(i)?.url ?: return@firstOrNull false
            val uri = Uri.parse(url)
            isErp(uri) && !isPaymentLikeErpUrl(url) && !isWriteLikeErpUrl(url) &&
                !isLoginPath(uri.path) &&
                (current == null || !isErp(current) || uri.path != current.path)
        } ?: return null
        return index - list.currentIndex
    }

    override fun pages(done: (List<ErpPage>) -> Unit) {
        // Payment pages are never listed, from the cache or the page: the script excludes
        // them and this filter refuses them again if one slips through.
        sidebar?.filterNot(::isBlockedPage)?.filterNot { isErpDownloadMenuUrl(it.url) }?.takeIf { it.isNotEmpty() }?.let {
            sidebar = it
            return done(it)
        }
        val view = view ?: return done(emptyList())
        // Off ERP there is no sidebar to read, and no script of ours runs there.
        val requestedUrl = view.url
        if (requestedUrl?.let { isErp(Uri.parse(it)) } != true) return done(emptyList())
        val epoch = navEpoch
        view.evaluateJavascript(ErpScripts.PAGES) { json ->
            // A result from a document the student has already left (an
            // ordinary link tap bumps no epoch) is not this page's sidebar.
            if (this.view !== view || view.url != requestedUrl) return@evaluateJavascript done(emptyList())
            val list = runCatching { JSONArray(json) }.getOrNull()
            val pages = (0 until minOf(list?.length() ?: 0, 500)).mapNotNull { i ->
                val o = list?.optJSONObject(i) ?: return@mapNotNull null
                ErpPage(
                    o.optString("url"),
                    o.optString("title").take(200),
                    o.optString("section").take(200),
                ).takeIf { isMenuUrl(it.url) && it.title.isNotEmpty() }
            }.filterNot(::isBlockedPage).filterNot { isErpDownloadMenuUrl(it.url) }
            // Cache only if the student is still on the page this was read from.
            if (pages.isNotEmpty() && epoch == navEpoch) sidebar = pages
            done(pages)
        }
    }

    /**
     * Opens sidebar page [url], showing a notice if ERP no longer exposes it. A stored
     * recent's [url] is only the safe route, so [title] rides along and the script
     * rebases it onto the current menu item by label + safe route.
     */
    override fun openMenu(url: String, title: String) {
        val view = view ?: return
        // An explicit open cancels a pending reopen: visited() only reports
        // after the click lands, so a failed or superseded open would
        // otherwise leave the reopen to yank the student away on the next
        // page that finishes. (Reopening itself clears the slot first.)
        val pendingReopen = reopen
        reopen = null
        // Bounded like every other menu url: a stored recent must not be
        // able to hand the page an unbounded script string to match against.
        if (url.length > 2048) {
            cancelMenuWait()
            menuRequest = null
            menuTarget = null
            return menuFailed()
        }
        // A payment page is never opened, however it was asked for: search, a recent page
        // recorded before the exclusion, or reopening. The label is judged here too, and
        // the script refuses it by title and route again in the page. A write action is
        // refused the same way while submit is disabled, with the write notice.
        if (paymentLikeMenuUrl(url) || isBlockedErpTitle(title) ||
            writeLikeMenuUrl(url) || isWriteErpTitle(title)
        ) {
            cancelMenuWait()
            menuRequest = null
            menuTarget = null
            return if (blockedNoticeFor(title, url) == ERP_PAYMENT_NOTICE) {
                paymentBlocked("openMenu")
            } else {
                writeBlocked("openMenu")
            }
        }
        val known = sidebar.orEmpty() + history + listOfNotNull(page, pendingReopen)
        // Same page by safe route counts: a payment item under its enc-carrying
        // data-url blocks the innocent recent stored for it, and the reverse.
        val knownBlocked = known.filter { erpMenuUrlsSamePage(it.url, url) && isBlockedPage(it) }
        if (knownBlocked.isNotEmpty()) {
            cancelMenuWait()
            menuRequest = null
            menuTarget = null
            return if (knownBlocked.any { blockedNoticeFor(it.title, it.url) == ERP_PAYMENT_NOTICE }) {
                paymentBlocked("openMenu")
            } else {
                writeBlocked("openMenu")
            }
        }
        // A download menu item is not a page to open (search refuses it too).
        if (isErpDownloadMenuUrl(url)) {
            cancelMenuWait()
            menuRequest = null
            menuTarget = null
            return menuFailed()
        }
        if (!isMenuUrl(url)) return menuFailed()
        if (view.url?.let { isErp(Uri.parse(it)) } != true) return menuFailed()
        navEpoch++
        val request = "${++menuSequence}"
        menuRequest = request
        menuTarget = url
        view.evaluateJavascript(ErpScripts.waitForMenu(url, request, title.take(200)), null)
        // Without the bridge the result never reports back, so the timer
        // would fail an open that actually worked; only arm it with one.
        if (bridgeSupported) {
            view.postDelayed({ if (this.view === view && menuRequest == request) menuFailed() }, 11_000)
        }
    }

    /**
     * Reopens the page a sign-in or reload interrupted, once a signed-in
     * document is confirmed — at ready or at page finish, whichever proves
     * it first. Consuming it in only one of those left it pending when the
     * other won the race (sidebar rendered after finish, say), to yank the
     * student back on some later, unrelated page finish. Never a payment page.
     */
    private fun reopenPending() {
        val target = reopen?.takeIf { it.url.isNotEmpty() }
        reopen = null
        when {
            target == null -> {}
            isBlockedPage(target) ->
                if (blockedNoticeFor(target.title, target.url) == ERP_PAYMENT_NOTICE) {
                    paymentBlocked("reopen")
                } else {
                    writeBlocked("reopen")
                }
            else -> {
                Log.info(SRC, "reopen page", flow, mapOf("menu" to target.title.take(200)))
                openMenu(target.url, target.title)
            }
        }
    }

    private fun menuFailed() {
        // However the open failed, its in-page observer must not click later.
        cancelMenuWait()
        menuRequest = null
        menuTarget = null
        // A failed restore must not swallow the next genuine visit to that page.
        restoring = null
        error = "Couldn't open that ERP page. Try going back to Home."
    }

    /**
     * Back inside ERP: closes an overlay, else reopens the previous sidebar page, else the web
     * view's own history. [done] gets false when there was nothing to go back to.
     */
    override fun back(done: (Boolean) -> Unit) {
        val view = view ?: return done(false)
        // Stepping back is the student moving on: a pending reopen must not
        // pull them forward again when the page they land on finishes, and
        // neither must a pending menu wait — its observer lives in this
        // document, so closing an overlay (or a same-document step back,
        // where no page start clears the wait) would leave it free to click
        // its target seconds later, over the page backed to.
        reopen = null
        cancelMenuWait()
        menuRequest = null
        menuTarget = null
        if (view.url?.let { isErp(Uri.parse(it)) } != true) {
            val steps = previousDocument()
            if (steps != null) view.goBackOrForward(steps)
            return done(steps != null)
        }
        // A second Back while the overlay check is in flight is swallowed, not
        // queued: two checks would pop two history entries for one press each
        // the student may not have meant as two steps.
        if (backPending) return done(true)
        backPending = true
        val epoch = navEpoch
        val askedUrl = view.url
        // Token, not epoch: if the student navigates (epoch moves) and the
        // script callback is lost with the old document, this timer must
        // still clear the flag or every later Back is swallowed forever.
        // The token stops an earlier press's timer clearing a later press.
        val sequence = ++backSequence
        view.postDelayed({
            if (sequence == backSequence) {
                backPending = false
                // Invalidate the press too: a script callback arriving after
                // the timeout must not pop history seconds later, over
                // whatever the student has done since.
                backSequence++
            }
        }, 3_000)
        view.evaluateJavascript(ErpScripts.CLOSE_OVERLAY) { closed ->
            // A stale press (timed out, superseded, or its view destroyed and
            // replaced) is consumed silently: it must neither clear a newer
            // press's pending flag nor report unhandled, which would close
            // the screen a second time through the back handler.
            if (sequence != backSequence) return@evaluateJavascript done(true)
            backPending = false
            if (this.view !== view) return@evaluateJavascript done(true)
            if (epoch != navEpoch || view.url != askedUrl) return@evaluateJavascript done(true)
            if (closed == "true") return@evaluateJavascript done(true)
            // Back never lands on a payment page, even one recorded before the exclusion.
            purgeBlockedPages()
            if (history.size >= 2) {
                history.removeAt(history.lastIndex)
                val target = history.last()
                page = target.takeIf { it.url.isNotEmpty() }
                if (target.url.isEmpty()) {
                    home()
                } else {
                    restoring = target.url
                    openMenu(target.url, target.title)
                }
                stepBack()
                return@evaluateJavascript done(true)
            }
            val steps = previousDocument()
            if (steps != null) {
                view.goBackOrForward(steps)
                done(true)
            } else {
                done(false)
            }
        }
    }

    private fun visited(url: String, title: String) {
        // Any explicit tap elsewhere — a download, an over-long or off-ERP
        // menu url included — cancels a pending menu wait and a pending
        // reopen, so neither can yank the student to a page they have
        // already moved on from. This runs before the early returns below.
        if (menuTarget != null) {
            // A rebased recent lands on the enc-carrying data-url, not the
            // safe route asked for: that click is this wait succeeding.
            if (!erpMenuUrlsSamePage(url, menuTarget.orEmpty())) cancelMenuWait()
            menuRequest = null
            menuTarget = null
        }
        if (reopen != null && !erpMenuUrlsSamePage(reopen?.url.orEmpty(), url)) reopen = null
        if (isErpDownloadMenuUrl(url)) return
        // Menu urls are ERP-relative ('' is Home). An absolute off-ERP or
        // non-web url is not a menu page and is never recorded, reopened
        // or offered as a recent.
        if (url.isNotEmpty() && !isMenuUrl(url)) return
        navEpoch++
        // A payment page is never recorded — not in history, not as the current page, not in
        // recents — so it can never be stepped back to, reopened or offered again. The click
        // is refused in the page first; this is the native refusal if one slips through.
        val sidebarTitle = sidebar?.firstOrNull { it.url == url }?.title.orEmpty()
        // A sidebar payment item sharing this page's safe route blocks it too:
        // the enc spelling differs across sessions, the page does not.
        val sidebarBlocked = sidebar.orEmpty().any {
            erpMenuUrlsSamePage(it.url, url) && isBlockedPage(it)
        }
        if (url.isNotEmpty() &&
            (isBlockedErpTitle(title) || isBlockedErpTitle(sidebarTitle) ||
                sidebarBlocked || paymentLikeMenuUrl(url) ||
                isWriteErpTitle(title) || isWriteErpTitle(sidebarTitle) ||
                writeLikeMenuUrl(url))
        ) {
            // Payment first: a page that is both keeps the payment notice.
            val notice = if (
                isBlockedErpTitle(title) || isBlockedErpTitle(sidebarTitle) ||
                paymentLikeMenuUrl(url) ||
                sidebar.orEmpty().any {
                    erpMenuUrlsSamePage(it.url, url) &&
                        blockedNoticeFor(it.title, it.url) == ERP_PAYMENT_NOTICE &&
                        isBlockedPage(it)
                }
            ) {
                ERP_PAYMENT_NOTICE
            } else {
                ERP_WRITE_NOTICE
            }
            purgeBlockedPages()
            // The refused content may already be on screen (loaded in place):
            // a notice over it is not enough, so go Home and let the notice
            // survive that load instead.
            blockedNotice = notice
            Log.warn(
                SRC,
                if (notice == ERP_PAYMENT_NOTICE) "payment blocked" else "write blocked",
                flow,
                mapOf("route" to "visited"),
            )
            return home(reload = true)
        }
        purgeBlockedPages()
        val restored = restoring
        restoring = null
        if (restored != null && erpMenuUrlsSamePage(restored, url)) return
        val visit = ErpPage(
            url,
            title.take(200).ifEmpty { "ERP" },
            (sidebar?.firstOrNull { it.url == url }
                ?: sidebar?.let { resolveErpMenuPage(ErpPage(url, title), it) })
                ?.section.orEmpty().take(200),
        )
        when {
            // Home is the root; nothing before it is worth returning to.
            url.isEmpty() -> history.clear().also { history += visit }
            history.lastOrNull()?.let { erpMenuUrlsSamePage(it.url, url) } == true ->
                history[history.lastIndex] = visit
            else -> {
                history += visit
                // Cap the chain without evicting the Home root at index 0:
                // Back must still be able to unwind to Home after 30 pages.
                if (history.size > 30) {
                    history.removeAt(if (history.firstOrNull()?.url.isNullOrEmpty()) 1 else 0)
                }
            }
        }
        page = visit.takeIf { url.isNotEmpty() }
        stepBack()
        innerAtTop = true
        if (url.isNotEmpty()) onVisit(visit)
        Log.info(SRC, "page", flow, mapOf("menu" to visit.title, "depth" to history.size.toString()))
    }

    private fun download(context: Context, url: String, userAgent: String?, disposition: String?, mime: String?) {
        // No gateway is ever reached from here, not even as a download.
        if (isPaymentLikeErpUrl(url) || isPaymentLikeExternalUrl(url)) return paymentBlocked("download")
        val uri = Uri.parse(url)
        // The download listener bypasses shouldOverrideUrlLoading, so it applies
        // the same policy itself: ERP https, or an ordinary safe https file the
        // student reached from ERP. Plain http, userinfo/IP/intranet hosts and
        // non-web schemes never download.
        val currentErp = view?.url?.let { isErp(Uri.parse(it)) } == true
        if (!isErp(uri) && (!currentErp || !isSafeExternalUrl(url))) {
            Log.warn(SRC, "blocked download", flow, mapOf("scheme" to uri.scheme.orEmpty().lowercase(), "host" to uri.host.orEmpty()))
            showToast("Download failed", "Please try the download again.", tone = ToastTone.Error)
            return
        }
        // As on iOS: no path, no control/bidi characters (a name carrying an
        // RLO could display as a different file type in the toast), capped
        // without splitting a surrogate pair.
        val name = URLUtil.guessFileName(url, disposition, mime)
            .substringAfterLast('/').substringAfterLast('\\')
            .filter {
                it.code >= 0x20 && it.code !in 0x7f..0x9f && it.code != 0x061c &&
                    it.code !in 0x200e..0x200f && it.code !in 0x202a..0x202e && it.code !in 0x2066..0x2069
            }
            .trim().take(120).dropLastWhile { it.isHighSurrogate() }.trim()
            .ifBlank { "download" }
        // Cookies and the referer go to ERP itself only. A download anywhere else — an external
        // link, a redirect, a frame — gets neither: the referer alone can carry ERP's query
        // tokens, and a cookie scoped to the parent domain must not ride to a sibling host.
        // Even to ERP, the referer keeps no query or fragment. That gating covers the first
        // URL only, so the fetch must re-gate every redirect hop: DownloadManager re-sends
        // the headers it was given across its own hops, leaking both to whatever host a
        // redirect names. Docs.downloadUrl fetches in-process hop by hop instead (as
        // Docs.download does), re-checking the payment refusal before each hop is sent.
        val erp = isErp(uri)
        val cookie = if (erp) CookieManager.getInstance().getCookie(url)?.takeIf { it.isNotEmpty() } else null
        val referer = view?.url?.takeIf { erp && isErp(Uri.parse(it)) }
            ?.let { Uri.parse(it).buildUpon().clearQuery().fragment(null).build().toString() }
        Log.info(SRC, "download started", flow, mapOf("route" to erpLogRoute(url), "mime" to mime.orEmpty(), "erp" to erp.toString()))
        showToast("Downloading", "$name is saving to your download folder.")
        AppScope.launch {
            // The hop gate also refuses plain-http/unsafe hops; only a
            // payment-like hop may raise the payment notice.
            var hopPayment = false
            attempt {
                Docs.downloadUrl(context, url, cookie.orEmpty(), referer, userAgent, name, mime, "erp", flow) { hop ->
                    // Every redirect hop re-gated, not just the first URL.
                    val payment = isPaymentLikeErpUrl(hop) || isPaymentLikeExternalUrl(hop)
                    if (payment) hopPayment = true
                    payment || (!isErp(Uri.parse(hop)) && !isSafeExternalUrl(hop))
                }
            }.fold(
                { showToast("Download finished", "$name is in Docs.", tone = ToastTone.Success) },
                { e ->
                    // A redirect onto a gateway: that hop was never fetched.
                    if (e is DocDownloadBlockedException && hopPayment) {
                        paymentBlocked("download-redirect")
                    } else {
                        Log.warn(SRC, "download failed: ${e::class.simpleName}", flow, mapOf("route" to erpLogRoute(url)))
                        showToast("Download failed", "Please try the download again.", tone = ToastTone.Error)
                    }
                },
            )
        }
    }

    /**
     * The JS bridge, via [ErpScripts.BRIDGE]. `addJavascriptInterface` would put the object in
     * every frame of every origin — ERP's cross-origin CAPTCHA frame, or any page a redirect
     * lands on, could forge menu visits and login bounces — and its callback is told neither the
     * origin nor the frame. The message listener injects only into ERP-origin frames and reports
     * both; same-origin subframes are still refused, as on iOS. A WebView too old for it gets no
     * bridge at all (pages still load; menu/activity reporting stops) rather than an open one.
     */
    private fun WebView.installBridge() {
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)) {
            bridgeSupported = false
            Log.warn(SRC, "bridge unsupported by this WebView", flow)
            return
        }
        bridgeSupported = true
        WebViewCompat.addWebMessageListener(this, "mitaoemate", setOf(ErpScripts.ORIGIN)) { web, message, sourceOrigin, isMainFrame, _ ->
            if (this@ErpBrowser.view !== web || !isMainFrame || !isErp(sourceOrigin)) return@addWebMessageListener
            if (message.type != WebMessageCompat.TYPE_STRING) return@addWebMessageListener
            // Bridge messages are a name plus small args; anything larger is not ours.
            if ((message.data?.length ?: 0) > 8192) return@addWebMessageListener
            val payload = runCatching { JSONArray(message.data.orEmpty()) }.getOrNull() ?: return@addWebMessageListener
            val name = payload.optString(0)
            if (name.isEmpty()) return@addWebMessageListener
            val args = JSONArray()
            for (i in 1 until payload.length()) args.put(payload.opt(i))
            web.post { if (this@ErpBrowser.view === web) handle(name, args) }
        }
    }

    private fun handle(name: String, args: JSONArray) {
        when (name) {
            "erpScroll" -> innerAtTop = args.optBoolean(0, true)
            // The page refused a payment click, pay action or off-ERP form submit.
            "erpPaymentBlocked" -> paymentBlocked("click")
            // The page refused a write click, form submit or file chooser.
            "erpWriteBlocked" -> writeBlocked("click")
            "erpMenuChanged" -> visited(args.optString(0), args.optString(1))
            "erpMenuResult" -> if (args.optString(0) == menuRequest) {
                if (args.optBoolean(1)) {
                    menuRequest = null
                    menuTarget = null
                } else {
                    menuFailed()
                }
            }
            "erpActivity" -> {
                val event = args.optJSONObject(0) ?: return
                val docId = event.optString("id")
                if (docId.isNotEmpty() && activityDocId != null && docId != activityDocId) return
                if (event.optString("type") == "ready" && docId.isNotEmpty()) activityDocId = docId
                when (event.optString("type")) {
                    "activity" -> requests = event.optInt("active").coerceIn(0, 999)
                    "ready" -> {
                        // Ready is per-document and carries that document's
                        // own active count: taking it here stops a delayed
                        // activity report from the previous document leaving
                        // requests (and so busy) stuck above zero on a page
                        // that makes no further requests of its own.
                        requests = event.optInt("active").coerceIn(0, 999)
                        view?.let { active ->
                            // Bind the result to the document it was asked on,
                            // as in onPageFinished: a move to the login page in
                            // between must not be read as signed-in.
                            val askedUrl = active.url
                            active.evaluateJavascript(ErpScripts.AUTHENTICATED) {
                                if (it == "true" && this@ErpBrowser.view === active && askedUrl != null &&
                                    active.url == askedUrl && isErp(Uri.parse(askedUrl)) &&
                                    !isLoginPath(Uri.parse(askedUrl).path)
                                ) {
                                    onAuthenticated()
                                    reopenPending()
                                }
                            }
                        }
                    }
                    // A request inside the page landed on the login page: the session ran out while browsing.
                    "login" -> {
                        Log.info(SRC, "login page in request", flow)
                        onLoginPage()
                    }
                    // Aggregate numbers only, never URLs, resource names or response bodies.
                    "timing" -> Log.info(SRC, "resource timing", flow, listOf("duration", "resources", "transferBytes", "zeroTransfer").associateWith { event.optLong(it).toString() })
                }
            }
        }
    }

    private inner class Client : WebViewClient() {
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
            val uri = request.url
            // A userinfo-disguised host is never ERP, and a payment route is
            // refused on ERP's own host too: erpNavigation loads ERP urls
            // unconditionally, so both checks happen before it.
            if (uri.userInfo != null) {
                Log.warn(SRC, "blocked userinfo url", flow, mapOf("host" to uri.host.orEmpty()))
                return true
            }
            if (isPaymentLikeErpUrl(uri.toString())) {
                if (request.isForMainFrame) paymentBlocked("pay link")
                else Log.warn(SRC, "payment blocked", flow, mapOf("route" to "frame link"))
                return true
            }
            // Payment never leaves or loads: a tapped pay link is not handed to the browser,
            // and a POST or server redirect off ERP (how a gateway is reached) is stopped
            // with the notice. Only an ordinary link the student tapped goes to the browser;
            // other frames stay blocked. POSTs Android never asks about are stopped when the
            // page starts (stopOffErp).
            return when (erpNavigation(
                url = uri.toString(),
                isMainFrame = request.isForMainFrame,
                hasGesture = request.hasGesture(),
                isRedirect = request.isRedirect,
                method = request.method.orEmpty(),
            )) {
                ErpNavigation.LoadInWebView -> false
                ErpNavigation.OpenExternal -> {
                    Log.info(SRC, "left ERP", flow, mapOf("host" to uri.host.orEmpty(), "main" to request.isForMainFrame.toString()))
                    try {
                        // BROWSABLE for https, as in the generic opener: only a
                        // browser (or a verified app link) may take it, never an
                        // arbitrary app claiming the host — a payment app
                        // claiming an ordinary https host must not receive a
                        // tapped ERP link. mailto:/tel: keep their own apps.
                        val intent = Intent(Intent.ACTION_VIEW, uri).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                        if (uri.scheme.equals("https", ignoreCase = true)) {
                            intent.addCategory(Intent.CATEGORY_BROWSABLE)
                        }
                        view.context.startActivity(intent)
                    } catch (_: ActivityNotFoundException) {
                        showToast("Can't open link", "No app on this phone opens it.", tone = ToastTone.Error)
                    } catch (_: SecurityException) {
                        showToast("Can't open link", "No app on this phone opens it.", tone = ToastTone.Error)
                    }
                    true
                }
                ErpNavigation.BlockPayment -> {
                    paymentBlocked("pay link")
                    true
                }
                ErpNavigation.BlockWrite -> {
                    writeBlocked("write link")
                    true
                }
                ErpNavigation.BlockOffErp -> {
                    if (request.isForMainFrame) paymentBlocked("off-ERP navigation")
                    true
                }
                ErpNavigation.BlockScheme -> {
                    Log.warn(SRC, "blocked scheme", flow, mapOf("scheme" to uri.scheme.orEmpty().lowercase(), "main" to request.isForMainFrame.toString()))
                    true
                }
            }
        }

        /**
         * Stops a main-frame page that started off ERP — a form POST to a gateway or a server
         * redirect chain, the navigations `shouldOverrideUrlLoading` is never asked about.
         * The load stops, the notice shows, and the student steps back to the ERP page they
         * were on (or Home): never an external hand-off, never a payment WebView. Returns
         * true when [url] was stopped. Also the backstop at commit/finish if a start slipped
         * past.
         */
        private fun blockedPage(url: String): Boolean {
            val uri = Uri.parse(url)
            val scheme = uri.scheme?.lowercase()
            // about:blank is the view's own empty page, not a departure.
            if (url == "about:blank") return false
            return erpPageStartedBlocked(url) || uri.userInfo != null ||
                isPaymentLikeErpUrl(url) || isWriteLikeErpUrl(url) ||
                (scheme != "http" && scheme != "https")
        }

        private fun stopOffErp(view: WebView, url: String): Boolean {
            if (!blockedPage(url)) return false
            view.stopLoading()
            pageLoading = false
            reloading = false
            requests = 0
            progress = 0
            Log.warn(SRC, "payment blocked", flow, mapOf("route" to "page started blocked", "host" to erpAddress(url)?.host.orEmpty()))
            val current = view.copyBackForwardList().currentItem?.url
            val steps = previousDocument()
            // A write-shaped ERP route keeps the write notice; payment and
            // off-ERP departures keep the payment one (payment first).
            val notice = if (isWriteLikeErpUrl(url) && !isPaymentLikeErpUrl(url)) {
                ERP_WRITE_NOTICE
            } else {
                ERP_PAYMENT_NOTICE
            }
            when {
                // Stopping the load left the ERP page on screen: stay on it, notice over it.
                current != null && current != url && isErp(Uri.parse(current)) && !blockedPage(current) ->
                    error = notice
                // Already recovered from this exact departure once without an ERP page
                // finishing since: stay stopped rather than bounce back and forth.
                blockedRecoveryUrl == url -> error = notice
                steps != null -> {
                    blockedRecoveryUrl = url
                    blockedNotice = notice
                    view.goBackOrForward(steps)
                }
                startUrl?.let { isErp(Uri.parse(it)) } == true -> {
                    blockedRecoveryUrl = url
                    blockedNotice = notice
                    home(reload = true)
                }
                else -> error = notice
            }
            return true
        }

        override fun onPageStarted(view: WebView, url: String, favicon: Bitmap?) {
            if (this@ErpBrowser.view !== view) return
            if (stopOffErp(view, url)) return
            // A full-document navigation replaces the document a pending
            // menu wait was observing; its script is gone, so the native
            // wait must go too or its 11s timer fails over this new page.
            // (A menu click that navigates in place starts no document,
            // and one that navigates fully already reported via visited.)
            menuRequest = null
            menuTarget = null
            restoring = null
            activityDocId = null
            pageStart = SystemClock.elapsedRealtime()
            pageLoading = true
            requests = 0
            progress = 0
            // A payment notice pending from a stopped departure shows over this ERP page.
            error = blockedNotice
            blockedNotice = null
            innerAtTop = true
            address = erpAddress(url)
            if (isErp(Uri.parse(url))) inject(view)
        }

        override fun doUpdateVisitedHistory(view: WebView, url: String, isReload: Boolean) {
            if (this@ErpBrowser.view !== view) return
            // A stopped off-ERP departure never becomes the address the toolbar shows.
            if (!blockedPage(url)) address = erpAddress(url)
            stepBack()
        }

        override fun onPageCommitVisible(view: WebView, url: String) {
            if (this@ErpBrowser.view !== view) return
            if (stopOffErp(view, url)) return
            hasContent = true
            address = erpAddress(url)
            if (isErp(Uri.parse(url))) inject(view)
        }

        override fun onPageFinished(view: WebView, url: String) {
            if (this@ErpBrowser.view !== view) return
            if (stopOffErp(view, url)) return
            pageLoading = false
            reloading = false
            hasContent = true
            address = erpAddress(url)
            val uri = Uri.parse(url)
            if (!isErp(uri)) return
            blockedRecoveryUrl = null
            ErpCookies.syncFromWebView(url)
            val path = uri.path.orEmpty()
            val files = assets?.summary().orEmpty()
            if (isLoginPath(path)) {
                Log.info(SRC, "login page", flow, mapOf("route" to erpLogRoute(url)))
                return onLoginPage()
            }
            Log.info(SRC, "page loaded", flow, mapOf("route" to erpLogRoute(url), "ms" to (SystemClock.elapsedRealtime() - pageStart).toString()) + files)
            inject(view)
            view.evaluateJavascript(ErpScripts.AUTHENTICATED) { signedIn ->
                // The result belongs to the document that just finished: if
                // the student (or a redirect) has already moved on — to the
                // login page above all — it must not reset the re-login
                // cycle or reopen a page over the new document.
                if (this@ErpBrowser.view !== view || view.url != url || signedIn != "true") {
                    return@evaluateJavascript
                }
                onAuthenticated()
                reopenPending()
            }
        }

        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
            if (this@ErpBrowser.view !== view) return null
            // In-place ERP pages and gateway frames arrive as subresource/XHR
            // requests shouldOverrideUrlLoading never sees. A payment-shaped
            // request is answered empty here, before it is sent; the main
            // frame's notice and recovery run in stopOffErp at page start.
            if (isPaymentLikeErpUrl(request.url.toString())) {
                Log.warn(SRC, "payment blocked", flow, mapOf("route" to "request", "main" to request.isForMainFrame.toString()))
                return WebResourceResponse(
                    "text/plain", "utf-8", 403, "Forbidden",
                    mapOf("Cache-Control" to "no-store"),
                    ByteArrayInputStream(ByteArray(0)),
                )
            }
            // A write-shaped request is answered empty the same way, before
            // it is sent — and so is a main-frame form POST to ERP (the
            // login form excepted), the submit shouldOverrideUrlLoading is
            // never asked about. Read XHR/fetch is a subresource request to
            // a read route and passes; the notice and recovery for the main
            // frame run in stopOffErp/writeBlocked at page start.
            if (isWriteLikeErpUrl(request.url.toString()) ||
                (request.isForMainFrame &&
                    isBlockedErpFormPost(request.url.toString(), request.method.orEmpty()))
            ) {
                Log.warn(SRC, "write blocked", flow, mapOf("route" to "request", "main" to request.isForMainFrame.toString()))
                return WebResourceResponse(
                    "text/plain", "utf-8", 403, "Forbidden",
                    mapOf("Cache-Control" to "no-store"),
                    ByteArrayInputStream(ByteArray(0)),
                )
            }
            return assets?.serve(request, userAgent)
        }

        override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
            if (this@ErpBrowser.view !== view) return
            Log.warn(SRC, "load failed", flow, mapOf("route" to erpLogRoute(request.url.toString()), "code" to error.errorCode.toString(), "main" to request.isForMainFrame.toString()))
            // No aborted-load check is needed (or possible) here: WebViewClient
            // has no ERROR_ABORTED constant, and WebView itself never delivers
            // an aborted load — our own stopLoading, a superseding navigation,
            // or a shouldOverrideUrlLoading interception — to onReceivedError.
            // So nothing arriving here can overwrite a payment notice that way.
            // Blocked departures keep their notice for the same reason.
            if (request.isForMainFrame && !blockedPage(request.url.toString())) {
                pageLoading = false
                reloading = false
                progress = 0
                requests = 0
                val timedOut = error.errorCode == WebViewClient.ERROR_TIMEOUT
                val online = !timedOut && hasValidatedInternet(view.context)
                this@ErpBrowser.error = erpLoadErrorMessage(timedOut = timedOut, online = online)
            }
        }

        override fun onReceivedHttpError(view: WebView, request: WebResourceRequest, response: WebResourceResponse) {
            if (this@ErpBrowser.view !== view) return
            Log.warn(SRC, "http error", flow, mapOf("route" to erpLogRoute(request.url.toString()), "status" to response.statusCode.toString(), "main" to request.isForMainFrame.toString()))
            if (request.isForMainFrame && !blockedPage(request.url.toString())) {
                error = erpHttpErrorMessage(response.statusCode)
            }
        }

        // Never proceed past a certificate error; say so instead of leaving a
        // spinner over a page that will never load.
        override fun onReceivedSslError(view: WebView, handler: SslErrorHandler, error: SslError) {
            handler.cancel()
            if (this@ErpBrowser.view !== view) return
            Log.warn(SRC, "ssl error", flow, mapOf("code" to error.primaryError.toString()))
            // A subresource's certificate failure is not the page's: the
            // notice and loading-state reset are only for ERP's own host
            // while its page is loading, or for the page's own URL. A lazy
            // ERP image failing after the page finished must not blank
            // the state and raise a page-stopped notice over a good page.
            // (SslError carries no isForMainFrame to ask directly.) ERP's own
            // https origin only: the same host on another port (or behind
            // userinfo) is a different service whose failure is not the page's.
            if (!isErp(Uri.parse(error.url))) return
            if (!pageLoading && error.url != view.url) return
            pageLoading = false
            reloading = false
            progress = 0
            requests = 0
            this@ErpBrowser.error = "ERP's secure connection couldn't be verified, so the page was stopped."
        }

        // Handling this keeps Android from killing the whole app with the page's process.
        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
            if (this@ErpBrowser.view !== view) return true
            Log.warn(SRC, "render process gone", flow, mapOf("crash" to detail.didCrash().toString()))
            onLost()
            return true
        }
    }

    companion object {
        const val SRC = ERP_LOG_SRC

        private val ERP_HOST: String? = Uri.parse(ErpScripts.ORIGIN).host

        fun isErp(uri: Uri): Boolean =
            uri.scheme.equals("https", ignoreCase = true) && uri.userInfo == null &&
                uri.host.equals(ERP_HOST, ignoreCase = true) && uri.port in setOf(-1, 443)

        /**
         * ERP's login page, segment-exact as the scripts judge it: a prefix
         * match would also claim `/erp/loginHistory`-style pages, bouncing
         * the student into a re-login (and skipping the page on Back).
         */
        fun isLoginPath(path: String?): Boolean =
            path == "/erp/login" || path?.startsWith("/erp/login/") == true

        private fun hasValidatedInternet(context: Context): Boolean {
            val manager = context.getSystemService(ConnectivityManager::class.java) ?: return false
            val caps = manager.getNetworkCapabilities(manager.activeNetwork) ?: return false
            return caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED)
        }
    }
}
