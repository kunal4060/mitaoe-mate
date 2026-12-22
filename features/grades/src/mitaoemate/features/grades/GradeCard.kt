package mitaoemate.features.grades

import androidx.compose.animation.*
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.ChevronDown
import com.composables.icons.lucide.Lucide
import mitaoemate.core.GradeCourse
import mitaoemate.core.GradeDetails
import mitaoemate.ui.AppTheme
import mitaoemate.ui.SectionCard
import mitaoemate.ui.Space
import mitaoemate.ui.nums
import mitaoemate.ui.tappable

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun GradeCard(
    course: GradeCourse,
    expanded: Boolean,
    details: GradeDetails?,
    loading: Boolean,
    failed: Boolean,
    onToggle: () -> Unit,
    onRefresh: () -> Unit,
    modifier: Modifier = Modifier,
    shape: Shape = AppTheme.shapes.large,
    unavailable: Boolean = false,
) {
    val scheme = MaterialTheme.colorScheme
    val motion = MaterialTheme.motionScheme
    val chevron by animateFloatAsState(if (expanded) 180f else 0f, motion.defaultSpatialSpec())
    val title = course.title.trim().ifBlank { course.code.trim() }.ifBlank { "Course" }
    val gradeLabel = course.grade.trim().takeIf { it.isNotEmpty() && it != "-" } ?: "none"
    // The code is not repeated under a title that already fell back to it.
    val subtitle = listOf(course.code, course.courseType).map { it.trim() }.filter { it.isNotEmpty() && it != title }.distinct().joinToString(" · ")
    SectionCard(
        modifier.fillMaxWidth()
            .tappable(onToggle, title, Role.Button, pressedScale = 0.99f)
            .testTag("grades.course.${course.courseId}")
            .semantics {
                stateDescription = if (expanded) "expanded" else "collapsed"
                contentDescription = "$title, grade $gradeLabel, total ${course.total.trim().takeIf { it.isNotEmpty() && it != "-" } ?: "none"}"
            },
        shape = shape,
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            GradeBadge(course.grade)
            Spacer(Modifier.width(Space.md))
            Column(Modifier.weight(1f)) {
                Text(title, style = MaterialTheme.typography.titleMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
                if (subtitle.isNotEmpty()) {
                    Text(
                        subtitle,
                        style = MaterialTheme.typography.labelMedium,
                        color = scheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            Spacer(Modifier.width(Space.md))
            Column(horizontalAlignment = Alignment.End) {
                // Width-capped: a drift-length total must ellipsise
                // instead of squeezing the title column to nothing.
                Text(course.total.trim().takeIf { it.isNotEmpty() && it != "-" } ?: "–", Modifier.widthIn(max = 96.dp), style = MaterialTheme.typography.titleLargeEmphasized.nums(), maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text("total", style = MaterialTheme.typography.labelSmall, color = scheme.onSurfaceVariant)
            }
            Spacer(Modifier.width(Space.xs))
            Icon(Lucide.ChevronDown, null, Modifier.size(16.dp).rotate(chevron), tint = scheme.onSurfaceVariant)
        }
        AnimatedVisibility(
            expanded,
            enter = expandVertically(motion.defaultSpatialSpec()) + fadeIn(motion.defaultEffectsSpec()),
            exit = shrinkVertically(motion.fastSpatialSpec()) + fadeOut(motion.fastEffectsSpec()),
        ) {
            GradeDetailsPanel(course, details, loading, failed, onRefresh, unavailable)
        }
    }
}
