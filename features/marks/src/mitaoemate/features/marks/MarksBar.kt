package mitaoemate.features.marks

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.*
import androidx.compose.ui.unit.*
import mitaoemate.core.MarksCourse
import mitaoemate.ui.AppTheme
import mitaoemate.ui.tone

/**
 * One segment per ERP component, sized by that component's Max Marks and
 * filled to Marks Obtained / Max Marks. The bar's whole width is the sum of
 * the components' maxima — there is no 100-mark course scale behind it.
 * A re-evaluation folds into the component it re-marks (better attempt), so
 * it never gets a second segment or widens the bar. Unposted (or absent)
 * components stay unfilled; they are not zeroes. If any component has no
 * usable Max its segment cannot be sized, so no bar is drawn at all —
 * an empty track would read as 0% for the ERP's obtained-only marks
 * (Internal Marks prints no Max), and renormalising over the remaining
 * components would imply a course percentage the totals refuse to print.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun MarksBar(course: MarksCourse, modifier: Modifier = Modifier, thickness: Dp = 12.dp) {
    val components = course.foldedComponents
    // Normalise by the largest Max before Float: a corrupt huge Max would
    // otherwise overflow to Infinity and turn every segment width NaN.
    val largest = components.mapNotNull { it.validMax }.maxOrNull()
    val parts = if (largest == null || components.any { it.validMax == null }) {
        emptyList()
    } else {
        components.map { component ->
            Triple(
                (component.validMax!! / largest).toFloat(),
                ((component.percent ?: 0.0) / 100).toFloat().coerceIn(0f, 1f),
                component.displayBand.tone(),
            )
        }
    }
    var shown by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { shown = true }
    val grow = animateFloatAsState(if (shown) 1f else 0f, MaterialTheme.motionScheme.slowSpatialSpec())
    val rest = MaterialTheme.colorScheme.surfaceContainerHighest
    val r = AppTheme.shapes.cornerRadius(1.dp)
    // After every remember/effect above, so the slot table is stable when
    // a refresh moves a course between sized and unsized: keep only the
    // caller's padding, draw no track.
    if (parts.isEmpty()) {
        Box(modifier.fillMaxWidth())
        return
    }
    Canvas(modifier.fillMaxWidth().height(thickness).clip(AppTheme.shapes.pill)) {
        val factor = grow.value
        val total = parts.sumOf { it.first.toDouble() }.toFloat()
        if (total <= 0f || !total.isFinite()) {
            drawRoundRect(rest, Offset.Zero, size, CornerRadius(r.toPx()))
            return@Canvas
        }
        // Many components must not let the gaps eat the whole width and
        // drive segment widths negative.
        val gaps = (parts.size - 1).coerceAtLeast(0)
        val gap = if (gaps == 0) 0f else minOf(2.dp.toPx(), size.width / (gaps * 2))
        val room = (size.width - gap * gaps).coerceAtLeast(0f)
        // Segments run from the start edge (right in RTL); fill anchors there too.
        val rtl = layoutDirection == LayoutDirection.Rtl
        var x = 0f
        val radius = CornerRadius(r.toPx())
        parts.forEach { (max, fill, tone) ->
            val w = room * max / total
            val left = if (rtl) size.width - x - w else x
            drawRoundRect(tone.base.copy(alpha = 0.25f), Offset(left, 0f), Size(w, size.height), radius)
            // The spring overshoots a little; never past the segment.
            val fillW = (w * fill * factor).coerceIn(0f, w)
            drawRoundRect(tone.base, Offset(if (rtl) left + w - fillW else left, 0f), Size(fillW, size.height), radius)
            x += w + gap
        }
    }
}
