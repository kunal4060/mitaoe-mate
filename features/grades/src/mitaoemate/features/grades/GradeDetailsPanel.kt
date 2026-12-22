package mitaoemate.features.grades

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.RefreshCw
import mitaoemate.core.GradeCourse
import mitaoemate.core.GradeCutoff
import mitaoemate.core.GradeDetails
import mitaoemate.core.GradeMark
import mitaoemate.data.Settings
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Button
import mitaoemate.ui.ButtonVariant
import mitaoemate.ui.ProgressBar
import mitaoemate.ui.Skeleton
import mitaoemate.ui.Space
import mitaoemate.ui.nums
import mitaoemate.ui.labelMediumSemiBold
import mitaoemate.ui.tone

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun GradeDetailsPanel(course: GradeCourse, details: GradeDetails?, loading: Boolean, failed: Boolean, onRefresh: () -> Unit, unavailable: Boolean = false) {
    val scheme = MaterialTheme.colorScheme
    Column(Modifier.fillMaxWidth().padding(top = Space.md).testTag("grades.course.${course.courseId}.details")) {
        HorizontalDivider(color = scheme.outlineVariant)
        if (details == null) {
            if (unavailable) {
                // No course id to fetch with: retrying can never succeed, so
                // say so instead of offering a button that does nothing.
                Text(
                    "Breakdown unavailable for this course",
                    Modifier.padding(top = Space.md),
                    style = MaterialTheme.typography.bodyMedium,
                    color = scheme.onSurfaceVariant,
                )
            } else if (loading || !failed) {
                Column(Modifier.padding(top = Space.md), verticalArrangement = Arrangement.spacedBy(Space.sm)) {
                    Skeleton(height = 28.dp, radius = 8.dp)
                    Skeleton(height = 44.dp, radius = 8.dp)
                    Skeleton(height = 44.dp, radius = 8.dp)
                }
            } else {
                Row(Modifier.fillMaxWidth().padding(top = Space.md), verticalAlignment = Alignment.CenterVertically) {
                    Text("Couldn't load the breakdown", Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium, color = scheme.onSurfaceVariant)
                    Button(onRefresh, Modifier.testTag("grades.course.${course.courseId}.retry"), variant = ButtonVariant.Ghost) { Text("Try again") }
                }
            }
            return@Column
        }
        // A cut-off/section with nothing in it is drift: it rendered an
        // empty chip / blank header row and suppressed the
        // "No breakdown published yet" message below.
        val cutoffs = details.cutoffs.filter { it.grade.isNotBlank() || it.range.isNotBlank() }
        val sections = details.sections.filter { it.title.isNotBlank() || it.total.isNotBlank() || it.marks.isNotEmpty() }
        if (cutoffs.isNotEmpty()) {
            Label(listOf("Grade cut-offs", course.gradingType).filter { it.isNotBlank() }.joinToString(" · "), Modifier.padding(top = Space.md, bottom = Space.sm))
            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                // Normalised compare, like GradeBadge/gradeTone: a
                // cached "a " must still highlight against course "A".
                cutoffs.forEach { Cutoff(it, achieved = course.grade.trim().uppercase().takeIf { g -> g.isNotEmpty() && g != "-" } == it.grade.trim().uppercase()) }
            }
        }
        val insights = Settings.current.calculatedInsights
        // With no sections the grand total is the only figure there is, so it
        // shows even with insights on; otherwise it is the non-insights total.
        // Insights replaces the grand total with weighted section totals;
        // when every section total is blank that replacement shows
        // nothing, so the grand total is still the only figure there is.
        if (details.grandTotal.isNotBlank() && (sections.isEmpty() || (!insights && sections.size > 1) || (insights && sections.all { it.total.isBlank() }))) {
            Row(Modifier.fillMaxWidth().padding(top = Space.md), verticalAlignment = Alignment.CenterVertically) {
                Label("Grand total", Modifier.weight(1f))
                // Width-capped: a drift-length total must ellipsise
                // instead of squeezing the label to nothing.
                Text(details.grandTotal.trim(), Modifier.widthIn(max = 160.dp), style = MaterialTheme.typography.labelMediumSemiBold.nums(), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        sections.forEach { section ->
            Row(Modifier.fillMaxWidth().padding(top = Space.lg, bottom = Space.xs), verticalAlignment = Alignment.CenterVertically) {
                Label(section.title.ifBlank { "Section" }, Modifier.weight(1f))
                if (insights && section.total.isNotBlank()) {
                    Text("${section.total.trim()} weighted", Modifier.widthIn(max = 160.dp), style = MaterialTheme.typography.labelMediumSemiBold.nums(), maxLines = 1, overflow = TextOverflow.Ellipsis)
                } else if (!insights && sections.size == 1 && details.grandTotal.isNotBlank()) {
                    Text("Total ${details.grandTotal.trim()}", Modifier.widthIn(max = 160.dp), style = MaterialTheme.typography.labelMediumSemiBold.nums(), maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
            section.marks.forEachIndexed { i, mark ->
                if (i > 0) HorizontalDivider(color = scheme.outlineVariant)
                MarkRow(mark, insights)
            }
        }
        if (cutoffs.isEmpty() && sections.isEmpty() && details.grandTotal.isBlank()) {
            Text(
                "No breakdown published yet",
                Modifier.padding(top = Space.md),
                style = MaterialTheme.typography.bodyMedium,
                color = scheme.onSurfaceVariant,
            )
        }
        Row(Modifier.fillMaxWidth().padding(top = Space.xs), horizontalArrangement = Arrangement.End, verticalAlignment = Alignment.CenterVertically) {
            Button(
                if (!loading) onRefresh else null,
                Modifier.testTag("grades.course.${course.courseId}.refresh"),
                variant = ButtonVariant.Ghost,
            ) {
                if (loading) LoadingIndicator(Modifier.size(18.dp)) else Icon(Lucide.RefreshCw, null, Modifier.size(16.dp))
                Text("Refresh")
            }
        }
    }
}

@Composable
private fun Label(text: String, modifier: Modifier = Modifier) {
    Text(text, modifier, style = MaterialTheme.typography.labelMediumSemiBold, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
}

@Composable
private fun Cutoff(cutoff: GradeCutoff, achieved: Boolean) {
    val scheme = MaterialTheme.colorScheme
    val tone = gradeTone(cutoff.grade)
    // Displayed as compared (trimmed/uppercased, bounded): a cached
    // "a " chip read as a different grade from the "A" it highlights,
    // and a drift-length grade/range bloated the chip's semantics.
    val grade = cutoff.grade.trim().uppercase().take(16)
    val range = cutoff.range.trim().take(64)
    val shape = RoundedCornerShape(AppTheme.shapes.cornerRadius(if (achieved) 15.dp else 10.dp))
    Box(
        Modifier
            .background(if (achieved) tone.subtle else Color.Transparent, shape)
            .border(BorderStroke(1.dp, if (achieved) tone.base else scheme.outlineVariant), shape)
            .padding(horizontal = 10.dp, vertical = 5.dp)
            .testTag("grades.cutoff.$grade"),
    ) {
        Text(
            buildAnnotatedString {
                if (grade.isNotEmpty()) {
                    withStyle(SpanStyle(fontWeight = FontWeight.Bold, color = if (achieved) tone.onSubtle else scheme.onSurface)) { append("$grade ") }
                }
                withStyle(SpanStyle(color = if (achieved) tone.onSubtle else scheme.onSurfaceVariant)) { append(range) }
            },
            style = MaterialTheme.typography.labelMedium.nums(),
            // A drift-length range must ellipsise inside its chip
            // instead of wrapping the chip into a tall block.
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun MarkRow(mark: GradeMark, insights: Boolean) {
    val scheme = MaterialTheme.colorScheme
    Column(Modifier.fillMaxWidth().padding(vertical = Space.sm)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(mark.title, Modifier.weight(1f), style = MaterialTheme.typography.titleSmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Spacer(Modifier.width(Space.sm))
            Text(
                buildAnnotatedString {
                    append(mark.scored.trim().ifEmpty { "–" })
                    if (mark.max.isNotBlank()) {
                        withStyle(SpanStyle(color = scheme.onSurfaceVariant)) { append(" / ${mark.max.trim()}") }
                    }
                },
                Modifier.widthIn(max = 140.dp),
                style = MaterialTheme.typography.titleSmall.nums(),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Spacer(Modifier.height(6.dp))
        Row(verticalAlignment = Alignment.CenterVertically) {
            val percent = mark.percent?.takeIf { it.isFinite() }
            if (insights && percent != null) {
                ProgressBar((percent / 100).toFloat(), mark.band.tone().base, Modifier.weight(1f), height = 8.dp)
                Spacer(Modifier.width(Space.md))
            } else if (insights) {
                // Unknown percent is not 0%: keep the weighted figure
                // right-aligned without drawing an empty bar for it.
                Spacer(Modifier.weight(1f))
            }
            val weighted = mark.weighted.trim().ifEmpty { "–" }
            Text(
                if (mark.weightage.isBlank()) weighted else "$weighted of ${mark.weightage.trim()}",
                Modifier.widthIn(max = 180.dp),
                style = MaterialTheme.typography.labelMedium.nums(),
                color = scheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}
