package mitaoemate.features.marks

import mitaoemate.core.ScoreBand

// A non-finite figure (an obtained/max ratio overflowing Double
// range) must read as no figure, never "Infinity"/"Infinity%" in a
// chip or a total; a drift-scale finite figure keeps its bounded
// scientific form instead of expanding into a 300-digit label that
// breaks every row it lands in (as grades' creditsLabel does).
internal fun Double.marks(): String = when {
    !isFinite() -> "–"
    this >= 1e15 || this <= -1e15 -> toString()
    else -> formatHalfUp(scale = 2, stripTrailingZeros = true)
}

internal fun Float.marks(): String = toDouble().marks()

internal fun Double.percentLabel(): String = when {
    !isFinite() -> "–"
    this >= 1e15 || this <= -1e15 -> "${toString()}%"
    else -> "${formatHalfUp(scale = 0, stripTrailingZeros = false)}%"
}

internal fun Float.percentLabel(): String = toDouble().percentLabel()

/**
 * Display maths for the ERP's Internal Marks shape: each component
 * is only Assessment Type, Marks Obtained and Max Marks, and the
 * bridge record already resolves the course totals
 * ([MarksCourseRecord.obtainedTotal],
 * [MarksCourseRecord.percentOfDeclaredMax]) — nothing here
 * recomputes them. The only derived number is a component's own
 * obtained/max percentage; the one fallback is the tab's printed
 * obtained figure, shown figure-only while no components are
 * joined ([MarksCourseRecord.obtainedFallback]). There is no
 * weightage, no course total out of 100 and no SGPA to derive.
 */

/** A component's usable maximum; null when unprinted or corrupt. */
internal val MarksComponentRecord.validMax: Float?
    get() = max?.takeIf { it.isFinite() && it > 0f }

/**
 * This component's obtained as a share of its printed max. An
 * undeclared component has no percent even if the record somehow
 * carries obtained/max figures for it: those figures are not a
 * declared result, so no chip, bar or TalkBack percent may be
 * derived from them (its label stays "Not declared").
 */
internal val MarksComponentRecord.percent: Double?
    get() {
        if (!isDeclared) return null
        val got = obtained?.takeIf { it.isFinite() && it >= 0f } ?: return null
        val cap = validMax ?: return null
        return (got.toDouble() / cap.toDouble() * 100.0).takeIf { it.isFinite() }
    }

/** Band from this component's own obtained/max. */
internal val MarksComponentRecord.displayBand: ScoreBand
    get() = if (!isDeclared) ScoreBand.NOT_POSTED else bandOf(percent)

/**
 * The tab's printed obtained figure, as a fallback only: it is
 * shown when the detail popup has not been joined yet (no
 * components) and the bridge therefore resolved no obtained total
 * over declared components. Without components there is no printed
 * maximum behind the figure, so it renders figure-only — no
 * percent and no max are invented for it. Once components exist,
 * the declared rows and their total are the whole story and the
 * printed figure is not shown alongside them.
 */
internal val MarksCourseRecord.obtainedFallback: Float?
    get() = if (components.isEmpty() && obtainedTotal == null) {
        obtained?.takeIf { it.isFinite() }
    } else {
        null
    }

/** The course figure the card prints: bridge total, else the fallback. */
internal val MarksCourseRecord.displayObtained: Float?
    get() = obtainedTotal ?: obtainedFallback

/**
 * The percent the card may print beside [displayObtained]. Withheld
 * for the printed-figure fallback even if the record carries a
 * percent of declared max: with no components joined, that percent
 * has no declared maximum to be a percent of.
 */
internal val MarksCourseRecord.displayPercent: Float?
    get() = if (obtainedFallback != null) null else percentOfDeclaredMax

/** Band from the percent the card may print; none for the fallback. */
internal val MarksCourseRecord.displayBand: ScoreBand
    get() = bandOf(displayPercent?.toDouble())

internal val MarksComponentRecord.scoreLabel: String
    get() = when {
        !isDeclared || obtained == null -> "Not declared"
        validMax != null -> "${obtained.marks()} / ${validMax!!.marks()}"
        else -> obtained.marks()
    }

private fun bandOf(percent: Double?): ScoreBand = when {
    percent == null || percent.isNaN() -> ScoreBand.NOT_POSTED
    percent >= 75.0 -> ScoreBand.STRONG
    percent >= 60.0 -> ScoreBand.FAIR
    else -> ScoreBand.LOW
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
