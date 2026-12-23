package mitaoemate.platform

/**
 * Confinement for the generic opener/share paths ([PlatformActions.openUrl],
 * [PlatformActions.shareFile] and friends).
 *
 * These entry points take a bare string, so any caller — including one fed by remote
 * config or ERP page content — could otherwise hand the OS an arbitrary scheme
 * (`file://`, `content://<own provider>/…`, `javascript:`, `intent:`, `data:`, a UPI
 * deep link) or an arbitrary private file to share. The policy here is the single gate
 * every platform implementation applies before touching the OS:
 *
 * - URLs: **https only**, a real public DNS host (no userinfo, no IP literal, no
 *   localhost/single-label/intranet name, no non-443 port), and never payment-like —
 *   payment is permanently out of the app, with no external hand-off either.
 *   Provenance allowlists stay at the callers that serve remote-derived destinations
 *   ([isTrustedRemoteConfigUrl] for remote config); a link the student tapped in ERP
 *   to an ordinary https page still opens.
 * - Contact links are not the generic opener's business: [isSafeContactUrl] is only for
 *   the ERP WebView's tapped `mailto:`/`tel:` hand-off, strictly parsed.
 * - Files: only a regular file the app itself staged under a caller-supplied staged
 *   root (Android `cache/share`, iOS `Caches/share` + the Docs folder), addressed by
 *   plain absolute path — never a `file:`/`content:` URI, never `..`, and never a
 *   settings/cookie/secret store or the raw log directory, wherever it sits. The one
 *   staged log export (`cache/share/mitaoemate-log.jsonl`, field-redacted by the
 *   observability layer and shared only from the Developer screen) is a staged file
 *   like any other; the raw `logs/` directory is not a staged root and is refused.
 */

private val PAYMENT_URL_SEGMENTS = setOf(
    "pay", "payment", "payments", "checkout", "gateway", "upi", "gpay",
    "stripe", "paypal", "adyen", "bharatpe", "mobikwik",
)
private val PAYMENT_URL_TOKENS = listOf(
    "onlinepayment",
    "paynow",
    "hdfc",
    "billdesk",
    "razorpay",
    "payu",
    "ccavenue",
    "easebuzz",
    "sabpaisa",
    "eazypay",
    "cashfree",
    "juspay",
    "paytm",
    "phonepe",
    "instamojo",
    "worldline",
    "pinelabs",
    // Compound path words ("paymentgateway", "makepayment", "checkoutpage",
    // "feepay") carry no delimiter for the segment check above to split on.
    "payment",
    "checkout",
    "googlepay",
    "billpay",
    "paybill",
    "paylink",
    "feepay",
    "payfee",
    // The ERP's own pay-action names (the WebView title guard's list): a
    // same-origin /payonline, /payfees or /proceedtopay is the fee-payment
    // route with a shorter name, and no delimiter for the segment check.
    "payonline",
    "payfees",
    "proceedtopay",
    // The ERP's "Apply for Exam Fees" route: its path need not carry a pay
    // word at all, so the exam-fee name itself is the needle. These are
    // matched segment/compound-aware ([isExamFeeSegments]), not squashed
    // like the tokens around them — squashing would also read the benign
    // "exam/feedback" as an exam fee.
    "examfee",
    "examfees",
    // The forward long spelling of the same route ("examinationfee" does
    // not contain "examfee", so the short needle never saw it):
    // segment/compound-aware like the short ones, so
    // "examination/feedback" still opens.
    "examinationfee",
    "examinationfees",
    // The reversed flat spellings of the same route ("feeexam",
    // "feesexamination"): segment/compound-aware like the forward ones, so
    // "fee/examfeedback" (fees beside exam feedback) still opens.
    "feeexam",
    "feesexam",
    "feeexamination",
    "feesexamination",
    // "paygateway" carries no delimiter either, and unlike a bare "gateway"
    // segment (below) it is payment-specific in every context.
    "paygateway",
    "freecharge",
    "sbiepay",
    // The fee-office route names: a same-origin /generateChallan, /remittance,
    // /neftTransfer or /netBanking is the payment page under its office name,
    // as the label guard already held for "Generate Challan"/"NEFT". Judged
    // segment-aware in isFeeOfficeSegment (contains for challan/remit/
    // netbanking, segment edge for the bank-transfer acronyms, so
    // "glimpses" and "online/ftp" stay ordinary); the long ones also match
    // squashed below, so "net/banking" is net banking too.
    "challan",
    "remit",
    "remittance",
    "netbanking",
    "neft",
    "rtgs",
    "imps",
)

/**
 * The exam-fee tokens in [PAYMENT_URL_TOKENS], judged by [isExamFeeSegments]
 * instead of the squashed scan.
 */
private val EXAM_FEE_TOKENS = setOf(
    "examfee", "examfees", "examinationfee", "examinationfees",
    "feeexam", "feesexam", "feeexamination", "feesexamination",
)

/**
 * Host + path + query/fragment tail of an https URL, or null when [raw] is not a
 * well-formed https URL at all. The tail is returned separately: it is only ever
 * segment-scanned for payment words, never token-scanned (OAuth/ERP tokens live there).
 */
/** Longest URL the generic opener hands to the OS; real ERP/OAuth links are far shorter. */
internal const val MAX_EXTERNAL_URL_CHARS = 8_192

private fun httpsHostAndPath(raw: String): Triple<String, String, String>? {
    val url = raw.trim()
    // A multi-megabyte "URL" (remote config or ERP content can feed this) would
    // otherwise reach an Android Intent / NSURL whole and fail — or worse, be
    // truncated by a handler into a different destination than the one judged.
    if (url.isEmpty() || url.length > MAX_EXTERNAL_URL_CHARS ||
        url.any { it.isISOControl() || it.isWhitespace() || it == '\\' }
    ) {
        return null
    }
    val schemeEnd = url.indexOf("://")
    if (schemeEnd <= 0 || !url.substring(0, schemeEnd).equals("https", ignoreCase = true)) return null
    val rest = url.substring(schemeEnd + 3)
    val authorityEnd = rest.indexOfFirst { it == '/' || it == '?' || it == '#' }
        .let { if (it < 0) rest.length else it }
    val authority = rest.substring(0, authorityEnd)
    // Any '@' is userinfo: the real host is what follows it, whatever the prefix claims.
    if (authority.isEmpty() || '@' in authority || '[' in authority || ']' in authority) return null
    val host = when {
        ':' !in authority -> authority
        authority.substringAfter(':') == "443" -> authority.substringBefore(':')
        else -> return null
    }.lowercase()
    if (!isPublicDnsHost(host)) return null
    val afterAuthority = rest.substring(authorityEnd)
    val path = afterAuthority.substringBefore('#').substringBefore('?')
    return Triple(host, path, afterAuthority.removePrefix(path))
}

private fun isPublicDnsHost(host: String): Boolean {
    if (host.length !in 4..253 || host.endsWith('.') || '.' !in host) return false
    // Reserved / non-public suffixes (RFC 6761/6762, mDNS, Tor, reverse-DNS and the
    // usual intranet names): these resolve, if at all, on the local network.
    val tld = host.substringAfterLast('.')
    if (tld in setOf(
            "localhost", "local", "internal", "home", "lan", "corp", "intranet",
            "private", "test", "example", "invalid", "onion", "alt", "arpa",
        )
    ) {
        return false
    }
    val labels = host.split('.')
    // An all-numeric name is an IP literal (or a disguised one), never a public site;
    // so is a numeric TLD, and so is an embedded dotted-quad under a wildcard-DNS
    // suffix ("192.168.1.1.nip.io" resolves to the router, not to a public site).
    fun numeric(label: String) = label.isNotEmpty() && label.all { it in '0'..'9' }
    // A hex part ("0x7f") is the same embedded address to a wildcard-DNS
    // suffix or a WHATWG-style URL parser, so it counts as numeric here.
    fun numericOrHex(label: String) = numeric(label) ||
        (label.startsWith("0x") && label.length > 2 &&
            label.drop(2).all { it in '0'..'9' || it in 'a'..'f' })
    if (labels.all { numeric(it) } || numeric(labels.last())) return false
    if (labels.windowed(4).any { quad -> quad.all { numericOrHex(it) } }) return false
    // The dash form wildcard DNS also resolves ("127-0-0-1.sslip.io" is
    // 127.0.0.1, exactly as the dotted quad above is).
    if (labels.any { label ->
            label.split('-').let { parts -> parts.size == 4 && parts.all { numericOrHex(it) } }
        }
    ) {
        return false
    }
    return labels.all { label ->
        label.length in 1..63 && !label.startsWith('-') && !label.endsWith('-') &&
            label.all { it in 'a'..'z' || it in '0'..'9' || it == '-' }
    }
}

/**
 * [segment] with `%XX` escapes decoded repeatedly (bounded), so neither `%70ayment`
 * nor the double-encoded `%2570ayment` a lenient server decodes twice can slip past
 * the token check.
 */
internal fun percentDecoded(segment: String): String {
    var current = segment
    repeat(3) {
        val next = percentDecodedOnce(current)
        if (next == current) return current
        current = next
    }
    return current
}

/**
 * Fullwidth ASCII folded to ASCII (and the ideographic full stop to `.`): UTS46
 * domain mapping and NFKC-normalising servers read `ｒａｚｏｒｐａｙ.com` and
 * `/ｐａｙｍｅｎｔ` as the payment destination they spell, so the payment scan
 * must judge that spelling too, not only the ASCII one.
 */
private fun normalizedPaymentText(text: String): String {
    if (text.none { it in '！'..'～' || it == '。' }) return text
    return buildString(text.length) {
        for (c in text) {
            append(
                when {
                    c in '！'..'～' -> (c.code - 0xFEE0).toChar()
                    c == '。' -> '.'
                    else -> c
                },
            )
        }
    }
}

private fun percentDecodedOnce(segment: String): String {
    if ('%' !in segment) return segment
    val out = StringBuilder(segment.length)
    var i = 0
    while (i < segment.length) {
        val hex = if (segment[i] == '%' && i + 2 < segment.length) {
            segment.substring(i + 1, i + 3).toIntOrNull(16)
        } else {
            null
        }
        if (hex != null && hex in 0x20..0x7e) {
            out.append(hex.toChar())
            i += 3
        } else {
            out.append(segment[i])
            i++
        }
    }
    return out.toString()
}

/**
 * True when [raw]'s host or path looks like a payment gateway or pay link. Segment-exact
 * for the short words, so "company" or "payroll-info" do not trip it; the longer gateway
 * names match anywhere in the host or path. The query/fragment tail is segment-scanned
 * only (a `?next=/pay` redirect or an SPA `#/checkout` route is still a payment
 * hand-off), never token-scanned — ERP and OAuth put opaque tokens there, and a random
 * token must not trip a gateway substring — and never logged. Mirrors the ERP
 * WebView's payment guard.
 */
fun isPaymentLikeExternalUrl(raw: String): Boolean {
    val (host, path, tail) = httpsHostAndPath(raw) ?: return false
    // The generic opener judges a link the student tapped anywhere: a bare
    // "gateway" segment there is an ordinary word (an API/display gateway),
    // not a payment hand-off, so it blocks only with a payment context
    // beside it (fees/billing, or the pay/payment/checkout/upi segments and
    // gateway-brand tokens that block on their own anyway). The ERP-internal
    // callers (the WebView guard, Docs download hops) keep the stricter
    // default: inside ERP, a bare /gateway route is the payment-gateway
    // hand-off, and DocsCookieTest pins it refused unfetched.
    return isPaymentLikeHostAndPath(host, path, bareGatewayIsPayment = false) ||
        isPaymentLikeUrlTail(tail, bareGatewayIsPayment = false)
}

/** Segments that make a neighbouring bare "gateway" a payment gateway. */
private val GATEWAY_CONTEXT_SEGMENTS = setOf("fee", "fees", "bill", "billing")

/**
 * True when [segment] is a payment segment among [segments]: every
 * [PAYMENT_URL_SEGMENTS] word, except that a bare "gateway" needs either the
 * ERP-internal strictness ([bareGatewayIsPayment]) or a
 * [GATEWAY_CONTEXT_SEGMENTS] neighbour — "/display/gateway" and
 * "gateway.example.com/api" are ordinary, "/fees/gateway" is not.
 */
private fun isPaymentSegment(segment: String, segments: List<String>, bareGatewayIsPayment: Boolean): Boolean =
    segment in PAYMENT_URL_SEGMENTS &&
        (segment != "gateway" || bareGatewayIsPayment || segments.any { it in GATEWAY_CONTEXT_SEGMENTS })

/** Concatenated pay actions with a suffix in a tail segment ("paynowplease"). */
private val PAYMENT_TAIL_PREFIXES = listOf("paynow", "payonline", "payfees", "proceedtopay", "makepayment")

/**
 * A compound segment ending in "pay" ("amazonpay", "applepay", "worldpay",
 * "jiopay", "autopay", "epay"): the pay-brand/route shape no token list can
 * enumerate, and no ordinary word ends that way ("display"/"gateway" end in
 * "lay"/"way", "company" in "pany", "payroll" does not end in "pay" at all).
 */
private fun isPayCompoundSegment(segment: String): Boolean =
    segment.length > 3 && segment.endsWith("pay")

/**
 * True when [segments] name the ERP exam-fee route, segment- or compound-aware:
 * a segment carrying "examfee"/"examfees"/"examinationfee" ("applyforexamfees",
 * "applyForExaminationFees", "examfeeapply") or the delimited pair beside each
 * other ("exam-fees", "examination/fees", "exam/feeapply", "applyforexam/fees").
 * Not a squashed substring scan: "exam/feedback", "examinationfeedback" and
 * "examfeedback" spell exam+feedback, not an exam fee, and a read-only
 * "fees/details" or "billing/details" display carries no exam segment at all.
 * Shared by the host+path and tail tests so neither spelling slips one route.
 */
private fun isExamFeeSegments(segments: List<String>): Boolean =
    segments.any { isExamFeeSegment(it) } ||
        segments.windowed(2).any { (first, second) ->
            ((first.endsWith("exam") || first.endsWith("examination")) &&
                isFeeSegment(second)) ||
                // The reversed pair ("fees/exam", "applyforfees/examination"),
                // exact on the exam side so "fees/example" stays ordinary.
                ((first == "fee" || first == "fees" ||
                    first.endsWith("forfee") || first.endsWith("forfees")) &&
                    (second == "exam" || second == "examination"))
        }

/**
 * Fee-office route names inside one segment: challan/remit/netbanking match
 * anywhere in the segment ("generatechallan", "feeremittance"), the
 * bank-transfer acronyms only at a segment edge ("nefttransfer",
 * "transferneft") — "glimpses" carries "imps" without being a transfer,
 * and a squashed scan would read "online/ftp" as NEFT across the boundary.
 */
private fun isFeeOfficeSegment(segment: String): Boolean =
    FEE_OFFICE_CONTAINS_TOKENS.any { it in segment } ||
        FEE_OFFICE_EDGE_TOKENS.any { segment.startsWith(it) || segment.endsWith(it) }

private val FEE_OFFICE_CONTAINS_TOKENS = listOf("challan", "remit", "netbanking")
private val FEE_OFFICE_EDGE_TOKENS = listOf("neft", "rtgs", "imps")

/**
 * A read-only amount-due route segment ("billpayableamount",
 * "feepayabledetails"): the "pay" is the adjective "payable", not the verb,
 * so the squashed feepay/billpay token scan must not refuse it. Only a
 * benign amount/details suffix is exempt — "billpayablenow" stays a pay
 * route, exactly as the label guard holds "FeesPayableNow".
 */
private val PAYABLE_ROUTE_SEGMENT = Regex(
    "^(fee|fees|bill|online|hostel)payable" +
        "(information|details?|amounts?|balance|status|summary|history|statement|total|info)*$",
)

private fun isExamFeeSegment(segment: String): Boolean {
    // Forward flat spellings, short and long ("examfee",
    // "applyforexaminationfees"): the needle ends in the fee word, so a
    // benign continuation is feedback beside the exam word
    // ("examinationfeedback"), not an exam fee.
    for (needle in FORWARD_EXAM_FEE_NEEDLES) {
        var at = segment.indexOf(needle)
        while (at >= 0) {
            if (!isBenignFeeContinuation(segment.substring(at + needle.length))) return true
            at = segment.indexOf(needle, at + 1)
        }
    }
    // The reversed flat spellings ("feeexam", "feesexamination"): the needle
    // ends in the exam word, so a following "feedback" is exam feedback
    // beside fees ("feeexamfeedback"), not an exam fee.
    for (needle in REVERSED_EXAM_FEE_NEEDLES) {
        var reversedAt = segment.indexOf(needle)
        while (reversedAt >= 0) {
            if (!segment.substring(reversedAt + needle.length).startsWith("feedback")) return true
            reversedAt = segment.indexOf(needle, reversedAt + 1)
        }
    }
    return false
}

private val FORWARD_EXAM_FEE_NEEDLES = listOf("examinationfee", "examfee")

private val REVERSED_EXAM_FEE_NEEDLES =
    listOf("feeexamination", "feesexamination", "feeexam", "feesexam")

/** A delimited fee word or compound ("fee", "feesapply"), never "feedback"/"feeling". */
private fun isFeeSegment(segment: String): Boolean =
    segment.startsWith("fee") && !isBenignFeeContinuation(segment.substring("fee".length))

private val BENIGN_FEE_CONTINUATIONS = setOf("d", "ds", "l", "ls", "t")
private val BENIGN_FEE_CONTINUATION_PREFIXES = listOf("dback", "ding", "ling", "ble", "ler")

/**
 * What follows the "fee" in "feedback"/"feeding"/"feeling"/"feeble"/"feet",
 * where "fee" is not a fee at all — the carve-out the write hub's label
 * matcher already makes for Feedback Submission. "details" is not in it:
 * "examfeedetails" is the exam-fee route with a suffix, and stays blocked.
 */
private fun isBenignFeeContinuation(afterFee: String): Boolean =
    afterFee in BENIGN_FEE_CONTINUATIONS ||
        BENIGN_FEE_CONTINUATION_PREFIXES.any { afterFee.startsWith(it) }

/**
 * True when a URL's query/fragment [tail] names a payment route as a whole segment:
 * `?next=/paynow`, `#/feepay`, `?to=razorpay` and `?next=/paylink` are the same
 * hand-off as their path spellings. Segment-exact against both token lists, plus the
 * pay-action prefixes, the `payment`/`checkout`/`payonline`/`payfees`/
 * `proceedtopay` substrings (`checkout_session_id`) and the segment/compound-aware
 * exam-fee test (`?next=/applyforexamfees`, `#/exam/fees`) — never a substring
 * scan of the whole tail, so an opaque OAuth/ERP token that merely contains a
 * gateway name inside a longer segment does not trip it. Shared by the generic
 * opener, the ERP WebView guard and the Docs download hops, so the tail rule
 * cannot drift either (the WebView and Docs copies ignored the tail entirely, so an ERP SPA
 * `#/checkout` route loaded and a `?next=/payonline` download hop was fetched).
 */
fun isPaymentLikeUrlTail(tail: String, bareGatewayIsPayment: Boolean = true): Boolean {
    val segments = normalizedPaymentText(percentDecoded(tail)).lowercase().split(Regex("[^a-z0-9]+")).filter { it.isNotEmpty() }
    return isExamFeeSegments(segments) || segments.any { segment ->
        isPaymentSegment(segment, segments, bareGatewayIsPayment) || segment in PAYMENT_URL_TOKENS ||
            isFeeOfficeSegment(segment) ||
            isPayCompoundSegment(segment) ||
            "payment" in segment || "checkout" in segment ||
            "payonline" in segment || "payfees" in segment || "proceedtopay" in segment ||
            PAYMENT_TAIL_PREFIXES.any { segment.startsWith(it) }
    }
}

/**
 * The one host+path payment test every route shares — the generic opener above, the ERP
 * WebView guard and the Docs download hops — so the token list cannot drift between them
 * (it had: the WebView copy missed feepay/billpay/paylink/googlepay/stripe/paypal and
 * decoded `%XX` only once, so a same-origin `/feepay` or `/%2570ayment` loaded in the
 * WebView while the opener refused it). [path] is percent-decoded repeatedly (bounded)
 * before judging. Long gateway names match anywhere in the squashed host+path; the short
 * ones (hdfc, payu, paytm) must start or end a segment, so "company/university"
 * (…com**payu**niversity squashed) is not a gateway while hdfcbank.com still is.
 * The exam-fee tokens are the exception: segment/compound-aware, so the ERP
 * exam-fee route blocks in every spelling while "exam/feedback" still opens.
 * Query/fragment are the caller's business: ERP/OAuth tokens live there.
 */
fun isPaymentLikeHostAndPath(host: String, path: String, bareGatewayIsPayment: Boolean = true): Boolean {
    // The host is percent-decoded like the path: a browser/IDNA layer reads
    // "%70ayment.example" as the payment host it spells, so the raw spelling
    // must not slip the token check (the generic opener refuses such hosts
    // outright, but the share/copy gate judges text a receiver may open).
    val hostAndPath = normalizedPaymentText(percentDecoded(host) + percentDecoded(path))
    val segments = hostAndPath.lowercase().split(Regex("[^a-z0-9]+")).filter { it.isNotEmpty() }
    if (segments.any {
            isPaymentSegment(it, segments, bareGatewayIsPayment) || isPayCompoundSegment(it) ||
                isFeeOfficeSegment(it)
        }
    ) {
        return true
    }
    if (isExamFeeSegments(segments)) return true
    // Squashed from the segments (the same alphanumerics), with a read-only
    // payable segment neutralised so its feepay/billpay letters do not trip
    // the token scan below.
    val squashed = segments.joinToString("") {
        if (PAYABLE_ROUTE_SEGMENT.matches(it)) "amountdue" else it
    }
    return PAYMENT_URL_TOKENS.any { token ->
        when {
            // Already judged segment/compound-aware above; the squashed scan
            // would also match "exam/feedback" (exam+feedback, not a fee).
            token in EXAM_FEE_TOKENS -> false
            token.length >= 6 -> token in squashed
            else -> segments.any { it.startsWith(token) || it.endsWith(token) }
        }
    }
}

/**
 * True when the generic opener may hand [raw] to the OS: https, public DNS host, no
 * userinfo, default port, and not payment-like. Every other scheme — `http`, `file`,
 * `content`, `javascript`, `intent`, `data`, `upi`, app deep links — is refused.
 */
fun isSafeExternalUrl(raw: String): Boolean =
    httpsHostAndPath(raw) != null && !isPaymentLikeExternalUrl(raw)

/**
 * True for a strictly parsed tapped contact link: `mailto:` with one plain address, or
 * `tel:` with digits and the usual separators. No headers, no parameters, no controls —
 * nothing that could smuggle a second destination. The generic opener still refuses
 * these; only the ERP WebView's tapped-link hand-off uses this.
 */
fun isSafeContactUrl(raw: String): Boolean {
    val url = raw.trim()
    // A plain address is at most 254 chars and a phone number far less; anything
    // longer is not a contact link, whatever its prefix claims.
    if (url.isEmpty() || url.length > 512 ||
        url.any { it.isISOControl() || it.isWhitespace() || it == '\\' }
    ) {
        return false
    }
    val scheme = url.substringBefore(':', "").lowercase()
    val rest = url.substringAfter(':', "")
    return when (scheme) {
        "mailto" -> {
            val address = rest.substringBefore('?')
            rest == address && address.count { it == '@' } == 1 &&
                address.substringBefore('@').let { local ->
                    // No '%' in a plain address: a percent-encoded '@'/'?' in the
                    // local part is exactly how a second destination or a header
                    // gets smuggled past a client that decodes before it splits.
                    local.length in 1..64 && !local.startsWith('.') && !local.endsWith('.') &&
                        ".." !in local &&
                        local.all { it in 'a'..'z' || it in 'A'..'Z' || it in '0'..'9' || it in "._+-" }
                } && isPublicDnsHost(address.substringAfter('@').lowercase())
        }
        // 5..15 digits, as the Profile contact gate already required: a 3-4 digit
        // "number" an ERP page prints is a code/extension, not a dialable contact,
        // and handing it to the dialer as one is never what the tap meant.
        "tel" -> rest.isNotEmpty() && rest.count { it in '0'..'9' } in 5..15 &&
            rest.all { it in '0'..'9' || it in "+-()." } &&
            // Separators are punctuation inside a number, never its edges:
            // "tel:....12345" / "tel:-12345-" is not a number a page printed.
            (rest.first() in '0'..'9' || (rest.startsWith('+') && rest.getOrNull(1) in '0'..'9')) &&
            rest.last() in '0'..'9' &&
            // A '+' is a country-code marker only at the front; one buried in the
            // number is a second number's prefix, not punctuation.
            rest.count { it == '+' } <= 1 && (!rest.contains('+') || rest.startsWith('+')) &&
            // "00" is the international prefix a dialer expands to '+', with
            // or without a '+' already in front of it ("+0091…" dials India).
            !rest.startsWith("00") && !rest.startsWith("+00")
        else -> false
    }
}

private val SENSITIVE_SEGMENTS = setOf("logs", "cookies", "secrets", "credentials")
// Name fragments of the app's own sensitive stores (the sealed cookie jar, credential
// files). Deliberately not "token"/"settings" alone: a student's own document may be
// called that, and the real settings store is refused by its exact name below.
private val SENSITIVE_NAME_PARTS = listOf("cookie", "secret", "password", "credential", "sealed")
private val SENSITIVE_NAMES = setOf("settings.json", "app.jsonl", "app.jsonl.1")

/**
 * True when [path] is a plain absolute path to a file staged under one of [stagedRoots]
 * and is not a sensitive store. String-level only: the platform layer additionally
 * canonicalizes (Android) and checks the file exists, so a symlink out of a staged
 * root is refused there. URI forms (`file://…`, `content://…`, any `scheme:`) are
 * refused here, as are `..`/`.` segments and backslashes.
 */
fun isShareableStagedPath(path: String, stagedRoots: List<String>): Boolean {
    if (path.isEmpty() || path.any { it.isISOControl() || it == '\\' }) return false
    // A trailing slash addresses a directory, not a staged file.
    if (!path.startsWith('/') || path.endsWith('/')) return false
    val segments = path.split('/').filter { it.isNotEmpty() }
    if (segments.isEmpty() || segments.any { it == "." || it == ".." }) return false
    val name = segments.last().lowercase()
    if (name.startsWith('.') || name in SENSITIVE_NAMES) return false
    // Backups/rotations of a sensitive store are the store ("settings.json.bak").
    if (SENSITIVE_NAMES.any { name.startsWith("$it.") }) return false
    // A sensitive word anywhere in the parent chain, not only as an exact segment:
    // "share/cookie-jar/notice.pdf" and "share/sealed/notice.pdf" are not staged docs.
    if (segments.dropLast(1).any { segment ->
            val lower = segment.lowercase()
            lower in SENSITIVE_SEGMENTS || SENSITIVE_NAME_PARTS.any { it in lower }
        }
    ) {
        return false
    }
    if (SENSITIVE_NAME_PARTS.any { it in name }) return false
    val normalized = "/" + segments.joinToString("/")
    return stagedRoots.any { root ->
        // A root carrying '.'/'..' is refused, never silently rewritten into a
        // different root than the caller named; a relative root likewise must
        // not silently become the absolute root of the same spelling.
        val rootSegments = root.split('/').filter { it.isNotEmpty() }
        if (!root.startsWith('/') ||
            rootSegments.any { it == "." || it == ".." } || root.any { it.isISOControl() || it == '\\' }
        ) {
            return@any false
        }
        val cleanRoot = "/" + rootSegments.joinToString("/")
        cleanRoot.length > 1 && normalized.startsWith("$cleanRoot/")
    }
}

/**
 * True for a plain staged-export basename (the PDF writers' `name`): no directory
 * part, no traversal, no leading dot, no sensitive-store word. The writers append
 * `.pdf` under the share root, so a name like `../../Documents/settings` must never
 * reach them — it would write outside the staged root entirely.
 */
fun isSafeStagedFileName(name: String): Boolean =
    name.length in 1..128 && !name.startsWith('.') && ".." !in name &&
        name.all { it in 'a'..'z' || it in 'A'..'Z' || it in '0'..'9' || it in "._-" } &&
        SENSITIVE_NAME_PARTS.none { it in name.lowercase() }

/** A plain `type/subtype` (or star-slash-star-style) MIME type; anything else is refused, not guessed. */
fun isSafeShareMime(mime: String): Boolean {
    val parts = mime.trim().lowercase().split('/')
    if (parts.size != 2) return false
    fun token(part: String) = part == "*" ||
        (part.isNotEmpty() && part.all { it in 'a'..'z' || it in '0'..'9' || it in "!#$&^_.+-" })
    return token(parts[0]) && token(parts[1])
}

private val SHARE_SECRET_MARKERS = listOf(
    // Bare field names too, not only "name=": a JSON dump spells them
    // {"session_id": "…"} / {"refreshToken": "…"} (lowercased here), which
    // the "=" forms never matched.
    "jsessionid", "phpsessid", "asp.net_sessionid", "sessionid", "session_id",
    // Quoted/camelCase JSON spellings too: {"cookie":"…"} / {"setCookie":"…"}
    // carry neither "cookie:" nor "set-cookie", and a bearer token separated
    // by a tab/newline is the same header "bearer " names.
    "set-cookie", "setcookie", "\"cookie\"", "cookie:", "cookie=",
    "authorization:", "authorization=", "bearer ", "bearer\t", "bearer\n", "bearer\r",
    "auth_token", "authtoken", "access_token", "accesstoken", "refresh_token",
    "refreshtoken", "id_token", "client_secret", "clientsecret",
    "api_key", "apikey", "x-api-key", "private_key", "privatekey", "otp_code", "otpcode",
    "pair_code", "paircode", "authcode", "verificationcode", "resetcode",
    "csrf", "-----begin",
    // A Cookie-Editor dump whose cookie names are all innocuous
    // ({"name":"auth","value":"…","httpOnly":true}) carries no marker
    // above; the dump's own field names are the marker.
    "httponly", "hostonly",
    "password:", "password=", "\"password\"", "passwd", "otp:", "otp=", "\"otp\"",
    "passphrase", "passcode", "secret:", "secret=", "\"secret\"",
    "token:", "token=", "\"token\"", "\"session\"", "session=",
)

/**
 * True when shared text carries an obvious live-session marker. `shareText` has no
 * caller today; this keeps a future one from putting ERP cookies or a credential on a
 * share sheet by accident. Deliberately narrow — ordinary prose about passwords in a
 * notice is not this function's business, but a bare credential dump is.
 */
private val JWT_SHAPE = Regex("eyJ[A-Za-z0-9_-]{8,}\\.")

fun containsShareSecretMarker(text: String): Boolean {
    val lower = text.lowercase()
    // `eyJ` is a JWT header's base64 start; case-sensitive, and shaped like
    // one (base64url run, then the segment dot): a bare substring also
    // matches ordinary words ("monkeyJump"), and a header with no payload
    // segment is not a credential.
    return JWT_SHAPE.containsMatchIn(text) || SHARE_SECRET_MARKERS.any { it in lower }
}

/** Payment-app deep-link schemes: `upi:mandate?…`, `paytmmp://pay?…`, `tez://upi/pay?…`. */
private val PAYMENT_LINK_SCHEMES = setOf(
    "upi", "paytmmp", "phonepe", "tez", "gpay", "bhim", "amazonpay", "mobikwik", "freecharge",
)

/**
 * True when shared/copied text carries a payment link: a payment-app deep
 * link (any UPI action, not only `upi:pay`, and the wallet apps' own
 * schemes), a URL under any scheme whose host/path/tail is payment-like
 * (the shared test above, whatever its scheme or host publicity — a pay
 * link on a private host, or under `ftp:`/`intent:`, is still a pay link),
 * or a bare gateway host/path (`razorpay.com/plink`, which receiving apps
 * auto-linkify). Payment is permanently out, so the share sheet and
 * clipboard are not a hand-off around the opener's refusal: `shareText`
 * has no caller today and `copyText` copies profile/log/theme text, and
 * this keeps a future caller (or an ERP field carrying a pay link) from
 * putting one on either. Ordinary prose about paying, a read-only fees
 * URL and an email address do not trip it.
 */
fun containsPaymentLink(text: String): Boolean {
    val lower = normalizedPaymentText(text).lowercase()
    // An intent URI naming a payment scheme (`#Intent;scheme=phonepe;end`)
    // is that app's deep link with the scheme in a parameter.
    if (PAYMENT_LINK_SCHEMES.any { "scheme=$it" in lower }) return true
    for (rawToken in text.split(Regex("\\s+"))) {
        // Fold fullwidth spellings first: `ｕｐｉ：／／ｐａｙ` and
        // `razorpay。com/plink` are the links they spell to a browser.
        val token = normalizedPaymentText(rawToken)
            .trim('"', '\'', '<', '>', '(', ')', '[', ']', '{', '}', ',', ';')
            .trimEnd('.', '!', '?')
        if (token.isEmpty()) continue
        // A `scheme://` URL under any scheme, found in the token itself:
        // searching the lowercased token and slicing the original by that
        // index misaligned whenever lowercasing changed a character's
        // length before the scheme (`İ` lowercases to two chars), cutting
        // into the host and missing the gateway.
        val marker = token.indexOf("://")
        var schemeStart = marker
        while (schemeStart > 0 &&
            (token[schemeStart - 1] in 'a'..'z' || token[schemeStart - 1] in 'A'..'Z' ||
                token[schemeStart - 1] in '0'..'9' || token[schemeStart - 1] in "+.-")
        ) {
            schemeStart--
        }
        val hasScheme = marker > schemeStart &&
            (token[schemeStart] in 'a'..'z' || token[schemeStart] in 'A'..'Z')
        // An opaque payment deep link (`upi:mandate?…`): the scheme at a
        // word boundary with a link-shaped remainder, so prose naming an
        // app (`PhonePe: pay at the office`) does not trip it.
        val tokenLower = token.lowercase()
        if (PAYMENT_LINK_SCHEMES.any { scheme ->
                var at = tokenLower.indexOf("$scheme:")
                var found = false
                while (at >= 0 && !found) {
                    val before = tokenLower.getOrNull(at - 1)
                    val rest = tokenLower.substring(at + scheme.length + 1)
                    found = (before == null || before !in 'a'..'z' && before !in '0'..'9' && before !in "+.-") &&
                        rest.isNotEmpty() &&
                        (rest.startsWith("pay") || rest.startsWith("mandate") || rest.startsWith("collect") ||
                            rest.any { it == '?' || it == '/' || it == '=' })
                    at = tokenLower.indexOf("$scheme:", at + 1)
                }
                found
            }
        ) {
            return true
        }
        val rest = if (hasScheme) token.substring(marker + 3) else token
        val authority = rest.takeWhile { it != '/' && it != '?' && it != '#' }
        if (!hasScheme) {
            // Bare form only when it is shaped like host[:port][/path]: a
            // dotted first segment of plain labels. `host=pay.razorpay.com`
            // in a log line and `a@pay.example.com` are not links.
            val labels = authority.substringBefore(':').split('.')
            val port = authority.substringAfter(':', missingDelimiterValue = "")
            if (labels.size < 2 || port.any { it !in '0'..'9' } || labels.any { label ->
                    label.isEmpty() || label.any { it !in 'a'..'z' && it !in 'A'..'Z' && it !in '0'..'9' && it != '-' && it != '%' }
                }
            ) {
                continue
            }
        }
        val host = authority.substringAfterLast('@').substringBefore(':')
        val afterAuthority = rest.substring(authority.length)
        val path = afterAuthority.substringBefore('#').substringBefore('?')
        // As in the generic opener, a bare "gateway" segment in shared text
        // is an ordinary word; with a fees/billing context (or any other
        // payment segment/token) it is still a payment link.
        if (isPaymentLikeHostAndPath(host, path, bareGatewayIsPayment = false) ||
            isPaymentLikeUrlTail(afterAuthority.removePrefix(path), bareGatewayIsPayment = false)
        ) {
            return true
        }
    }
    return false
}

/**
 * True when copied text is plainly personal (an email, a phone/Aadhaar-length
 * digit run, a registration number). Android uses it only to hide the
 * clipboard preview/history entry; iOS copies it local-only with no TTL
 * (off Universal Clipboard, still pasteable later on the same phone).
 * Pasting still works either way, so a user-initiated copy of their own
 * contact/address details is not impeded.
 *
 * Hand-scanned, not a regex: this runs on the main thread over whatever was
 * copied (a ~28k theme export, joined log lines), and the equivalent regex
 * backtracks quadratically over a long word with no '@' in it — seconds of
 * frozen UI for a clipboard-preview decision. Each scan below is linear and
 * keeps the regex's exact meaning.
 */
fun looksLikePersonalCopy(text: String): Boolean {
    fun wordChar(c: Char) = c.isLetterOrDigit() || c == '_'
    // Email: [\w.+-]+ @ [\w-]+ \. [\w.-]+, judged at each '@' only.
    for (at in text.indices) {
        if (text[at] != '@' || at == 0) continue
        if (!(wordChar(text[at - 1]) || text[at - 1] in ".+-")) continue
        var i = at + 1
        while (i < text.length && (wordChar(text[i]) || text[i] == '-')) i++
        if (i == at + 1 || i >= text.length || text[i] != '.') continue
        if (i + 1 < text.length && (wordChar(text[i + 1]) || text[i + 1] in ".-")) return true
    }
    // Digit run: \d [\d -]{8,} \d — within one maximal [0-9 -] run, the first
    // and last digits are at least 9 apart. (A leading '+' changes nothing:
    // the pattern can always start at the first digit instead.)
    var runFirstDigit = -1
    var runLastDigit = -1
    fun digitRunMatches() = runFirstDigit >= 0 && runLastDigit - runFirstDigit >= 9
    for (i in text.indices) {
        val c = text[i]
        when {
            c in '0'..'9' -> {
                if (runFirstDigit < 0) runFirstDigit = i
                runLastDigit = i
            }
            c == ' ' || c == '-' -> Unit
            else -> {
                if (digitRunMatches()) return true
                runFirstDigit = -1
                runLastDigit = -1
            }
        }
    }
    if (digitRunMatches()) return true
    // Registration number: \b \d{2} [A-Za-z]{3} \d{4} \b
    for (i in 0..text.length - 9) {
        fun asciiLetter(c: Char) = c in 'a'..'z' || c in 'A'..'Z'
        val regno = text[i] in '0'..'9' && text[i + 1] in '0'..'9' &&
            asciiLetter(text[i + 2]) && asciiLetter(text[i + 3]) && asciiLetter(text[i + 4]) &&
            text[i + 5] in '0'..'9' && text[i + 6] in '0'..'9' &&
            text[i + 7] in '0'..'9' && text[i + 8] in '0'..'9'
        if (!regno) continue
        val beforeOk = i == 0 || !wordChar(text[i - 1])
        val afterOk = i + 9 >= text.length || !wordChar(text[i + 9])
        if (beforeOk && afterOk) return true
    }
    return false
}

/**
 * The clipboard label for a copy the caller already knows is personal
 * (profile rows, a mentor message, log lines): [looksLikePersonalCopy]
 * cannot see an address, a name or a course title, so those copies rode
 * the ordinary clipboard — preview/history on Android, Universal
 * Clipboard on iOS — while an email beside them was protected. Callers
 * that know, say so with this label; the platform copy paths treat it
 * as personal whatever the text looks like.
 */
const val PERSONAL_COPY_LABEL = "personal"

/** True when a copy is personal by the caller's [label] or by its [text]'s shape. */
fun isPersonalCopy(label: String, text: String): Boolean =
    label == PERSONAL_COPY_LABEL || looksLikePersonalCopy(text)

/**
 * True when a copy's [label] says the text itself is a live secret (the
 * Developer screen's ERP cookies, a future OTP/password/token copy): a
 * bare 6-digit OTP or an innocuously-named cookie value has no shape
 * [containsShareSecretMarker] or [looksLikePersonalCopy] can see, so
 * the label is the only signal the platform copy paths get. Word-wise,
 * so a label like "Shipping" (contains "pin") or "Tokenomics" stays
 * ordinary.
 */
fun isSensitiveCopyLabel(label: String): Boolean =
    label.lowercase().split(Regex("[^a-z0-9]+")).any {
        it in setOf(
            "cookie", "cookies", "otp", "password", "passwd", "passphrase",
            "passcode", "secret", "secrets", "token", "tokens", "session",
            "sessions", "pin", "credential", "credentials", "csrf",
        )
    }
