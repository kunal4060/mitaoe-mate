@file:OptIn(ExperimentalForeignApi::class, BetaInteropApi::class, ExperimentalNativeApi::class)

package mitaoemate.features.erp

import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlin.experimental.ExperimentalNativeApi
import kotlin.math.abs
import kotlinx.cinterop.BetaInteropApi
import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.cinterop.ObjCAction
import kotlinx.cinterop.ObjCSignatureOverride
import kotlinx.cinterop.useContents
import platform.CoreGraphics.CGRectMake
import platform.Foundation.HTTPMethod
import platform.Foundation.NSError
import platform.Foundation.NSHTTPURLResponse
import platform.Foundation.NSNumber
import platform.Foundation.NSSelectorFromString
import platform.Foundation.NSURL
import platform.Foundation.NSURLErrorBadServerResponse
import platform.Foundation.NSURLErrorCancelled
import platform.Foundation.NSURLErrorCannotConnectToHost
import platform.Foundation.NSURLErrorDomain
import platform.Foundation.NSURLErrorSecureConnectionFailed
import platform.Foundation.NSURLErrorTimedOut
import platform.Foundation.NSURLRequest
import platform.UIKit.UIAlertAction
import platform.UIKit.UIAlertActionStyleCancel
import platform.UIKit.UIAlertActionStyleDefault
import platform.UIKit.UIAlertController
import platform.UIKit.UIAlertControllerStyleAlert
import platform.UIKit.UIApplication
import platform.UIKit.UIColor
import platform.UIKit.UIGestureRecognizer
import platform.UIKit.UIGestureRecognizerDelegateProtocol
import platform.UIKit.UIGestureRecognizerStateBegan
import platform.UIKit.UIGestureRecognizerStateChanged
import platform.UIKit.UIGestureRecognizerStateEnded
import platform.UIKit.UIPanGestureRecognizer
import platform.UIKit.UIScreen
import platform.UIKit.UIScrollViewContentInsetAdjustmentBehavior
import platform.UIKit.UITextField
import platform.WebKit.WKBackForwardListItem
import platform.WebKit.WKDownload
import platform.WebKit.WKFrameInfo
import platform.WebKit.WKNavigation
import platform.WebKit.WKNavigationAction
import platform.WebKit.WKNavigationActionPolicy
import platform.WebKit.WKNavigationDelegateProtocol
import platform.WebKit.WKNavigationType
import platform.WebKit.WKNavigationResponse
import platform.WebKit.WKNavigationResponsePolicy
import platform.WebKit.WKOpenPanelParameters
import platform.WebKit.WKScriptMessage
import platform.WebKit.WKScriptMessageHandlerProtocol
import platform.WebKit.WKUIDelegateProtocol
import platform.WebKit.WKUserContentController
import platform.WebKit.WKUserScript
import platform.WebKit.WKUserScriptInjectionTime
import platform.WebKit.WKWebView
import platform.WebKit.WKWebViewConfiguration
import platform.WebKit.WKWindowFeatures
import platform.darwin.DISPATCH_TIME_NOW
import platform.darwin.NSEC_PER_MSEC
import platform.darwin.NSObject
import platform.darwin.dispatch_after
import platform.darwin.dispatch_get_main_queue
import platform.darwin.dispatch_time
import mitaoemate.core.WebSession
import mitaoemate.host.IosCookiePort
import mitaoemate.observability.Log
import mitaoemate.platform.Platform
import mitaoemate.platform.isPaymentLikeExternalUrl
import mitaoemate.platform.isSafeContactUrl
import mitaoemate.platform.isSafeExternalUrl
import mitaoemate.platform.nanoTime
import mitaoemate.platform.topViewController
import mitaoemate.ui.ToastTone
import mitaoemate.ui.showToast

private const val BRIDGE_NAME = "mitaoemate"

/**
 * `window.mitaoemate.call`, which [ErpScripts.BRIDGE] expects, over WebKit's message handler.
 * ERP's origin only, as Android injects its bridge object into ERP frames only: a main frame
 * that commits off ERP (or a `data:`/`blob:` page) must not even find the handler to call —
 * the native frame check dropping its messages is the second gate, not the only one.
 */
private const val HANDLER = """
if (location.origin === 'https://mitaoe.mastersofterp.in') {
  window.mitaoemate = {
    call: function(name, json) { window.webkit.messageHandlers.mitaoemate.postMessage([name, JSON.parse(json)]); }
  };
}
"""

/** There is one window, as on Android. A form is turned here, since a new window's request comes to the app without its body. */
private const val SAME_WINDOW = """
(function() {
  if (location.origin !== 'https://mitaoe.mastersofterp.in') return;
  function own(form) { if (form.getAttribute('target') === '_blank') form.removeAttribute('target'); }
  document.addEventListener('submit', function(e) { own(e.target); }, true);
  const submit = HTMLFormElement.prototype.submit;
  HTMLFormElement.prototype.submit = function() { own(this); return submit.call(this); };
})();
"""

private const val DESKTOP_USER_AGENT =
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15"

/** Owns the ERP `WKWebView` and its in-page navigation history. Main thread only. */
@Suppress("LargeClass") // One WKWebView owner: delegate, navigation and bridge state share its lifecycle.
@Stable
internal class ErpIosBrowser(
    private val onLoginPage: () -> Unit,
    private val onAuthenticated: () -> Unit,
    private val onLost: (flow: String) -> Unit,
) : ErpBrowserController {
    /** Compared with `==`: WebKit hands back the same view in another Kotlin wrapper. */
    var view: WKWebView? = null
        private set
    override var progress by mutableIntStateOf(0)
        private set
    override var pageLoading by mutableStateOf(true)
        private set
    private var requests by mutableIntStateOf(0)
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
    override var reloading by mutableStateOf(false)
        private set
    override var dark = false
    override var compact = true
    override var desktop = false
    override var flow: String? = null
    override var onPull: (Float) -> Unit = {}
    override var onPullEnd: (Float) -> Unit = {}
    override var onVisit: (ErpPage) -> Unit = {}
    override val busy get() = pageLoading || requests > 0

    // The web view holds it weakly.
    private val delegate = Delegate()
    private val history = mutableListOf<ErpPage>()
    private var sidebar: List<ErpPage>? = null
    private var innerAtTop = true
    private var restoring: String? = null
    private var menuRequest: String? = null
    private var menuSequence = 0
    private var startUrl: String? = null
    private var pageStart = 0L
    private var reopen: ErpPage? = null
    private var navigation: WKNavigation? = null
    // The view whose progress loop is running, not a boolean: a loop left over
    // from a destroyed view must not suppress (or stop) a recreated view's loop.
    private var trackingProgress: WKWebView? = null
    // A reopen armed for the Home load open()/reload() is about to make; a
    // manual Home instead clears the reopen, so a stale target from a failed
    // reload cannot yank the student off the Home they just asked for.
    private var reopenArmedHome = false
    // open() is syncing cookies into the web view's store: nothing may load,
    // step back or open a menu on the previous session meanwhile.
    private var opening = false
    // A payment refusal whose notice must survive the step back (or Home) that follows it:
    // that navigation's start would otherwise clear the error before it is read.
    private var blockedNotice: String? = null
    // The off-ERP URL a recovery step back (or Home) was last taken for, so a page that
    // redirects away again and again stops with the notice instead of looping.
    private var blockedRecoveryUrl: String? = null
    private var menuTarget: String? = null
    private var navEpoch = 0
    private var backPending = false
    // Token for one Back press: a late script callback or timer from an
    // earlier press (or from before destroy()) must not clear a later
    // press's pending flag, or pop the screen that replaced this one.
    private var backSequence = 0
    private var openSequence = 0
    // The document whose ready report anchored activity reporting: a delayed
    // activity/login report from the previous document must not move requests
    // or trigger a re-login on the page that replaced it. Cleared at every
    // page start; reports before the new document's ready still count.
    private var activityDocId: String? = null
    private var pendingOpenReady = false

    /** The one web view, made on first use: a host recreated around it gets the same view and page back. */
    fun create(background: UIColor): WKWebView = (view?.also {
        it.removeFromSuperview()
        // A recreated host may carry the other theme: the kept view must not keep the old
        // background behind the page (loading, overscroll) while the screen around it changed.
        it.backgroundColor = background
        it.scrollView.backgroundColor = background
    } ?: make(background)).also {
        // open() finished syncing cookies before any view existed: load now,
        // instead of leaving a blank view nothing will ever navigate.
        if (pendingOpenReady) {
            pendingOpenReady = false
            home(reload = true)
        }
    }

    private fun make(background: UIColor): WKWebView {
        val configuration = WKWebViewConfiguration().apply {
            userContentController.addScriptMessageHandler(delegate, BRIDGE_NAME)
            // Pinch zoom for ERP's tables, whatever its viewport tag says.
            ignoresViewportScaleLimits = true
        }
        return WKWebView(CGRectMake(0.0, 0.0, 0.0, 0.0), configuration).apply {
            opaque = false
            backgroundColor = background
            scrollView.backgroundColor = background
            // The screen already keeps clear of the bars, and has its own pull to refresh.
            scrollView.contentInsetAdjustmentBehavior = UIScrollViewContentInsetAdjustmentBehavior.UIScrollViewContentInsetAdjustmentNever
            scrollView.bounces = false
            // A long-press preview loads the link outside the navigation policy (and offers
            // share/open on it): ERP links are judged by allows() or not opened at all.
            allowsLinkPreview = false
            navigationDelegate = delegate
            UIDelegate = delegate
            addGestureRecognizer(UIPanGestureRecognizer(delegate, NSSelectorFromString("pulled:")).also { it.delegate = delegate })
            // Safari's Web Inspector, in debug builds only (iOS 16.4 and newer).
            if (kotlin.native.Platform.isDebugBinary && respondsToSelector(NSSelectorFromString("setInspectable:"))) inspectable = true
            view = this
            applyPreferences()
        }
    }

    override fun destroy() {
        startUrl?.let(IosCookiePort::syncFromWebView)
        // The old session must not be loadable again by a later home()/create()
        // on this controller; open() installs the next one.
        startUrl = null
        pendingOpenReady = false
        opening = false
        reopenArmedHome = false
        openSequence++
        navEpoch++
        backPending = false
        backSequence++
        trackingProgress = null
        restoring = null
        view?.apply {
            stopLoading()
            navigationDelegate = null
            UIDelegate = null
            // It holds its handler strongly.
            configuration.userContentController.removeScriptMessageHandlerForName(BRIDGE_NAME)
        }
        view = null
        navigation = null
        hasContent = false
        pageLoading = true
        requests = 0
        progress = 0
        reloading = false
        error = null
        menuRequest = null
        menuTarget = null
        sidebar = null
        canStepBack = false
        address = null
        blockedNotice = null
        blockedRecoveryUrl = null
        activityDocId = null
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

    /** Refuses a payment route: the notice shows and the student stays where they are. */
    private fun paymentBlocked(what: String) {
        Log.warn(ERP_LOG_SRC, "payment blocked", flow, mapOf("route" to what))
        error = ERP_PAYMENT_NOTICE
    }

    /** Refuses a write action while submit is disabled, with the write notice. */
    private fun writeBlocked(what: String) {
        Log.warn(ERP_LOG_SRC, "write blocked", flow, mapOf("route" to what))
        error = ERP_WRITE_NOTICE
    }

    /** The notice for a refused page/url: payment first, then write. */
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
        val start = NSURL.URLWithString(session.startUrl)
        if (start == null || !isErp(start) || isPaymentLikeErpUrl(session.startUrl) ||
            isWriteLikeErpUrl(session.startUrl)
        ) {
            cancelMenu()
            pendingOpenReady = false
            opening = false
            reopenArmedHome = false
            // The refused session installs nothing: the previous session's
            // start page must not stay loadable from the notice's Home button.
            startUrl = null
            openSequence++
            Log.warn(ERP_LOG_SRC, "refused start url", flow, mapOf("host" to start?.host.orEmpty()))
            pageLoading = false
            reloading = false
            error = "ERP couldn't be opened. Go back and try again."
            return
        }
        startUrl = session.startUrl
        // Signed in again: back to the page shown, not Home — never a payment
        // page. Armed now, not in the sync callback: when no view exists yet,
        // create() makes the Home load and the reopen must already be set.
        purgeBlockedPages()
        cancelMenu()
        reopen = page
        reopenArmedHome = true
        opening = true
        val sequence = ++openSequence
        IosCookiePort.syncToWebView {
            // A newer open() or a destroy() supersedes this sync's load.
            if (sequence != openSequence) return@syncToWebView
            opening = false
            if (view == null) {
                pendingOpenReady = true
                return@syncToWebView
            }
            home(reload = true)
        }
        // The sync's callback is dropped if a sign-out clear lands meanwhile;
        // the guard above must not then lock navigation for the screen's life.
        later(15_000) {
            if (sequence == openSequence && opening) {
                opening = false
                pageLoading = false
                reloading = false
                error = "ERP couldn't be opened. Go back and try again."
            }
        }
    }

    override fun home(reload: Boolean) {
        // The sync callback makes this load once the new session's cookies are
        // in; a Home tap before that would load ERP as the previous session.
        if (opening) return
        val web = view ?: return
        val start = startUrl
        if (start == null || NSURL.URLWithString(start)?.let(::isErp) != true || isPaymentLikeErpUrl(start)) {
            pageLoading = false
            reloading = false
            error = "ERP couldn't be opened. Go back and try again."
            return
        }
        cancelMenu()
        restoring = null
        // Only the Home load open()/reload() armed may reopen the page shown;
        // every other Home is the student asking for Home itself.
        if (reload && reopenArmedHome) reopenArmedHome = false else reopen = null
        val epoch = ++navEpoch
        // blockedNotice is not cleared here: a caller that just refused a
        // payment page sets it so it survives this load's start.
        error = null
        if (!reload) {
            val askedUrl = web.URL?.absoluteString
            web.ask(ErpScripts.HOME) { opened ->
                // A menu visit (epoch) or a full-document move (URL) in between
                // wins over this stale Home result.
                if (view != web || epoch != navEpoch || web.URL?.absoluteString != askedUrl) return@ask
                if (opened) visited("", "") else home(reload = true)
            }
            return
        }
        page = null
        startOver()
        web.load(start)
    }

    /**
     * Loads the document again. ERP shows its pages in place, so that is Home: the page shown
     * opens again once it is back, and the title stays meanwhile.
     */
    override fun reload() {
        if (opening) return
        val web = view ?: return
        cancelMenu()
        restoring = null
        navEpoch++
        error = null
        reloading = true
        purgeBlockedPages()
        reopen = page
        startOver()
        // Reloading re-sends the current request — a POST included. Only an ERP
        // page may be re-sent; anything else (a stopped departure, a payment
        // route, about:blank) goes Home instead of being requested again.
        val current = web.URL
        if (current == null || !isErp(current) || isPaymentLikeErpUrl(current.absoluteString.orEmpty())) {
            reopenArmedHome = true
            home(reload = true)
        } else {
            reopenArmedHome = false
            web.reload()
        }
    }

    private fun startOver() {
        history.clear()
        history += ErpPage("", "")
        sidebar = null
        stepBack()
    }

    private fun WKWebView.load(url: String) {
        NSURL.URLWithString(url)?.let { loadRequest(NSURLRequest(it)) }
    }

    /** Applies them to this page, and to the next ones before they first draw. */
    override fun applyPreferences() {
        val web = view ?: return
        val preferences = ErpScripts.preferences(dark, compact, desktop)
        web.customUserAgent = DESKTOP_USER_AGENT.takeIf { desktop }
        web.configuration.userContentController.apply {
            removeAllUserScripts()
            listOf(HANDLER, SAME_WINDOW, ErpScripts.BRIDGE, ErpScripts.ACTIVITY, ErpScripts.SCROLL, preferences).forEach {
                addUserScript(WKUserScript(it, WKUserScriptInjectionTime.WKUserScriptInjectionTimeAtDocumentStart, forMainFrameOnly = true))
            }
        }
        web.evaluateJavaScript(preferences, null)
    }

    private fun stepBack() {
        canStepBack = history.size >= 2 || previousDocument() != null
    }

    /**
     * The web view's previous document, when it is another ERP page. Earlier loads of the same
     * page (the start page loaded again, a reload) and the login page don't count: Home is the root.
     */
    private fun previousDocument(): WKBackForwardListItem? {
        val list = view?.backForwardList ?: return null
        val current = list.currentItem?.URL
        // Skip login, payment and off-ERP entries entirely: stepping back must
        // never land on any of them, even one recorded before the exclusion —
        // and an ineligible newest entry must not hide an eligible older one.
        // Same-path duplicates of the current ERP page don't count either; from
        // off ERP, the first ERP page back counts whatever its path.
        return list.backList.filterIsInstance<WKBackForwardListItem>().lastOrNull { item ->
            val url = item.URL
            isErp(url) && !isPaymentLikeErpUrl(url.absoluteString.orEmpty()) &&
                !isWriteLikeErpUrl(url.absoluteString.orEmpty()) && !isLogin(url) &&
                (current == null || !isErp(current) || url.path != current.path)
        }
    }

    override fun pages(done: (List<ErpPage>) -> Unit) {
        // Payment pages are never listed, from the cache or the page: the script excludes
        // them and this filter refuses them again if one slips through. The
        // cache may answer while open() syncs; the page itself may not be read.
        sidebar?.filter { erpMenuUrlAllowed(it.url) }?.filterNot(::isBlockedPage)?.filterNot { isErpDownloadMenuUrl(it.url) }?.takeIf { it.isNotEmpty() }?.let {
            sidebar = it
            return done(it)
        }
        if (opening) return done(emptyList())
        val web = view ?: return done(emptyList())
        // Off ERP there is no sidebar to read, and no script of ours runs there.
        if (web.URL?.let(::isErp) != true) return done(emptyList())
        val epoch = navEpoch
        val requestedUrl = web.URL?.absoluteString
        web.evaluateJavaScript(ErpScripts.PAGES) { result, _ ->
            // A result from a document the student has already left (an
            // ordinary link tap bumps no epoch) is not this page's sidebar.
            if (view != web || web.URL?.absoluteString != requestedUrl) return@evaluateJavaScript done(emptyList())
            val pages = (result as? List<*>).orEmpty().take(500).mapNotNull { item ->
                val link = item as? Map<*, *> ?: return@mapNotNull null
                // Bounded before judging: a planted huge url/title is cut to
                // the cap first, never scanned or stored whole.
                ErpPage(link.text("url").take(2049), link.text("title").take(200), link.text("section").take(200))
                    .takeIf { erpMenuUrlAllowed(it.url) && it.title.isNotEmpty() }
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
        if (opening) {
            // The sync's Home load will not open this page: say so instead of
            // swallowing the tap (the search sheet has already closed).
            showToast("ERP is signing in", "Please try opening that page again in a moment.")
            return
        }
        val web = view ?: return
        // An explicit open cancels a pending reopen, as on Android: a failed
        // or superseded open would otherwise leave it to yank the student
        // away on the next page that finishes.
        val pendingReopen = reopen
        reopen = null
        // A payment page is never opened, however it was asked for: search, a recent page
        // recorded before the exclusion, or reopening. The label is judged here too, and
        // the script refuses it by title and route again in the page. A write action is
        // refused the same way while submit is disabled, with the write notice.
        if (paymentLikeMenuUrl(url) || isBlockedErpTitle(title) ||
            writeLikeMenuUrl(url) || isWriteErpTitle(title)
        ) {
            cancelMenu()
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
            cancelMenu()
            return if (knownBlocked.any { blockedNoticeFor(it.title, it.url) == ERP_PAYMENT_NOTICE }) {
                paymentBlocked("openMenu")
            } else {
                writeBlocked("openMenu")
            }
        }
        // Bounded and ERP-relative (or ERP https) like every other menu url:
        // a stored recent must not hand the page an unbounded script string,
        // and a `javascript:`/`//evil` data-url is never a menu page.
        // A download menu item is not a page to open (search refuses it too).
        if (isErpDownloadMenuUrl(url)) {
            cancelMenu()
            return menuFailed()
        }
        if (!erpMenuUrlAllowed(url)) return menuFailed()
        if (web.URL?.let(::isErp) != true) return menuFailed()
        navEpoch++
        val request = "${++menuSequence}"
        menuRequest = request
        menuTarget = url
        web.evaluateJavaScript(ErpScripts.waitForMenu(url, request, title.take(200)), null)
        later(11_000) { if (view == web && menuRequest == request) menuFailed() }
    }

    /**
     * Drops a pending menu open: its in-page observer would otherwise click the target after
     * Home/reload, and its 11-second timer would error over the page the student chose instead.
     */
    private fun cancelMenu() {
        menuTarget = null
        if (menuRequest == null) return
        menuRequest = null
        cancelMenuObserver()
    }

    private fun cancelMenuObserver() {
        // ERP's document only, as on Android: off ERP there is no observer of
        // ours to cancel, and the snippet would invoke whatever function a
        // foreign page planted under that name.
        val web = view ?: return
        if (web.URL?.let(::isErp) != true) return
        web.evaluateJavaScript("window.__mateMenuObserver && window.__mateMenuObserver();", null)
    }

    private fun menuFailed() {
        // However the open failed, its in-page observer must not click later:
        // the 11-second timer can fire while a hung observer is still armed.
        cancelMenuObserver()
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
        // No step back is possible while cookies sync, but the arrow is the
        // only way out of the screen: unhandled closes it instead of
        // swallowing every tap until the sync (or its timeout) lands.
        if (opening) return done(false)
        val web = view ?: return done(false)
        // Stepping back is the student moving on, as on Android: a pending
        // reopen must not pull them forward again, and a pending menu wait
        // must not click its target over the page backed to.
        reopen = null
        cancelMenu()
        if (web.URL?.let(::isErp) != true) {
            val target = previousDocument()
            if (target != null) web.goToBackForwardListItem(target)
            return done(target != null)
        }
        // A second Back while the overlay check is in flight is swallowed, not
        // queued: two checks would pop two history entries for one press each
        // the student may not have meant as two steps.
        if (backPending) return done(true)
        backPending = true
        val epoch = navEpoch
        val askedUrl = web.URL?.absoluteString
        // Token, not just epoch: a late callback/timer from this press must
        // not clear a later press's flag, and destroy() bumps the token so a
        // timer left behind cannot pop whatever screen replaced this one.
        val sequence = ++backSequence
        var answered = false
        fun settle(handled: Boolean) {
            if (answered) return
            answered = true
            if (sequence == backSequence) backPending = false
            done(handled)
        }
        web.ask(ErpScripts.CLOSE_OVERLAY) { closed ->
            if (answered) return@ask
            // The student (or a redirect) moved on while the check ran: this
            // press is spent, it must not pop history over the new page.
            if (view != web || epoch != navEpoch || web.URL?.absoluteString != askedUrl) return@ask settle(true)
            // Back never lands on a payment page, even one recorded before the exclusion.
            purgeBlockedPages()
            settle(closed || previousPage(web))
        }
        // The arrow is the only way out of the screen, so a stuck page mustn't hold it.
        later(2_000) {
            if (answered || sequence != backSequence) return@later
            // Moved on meanwhile: spent, not a close. Only a press still on
            // the page it was asked on may fall through to closing the screen.
            settle(view != web || epoch != navEpoch || web.URL?.absoluteString != askedUrl)
        }
    }

    private fun previousPage(web: WKWebView): Boolean {
        if (history.size < 2) {
            web.goToBackForwardListItem(previousDocument() ?: return false)
            return true
        }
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
        return true
    }

    private fun visited(url: String, title: String) {
        // Any explicit tap elsewhere — a download, an over-long or off-ERP
        // menu url included — cancels a pending menu wait and a pending
        // reopen, so neither can yank the student to a page they have
        // already moved on from. This runs before the early returns below.
        if (menuTarget != null) {
            // A rebased recent lands on the enc-carrying data-url, not the
            // safe route asked for: that click is this wait succeeding.
            if (!erpMenuUrlsSamePage(url, menuTarget.orEmpty())) cancelMenuObserver()
            menuRequest = null
            menuTarget = null
        }
        if (reopen != null && !erpMenuUrlsSamePage(reopen?.url.orEmpty(), url)) reopen = null
        if (isErpDownloadMenuUrl(url)) return
        // Menu urls are ERP-relative ('' is Home). An absolute off-ERP,
        // protocol-relative, backslash/control-carrying or non-web url is not
        // a menu page and is never recorded, reopened or offered as a recent.
        if (url.isNotEmpty() && !erpMenuUrlAllowed(url)) return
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
                ERP_LOG_SRC,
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
        Log.info(ERP_LOG_SRC, "page", flow, mapOf("menu" to visit.title, "depth" to history.size.toString()))
    }

    private fun handle(name: String, args: List<*>) {
        // Bridge messages are a short name plus small args; anything larger
        // is not ours, and a huge title/url must not be scanned whole below.
        if (name.length > 64 || args.size > 2) return
        when (name) {
            "erpScroll" -> innerAtTop = args.getOrNull(0).isTrue()
            // The page refused a payment click, pay action or off-ERP form submit.
            "erpPaymentBlocked" -> paymentBlocked("click")
            // The page refused a write click, form submit or file chooser.
            "erpWriteBlocked" -> writeBlocked("click")
            "erpMenuChanged" -> visited(
                (args.getOrNull(0) as? String ?: "").take(2049),
                (args.getOrNull(1) as? String ?: "").take(500),
            )
            "erpMenuResult" -> if (args.getOrNull(0) == menuRequest) {
                if (args.getOrNull(1).isTrue()) {
                    menuRequest = null
                    menuTarget = null
                } else {
                    menuFailed()
                }
            }
            "erpActivity" -> activity(args.getOrNull(0) as? Map<*, *> ?: return)
        }
    }

    private fun activity(event: Map<*, *>) {
        val docId = event["id"] as? String ?: ""
        if (docId.isNotEmpty() && activityDocId != null && docId != activityDocId) return
        if (event["type"] == "ready" && docId.isNotEmpty()) activityDocId = docId
        when (event["type"]) {
            "activity" -> requests = event.number("active").coerceIn(0L, 999L).toInt()
            "ready" -> {
                // Ready carries that document's own active count: taking it
                // stops a delayed report leaving busy stuck above zero.
                requests = event.number("active").coerceIn(0L, 999L).toInt()
                // Reopen at ready or at finish, whichever proves signed-in
                // first: finish alone left it pending when the sidebar
                // rendered late, to yank the student on a later page.
                whenSignedIn {
                    onAuthenticated()
                    reopenPending()
                }
            }
            // A request inside the page landed on the login page: the session ran out while browsing.
            "login" -> {
                Log.info(ERP_LOG_SRC, "login page in request", flow)
                onLoginPage()
            }
            // Aggregate numbers only, never URLs, resource names or response bodies.
            "timing" -> Log.info(ERP_LOG_SRC, "resource timing", flow, listOf("duration", "resources", "transferBytes", "zeroTransfer").associateWith { event.number(it).toString() })
        }
    }

    /**
     * [then] only for the document the check was asked on: a move to the login
     * page (or anywhere else) in between must not be read as signed-in, and a
     * reopen armed for that document must not yank the student later ([stale]).
     */
    private fun whenSignedIn(stale: () -> Unit = {}, then: () -> Unit) {
        val web = view ?: return
        val askedUrl = web.URL
        web.ask(ErpScripts.AUTHENTICATED) { signedIn ->
            val bound = view == web && web.URL?.absoluteString == askedUrl?.absoluteString &&
                askedUrl?.let(::isErp) == true && askedUrl?.let(::isLogin) != true
            when {
                signedIn && bound -> then()
                !bound && view == web -> stale()
                else -> {}
            }
        }
    }

    /** Kotlin can't observe `estimatedProgress` (KVO needs an Objective-C override), so it is read while a page loads. */
    private fun trackProgress(web: WKWebView) {
        if (view != web || !pageLoading) {
            if (trackingProgress == web) trackingProgress = null
            return
        }
        trackingProgress = web
        progress = (web.estimatedProgress * 100).toInt().coerceIn(0, 100)
        later(100) { trackProgress(web) }
    }

    private fun loadEnded() {
        pageLoading = false
        reloading = false
    }

    private fun started(web: WKWebView, started: WKNavigation?) {
        navigation = started
        // A full-document navigation replaces the document a pending menu
        // wait was observing; its script is gone, so the native wait must go
        // too or its 11s timer fails over this new page. (A menu click that
        // navigates in place starts no document, and one that navigates
        // fully already reported via visited.)
        menuRequest = null
        menuTarget = null
        restoring = null
        activityDocId = null
        pageStart = nanoTime()
        pageLoading = true
        requests = 0
        progress = 0
        // A payment notice pending from a stopped departure shows over this ERP page.
        error = blockedNotice
        blockedNotice = null
        innerAtTop = true
        if (trackingProgress != web) trackProgress(web)
    }

    /** Reopens the interrupted page once signed-in is proved; never a payment page. */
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
                Log.info(ERP_LOG_SRC, "reopen page", flow, mapOf("menu" to target.title.take(200)))
                openMenu(target.url, target.title)
            }
        }
    }

    private fun finished(web: WKWebView) {
        if (stopOffErp(web)) return
        loadEnded()
        hasContent = true
        address = erpAddress(web.URL?.absoluteString)
        stepBack()
        val url = web.URL?.takeIf(::isErp) ?: return
        blockedRecoveryUrl = null
        IosCookiePort.syncFromWebView(url.absoluteString.orEmpty())
        if (isLogin(url)) {
            Log.info(ERP_LOG_SRC, "login page", flow, mapOf("route" to erpLogRoute(url.absoluteString.orEmpty())))
            return onLoginPage()
        }
        Log.info(ERP_LOG_SRC, "page loaded", flow, mapOf("route" to erpLogRoute(url.absoluteString.orEmpty()), "ms" to ((nanoTime() - pageStart) / 1_000_000).toString()))
        // The header's height is known only now.
        web.evaluateJavaScript(ErpScripts.preferences(dark, compact, desktop), null)
        whenSignedIn(stale = { reopen = null }) {
            onAuthenticated()
            reopenPending()
        }
    }

    /**
     * Stops a main-frame page that committed off ERP — a gateway POST or redirect chain that
     * slipped past the navigation-action policy (WebKit does not re-ask it for every redirect
     * hop). The load stops, the notice shows, and the student steps back to the ERP page they
     * were on (or Home): never an external hand-off, never a payment WebView. Returns true
     * when the page was stopped; the toolbar keeps showing the ERP address meanwhile.
     */
    private fun stopOffErp(web: WKWebView): Boolean {
        val url = web.URL?.absoluteString ?: return false
        if (!erpMainFramePageBlocked(url)) return false
        web.stopLoading()
        loadEnded()
        requests = 0
        progress = 0
        Log.warn(ERP_LOG_SRC, "payment blocked", flow, mapOf("route" to "page started off ERP", "host" to erpAddress(url)?.host.orEmpty()))
        val target = previousDocument()
        // A write-shaped ERP route keeps the write notice; payment and
        // off-ERP departures keep the payment one (payment first).
        val notice = if (isWriteLikeErpUrl(url) && !isPaymentLikeErpUrl(url)) {
            ERP_WRITE_NOTICE
        } else {
            ERP_PAYMENT_NOTICE
        }
        when {
            // Already recovered from this exact departure once without an ERP page
            // finishing since: stay stopped rather than bounce back and forth.
            blockedRecoveryUrl == url -> error = notice
            target != null -> {
                blockedRecoveryUrl = url
                web.goToBackForwardListItem(target)
                blockedNotice = notice
            }
            startUrl?.let { erpAddress(it)?.erp } == true -> {
                blockedRecoveryUrl = url
                // Recovery Home shows the notice there; a reopen armed for an
                // earlier load must not yank the student off it afterwards.
                reopenArmedHome = false
                home(reload = true)
                blockedNotice = notice
            }
            else -> error = notice
        }
        return true
    }

    private fun failed(failed: WKNavigation?, why: NSError) {
        // Another load took its place.
        if (failed != null && failed != navigation) return
        loadEnded()
        progress = 0
        requests = 0
        // Stopped by the app or turned into a download: the page before it is still there.
        if (why.domain == "WebKitErrorDomain" || (why.domain == NSURLErrorDomain && why.code == NSURLErrorCancelled)) return
        Log.warn(ERP_LOG_SRC, "load failed", flow, mapOf("domain" to why.domain.orEmpty(), "code" to why.code.toString()))
        val timedOut = why.domain == NSURLErrorDomain && why.code == NSURLErrorTimedOut
        val hostFailed = why.domain == NSURLErrorDomain && why.code in ERP_HOST_ERRORS
        error = erpLoadErrorMessage(timedOut = timedOut, online = hostFailed)
    }

    /**
     * True when the web view may load [action] itself. Everything leaving ERP goes
     * through the same policy Android uses ([erpNavigation]): only a tapped ordinary
     * https link opens in the browser (through the confined generic opener), a tapped
     * mail/phone link opens its app, and a pay link, a form POST or redirect off ERP,
     * a script navigation, an http link and every other scheme are stopped — never
     * handed off. WebKit has no redirect flag; a redirect is not a link activation,
     * so it arrives with no gesture and is stopped the same way.
     */
    private fun allows(action: WKNavigationAction): Boolean {
        val url = action.request.URL ?: return false
        val scheme = url.scheme?.lowercase()
        // No target frame: a new window, judged as the main frame.
        val main = action.targetFrame?.mainFrame ?: true
        // A userinfo-disguised host is never ERP, and a payment route is refused
        // on ERP's own host too — before the request is sent, not when its
        // response lands: a POST to a pay endpoint must never be made at all.
        if (url.user != null || url.password != null) {
            Log.warn(ERP_LOG_SRC, "blocked userinfo url", flow, mapOf("host" to url.host.orEmpty()))
            return false
        }
        if (isPaymentLikeErpUrl(url.absoluteString.orEmpty())) {
            if (main) paymentBlocked("pay link") else Log.warn(ERP_LOG_SRC, "payment blocked", flow, mapOf("route" to "frame link"))
            return false
        }
        // A write action is refused the same way while submit is disabled:
        // its route, and any form POST to ERP but the login form (read pages
        // load in place by XHR, which is not a navigation and never reaches
        // this policy) — before the request is sent, not when it lands.
        if (isErp(url) && (isWriteLikeErpUrl(url.absoluteString.orEmpty()) ||
                isBlockedErpFormPost(url.absoluteString.orEmpty(), action.request.HTTPMethod.orEmpty()))
        ) {
            if (main) writeBlocked("write link") else Log.warn(ERP_LOG_SRC, "write blocked", flow, mapOf("route" to "frame link"))
            return false
        }
        if (isErp(url)) return true
        // about:/blob: are not a blanket pass (Android blocks both as schemes): a main-frame
        // about:blank would blank ERP, and a foreign blob: would render another origin's page
        // in ERP's place. Only a subframe's about:, ERP's own blob:, and a main-frame blob:
        // download (judged again by the download gate) load here.
        if (scheme == "about" || scheme == "blob") {
            val allowed = erpInViewSchemeAllowed(url, main, action.shouldPerformDownload)
            if (!allowed) Log.warn(ERP_LOG_SRC, "blocked scheme", flow, mapOf("scheme" to scheme.orEmpty(), "main" to main.toString()))
            return allowed
        }
        val raw = url.absoluteString.orEmpty()
        return when (
            erpNavigation(
                url = raw,
                isMainFrame = main,
                hasGesture = action.navigationType == WKNavigationType.WKNavigationTypeLinkActivated,
                isRedirect = false,
                method = action.request.HTTPMethod.orEmpty(),
            )
        ) {
            ErpNavigation.LoadInWebView -> true
            ErpNavigation.OpenExternal -> {
                Log.info(ERP_LOG_SRC, "left ERP", flow, mapOf("host" to url.host.orEmpty(), "main" to main.toString()))
                val opened = if (scheme == "mailto" || scheme == "tel") {
                    // The generic opener is https-only; a tapped contact link the
                    // policy already strictly parsed goes to its app directly.
                    isSafeContactUrl(raw) && run {
                        // The result is async: claiming success here would
                        // swallow the no-app case (a tel: link on iPad, say)
                        // with no toast and nothing opened.
                        UIApplication.sharedApplication.openURL(url, emptyMap<Any?, Any>()) { opened ->
                            if (!opened) showToast("Can't open link", "No app on this phone opens it.", tone = ToastTone.Error)
                        }
                        true
                    }
                } else {
                    Platform.actions.openUrl(raw)
                }
                if (!opened) showToast("Can't open link", "No app on this phone opens it.", tone = ToastTone.Error)
                false
            }
            ErpNavigation.BlockPayment -> {
                Log.warn(ERP_LOG_SRC, "payment blocked", flow, mapOf("route" to "pay link"))
                error = ERP_PAYMENT_NOTICE
                false
            }
            ErpNavigation.BlockWrite -> {
                Log.warn(ERP_LOG_SRC, "write blocked", flow, mapOf("route" to "write link"))
                error = ERP_WRITE_NOTICE
                false
            }
            ErpNavigation.BlockOffErp -> {
                if (main) {
                    Log.warn(ERP_LOG_SRC, "payment blocked", flow, mapOf("route" to "off-ERP navigation", "host" to url.host.orEmpty()))
                    error = ERP_PAYMENT_NOTICE
                }
                false
            }
            ErpNavigation.BlockScheme -> {
                Log.warn(ERP_LOG_SRC, "blocked scheme", flow, mapOf("scheme" to scheme.orEmpty(), "main" to main.toString()))
                false
            }
        }
    }

    /**
     * Attachments, and what Android's web view can't show either: PDFs go to Docs, not over ERP.
     * Only the main frame's, or ERP's own: a cross-origin frame must not drop files into Docs
     * unasked. WebKit scopes the download's cookies and referer to its origin itself.
     */
    private fun downloads(answer: WKNavigationResponse): Boolean {
        if (!erpDownloadAllowed(answer.forMainFrame, answer.response.URL)) return false
        val http = answer.response as? NSHTTPURLResponse
        val attached = http?.valueForHTTPHeaderField("Content-Disposition")?.trim()?.startsWith("attachment", ignoreCase = true) == true
        // MIME types are case-insensitive and may carry parameters; a PDF in any spelling
        // goes to Docs, never rendered over ERP.
        val mime = answer.response.MIMEType?.substringBefore(';')?.trim()?.lowercase()
        return attached || !answer.canShowMIMEType || mime == "application/pdf" || mime == "application/x-pdf"
    }

    private fun checkStatus(answer: WKNavigationResponse) {
        val status = (answer.response as? NSHTTPURLResponse)?.statusCode ?: return
        if (status < 400) return
        Log.warn(ERP_LOG_SRC, "http error", flow, mapOf("route" to erpLogRoute(answer.response.URL?.absoluteString.orEmpty()), "status" to status.toString(), "main" to answer.forMainFrame.toString()))
        if (answer.forMainFrame) error = erpHttpErrorMessage(status.toInt())
    }

    private fun download(download: WKDownload) {
        ErpDownload.start(download, "erp", flow)
    }

    private fun pulling(pan: UIPanGestureRecognizer, web: WKWebView): Boolean {
        val down = pan.velocityInView(web).useContents { y > abs(x) }
        return down && web.scrollView.contentOffset.useContents { y <= 0.0 } && innerAtTop && !reloading
    }

    private inner class Delegate :
        NSObject(),
        WKNavigationDelegateProtocol,
        WKUIDelegateProtocol,
        WKScriptMessageHandlerProtocol,
        UIGestureRecognizerDelegateProtocol {
        private var pulling = false

        override fun userContentController(userContentController: WKUserContentController, didReceiveScriptMessage: WKScriptMessage) {
            val frame = didReceiveScriptMessage.frameInfo
            if (didReceiveScriptMessage.webView != view || !frame.mainFrame || !isErpFrame(frame)) return
            val (name, args) = (didReceiveScriptMessage.body as? List<*>)?.takeIf { it.size == 2 } ?: return
            handle(name as? String ?: return, args as? List<*> ?: return)
        }

        override fun webView(webView: WKWebView, decidePolicyForNavigationAction: WKNavigationAction, decisionHandler: (WKNavigationActionPolicy) -> Unit) = decisionHandler(
            when {
                // No gateway is ever reached from here, not even as a download: a payment-like
                // download from the main frame or ERP itself is refused with the notice,
                // before allows() could hand a tapped one to the browser. A cross-origin
                // frame's is refused silently by the download gate below.
                decidePolicyForNavigationAction.shouldPerformDownload &&
                    isPaymentLikeErpUrl(decidePolicyForNavigationAction.request.URL?.absoluteString.orEmpty()) &&
                    (decidePolicyForNavigationAction.sourceFrame.mainFrame ||
                        decidePolicyForNavigationAction.request.URL?.let(::isErp) == true) -> {
                    paymentBlocked("download")
                    WKNavigationActionPolicy.WKNavigationActionPolicyCancel
                }
                // A main-frame link out of ERP was already opened in the browser by allows().
                !allows(decidePolicyForNavigationAction) -> WKNavigationActionPolicy.WKNavigationActionPolicyCancel
                !decidePolicyForNavigationAction.shouldPerformDownload -> WKNavigationActionPolicy.WKNavigationActionPolicyAllow
                // The same gate as downloads(response): the initiating frame decides, so a
                // cross-origin frame can't drop a file into Docs through a download link
                // (target=_blank included) that the response path would have refused.
                erpDownloadAllowed(decidePolicyForNavigationAction.sourceFrame.mainFrame, decidePolicyForNavigationAction.request.URL) ->
                    WKNavigationActionPolicy.WKNavigationActionPolicyDownload
                else -> {
                    Log.warn(ERP_LOG_SRC, "blocked frame download", flow, mapOf("host" to decidePolicyForNavigationAction.request.URL?.host.orEmpty()))
                    WKNavigationActionPolicy.WKNavigationActionPolicyCancel
                }
            },
        )

        override fun webView(webView: WKWebView, decidePolicyForNavigationResponse: WKNavigationResponse, decisionHandler: (WKNavigationResponsePolicy) -> Unit) {
            val answer = decidePolicyForNavigationResponse
            val url = answer.response.URL
            // The response is where a redirect chain or gateway POST lands when WebKit did
            // not re-ask the action policy for the hop: a payment-like response is never
            // rendered or downloaded, and the main frame never renders off ERP. An ordinary
            // attachment off ERP still becomes a download, as on Android; a cross-origin
            // frame's payment response is refused silently.
            if (isPaymentLikeErpUrl(url?.absoluteString.orEmpty())) {
                if (answer.forMainFrame || url?.let(::isErp) == true) {
                    paymentBlocked("off-ERP response")
                } else {
                    Log.warn(ERP_LOG_SRC, "payment blocked", flow, mapOf("route" to "frame response", "host" to url?.host.orEmpty()))
                }
                return decisionHandler(WKNavigationResponsePolicy.WKNavigationResponsePolicyCancel)
            }
            // A write-shaped response (a redirect chain landing on the form)
            // is never rendered either, while submit is disabled.
            if (isWriteLikeErpUrl(url?.absoluteString.orEmpty())) {
                if (answer.forMainFrame || url?.let(::isErp) == true) {
                    writeBlocked("write response")
                } else {
                    Log.warn(ERP_LOG_SRC, "write blocked", flow, mapOf("route" to "frame response", "host" to url?.host.orEmpty()))
                }
                return decisionHandler(WKNavigationResponsePolicy.WKNavigationResponsePolicyCancel)
            }
            if (answer.forMainFrame && erpMainFramePageBlocked(url?.absoluteString.orEmpty()) && !downloads(answer)) {
                paymentBlocked("off-ERP response")
                return decisionHandler(WKNavigationResponsePolicy.WKNavigationResponsePolicyCancel)
            }
            val download = downloads(answer)
            // A download's error status is refused (with its own toast) at its
            // destination; it must not also banner the page behind it.
            if (!download) checkStatus(answer)
            decisionHandler(if (download) WKNavigationResponsePolicy.WKNavigationResponsePolicyDownload else WKNavigationResponsePolicy.WKNavigationResponsePolicyAllow)
        }

        override fun webView(webView: WKWebView, navigationAction: WKNavigationAction, didBecomeDownload: WKDownload) {
            if (webView == view) download(didBecomeDownload)
        }

        override fun webView(webView: WKWebView, navigationResponse: WKNavigationResponse, didBecomeDownload: WKDownload) {
            if (webView == view) download(didBecomeDownload)
        }

        @ObjCSignatureOverride
        override fun webView(webView: WKWebView, didStartProvisionalNavigation: WKNavigation?) = started(webView, didStartProvisionalNavigation)

        @ObjCSignatureOverride
        override fun webView(webView: WKWebView, didCommitNavigation: WKNavigation?) {
            if (stopOffErp(webView)) return
            hasContent = true
            address = erpAddress(webView.URL?.absoluteString)
            stepBack()
        }

        @ObjCSignatureOverride
        override fun webView(webView: WKWebView, didFinishNavigation: WKNavigation?) = finished(webView)

        @ObjCSignatureOverride
        override fun webView(webView: WKWebView, didFailProvisionalNavigation: WKNavigation?, withError: NSError) = failed(didFailProvisionalNavigation, withError)

        @ObjCSignatureOverride
        override fun webView(webView: WKWebView, didFailNavigation: WKNavigation?, withError: NSError) = failed(didFailNavigation, withError)

        override fun webViewWebContentProcessDidTerminate(webView: WKWebView) {
            if (webView != view) return
            Log.warn(ERP_LOG_SRC, "render process gone", flow)
            onLost(flow.orEmpty())
        }

        override fun webView(webView: WKWebView, createWebViewWithConfiguration: WKWebViewConfiguration, forNavigationAction: WKNavigationAction, windowFeatures: WKWindowFeatures): WKWebView? {
            if (webView != view) return null
            // Only ERP's own frames may open the one window: a cross-origin
            // frame's new-window navigation, judged as the main frame, would
            // otherwise replace ERP (or start its download) unasked.
            val source = forNavigationAction.sourceFrame
            if (!source.mainFrame && !isErpFrame(source)) {
                Log.warn(ERP_LOG_SRC, "blocked frame window", flow, mapOf("host" to forNavigationAction.request.URL?.host.orEmpty()))
                return null
            }
            // One window, judged by the same policy: a new-window pay link, gateway form or
            // script navigation is refused (or handed off) by allows(), never loaded here.
            if (allows(forNavigationAction)) webView.loadRequest(forNavigationAction.request)
            return null
        }

        // Only ERP's own frames may put a dialog over the app: a cross-origin frame's alert,
        // confirm or prompt is answered as cancelled at once, never shown as ERP's.
        override fun webView(webView: WKWebView, runJavaScriptAlertPanelWithMessage: String, initiatedByFrame: WKFrameInfo, completionHandler: () -> Unit) =
            if (isErpFrame(initiatedByFrame)) ask(runJavaScriptAlertPanelWithMessage, cancel = false) { completionHandler() } else completionHandler()

        override fun webView(webView: WKWebView, runJavaScriptConfirmPanelWithMessage: String, initiatedByFrame: WKFrameInfo, completionHandler: (Boolean) -> Unit) =
            if (isErpFrame(initiatedByFrame)) ask(runJavaScriptConfirmPanelWithMessage) { completionHandler(it != null) } else completionHandler(false)

        override fun webView(webView: WKWebView, runJavaScriptTextInputPanelWithPrompt: String, defaultText: String?, initiatedByFrame: WKFrameInfo, completionHandler: (String?) -> Unit) =
            if (isErpFrame(initiatedByFrame)) ask(runJavaScriptTextInputPanelWithPrompt, input = defaultText.orEmpty(), answer = completionHandler) else completionHandler(null)

        // No file panel while submit is disabled: choosing a file is an
        // upload's first step (ErpWriteGuard.kt), so the panel is answered
        // with no files and the write notice shows on ERP's page. A
        // cross-origin frame's panel is cancelled silently.
        override fun webView(
            webView: WKWebView,
            runOpenPanelWithParameters: WKOpenPanelParameters,
            initiatedByFrame: WKFrameInfo,
            completionHandler: (List<NSURL>?) -> Unit,
        ) {
            completionHandler(null)
            if (webView == view && isErpFrame(initiatedByFrame)) writeBlocked("file chooser")
        }

        // Taps and scrolls still reach the page.
        override fun gestureRecognizer(gestureRecognizer: UIGestureRecognizer, shouldRecognizeSimultaneouslyWithGestureRecognizer: UIGestureRecognizer): Boolean = true

        /**
         * Only a downward drag that starts at the very top pulls. A second finger (pinch zoom) or a
         * sideways drag (a wide table) is the page's.
         */
        @ObjCAction
        fun pulled(pan: UIPanGestureRecognizer) {
            val web = view ?: return
            if (pan.state == UIGestureRecognizerStateBegan) pulling = pulling(pan, web)
            if (!pulling) return
            val translation = pan.translationInView(web).useContents { x to y }
            val distance = (translation.second * UIScreen.mainScreen.scale).toFloat().coerceAtLeast(0f)
            val moving = pan.state == UIGestureRecognizerStateBegan || pan.state == UIGestureRecognizerStateChanged
            // A sideways drag (a wide table) is the page's, not a pull.
            if (moving && abs(translation.first) > 8.0 && abs(translation.first) > abs(translation.second)) {
                pulling = false
                return onPullEnd(0f)
            }
            if (moving && pan.numberOfTouches <= 1uL) return onPull(distance)
            pulling = false
            onPullEnd(if (pan.state == UIGestureRecognizerStateEnded) distance else 0f)
        }
    }
}

/**
 * A page's alert, confirm or prompt ([input]); [answer] gets null when cancelled, and is called
 * exactly once (WebKit stops the app if it is never called, and if it is called twice). A screen
 * that cannot present right now — none, off-window, mid-transition — answers as cancelled
 * instead of leaving the page (and the handler) hanging.
 */
private fun ask(message: String, cancel: Boolean = true, input: String? = null, answer: (String?) -> Unit) {
    var answered = false
    fun answerOnce(value: String?) {
        if (answered) return
        answered = true
        answer(value)
    }
    val top = topViewController()
    if (top == null || top.view.window == null || top.isBeingPresented || top.isBeingDismissed) return answerOnce(null)
    val alert = UIAlertController.alertControllerWithTitle(
        null,
        message.take(2000).dropLastWhile { it.isHighSurrogate() },
        UIAlertControllerStyleAlert,
    )
    input?.let { text ->
        alert.addTextFieldWithConfigurationHandler {
            it?.text = text.take(2000).dropLastWhile { ch -> ch.isHighSurrogate() }
        }
    }
    if (cancel) alert.addAction(UIAlertAction.actionWithTitle("Cancel", UIAlertActionStyleCancel) { answerOnce(null) })
    alert.addAction(UIAlertAction.actionWithTitle("OK", UIAlertActionStyleDefault) { answerOnce((alert.textFields?.firstOrNull() as? UITextField)?.text.orEmpty()) })
    top.presentViewController(alert, animated = true) {
        if (alert.presentingViewController == null) answerOnce(null)
    }
    if (alert.presentingViewController == null) answerOnce(null)
}

private fun WKWebView.ask(script: String, done: (Boolean) -> Unit) = evaluateJavaScript(script) { result, _ -> done(result.isTrue()) }

private fun later(ms: Long, block: () -> Unit) = dispatch_after(dispatch_time(DISPATCH_TIME_NOW, ms * NSEC_PER_MSEC.toLong()), dispatch_get_main_queue(), block)

/** NSURL.port is null when no port is written; an explicit non-default port is another origin, not ERP. */
private fun isErp(url: NSURL) =
    url.user == null && url.password == null &&
        "${url.scheme?.lowercase()}://${url.host?.lowercase()}" == ErpScripts.ORIGIN && url.port?.intValue in setOf(null, 443)

/**
 * A menu url is ERP-relative or an ERP https url, bounded like every other
 * menu url here. Anything else (`javascript:`, an off-ERP https link planted
 * in a data-url) is never listed, recorded or opened.
 */
internal fun erpMenuUrlAllowed(url: String): Boolean {
    if (url.isEmpty() || url.length > 2048) return false
    // Protocol-relative and backslash forms resolve off ERP in a browser
    // even though they carry no scheme to check.
    if (url.startsWith("//") || url.any { it == '\\' || it.code <= 0x20 || it.code == 0x7f }) return false
    val colon = url.indexOf(':')
    val scheme = if (colon > 0 && url.take(colon).none { it == '/' || it == '?' || it == '#' }) {
        url.take(colon).lowercase()
    } else {
        ""
    }
    if (scheme.isEmpty()) return true
    return scheme in setOf("http", "https") && NSURL.URLWithString(url)?.let(::isErp) == true
}

/**
 * True when a main-frame page that committed at [url] must be stopped: the
 * shared http(s) rule ([erpPageStartedBlocked]), plus every non-web scheme
 * a redirect chain could land on (`data:`, `about:blank`, `file:`) — the
 * shared rule returns false for those, so a committed `data:` page would
 * render over ERP with the ERP title still in the toolbar. ERP's own
 * `blob:` page is the one non-web page allowed in view.
 */
internal fun erpMainFramePageBlocked(url: String): Boolean {
    if (url.isEmpty()) return false
    if (erpPageStartedBlocked(url)) return true
    val scheme = url.substringBefore(':', "").lowercase()
    if (scheme == "http" || scheme == "https") return false
    if (scheme == "blob") {
        return NSURL.URLWithString(url.drop("blob:".length))?.let(::isErp) != true
    }
    return true
}

/**
 * Whether a download's final URL may be saved to Docs, judged again at its
 * destination because WebKit follows redirects the navigation policy is not
 * re-asked about: ERP itself, an ordinary safe https file, or a `blob:` the
 * initiation gate already judged. Plain http, a userinfo/IP/intranet host, a
 * non-443 port and every payment-like route are refused, as on Android.
 */
internal fun erpDownloadFinalAllowed(url: NSURL?): Boolean {
    val raw = url?.absoluteString.orEmpty()
    if (raw.isEmpty() || isPaymentLikeErpUrl(raw) || isPaymentLikeExternalUrl(raw)) return false
    if (url?.scheme?.lowercase() == "blob") return true
    return (url?.let(::isErp) == true) || isSafeExternalUrl(raw)
}

/** Whether [frame] is ERP's own (any frame of it). WKSecurityOrigin.port is 0 when the default port is used. */
private fun isErpFrame(frame: WKFrameInfo): Boolean =
    frame.securityOrigin.run { "${protocol.lowercase()}://${host.lowercase()}" } == ErpScripts.ORIGIN &&
        frame.securityOrigin.port.toInt() in setOf(0, 443)

/**
 * Whether an `about:`/`blob:` navigation may load in the web view: a subframe's `about:`
 * (ERP's blank frames), ERP's own `blob:` page, or a main-frame `blob:` download. A main-frame
 * `about:` or a foreign `blob:` page never replaces ERP.
 */
internal fun erpInViewSchemeAllowed(url: NSURL, mainFrame: Boolean, download: Boolean): Boolean =
    when (url.scheme?.lowercase()) {
        "about" -> !mainFrame
        "blob" -> (download && mainFrame) ||
            url.absoluteString?.drop("blob:".length)?.let { NSURL.URLWithString(it) }?.let(::isErp) == true
        else -> false
    }

/** Only the main frame's downloads, or ERP's own, reach Docs; a cross-origin frame's never do, and a payment-like one never does. */
internal fun erpDownloadAllowed(mainFrame: Boolean, url: NSURL?): Boolean =
    (mainFrame || url?.let(::isErp) == true) && !isPaymentLikeErpUrl(url?.absoluteString.orEmpty())

// Segment-exact, as Android/scripts judge it: a prefix match also claimed
// /erp/loginHistory-style pages, bouncing the student into a re-login.
private fun isLogin(url: NSURL): Boolean =
    url.path == "/erp/login" || url.path?.startsWith("/erp/login/") == true

private fun Any?.isTrue(): Boolean = (this as? NSNumber)?.boolValue == true

private fun Map<*, *>.text(key: String): String = this[key] as? String ?: ""

private val ERP_HOST_ERRORS = setOf(
    NSURLErrorCannotConnectToHost,
    NSURLErrorSecureConnectionFailed,
    NSURLErrorBadServerResponse,
)

private fun Map<*, *>.number(key: String): Long = (this[key] as? NSNumber)?.longLongValue ?: 0L
