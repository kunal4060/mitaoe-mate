package mitaoemate.features.erp

import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.async
import platform.Foundation.NSDate
import platform.Foundation.NSDefaultRunLoopMode
import platform.Foundation.NSRunLoop
import platform.Foundation.NSURL
import platform.Foundation.dateWithTimeIntervalSinceNow
import platform.Foundation.runMode
import platform.UIKit.UIColor
import mitaoemate.data.AppScope
import mitaoemate.platform.nanoTime

private const val PAGE = """
<html><head></head><body>
<div id="expandedSideBar"><div class="accordion-item"><h2 class="accordion-header">Academics</h2>
<a data-url="academics/marks">Marks</a><a data-url="academics/grades"> My  Grades </a></div></div>
<script>function home() {}</script>
</body></html>
"""

/** A real web view over a stand-in for ERP's page, at ERP's address but never loaded from it. */
class ErpIosBrowserTest {
    private var loginPages = 0
    private var signedIn = 0
    private var lost = 0
    private val browser = ErpIosBrowser({ loginPages++ }, { signedIn++ }, { lost++ })

    @AfterTest fun destroy() = browser.destroy()

    private fun until(what: String, done: () -> Boolean) {
        // WebKit can take long to start on a busy machine.
        val end = nanoTime() + 60_000_000_000
        while (!done()) {
            assertTrue(nanoTime() < end, "timed out: $what (progress ${browser.progress}, lost $lost, ${browser.error})")
            NSRunLoop.currentRunLoop.runMode(NSDefaultRunLoopMode, NSDate.dateWithTimeIntervalSinceNow(0.02))
        }
    }

    private fun show(path: String) {
        browser.create(UIColor.whiteColor).loadHTMLString(PAGE, NSURL.URLWithString(ErpScripts.ORIGIN + path))
        until("load") { !browser.pageLoading }
    }

    private fun back(): Boolean {
        var handled: Boolean? = null
        browser.back { handled = it }
        until("back") { handled != null }
        return handled == true
    }

    private fun ask(script: String): Any? {
        var answer: Pair<Any?, Unit>? = null
        browser.view!!.evaluateJavaScript(script) { result, _ -> answer = result to Unit }
        until("script") { answer != null }
        return answer?.first
    }

    @Test fun menuPagesOpenAndStepBack() {
        show("/erp/content")
        until("signed in") { signedIn > 0 }
        assertTrue(browser.hasContent)

        var pages: List<ErpPage>? = null
        browser.pages { pages = it }
        until("pages") { pages != null }
        assertEquals(listOf(ErpPage("academics/marks", "Marks", "Academics"), ErpPage("academics/grades", "My Grades", "Academics")), pages)

        browser.openMenu("academics/marks", "Marks")
        until("marks") { browser.page?.title == "Marks" }
        browser.openMenu("academics/grades", "My Grades")
        until("grades") { browser.page?.title == "My Grades" }
        assertTrue(browser.canStepBack)
        assertTrue(back())
        assertEquals("Marks", browser.page?.title)
        assertFalse(browser.canStepBack)
        assertFalse(back())
        assertEquals(0, loginPages)
    }

    @Test fun preferencesAreThereBeforeThePage() {
        browser.dark = true
        browser.desktop = true
        show("/erp/content")
        assertEquals("STYLE", ask("document.getElementById('dark-mode-style').tagName"))
        assertTrue("Macintosh" in ask("navigator.userAgent") as String)
        browser.dark = false
        browser.desktop = false
        browser.applyPreferences()
        assertNull(ask("document.getElementById('dark-mode-style')?.tagName"))
        assertFalse("Macintosh" in ask("navigator.userAgent") as String)
    }

    @Test fun onlyMainFrameOrErpDownloadsReachDocs() {
        fun url(value: String) = NSURL.URLWithString(value)
        // The main frame's own (a link out of ERP is opened in the browser before this gate).
        assertTrue(erpDownloadAllowed(mainFrame = true, url(ErpScripts.ORIGIN + "/erp/report.pdf")))
        assertTrue(erpDownloadAllowed(mainFrame = true, url("blob:" + ErpScripts.ORIGIN + "/9f2c")))
        // ERP's own from a frame, default port written or not.
        assertTrue(erpDownloadAllowed(mainFrame = false, url(ErpScripts.ORIGIN + "/erp/report.pdf")))
        assertTrue(erpDownloadAllowed(mainFrame = false, url(ErpScripts.ORIGIN + ":443/erp/report.pdf")))
        // A cross-origin frame's, whatever the scheme or port.
        assertFalse(erpDownloadAllowed(mainFrame = false, url("https://example.com/report.pdf")))
        assertFalse(erpDownloadAllowed(mainFrame = false, url("blob:https://example.com/9f2c")))
        assertFalse(erpDownloadAllowed(mainFrame = false, url(ErpScripts.ORIGIN + ":8443/report.pdf")))
        assertFalse(erpDownloadAllowed(mainFrame = false, null))
        // A payment-like download never reaches Docs, from the main frame, ERP or a frame.
        assertFalse(erpDownloadAllowed(mainFrame = true, url("https://securepg.hdfcbank.com/payment/receipt.pdf")))
        assertFalse(erpDownloadAllowed(mainFrame = true, url(ErpScripts.ORIGIN + "/erp/pay/receipt.pdf")))
        assertFalse(erpDownloadAllowed(mainFrame = false, url(ErpScripts.ORIGIN + "/erp/online-payment.pdf")))
        // Scheme and host case do not make ERP another origin.
        assertTrue(erpDownloadAllowed(mainFrame = false, url("HTTPS://MITAOE.MASTERSOFTERP.IN/erp/report.pdf")))
    }

    @Test fun aboutAndBlobNeverReplaceErp() {
        fun url(value: String) = NSURL.URLWithString(value)!!
        // A subframe's blank page is ERP's own furniture; the main frame's would blank ERP.
        assertTrue(erpInViewSchemeAllowed(url("about:blank"), mainFrame = false, download = false))
        assertFalse(erpInViewSchemeAllowed(url("about:blank"), mainFrame = true, download = false))
        // ERP's own blob page loads; a foreign blob page never renders in ERP's place.
        assertTrue(erpInViewSchemeAllowed(url("blob:" + ErpScripts.ORIGIN + "/9f2c"), mainFrame = true, download = false))
        assertTrue(erpInViewSchemeAllowed(url("blob:" + ErpScripts.ORIGIN + "/9f2c"), mainFrame = false, download = false))
        assertFalse(erpInViewSchemeAllowed(url("blob:https://example.com/9f2c"), mainFrame = true, download = false))
        assertFalse(erpInViewSchemeAllowed(url("blob:null/9f2c"), mainFrame = true, download = false))
        // A main-frame blob download still reaches the download gate; a frame's foreign one does not.
        assertTrue(erpInViewSchemeAllowed(url("blob:null/9f2c"), mainFrame = true, download = true))
        assertFalse(erpInViewSchemeAllowed(url("blob:https://example.com/9f2c"), mainFrame = false, download = true))
        assertFalse(erpInViewSchemeAllowed(url("data:text/html,hi"), mainFrame = true, download = true))
    }

    @Test fun onlyA200DownloadIsSaved() {
        // A blob download has no HTTP status; every other docs fetch requires a plain 200.
        assertTrue(erpDownloadStatusAllowed(null))
        assertTrue(erpDownloadStatusAllowed(200L))
        assertFalse(erpDownloadStatusAllowed(204L))
        assertFalse(erpDownloadStatusAllowed(301L))
        assertFalse(erpDownloadStatusAllowed(401L))
        assertFalse(erpDownloadStatusAllowed(403L))
        assertFalse(erpDownloadStatusAllowed(500L))
    }

    @Test fun onlyASafeFinalDownloadUrlIsSaved() {
        fun url(value: String) = NSURL.URLWithString(value)
        // ERP itself and an ordinary safe https file a redirect may land on.
        assertTrue(erpDownloadFinalAllowed(url(ErpScripts.ORIGIN + "/erp/report.pdf")))
        assertTrue(erpDownloadFinalAllowed(url(ErpScripts.ORIGIN + ":443/erp/report.pdf")))
        assertTrue(erpDownloadFinalAllowed(url("https://files.example.org/report.pdf")))
        // A blob the initiation gate already judged has no host to refuse.
        assertTrue(erpDownloadFinalAllowed(url("blob:" + ErpScripts.ORIGIN + "/9f2c")))
        // Redirect hops the navigation policy is not re-asked about: plain
        // http, userinfo disguise, IP/intranet hosts, non-443 ports, payment.
        assertFalse(erpDownloadFinalAllowed(url("http://files.example.org/report.pdf")))
        assertFalse(erpDownloadFinalAllowed(url("https://user@files.example.org/report.pdf")))
        assertFalse(erpDownloadFinalAllowed(url("https://" + ErpScripts.ORIGIN.substringAfter("://") + "@files.example.org/report.pdf")))
        assertFalse(erpDownloadFinalAllowed(url("https://127.0.0.1/report.pdf")))
        assertFalse(erpDownloadFinalAllowed(url("https://files.example.org:8443/report.pdf")))
        assertFalse(erpDownloadFinalAllowed(url("https://securepg.hdfcbank.com/payment/receipt.pdf")))
        assertFalse(erpDownloadFinalAllowed(url(ErpScripts.ORIGIN + "/erp/pay/receipt.pdf")))
        assertFalse(erpDownloadFinalAllowed(url("file:///tmp/report.pdf")))
        assertFalse(erpDownloadFinalAllowed(null))
    }

    @Test fun onlyErpMenuUrlsAreListedRecordedOrOpened() {
        // ERP-relative and ERP https (default port written or not) are menu pages.
        assertTrue(erpMenuUrlAllowed("academics/marks"))
        assertTrue(erpMenuUrlAllowed("/erp/content"))
        assertTrue(erpMenuUrlAllowed(ErpScripts.ORIGIN + "/erp/content"))
        assertTrue(erpMenuUrlAllowed(ErpScripts.ORIGIN + ":443/erp/content"))
        // Protocol-relative, backslash, control, non-web and off-ERP forms are not,
        // however innocent the label beside them.
        assertFalse(erpMenuUrlAllowed(""))
        assertFalse(erpMenuUrlAllowed("//example.com/marks"))
        assertFalse(erpMenuUrlAllowed("\\\\example.com/marks"))
        assertFalse(erpMenuUrlAllowed("academics/my marks"))
        assertFalse(erpMenuUrlAllowed("javascript:alert(1)"))
        assertFalse(erpMenuUrlAllowed("https://example.com/marks"))
        assertFalse(erpMenuUrlAllowed(ErpScripts.ORIGIN + ":8443/erp/content"))
        assertFalse(erpMenuUrlAllowed("a".repeat(2049)))
    }

    @Test fun aCommittedNonWebPageNeverReplacesErp() {
        assertFalse(erpMainFramePageBlocked(ErpScripts.ORIGIN + "/erp/content"))
        assertFalse(erpMainFramePageBlocked("blob:" + ErpScripts.ORIGIN + "/9f2c"))
        assertTrue(erpMainFramePageBlocked("https://example.com/"))
        assertTrue(erpMainFramePageBlocked(ErpScripts.ORIGIN + "/erp/pay"))
        assertTrue(erpMainFramePageBlocked("data:text/html,hi"))
        assertTrue(erpMainFramePageBlocked("about:blank"))
        assertTrue(erpMainFramePageBlocked("file:///tmp/page.html"))
        assertTrue(erpMainFramePageBlocked("blob:https://example.com/9f2c"))
        assertTrue(erpMainFramePageBlocked("blob:null/9f2c"))
        assertFalse(erpMainFramePageBlocked(""))
    }

    @Test fun aDownloadNameCannotSpoofItsToast() {
        assertEquals("report.pdf", erpDownloadName("report.pdf"))
        assertEquals("report.pdf", erpDownloadName("/tmp/report.pdf"))
        assertEquals("report.pdf", erpDownloadName("C:\\tmp\\report.pdf"))
        // Bidi/control characters never reach the toast or the Docs id.
        assertEquals("invoicefdp.exe", erpDownloadName("invoice\u202Efdp.exe"))
        assertEquals("report.pdf", erpDownloadName("report\n.pdf"))
        // C1 controls and bidi marks go too: Docs strips the C1s on disk, so
        // keeping them here made the toast name differ from the saved name.
        assertEquals("report.pdf", erpDownloadName("report\u0085.pdf"))
        assertEquals("invoicefdp.pdf", erpDownloadName("invoice\u061Cfdp.pdf"))
        assertEquals("report.pdf", erpDownloadName("\u200Ereport\u200F.pdf"))
        assertEquals("document", erpDownloadName("/"))
        assertEquals("document", erpDownloadName("  "))
        // The cap never splits a surrogate pair.
        val capped = erpDownloadName("a".repeat(119) + "\uD83D\uDE00.pdf")
        assertEquals(119, capped.length)
    }

    @Test fun disguisedMenuUrlsAndNonWebPagesStayRefused() {
        fun url(value: String) = NSURL.URLWithString(value)
        // Case does not make ERP another origin; userinfo, a trailing dot, a
        // leading space and non-web schemes are never menu pages.
        assertTrue(erpMenuUrlAllowed("HTTPS://MITAOE.MASTERSOFTERP.IN/erp/content"))
        assertFalse(erpMenuUrlAllowed("https://anything@mitaoe.mastersofterp.in/erp/content"))
        assertFalse(erpMenuUrlAllowed("https://mitaoe.mastersofterp.in./erp/content"))
        assertFalse(erpMenuUrlAllowed(" academics/marks"))
        assertFalse(erpMenuUrlAllowed("data:text/html,hi"))
        assertFalse(erpMenuUrlAllowed("blob:" + ErpScripts.ORIGIN + "/9f2c"))
        // A committed non-web page never replaces ERP, payment schemes included.
        for (page in listOf("javascript:alert(1)", "upi://pay?pa=someone@okbank", "mailto:office@example.com", "intent://example.com#Intent;scheme=https;end")) {
            assertTrue(erpMainFramePageBlocked(page), page)
        }
        // Redirect finals on loopback/trailing-dot hosts are not saved either.
        assertFalse(erpDownloadFinalAllowed(url("https://[::1]/report.pdf")))
        assertFalse(erpDownloadFinalAllowed(url("https://0.0.0.0/report.pdf")))
        assertFalse(erpDownloadFinalAllowed(url("https://files.example.org./report.pdf")))
        // A download name keeps no path and no bidi isolate.
        assertEquals("c.pdf", erpDownloadName("a/b\\c.pdf"))
        assertEquals("report.pdf", erpDownloadName("report\u2066.pdf"))
    }

    @Test fun loginPageIsReported() {
        show("/erp/login")
        // The login callback can land after pageLoading clears, as the
        // signed-in callback does in menuPagesOpenAndStepBack.
        until("login page") { loginPages > 0 }
        assertEquals(1, loginPages)
        assertEquals(0, signedIn)
    }

    @Test fun clearingTheCacheWaitsForWebKit() {
        val start = nanoTime()
        val clearing = AppScope.async(Dispatchers.IO) { WebKitCache.clear() }
        until("clear") { clearing.isCompleted }
        // Giving up takes 5 seconds.
        assertTrue(nanoTime() - start < 4_500_000_000)
    }
}
