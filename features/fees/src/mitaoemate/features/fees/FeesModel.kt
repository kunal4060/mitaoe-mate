package mitaoemate.features.fees

/**
 * Kotlin-side mirror of the bridge record `ErpFees`
 * (rust/vmate-domain/src/erp_pages.rs), field for field: one ledger
 * ([kind] Academic/Hostel), rows and instalments as ERP prints them,
 * amounts integer paise, and the bridge-resolved verdicts
 * ([outstandingPaise] sum, [isCleared], [nextDueDate]). The screen
 * renders these and never recomputes a verdict Rust already resolved.
 *
 * Read-only permanently: no pay action, gateway or hand-off field
 * exists here, exactly as in the bridge record. When the FFI watch
 * row lands, only the data source changes — `rememberPage<ErpFees>`
 * feeds [toFeesData] through a 1:1 field copy and this mirror goes.
 */
data class FeesRecord(
    val kind: String,
    val rows: List<FeeRowRecord>,
    val installments: List<FeeInstallmentRecord>,
    val outstandingPaise: Long,
    val isCleared: Boolean,
    val nextDueDate: String?,
    val fetchedAtUnix: ULong,
)

/**
 * One Fees Details row: the real ERP columns (22 Dec 2026) Applied /
 * Paid / Excess / Outstanding Amount, paise, read-only display. There
 * is no Total/Balance column on the real page, so none exists here;
 * overpayment sits in [excessPaise], never as a negative outstanding.
 * The receipt columns ride along verbatim (shape A only, null on
 * shape B / blank): [receiptNo] is link text, never the session href,
 * and a cancelled row is void — column totals exclude it.
 */
data class FeeRowRecord(
    val year: String,
    val semester: String?,
    val category: String,
    val appliedPaise: Long,
    val paidPaise: Long,
    val excessPaise: Long,
    val outstandingPaise: Long,
    /** Receipt Date as printed, ISO `YYYY-MM-DD` when parseable. */
    val receiptDate: String? = null,
    /** Receipt No link text as printed; never the href. */
    val receiptNo: String? = null,
    /** Cancelled flag verbatim as printed (e.g. `NO`). */
    val cancelled: String? = null,
) {
    /**
     * True only for an exact `YES` Cancelled flag (case-insensitive),
     * mirroring the Rust `FeeRow::is_cancelled`: a cancelled receipt
     * is void and must not count in any total.
     */
    val isCancelled: Boolean get() = cancelled?.trim()?.equals("yes", ignoreCase = true) == true
}

/**
 * One instalment's read-only schedule info. ERP prints no paid flag,
 * so none exists here: [payablePaise] absent is unknown, never zero
 * and never "paid" (docs/SCREENS-DATA-AUDIT.md F2).
 */
data class FeeInstallmentRecord(
    val label: String?,
    val dueDate: String?,
    val finePaise: Long?,
    val payablePaise: Long?,
) {
    /**
     * Still carries an amount due, on the Rust `next_due_date` rule: a
     * positive payable, a positive fine (even beside a zero/absent
     * payable), or a payable ERP did not print at all.
     */
    val hasAmountDue: Boolean
        get() = payablePaise == null || payablePaise > 0L || (finePaise ?: 0L) > 0L

    /** Settled as printed: payable known and not positive, no positive fine. Never called "paid". */
    val isSettled: Boolean get() = !hasAmountDue
}

/**
 * Exact sum of paise amounts, clamped to [Long] only at the end
 * (128-bit hi/lo accumulator; Kotlin common has no BigInteger). A
 * saturating fold is order-dependent — MAX, MAX, -MAX folds to 0,
 * not MAX — so corrupt/drift amounts could display a column total of
 * zero for a ledger that owes a fortune, the same reason the Rust
 * fee sums clamp an exact `i128` sum.
 */
private class ExactPaiseSum {
    private var hi = 0L
    private var lo = 0uL

    fun add(value: Long) {
        val low = value.toULong()
        val high = if (value < 0L) -1L else 0L
        val newLo = lo + low
        val carry = if (newLo < lo) 1L else 0L
        lo = newLo
        hi += high + carry
    }

    fun clamped(): Long = when {
        hi > 0L || (hi == 0L && lo > Long.MAX_VALUE.toULong()) -> Long.MAX_VALUE
        hi < -1L || (hi == -1L && lo < Long.MIN_VALUE.toULong()) -> Long.MIN_VALUE
        else -> lo.toLong()
    }
}

// Cancelled rows are void receipts: excluded from every column
// total, exactly as the Rust outstanding sum excludes them.
private fun List<FeeRowRecord>.columnTotal(column: (FeeRowRecord) -> Long): Long =
    ExactPaiseSum().apply { filterNot { it.isCancelled }.forEach { add(column(it)) } }.clamped()

/** Display model: the bridge record plus demo honesty and column totals. */
data class FeesData(
    val kind: String,
    val rows: List<FeeRowRecord>,
    val instalments: List<FeeInstallmentRecord>,
    /** Bridge-derived sum of the printed Outstanding column; rendered, never recomputed. */
    val outstandingPaise: Long,
    /** Bridge verdict (per-row, never netted); rendered, never recomputed. */
    val isCleared: Boolean,
    /** Bridge verdict: earliest due date with an amount still due, when printed. */
    val nextDueDate: String?,
    val fetchedAtUnix: ULong,
    /** True only for fictional demo figures; the screen labels them demo data at the top. */
    val isDemo: Boolean = false,
) {
    // Column totals are display sums of what ERP printed per
    // non-cancelled row; the ERP prints no summary total of its own.
    val appliedPaiseTotal: Long get() = rows.columnTotal { it.appliedPaise }
    val paidPaiseTotal: Long get() = rows.columnTotal { it.paidPaise }
    val excessPaiseTotal: Long get() = rows.columnTotal { it.excessPaise }

    /**
     * Rows grouped for display by their printed year/semester, ERP
     * order kept (docs/SCREENS-DATA-AUDIT.md F1/F3): an outstanding
     * previous year is just another group, never collapsed into one
     * academic-year pair or a settled-only list. Consecutive-only, so
     * a year recurring after another heads its own block where it sits.
     */
    val rowGroups: List<Pair<String, List<FeeRowRecord>>>
        get() {
            val groups = mutableListOf<Pair<String, MutableList<FeeRowRecord>>>()
            for (row in rows) {
                val label = row.groupLabel()
                val last = groups.lastOrNull()
                if (last != null && last.first == label) {
                    last.second.add(row)
                } else {
                    groups.add(label to mutableListOf(row))
                }
            }
            return groups.map { it.first to it.second.toList() }
        }
}

/** Year/semester heading as printed; a blank year is stated, never an empty heading. */
internal fun FeeRowRecord.groupLabel(): String {
    val yearLabel = year.trim().ifBlank { "Year not printed" }
    val semesterLabel = semester?.trim()?.takeIf { it.isNotEmpty() }
    return if (semesterLabel == null) yearLabel else "$yearLabel · $semesterLabel"
}

/** Category as printed; a blank category is stated, never an empty row. */
internal fun FeeRowRecord.displayCategory(): String =
    category.trim().replace(Regex("\\s+"), " ").ifBlank { "Fee category not printed" }

/**
 * The one adapter seam: bridge record in, display model out. Demo
 * data arrives through here too (labelled [isDemo]); the FFI
 * increment swaps the record's source, not this mapping.
 */
internal fun FeesRecord.toFeesData(isDemo: Boolean = false): FeesData = FeesData(
    kind = kind,
    rows = rows,
    instalments = installments,
    outstandingPaise = outstandingPaise,
    isCleared = isCleared,
    nextDueDate = nextDueDate,
    fetchedAtUnix = fetchedAtUnix,
    isDemo = isDemo,
)

/**
 * Paise-exact rupees, Indian digit grouping: 18000000 -> "₹1,80,000",
 * 6000050 -> "₹60,000.50", -50000 -> "-₹500" (sign outside). The
 * paise remainder is shown whenever ERP printed one — never
 * truncated to whole rupees.
 */
internal fun rupeesPaise(paise: Long): String {
    // Group the magnitude as text: negating Long.MIN_VALUE wraps back
    // to itself, so `-paise` here would recurse forever.
    val sign = if (paise < 0) "-" else ""
    val digits = paise.toString().removePrefix("-").padStart(3, '0')
    val whole = digits.dropLast(2)
    val fraction = digits.takeLast(2)
    val grouped = if (whole.length <= 3) {
        whole
    } else {
        val tail = whole.takeLast(3)
        var head = whole.dropLast(3)
        val parts = mutableListOf<String>()
        while (head.length > 2) {
            parts.add(0, head.takeLast(2))
            head = head.dropLast(2)
        }
        if (head.isNotEmpty()) parts.add(0, head)
        (parts + tail).joinToString(",")
    }
    return if (fraction == "00") "$sign₹$grouped" else "$sign₹$grouped.$fraction"
}

/** Magnitude only, for credit/excess labels: -50000 -> "₹500", Long.MIN_VALUE included. */
internal fun rupeesPaiseAbs(paise: Long): String = rupeesPaise(paise).removePrefix("-")

private val MONTHS = mapOf(
    "jan" to 1, "feb" to 2, "mar" to 3, "apr" to 4, "may" to 5, "jun" to 6,
    "jul" to 7, "aug" to 8, "sep" to 9, "oct" to 10, "nov" to 11, "dec" to 12,
)

/**
 * Epoch day for a printed due date, or null when the format is not one we can read exactly
 * ("15 Jan 2027", "15-Jan-2027", "2027-01-15"). Null means: display as printed, make no
 * overdue claim from it. Never guesses day/month order for slash dates. Years outside
 * 1970..2100 (the bound OD/admit-card date keys use) are a corrupt print, not a due date:
 * unbounded, "15 Jan 2147483647" wrapped the Int epoch-day maths to a hugely negative day,
 * which read as long overdue.
 */
internal fun feeDueDay(printed: String): Int? {
    val text = printed.trim()
    // A '-' before a digit is a sign, not a separator: the replace below would
    // otherwise silently flip "15 Jan -2027" to +2027 (and "-15 Jan 2027" to 15).
    if ("--" in text || Regex("""(^|\s)-\d""").containsMatchIn(text)) return null
    val iso = text.split("-")
    val (year, month, day) = when {
        iso.size == 3 && iso[0].length == 4 ->
            Triple(iso[0].toIntOrNull(), iso[1].toIntOrNull(), iso[2].toIntOrNull())
        else -> {
            val parts = text.replace("-", " ").split(" ").filter { it.isNotEmpty() }
            if (parts.size != 3) return null
            Triple(parts[2].toIntOrNull(), MONTHS[parts[1].lowercase().take(3)], parts[0].toIntOrNull())
        }
    }
    if (year == null || month == null || day == null || year !in 1970..2100 || month !in 1..12) return null
    val leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
    val monthDays = listOf(31, if (leap) 29 else 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31)[month - 1]
    if (day !in 1..monthDays) return null
    // Days-from-civil (Howard Hinnant's algorithm), epoch 1970-01-01. Long maths
    // as defence in depth: even if the year bound above is ever widened, the
    // era product cannot wrap the way the old Int arithmetic did.
    val y = (if (month <= 2) year - 1 else year).toLong()
    val era = y.floorDiv(400L)
    val yoe = y - era * 400L
    val mp = (month + 9) % 12
    val doy = (153 * mp + 2) / 5 + day - 1
    val doe = yoe * 365L + yoe / 4L - yoe / 100L + doy
    return (era * 146097L + doe - 719468L).toInt()
}
