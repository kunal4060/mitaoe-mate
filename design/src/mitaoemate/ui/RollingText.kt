package mitaoemate.ui

import androidx.compose.animation.*
import androidx.compose.animation.core.MutableTransitionState
import androidx.compose.animation.core.rememberTransition
import androidx.compose.foundation.layout.Row
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.*
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.LayoutDirection

private class RollingLatch(val initial: String) {
    var changed = false
}

@Composable
fun RollingText(text: String, modifier: Modifier = Modifier, style: TextStyle = LocalTextStyle.current, color: Color = Color.Unspecified) {
    val latch = remember { RollingLatch(text) }
    if (text != latch.initial) latch.changed = true
    if (!latch.changed) {
        Text(text, modifier, style = style, color = color, maxLines = 1, softWrap = false)
        return
    }
    val previous = remember { mutableStateOf(latch.initial) }
    val prev = previous.value
    // Direction is latched per text: the SideEffect below then sets prev = text,
    // and recomputing from that made up always true on the next frame — a
    // downward roll's transition spec flipped to upward mid-animation.
    val up = remember(text) { numberIn(text) >= numberIn(prev) }
    SideEffect { previous.value = text }
    val spatial = MaterialTheme.motionScheme.defaultSpatialSpec<IntOffset>()
    val effects = MaterialTheme.motionScheme.fastEffectsSpec<Float>()
    // Digits are an LTR sequence even in an RTL layout: a plain Row there lays
    // the per-character cells right-to-left and "42" renders as "24" the moment
    // the roll starts (the un-changed path above is a single Text, always right).
    CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr) {
    Row(modifier.clearAndSetSemantics { this.text = AnnotatedString(text) }) {
        // Per-grapheme cells, not per-Char: a surrogate pair (emoji) or a
        // combining mark split across cells rendered as broken glyphs the
        // moment the roll started.
        val chunks = rollingChunks(text)
        val prevChunks = rollingChunks(prev)
        chunks.forEachIndexed { i, ch ->
            val fromRight = chunks.size - i
            key(fromRight) {
                val startCh = prevChunks.getOrNull(prevChunks.size - fromRight) ?: ch
                val state = remember { MutableTransitionState(startCh) }
                state.targetState = ch
                val transition = rememberTransition(state, label = "digit")
                transition.AnimatedContent(
                    transitionSpec = {
                        val sign = if (up) 1 else -1
                        (slideInVertically(spatial) { it * sign } + fadeIn(effects))
                            .togetherWith(slideOutVertically(spatial) { -it * sign } + fadeOut(effects))
                            .using(SizeTransform(clip = true))
                    },
                ) { c -> Text(c, style = style, color = color, maxLines = 1, softWrap = false) }
            }
        }
    }
    }
}


/**
 * [text] split into user-perceived characters for the roll cells: a code point
 * plus its combining marks, skin-tone/variation/tag modifiers and ZWJ-joined
 * followers; a regional-indicator pair stays one flag.
 */
internal fun rollingChunks(text: String): List<String> {
    fun cpLength(i: Int) =
        if (text[i].isHighSurrogate() && i + 1 < text.length && text[i + 1].isLowSurrogate()) 2 else 1
    fun cpAt(i: Int): Int =
        if (cpLength(i) == 2) 0x10000 + ((text[i].code - 0xD800) shl 10) + (text[i + 1].code - 0xDC00)
        else text[i].code
    val chunks = mutableListOf<String>()
    var i = 0
    while (i < text.length) {
        val start = i
        val first = cpAt(i)
        i += cpLength(i)
        // A flag is two regional indicators.
        if (first in 0x1F1E6..0x1F1FF && i < text.length && cpAt(i) in 0x1F1E6..0x1F1FF) i += cpLength(i)
        while (i < text.length) {
            val cp = cpAt(i)
            val joins = cp == 0x200D || cp in 0x1F3FB..0x1F3FF || cp in 0xFE00..0xFE0F ||
                cp in 0xE0100..0xE01EF || cp in 0xE0020..0xE007F ||
                (cpLength(i) == 1 && text[i].category in setOf(
                    CharCategory.NON_SPACING_MARK,
                    CharCategory.COMBINING_SPACING_MARK,
                    CharCategory.ENCLOSING_MARK,
                ))
            if (!joins) break
            i += cpLength(i)
            // A ZWJ pulls the following code point into the same glyph.
            if (cp == 0x200D && i < text.length) i += cpLength(i)
        }
        chunks += text.substring(start, i)
    }
    return chunks
}

/**
 * The number in [text] for roll direction: sign kept ("-5" < "-2", so digits roll
 * down as the value rises toward zero), grouping commas ignored, and only the
 * first decimal point counts ("1.2.3" is 1.23, not unparseable-as-0).
 */
private fun numberIn(text: String): Double {
    val trimmed = text.trim()
    val sign = if (trimmed.startsWith('-') || trimmed.startsWith('−')) -1.0 else 1.0
    var seenDot = false
    val digits = buildString {
        for (ch in trimmed) {
            when {
                // ASCII only: Char.isDigit() also takes e.g. Arabic-Indic digits, which
                // toDoubleOrNull() then rejects wholesale, reading the value as 0.
                ch in '0'..'9' -> append(ch)
                ch == '.' && !seenDot -> {
                    seenDot = true
                    append(ch)
                }
            }
        }
    }
    return sign * (digits.toDoubleOrNull() ?: 0.0)
}
