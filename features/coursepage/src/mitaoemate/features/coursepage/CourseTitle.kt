package mitaoemate.features.coursepage

import androidx.compose.foundation.layout.Column
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import mitaoemate.core.CoursePart

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun CourseTitle(course: CoursePart, modifier: Modifier = Modifier, large: Boolean = false) {
    Column(modifier) {
        val codeLine = listOf(course.code, course.label).filter { it.isNotBlank() }.joinToString(" · ")
        if (codeLine.isNotBlank()) {
            Text(codeLine, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Text(
            course.title.ifBlank { course.code.ifBlank { "Course" } },
            style = if (large) MaterialTheme.typography.headlineSmallEmphasized else MaterialTheme.typography.titleLargeEmphasized,
        )
    }
}
