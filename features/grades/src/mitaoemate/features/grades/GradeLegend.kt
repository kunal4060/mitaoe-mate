package mitaoemate.features.grades

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.unit.dp
import mitaoemate.core.GradeCount
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Space
import mitaoemate.ui.nums

@Composable
internal fun GradeLegend(counts: List<GradeCount>, modifier: Modifier = Modifier) {
    // A zero/negative count, or a blank/"-" grade, is drift, not a legend entry.
    // Normalised duplicates ("a" beside "A", or a repeated entry) are one
    // grade: unmerged they drew two segments and two legend entries for
    // it. The grade is bounded too, so a drift-length label cannot wrap
    // the legend (or, in the mix, be measured whole on every draw).
    val positive = counts.filter { it.count > 0 && it.grade.trim().let { g -> g.isNotEmpty() && g != "-" } }
        .groupBy { it.grade.trim().uppercase().take(16) }
        .map { (grade, entries) -> GradeCount(grade, entries.sumOf { it.count.toLong() }.coerceAtMost(Int.MAX_VALUE.toLong()).toInt()) }
    if (positive.isEmpty()) return
    FlowRow(modifier, horizontalArrangement = Arrangement.spacedBy(Space.md), verticalArrangement = Arrangement.spacedBy(Space.xs)) {
        positive.forEach { count ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.size(8.dp).background(gradeTone(count.grade).base, RoundedCornerShape(AppTheme.shapes.cornerRadius(2.dp))))
                Spacer(Modifier.width(Space.xs))
                Text("${count.grade.trim().uppercase()} ${count.count}", style = MaterialTheme.typography.labelMedium.nums(), color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
    }
}
