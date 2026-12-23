package mitaoemate.features.od

/**
 * OD apply feature flag: OFF. The form was captured whole from the
 * real ERP on 22 Dec 2026 (docs/WRITE-FORM-CAPTURE-22DEC.md:
 * Session, OD / Leave Type, OD Leave Type, OD Event with empty
 * options, From/To Date dd/mm/yyyy, Reason, optional Upload
 * Document) and the form screen renders the discovered schema
 * (OdApplySchema.kt), but real submit is not enabled: it turns on
 * only on Kunal's test order, together with the FFI gateway over
 * the Rust `od_apply` path — never by flipping this flag alone.
 * Payment is never part of OD apply, here or anywhere.
 */
internal const val OD_APPLY_ENABLED = false

/**
 * Status is verbatim and unclassified, end to end: the ERP's status
 * vocabulary is unverified, so nothing here derives an
 * approved/pending/rejected verdict (or a tone, icon, count or
 * bucket) from the printed text. The only status handling is
 * [displayStatus] (whitespace collapsed, blank stated) and grouping
 * records by that exact printed text for the filter chips — two
 * spellings the ERP printed differently stay different chips.
 */

/** Reason as printed, whitespace collapsed; a blank reason is stated, never an empty row. */
internal fun OdRecord.displayReason(): String =
    reason.orEmpty().trim().replace(Regex("\\s+"), " ").ifBlank { "OD record" }

/** Status as printed, whitespace collapsed; blank is stated, never an empty chip. */
internal fun OdRecord.displayStatus(): String =
    status.orEmpty().trim().replace(Regex("\\s+"), " ").ifBlank { "Status not printed" }

/**
 * The printed period. Whitespace collapsed ("12  Dec 2026" and
 * "12 Dec 2026" are the same day, not a two-day range), and the
 * same day in two spellings ("5 Dec 2026" / "2026-12-05") is one
 * day, not a range. Unparseable dates (both keys Int.MIN_VALUE)
 * never count as the same day.
 */
internal val OdRecord.period: String
    get() {
        val fromText = fromDate.orEmpty().trim().replace(Regex("\\s+"), " ")
        val toText = toDate.orEmpty().trim().replace(Regex("\\s+"), " ")
        val fromKey = odDateKey(fromText)
        val sameDay = fromText == toText ||
            (fromKey != Int.MIN_VALUE && fromKey == odDateKey(toText))
        return when {
            fromText.isEmpty() && toText.isEmpty() -> "Dates not printed in ERP"
            fromText.isEmpty() -> toText
            toText.isEmpty() || sameDay -> fromText
            else -> "$fromText – $toText"
        }
    }

/**
 * Stable route id for the detail screen. The ERP id is optional in
 * the record, so a blank/absent id gets a content-derived id
 * instead: distinct records stay distinct and routable, exact
 * duplicates share one id (and collapse in [visibleOdRecords]), and
 * the id is stable across list/detail because both derive it from
 * the same content.
 */
internal val OdRecord.routeId: String
    get() = id?.trim()?.takeIf { it.isNotEmpty() } ?: syntheticId()

/**
 * Records as the list shows them: one row per [routeId]. The detail
 * route is keyed by id, so a duplicated sync row would shadow its
 * copy; ids are trimmed first (" od1 " and "od1" are the same
 * duplicated row — the Rust parser retains cell whitespace).
 */
internal fun List<OdRecord>.visibleOdRecords(): List<OdRecord> =
    distinctBy { it.routeId }

private fun OdRecord.syntheticId(): String {
    // Whitespace-collapsed, dates keyed by value ("5 Dec 2026" and
    // "2026-12-05" are one record), status case-folded, and every
    // field length-prefixed so field boundaries cannot shift (reason
    // "a\u0000b" + status "c" must not hash like reason "a" + status
    // "b\u0000c" and collapse two distinct blank-id records into one).
    fun field(value: String?) = value.orEmpty().trim().replace(Regex("\\s+"), " ")
    fun dateField(value: String?): String {
        val key = odDateKey(field(value))
        return if (key == Int.MIN_VALUE) field(value) else "date:$key"
    }
    val content = (
        listOf(
            field(reason),
            dateField(fromDate),
            dateField(toDate),
            field(status).lowercase(),
        ) + extra.map { "${field(it.label).lowercase()}=${field(it.value)}" }
        ).joinToString("\u0000") { "${it.length}:$it" }
    var hash = -3750763034362895579L // FNV-1a 64 offset basis
    for (ch in content) {
        hash = hash xor ch.code.toLong()
        hash *= 1099511628211L // FNV prime; overflow wraps by design
    }
    return "blank:" + hash.toULong().toString(16) + ":" + content.length
}

private val OD_MONTHS = mapOf(
    "jan" to 1, "january" to 1, "feb" to 2, "february" to 2,
    "mar" to 3, "march" to 3, "apr" to 4, "april" to 4, "may" to 5,
    "jun" to 6, "june" to 6, "jul" to 7, "july" to 7, "aug" to 8,
    "august" to 8, "sep" to 9, "sept" to 9, "september" to 9,
    "oct" to 10, "october" to 10, "nov" to 11, "november" to 11,
    "dec" to 12, "december" to 12,
)

private fun odDaysInMonth(year: Int, month: Int): Int = when (month) {
    1, 3, 5, 7, 8, 10, 12 -> 31
    4, 6, 9, 11 -> 30
    else -> if (year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)) 29 else 28
}

/**
 * Sortable key for an ERP-printed date: "d MMM yyyy" (any month
 * spelling or case, ordinal suffix allowed, extra whitespace
 * tolerated) or ISO "yyyy-MM-dd" (the parser's normalised form).
 * Impossible dates ("31 Feb 2026", "99 Jan 2026") and out-of-range
 * years are unparseable and sort last — never a wrapped/overflowed
 * key that could sort first. Numeric day/month orders stay
 * unparseable rather than guessed.
 */
internal fun odDateKey(date: String): Int {
    val text = date.trim()
    val iso = text.split("-")
    val (day, month, year) = if (iso.size == 3 && iso[0].length == 4) {
        Triple(
            iso[2].toIntOrNull() ?: return Int.MIN_VALUE,
            iso[1].toIntOrNull() ?: return Int.MIN_VALUE,
            iso[0].toIntOrNull() ?: return Int.MIN_VALUE,
        )
    } else {
        val parts = text.split(Regex("\\s+")).filter { it.isNotEmpty() }
        if (parts.size != 3) return Int.MIN_VALUE
        Triple(
            parts[0].lowercase().removeSuffix("st").removeSuffix("nd")
                .removeSuffix("rd").removeSuffix("th").toIntOrNull()
                ?: return Int.MIN_VALUE,
            OD_MONTHS[parts[1].trimEnd('.').lowercase()] ?: return Int.MIN_VALUE,
            parts[2].toIntOrNull() ?: return Int.MIN_VALUE,
        )
    }
    if (year !in 1970..2100 || month !in 1..12 || day !in 1..odDaysInMonth(year, month)) {
        return Int.MIN_VALUE
    }
    return year * 10_000 + month * 100 + day
}

/**
 * Newest first by start date (then end date, then route id for a
 * stable order). The record carries no applied-on date, so start
 * date is the honest "latest" the printed fields support; ERP order
 * is not trusted.
 */
internal fun List<OdRecord>.sortedByLatestOd(): List<OdRecord> = sortedWith(
    compareByDescending<OdRecord> { odDateKey(it.fromDate.orEmpty()) }
        .thenByDescending { odDateKey(it.toDate.orEmpty()) }
        .thenBy { it.routeId },
)

/**
 * The record the hero may call "Latest": the newest by start date,
 * or null when no record has a parseable start date. Without this,
 * an all-unparseable list would crown an arbitrary (id-ordered)
 * record latest.
 */
internal fun List<OdRecord>.latestOdRecord(): OdRecord? =
    sortedByLatestOd().firstOrNull()
        ?.takeIf { odDateKey(it.fromDate.orEmpty()) != Int.MIN_VALUE }

/**
 * Filter chips: All plus each distinct printed status actually
 * present, verbatim ([displayStatus]) in first-printed order.
 * Exact-text grouping only — "Approved" and "APPROVED" are two
 * chips because the ERP printed them differently, and no chip is
 * ever a meaning the app assigned.
 */
internal fun List<OdRecord>.odFilterOptions(): List<String> =
    listOf("All") + map { it.displayStatus() }.distinct()

/** Records whose printed status is exactly [filter] ([displayStatus] text). */
internal fun List<OdRecord>.odRecordsWithStatus(filter: String): List<OdRecord> =
    filter { it.displayStatus() == filter }
