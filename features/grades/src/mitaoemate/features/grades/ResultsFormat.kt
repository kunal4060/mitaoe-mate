package mitaoemate.features.grades

/**
 * Figure formatting for the printed results record: SGPA/CGPA
 * verbatim (see [gpaLabel]), credits trimmed, and the term labels
 * that keep one semester's figures from wearing another term's
 * name. Formatting only — nothing here recomputes a GPA
 * (MITAOE's grade-point scale is unverified, so there is no
 * planner and no derived GPA anywhere on this path).
 */

internal fun Double.fixed(decimals: Int): String {
    if (!isFinite()) return toString()
    // Out-of-range decimals crashed ("0".repeat(-1)) or allocated a
    // megabyte of zeros; callers use 2-3, so clamp to a sane scale.
    if (decimals !in 0..32) return fixed(decimals.coerceIn(0, 32))
    val zero = if (decimals == 0) "0" else "0." + "0".repeat(decimals)
    val raw = toString()
    val negative = raw.startsWith('-')
    val unsigned = if (negative) raw.substring(1) else raw
    val eIdx = unsigned.indexOfFirst { it == 'E' || it == 'e' }
    val mantissa = if (eIdx >= 0) unsigned.substring(0, eIdx) else unsigned
    val exp = if (eIdx >= 0) unsigned.substring(eIdx + 1).toInt() else 0
    val dotIdx = mantissa.indexOf('.')
    val intPart = if (dotIdx >= 0) mantissa.substring(0, dotIdx) else mantissa
    val fracPart = if (dotIdx >= 0) mantissa.substring(dotIdx + 1) else ""
    val combined = intPart + fracPart
    val firstNonZero = combined.indexOfFirst { it != '0' }
    if (firstNonZero < 0) return zero

    val digits = combined.substring(firstNonZero)
    val dotPos = intPart.length + exp - firstNonZero
    val cut = dotPos + decimals
    if (cut < 0) return zero

    val kept = CharArray(cut) { i -> if (i < digits.length) digits[i] else '0' }
    val roundUp = cut < digits.length && digits[cut] >= '5'
    val rounded = if (roundUp) incrementDigits(kept) else kept
    if (rounded.all { it == '0' }) return zero

    val padded = if (rounded.size <= decimals) {
        CharArray(decimals + 1) { i ->
            val src = i - (decimals + 1 - rounded.size)
            if (src < 0) '0' else rounded[src]
        }
    } else {
        rounded
    }
    val intLen = padded.size - decimals
    val out = StringBuilder(padded.size + 2)
    if (negative) out.append('-')
    out.appendRange(padded, 0, intLen)
    if (decimals > 0) {
        out.append('.')
        out.appendRange(padded, intLen, padded.size)
    }
    return out.toString()
}

private fun incrementDigits(digits: CharArray): CharArray {
    val out = digits.copyOf()
    for (i in out.lastIndex downTo 0) {
        if (out[i] < '9') {
            out[i] = out[i] + 1
            return out
        }
        out[i] = '0'
    }
    return CharArray(out.size + 1) { i -> if (i == 0) '1' else '0' }
}

/**
 * SGPA/CGPA exactly as the record carries it: the bridge value's
 * own shortest form, padded to the two decimals ERP prints
 * (8.5 → "8.50"), never rounded to two decimals — a figure
 * printed with more decimals (8.567) must not come back as a
 * different figure (8.57). Callers already drop non-finite
 * values; the guard keeps a drift value from labelling a row
 * "NaN". Scientific form stays as-is: bounded, still verbatim.
 */
internal fun Float.gpaLabel(): String {
    if (!isFinite()) return "—"
    if (this == 0f) return "0.00"
    val raw = toString()
    if (raw.contains('E') || raw.contains('e')) return raw
    val dot = raw.indexOf('.')
    return when {
        dot < 0 -> "$raw.00"
        raw.length - dot - 1 >= 2 -> raw
        else -> raw + "0".repeat(2 - (raw.length - dot - 1))
    }
}

/** Printed term label parts, blanks dropped: "2025-26 · A". */
private fun termLabel(vararg parts: String?): String? =
    parts.mapNotNull { it?.trim()?.takeIf(String::isNotEmpty) }
        .joinToString(" · ").ifEmpty { null }

/**
 * Printed semester label for display: the bridge carries the
 * checked Result Details radio's roman label verbatim ("II"),
 * rendered "Semester II"; a value already naming itself
 * ("Semester 3", the demo/legacy shape) is kept as printed,
 * never doubled. Blank stays absent.
 */
internal fun semesterLabel(semester: String?): String? {
    val label = semester?.trim()?.takeIf(String::isNotEmpty) ?: return null
    return if (label.startsWith("Semester", ignoreCase = true)) label else "Semester $label"
}

/**
 * The checked-radio label only: a bare roman numeral ("II") is
 * what the bridge carries from the printed radio selection, so
 * only that may label a summary row. A named term ("Semester 3",
 * the demo bundle's current term) is not a radio selection and
 * must never be worn by an earlier semester's row.
 */
internal fun radioSemesterLabel(semester: String?): String? {
    val label = semester?.trim()?.uppercase()?.takeIf(String::isNotEmpty) ?: return null
    return if (label in ROMAN_SEMESTERS) "Semester $label" else null
}

private val ROMAN_SEMESTERS = setOf(
    "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII",
)

/**
 * Term the headline figures belong to. Top-level SGPA/CGPA
 * mirror the last summary row, so when summaries exist the
 * headline wears that row's session/section — never the
 * record's session, which can name a later term whose result
 * is not published yet (the demo bundle's "Semester 3" over two
 * 2025-26 rows). The one exception is a single summary row: the
 * record's semester is then the checked radio that produced
 * that row (FIX E), so the headline names it ("Semester II ·
 * 2025-26") instead of leaving the row's semester unstated.
 * With several rows the record semester cannot label them all
 * and stays out. Only the legacy course shape, with no
 * summaries, labels its figures with the record's own term.
 */
internal fun GradesRecord.headlineTerm(): String? =
    summaries.lastOrNull()?.let { last ->
        if (summaries.size == 1) {
            termLabel(radioSemesterLabel(semester), last.session, last.section)
        } else {
            termLabel(last.session, last.section)
        }
    } ?: termLabel(semesterLabel(semester), session).takeIf { summaries.isEmpty() }

/**
 * One title per summary row, in printed order. The real tab
 * prints no semester column, so two semesters of one session
 * share a session/section title; duplicates get their printed
 * position ("2025-26 · result 1 of 2") so the rows stay
 * tellable apart without inventing a semester number the ERP
 * never printed. A row with no printed term is "Result i of n",
 * never "Semester i" guessed from position. A lone row may wear
 * [semester] — the checked radio label that produced it — as
 * "Semester II · 2025-26"; with several rows the single record
 * semester labels none of them.
 */
internal fun summaryTitles(
    summaries: List<GradesSummaryRecord>,
    semester: String? = null,
): List<String> {
    val base = summaries.map { summary ->
        if (summaries.size == 1) {
            termLabel(radioSemesterLabel(semester), summary.session, summary.section)
        } else {
            termLabel(summary.session, summary.section)
        }
    }
    val counts = base.filterNotNull().groupingBy { it }.eachCount()
    return base.mapIndexed { i, title ->
        when {
            title == null ->
                if (summaries.size == 1) "Semester result"
                else "Result ${i + 1} of ${summaries.size}"
            (counts[title] ?: 0) > 1 -> "$title · result ${i + 1} of ${summaries.size}"
            else -> title
        }
    }
}

/**
 * Credits as counted, to three decimals with trailing zeros
 * trimmed: 4, 1.5, 3.25. Rounding to one decimal would label a
 * 3.25-credit course "3.3" while the record carries it as 3.25.
 */
internal fun Double.creditsLabel(): String {
    // Never "Infinity cr" / "NaN cr" beside a course.
    if (!isFinite()) return "—"
    // Drift-scale credits (1e308) would expand fixed() into a
    // 300-digit label that breaks every row it lands in; the
    // scientific form stays bounded and still reads as huge.
    if (kotlin.math.abs(this) >= 1e15) return toString()
    return fixed(3).trimEnd('0').trimEnd('.').ifEmpty { "0" }
}

