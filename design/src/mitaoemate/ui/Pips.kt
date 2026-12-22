package mitaoemate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp

@Composable
fun Pips(filled: Int, total: Int, modifier: Modifier = Modifier) {
    val empty = MaterialTheme.colorScheme.surfaceContainerHighest
    // Row fills from the start edge, so RTL mirrors for free; semantics carry the count.
    Row(
        modifier.fillMaxWidth().then(
            if (total > 0) Modifier.semantics {
                progressBarRangeInfo = ProgressBarRangeInfo(filled.coerceIn(0, total).toFloat(), 0f..total.toFloat())
            } else Modifier,
        ),
        horizontalArrangement = Arrangement.spacedBy(3.dp),
    ) {
        // repeat() throws on a negative count: a bad total draws nothing, not a crash.
        // Bounded like SkeletonList: a data size passed as total composed until OOM.
        // Past the cap the pips scale proportionally (semantics above keep the
        // real count); Long maths, as filled * cap overflows Int near Int.MAX_VALUE.
        val shown = total.coerceIn(0, 60)
        // Round to nearest, not down: flooring showed zero filled pips for
        // 1-of-61. The interior clamp keeps a part-filled bar from reading
        // empty (1-of-1000) or full (999-of-1000) at any total.
        val filledShown = if (total <= 60) filled.coerceIn(0, shown)
            else ((filled.coerceIn(0, total).toLong() * shown + total / 2) / total).toInt()
                .let { if (filled in 1 until total) it.coerceIn(1, shown - 1) else it }
        repeat(shown) { Box(Modifier.weight(1f).height(6.dp).background(if (it < filledShown) AppTheme.tones.accent else empty, CircleShape)) }
    }
}
