package mitaoemate.features.vtop

import mitaoemate.platform.isPaymentLikeExternalUrl
import mitaoemate.platform.isPaymentLikeHostAndPath
import mitaoemate.platform.isPaymentLikeUrlTail
import mitaoemate.platform.isSafeContactUrl
import mitaoemate.platform.isSafeExternalUrl

/**
 * Payment is permanently out of MITAOE Mate (Kunal's decision, as in Vitap Mate): fees are
 * read-only display, and there is no Pay Now, no gateway and no payment WebView or browser
 * hand-off, ever. The ERP's payment menu items are known-but-excluded, mirroring
 * `EXCLUDED_MENU_LABELS` in `rust/erp-proto/src/pagespec.rs`; this guard is the WebView-side
 * enforcement of the same list, because the in-app ERP browser renders the portal's own menu
 * and pages, payment items included. Every route to a payment page — search, an in-page
 * click, a recent page, reopening after sign-in, a form POST or a server redirect to a
 * gateway — is refused here or in the scripts, with [VTOP_PAYMENT_NOTICE] shown instead.
 */

/** Shown whenever a payment route is refused; the student stays on the ERP page they were on. */
internal const val VTOP_PAYMENT_NOTICE =
    "Online payment isn't available in MITAOE Mate, so that page was stopped. Fees here are read-only."

/** ERP menu labels that must never be listed, opened or recorded. Keep in sync with pagespec. */
internal val VTOP_EXCLUDED_MENU_LABELS = listOf("Online Payment", "Online Payment Hostel")

/**
 * Labels compared the way Rust's `is_excluded_menu_label` compares them: ASCII alphanumerics
 * only, lower-cased, so "online-payment.", "Online  Payment" and "ONLINE PAYMENT" are all the
 * same item. The label alone decides — a payment item that drifted into another section is
 * still a payment item.
 */
internal fun normalizeVtopLabel(label: String): String =
    foldVtopLabel(label).filter { it in 'a'..'z' || it in 'A'..'Z' || it in '0'..'9' }.lowercase()

/**
 * [label] with full-width ASCII and accented Latin letters folded to plain ASCII, so
 * "Ｐａｙ Ｎｏｗ" and "Páy Now" are the pay action they read as, not a label with its
 * letters filtered away. The scripts fold the same way with NFKD.
 */
private fun foldVtopLabel(label: String): String = buildString(label.length) {
    for (ch in label) {
        append(
            when (ch) {
                in 'Ａ'..'Ｚ' -> ('A' + (ch - 'Ａ')).toString()
                in 'ａ'..'ｚ' -> ('a' + (ch - 'ａ')).toString()
                in '０'..'９' -> ('0' + (ch - '０')).toString()
                in 'À'..'Å', in 'à'..'å' -> "a"
                'Æ', 'æ' -> "ae"
                'Ç', 'ç', 'Č', 'č' -> "c"
                in 'È'..'Ë', in 'è'..'ë' -> "e"
                'Ð', 'ð' -> "d"
                'Ğ', 'ğ' -> "g"
                in 'Ì'..'Ï', in 'ì'..'ï', 'İ', 'ı' -> "i"
                'Ñ', 'ñ' -> "n"
                in 'Ò'..'Ö', in 'ò'..'ö', 'Ø', 'ø' -> "o"
                'Œ', 'œ' -> "oe"
                'Š', 'š', 'Ş', 'ş' -> "s"
                in 'Ù'..'Ü', in 'ù'..'ü' -> "u"
                'Ý', 'ý', 'ÿ' -> "y"
                'Þ', 'þ' -> "th"
                'ß' -> "ss"
                'Ž', 'ž' -> "z"
                else -> ch.toString()
            },
        )
    }
}

private val EXCLUDED_NORMALIZED = VTOP_EXCLUDED_MENU_LABELS.map(::normalizeVtopLabel).toSet()

/**
 * Pay-action labels ("Pay Now" and friends) are refused wherever a title is checked, not just
 * in the menu: a fees page's pay button is the same payment route with a shorter name.
 */
private val PAY_ACTION_NORMALIZED = EXCLUDED_NORMALIZED + setOf(
    "pay",
    "paynow",
    "payonline",
    "payfees",
    "feepayment",
    "makepayment",
    "proceedtopay",
    // The same action under its other names: a checkout/epay button is a pay
    // button (this ERP has no library module for "checkout" to mean instead).
    "checkout",
    "epay",
    "mpay",
    "quickpay",
    "instapay",
    // The concatenated spellings of the same actions: "PayFee"/"Fee Pay" were
    // caught by the camel-case/word split, but a label printed flat ("payfee",
    // "onlinepay", "billpay") has no boundary to split on and slipped through.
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
    "googlepay",
    // A payment method or gateway named on its own ("UPI", "Paytm", "PhonePe")
    // is the pay action with the verb left off.
    "upi",
    "paytm",
    "phonepe",
    "razorpay",
    "billdesk",
    "ccavenue",
    "easebuzz",
    "cashfree",
    "juspay",
)

/** True when [title] is one of the excluded ERP payment menu items, however the portal prints it. */
internal fun isExcludedVtopLabel(title: String): Boolean =
    normalizeVtopLabel(title).let { it.isNotEmpty() && it in EXCLUDED_NORMALIZED }

/**
 * True when [title] names a payment page or pay action and must never be opened or recorded.
 * The exact-label set alone is not enough: "Proceed to Pay Fees", "Pay Fees Now" and
 * "PayHostel" are the same route with words added, so a standalone (or camel-case) "pay"
 * word blocks too. "Payroll"/"Fees Payable" stay listed — they are information, not an action:
 * the "pay" in "payable" is not the verb, so a label ending exactly in "...payable" after a
 * fee/bill/hostel/online prefix is not caught by that prefix ("feespay" itself, and
 * "feespaynow", still are).
 */
internal fun isBlockedVtopTitle(title: String): Boolean {
    val normalized = normalizeVtopLabel(title)
    if (normalized.isEmpty()) return false
    // "checkout" anywhere, like "payment": this ERP has no library module for
    // it to mean instead, and "feecheckout" has no word boundary to split on.
    if (normalized in PAY_ACTION_NORMALIZED || "payment" in normalized || "checkout" in normalized) return true
    if (PAY_ACTION_PREFIXES.any { prefix ->
            normalized.startsWith(prefix) &&
                !(prefix in PAYABLE_PREFIXES && normalized.removePrefix(prefix) == "able")
        }
    ) return true
    val words = titleWords(title)
    if (words.any { it in PAY_ACTION_WORDS }) return true
    // "Paying Fees" is the action; "Paying Guest" (hostel information) is not.
    return words.zipWithNext().any { (first, second) -> first == "paying" && (second == "fee" || second == "fees") }
}

/**
 * Prefixes whose "pay" can be the start of the adjective "payable" ("Fees Payable",
 * "Bill Payable"): an amount-due heading, read-only information. Only the exact
 * "...payable" ending is exempt from the prefix rule — any other suffix still blocks.
 */
private val PAYABLE_PREFIXES = setOf("feepay", "feespay", "onlinepay", "hostelpay", "billpay")

/** Concatenated pay actions with a suffix the exact set cannot enumerate ("paynowplease"). */
private val PAY_ACTION_PREFIXES = listOf(
    "paynow", "payonline", "payfees", "proceedtopay", "makepayment",
    "checkout", "epay", "mpay", "quickpay", "instapay", "payingfee",
    "payfee", "feepay", "feespay", "onlinepay", "hostelpay", "payhostel",
    "billpay", "paybill", "paylink", "gpay", "googlepay",
    "paytm", "phonepe", "razorpay", "billdesk", "ccavenue", "easebuzz",
    "cashfree", "juspay",
)

/** Standalone (or camel-case) words that name the pay action wherever they sit in a title. */
private val PAY_ACTION_WORDS = setOf(
    "pay", "payments", "checkout", "epay", "mpay", "quickpay", "instapay",
    "billpay", "paybill", "paylink", "gpay", "googlepay", "upi",
    "paytm", "phonepe", "razorpay", "billdesk", "ccavenue", "easebuzz",
    "cashfree", "juspay",
)

/** [title]'s words, split on punctuation and camel-case boundaries, lower-cased. */
private fun titleWords(title: String): List<String> {
    val words = mutableListOf<String>()
    val word = StringBuilder()
    fun flush() {
        if (word.isNotEmpty()) words += word.toString().lowercase()
        word.clear()
    }
    for (ch in foldVtopLabel(title)) {
        when {
            ch !in 'a'..'z' && ch !in 'A'..'Z' && ch !in '0'..'9' -> flush()
            ch in 'A'..'Z' && word.isNotEmpty() && word.last() in 'a'..'z' -> {
                flush()
                word.append(ch)
            }
            else -> word.append(ch)
        }
    }
    flush()
    return words
}

/**
 * True when a menu page is a payment page by title **or by route**: a payment endpoint
 * behind an innocuous label ("Fees Details" → `student/onlinePayment`) is still a payment
 * page. This lives in the common guard, not per platform — Android had its own route check
 * while iOS, search and recents judged the title alone, so the same page was refused on
 * one platform and listed, opened and recorded on the other.
 */
internal fun isBlockedVtopPage(page: VtopPage): Boolean =
    isBlockedVtopTitle(page.title) || isPaymentLikeVtopMenuUrl(page.url)

/**
 * True when a menu `data-url` (usually ERP-relative, sometimes absolute or
 * protocol-relative) resolves to a payment-like route. The query/fragment tail is
 * segment-scanned only, as everywhere here: ERP session tokens there are not
 * substring-scanned, but a `?next=/payonline` route still counts.
 */
internal fun isPaymentLikeVtopMenuUrl(url: String): Boolean {
    val trimmed = url.trim()
    if (trimmed.isEmpty()) return false
    val absolute = when {
        trimmed.startsWith("https://", ignoreCase = true) ||
            trimmed.startsWith("http://", ignoreCase = true) -> trimmed
        trimmed.startsWith("//") -> "https:$trimmed"
        else -> VtopScripts.ORIGIN + "/" + trimmed.trimStart('/')
    }
    return isPaymentLikeVtopUrl(absolute)
}

/**
 * True when a menu `data-url` is one search may list, record or open at all:
 * ERP-relative, or an absolute ERP https URL, bounded like every other menu
 * url. Anything else (`javascript:`, an off-ERP https link planted in a
 * data-url, a protocol-relative or backslash form that resolves off ERP in a
 * browser) is not a menu page. This lives in the common guard for the same
 * reason [isBlockedVtopPage] does: Android's browser had this check while
 * iOS's page list judged only length and title, so a `javascript:` sidebar
 * item was listed and clickable on one platform and refused on the other.
 */
internal fun isSafeVtopMenuUrl(url: String): Boolean {
    if (url.isEmpty() || url.length > 2048) return false
    if (url.startsWith("//") || url.any { it == '\\' || it.code <= 0x20 || it.code == 0x7f }) return false
    val colon = url.indexOf(':')
    val scheme = if (colon > 0 && url.take(colon).none { it == '/' || it == '?' || it == '#' }) {
        url.take(colon).lowercase()
    } else {
        ""
    }
    if (scheme.isEmpty()) return true
    return scheme == "https" && vtopAddress(url)?.erp == true && !hasUserinfo(url)
}

/**
 * True when a menu `data-url` is a download, not a page: PAGES never lists one, so
 * search must not offer one from recents and a visit must not record one either
 * (a stored recent, or a `downloadPdf/…` data-url with no slash for the native
 * `/download` check to see). Only the path is judged — a fees page whose query
 * mentions a download is still the fees page.
 */
internal fun isVtopDownloadMenuUrl(url: String): Boolean {
    val path = url.substringBefore('?').substringBefore('#').lowercase()
    return path.startsWith("download") || "/download" in path
}

/**
 * Every URL that is a payment page in any of [lists]. Search judges its menu list and its
 * recents together: a URL that is a payment page in one list must not be offered from the
 * other under an innocent title recorded earlier.
 */
internal fun blockedVtopPageUrls(vararg lists: List<VtopPage>): Set<String> =
    lists.flatMap { list -> list.filter(::isBlockedVtopPage) }.map { it.url }.toSet()

/**
 * [this] without any payment page: search results, recents and history all pass through here.
 * A URL that appears under both a payment title and an innocent one is dropped entirely —
 * the menu's data-url is opaque, so the innocent label cannot prove it is a different page.
 */
internal fun List<VtopPage>.withoutBlockedVtopPages(): List<VtopPage> {
    val blockedUrls = filter(::isBlockedVtopPage).map { it.url }.toSet()
    return filter { it.url !in blockedUrls }
}

/**
 * True when [url]'s host or path looks like a payment gateway or pay link. Delegates to
 * the shared [isPaymentLikeHostAndPath] so the WebView, the generic opener and the Docs
 * download hops judge the same tokens the same way (the copy that lived here had drifted:
 * no feepay/billpay/paylink/googlepay/stripe/paypal, single percent-decode). The
 * query/fragment tail is segment-scanned only ([isPaymentLikeUrlTail], never logged):
 * an ERP SPA `#/checkout` route or `?next=/payonline` is the payment page with the
 * route in the tail, while an opaque ERP token there is not substring-scanned.
 */
internal fun isPaymentLikeVtopUrl(url: String): Boolean {
    val address = vtopAddress(url) ?: return false
    if (isPaymentLikeHostAndPath(address.host, vtopUrlPath(url))) return true
    val afterAuthority = url.substringAfter("://", "")
        .let { it.substring(it.indexOfFirst { c -> c == '/' || c == '?' || c == '#' }.coerceAtLeast(0)) }
    return isPaymentLikeUrlTail(afterAuthority.removePrefix(vtopUrlPath(url)))
}

/** What the ERP WebView may do with a navigation it is asked about. */
internal enum class VtopNavigation {
    /** ERP itself, except its payment page (any method: login and ERP forms POST same-origin). */
    LoadInWebView,

    /** A link the student tapped that leaves ERP for somewhere ordinary: the browser's. */
    OpenExternal,

    /** A pay link: never handed to the browser, never loaded; the notice shows instead. */
    BlockPayment,

    /**
     * The main frame leaving ERP without a tapped link — a form POST or server redirect to a
     * gateway, or a script sending the page away. Stopped with the notice, never handed off.
     * In a subframe it is simply refused, silently (ERP's CAPTCHA frame is not a payment).
     */
    BlockOffErp,

    /** A scheme the WebView never follows (`javascript:`, `file:`, intent schemes, …). */
    BlockScheme,
}

// https only for web hand-offs (the generic opener's confinement, ExternalOpen.kt):
// an http link off ERP is refused rather than downgraded. mailto:/tel: are the one
// non-web exception, and only as a strictly parsed link the student tapped.
private val SAFE_SCHEMES = setOf("https", "mailto", "tel")

/**
 * The navigation policy, pure so it is testable without a WebView. `shouldOverrideUrlLoading`
 * is never called for POSTs, so a POST that reaches the main frame is caught again when the
 * page starts ([vtopPageStartedBlocked]); this decides everything Android does ask about,
 * including server redirects (`isRedirect`) and tapped links (`hasGesture`).
 */
internal fun vtopNavigation(
    url: String,
    isMainFrame: Boolean,
    hasGesture: Boolean,
    isRedirect: Boolean,
    method: String,
): VtopNavigation {
    val scheme = url.substringBefore(':', "").lowercase()
    if (vtopAddress(url)?.erp == true) {
        // ERP's own payment page is still a payment page: being same-origin does not make
        // it loadable. A userinfo-disguised ERP URL is refused too, as off ERP.
        return when {
            hasUserinfo(url) -> VtopNavigation.BlockScheme
            isPaymentLikeVtopUrl(url) ->
                if (isMainFrame) VtopNavigation.BlockPayment else VtopNavigation.BlockOffErp
            else -> VtopNavigation.LoadInWebView
        }
    }
    if (scheme !in SAFE_SCHEMES) return VtopNavigation.BlockScheme
    if (!isMainFrame) return VtopNavigation.BlockOffErp
    // Mail and phone links are not web pages and cannot be a gateway; a tapped,
    // strictly parsed one keeps going out. A script-triggered one does not.
    if (scheme == "mailto" || scheme == "tel") {
        return if (hasGesture && method.equals("GET", ignoreCase = true) && isSafeContactUrl(url)) {
            VtopNavigation.OpenExternal
        } else {
            VtopNavigation.BlockScheme
        }
    }
    // A POST or a server redirect off ERP is how a gateway is reached; a navigation with no
    // tap behind it is the page sending itself away. None of them is handed to the browser.
    if (isRedirect || !hasGesture || !method.equals("GET", ignoreCase = true)) {
        return VtopNavigation.BlockOffErp
    }
    // A tapped GET link: an ordinary https page goes to the browser, a pay link goes
    // nowhere, and anything the generic opener would refuse (userinfo disguise, IP
    // literal, intranet host, non-443 port) is refused here too.
    return when {
        isPaymentLikeVtopUrl(url) || isPaymentLikeExternalUrl(url) -> VtopNavigation.BlockPayment
        isSafeExternalUrl(url) -> VtopNavigation.OpenExternal
        else -> VtopNavigation.BlockScheme
    }
}

/** True when [url]'s authority carries userinfo (`https://anything@host/…`). */
private fun hasUserinfo(url: String): Boolean {
    val authority = url.substringAfter("://", "").substringBefore('/').substringBefore('?').substringBefore('#')
    return '@' in authority
}

/**
 * True when a main-frame page starting at [url] must be stopped: any http(s) page that is not
 * ERP, and ERP's own payment page however it was reached. This is the backstop for the
 * navigations Android never asks about — a form POST to a gateway, a same-origin POST to the
 * payment page and a server redirect chain that lands off ERP all surface here, and all stop
 * with the notice and a step back (or Home), never an external hand-off. Non-web pages
 * (`about:blank`) are not navigations away and are left alone.
 */
internal fun vtopPageStartedBlocked(url: String): Boolean {
    val address = vtopAddress(url) ?: return false
    return !address.erp || hasUserinfo(url) || isPaymentLikeVtopUrl(url)
}
