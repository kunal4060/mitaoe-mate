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
    // A zero/negative count is drift, not a legend entry.
    val positive = counts.filter { it.count > 0 }
    if (positive.isEmpty()) return
    FlowRow(modifier, horizontalArrangement = Arrangement.spacedBy(Space.md), verticalArrangement = Arrangement.spacedBy(Space.xs)) {
        positive.forEach { count ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.size(8.dp).background(gradeTone(count.grade).base, RoundedCornerShape(AppTheme.shapes.cornerRadius(2.dp))))
                Spacer(Modifier.width(Space.xs))
                Text("${count.grade} ${count.count}", style = MaterialTheme.typography.labelMedium.nums(), color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
    }
}
