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
import mitaoemate.core.HistoryCourse
import mitaoemate.ui.AppTheme
import mitaoemate.ui.SectionCard
import mitaoemate.ui.Space
import mitaoemate.ui.nums
import mitaoemate.ui.tappable

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun HistoryCourseCard(course: HistoryCourse, expanded: Boolean, onToggle: () -> Unit, modifier: Modifier = Modifier, shape: Shape = AppTheme.shapes.large) {
    val scheme = MaterialTheme.colorScheme
    val motion = MaterialTheme.motionScheme
    val title = course.title.trim().ifEmpty { course.code.trim() }.ifEmpty { "Course" }
    val gradeLabel = course.grade.trim().take(16).takeIf { it.isNotEmpty() && it != "-" } ?: "none"
    // When the title fell back to the code, repeating it in the subtitle
    // reads "CSE1001 / CSE1001 · Theory"; the code is already the title.
    val subtitle = listOf(if (course.title.isBlank()) "" else course.code, course.distribution).map { it.trim().take(64) }.filter { it.isNotEmpty() }.joinToString(" · ")
    // A component with neither label nor declared date expands to a blank row.
    val components = course.components.filter { it.label.isNotBlank() || it.declared.isNotBlank() }
    val parts = components.isNotEmpty()
    val chevron by animateFloatAsState(if (expanded) 180f else 0f, motion.defaultSpatialSpec())
    SectionCard(
        modifier.fillMaxWidth()
            .then(if (parts) Modifier.tappable(onToggle, title, Role.Button, pressedScale = 0.99f) else Modifier)
            .testTag("grades.history.${course.key}")
            .semantics {
                if (parts) stateDescription = if (expanded) "expanded" else "collapsed"
                // Bounded: the visible title ellipsises, but the spoken
                // label carried a drift-length title whole.
                contentDescription = "${title.take(200)}, grade $gradeLabel" + (course.credits?.takeIf { it.isFinite() && it >= 0.0 }?.let { ", ${it.creditsLabel()} ${if (it == 1.0) "credit" else "credits"}" } ?: "")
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
            // Negative credits are drift, not a "-4 credits" column.
            course.credits?.takeIf { it.isFinite() && it >= 0.0 }?.let {
                Spacer(Modifier.width(Space.md))
                Column(horizontalAlignment = Alignment.End) {
                    Text(it.creditsLabel(), style = MaterialTheme.typography.titleLargeEmphasized.nums())
                    Text(if (it == 1.0) "credit" else "credits", style = MaterialTheme.typography.labelSmall, color = scheme.onSurfaceVariant)
                }
            }
            Spacer(Modifier.width(Space.sm))
            // Space kept without parts, so credits line up.
            if (parts) Icon(Lucide.ChevronDown, null, Modifier.size(16.dp).rotate(chevron), tint = scheme.onSurfaceVariant)
            else Spacer(Modifier.width(16.dp))
        }
        AnimatedVisibility(
            expanded && parts,
            enter = expandVertically(motion.defaultSpatialSpec()) + fadeIn(motion.defaultEffectsSpec()),
            exit = shrinkVertically(motion.fastSpatialSpec()) + fadeOut(motion.fastEffectsSpec()),
        ) {
            Column(Modifier.padding(top = Space.md)) {
                HorizontalDivider(color = scheme.outlineVariant)
                components.forEach { part ->
                    Row(Modifier.fillMaxWidth().padding(top = Space.sm), verticalAlignment = Alignment.CenterVertically) {
                        Text(part.label.trim().take(200), Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
                        if (part.declared.isNotBlank()) {
                            // Width-capped: a drift-length date must not
                            // squeeze the component label to nothing.
                            Text("Declared ${part.declared.trim().take(64)}", Modifier.widthIn(max = 160.dp), style = MaterialTheme.typography.labelMedium, color = scheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                    }
                }
            }
        }
    }
}
