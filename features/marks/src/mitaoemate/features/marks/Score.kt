package mitaoemate.features.marks

import mitaoemate.core.Assessment
import mitaoemate.core.ClassKind
import mitaoemate.core.MarksCourse
import mitaoemate.core.ScoreBand

// A non-finite figure (an obtained/max ratio or a sum of individually
// finite marks overflowing Double range) must read as no figure, never
// "Infinity"/"Infinity%" in a chip or a total; a drift-scale finite
// figure keeps its bounded scientific form instead of expanding into a
// 300-digit label that breaks every row it lands in (as grades'
// creditsLabel already does).
internal fun Double.marks(): String = when {
    !isFinite() -> "–"
    this >= 1e15 || this <= -1e15 -> toString()
    else -> formatHalfUp(scale = 2, stripTrailingZeros = true)
}

internal fun Double.percentLabel(): String = when {
    !isFinite() -> "–"
    this >= 1e15 || this <= -1e15 -> "${toString()}%"
    else -> "${formatHalfUp(scale = 0, stripTrailingZeros = false)}%"
}

/**
 * Display maths for the ERP's Internal Marks shape (docs/ERP-DATA-LAYER.md):
 * each component is only Assessment Type, Marks Obtained and Max Marks.
 * There is no weightage, no course total out of 100 and no SGPA to derive,
 * so every number shown is obtained/max per component, or the plain sum of
 * the posted components. The core model still carries the old VTOP-shaped
 * fields; nothing here reads them.
 */

/** One ERP component row, reduced to what the popup actually prints. */
internal data class ComponentScore(
    /** Marks Obtained; null = not posted yet (never conflated with 0). */
    val obtained: Double?,
    /** Max Marks as printed; null = the ERP omitted it. */
    val max: Double?,
    /** Normalised assessment type, only used to fold a re-evaluation in. */
    val key: String = "",
    val reevaluation: Boolean = false,
    /** Absent is its own band, distinct from not posted yet. */
    val absent: Boolean = false,
) {
    /** Absent is a posted result, but it is never an obtained sum. */
    val posted: Boolean get() = !absent && obtained != null && obtained.isFinite() && obtained >= 0.0
    val validMax: Double? get() = max?.takeIf { it.isFinite() && it > 0.0 }
    val percent: Double?
        get() = if (posted) validMax?.let { obtained!! / it * 100.0 } else null
    val displayBand: ScoreBand
        get() = when {
            absent -> ScoreBand.ABSENT
            !posted -> ScoreBand.NOT_POSTED
            else -> bandOf(percent)
        }
}

/** Plain obtained/max sums over the posted components of one course. */
internal data class MarksTotals(
    val obtained: Double,
    val max: Double,
    val posted: Int,
    /** Absent components: results are in, but no obtained/max is summed. */
    val absent: Int,
    val components: Int,
    /** False when a posted component has no usable Max (or a corrupt
     *  obtained), so obtained/max would not be an honest percentage. */
    val percentKnown: Boolean,
) {
    val percent: Double?
        // Sums of individually finite marks can still overflow: an
        // infinite or NaN percent must not reach a chip as
        // "Infinity%"/"NaN%" (the Rust core filters the same way).
        // The max sum overflowing alone is just as unknown: a finite
        // obtained over an infinite max divides to a finite, fake 0%
        // (1e308 of 1e308 + 0 of 1e308 is 50%, not 0%).
        get() = if (percentKnown && posted > 0 && obtained.isFinite() && max.isFinite() && max > 0.0) {
            (obtained / max * 100.0).takeIf { it.isFinite() }
        } else {
            null
        }
    val unposted: Int get() = components - posted - absent
}

/**
 * A re-evaluation re-marks a component of the same type: fold it into that
 * component and keep the better attempt, wherever the ERP lists the
 * re-evaluation row — before or after the base row. Two ordinary rows that
 * merely share a type label both count, and a re-evaluation with no matching
 * base counts on its own. Each folded component stays at its first row's
 * position, so totals and the MarksBar segments always agree.
 */
internal fun foldReevaluations(components: List<ComponentScore>): List<ComponentScore> {
    val folded = LinkedHashMap<Int, ComponentScore>()
    val paired = mutableSetOf<Int>()
    components.forEachIndexed { index, component ->
        // Search the whole list, not just the rows already seen: a
        // re-evaluation listed before its base still belongs to that base.
        val base = if (component.reevaluation && component.key.isNotEmpty()) {
            components.indexOfFirst { !it.reevaluation && it.key == component.key }
        } else {
            -1
        }
        val group = if (base >= 0) base else index
        if (base >= 0) paired += group
        val current = folded[group]
        // On a tie prefer the base row over the re-evaluation, so the
        // result does not depend on the order the ERP listed them in.
        if (current == null || component.betterThan(current) ||
            (!current.betterThan(component) && !component.reevaluation && current.reevaluation)
        ) {
            folded[group] = component
        }
    }
    return folded.entries.map { (group, component) ->
        if (group in paired) component.copy(reevaluation = false) else component
    }
}

internal fun marksTotals(components: List<ComponentScore>): MarksTotals {
    val folded = foldReevaluations(components)
    val posted = folded.filter { it.posted }
    return MarksTotals(
        obtained = posted.sumOf { it.obtained!! },
        max = posted.sumOf { it.validMax ?: 0.0 },
        posted = posted.size,
        absent = folded.count { it.absent },
        components = folded.size,
        percentKnown = folded.none { it.posted && it.validMax == null } &&
            folded.none { !it.absent && it.obtained != null && !it.posted },
    )
}

private fun ComponentScore.betterThan(other: ComponentScore): Boolean {
    // A result that is in beats one that is not, whatever the numbers:
    // an absent re-evaluation supersedes an unposted (or corrupt) base,
    // and a corrupt row supersedes an unposted one so the invalid mark
    // still poisons the percent instead of vanishing. Comparing
    // obtained alone tied absent against unposted (both null, so the
    // base won and the absence never counted) and ranked a corrupt
    // -5 above an absent null.
    val rank = rank()
    val otherRank = other.rank()
    if (rank != otherRank) return rank > otherRank
    val mine = percent
    val theirs = other.percent
    if (mine != null && theirs != null) return mine > theirs
    return (obtained ?: Double.NEGATIVE_INFINITY) > (other.obtained ?: Double.NEGATIVE_INFINITY)
}

/** Posted > absent > corrupt (present but not a mark) > not posted. */
private fun ComponentScore.rank(): Int = when {
    posted -> 3
    absent -> 2
    obtained != null -> 1
    else -> 0
}

/** Absent is not 0 obtained, and an unposted component has no obtained. */
internal val Assessment.obtained: Double?
    get() = if (band == ScoreBand.ABSENT) null else scored?.takeIf { it.isFinite() && it >= 0.0 }

/** A scored value that cannot be a mark: present, but neither posted nor 0. */
internal val Assessment.corrupt: Boolean
    get() = band != ScoreBand.ABSENT && scored != null && obtained == null

/** The legacy model encodes an omitted Max as 0.0; that is not a real max. */
internal val Assessment.maxMarks: Double?
    get() = max.takeIf { it.isFinite() && it > 0.0 }

internal val Assessment.obtainedPercent: Double?
    get() = obtained?.let { got -> maxMarks?.let { got / it * 100.0 } }

/** Band from this component's own obtained/max, not any weighted share. */
internal val Assessment.displayBand: ScoreBand
    get() = when {
        band == ScoreBand.ABSENT -> ScoreBand.ABSENT
        obtained == null -> ScoreBand.NOT_POSTED
        else -> bandOf(obtainedPercent)
    }

internal val Assessment.scoreLabel: String
    get() = when {
        band == ScoreBand.ABSENT -> "Absent"
        corrupt -> "Invalid mark"
        obtained == null -> "Not posted"
        maxMarks != null -> "${obtained!!.marks()} / ${maxMarks!!.marks()}"
        else -> obtained!!.marks()
    }

internal val MarksCourse.isLab get() = kind == ClassKind.LAB

internal val MarksCourse.componentScores: List<ComponentScore>
    get() = assessments.map { assessment ->
        ComponentScore(
            // Preserve a corrupt scored value (negative/non-finite) so
            // totals poison the percent instead of reading it as unposted;
            // ComponentScore.posted still keeps it out of every sum.
            obtained = if (assessment.band == ScoreBand.ABSENT) null else assessment.scored,
            max = assessment.maxMarks,
            key = assessment.title.baseKey(),
            reevaluation = assessment.reevaluation,
            absent = assessment.band == ScoreBand.ABSENT,
        )
    }

/** Components with re-evaluations folded in: what totals and the bar show. */
internal val MarksCourse.foldedComponents: List<ComponentScore>
    get() = foldReevaluations(componentScores)

internal val MarksCourse.totals: MarksTotals
    get() = marksTotals(componentScores)

/** Band from the posted components' summed obtained/max. */
internal val MarksCourse.displayBand: ScoreBand get() = bandOf(totals.percent)

private fun bandOf(percent: Double?): ScoreBand = when {
    // A posted component whose obtained/max overflows to +Infinity is
    // the strongest possible score, not "not posted".
    percent == null || percent.isNaN() -> ScoreBand.NOT_POSTED
    percent >= 75.0 -> ScoreBand.STRONG
    percent >= 60.0 -> ScoreBand.FAIR
    else -> ScoreBand.LOW
}

/**
 * "MSE-1 (Re-evaluation)" and "MSE-1" fold to the same key. This mirrors
 * the Rust core's `reevaluation_at`, which flags the row: the separator run
 * is any run of spaces/hyphens (`re  evaluation`, `re--evaluation`, plain
 * `reevaluation`) and both ends need a non-alphanumeric boundary. A regex
 * `\b` would disagree on e.g. "MSE_re-evaluation" (underscore is a word
 * character but not alphanumeric, so Rust flags it while `\b` would not
 * strip it) and `\s` would strip tab-separated titles Rust never flagged —
 * either way the re-evaluation stays unfolded and totals/the bar
 * double-count it, or a distinct component folds into the wrong base.
 */
internal fun String.baseKey(): String {
    val lower = lowercase()
    val stripped = StringBuilder(lower.length)
    var i = 0
    while (i < lower.length) {
        val end = reevaluationEnd(lower, i)
        if (end > i) {
            stripped.append(' ')
            i = end
        } else {
            stripped.append(lower[i])
            i++
        }
    }
    // Fold every run of non-alphanumerics to one space, keeping
    // non-ASCII letters: an [^a-z0-9] strip collapsed "MSE-é" and
    // "MSE-ü" to one key and erased a wholly non-ASCII title to "",
    // so its re-evaluation never folded (or folded into a stranger).
    // The Rust core's `normalized` folds the same way.
    val out = StringBuilder(stripped.length)
    for (c in stripped) {
        if (c.isKeyChar()) {
            out.append(c)
        } else if (out.isNotEmpty() && out.last() != ' ') {
            out.append(' ')
        }
    }
    return out.toString().trim()
}

/**
 * A character that stays in a key. Rust's `is_alphanumeric` is
 * alphabetic-or-numeric, and its numeric half covers letter/other
 * numbers (`²`, `Ⅷ`) that Kotlin's `isLetterOrDigit` (letters +
 * decimal digits only) folds to a space: "Quiz²" and "Quiz" then
 * shared one key here while Rust kept them apart, so a re-evaluation
 * could fold into the wrong base.
 */
private fun Char.isKeyChar(): Boolean =
    isLetterOrDigit() || category == CharCategory.LETTER_NUMBER || category == CharCategory.OTHER_NUMBER

/** End index of a "re…evaluation" phrase starting at [start], else -1. */
private fun reevaluationEnd(lower: String, start: Int): Int {
    if (!lower.startsWith("re", start)) return -1
    if (start > 0 && lower[start - 1].isKeyChar()) return -1
    var i = start + 2
    while (i < lower.length && (lower[i] == ' ' || lower[i] == '-')) i++
    if (!lower.startsWith("evaluation", i)) return -1
    val end = i + "evaluation".length
    if (end < lower.length && lower[end].isKeyChar()) return -1
    return end
}

private fun Double.formatHalfUp(scale: Int, stripTrailingZeros: Boolean): String {
    if (!isFinite()) return toString()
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
    if (firstNonZero < 0) return zeroString(scale, stripTrailingZeros)

    val digits = combined.substring(firstNonZero)
    val dotPos = intPart.length + exp - firstNonZero
    val cut = dotPos + scale
    if (cut < 0) return zeroString(scale, stripTrailingZeros)

    val kept = CharArray(cut) { i -> if (i < digits.length) digits[i] else '0' }
    val roundUp = cut < digits.length && digits[cut] >= '5'
    val rounded = if (roundUp) incrementDigits(kept) else kept
    if (rounded.all { it == '0' }) return zeroString(scale, stripTrailingZeros)

    val padded = if (rounded.size <= scale) {
        CharArray(scale + 1) { i ->
            val src = i - (scale + 1 - rounded.size)
            if (src < 0) '0' else rounded[src]
        }
    } else {
        rounded
    }
    val intLen = padded.size - scale
    val out = StringBuilder(padded.size + 2)
    if (negative) out.append('-')
    out.appendRange(padded, 0, intLen)
    if (scale > 0) {
        var fracEnd = padded.size
        if (stripTrailingZeros) {
            while (fracEnd > intLen && padded[fracEnd - 1] == '0') fracEnd--
        }
        if (fracEnd > intLen) {
            out.append('.')
            out.appendRange(padded, intLen, fracEnd)
        }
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

private fun zeroString(scale: Int, stripTrailingZeros: Boolean): String =
    if (scale == 0 || stripTrailingZeros) "0" else "0." + "0".repeat(scale)
