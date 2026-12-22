package mitaoemate.features.grades

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.*
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.*
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import mitaoemate.core.GradeCount
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Space
import mitaoemate.ui.system.isReducedMotion

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun GradeMix(counts: List<GradeCount>, modifier: Modifier = Modifier) {
    // Only positive counts can be drawn: a zero/negative count (the history
    // mix keeps any non-zero parse) would make the total zero or negative
    // and every segment width NaN or backwards.
    // Blank/"-" is no grade (counts() in Rust leaves both out): a
    // cached one would draw an unlabelled segment and a blank legend.
    // Normalised duplicates ("a" beside "A", or a repeated entry) are one
    // grade: unmerged they drew two segments and two legend entries for
    // it. The grade is bounded too, so a drift-length label cannot wrap
    // the legend (or, in the mix, be measured whole on every draw).
    val positive = counts.filter { it.count > 0 && it.grade.trim().let { g -> g.isNotEmpty() && g != "-" } }
        .groupBy { it.grade.trim().uppercase().take(16) }
        .map { (grade, entries) -> GradeCount(grade, entries.sumOf { it.count.toLong() }.coerceAtMost(Int.MAX_VALUE.toLong()).toInt()) }
    if (positive.isEmpty()) return
    val tones = positive.map { gradeTone(it.grade).base }
    val letter = MaterialTheme.typography.labelLargeEmphasized.copy(color = AppTheme.colors.background)
    val measurer = rememberTextMeasurer()
    // Hoisted: isReducedMotion() is @Composable, so it cannot run
    // inside remember's non-composable calculation; only its first
    // value seeds `shown` (reduced motion starts already shown).
    val reduced = isReducedMotion()
    var shown by remember { mutableStateOf(reduced) }
    LaunchedEffect(Unit) { shown = true }
    val grow by animateFloatAsState(if (shown) 1f else 0f, MaterialTheme.motionScheme.slowSpatialSpec())
    val outerDp = AppTheme.shapes.cornerRadius(15.dp)
    val innerDp = AppTheme.shapes.cornerRadius(9.dp)
    Column(
        // Merged: one TalkBack stop reading the mix, instead of the legend's
        // fragments with the bar itself silent.
        modifier.fillMaxWidth().testTag("grades.mix").semantics(mergeDescendants = true) {
            contentDescription = positive.joinToString(", ") { "${it.grade.trim().uppercase()} ${it.count}" }
        },
    ) {
        Canvas(Modifier.fillMaxWidth().height(30.dp)) {
            val gap = 3.dp.toPx()
            val outer = CornerRadius(outerDp.toPx())
            val inner = CornerRadius(innerDp.toPx())
            // Long total: each count is an i32 parse, so an Int sum of
            // drift-scale counts overflows negative and every segment
            // width goes backwards.
            val total = positive.sumOf { it.count.toLong() }.toFloat()
            // Gaps alone can exceed a narrow width; never draw backwards.
            val room = maxOf(0f, size.width - gap * (positive.size - 1)) * grow.coerceIn(0f, 1f)
            // Legend is a Row (reversed in RTL); mirror segments to match it.
            val rtl = layoutDirection == LayoutDirection.Rtl
            var x = 0f
            positive.forEachIndexed { i, count ->
                val w = room * count.count / total
                val start = if (i == 0) outer else inner
                val end = if (i == positive.lastIndex) outer else inner
                val left = if (rtl) size.width - x - w else x
                val tl = if (rtl) end else start
                val tr = if (rtl) start else end
                drawPath(Path().apply { addRoundRect(RoundRect(left, 0f, left + w, size.height, tl, tr, tr, tl)) }, tones[i])
                val text = measurer.measure(count.grade.trim().uppercase(), letter)
                if (text.size.width + 8.dp.toPx() <= w) {
                    drawText(text, topLeft = Offset(left + (w - text.size.width) / 2f, (size.height - text.size.height) / 2f))
                }
                x += w + gap
            }
        }
        Spacer(Modifier.height(Space.sm))
        GradeLegend(positive)
    }
}
