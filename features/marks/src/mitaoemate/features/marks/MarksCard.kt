package mitaoemate.features.marks

import androidx.compose.animation.*
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.*
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.ChevronDown
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Sparkles
import com.composables.icons.lucide.User
import mitaoemate.core.MarksCourse
import mitaoemate.data.Settings
import mitaoemate.ui.AppTheme
import mitaoemate.ui.KindChip
import mitaoemate.ui.RollingText
import mitaoemate.ui.SectionCard
import mitaoemate.ui.flashOnChange
import mitaoemate.ui.Space
import mitaoemate.ui.StatusChip
import mitaoemate.ui.nums
import mitaoemate.ui.tappable
import mitaoemate.ui.tone

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun MarksCard(course: MarksCourse, expanded: Boolean, onToggle: () -> Unit, modifier: Modifier = Modifier) {
    val scheme = MaterialTheme.colorScheme
    val motion = MaterialTheme.motionScheme
    val insights = Settings.current.calculatedInsights
    // Blank name and code is a nameless button with an empty TalkBack
    // label; other course cards fall back to "Course" the same way.
    val name = course.name.ifBlank { course.code }.ifBlank { "Course" }
    val latest = if (insights) course.latest?.let { course.assessments.getOrNull(it) } else null
    // ERP Internal Marks totals: summed Marks Obtained / summed Max Marks
    // over the posted components only (see Score.kt). No weightage, no
    // course scale of 100, no SGPA.
    val totals = course.totals
    val assessed = totals.posted > 0
    val chevron by animateFloatAsState(if (expanded) 180f else 0f, motion.defaultSpatialSpec())
    SectionCard(
        modifier.fillMaxWidth()
            .flashOnChange(totals.obtained to totals.max, AppTheme.shapes.large, course.displayBand.tone().base)
            .tappable(onToggle, name, Role.Button, pressedScale = 0.99f)
            .testTag("marks.course.${course.key}")
            .semantics {
                stateDescription = if (expanded) "expanded" else "collapsed"
                contentDescription = listOfNotNull(
                    name,
                    if (insights) {
                        when {
                            // max is only the sum of usable maxima; printing
                            // it as the denominator when percentKnown is
                            // false would claim e.g. "28 of 20 obtained".
                            assessed && totals.percentKnown -> "${totals.obtained.marks()} of ${totals.max.marks()} obtained"
                            assessed -> "${totals.obtained.marks()} obtained, course max unknown"
                            totals.absent > 0 -> "absent, no obtained marks"
                            else -> "no marks yet"
                        }
                    } else {
                        "${course.assessments.size} assessments"
                    },
                    latest?.let { "latest ${it.title.ifBlank { "Assessment" }} ${it.scoreLabel}" },
                ).joinToString(", ")
            },
    ) {
        Row(verticalAlignment = Alignment.Top) {
            Column(Modifier.weight(1f)) {
                Text(name, style = MaterialTheme.typography.titleMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
                Spacer(Modifier.height(Space.xs))
                Row(horizontalArrangement = Arrangement.spacedBy(Space.sm), verticalAlignment = Alignment.CenterVertically) {
                    KindChip(course.isLab, project = course.isProject)
                    // Not when blank, and not again when the title already
                    // fell back to the code above.
                    if (course.code.isNotBlank() && course.code != name) {
                        Text(course.code, Modifier.weight(1f, fill = false), style = MaterialTheme.typography.labelMedium, color = scheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
            if (insights) {
                Spacer(Modifier.width(Space.md))
                Column(horizontalAlignment = Alignment.End) {
                    Row {
                        val style = MaterialTheme.typography.headlineMediumEmphasized.nums()
                        // Nothing posted is not a 0 total.
                        RollingText(if (assessed) totals.obtained.marks() else "–", style = style)
                        if (assessed && totals.percentKnown && totals.max > 0.0) {
                            RollingText(" / ${totals.max.marks()}", style = style, color = scheme.onSurfaceVariant)
                        }
                    }
                    totals.percent?.let {
                        Spacer(Modifier.height(Space.xs))
                        StatusChip(it.percentLabel(), course.displayBand.tone())
                    }
                }
            }
        }
        if (insights) MarksBar(course, Modifier.padding(vertical = Space.md))
        else Spacer(Modifier.height(Space.md))
        Row(verticalAlignment = Alignment.CenterVertically) {
            if (insights) {
                if (latest != null) {
                    Icon(Lucide.Sparkles, null, Modifier.size(14.dp), tint = latest.displayBand.tone().base)
                    Spacer(Modifier.width(Space.xs))
                    Text(
                        "${latest.title.ifBlank { "Assessment" }} · ${latest.scoreLabel}",
                        Modifier.weight(1f),
                        style = MaterialTheme.typography.labelLarge.nums(),
                        color = scheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                } else {
                    // latest is core-supplied and may be missing even when
                    // results are in; never contradict the header totals.
                    Text(
                        when {
                            assessed -> "Marks posted"
                            totals.absent > 0 -> "Absent"
                            else -> "No marks yet"
                        },
                        Modifier.weight(1f),
                        style = MaterialTheme.typography.labelLarge,
                        color = scheme.onSurfaceVariant,
                    )
                }
                Text(
                    when {
                        totals.components == 0 -> "No components yet"
                        // Absent results are posted too, just not summed.
                        totals.unposted > 0 -> "${totals.posted + totals.absent} of ${totals.components} posted"
                        else -> "All posted"
                    },
                    style = MaterialTheme.typography.labelMedium.nums(),
                    color = scheme.onSurfaceVariant,
                    maxLines = 1,
                )
            } else {
                val count = course.assessments.size
                Text(
                    if (count == 0) "No marks yet" else "$count ${if (count == 1) "assessment" else "assessments"}",
                    Modifier.weight(1f),
                    style = MaterialTheme.typography.labelLarge.nums(),
                    color = scheme.onSurfaceVariant,
                    maxLines = 1,
                )
            }
            Spacer(Modifier.width(Space.xs))
            Icon(Lucide.ChevronDown, null, Modifier.size(16.dp).rotate(chevron), tint = scheme.onSurfaceVariant)
        }
        AnimatedVisibility(
            expanded,
            enter = expandVertically(motion.defaultSpatialSpec()) + fadeIn(motion.defaultEffectsSpec()),
            exit = shrinkVertically(motion.fastSpatialSpec()) + fadeOut(motion.fastEffectsSpec()),
        ) {
            Assessments(course, insights)
        }
    }
}

@Composable
private fun Assessments(course: MarksCourse, insights: Boolean) {
    val scheme = MaterialTheme.colorScheme
    Column(Modifier.padding(top = Space.md).clip(AppTheme.shapes.large).background(scheme.surfaceContainerHigh)) {
        Column(Modifier.padding(start = Space.md, top = Space.md, end = Space.md)) {
            // The ERP prints no faculty/slot for internal marks; only show
            // this row when the data actually carries one.
            val who = listOf(course.faculty, course.slot).map { it.trim() }.filter { it.isNotEmpty() }.distinct().joinToString(" · ")
            if (who.isNotEmpty()) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Icon(Lucide.User, null, Modifier.size(14.dp), tint = scheme.onSurfaceVariant)
                    Spacer(Modifier.width(Space.xs))
                    Text(
                        who,
                        style = MaterialTheme.typography.labelLarge,
                        color = scheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            if (course.assessments.isEmpty()) {
                Text(
                    "No components yet",
                    Modifier.padding(vertical = Space.md),
                    style = MaterialTheme.typography.labelLarge,
                    color = scheme.onSurfaceVariant,
                )
            }
            course.assessments.forEachIndexed { i, assessment ->
                if (i > 0) HorizontalDivider(color = scheme.outlineVariant)
                AssessmentRow(assessment, latest = insights && i == course.latest, insights = insights, modifier = Modifier.testTag("marks.course.${course.key}.assessment.$i"))
            }
        }
        val totals = course.totals
        if (insights && totals.posted > 0) {
            Row(
                Modifier.fillMaxWidth().background(scheme.surfaceContainerHighest).padding(horizontal = Space.md, vertical = Space.md).testTag("marks.course.${course.key}.total"),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    // Absent components are excluded from the sum, so the
                    // total is of posted components even when none is awaited.
                    if (totals.unposted > 0 || totals.absent > 0) "Total (posted)" else "Total",
                    Modifier.weight(1f),
                    style = MaterialTheme.typography.titleSmall,
                )
                Text(
                    listOfNotNull(
                        if (totals.percentKnown && totals.max > 0.0) "${totals.obtained.marks()} / ${totals.max.marks()}" else totals.obtained.marks(),
                        totals.percent?.percentLabel(),
                    ).joinToString(" · "),
                    style = MaterialTheme.typography.titleSmall.nums(),
                )
            }
        }
    }
}
