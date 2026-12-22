package mitaoemate.features.vtop

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/**
 * Payment is permanently out of the app: these pin the exclusion (mirroring Rust's
 * `EXCLUDED_MENU_LABELS`), the click/form refusal in the injected scripts, and the navigation
 * policy for a pay link, a gateway POST and a server redirect off ERP.
 */
class VtopPaymentGuardTest {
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
            assertTrue(isExcludedVtopLabel(title), title)
            assertTrue(isBlockedVtopTitle(title), title)
        }
        // Fees stay read-only and listed; only the payment pages are excluded.
        for (title in listOf("Fees Details", "Student Complete Detail", "Hostel", "Payment", "")) {
            assertFalse(isExcludedVtopLabel(title), title)
        }
    }

    @Test
    fun payActionsAreBlockedTitlesToo() {
        for (title in listOf("Pay Now", "pay-now", "Make Payment", "Proceed to Pay", "Pay", "Payment", "Hostel Fee Payment")) {
            assertTrue(isBlockedVtopTitle(title), title)
        }
        assertFalse(isBlockedVtopTitle("Fees Details"))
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
            assertTrue(isBlockedVtopTitle(title), title)
        }
        // Information about pay is not a pay action.
        for (title in listOf("Payroll", "Fees Payable", "Payslip", "Fees Details")) {
            assertFalse(isBlockedVtopTitle(title), title)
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
            assertTrue(isBlockedVtopTitle(title), title)
        }
        // "Paying Guest" is hostel information, not the action.
        assertFalse(isBlockedVtopTitle("Paying Guest"))
        assertFalse(isBlockedVtopTitle("Fees Details"))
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
            assertTrue(isBlockedVtopTitle(title), title)
        }
        for (title in listOf("Payroll", "Fees Payable", "Paying Guest", "Fees Details")) {
            assertFalse(isBlockedVtopTitle(title), title)
        }
    }

    @Test
    fun onlyErpRelativeOrErpHttpsMenuUrlsAreOfferable() {
        // Android's browser refused these as menu pages while iOS's page list
        // judged only length and title, so search offered them there.
        for (url in listOf(
            "student/feesDetails",
            "/vtop/content",
            "student/time:table",
            "student/feesDetails?next=a:b",
            "https://mitaoe.mastersofterp.in/vtop/content",
            "HTTPS://MITAOE.MASTERSOFTERP.IN/vtop/content",
            "https://mitaoe.mastersofterp.in:443/vtop/content",
        )) {
            assertTrue(isSafeVtopMenuUrl(url), url)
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
            "http://mitaoe.mastersofterp.in/vtop/content",
            "https://mitaoe.mastersofterp.in:8443/vtop/content",
            "https://anything@mitaoe.mastersofterp.in/vtop/content",
            "a".repeat(2049),
        )) {
            assertFalse(isSafeVtopMenuUrl(url), url)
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
            "https://mitaoe.mastersofterp.in/vtop/pay/fees",
            "student/phonepe",
            "student/paybill",
        )) {
            assertTrue(isPaymentLikeVtopMenuUrl(url), url)
            assertTrue(isBlockedVtopPage(VtopPage(url, "Fees Details", "Academic")), url)
        }
        for (url in listOf("", "student/feesDetails", "student/company/university", "student/fees-details")) {
            assertFalse(isPaymentLikeVtopMenuUrl(url), url)
            assertFalse(isBlockedVtopPage(VtopPage(url, "Fees Details", "Academic")), url)
        }
        // The query tail is segment-scanned, never substring-scanned: a tail
        // segment that is the payment route counts, an opaque ERP token that
        // merely contains a gateway name inside a longer segment does not.
        assertTrue(isPaymentLikeVtopMenuUrl("student/feesDetails?next=/payonline"))
        assertTrue(isPaymentLikeVtopMenuUrl("student/feesDetails?token=payment"))
        assertFalse(isPaymentLikeVtopMenuUrl("student/feesDetails?token=xrazorpayx"))
    }

    @Test
    fun aUrlBlockedInOneSearchListIsBlockedInTheOther() {
        // Search offers menu pages and recents side by side; a payment URL in
        // one list must not be offered from the other under an innocent title.
        val menu = listOf(
            VtopPage("same", "Online Payment", "Academic"),
            VtopPage("route", "Fees Details", "Academic"),
            VtopPage("other", "Admit Card", "Examination"),
        )
        val recent = listOf(
            VtopPage("same", "Fees Details", "Academic"),
            VtopPage("student/onlinePayment", "Fees Details", "Academic"),
            VtopPage("other", "Admit Card", "Examination"),
        )
        assertEquals(setOf("same", "student/onlinePayment"), blockedVtopPageUrls(menu, recent))
    }

    @Test
    fun aUrlListedUnderBothTitlesIsDroppedEntirely() {
        // The data-url is opaque: an innocent duplicate label cannot prove a
        // different page from the payment one carrying the same URL.
        val pages = listOf(
            VtopPage("same", "Fees Details", "Academic"),
            VtopPage("same", "Online Payment", "Academic"),
            VtopPage("other", "Admit Card", "Examination"),
        )
        assertEquals(listOf("other"), pages.withoutBlockedVtopPages().map { it.url })
    }

    @Test
    fun searchAndRecentListsDropPaymentPages() {
        val pages = listOf(
            VtopPage("a", "Online Payment", "Academic"),
            VtopPage("b", "Fees Details", "Academic"),
            VtopPage("c", "online payment hostel", "Academic"),
            VtopPage("d", "Pay Now", ""),
            VtopPage("e", "Admit Card", "Examination"),
        )
        assertEquals(listOf("b", "e"), pages.withoutBlockedVtopPages().map { it.url })
    }

    @Test
    fun scriptsExcludePaymentPagesAndRefusePaymentClicks() {
        // PAGES never lists them; ACTIVITY and waitForMenu refuse the click/open in the page
        // and report it so the notice shows, instead of reporting a menu visit.
        assertTrue(VtopScripts.PAGES.contains("'onlinepayment'"))
        assertTrue(VtopScripts.PAGES.contains("'onlinepaymenthostel'"))
        assertTrue(VtopScripts.ACTIVITY.contains("'onlinepayment'"))
        assertTrue(VtopScripts.ACTIVITY.contains("vtopPaymentBlocked"))
        assertTrue(VtopScripts.ACTIVITY.contains("stopImmediatePropagation"))
        assertTrue(VtopScripts.ACTIVITY.contains("addEventListener('submit'"))
        // In-place ERP pages load by request, not navigation: a payment-like
        // fetch/XHR/beacon is refused in the page (WKWebView has no request
        // intercept to catch it natively), and form.submit() — which fires
        // no submit event — is judged by the same rule as the listener.
        assertTrue(VtopScripts.ACTIVITY.contains("matePayRequest"))
        assertTrue(VtopScripts.ACTIVITY.contains("navigator.sendBeacon"))
        assertTrue(VtopScripts.ACTIVITY.contains("HTMLFormElement.prototype.submit"))
        // The JS token/label copies mirror the native lists, checkout and the
        // gateway names included (phonepe/paybill had drifted out of the JS copy).
        for (script in listOf(VtopScripts.ACTIVITY, VtopScripts.PAGES)) {
            assertTrue(script.contains("'checkout'"), script.take(40))
            assertTrue(script.contains("'epay'"), script.take(40))
        }
        assertTrue(VtopScripts.ACTIVITY.contains("phonepe"))
        assertTrue(VtopScripts.ACTIVITY.contains("paybill"))
        val wait = VtopScripts.waitForMenu("some/url", "1")
        assertTrue(wait.contains("includes('payment')"))
        assertTrue(wait.contains("vtopPaymentBlocked"))
        assertTrue(wait.contains("'checkout'"))
        assertTrue(wait.contains("phonepe"))
        // Every JS label copy carries the flat concatenated spellings too, and
        // PAGES/waitForMenu judge the route (data-url and href, tail included),
        // not the label alone: an innocent label on a payment endpoint was
        // listed by PAGES and clicked by waitForMenu's drifted route copy.
        for (script in listOf(VtopScripts.ACTIVITY, VtopScripts.PAGES, wait)) {
            assertTrue(script.contains("'payfee'"), script.take(40))
            assertTrue(script.contains("'onlinepay'"), script.take(40))
            assertTrue(script.contains("'gpay'"), script.take(40))
            assertTrue(script.contains("includes('checkout')"), script.take(40))
        }
        for (script in listOf(VtopScripts.PAGES, wait)) {
            assertTrue(script.contains("payRoute(link.getAttribute('href'))"), script.take(40))
            assertTrue(script.contains("parsed.search + parsed.hash"), script.take(40))
            assertTrue(script.contains("payonline|payfees|proceedtopay"), script.take(40))
        }
        assertTrue(VtopScripts.PAGES.contains("payRoute(link.getAttribute('data-url'))"))
        // A planted fake bridge claiming __mateBridge must not stop the real
        // one being installed over it.
        assertFalse(VtopScripts.BRIDGE.contains("__mateBridge) return"))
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
            assertTrue(isBlockedVtopTitle(title), title)
        }
        for (title in listOf("Payroll", "Fees Payable", "Paying Guest", "Fees Details", "HDFC Bank")) {
            assertFalse(isBlockedVtopTitle(title), title)
        }
    }

    @Test
    fun downloadMenuUrlsAreNotPages() {
        // PAGES never lists a download; recents/search must not offer one
        // either, including the slash-less spelling the native check missed.
        for (url in listOf("downloadPdf/1", "student/downloadPdf", "/vtop/download", "student/Downloads")) {
            assertTrue(isVtopDownloadMenuUrl(url), url)
        }
        for (url in listOf("student/feesDetails", "student/feesDetails?next=/download", "student/mydownloads")) {
            assertFalse(isVtopDownloadMenuUrl(url), url)
        }
    }

    @Test
    fun scriptsJudgeAccessibleNamesAndDecodeEscapesSafely() {
        // The accessible name counts: aria-labelledby text and an icon img's
        // alt inside the button/link, in every JS copy.
        val wait = VtopScripts.waitForMenu("some/url", "1")
        for (script in listOf(VtopScripts.ACTIVITY, VtopScripts.PAGES, wait)) {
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
        assertTrue(VtopScripts.ACTIVITY.contains("getAttribute('ping')"))
        assertTrue(VtopScripts.ACTIVITY.contains("'dialog'"))
        assertTrue(VtopScripts.ACTIVITY.contains("getAttribute('action')"))
        assertFalse(VtopScripts.ACTIVITY.contains("form.action"))
        // PAGES bounds what crosses the bridge, as native bounds it after.
        assertTrue(VtopScripts.PAGES.contains("url.length > 2048"))
    }

    @Test
    fun erpPagesLoadInTheWebViewWhateverTheMethod() {
        val erp = "https://mitaoe.mastersofterp.in/vtop/content"
        assertEquals(VtopNavigation.LoadInWebView, vtopNavigation(erp, isMainFrame = true, hasGesture = true, isRedirect = false, method = "GET"))
        // Login and ERP's own forms POST same-origin; that is not a gateway.
        assertEquals(VtopNavigation.LoadInWebView, vtopNavigation(erp, isMainFrame = true, hasGesture = true, isRedirect = false, method = "POST"))
        assertEquals(VtopNavigation.LoadInWebView, vtopNavigation(erp, isMainFrame = false, hasGesture = false, isRedirect = true, method = "GET"))
        assertFalse(vtopPageStartedBlocked(erp))
    }

    @Test
    fun aTappedPayLinkIsNeverHandedToTheBrowser() {
        for (url in listOf(
            "https://securepg.hdfcbank.com/payment",
            "https://pay.example/checkout?order=1",
            "https://gateway.example/pay/123",
            "https://example.com/online-payment",
        )) {
            assertTrue(isPaymentLikeVtopUrl(url), url)
            assertEquals(
                VtopNavigation.BlockPayment,
                vtopNavigation(url, isMainFrame = true, hasGesture = true, isRedirect = false, method = "GET"),
                url,
            )
        }
        // An ordinary external link the student tapped still goes to the browser, and words
        // that merely contain "pay" are not payment.
        for (url in listOf("https://www.mitaoe.ac.in/notices", "https://example.com/company/payroll-info")) {
            assertFalse(isPaymentLikeVtopUrl(url), url)
            assertEquals(
                VtopNavigation.OpenExternal,
                vtopNavigation(url, isMainFrame = true, hasGesture = true, isRedirect = false, method = "GET"),
                url,
            )
        }
    }

    @Test
    fun erpsOwnPaymentPageIsBlockedHoweverItIsReached() {
        // Same-origin does not make the payment page loadable: a tapped link, a
        // same-origin form POST landing there, and a percent-encoded spelling all stop.
        for (url in listOf(
            "https://mitaoe.mastersofterp.in/vtop/payment",
            "https://mitaoe.mastersofterp.in/vtop/online-payment",
            "https://mitaoe.mastersofterp.in/vtop/%70ayment",
            "https://mitaoe.mastersofterp.in/vtop/pay/fees",
            // The route in the query/fragment tail is the same page.
            "https://mitaoe.mastersofterp.in/vtop/content?next=/payonline",
            "https://mitaoe.mastersofterp.in/vtop/app#/checkout",
            "https://mitaoe.mastersofterp.in/vtop/app#/paynow",
        )) {
            assertTrue(isPaymentLikeVtopUrl(url), url)
            assertEquals(
                VtopNavigation.BlockPayment,
                vtopNavigation(url, isMainFrame = true, hasGesture = true, isRedirect = false, method = "GET"),
                url,
            )
            assertTrue(vtopPageStartedBlocked(url), url)
        }
        // A payment frame inside ERP is refused silently, like any off-ERP frame.
        assertEquals(
            VtopNavigation.BlockOffErp,
            vtopNavigation(
                "https://mitaoe.mastersofterp.in/vtop/payment",
                isMainFrame = false, hasGesture = false, isRedirect = false, method = "GET",
            ),
        )
        // Ordinary ERP pages still load, and a userinfo-disguised ERP URL does not.
        assertFalse(vtopPageStartedBlocked("https://mitaoe.mastersofterp.in/vtop/content"))
        // An opaque ERP token in the tail is segment-scanned only, not substring-scanned.
        assertFalse(isPaymentLikeVtopUrl("https://mitaoe.mastersofterp.in/vtop/fees-details?token=xrazorpayx"))
        assertEquals(
            VtopNavigation.BlockScheme,
            vtopNavigation(
                "https://anything@mitaoe.mastersofterp.in/vtop/content",
                isMainFrame = true, hasGesture = true, isRedirect = false, method = "GET",
            ),
        )
        assertTrue(vtopPageStartedBlocked("https://anything@mitaoe.mastersofterp.in/vtop/content"))
    }

    @Test
    fun shortGatewayNamesDoNotMatchInsideOrdinaryWords() {
        // "company/university" squashes to …com**payu**niversity; that is not PayU.
        assertFalse(isPaymentLikeVtopUrl("https://example.com/company/university"))
        assertTrue(isPaymentLikeVtopUrl("https://securepg.hdfcbank.com/session"))
        assertTrue(isPaymentLikeVtopUrl("https://paytm.com/orders"))
        assertTrue(isPaymentLikeVtopUrl("https://example.com/upi/collect"))
    }

    @Test
    fun sameOriginPayPathsTheOpenerRefusesAreRefusedInTheWebViewToo() {
        // One shared token list (isPaymentLikeHostAndPath): these loaded in the
        // WebView while the generic opener refused them, before unification.
        for (url in listOf(
            "https://mitaoe.mastersofterp.in/vtop/feepay",
            "https://mitaoe.mastersofterp.in/vtop/billpay",
            "https://mitaoe.mastersofterp.in/vtop/paylink/123",
            "https://mitaoe.mastersofterp.in/vtop/googlepay",
            "https://mitaoe.mastersofterp.in/vtop/stripe",
            "https://mitaoe.mastersofterp.in/vtop/%2570ayment",
            "https://mitaoe.mastersofterp.in/vtop/freecharge",
            "https://mitaoe.mastersofterp.in/vtop/sbiepay",
        )) {
            assertTrue(isPaymentLikeVtopUrl(url), url)
            assertTrue(vtopPageStartedBlocked(url), url)
        }
        assertFalse(isPaymentLikeVtopUrl("https://mitaoe.mastersofterp.in/vtop/fees-details"))
        assertFalse(isPaymentLikeVtopUrl("https://example.com/company/university"))
    }

    @Test
    fun aGatewayPostOrServerRedirectOffErpIsStoppedNotHandedOff() {
        val gateway = "https://securepg.hdfcbank.com/payment"
        // Form POST to the gateway (Android asks about some, and the page-start stop below
        // catches the rest), a 302 chain landing off ERP, and a script sending the main
        // frame away: all stopped with the notice, none handed to the browser.
        assertEquals(VtopNavigation.BlockOffErp, vtopNavigation(gateway, isMainFrame = true, hasGesture = true, isRedirect = false, method = "POST"))
        assertEquals(VtopNavigation.BlockOffErp, vtopNavigation(gateway, isMainFrame = true, hasGesture = false, isRedirect = true, method = "GET"))
        assertEquals(VtopNavigation.BlockOffErp, vtopNavigation("https://example.com/elsewhere", isMainFrame = true, hasGesture = false, isRedirect = false, method = "GET"))
        // The page-start backstop: any main-frame http(s) page that is not ERP stops there.
        assertTrue(vtopPageStartedBlocked(gateway))
        assertTrue(vtopPageStartedBlocked("http://mitaoe.mastersofterp.in/vtop/content"))
        assertFalse(vtopPageStartedBlocked("about:blank"))
    }

    @Test
    fun subframesAndUnsafeSchemesStayBlockedAndMailStillOpens() {
        assertEquals(
            VtopNavigation.BlockOffErp,
            vtopNavigation("https://example.com/frame", isMainFrame = false, hasGesture = true, isRedirect = false, method = "GET"),
        )
        assertEquals(
            VtopNavigation.BlockScheme,
            vtopNavigation("javascript:alert(1)", isMainFrame = true, hasGesture = true, isRedirect = false, method = "GET"),
        )
        assertEquals(
            VtopNavigation.OpenExternal,
            vtopNavigation("mailto:office@example.com", isMainFrame = true, hasGesture = true, isRedirect = false, method = "GET"),
        )
        assertEquals(
            VtopNavigation.OpenExternal,
            vtopNavigation("tel:+91-98765-43210", isMainFrame = true, hasGesture = true, isRedirect = false, method = "GET"),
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
                VtopNavigation.BlockScheme,
                vtopNavigation(url, isMainFrame = true, hasGesture = true, isRedirect = false, method = "GET"),
                url,
            )
        }
        assertEquals(
            VtopNavigation.BlockScheme,
            vtopNavigation("mailto:office@example.com", isMainFrame = true, hasGesture = false, isRedirect = false, method = "GET"),
        )
        // A contact link is a tapped GET or it is nothing.
        assertEquals(
            VtopNavigation.BlockScheme,
            vtopNavigation("mailto:office@example.com", isMainFrame = true, hasGesture = true, isRedirect = false, method = "POST"),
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
            assertTrue(isBlockedVtopTitle(title), title)
        }
        // The excluded menu item itself, full-width and homoglyph-spelled.
        for (title in listOf("\uFF2F\uFF4E\uFF4C\uFF49\uFF4E\uFF45 \uFF30\uFF41\uFF59\uFF4D\uFF45\uFF4E\uFF54", "\u041Enline Payment")) {
            assertTrue(isExcludedVtopLabel(title), title)
            assertTrue(isBlockedVtopTitle(title), title)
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
            assertTrue(isBlockedVtopTitle(title), title)
        }
        for (title in listOf("FeesPayable", "BillPayable", "OnlinePayable", "Payable", "Fees Details")) {
            assertFalse(isBlockedVtopTitle(title), title)
        }
        // Every JS label copy carries the wider gateway list too, so the page
        // and search refuse the same names (stripe/paypal/bharatpe included).
        val wait = VtopScripts.waitForMenu("some/url", "1")
        for (script in listOf(VtopScripts.ACTIVITY, VtopScripts.PAGES, wait)) {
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
            "https://mitaoe.mastersofterp.in/vtop/app#/paytm",
        )) {
            assertTrue(isPaymentLikeVtopMenuUrl(url) || isPaymentLikeVtopUrl(url), url)
        }
        assertTrue(isBlockedVtopPage(VtopPage("student/%2570ayment", "Fees Details", "Academic")))
        // Encoded/backslash download routes are downloads, not pages.
        for (url in listOf("%64ownloadPdf/1", "student%2fdownload", "student\\download", "%2564ownloadPdf/1")) {
            assertTrue(isVtopDownloadMenuUrl(url), url)
        }
        // Menu URLs that resolve elsewhere in a browser are never offerable:
        // a tab inside the scheme, a trailing-dot ERP lookalike, userinfo.
        for (url in listOf(
            "java\tscript:alert(1)",
            " student/feesDetails",
            "https://mitaoe.mastersofterp.in./vtop/content",
            "https://mitaoe.mastersofterp.in@evil.example/vtop/content",
            "data:text/html;base64,PHNjcmlwdD5hbGVydCgxKTwvc2NyaXB0Pg==",
        )) {
            assertFalse(isSafeVtopMenuUrl(url), url)
        }
    }
}
