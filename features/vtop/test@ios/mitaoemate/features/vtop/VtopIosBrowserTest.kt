package mitaoemate.features.vtop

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
class VtopIosBrowserTest {
    private var loginPages = 0
    private var signedIn = 0
    private var lost = 0
    private val browser = VtopIosBrowser({ loginPages++ }, { signedIn++ }, { lost++ })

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
        browser.create(UIColor.whiteColor).loadHTMLString(PAGE, NSURL.URLWithString(VtopScripts.ORIGIN + path))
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
        show("/vtop/content")
        until("signed in") { signedIn > 0 }
        assertTrue(browser.hasContent)

        var pages: List<VtopPage>? = null
        browser.pages { pages = it }
        until("pages") { pages != null }
        assertEquals(listOf(VtopPage("academics/marks", "Marks", "Academics"), VtopPage("academics/grades", "My Grades", "Academics")), pages)

        browser.openMenu("academics/marks")
        until("marks") { browser.page?.title == "Marks" }
        browser.openMenu("academics/grades")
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
        show("/vtop/content")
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
        assertTrue(vtopDownloadAllowed(mainFrame = true, url(VtopScripts.ORIGIN + "/vtop/report.pdf")))
        assertTrue(vtopDownloadAllowed(mainFrame = true, url("blob:" + VtopScripts.ORIGIN + "/9f2c")))
        // ERP's own from a frame, default port written or not.
        assertTrue(vtopDownloadAllowed(mainFrame = false, url(VtopScripts.ORIGIN + "/vtop/report.pdf")))
        assertTrue(vtopDownloadAllowed(mainFrame = false, url(VtopScripts.ORIGIN + ":443/vtop/report.pdf")))
        // A cross-origin frame's, whatever the scheme or port.
        assertFalse(vtopDownloadAllowed(mainFrame = false, url("https://example.com/report.pdf")))
        assertFalse(vtopDownloadAllowed(mainFrame = false, url("blob:https://example.com/9f2c")))
        assertFalse(vtopDownloadAllowed(mainFrame = false, url(VtopScripts.ORIGIN + ":8443/report.pdf")))
        assertFalse(vtopDownloadAllowed(mainFrame = false, null))
        // A payment-like download never reaches Docs, from the main frame, ERP or a frame.
        assertFalse(vtopDownloadAllowed(mainFrame = true, url("https://securepg.hdfcbank.com/payment/receipt.pdf")))
        assertFalse(vtopDownloadAllowed(mainFrame = true, url(VtopScripts.ORIGIN + "/vtop/pay/receipt.pdf")))
        assertFalse(vtopDownloadAllowed(mainFrame = false, url(VtopScripts.ORIGIN + "/vtop/online-payment.pdf")))
        // Scheme and host case do not make ERP another origin.
        assertTrue(vtopDownloadAllowed(mainFrame = false, url("HTTPS://MITAOE.MASTERSOFTERP.IN/vtop/report.pdf")))
    }

    @Test fun aboutAndBlobNeverReplaceErp() {
        fun url(value: String) = NSURL.URLWithString(value)!!
        // A subframe's blank page is ERP's own furniture; the main frame's would blank ERP.
        assertTrue(vtopInViewSchemeAllowed(url("about:blank"), mainFrame = false, download = false))
        assertFalse(vtopInViewSchemeAllowed(url("about:blank"), mainFrame = true, download = false))
        // ERP's own blob page loads; a foreign blob page never renders in ERP's place.
        assertTrue(vtopInViewSchemeAllowed(url("blob:" + VtopScripts.ORIGIN + "/9f2c"), mainFrame = true, download = false))
        assertTrue(vtopInViewSchemeAllowed(url("blob:" + VtopScripts.ORIGIN + "/9f2c"), mainFrame = false, download = false))
        assertFalse(vtopInViewSchemeAllowed(url("blob:https://example.com/9f2c"), mainFrame = true, download = false))
        assertFalse(vtopInViewSchemeAllowed(url("blob:null/9f2c"), mainFrame = true, download = false))
        // A main-frame blob download still reaches the download gate; a frame's foreign one does not.
        assertTrue(vtopInViewSchemeAllowed(url("blob:null/9f2c"), mainFrame = true, download = true))
        assertFalse(vtopInViewSchemeAllowed(url("blob:https://example.com/9f2c"), mainFrame = false, download = true))
        assertFalse(vtopInViewSchemeAllowed(url("data:text/html,hi"), mainFrame = true, download = true))
    }

    @Test fun onlyA200DownloadIsSaved() {
        // A blob download has no HTTP status; every other docs fetch requires a plain 200.
        assertTrue(vtopDownloadStatusAllowed(null))
        assertTrue(vtopDownloadStatusAllowed(200L))
        assertFalse(vtopDownloadStatusAllowed(204L))
        assertFalse(vtopDownloadStatusAllowed(301L))
        assertFalse(vtopDownloadStatusAllowed(401L))
        assertFalse(vtopDownloadStatusAllowed(403L))
        assertFalse(vtopDownloadStatusAllowed(500L))
    }

    @Test fun onlyASafeFinalDownloadUrlIsSaved() {
        fun url(value: String) = NSURL.URLWithString(value)
        // ERP itself and an ordinary safe https file a redirect may land on.
        assertTrue(vtopDownloadFinalAllowed(url(VtopScripts.ORIGIN + "/vtop/report.pdf")))
        assertTrue(vtopDownloadFinalAllowed(url(VtopScripts.ORIGIN + ":443/vtop/report.pdf")))
        assertTrue(vtopDownloadFinalAllowed(url("https://files.example.org/report.pdf")))
        // A blob the initiation gate already judged has no host to refuse.
        assertTrue(vtopDownloadFinalAllowed(url("blob:" + VtopScripts.ORIGIN + "/9f2c")))
        // Redirect hops the navigation policy is not re-asked about: plain
        // http, userinfo disguise, IP/intranet hosts, non-443 ports, payment.
        assertFalse(vtopDownloadFinalAllowed(url("http://files.example.org/report.pdf")))
        assertFalse(vtopDownloadFinalAllowed(url("https://user@files.example.org/report.pdf")))
        assertFalse(vtopDownloadFinalAllowed(url("https://" + VtopScripts.ORIGIN.substringAfter("://") + "@files.example.org/report.pdf")))
        assertFalse(vtopDownloadFinalAllowed(url("https://127.0.0.1/report.pdf")))
        assertFalse(vtopDownloadFinalAllowed(url("https://files.example.org:8443/report.pdf")))
        assertFalse(vtopDownloadFinalAllowed(url("https://securepg.hdfcbank.com/payment/receipt.pdf")))
        assertFalse(vtopDownloadFinalAllowed(url(VtopScripts.ORIGIN + "/vtop/pay/receipt.pdf")))
        assertFalse(vtopDownloadFinalAllowed(url("file:///tmp/report.pdf")))
        assertFalse(vtopDownloadFinalAllowed(null))
    }

    @Test fun onlyErpMenuUrlsAreListedRecordedOrOpened() {
        // ERP-relative and ERP https (default port written or not) are menu pages.
        assertTrue(vtopMenuUrlAllowed("academics/marks"))
        assertTrue(vtopMenuUrlAllowed("/vtop/content"))
        assertTrue(vtopMenuUrlAllowed(VtopScripts.ORIGIN + "/vtop/content"))
        assertTrue(vtopMenuUrlAllowed(VtopScripts.ORIGIN + ":443/vtop/content"))
        // Protocol-relative, backslash, control, non-web and off-ERP forms are not,
        // however innocent the label beside them.
        assertFalse(vtopMenuUrlAllowed(""))
        assertFalse(vtopMenuUrlAllowed("//example.com/marks"))
        assertFalse(vtopMenuUrlAllowed("\\\\example.com/marks"))
        assertFalse(vtopMenuUrlAllowed("academics/my marks"))
        assertFalse(vtopMenuUrlAllowed("javascript:alert(1)"))
        assertFalse(vtopMenuUrlAllowed("https://example.com/marks"))
        assertFalse(vtopMenuUrlAllowed(VtopScripts.ORIGIN + ":8443/vtop/content"))
        assertFalse(vtopMenuUrlAllowed("a".repeat(2049)))
    }

    @Test fun aCommittedNonWebPageNeverReplacesErp() {
        assertFalse(vtopMainFramePageBlocked(VtopScripts.ORIGIN + "/vtop/content"))
        assertFalse(vtopMainFramePageBlocked("blob:" + VtopScripts.ORIGIN + "/9f2c"))
        assertTrue(vtopMainFramePageBlocked("https://example.com/"))
        assertTrue(vtopMainFramePageBlocked(VtopScripts.ORIGIN + "/vtop/pay"))
        assertTrue(vtopMainFramePageBlocked("data:text/html,hi"))
        assertTrue(vtopMainFramePageBlocked("about:blank"))
        assertTrue(vtopMainFramePageBlocked("file:///tmp/page.html"))
        assertTrue(vtopMainFramePageBlocked("blob:https://example.com/9f2c"))
        assertTrue(vtopMainFramePageBlocked("blob:null/9f2c"))
        assertFalse(vtopMainFramePageBlocked(""))
    }

    @Test fun aDownloadNameCannotSpoofItsToast() {
        assertEquals("report.pdf", vtopDownloadName("report.pdf"))
        assertEquals("report.pdf", vtopDownloadName("/tmp/report.pdf"))
        assertEquals("report.pdf", vtopDownloadName("C:\\tmp\\report.pdf"))
        // Bidi/control characters never reach the toast or the Docs id.
        assertEquals("invoicefdp.exe", vtopDownloadName("invoice\u202Efdp.exe"))
        assertEquals("report.pdf", vtopDownloadName("report\n.pdf"))
        // C1 controls and bidi marks go too: Docs strips the C1s on disk, so
        // keeping them here made the toast name differ from the saved name.
        assertEquals("report.pdf", vtopDownloadName("report\u0085.pdf"))
        assertEquals("invoicefdp.pdf", vtopDownloadName("invoice\u061Cfdp.pdf"))
        assertEquals("report.pdf", vtopDownloadName("\u200Ereport\u200F.pdf"))
        assertEquals("document", vtopDownloadName("/"))
        assertEquals("document", vtopDownloadName("  "))
        // The cap never splits a surrogate pair.
        val capped = vtopDownloadName("a".repeat(119) + "\uD83D\uDE00.pdf")
        assertEquals(119, capped.length)
    }

    @Test fun disguisedMenuUrlsAndNonWebPagesStayRefused() {
        fun url(value: String) = NSURL.URLWithString(value)
        // Case does not make ERP another origin; userinfo, a trailing dot, a
        // leading space and non-web schemes are never menu pages.
        assertTrue(vtopMenuUrlAllowed("HTTPS://MITAOE.MASTERSOFTERP.IN/vtop/content"))
        assertFalse(vtopMenuUrlAllowed("https://anything@mitaoe.mastersofterp.in/vtop/content"))
        assertFalse(vtopMenuUrlAllowed("https://mitaoe.mastersofterp.in./vtop/content"))
        assertFalse(vtopMenuUrlAllowed(" academics/marks"))
        assertFalse(vtopMenuUrlAllowed("data:text/html,hi"))
        assertFalse(vtopMenuUrlAllowed("blob:" + VtopScripts.ORIGIN + "/9f2c"))
        // A committed non-web page never replaces ERP, payment schemes included.
        for (page in listOf("javascript:alert(1)", "upi://pay?pa=someone@okbank", "mailto:office@example.com", "intent://example.com#Intent;scheme=https;end")) {
            assertTrue(vtopMainFramePageBlocked(page), page)
        }
        // Redirect finals on loopback/trailing-dot hosts are not saved either.
        assertFalse(vtopDownloadFinalAllowed(url("https://[::1]/report.pdf")))
        assertFalse(vtopDownloadFinalAllowed(url("https://0.0.0.0/report.pdf")))
        assertFalse(vtopDownloadFinalAllowed(url("https://files.example.org./report.pdf")))
        // A download name keeps no path and no bidi isolate.
        assertEquals("c.pdf", vtopDownloadName("a/b\\c.pdf"))
        assertEquals("report.pdf", vtopDownloadName("report\u2066.pdf"))
    }

    @Test fun loginPageIsReported() {
        show("/vtop/login")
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
