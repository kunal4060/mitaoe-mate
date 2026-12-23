package mitaoemate.features.erp

import mitaoemate.platform.isPaymentLikeExternalUrl
import mitaoemate.platform.isPaymentLikeHostAndPath
import mitaoemate.platform.isPaymentLikeUrlTail
import mitaoemate.platform.isSafeContactUrl
import mitaoemate.platform.isSafeExternalUrl

/**
 * Payment is permanently out of MITAOE Mate (Kunal's decision, as in MITAOE Mate): fees are
 * read-only display, and there is no Pay Now, no gateway and no payment WebView or browser
 * hand-off, ever. The ERP's payment menu items are known-but-excluded, mirroring
 * `EXCLUDED_MENU_LABELS` in `rust/erp-proto/src/pagespec.rs`; this guard is the WebView-side
 * enforcement of the same list, because the in-app ERP browser renders the portal's own menu
 * and pages, payment items included. Every route to a payment page — search, an in-page
 * click, a recent page, reopening after sign-in, a form POST or a server redirect to a
 * gateway — is refused here or in the scripts, with [ERP_PAYMENT_NOTICE] shown instead.
 */

/** Shown whenever a payment route is refused; the student stays on the ERP page they were on. */
internal const val ERP_PAYMENT_NOTICE =
    "Online payment isn't available in MITAOE Mate, so that page was stopped. Fees here are read-only."

/**
 * ERP menu labels that must never be listed, opened or recorded. Keep in sync with pagespec.
 * "Apply for Exam Fees" is the exam-fee payment/submit route under a non-payment name:
 * fees stay read-only, so applying for (and paying) them never opens here either.
 */
internal val ERP_EXCLUDED_MENU_LABELS =
    listOf("Online Payment", "Online Payment Hostel", "Apply for Exam Fees")

/**
 * Labels compared the way Rust's `is_excluded_menu_label` compares them: ASCII alphanumerics
 * only, lower-cased, so "online-payment.", "Online  Payment" and "ONLINE PAYMENT" are all the
 * same item. The label alone decides — a payment item that drifted into another section is
 * still a payment item.
 */
internal fun normalizeErpLabel(label: String): String =
    foldErpLabel(label).filter { it in 'a'..'z' || it in 'A'..'Z' || it in '0'..'9' }.lowercase()

/**
 * [label] with full-width ASCII and accented Latin letters folded to plain ASCII, so
 * "Ｐａｙ Ｎｏｗ" and "Páy Now" are the pay action they read as, not a label with its
 * letters filtered away. The scripts fold the same way with NFKD — which also folds
 * Latin Extended ("Pāy", "Ṗay"), so the native fold must too, or the same label is
 * refused in the page and listed by search. Cyrillic/Greek look-alikes ("Pаy" with a
 * Cyrillic а) fold as well: NFKD leaves them, but they read as the pay action.
 */
private fun foldErpLabel(label: String): String = buildString(label.length) {
    var i = 0
    while (i < label.length) {
        val ch = label[i]
        // Mathematical alphanumeric letters ("𝐏𝐚𝐲") are surrogate pairs; NFKD
        // folds them in the scripts, so decode the pair here too.
        if (ch.isHighSurrogate() && i + 1 < label.length && label[i + 1].isLowSurrogate()) {
            val codePoint = 0x10000 + ((ch.code - 0xD800) shl 10) + (label[i + 1].code - 0xDC00)
            val folded = foldMathErpLetter(codePoint)
            if (folded != null) {
                append(folded)
                i += 2
                continue
            }
        }
        i++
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
                else -> foldExtendedErpLetter(ch.code) ?: ch.toString()
            },
        )
    }
}

/** Latin Extended-A/Additional base letters and Cyrillic/Greek look-alikes, by code point. */
private fun foldExtendedErpLetter(code: Int): String? = when (code) {
    // Latin Extended-A (Ā..ſ): each run is one base letter with its marks.
    in 0x100..0x105 -> "a"
    in 0x106..0x10D -> "c"
    in 0x10E..0x111 -> "d"
    in 0x112..0x11B -> "e"
    in 0x11C..0x123 -> "g"
    in 0x124..0x127 -> "h"
    in 0x128..0x131 -> "i"
    in 0x132..0x133 -> "ij"
    in 0x134..0x135 -> "j"
    in 0x136..0x138 -> "k"
    in 0x139..0x142 -> "l"
    in 0x143..0x14B -> "n"
    in 0x14C..0x151 -> "o"
    in 0x152..0x153 -> "oe"
    in 0x154..0x159 -> "r"
    in 0x15A..0x161 -> "s"
    in 0x162..0x167 -> "t"
    in 0x168..0x173 -> "u"
    in 0x174..0x175 -> "w"
    in 0x176..0x178 -> "y"
    in 0x179..0x17E -> "z"
    0x17F -> "s"
    // Latin Extended Additional (Ạ..ỿ), same runs.
    in 0x1E00..0x1E01, in 0x1E9A..0x1E9A, in 0x1EA0..0x1EB7 -> "a"
    in 0x1E02..0x1E07 -> "b"
    in 0x1E08..0x1E09 -> "c"
    in 0x1E0A..0x1E13 -> "d"
    in 0x1E14..0x1E1D, in 0x1EB8..0x1EC7 -> "e"
    in 0x1E1E..0x1E1F -> "f"
    in 0x1E20..0x1E21 -> "g"
    in 0x1E22..0x1E2B, 0x1E96 -> "h"
    in 0x1E2C..0x1E2F, in 0x1EC8..0x1ECB -> "i"
    in 0x1E30..0x1E35 -> "k"
    in 0x1E36..0x1E3D -> "l"
    in 0x1EFA..0x1EFB -> "ll"
    in 0x1E3E..0x1E43 -> "m"
    in 0x1E44..0x1E4B -> "n"
    in 0x1E4C..0x1E53, in 0x1ECC..0x1EE3 -> "o"
    in 0x1E54..0x1E57 -> "p"
    in 0x1E58..0x1E5F -> "r"
    in 0x1E60..0x1E69, in 0x1E9B..0x1E9E -> "s"
    in 0x1E6A..0x1E71, 0x1E97 -> "t"
    in 0x1E72..0x1E7B, in 0x1EE4..0x1EF1 -> "u"
    in 0x1E7C..0x1E7F, in 0x1EFC..0x1EFD -> "v"
    in 0x1E80..0x1E89, 0x1E98 -> "w"
    in 0x1E8A..0x1E8D -> "x"
    in 0x1E8E..0x1E8F, 0x1E99, in 0x1EF2..0x1EF9, in 0x1EFE..0x1EFF -> "y"
    in 0x1E90..0x1E95 -> "z"
    // Cyrillic and Greek letters that read as ASCII (А В Е К М Н О Р С Т Х а е о р с у х…).
    0x391, 0x3B1, 0x410, 0x430 -> "a"
    0x392, 0x412 -> "b"
    0x421, 0x441 -> "c"
    0x501 -> "d"
    0x395, 0x3B5, 0x415, 0x435 -> "e"
    0x397, 0x41D, 0x43D, 0x4BA, 0x4BB -> "h"
    0x399, 0x3B9, 0x406, 0x456 -> "i"
    0x408, 0x458 -> "j"
    0x39A, 0x3BA, 0x41A, 0x43A -> "k"
    0x39C, 0x41C, 0x43C -> "m"
    0x39D, 0x3B7 -> "n"
    0x39F, 0x3BF, 0x41E, 0x43E -> "o"
    0x3A1, 0x3C1, 0x420, 0x440 -> "p"
    0x405, 0x455 -> "s"
    0x3A4, 0x3C4, 0x422, 0x442 -> "t"
    0x3C5 -> "u"
    0x3BD -> "v"
    0x3C9, 0x51D -> "w"
    0x3A7, 0x3C7, 0x425, 0x445 -> "x"
    0x423, 0x443 -> "y"
    0x396 -> "z"
    // Circled/parenthesized letters ("ⓟⓐⓨ", "⒫⒜⒴") and small-cap/modifier
    // spellings ("ᴘᴀʏ"), which NFKD also folds in the scripts.
    in 0x24B6..0x24CF -> ('a' + (code - 0x24B6)).toString()
    in 0x24D0..0x24E9 -> ('a' + (code - 0x24D0)).toString()
    in 0x249C..0x24B5 -> ('a' + (code - 0x249C)).toString()
    0x1D00, 0x1D43 -> "a"
    0x1D03, 0x1D47 -> "b"
    0x1D04, 0x1D9C -> "c"
    0x1D05, 0x1D48 -> "d"
    0x1D07, 0x1D49, 0x212F -> "e"
    0xA730, 0x1DA0 -> "f"
    0x262, 0x1D4D -> "g"
    0x29C, 0x2B0, 0x210E -> "h"
    0x1D09, 0x2071 -> "i"
    0x1D0A, 0x2B2 -> "j"
    0x1D0B, 0x1D4F -> "k"
    0x29F, 0x2E1 -> "l"
    0x1D0D, 0x1D50 -> "m"
    0x274, 0x207F -> "n"
    0x1D0F, 0x1D52, 0x2134 -> "o"
    0x1D18, 0x1D56 -> "p"
    0x280, 0x1D19, 0x2B3 -> "r"
    0xA731, 0x2E2 -> "s"
    0x1D1B, 0x1D57 -> "t"
    0x1D1C, 0x1D58 -> "u"
    0x1D20, 0x1D5B -> "v"
    0x1D21, 0x2B7 -> "w"
    0x2E3 -> "x"
    0x28F, 0x2B8 -> "y"
    0x1D22, 0x1DBB -> "z"
    // IPA letters that read as ASCII ("Pɑy" is the pay action; filtering ɑ
    // away left "py" and listed it), the Cyrillic/Greek look-alikes the runs
    // above missed (в, β, μ, ϲ), modifier capitals ("ᴾᴬʸ", which NFKD folds
    // in the scripts), roman numerals ("payⅿent"), letterlike symbols
    // ("℗ay") and ligatures, for the same script parity.
    0x250, 0x251, 0x252 -> "a"
    0x432, 0x3B2 -> "b"
    0x3F2, 0x3F9 -> "c"
    0x259, 0x25B, 0x25C -> "e"
    0x254, 0x275 -> "o"
    0x28A, 0x3BC -> "u"
    0x1D2C -> "a"
    0x1D2E -> "b"
    0x1D30 -> "d"
    0x1D31 -> "e"
    0x1D33 -> "g"
    0x1D34 -> "h"
    0x1D35 -> "i"
    0x1D36 -> "j"
    0x1D37 -> "k"
    0x1D38 -> "l"
    0x1D39 -> "m"
    0x1D3A -> "n"
    0x1D3C -> "o"
    0x1D3E -> "p"
    0x1D3F -> "r"
    0x1D40 -> "t"
    0x1D41 -> "u"
    0x2C7D -> "v"
    0x1D42 -> "w"
    0x2160, 0x2170 -> "i"
    0x2161, 0x2171 -> "ii"
    0x2162, 0x2172 -> "iii"
    0x2163, 0x2173 -> "iv"
    0x2164, 0x2174 -> "v"
    0x2165, 0x2175 -> "vi"
    0x2166, 0x2176 -> "vii"
    0x2167, 0x2177 -> "viii"
    0x2168, 0x2178 -> "ix"
    0x2169, 0x2179 -> "x"
    0x216A, 0x217A -> "xi"
    0x216B, 0x217B -> "xii"
    0x216C, 0x217C -> "l"
    0x216D, 0x217D -> "c"
    0x216E, 0x217E -> "d"
    0x216F, 0x217F -> "m"
    0x212B -> "a"
    0x212C -> "b"
    0x2102, 0x212D -> "c"
    0x2145, 0x2146 -> "d"
    0x2130, 0x2147 -> "e"
    0x2131 -> "f"
    0x210D -> "h"
    0x2110, 0x2111, 0x2148 -> "i"
    0x2149 -> "j"
    0x212A -> "k"
    0x2112 -> "l"
    0x2115 -> "n"
    0x2126 -> "o"
    0x2117, 0x2118, 0x2119 -> "p"
    0x211A -> "q"
    0x211B, 0x211C, 0x211D -> "r"
    0x2124 -> "z"
    0xFB00 -> "ff"
    0xFB01 -> "fi"
    0xFB02 -> "fl"
    0xFB03 -> "ffi"
    0xFB04 -> "ffl"
    0xFB05, 0xFB06 -> "st"
    else -> null
}

/** A mathematical alphanumeric letter/digit ("𝐏", "𝗉", "𝟏") as plain ASCII, or null. */
private fun foldMathErpLetter(codePoint: Int): String? {
    // Thirteen styled alphabets of 52 (A-Z then a-z), bold through monospace.
    val alphabets = intArrayOf(
        0x1D400, 0x1D434, 0x1D468, 0x1D49C, 0x1D4D0, 0x1D504, 0x1D538,
        0x1D56C, 0x1D5A0, 0x1D5D4, 0x1D608, 0x1D63C, 0x1D670,
    )
    for (start in alphabets) {
        val offset = codePoint - start
        if (offset in 0..51) return ('a' + offset % 26).toString()
    }
    // Five styled digit blocks of ten.
    if (codePoint in 0x1D7CE..0x1D7FF) return ('0' + (codePoint - 0x1D7CE) % 10).toString()
    // Squared and negative-circled letters ("🅿ay"), which NFKD folds in the
    // scripts; the negative-squared set exists for A/B/O/P only. Regional
    // indicators spell the same label as flag emoji.
    if (codePoint in 0x1F130..0x1F149) return ('a' + (codePoint - 0x1F130)).toString()
    if (codePoint in 0x1F150..0x1F169) return ('a' + (codePoint - 0x1F150)).toString()
    if (codePoint in 0x1F1E6..0x1F1FF) return ('a' + (codePoint - 0x1F1E6)).toString()
    return when (codePoint) {
        0x1F170 -> "a"
        0x1F171 -> "b"
        0x1F17E -> "o"
        0x1F17F -> "p"
        else -> null
    }
}

private val EXCLUDED_NORMALIZED = ERP_EXCLUDED_MENU_LABELS.map(::normalizeErpLabel).toSet()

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
    // The exam-fee application, however it is printed (the needle check in
    // isBlockedErpTitle catches it with words around it too).
    "applyforexamfee",
    "applyexamfee",
    "applyexamfees",
    "examfee",
    "examfees",
    "examinationfee",
    "examinationfees",
    "applyforexaminationfee",
    "applyforexaminationfees",
    // The reversed flat spellings of the same application.
    "feeexam",
    "feesexam",
    "feeexamination",
    "feesexamination",
)

/**
 * True when a normalised label/route carries the exam-fee needle ("examfee" inside
 * "applyforexamfees", "examinationfee" inside "applyforexaminationfees"), mirroring
 * Rust's pagespec needle. "Exam Feedback" is not an exam fee — its normalised form
 * starts with the same letters — so the feedback spelling is removed first; a label
 * naming both ("Exam Feedback and Exam Fees") still carries the needle afterwards.
 */
private fun containsExamFeeNeedle(normalized: String): Boolean {
    val withoutFeedback = normalized
        .replace("examinationfeedback", "")
        .replace("examfeedback", "")
    // Forward and reversed flat spellings ("examfee", "feesexamination");
    // the feedback removal above keeps "feeexamfeedback" (fees beside exam
    // feedback) out of the reversed needles.
    return "examfee" in withoutFeedback || "examinationfee" in withoutFeedback ||
        "feeexam" in withoutFeedback || "feesexam" in withoutFeedback ||
        "feeexamination" in withoutFeedback || "feesexamination" in withoutFeedback
}

/**
 * True when [words] name an exam fee with the words apart or reversed ("Fees for
 * Exam", "Apply Exam Fee"), which the flat needle cannot see. "Fees Details" and
 * "Exam Feedback" each carry only one side of the pair and stay listed.
 */
private fun isExamFeeWords(words: List<String>): Boolean =
    words.any { it == "exam" || it == "examination" } &&
        words.any { it == "fee" || it == "fees" }

/** True when [title] is one of the excluded ERP payment menu items, however the portal prints it. */
internal fun isExcludedErpLabel(title: String): Boolean {
    val normalized = normalizeErpLabel(title)
    return normalized.isNotEmpty() &&
        (normalized in EXCLUDED_NORMALIZED || containsExamFeeNeedle(normalized) ||
            isExamFeeWords(titleWords(title)))
}

/**
 * True when [title] names a payment page or pay action and must never be opened or recorded.
 * The exact-label set alone is not enough: "Proceed to Pay Fees", "Pay Fees Now" and
 * "PayHostel" are the same route with words added, so a standalone (or camel-case) "pay"
 * word blocks too. "Payroll"/"Fees Payable" stay listed — they are information, not an action:
 * the "pay" in "payable" is not the verb, so "...payable" after a
 * fee/bill/hostel/online prefix, with only a benign amount/details suffix
 * ("Fees Payable Details", "Bill Payable Amount"), is not caught by that
 * prefix ("feespay" itself, and "feespayablenow", still are). The exam-fee application ("Apply for Exam Fees" and its
 * variants) blocks the same way, by needle and by word pair; "Exam Feedback" does not.
 */
internal fun isBlockedErpTitle(title: String): Boolean {
    val normalized = normalizeErpLabel(title)
    if (normalized.isEmpty()) return false
    // "checkout" anywhere, like "payment": this ERP has no library module for
    // it to mean instead, and "feecheckout" has no word boundary to split on.
    if (normalized in PAY_ACTION_NORMALIZED || "payment" in normalized || "checkout" in normalized) return true
    if (containsExamFeeNeedle(normalized)) return true
    if (PAY_ACTION_PREFIXES.any { prefix ->
            normalized.startsWith(prefix) && !isPayableExemption(normalized, prefix)
        }
    ) return true
    // Flat compounds with a word glued in front ("upipay", "hostelfeepay",
    // "cardpay", "pleasepaynow", "payviaupi", "viapaytm") have no boundary
    // for the prefix/word rules to split on and slipped through: a label
    // ending in the pay verb, carrying a pay-action token anywhere, or
    // ending in a payment method is the same route. No ordinary title ends
    // in "pay"/"upi" ("display" ends in "lay", "company" in "pany",
    // "payroll"/"payable" do not end in "pay"), and the gateway names are
    // distinctive enough to match anywhere, as in the URL token scan.
    if (normalized.length > 3 &&
        (normalized.endsWith("pay") || normalized.endsWith("upi") || normalized.endsWith("remit"))
    ) return true
    if (PAY_ACTION_TOKENS.any { it in normalized }) return true
    // The same action under its fee-office names: remittance and challan
    // generation are how Indian ERPs label the payment page, and net
    // banking is the method with the verb left off.
    if ("challan" in normalized || "netbanking" in normalized || "internetbanking" in normalized) return true
    val words = titleWords(title)
    if (words.any { it in PAY_ACTION_WORDS }) return true
    // "Paying Fees" is the action; "Paying Guest" (hostel information) is not.
    if (words.zipWithNext().any { (first, second) -> first == "paying" && (second == "fee" || second == "fees") }) {
        return true
    }
    // The exam fee with its words apart or reversed ("Fees for Exam").
    return isExamFeeWords(words)
}

/** Pay-action tokens that block anywhere in a flat compound, not only at its start. */
private val PAY_ACTION_TOKENS = listOf(
    "paynow", "payonline", "payfee", "payfees", "payhostel", "paybill",
    "paylink", "payingfee", "googlepay", "paytm", "phonepe", "billdesk",
    "ccavenue", "easebuzz", "cashfree",
)

/**
 * Prefixes whose "pay" can be the start of the adjective "payable" ("Fees Payable",
 * "Bill Payable"): an amount-due heading, read-only information. The exemption
 * is not exact-ending only — "Fees Payable Details" and "Bill Payable Amount"
 * are the same heading with its noun attached — but only a benign
 * amount/details suffix is exempt: "Fees Payable Now" is the pay action and
 * still blocks, as do the payment/checkout needles anywhere in the label.
 */
private val PAYABLE_PREFIXES = setOf("feepay", "feespay", "onlinepay", "hostelpay", "billpay")

/** Benign nouns that may follow "...payable" in an amount-due heading, longest first. */
private val PAYABLE_BENIGN_SUFFIXES = listOf(
    "information", "details", "detail", "amounts", "amount", "balance",
    "status", "summary", "history", "statement", "total", "info",
)

/** True when [normalized]'s [prefix] is the "pay" of a benign "...payable…" heading. */
private fun isPayableExemption(normalized: String, prefix: String): Boolean {
    if (prefix !in PAYABLE_PREFIXES) return false
    var rest = normalized.removePrefix(prefix)
    if (!rest.startsWith("able")) return false
    rest = rest.removePrefix("able")
    while (rest.isNotEmpty()) {
        val suffix = PAYABLE_BENIGN_SUFFIXES.firstOrNull { rest.startsWith(it) } ?: return false
        rest = rest.removePrefix(suffix)
    }
    return true
}

/** Concatenated pay actions with a suffix the exact set cannot enumerate ("paynowplease"). */
private val PAY_ACTION_PREFIXES = listOf(
    "paynow", "payonline", "payfees", "proceedtopay", "makepayment",
    "checkout", "epay", "mpay", "quickpay", "instapay", "payingfee",
    "payfee", "feepay", "feespay", "onlinepay", "hostelpay", "payhostel",
    "billpay", "paybill", "paylink", "gpay", "googlepay",
    "paytm", "phonepe", "razorpay", "billdesk", "ccavenue", "easebuzz",
    "cashfree", "juspay", "remit", "challan", "echallan",
)

/** Standalone (or camel-case) words that name the pay action wherever they sit in a title. */
private val PAY_ACTION_WORDS = setOf(
    "pay", "payments", "checkout", "epay", "mpay", "quickpay", "instapay",
    "billpay", "paybill", "paylink", "gpay", "googlepay", "upi",
    "paytm", "phonepe", "razorpay", "billdesk", "ccavenue", "easebuzz",
    "cashfree", "juspay",
    // Fee-office names and bank-transfer methods, named on their own.
    "remit", "remittance", "challan", "echallan", "neft", "rtgs", "imps",
)

/**
 * [title]'s words, split on punctuation, camel-case, acronym and
 * letter/digit boundaries, lower-cased. The digit split keeps "Pay123",
 * "123Pay" and "Pay2Fee" from hiding the verb inside one alphanumeric
 * token; the acronym split (an upper-case run ending before a lower-case
 * letter) keeps "XPayNow"/"UPIPay" from doing the same.
 */
internal fun titleWords(title: String): List<String> {
    val words = mutableListOf<String>()
    val word = StringBuilder()
    fun flush() {
        if (word.isNotEmpty()) words += word.toString().lowercase()
        word.clear()
    }
    val folded = foldErpLabel(title)
    for (i in folded.indices) {
        val ch = folded[i]
        val prev = word.lastOrNull()
        when {
            ch !in 'a'..'z' && ch !in 'A'..'Z' && ch !in '0'..'9' -> flush()
            prev != null && (
                (ch in 'A'..'Z' && prev in 'a'..'z') ||
                    (ch in 'A'..'Z' && prev in 'A'..'Z' &&
                        folded.getOrNull(i + 1)?.let { it in 'a'..'z' } == true) ||
                    (ch in '0'..'9' && prev !in '0'..'9') ||
                    (ch !in '0'..'9' && prev in '0'..'9')
                ) -> {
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
 *
 * A write-action page is blocked the same way while submit is disabled
 * ([isWriteErpPage], ErpWriteGuard.kt): the browser must not be a bypass
 * around the hub's disabled actions, so search, recents, history and
 * reopening refuse it exactly as they refuse a payment page. Payment is
 * judged first everywhere a notice is chosen.
 */
internal fun isBlockedErpPage(page: ErpPage): Boolean =
    isBlockedErpTitle(page.title) || isPaymentLikeErpMenuUrl(page.url) || isWriteErpPage(page)

/**
 * True when a menu `data-url` (usually ERP-relative, sometimes absolute or
 * protocol-relative) resolves to a payment-like route. The query/fragment tail is
 * segment-scanned only, as everywhere here: ERP session tokens there are not
 * substring-scanned, but a `?next=/payonline` route still counts.
 */
internal fun isPaymentLikeErpMenuUrl(url: String): Boolean {
    val trimmed = url.trim()
    if (trimmed.isEmpty()) return false
    val absolute = when {
        trimmed.startsWith("https://", ignoreCase = true) ||
            trimmed.startsWith("http://", ignoreCase = true) -> trimmed
        trimmed.startsWith("//") -> "https:$trimmed"
        else -> ErpScripts.ORIGIN + "/" + trimmed.trimStart('/')
    }
    return isPaymentLikeErpUrl(absolute)
}

/**
 * True when a menu `data-url` is one search may list, record or open at all:
 * ERP-relative, or an absolute ERP https URL, bounded like every other menu
 * url. Anything else (`javascript:`, an off-ERP https link planted in a
 * data-url, a protocol-relative or backslash form that resolves off ERP in a
 * browser) is not a menu page. This lives in the common guard for the same
 * reason [isBlockedErpPage] does: Android's browser had this check while
 * iOS's page list judged only length and title, so a `javascript:` sidebar
 * item was listed and clickable on one platform and refused on the other.
 */
internal fun isSafeErpMenuUrl(url: String): Boolean {
    if (url.isEmpty() || url.length > 2048) return false
    if (url.startsWith("//") || url.any { it == '\\' || it.code <= 0x20 || it.code == 0x7f }) return false
    val colon = url.indexOf(':')
    val scheme = if (colon > 0 && url.take(colon).none { it == '/' || it == '?' || it == '#' }) {
        url.take(colon).lowercase()
    } else {
        ""
    }
    if (scheme.isEmpty()) return true
    return scheme == "https" && erpAddress(url)?.erp == true && !hasUserinfo(url)
}

/**
 * True when a menu `data-url` is a download, not a page: PAGES never lists one, so
 * search must not offer one from recents and a visit must not record one either
 * (a stored recent, or a `downloadPdf/…` data-url with no slash for the native
 * `/download` check to see). Only the path is judged — a fees page whose query
 * mentions a download is still the fees page.
 */
internal fun isErpDownloadMenuUrl(url: String): Boolean {
    // Judge the path the server/browser resolves, not its spelling: a
    // percent-encoded ("%64ownloadPdf", "student%2fdownload") or backslash
    // ("student\download") route is the same download with the slash or the
    // "d" disguised, and used to be listed and recorded as a page.
    val path = percentDecodedErpPath(url.substringBefore('?').substringBefore('#'))
        .replace('\\', '/').lowercase()
    return path.startsWith("download") || "/download" in path
}

/** [path] with `%XX` escapes decoded repeatedly (bounded), printable ASCII only. */
internal fun percentDecodedErpPath(path: String): String {
    var current = path
    repeat(3) {
        if ('%' !in current) return current
        val out = StringBuilder(current.length)
        var i = 0
        while (i < current.length) {
            val hex = if (current[i] == '%' && i + 2 < current.length) {
                current.substring(i + 1, i + 3).toIntOrNull(16)
            } else {
                null
            }
            if (hex != null && hex in 0x20..0x7E) {
                out.append(hex.toChar())
                i += 3
            } else {
                out.append(current[i])
                i++
            }
        }
        val next = out.toString()
        if (next == current) return current
        current = next
    }
    return current
}

/**
 * Every URL that is a payment page in any of [lists]. Search judges its menu list and its
 * recents together: a URL that is a payment page in one list must not be offered from the
 * other under an innocent title recorded earlier. A stored recent carries only the safe
 * route (its enc segment stripped), so the same page is also matched by safe route: a
 * payment menu item (`/<enc>/student/content`, judged by its label) blocks the innocent
 * recent (`/student/content`) recorded for it, and the reverse.
 */
internal fun blockedErpPageUrls(vararg lists: List<ErpPage>): Set<String> {
    val all = lists.flatMap { it }
    val blocked = all.filter(::isBlockedErpPage)
    val blockedUrls = blocked.map { it.url }.toSet()
    val blockedRoutes = blocked.map { erpSafeRoute(it.url) }.filter { it.isNotEmpty() }.toSet()
    return all.filter {
        it.url in blockedUrls || erpSafeRoute(it.url).let { route -> route.isNotEmpty() && route in blockedRoutes }
    }.map { it.url }.toSet()
}

/**
 * [this] without any payment page: search results, recents and history all pass through here.
 * A URL that appears under both a payment title and an innocent one is dropped entirely —
 * the menu's data-url is opaque, so the innocent label cannot prove it is a different page.
 * The safe route counts as the same URL here too, for the stored-recent spelling above.
 */
internal fun List<ErpPage>.withoutBlockedErpPages(): List<ErpPage> {
    val blockedUrls = blockedErpPageUrls(this)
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
 * The exam-fee route is judged here too, since the shared platform list has no
 * exam-fee needle: an "Apply for Exam Fees" endpoint behind an innocent label,
 * a form action posting to it, or a redirect landing on it is a payment page.
 */
internal fun isPaymentLikeErpUrl(url: String): Boolean {
    val address = erpAddress(url) ?: return false
    if (isPaymentLikeHostAndPath(address.host, erpUrlPath(url))) return true
    val afterAuthority = url.substringAfter("://", "")
        .let { it.substring(it.indexOfFirst { c -> c == '/' || c == '?' || c == '#' }.coerceAtLeast(0)) }
    val tail = afterAuthority.removePrefix(erpUrlPath(url))
    return isPaymentLikeUrlTail(tail) || isExamFeeErpRoute(address.host, erpUrlPath(url), tail)
}

/**
 * True when [host]/[path] (or a query/fragment [tail] segment) is the exam-fee
 * route, however spelled: flat ("applyForExamFees", percent-encoded), segmented
 * ("exam/fees", "fees/exam") or in the tail ("?next=/examfee", "#/apply/exam/fee").
 * The tail is segment-scanned like everywhere here, with adjacent exam/fee
 * segments counting as the route; "examFeedback" and "feesDetails" are not it.
 */
private fun isExamFeeErpRoute(host: String, path: String, tail: String): Boolean {
    val decodedPath = percentDecodedErpPath(path)
    if (containsExamFeeNeedle(normalizeErpLabel(host + decodedPath))) return true
    if (isExamFeeWords(titleWords(host + " " + decodedPath))) return true
    val tailSegments = percentDecodedErpPath(tail).lowercase()
        .split(Regex("[^a-z0-9]+")).filter { it.isNotEmpty() }
    if (tailSegments.any { containsExamFeeNeedle(it) }) return true
    return tailSegments.zipWithNext().any { (first, second) ->
        isExamFeeWords(listOf(first, second))
    }
}

/** What the ERP WebView may do with a navigation it is asked about. */
internal enum class ErpNavigation {
    /** ERP itself, except its payment page (any method: login and ERP forms POST same-origin). */
    LoadInWebView,

    /** A link the student tapped that leaves ERP for somewhere ordinary: the browser's. */
    OpenExternal,

    /** A pay link: never handed to the browser, never loaded; the notice shows instead. */
    BlockPayment,

    /**
     * A write action while submit is disabled: a write-shaped ERP route, or a
     * form POST to ERP (the login form excepted). Never loaded; the write
     * notice shows instead. In a subframe it is refused silently, as payment.
     */
    BlockWrite,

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
 * page starts ([erpPageStartedBlocked]); this decides everything Android does ask about,
 * including server redirects (`isRedirect`) and tapped links (`hasGesture`).
 */
internal fun erpNavigation(
    url: String,
    isMainFrame: Boolean,
    hasGesture: Boolean,
    isRedirect: Boolean,
    method: String,
): ErpNavigation {
    val scheme = url.substringBefore(':', "").lowercase()
    if (erpAddress(url)?.erp == true) {
        // ERP's own payment page is still a payment page: being same-origin does not make
        // it loadable. A userinfo-disguised ERP URL is refused too, as off ERP. A write
        // action is refused the same way while submit is disabled: its route, and any
        // form POST to ERP but the login form (read pages load in place by XHR, which
        // is not a navigation and never reaches this policy).
        return when {
            hasUserinfo(url) -> ErpNavigation.BlockScheme
            isPaymentLikeErpUrl(url) ->
                if (isMainFrame) ErpNavigation.BlockPayment else ErpNavigation.BlockOffErp
            isWriteLikeErpUrl(url) || isBlockedErpFormPost(url, method) ->
                if (isMainFrame) ErpNavigation.BlockWrite else ErpNavigation.BlockOffErp
            else -> ErpNavigation.LoadInWebView
        }
    }
    if (scheme !in SAFE_SCHEMES) return ErpNavigation.BlockScheme
    if (!isMainFrame) return ErpNavigation.BlockOffErp
    // Mail and phone links are not web pages and cannot be a gateway; a tapped,
    // strictly parsed one keeps going out. A script-triggered one does not.
    if (scheme == "mailto" || scheme == "tel") {
        return if (hasGesture && method.equals("GET", ignoreCase = true) && isSafeContactUrl(url)) {
            ErpNavigation.OpenExternal
        } else {
            ErpNavigation.BlockScheme
        }
    }
    // A POST or a server redirect off ERP is how a gateway is reached; a navigation with no
    // tap behind it is the page sending itself away. None of them is handed to the browser.
    if (isRedirect || !hasGesture || !method.equals("GET", ignoreCase = true)) {
        return ErpNavigation.BlockOffErp
    }
    // A tapped GET link: an ordinary https page goes to the browser, a pay link goes
    // nowhere, and anything the generic opener would refuse (userinfo disguise, IP
    // literal, intranet host, non-443 port) is refused here too.
    return when {
        isPaymentLikeErpUrl(url) || isPaymentLikeExternalUrl(url) -> ErpNavigation.BlockPayment
        isSafeExternalUrl(url) -> ErpNavigation.OpenExternal
        else -> ErpNavigation.BlockScheme
    }
}

/** True when [url]'s authority carries userinfo (`https://anything@host/…`). */
private fun hasUserinfo(url: String): Boolean {
    // A backslash ends the authority in a browser ("https://erp\@evil" is ERP's
    // own path), so an "@" after one is not userinfo.
    val authority = url.substringAfter("://", "").substringBefore('/').substringBefore('\\')
        .substringBefore('?').substringBefore('#')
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
internal fun erpPageStartedBlocked(url: String): Boolean {
    val address = erpAddress(url) ?: return false
    // A write-shaped route stops here too (a form POST or redirect landing
    // on it): the caller picks the write notice for it, payment first.
    return !address.erp || hasUserinfo(url) || isPaymentLikeErpUrl(url) || isWriteLikeErpUrl(url)
}
