package mitaoemate.features.erp

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/**
 * Payment is permanently out of the app: these pin the exclusion (mirroring Rust's
 * `EXCLUDED_MENU_LABELS`), the click/form refusal in the injected scripts, and the navigation
 * policy for a pay link, a gateway POST and a server redirect off ERP.
 */
class ErpPaymentGuardTest {
    @Test
    fun excludedMenuLabelsMatchHoweverThePortalPrintsThem() {
        for (title in listOf(
            "Online Payment",
            "Online Payment Hostel",
            "online payment",
            "ONLINE  PAYMENT",
            "online-payment.",
            "Online_Payment_Hostel",
            " Online Payment ",
        )) {
            assertTrue(isExcludedErpLabel(title), title)
            assertTrue(isBlockedErpTitle(title), title)
        }
        // Fees stay read-only and listed; only the payment pages are excluded.
        for (title in listOf("Fees Details", "Student Complete Detail", "Hostel", "Payment", "")) {
            assertFalse(isExcludedErpLabel(title), title)
        }
    }

    @Test
    fun payActionsAreBlockedTitlesToo() {
        for (title in listOf("Pay Now", "pay-now", "Make Payment", "Proceed to Pay", "Pay", "Payment", "Hostel Fee Payment")) {
            assertTrue(isBlockedErpTitle(title), title)
        }
        assertFalse(isBlockedErpTitle("Fees Details"))
    }

    @Test
    fun payActionVariantsWithExtraWordsAreBlockedToo() {
        // The exact-label set alone let these through: same route, words added.
        for (title in listOf(
            "Proceed to Pay Fees",
            "Pay Fees Now",
            "Pay Online Now",
            "Online Pay",
            "Fee Pay",
            "Pay Hostel Fees",
            "PayHostel",
            "PayNowPlease",
            "Payments",
        )) {
            assertTrue(isBlockedErpTitle(title), title)
        }
        // Information about pay is not a pay action.
        for (title in listOf("Payroll", "Fees Payable", "Payslip", "Fees Details")) {
            assertFalse(isBlockedErpTitle(title), title)
        }
    }

    @Test
    fun checkoutAndEpayNamesArePayActionsToo() {
        // The exact-label set let these through: same action, its other names.
        for (title in listOf(
            "Checkout",
            "Proceed to Checkout",
            "Fee Checkout",
            "CheckoutFees",
            "E-Pay",
            "epay fees",
            "QuickPay",
            "quickpay",
            "InstaPay",
            "Paying Fees",
            "Online Paying Fees",
        )) {
            assertTrue(isBlockedErpTitle(title), title)
        }
        // "Paying Guest" is hostel information, not the action.
        assertFalse(isBlockedErpTitle("Paying Guest"))
        assertFalse(isBlockedErpTitle("Fees Details"))
    }

    @Test
    fun flatConcatenatedPayLabelsAreBlockedToo() {
        // "PayFee"/"Fee Pay" were caught by the camel-case/word split; a label
        // printed flat has no boundary to split on and slipped through, as did
        // a checkout with a word glued in front of it.
        for (title in listOf(
            "payfee",
            "feepay",
            "feespay",
            "onlinepay",
            "hostelpay",
            "payhostel",
            "billpay",
            "paybill",
            "paylink",
            "gpay",
            "GPay Fees",
            "Fees GPay",
            "googlepay",
            "GooglePay",
            "feecheckout",
            "payfeenow",
        )) {
            assertTrue(isBlockedErpTitle(title), title)
        }
        for (title in listOf("Payroll", "Fees Payable", "Paying Guest", "Fees Details")) {
            assertFalse(isBlockedErpTitle(title), title)
        }
    }

    @Test
    fun onlyErpRelativeOrErpHttpsMenuUrlsAreOfferable() {
        // Android's browser refused these as menu pages while iOS's page list
        // judged only length and title, so search offered them there.
        for (url in listOf(
            "student/feesDetails",
            "/erp/content",
            "student/time:table",
            "student/feesDetails?next=a:b",
            "https://mitaoe.mastersofterp.in/erp/content",
            "HTTPS://MITAOE.MASTERSOFTERP.IN/erp/content",
            "https://mitaoe.mastersofterp.in:443/erp/content",
        )) {
            assertTrue(isSafeErpMenuUrl(url), url)
        }
        for (url in listOf(
            "",
            "javascript:alert(1)",
            "data:text/html,hi",
            "mailto:office@example.com",
            "//evil.example/fees",
            "\\\\evil.example\\fees",
            "student\\feesDetails",
            "student/fees Details",
            "https://evil.example/fees",
            "http://mitaoe.mastersofterp.in/erp/content",
            "https://mitaoe.mastersofterp.in:8443/erp/content",
            "https://anything@mitaoe.mastersofterp.in/erp/content",
            "a".repeat(2049),
        )) {
            assertFalse(isSafeErpMenuUrl(url), url)
        }
    }

    @Test
    fun aPaymentRouteBehindAnInnocentTitleIsBlocked() {
        // The common guard judged the title alone; Android had its own route
        // check while iOS/search/recents listed, opened and recorded this page.
        for (url in listOf(
            "student/onlinePayment",
            "/student/online-payment",
            "student/%70ayment",
            "//securepg.hdfcbank.com/session",
            "https://mitaoe.mastersofterp.in/erp/pay/fees",
            "student/phonepe",
            "student/paybill",
        )) {
            assertTrue(isPaymentLikeErpMenuUrl(url), url)
            assertTrue(isBlockedErpPage(ErpPage(url, "Fees Details", "Academic")), url)
        }
        for (url in listOf("", "student/feesDetails", "student/company/university", "student/fees-details")) {
            assertFalse(isPaymentLikeErpMenuUrl(url), url)
            assertFalse(isBlockedErpPage(ErpPage(url, "Fees Details", "Academic")), url)
        }
        // The query tail is segment-scanned, never substring-scanned: a tail
        // segment that is the payment route counts, an opaque ERP token that
        // merely contains a gateway name inside a longer segment does not.
        assertTrue(isPaymentLikeErpMenuUrl("student/feesDetails?next=/payonline"))
        assertTrue(isPaymentLikeErpMenuUrl("student/feesDetails?token=payment"))
        assertFalse(isPaymentLikeErpMenuUrl("student/feesDetails?token=xrazorpayx"))
    }

    @Test
    fun aUrlBlockedInOneSearchListIsBlockedInTheOther() {
        // Search offers menu pages and recents side by side; a payment URL in
        // one list must not be offered from the other under an innocent title.
        val menu = listOf(
            ErpPage("same", "Online Payment", "Academic"),
            ErpPage("route", "Fees Details", "Academic"),
            ErpPage("other", "Admit Card", "Examination"),
        )
        val recent = listOf(
            ErpPage("same", "Fees Details", "Academic"),
            ErpPage("student/onlinePayment", "Fees Details", "Academic"),
            ErpPage("other", "Admit Card", "Examination"),
        )
        assertEquals(setOf("same", "student/onlinePayment"), blockedErpPageUrls(menu, recent))
    }

    @Test
    fun aUrlListedUnderBothTitlesIsDroppedEntirely() {
        // The data-url is opaque: an innocent duplicate label cannot prove a
        // different page from the payment one carrying the same URL.
        val pages = listOf(
            ErpPage("same", "Fees Details", "Academic"),
            ErpPage("same", "Online Payment", "Academic"),
            ErpPage("other", "Admit Card", "Examination"),
        )
        assertEquals(listOf("other"), pages.withoutBlockedErpPages().map { it.url })
    }

    @Test
    fun searchAndRecentListsDropPaymentPages() {
        val pages = listOf(
            ErpPage("a", "Online Payment", "Academic"),
            ErpPage("b", "Fees Details", "Academic"),
            ErpPage("c", "online payment hostel", "Academic"),
            ErpPage("d", "Pay Now", ""),
            ErpPage("e", "Admit Card", "Examination"),
        )
        assertEquals(listOf("b", "e"), pages.withoutBlockedErpPages().map { it.url })
    }

    @Test
    fun scriptsExcludePaymentPagesAndRefusePaymentClicks() {
        // PAGES never lists them; ACTIVITY and waitForMenu refuse the click/open in the page
        // and report it so the notice shows, instead of reporting a menu visit.
        assertTrue(ErpScripts.PAGES.contains("'onlinepayment'"))
        assertTrue(ErpScripts.PAGES.contains("'onlinepaymenthostel'"))
        assertTrue(ErpScripts.ACTIVITY.contains("'onlinepayment'"))
        assertTrue(ErpScripts.ACTIVITY.contains("erpPaymentBlocked"))
        assertTrue(ErpScripts.ACTIVITY.contains("stopImmediatePropagation"))
        assertTrue(ErpScripts.ACTIVITY.contains("addEventListener('submit'"))
        // In-place ERP pages load by request, not navigation: a payment-like
        // fetch/XHR/beacon is refused in the page (WKWebView has no request
        // intercept to catch it natively), and form.submit() — which fires
        // no submit event — is judged by the same rule as the listener.
        assertTrue(ErpScripts.ACTIVITY.contains("matePayRequest"))
        assertTrue(ErpScripts.ACTIVITY.contains("navigator.sendBeacon"))
        assertTrue(ErpScripts.ACTIVITY.contains("HTMLFormElement.prototype.submit"))
        // The JS token/label copies mirror the native lists, checkout and the
        // gateway names included (phonepe/paybill had drifted out of the JS copy).
        for (script in listOf(ErpScripts.ACTIVITY, ErpScripts.PAGES)) {
            assertTrue(script.contains("'checkout'"), script.take(40))
            assertTrue(script.contains("'epay'"), script.take(40))
        }
        assertTrue(ErpScripts.ACTIVITY.contains("phonepe"))
        assertTrue(ErpScripts.ACTIVITY.contains("paybill"))
        val wait = ErpScripts.waitForMenu("some/url", "1")
        assertTrue(wait.contains("includes('payment')"))
        assertTrue(wait.contains("erpPaymentBlocked"))
        assertTrue(wait.contains("'checkout'"))
        assertTrue(wait.contains("phonepe"))
        // Every JS label copy carries the flat concatenated spellings too, and
        // PAGES/waitForMenu judge the route (data-url and href, tail included),
        // not the label alone: an innocent label on a payment endpoint was
        // listed by PAGES and clicked by waitForMenu's drifted route copy.
        for (script in listOf(ErpScripts.ACTIVITY, ErpScripts.PAGES, wait)) {
            assertTrue(script.contains("'payfee'"), script.take(40))
            assertTrue(script.contains("'onlinepay'"), script.take(40))
            assertTrue(script.contains("'gpay'"), script.take(40))
            assertTrue(script.contains("includes('checkout')"), script.take(40))
        }
        for (script in listOf(ErpScripts.PAGES, wait)) {
            assertTrue(script.contains("payRoute(link.getAttribute('href'))"), script.take(40))
            assertTrue(script.contains("parsed.search + parsed.hash"), script.take(40))
            assertTrue(script.contains("payonline|payfees|proceedtopay"), script.take(40))
        }
        assertTrue(ErpScripts.PAGES.contains("payRoute(link.getAttribute('data-url'))"))
        // The fee-office names and flat compounds live in every JS label copy
        // too, not only natively: a "Generate Challan" button once passed the
        // in-page click/submit checks and rendered its payment content in
        // place, with no navigation for native code to judge (W8 review).
        for (script in listOf(ErpScripts.ACTIVITY, ErpScripts.PAGES, wait)) {
            assertTrue(script.contains("'challan'"), script.take(40))
            assertTrue(script.contains("'echallan'"), script.take(40))
            assertTrue(script.contains("'remittance'"), script.take(40))
            assertTrue(script.contains("includes('netbanking')"), script.take(40))
            assertTrue(script.contains("'neft'"), script.take(40))
            assertTrue(script.contains("endsWith('pay')"), script.take(40))
            assertTrue(script.contains("endsWith('upi')"), script.take(40))
        }
        // A planted fake bridge claiming __mateBridge must not stop the real
        // one being installed over it.
        assertFalse(ErpScripts.BRIDGE.contains("__mateBridge) return"))
    }

    @Test
    fun feeOfficeAndFlatCompoundTitlesAreBlockedToo() {
        // Remittance/challan generation and net banking are how Indian ERPs
        // label the payment page; a flat compound with a word glued in front
        // ("pleasepaynow", "viapaytm") and a verb hidden by digits or an
        // acronym ("Pay123", "UPIPay") are the same route. The scripts mirror
        // this list (pinned above) — native alone left the in-page click open.
        for (title in listOf(
            "Generate Challan",
            "Fee Challan",
            "e-Challan",
            "Remittance",
            "Remit Fees",
            "Net Banking",
            "Internet Banking",
            "NEFT Transfer",
            "RTGS",
            "IMPS",
            "PleasePayNow",
            "pleasepaynow",
            "ViaPaytm",
            "viapaytm",
            "HostelFeePay",
            "PayViaUPI",
            "Pay123",
            "123Pay",
            "UPIPay",
            "Pay2Fee",
        )) {
            assertTrue(isBlockedErpTitle(title), title)
        }
        // Information, not an action: these stay listed and clickable.
        for (title in listOf("Payroll", "Fees Payable", "Paying Guest", "Display", "Company", "Fees Details")) {
            assertFalse(isBlockedErpTitle(title), title)
        }
    }

    @Test
    fun foldedAndGatewayNameTitlesAreBlockedToo() {
        // Full-width/accented spellings read as the pay action; filtering their
        // letters away left "py" and listed them. A payment method or gateway
        // named alone is the action with the verb left off.
        for (title in listOf(
            "Ｐａｙ Ｎｏｗ",
            "Páy Now",
            "UPI",
            "Paytm",
            "Paytm Now",
            "PhonePe",
            "Razorpay",
            "BillDesk",
        )) {
            assertTrue(isBlockedErpTitle(title), title)
        }
        for (title in listOf("Payroll", "Fees Payable", "Paying Guest", "Fees Details", "HDFC Bank")) {
            assertFalse(isBlockedErpTitle(title), title)
        }
    }

    @Test
    fun downloadMenuUrlsAreNotPages() {
        // PAGES never lists a download; recents/search must not offer one
        // either, including the slash-less spelling the native check missed.
        for (url in listOf("downloadPdf/1", "student/downloadPdf", "/erp/download", "student/Downloads")) {
            assertTrue(isErpDownloadMenuUrl(url), url)
        }
        for (url in listOf("student/feesDetails", "student/feesDetails?next=/download", "student/mydownloads")) {
            assertFalse(isErpDownloadMenuUrl(url), url)
        }
    }

    @Test
    fun scriptsJudgeAccessibleNamesAndDecodeEscapesSafely() {
        // The accessible name counts: aria-labelledby text and an icon img's
        // alt inside the button/link, in every JS copy.
        val wait = ErpScripts.waitForMenu("some/url", "1")
        for (script in listOf(ErpScripts.ACTIVITY, ErpScripts.PAGES, wait)) {
            assertTrue(script.contains("aria-labelledby"), script.take(40))
            assertTrue(script.contains("img[alt]"), script.take(40))
            assertTrue(script.contains("normalize('NFKD')"), script.take(40))
            assertTrue(script.contains("'upi'"), script.take(40))
            assertTrue(script.contains("'paytm'"), script.take(40))
            // Escape-by-escape decode: decodeURIComponent on the whole tail
            // threw on one malformed escape and left %2570ayment undecoded.
            assertFalse(script.contains("decodeURIComponent"), script.take(40))
        }
        // A ping POST, a dialog form, and a control named "action" shadowing
        // form.action are all judged by what they actually do.
        assertTrue(ErpScripts.ACTIVITY.contains("getAttribute('ping')"))
        assertTrue(ErpScripts.ACTIVITY.contains("'dialog'"))
        assertTrue(ErpScripts.ACTIVITY.contains("getAttribute('action')"))
        assertFalse(ErpScripts.ACTIVITY.contains("form.action"))
        // PAGES bounds what crosses the bridge, as native bounds it after.
        assertTrue(ErpScripts.PAGES.contains("url.length > 2048"))
    }

    @Test
    fun erpPagesLoadInTheWebViewWhateverTheMethod() {
        val erp = "https://mitaoe.mastersofterp.in/erp/content"
        assertEquals(ErpNavigation.LoadInWebView, erpNavigation(erp, isMainFrame = true, hasGesture = true, isRedirect = false, method = "GET"))
        // A form POST to ERP is a submit, stopped while submit is disabled
        // (ErpWriteGuardTest); the login form's POST still loads.
        assertEquals(ErpNavigation.BlockWrite, erpNavigation(erp, isMainFrame = true, hasGesture = true, isRedirect = false, method = "POST"))
        assertEquals(
            ErpNavigation.LoadInWebView,
            erpNavigation(
                "https://mitaoe.mastersofterp.in/erp/login",
                isMainFrame = true, hasGesture = true, isRedirect = false, method = "POST",
            ),
        )
        assertEquals(ErpNavigation.LoadInWebView, erpNavigation(erp, isMainFrame = false, hasGesture = false, isRedirect = true, method = "GET"))
        assertFalse(erpPageStartedBlocked(erp))
    }

    @Test
    fun aTappedPayLinkIsNeverHandedToTheBrowser() {
        for (url in listOf(
            "https://securepg.hdfcbank.com/payment",
            "https://pay.example/checkout?order=1",
            "https://gateway.example/pay/123",
            "https://example.com/online-payment",
        )) {
            assertTrue(isPaymentLikeErpUrl(url), url)
            assertEquals(
                ErpNavigation.BlockPayment,
                erpNavigation(url, isMainFrame = true, hasGesture = true, isRedirect = false, method = "GET"),
                url,
            )
        }
        // An ordinary external link the student tapped still goes to the browser, and words
        // that merely contain "pay" are not payment.
        for (url in listOf("https://www.mitaoe.ac.in/notices", "https://example.com/company/payroll-info")) {
            assertFalse(isPaymentLikeErpUrl(url), url)
            assertEquals(
                ErpNavigation.OpenExternal,
                erpNavigation(url, isMainFrame = true, hasGesture = true, isRedirect = false, method = "GET"),
                url,
            )
        }
    }

    @Test
    fun erpsOwnPaymentPageIsBlockedHoweverItIsReached() {
        // Same-origin does not make the payment page loadable: a tapped link, a
        // same-origin form POST landing there, and a percent-encoded spelling all stop.
        for (url in listOf(
            "https://mitaoe.mastersofterp.in/erp/payment",
            "https://mitaoe.mastersofterp.in/erp/online-payment",
            "https://mitaoe.mastersofterp.in/erp/%70ayment",
            "https://mitaoe.mastersofterp.in/erp/pay/fees",
            // The route in the query/fragment tail is the same page.
            "https://mitaoe.mastersofterp.in/erp/content?next=/payonline",
            "https://mitaoe.mastersofterp.in/erp/app#/checkout",
            "https://mitaoe.mastersofterp.in/erp/app#/paynow",
        )) {
            assertTrue(isPaymentLikeErpUrl(url), url)
            assertEquals(
                ErpNavigation.BlockPayment,
                erpNavigation(url, isMainFrame = true, hasGesture = true, isRedirect = false, method = "GET"),
                url,
            )
            assertTrue(erpPageStartedBlocked(url), url)
        }
        // A payment frame inside ERP is refused silently, like any off-ERP frame.
        assertEquals(
            ErpNavigation.BlockOffErp,
            erpNavigation(
                "https://mitaoe.mastersofterp.in/erp/payment",
                isMainFrame = false, hasGesture = false, isRedirect = false, method = "GET",
            ),
        )
        // Ordinary ERP pages still load, and a userinfo-disguised ERP URL does not.
        assertFalse(erpPageStartedBlocked("https://mitaoe.mastersofterp.in/erp/content"))
        // An opaque ERP token in the tail is segment-scanned only, not substring-scanned.
        assertFalse(isPaymentLikeErpUrl("https://mitaoe.mastersofterp.in/erp/fees-details?token=xrazorpayx"))
        assertEquals(
            ErpNavigation.BlockScheme,
            erpNavigation(
                "https://anything@mitaoe.mastersofterp.in/erp/content",
                isMainFrame = true, hasGesture = true, isRedirect = false, method = "GET",
            ),
        )
        assertTrue(erpPageStartedBlocked("https://anything@mitaoe.mastersofterp.in/erp/content"))
    }

    @Test
    fun shortGatewayNamesDoNotMatchInsideOrdinaryWords() {
        // "company/university" squashes to …com**payu**niversity; that is not PayU.
        assertFalse(isPaymentLikeErpUrl("https://example.com/company/university"))
        assertTrue(isPaymentLikeErpUrl("https://securepg.hdfcbank.com/session"))
        assertTrue(isPaymentLikeErpUrl("https://paytm.com/orders"))
        assertTrue(isPaymentLikeErpUrl("https://example.com/upi/collect"))
    }

    @Test
    fun sameOriginPayPathsTheOpenerRefusesAreRefusedInTheWebViewToo() {
        // One shared token list (isPaymentLikeHostAndPath): these loaded in the
        // WebView while the generic opener refused them, before unification.
        for (url in listOf(
            "https://mitaoe.mastersofterp.in/erp/feepay",
            "https://mitaoe.mastersofterp.in/erp/billpay",
            "https://mitaoe.mastersofterp.in/erp/paylink/123",
            "https://mitaoe.mastersofterp.in/erp/googlepay",
            "https://mitaoe.mastersofterp.in/erp/stripe",
            "https://mitaoe.mastersofterp.in/erp/%2570ayment",
            "https://mitaoe.mastersofterp.in/erp/freecharge",
            "https://mitaoe.mastersofterp.in/erp/sbiepay",
        )) {
            assertTrue(isPaymentLikeErpUrl(url), url)
            assertTrue(erpPageStartedBlocked(url), url)
        }
        assertFalse(isPaymentLikeErpUrl("https://mitaoe.mastersofterp.in/erp/fees-details"))
        assertFalse(isPaymentLikeErpUrl("https://example.com/company/university"))
    }

    @Test
    fun aGatewayPostOrServerRedirectOffErpIsStoppedNotHandedOff() {
        val gateway = "https://securepg.hdfcbank.com/payment"
        // Form POST to the gateway (Android asks about some, and the page-start stop below
        // catches the rest), a 302 chain landing off ERP, and a script sending the main
        // frame away: all stopped with the notice, none handed to the browser.
        assertEquals(ErpNavigation.BlockOffErp, erpNavigation(gateway, isMainFrame = true, hasGesture = true, isRedirect = false, method = "POST"))
        assertEquals(ErpNavigation.BlockOffErp, erpNavigation(gateway, isMainFrame = true, hasGesture = false, isRedirect = true, method = "GET"))
        assertEquals(ErpNavigation.BlockOffErp, erpNavigation("https://example.com/elsewhere", isMainFrame = true, hasGesture = false, isRedirect = false, method = "GET"))
        // The page-start backstop: any main-frame http(s) page that is not ERP stops there.
        assertTrue(erpPageStartedBlocked(gateway))
        assertTrue(erpPageStartedBlocked("http://mitaoe.mastersofterp.in/erp/content"))
        assertFalse(erpPageStartedBlocked("about:blank"))
    }

    @Test
    fun subframesAndUnsafeSchemesStayBlockedAndMailStillOpens() {
        assertEquals(
            ErpNavigation.BlockOffErp,
            erpNavigation("https://example.com/frame", isMainFrame = false, hasGesture = true, isRedirect = false, method = "GET"),
        )
        assertEquals(
            ErpNavigation.BlockScheme,
            erpNavigation("javascript:alert(1)", isMainFrame = true, hasGesture = true, isRedirect = false, method = "GET"),
        )
        assertEquals(
            ErpNavigation.OpenExternal,
            erpNavigation("mailto:office@example.com", isMainFrame = true, hasGesture = true, isRedirect = false, method = "GET"),
        )
        assertEquals(
            ErpNavigation.OpenExternal,
            erpNavigation("tel:+91-98765-43210", isMainFrame = true, hasGesture = true, isRedirect = false, method = "GET"),
        )
    }

    @Test
    fun externalHandOffIsHttpsOnlyAndNeverDisguised() {
        // http is refused, not downgraded; a userinfo-disguised or intranet host and a
        // script-triggered contact link never leave the app either.
        for (url in listOf(
            "http://example.com/notice",
            "https://mitaoe.mastersofterp.in@evil.example/notice",
            "https://127.0.0.1/notice",
            "file:///data/data/com.mitaoe.mate/files/settings.json",
            "content://com.mitaoe.mate.logs/logs/app.jsonl",
            "intent://example.com#Intent;scheme=https;end",
            "upi://pay?pa=someone@okbank",
        )) {
            assertEquals(
                ErpNavigation.BlockScheme,
                erpNavigation(url, isMainFrame = true, hasGesture = true, isRedirect = false, method = "GET"),
                url,
            )
        }
        assertEquals(
            ErpNavigation.BlockScheme,
            erpNavigation("mailto:office@example.com", isMainFrame = true, hasGesture = false, isRedirect = false, method = "GET"),
        )
        // A contact link is a tapped GET or it is nothing.
        assertEquals(
            ErpNavigation.BlockScheme,
            erpNavigation("mailto:office@example.com", isMainFrame = true, hasGesture = true, isRedirect = false, method = "POST"),
        )
    }

    @Test
    fun homoglyphTitlesAreBlockedToo() {
        // Look-alike spellings read as the pay action: Cyrillic/Greek letters,
        // mathematical/circled/small-cap forms, Latin Extended, a combining
        // mark and a zero-width joiner must not list what the scripts refuse.
        for (title in listOf(
            "P\u0430y Now", // Cyrillic а
            "\u041Enline Payment", // Cyrillic О
            "\u039Fnline Payment", // Greek Omicron
            "\uD835\uDC0F\uD835\uDC1A\uD835\uDC32 Now", // mathematical bold Pay
            "\u24DF\u24D0\u24E8 Now", // circled pay
            "\u1D18\u1D00\u028F Now", // small-cap pay
            "P\u0101y Now", // Latin Extended ā
            "\u1E56ay Now", // Ṗay
            "Pa\u0301y Now", // combining acute
            "P\u200Bay Now", // zero-width space inside the word
            "Pay\u00A0Now", // non-breaking space
            "P a y",
        )) {
            assertTrue(isBlockedErpTitle(title), title)
        }
        // The excluded menu item itself, full-width and homoglyph-spelled.
        for (title in listOf("\uFF2F\uFF4E\uFF4C\uFF49\uFF4E\uFF45 \uFF30\uFF41\uFF59\uFF4D\uFF45\uFF4E\uFF54", "\u041Enline Payment")) {
            assertTrue(isExcludedErpLabel(title), title)
            assertTrue(isBlockedErpTitle(title), title)
        }
    }

    @Test
    fun gatewayAndCompoundNamesAreBlockedToo() {
        // Gateways named alone or with a suffix, and the payable compound:
        // "Fees Payable" is an amount due, "FeesPayableNow" is the action.
        for (title in listOf(
            "CCAvenue",
            "CCAvenue Now",
            "Easebuzz",
            "Cashfree",
            "Juspay",
            "MPay",
            "PayU",
            "SBIePay",
            "FeesPayableNow",
            "Paytmmp",
        )) {
            assertTrue(isBlockedErpTitle(title), title)
        }
        for (title in listOf("FeesPayable", "BillPayable", "OnlinePayable", "Payable", "Fees Details")) {
            assertFalse(isBlockedErpTitle(title), title)
        }
        // Every JS label copy carries the wider gateway list too, so the page
        // and search refuse the same names (stripe/paypal/bharatpe included).
        val wait = ErpScripts.waitForMenu("some/url", "1")
        for (script in listOf(ErpScripts.ACTIVITY, ErpScripts.PAGES, wait)) {
            for (token in listOf("'ccavenue'", "'easebuzz'", "'cashfree'", "'juspay'", "'stripe'", "'paypal'", "'bharatpe'", "'mobikwik'")) {
                assertTrue(script.contains(token), "$token in ${script.take(40)}")
            }
        }
    }

    @Test
    fun encodedAndCompoundRoutesAreBlockedToo() {
        // Double-encoded and compound gateway routes, a checkout subdomain,
        // and the route in the query tail are the payment page however spelled.
        for (url in listOf(
            "student/%2570ayment",
            "student/paymentgateway",
            "student/makepayment",
            "https://checkout.example.com/session",
            "https://example.com/stripe",
            "https://example.com/paypal",
            "https://example.com/fees?next=/checkout",
            "https://mitaoe.mastersofterp.in/erp/app#/paytm",
        )) {
            assertTrue(isPaymentLikeErpMenuUrl(url) || isPaymentLikeErpUrl(url), url)
        }
        assertTrue(isBlockedErpPage(ErpPage("student/%2570ayment", "Fees Details", "Academic")))
        // Encoded/backslash download routes are downloads, not pages.
        for (url in listOf("%64ownloadPdf/1", "student%2fdownload", "student\\download", "%2564ownloadPdf/1")) {
            assertTrue(isErpDownloadMenuUrl(url), url)
        }
        // Menu URLs that resolve elsewhere in a browser are never offerable:
        // a tab inside the scheme, a trailing-dot ERP lookalike, userinfo.
        for (url in listOf(
            "java\tscript:alert(1)",
            " student/feesDetails",
            "https://mitaoe.mastersofterp.in./erp/content",
            "https://mitaoe.mastersofterp.in@evil.example/erp/content",
            "data:text/html;base64,PHNjcmlwdD5hbGVydCgxKTwvc2NyaXB0Pg==",
        )) {
            assertFalse(isSafeErpMenuUrl(url), url)
        }
    }
}
