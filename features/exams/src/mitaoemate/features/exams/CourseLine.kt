package mitaoemate.features.exams

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import mitaoemate.core.ScheduledPaper
import mitaoemate.ui.Space

@Composable
internal fun CourseLine(paper: ScheduledPaper, modifier: Modifier = Modifier) {
    Row(modifier.fillMaxWidth().testTag("exams.undated.${paper.key}"), verticalAlignment = Alignment.CenterVertically) {
        Text(paper.name.ifBlank { paper.code }, Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Spacer(Modifier.width(Space.md))
        Text(paper.code, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}
