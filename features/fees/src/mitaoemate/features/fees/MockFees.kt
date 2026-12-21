package mitaoemate.features.fees

/**
 * Read-only fee figures as the ERP Fees Details tab prints them (docs/SCREENS.md #18):
 * total / paid / balance / due, fee heads and instalments. Amounts are whole rupees.
 * [fine] renders only when the read page prints one; it is never fetched from a payment page.
 */
data class FeeHead(val name: String, val total: Long, val paid: Long) {
    // Saturating, never wrapping: corrupt/drift amounts must not flip
    // a huge due into a credit (or the reverse), as in the Rust fee
    // sums. Real ERP amounts never approach these bounds.
    val due: Long get() = total.saturatingMinus(paid)
}

/**
 * Exact sum of whole-rupee amounts, clamped to [Long] only at the end
 * (128-bit hi/lo accumulator; Kotlin common has no BigInteger). A
 * saturating fold is order-dependent — MAX, MAX, -MAX folds to 0,
 * not MAX — so corrupt/drift head amounts could display a total,
 * paid or balance of zero for a ledger that owes a fortune, the same
 * reason the Rust fee sums clamp an exact `i128` sum.
 */
private class ExactRupeeSum {
    private var hi = 0L
    private var lo = 0uL

    fun add(value: Long) = add128(value, negate = false)

    fun subtract(value: Long) = add128(value, negate = true)

    private fun add128(value: Long, negate: Boolean) {
        // Low 64 bits of the sign-extended (possibly negated) value;
        // negating Long.MIN_VALUE in ULong wraps to the correct bits.
        val low = if (negate) 0uL - value.toULong() else value.toULong()
        val high = if ((value < 0L) != negate && value != 0L) -1L else 0L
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

internal fun Long.saturatingMinus(other: Long): Long = when {
    other < 0 && this > Long.MAX_VALUE + other -> Long.MAX_VALUE
    other > 0 && this < Long.MIN_VALUE + other -> Long.MIN_VALUE
    else -> this - other
}

data class FeeInstalment(
    val label: String,
    val amount: Long,
    val dueDate: String,
    val paid: Boolean,
    val fine: Long? = null,
) {
    /**
     * Still owes something: an unpaid amount, or a fine — a fine printed
     * beside a paid instalment is still due (the Rust `is_cleared` rule:
     * a positive fine blocks cleared whatever the payable says), so
     * `paid` alone must not settle it.
     */
    val hasAmountDue: Boolean get() = (fine ?: 0L) > 0L || (!paid && amount > 0L)
}

data class FeesData(
    val academicYear: String,
    val semester: String,
    val heads: List<FeeHead>,
    val instalments: List<FeeInstalment>,
    /** Settled previous-year totals only (year to amount); outstanding years belong in heads. */
    val previousYears: List<Pair<String, Long>>,
    /** True only for fictional demo figures; the screen labels them demo data at the top. */
    val isDemo: Boolean = false,
) {
    val total: Long get() = ExactRupeeSum().apply { heads.forEach { add(it.total) } }.clamped()
    val paid: Long get() = ExactRupeeSum().apply { heads.forEach { add(it.paid) } }.clamped()

    /**
     * Negative when ERP shows an overpayment/credit; the screen renders that as credit,
     * never as due. Exact-then-clamped from the heads themselves, not
     * `total - paid` on the already-clamped sums: heads totalling past
     * [Long.MAX_VALUE] with that much paid would net to a false zero.
     */
    val balance: Long
        get() = ExactRupeeSum().apply {
            heads.forEach { add(it.total); subtract(it.paid) }
        }.clamped()

    /**
     * Settled only when every head is settled and no instalment still
     * carries an amount (or fine) due — never on the netted [balance]:
     * one head's credit must not mask another head's due, and a paid-up
     * head total must not hide an unpaid instalment (the Rust
     * `FeeStatus::is_cleared` rule). No heads is not "all paid": ERP
     * printed nothing to settle.
     */
    val allPaid: Boolean
        // Negative total/paid are magnitudes gone wrong (the Rust parser
        // rejects them as drift), not a credit: a head of -100/0 has
        // due -100 and must not read "All paid" with a credit.
        get() = heads.isNotEmpty() &&
            heads.all { it.total >= 0L && it.paid >= 0L && it.due <= 0L } &&
            instalments.none { it.hasAmountDue }

    /**
     * Earliest instalment still carrying an amount (or fine) due, by its printed due
     * date, not by list position: ERP row order is not a contract. Unparseable dates
     * sort last (stable), so a printed date we cannot read is still shown, just never
     * claimed to be next/overdue ahead of a readable one. An unpaid instalment with
     * no amount and no fine due is settled in [allPaid]'s terms (the Rust
     * `next_due_date` rule), so it must not hijack next-due/overdue from a real one
     * or raise the reminder row on a ledger where only a head is due.
     */
    val nextDue: FeeInstalment?
        get() = instalments.filter { it.hasAmountDue }
            .minWithOrNull(compareBy({ feeDueDay(it.dueDate) ?: Int.MAX_VALUE }))
}

/**
 * Obviously fictional demo figures until the ERP parser lands: heads sum to the total,
 * paid instalments sum to the paid amount, and the balance is the last instalment.
 * Never presented as a real account's fees; the screen labels itself demo data.
 */
val mockFees = FeesData(
    academicYear = "2026–27",
    semester = "Semester 3",
    heads = listOf(
        FeeHead("Tuition fee", total = 150_000, paid = 100_000),
        FeeHead("Development fee", total = 20_000, paid = 15_000),
        FeeHead("Exam and other fees", total = 10_000, paid = 5_000),
    ),
    instalments = listOf(
        FeeInstalment("Instalment 1", amount = 70_000, dueDate = "15 Jul 2026", paid = true),
        FeeInstalment("Instalment 2", amount = 50_000, dueDate = "15 Oct 2026", paid = true),
        FeeInstalment("Instalment 3", amount = 60_000, dueDate = "15 Jan 2027", paid = false),
    ),
    previousYears = listOf("2025–26" to 172_000L),
    isDemo = true,
)

/** Indian digit grouping: 180000 -> "₹1,80,000"; -500 -> "-₹500" (credit, sign outside). */
internal fun rupees(amount: Long): String {
    // Group the magnitude as text: negating Long.MIN_VALUE wraps back
    // to itself, so `-amount` here would recurse forever.
    val sign = if (amount < 0) "-" else ""
    val digits = amount.toString().removePrefix("-")
    if (digits.length <= 3) return "$sign₹$digits"
    val tail = digits.takeLast(3)
    var head = digits.dropLast(3)
    val parts = mutableListOf<String>()
    while (head.length > 2) {
        parts.add(0, head.takeLast(2))
        head = head.dropLast(2)
    }
    if (head.isNotEmpty()) parts.add(0, head)
    return sign + "₹" + (parts + tail).joinToString(",")
}

/** Magnitude only, for credit labels: -500 -> "₹500", Long.MIN_VALUE included. */
internal fun rupeesAbs(amount: Long): String = rupees(amount).removePrefix("-")

private val MONTHS = mapOf(
    "jan" to 1, "feb" to 2, "mar" to 3, "apr" to 4, "may" to 5, "jun" to 6,
    "jul" to 7, "aug" to 8, "sep" to 9, "oct" to 10, "nov" to 11, "dec" to 12,
)

/**
 * Epoch day for a printed due date, or null when the format is not one we can read exactly
 * ("15 Jan 2027", "15-Jan-2027", "2027-01-15"). Null means: display as printed, make no
 * next/overdue claim from it. Never guesses day/month order for slash dates. Years outside
 * 1970..2100 (the bound OD/admit-card date keys use) are a corrupt print, not a due date:
 * unbounded, "15 Jan 2147483647" wrapped the Int epoch-day maths to a hugely negative day,
 * which read as long overdue and sorted ahead of every real instalment.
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
