package mitaoemate.features.marks

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.ChevronDown
import com.composables.icons.lucide.Lucide
import mitaoemate.data.Settings
import mitaoemate.ui.AppTheme
import mitaoemate.ui.RollingText
import mitaoemate.ui.SectionCard
import mitaoemate.ui.Space
import mitaoemate.ui.StatusChip
import mitaoemate.ui.flashOnChange
import mitaoemate.ui.nums
import mitaoemate.ui.tappable
import mitaoemate.ui.tone

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun MarksCard(
    course: MarksCourseRecord,
    expanded: Boolean,
    onToggle: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val scheme = MaterialTheme.colorScheme
    val motion = MaterialTheme.motionScheme
    val insights = Settings.current.calculatedInsights
    // Blank name and code is a nameless button with an empty TalkBack
    // label; other course cards fall back to "Course" the same way.
    val name = course.courseName?.takeIf { it.isNotBlank() }
        ?: course.courseCode.ifBlank { "Course" }
    // Bridge-resolved totals: obtained over the declared components,
    // percent only while every declared maximum is printed. Nothing
    // is recomputed here. While no components are joined there is no
    // such total, so the tab's printed obtained figure stands in,
    // figure-only: no percent or max is invented for it (Score.kt).
    val total = course.displayObtained
    val percent = course.displayPercent
    val fallback = course.obtainedFallback
    val chevron by animateFloatAsState(if (expanded) 180f else 0f, motion.defaultSpatialSpec())
    SectionCard(
        modifier.fillMaxWidth()
            // Glow on any figure the card prints moving — a component
            // declaring (declaredCount) or the printed fallback landing
            // changes the card even when total/percent happen to hold.
            .flashOnChange(
                listOf(total, percent, fallback, course.declaredCount, course.componentCount),
                AppTheme.shapes.large,
                course.displayBand.tone().base,
            )
            .tappable(onToggle, name, Role.Button, pressedScale = 0.99f)
            .testTag("marks.course.${course.courseCode}")
            .semantics {
                stateDescription = if (expanded) "expanded" else "collapsed"
                contentDescription = listOfNotNull(
                    name,
                    if (insights) {
                        when {
                            total != null && percent != null ->
                                "${total.marks()} obtained, ${percent.percentLabel()} of declared max"
                            total != null -> "${total.marks()} obtained"
                            else -> "no marks declared yet"
                        }
                    } else if (fallback != null) {
                        // The printed figure is raw ERP data, not a
                        // calculated insight, so it is named (and
                        // shown below) even with insights off.
                        "${fallback.marks()} obtained"
                    } else {
                        "${course.componentCount} components"
                    },
                ).joinToString(", ")
            },
        // Vitap marks course-card radius: 16dp (large), matching
        // SectionCard's default and the flash outline above.
        shape = AppTheme.shapes.large,
    ) {
        Row(verticalAlignment = Alignment.Top) {
            Column(Modifier.weight(1f)) {
                Text(
                    name,
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.Medium,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                if (course.courseCode.isNotBlank() && course.courseCode != name) {
                    Spacer(Modifier.height(Space.xs))
                    Text(
                        course.courseCode,
                        style = MaterialTheme.typography.labelMedium,
                        color = scheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            if (insights || fallback != null) {
                Spacer(Modifier.width(Space.md))
                Column(horizontalAlignment = Alignment.End) {
                    val style = MaterialTheme.typography.headlineMediumEmphasized.nums()
                    // Nothing declared is not a 0 total.
                    RollingText(total?.marks() ?: "–", style = style)
                    percent?.let {
                        Spacer(Modifier.height(Space.xs))
                        StatusChip(it.percentLabel(), course.displayBand.tone())
                    }
                }
            }
        }
        if (insights) MarksBar(course, Modifier.padding(vertical = Space.md))
        else Spacer(Modifier.height(Space.md))
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                when {
                    course.componentCount == 0u -> "No components yet"
                    course.declaredCount < course.componentCount ->
                        "${course.declaredCount} of ${course.componentCount} declared"
                    else -> "All declared"
                },
                Modifier.weight(1f),
                style = MaterialTheme.typography.labelLarge.nums(),
                color = scheme.onSurfaceVariant,
                maxLines = 1,
            )
            Spacer(Modifier.width(Space.xs))
            Icon(
                Lucide.ChevronDown,
                null,
                Modifier.size(16.dp).rotate(chevron),
                tint = scheme.onSurfaceVariant,
            )
        }
        AnimatedVisibility(
            expanded,
            enter = expandVertically(motion.defaultSpatialSpec()) + fadeIn(motion.defaultEffectsSpec()),
            exit = shrinkVertically(motion.fastSpatialSpec()) + fadeOut(motion.fastEffectsSpec()),
        ) {
            Components(course, insights)
        }
    }
}

@Composable
private fun Components(course: MarksCourseRecord, insights: Boolean) {
    val scheme = MaterialTheme.colorScheme
    Column(
        Modifier.padding(top = Space.md).clip(AppTheme.shapes.large)
            .background(scheme.surfaceContainerHigh),
    ) {
        Column(Modifier.padding(start = Space.md, top = Space.md, end = Space.md)) {
            if (course.components.isEmpty()) {
                Text(
                    "No components yet",
                    Modifier.padding(vertical = Space.md),
                    style = MaterialTheme.typography.labelLarge,
                    color = scheme.onSurfaceVariant,
                )
            }
            course.components.forEachIndexed { i, component ->
                if (i > 0) HorizontalDivider(color = scheme.outlineVariant.copy(alpha = 0.6f))
                AssessmentRow(
                    component,
                    insights = insights,
                    modifier = Modifier.testTag("marks.course.${course.courseCode}.component.$i"),
                )
            }
        }
        // The printed-figure fallback is raw ERP data, so its row
        // shows even with calculated insights off; a bridge total
        // over declared components stays insights-gated as before.
        val total = course.displayObtained
        val fallback = course.obtainedFallback
        if ((insights || fallback != null) && total != null) {
            Row(
                Modifier.fillMaxWidth().background(scheme.surfaceContainerHighest)
                    .padding(horizontal = Space.md, vertical = Space.md)
                    .testTag("marks.course.${course.courseCode}.total"),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    when {
                        // Printed figure with no breakdown joined:
                        // calling it a total would claim more than
                        // the tab printed.
                        fallback != null -> "Obtained"
                        course.declaredCount < course.componentCount -> "Total (declared)"
                        else -> "Total"
                    },
                    Modifier.weight(1f),
                    style = MaterialTheme.typography.titleSmall,
                )
                // The total rolls as the headline figure does; the
                // percent rides beside it as plain text.
                Row(verticalAlignment = Alignment.CenterVertically) {
                    RollingText(total.marks(), style = MaterialTheme.typography.titleSmall.nums())
                    course.displayPercent?.let {
                        Text(" · ${it.percentLabel()}", style = MaterialTheme.typography.titleSmall.nums())
                    }
                }
            }
        }
    }
}
