package mitaoemate.features.exams

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import mitaoemate.core.ScheduledPaper
import mitaoemate.ui.Space

@Composable
internal fun CourseLine(paper: ScheduledPaper, modifier: Modifier = Modifier, occurrence: Int = 0) {
    Row(modifier.fillMaxWidth().testTag("exams.undated.$occurrence.${paper.key}"), verticalAlignment = Alignment.CenterVertically) {
        Text(
            paper.name.ifBlank { paper.code.ifBlank { "Exam" } },
            Modifier.weight(1f),
            style = MaterialTheme.typography.bodyMedium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        // Don't repeat the code when it is already the title (blank printed
        // name, or the ERP printed the code as the name too).
        if (paper.name.isNotBlank() && paper.code.isNotBlank() && paper.code.trim() != paper.name.trim()) {
            Spacer(Modifier.width(Space.md))
            // Capped and ellipsised: an unbounded code was measured first
            // and could squeeze the weighted title to nothing.
            Text(
                paper.code,
                Modifier.widthIn(max = 140.dp),
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}
