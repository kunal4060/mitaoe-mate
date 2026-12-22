package mitaoemate.features.od

/** OD status exactly as ERP prints it; the app never renames or judges it. */
enum class OdStatus(val label: String) {
    Approved("Approved"),
    Pending("Pending"),
    Rejected("Rejected"),
}

/**
 * One on-duty record (docs/SCREENS.md #20). OD also appears in the attendance date popup;
 * this screen is the records list. Applying is write-later — v1 is records only.
 */
data class OdRecord(
    val id: String,
    val reason: String,
    val type: String,
    val from: String,
    val to: String,
    val days: Int,
    val status: OdStatus,
    val appliedOn: String,
    /** Semester the record belongs to, as ERP names it; scopes the approved-days hero. */
    val semester: String,
    /** True only for fictional demo records; never shown to a non-demo account. */
    val isDemo: Boolean = false,
) {
    val period: String
        get() {
            // Whitespace collapsed, as everywhere else: "12  Dec 2026" and
            // "12 Dec 2026" are the same day, not a two-day range.
            val fromText = from.trim().replace(Regex("\\s+"), " ")
            val toText = to.trim().replace(Regex("\\s+"), " ")
            // Same day in two spellings ("5 Dec 2026" / "2026-12-05")
            // is one day, not a range. Unparseable dates (both keys
            // Int.MIN_VALUE) never count as the same day.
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
}

/**
 * Demo gate: fictional records render only on the demo account. A real account gets
 * only real ERP records (none until sync lands), never mock records presented as its
 * own — labelled or not.
 */
internal fun List<OdRecord>.visibleOdRecords(demoAccount: Boolean): List<OdRecord> =
    (if (demoAccount) this else filterNot { it.isDemo })
        // The detail route is keyed by id and the hero sums days, so a
        // duplicated sync row would both shadow its copy and double-count
        // approved days. Keep one row per id, trimmed first: the Rust
        // parser retains cell whitespace, so " od1 " and "od1" are the
        // same duplicated row, not two records. A blank id (the Rust
        // parser's id is optional, so sync can hand one over) must not be
        // shared either: every blank-id row would open the first blank
        // record. Blank ids get a content-derived id instead — distinct
        // records stay distinct and routable, exact duplicates still
        // collapse (so days never double-count), and the id is stable
        // across list/detail because both derive it from the same content.
        .map {
            val id = it.id.trim()
            it.copy(id = if (id.isEmpty()) it.syntheticId() else id)
        }
        .distinctBy { it.id }

/**
 * True when [item] names a demo record this account may not see — the
 * detail screen's "isn't synced yet" state. Matched against the
 * transformed ids (trimmed/synthetic) the list actually routed with,
 * not the raw ids: a blank-id demo record routes by its synthetic id,
 * which no raw row carries.
 */
internal fun List<OdRecord>.isGatedDemoOdRecord(item: String): Boolean =
    visibleOdRecords(demoAccount = true).any { it.id == item && it.isDemo }

/** Semester identity: whitespace collapsed and case-folded, as categories are. */
private fun normalizeOdSemester(semester: String): String =
    semester.trim().replace(Regex("\\s+"), " ").lowercase()

private fun OdRecord.syntheticId(): String {
    // Whitespace-collapsed, dates keyed by value ("5 Dec 2026" and
    // "2026-12-05" are one record), semester case-folded, and every
    // field length-prefixed so field boundaries cannot shift (reason
    // "a\u0000b" + type "c" must not hash like reason "a" + type
    // "b\u0000c" and collapse two distinct blank-id records into one,
    // under-counting approved days).
    fun field(value: String) = value.trim().replace(Regex("\\s+"), " ")
    fun dateField(value: String): String {
        val key = odDateKey(value)
        return if (key == Int.MIN_VALUE) field(value) else "date:$key"
    }
    val content = listOf(
        field(reason),
        field(type),
        dateField(from),
        dateField(to),
        days.toString(),
        status.label,
        dateField(appliedOn),
        field(semester).lowercase(),
    ).joinToString("\u0000") { "${it.length}:$it" }
    var hash = -3750763034362895579L // FNV-1a 64 offset basis
    for (ch in content) {
        hash = hash xor ch.code.toLong()
        hash *= 1099511628211L // FNV prime; overflow wraps by design
    }
    return "blank:" + hash.toULong().toString(16) + ":" + content.length
}

/** Reason as printed, whitespace collapsed; a blank reason is stated, never an empty row. */
internal fun OdRecord.displayReason(): String =
    reason.trim().replace(Regex("\\s+"), " ").ifBlank { "OD record" }

/**
 * OD apply feature flag: OFF. Applying is a write (docs/SCREENS.md #20,
 * v1.1 write-later with two-step confirm + read-back); v1 is records-only
 * and the ERP WebView fallback is unavailable in this build, so the apply
 * row renders disabled. Flip only together with the verified apply form,
 * never on its own.
 */
internal const val OD_APPLY_ENABLED = false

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
 * Sortable key for an ERP-printed date: "d MMM yyyy" (any month spelling or
 * case, ordinal suffix allowed, extra whitespace tolerated) or ISO
 * "yyyy-MM-dd" (the parser's normalised form). Impossible dates
 * ("31 Feb 2026", "99 Jan 2026") and out-of-range years are unparseable
 * and sort last — never a wrapped/overflowed key that could sort first.
 */
internal fun odDateKey(date: String): Int {
    val (day, month, year) = odDateParts(date) ?: return Int.MIN_VALUE
    return year * 10_000 + month * 100 + day
}

/** Validated (day, month, year) for the spellings [odDateKey] accepts, else null. */
private fun odDateParts(date: String): Triple<Int, Int, Int>? {
    val text = date.trim()
    val iso = text.split("-")
    val (day, month, year) = if (iso.size == 3 && iso[0].length == 4) {
        Triple(
            iso[2].toIntOrNull() ?: return null,
            iso[1].toIntOrNull() ?: return null,
            iso[0].toIntOrNull() ?: return null,
        )
    } else {
        val parts = text.split(Regex("\\s+")).filter { it.isNotEmpty() }
        if (parts.size != 3) return null
        Triple(
            parts[0].lowercase().removeSuffix("st").removeSuffix("nd")
                .removeSuffix("rd").removeSuffix("th").toIntOrNull()
                ?: return null,
            OD_MONTHS[parts[1].trimEnd('.').lowercase()] ?: return null,
            parts[2].toIntOrNull() ?: return null,
        )
    }
    if (year !in 1970..2100 || month !in 1..12 || day !in 1..odDaysInMonth(year, month)) {
        return null
    }
    return Triple(day, month, year)
}

/**
 * Day number for span/overlap maths (days-from-civil; the constant
 * epoch offset is omitted, only differences are used), or null when
 * the date does not parse.
 */
private fun odDayNumber(date: String): Long? {
    val (day, month, year) = odDateParts(date) ?: return null
    val shiftedYear = if (month <= 2) year - 1 else year
    val era = shiftedYear / 400 // shiftedYear >= 1969, so this floors
    val yearOfEra = shiftedYear - era * 400
    val monthPrime = (month + 9) % 12
    val dayOfYear = (153 * monthPrime + 2) / 5 + day - 1
    val dayOfEra = yearOfEra * 365 + yearOfEra / 4 - yearOfEra / 100 + dayOfYear
    return era * 146_097L + dayOfEra
}

/**
 * Newest first by applied-on date (then start date, then id for a stable order).
 * ERP order is not trusted: the latest record is the head of this list, never
 * simply the first record handed to the screen.
 */
internal fun List<OdRecord>.sortedByLatestOd(): List<OdRecord> = sortedWith(
    compareByDescending<OdRecord> { odDateKey(it.appliedOn) }
        .thenByDescending { odDateKey(it.from) }
        .thenBy { it.id },
)

/** The hero's approved figure: a day count, or a record count when days cannot be trusted. */
internal data class OdHeroMetric(val count: Int, val isDays: Boolean)

/**
 * Approved OD figure for [semester] only — other semesters never
 * inflate the hero. A day count only when it is provable from the
 * printed fields (docs/SCREENS.md #20): every approved record's dates
 * parse, its printed day count equals the inclusive from–to span
 * (a half-day or a drifted/absurd count disagrees), and no two
 * approved spans overlap. Otherwise the hero counts approved
 * records, never invented days: summing `days` blindly double-counted
 * overlapping approvals (two records over the same two days read as
 * "4 OD days") and printed a corrupt count verbatim.
 */
internal fun List<OdRecord>.odHeroMetric(semester: String): OdHeroMetric {
    val approved = filter {
        it.status == OdStatus.Approved &&
            // "Semester  3" (double space from a padded ERP cell) is the
            // same semester; trim-only matching would zero the hero.
            normalizeOdSemester(it.semester) == normalizeOdSemester(semester)
    }
    if (approved.isEmpty()) return OdHeroMetric(0, isDays = true)
    val records = OdHeroMetric(approved.size, isDays = false)
    val intervals = approved.map { record ->
        val fromDay = odDayNumber(record.from) ?: return records
        val toDay = odDayNumber(record.to) ?: return records
        if (toDay < fromDay || record.days.toLong() != toDay - fromDay + 1) return records
        fromDay to toDay
    }.sortedBy { it.first }
    var totalDays = 0L
    var previousEnd: Long? = null
    for ((fromDay, toDay) in intervals) {
        if (previousEnd != null && fromDay <= previousEnd) return records
        totalDays += toDay - fromDay + 1
        previousEnd = toDay
    }
    return OdHeroMetric(totalDays.coerceAtMost(Int.MAX_VALUE.toLong()).toInt(), isDays = true)
}

/**
 * The record the hero may call "Latest": the newest by applied-on date, or
 * null when no record has a parseable applied-on date. Without this, an
 * all-unparseable list would crown an arbitrary (id-ordered) record latest.
 */
internal fun List<OdRecord>.latestOdRecord(semester: String? = null): OdRecord? =
    // Scoped when a semester is given: the hero's "Latest" sits under the
    // current semester's day count, so a newer record from another
    // semester must not be crowned there.
    filter {
        semester == null ||
            normalizeOdSemester(it.semester) == normalizeOdSemester(semester)
    }.sortedByLatestOd().firstOrNull()
        ?.takeIf { odDateKey(it.appliedOn) != Int.MIN_VALUE }

/** Days as printed; a missing/non-positive count is not "0 days" of OD. */
internal fun odDaysLabel(days: Int): String = when {
    days == 1 -> "1 day"
    days > 1 -> "$days days"
    else -> "Not printed in ERP"
}

/** Semester the demo records belong to; matches the demo fees/admit-card semester. */
const val MOCK_OD_SEMESTER = "Semester 3"

/**
 * Semester the approved-days hero may claim, or null to suppress the hero. The mock
 * semester belongs to the demo records only: a real account gets a hero only for a
 * semester ERP sync actually supplied ([currentSemester]), and never while demo
 * records are gated/unsynced — otherwise the hero would present "0 OD days … as
 * recorded in ERP" for a semester that was never synced, contradicting the
 * unsynced empty state below it.
 */
internal fun odHeroSemester(currentSemester: String?, showingDemo: Boolean, gatedDemo: Boolean): String? =
    // A blank semester is no semester: claiming it would render "Approved
    // on-duty days in " and count every blank-semester record as current.
    when {
        gatedDemo -> null
        // Demo records on screen: the hero is about them, so the mock
        // semester wins even if a current semester was also passed —
        // otherwise it would count demo approvals against a semester
        // they do not belong to and read "0 OD days" over the list.
        showingDemo -> MOCK_OD_SEMESTER
        else ->
            // Collapsed too, so the hero never prints "Semester  3" with
            // the ERP cell's padding preserved mid-name.
            currentSemester?.trim()?.replace(Regex("\\s+"), " ")?.takeIf { it.isNotEmpty() }
    }

/** Obviously fictional demo records until the ERP parser lands: approved, pending, rejected. */
val mockOdRecords: List<OdRecord> = listOf(
    OdRecord(
        id = "od1",
        reason = "Smart India Hackathon finals",
        type = "Competition",
        from = "12 Dec 2026",
        to = "13 Dec 2026",
        days = 2,
        status = OdStatus.Approved,
        appliedOn = "5 Dec 2026",
        semester = MOCK_OD_SEMESTER,
        isDemo = true,
    ),
    OdRecord(
        id = "od2",
        reason = "Inter-college cricket tournament",
        type = "Sports",
        from = "28 Nov 2026",
        to = "28 Nov 2026",
        days = 1,
        status = OdStatus.Approved,
        appliedOn = "24 Nov 2026",
        semester = MOCK_OD_SEMESTER,
        isDemo = true,
    ),
    OdRecord(
        id = "od3",
        reason = "Android development workshop",
        type = "Workshop",
        from = "9 Jan 2027",
        to = "9 Jan 2027",
        days = 1,
        status = OdStatus.Pending,
        appliedOn = "19 Dec 2026",
        semester = MOCK_OD_SEMESTER,
        isDemo = true,
    ),
    OdRecord(
        id = "od4",
        reason = "Cultural fest volunteering",
        type = "Cultural",
        from = "17 Oct 2026",
        to = "17 Oct 2026",
        days = 1,
        status = OdStatus.Rejected,
        appliedOn = "14 Oct 2026",
        semester = MOCK_OD_SEMESTER,
        isDemo = true,
    ),
)
