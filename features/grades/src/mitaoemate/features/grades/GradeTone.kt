package mitaoemate.features.grades

import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import kotlin.math.ceil
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Tone

@Composable
internal fun gradeTone(grade: String): Tone = AppTheme.tones.let {
    when (grade.trim().uppercase()) {
        "S" -> it.success
        "A" -> it.lab
        "B" -> it.accentTone
        "C", "D" -> it.warning
        "E", "F", "N" -> it.danger
        else -> MaterialTheme.colorScheme.run { Tone(outline, surfaceContainerHigh, onSurfaceVariant) }
    }
}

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

internal fun Double.fixed2(): String = fixed(2)

/**
 * Credits as counted, to three decimals with trailing zeros
 * trimmed: 4, 1.5, 3.25. Rounding to one decimal would label a
 * 3.25-credit course "3.3" while the planner weights it 3.25.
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

/**
 * A needed semester GPA rounded up to hundredths, so the stated
 * figure actually reaches the target: needing 9.504 must not
 * read "9.50", and needing 10.004 must not read "needs 10.00"
 * beside "out of reach".
 */
internal fun Double.neededLabel(): String {
    if (!isFinite()) return fixed2()
    // Drift-scale needs (the planner clamps them at f64::MAX) stay
    // scientific like creditsLabel: fixed2 would expand one into a
    // 312-digit label inside the target card.
    if (this > 1e15 || this < -1e15) return toString()
    return (ceil(this * 100 - 1e-7) / 100).fixed2()
}
