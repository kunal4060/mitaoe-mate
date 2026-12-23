package mitaoemate.features.grades

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import com.composables.icons.lucide.GraduationCap
import com.composables.icons.lucide.Lucide
import mitaoemate.observability.StateRegistry
import mitaoemate.ui.AppTheme
import mitaoemate.ui.EmptyView
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.ScrollToTopOnReselect
import mitaoemate.ui.SectionCard
import mitaoemate.ui.Space
import mitaoemate.ui.UpdatedFooter
import mitaoemate.ui.nums
import mitaoemate.ui.occurrenceKeys

/**
 * Results, the bridge record rendered as printed (`ErpResults`
 * via [GradesRecord]): the per-semester summary rows Result
 * Details prints are the history, SGPA/CGPA are the ERP's own
 * figures, and nothing is recomputed or planned from them —
 * MITAOE's grade-point scale and CGPA rules are unverified, so
 * there is deliberately no GPA planner, trend or projection here.
 * Course rows render only when the record carries them (the real
 * tab prints none). [data] comes from GradesPage: the bridge
 * record over the page watch for a real account, the labelled
 * demo bundle only on the explicit demo account.
 */
@Composable
internal fun GradesScreen(data: GradesRecord, isDemo: Boolean) {
    Column(Modifier.fillMaxSize()) {
        if (isDemo) {
            DemoDataLabel(
                Modifier.padding(start = Space.sm, end = Space.sm, top = Space.xs, bottom = Space.xs),
            )
        }
        if (!data.isPublished) {
            EmptyView(
                Lucide.GraduationCap,
                "No results yet",
                Modifier.testTag("grades.empty"),
                message = "Your results will appear here once ERP publishes them.",
            )
            return@Column
        }
        val listState = rememberLazyListState()
        ScrollToTopOnReselect(listState)
        LaunchedEffect(data) {
            StateRegistry.report(
                "ui.grades",
                mapOf(
                    "summaries" to data.summaries.size,
                    "courses" to data.courses.size,
                    "published" to data.isPublished,
                    "schemaVerified" to data.schemaVerified,
                ),
            )
        }
        LazyColumn(
            Modifier.fillMaxSize().testTag("grades.list"),
            listState,
            contentPadding = PaddingValues(
                start = Space.sm,
                top = Space.xs,
                end = Space.sm,
                bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg,
            ),
            verticalArrangement = Arrangement.spacedBy(Space.md),
        ) {
            item("grades.headline") { HeadlineCard(data, Modifier.animateItem()) }
            if (data.summaries.isNotEmpty()) {
                item("grades.summaries") {
                    SectionCard(
                        Modifier.fillMaxWidth().animateItem(),
                        title = "Semester results",
                        // Printed order is all the record guarantees;
                        // no semester number is inferred from position.
                        subtitle = "As printed by ERP, in printed order",
                        // Vitap card radius (DESIGN-AUDIT 2.4/4.1): 28dp.
                        shape = AppTheme.shapes.extraLargeIncreased,
                    ) {
                        val titles = summaryTitles(data.summaries)
                        data.summaries.forEachIndexed { i, summary ->
                            if (i > 0) {
                                HorizontalDivider(
                                    Modifier.padding(vertical = Space.md),
                                    color = MaterialTheme.colorScheme.outlineVariant,
                                )
                            }
                            SummaryRow(summary, titles[i], i)
                        }
                    }
                }
            }
            if (data.courses.isNotEmpty()) {
                item("grades.courses.title") {
                    Text(
                        "Courses",
                        Modifier.padding(start = Space.xs, top = Space.xs).animateItem(),
                        style = MaterialTheme.typography.titleMediumEmphasized,
                    )
                }
                // Occurrence keys: one course code can be listed
                // twice, and duplicate LazyColumn keys crash. The
                // shared helper suffixes the first occurrence too,
                // so a code literally ending in #1 cannot forge a
                // repeat's key (A, A, A#1).
                val keys = data.courses.occurrenceKeys { it.courseCode }
                itemsIndexed(data.courses, key = { i, _ -> "grades.course.${keys[i]}" }) { _, course ->
                    CourseCard(course, Modifier.animateItem())
                }
            }
            if (!data.schemaVerified) {
                item("grades.schema") {
                    Text(
                        "Result layout not yet verified against ERP — figures are shown exactly as read.",
                        Modifier.padding(horizontal = Space.xs).animateItem()
                            .testTag("grades.schema_unverified"),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
            item("updated") { UpdatedFooter() }
        }
    }
}

/**
 * Printed CGPA/SGPA headline; absent figures stay absent. The
 * figures mirror the last summary row, so the title is that
 * row's term ([headlineTerm]), labelled latest published —
 * never a later term whose result is not out yet.
 */
@Composable
private fun HeadlineCard(data: GradesRecord, modifier: Modifier = Modifier) {
    val scheme = MaterialTheme.colorScheme
    // CGPA hero radius (DESIGN-AUDIT 4.4): extraLarge 24dp.
    SectionCard(
        modifier.fillMaxWidth().testTag("grades.headline"),
        shape = AppTheme.shapes.extraLarge,
    ) {
        Row(verticalAlignment = Alignment.Top) {
            Column(Modifier.weight(1f)) {
                Text(
                    data.headlineTerm() ?: "Results",
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                Spacer(Modifier.height(Space.xs))
                Text(
                    if (data.summaries.isNotEmpty()) {
                        "Latest published result, as printed by ERP"
                    } else {
                        "As printed by ERP"
                    },
                    style = MaterialTheme.typography.labelMedium,
                    color = scheme.onSurfaceVariant,
                )
            }
            data.cgpa?.takeIf { it.isFinite() }?.let { cgpa ->
                Spacer(Modifier.width(Space.md))
                Column(horizontalAlignment = Alignment.End) {
                    Text(
                        cgpa.gpaLabel(),
                        Modifier.testTag("grades.cgpa"),
                        style = MaterialTheme.typography.headlineMediumEmphasized.nums(),
                    )
                    Text(
                        "CGPA",
                        style = MaterialTheme.typography.labelMedium,
                        color = scheme.onSurfaceVariant,
                    )
                }
            }
        }
        val facts = listOfNotNull(
            data.sgpa?.takeIf { it.isFinite() }?.let { "SGPA ${it.gpaLabel()}" },
            // "Earned" only for the summary sum; the legacy course
            // sum is registered course credits, not earned ones.
            data.totalCredits?.takeIf { it.isFinite() }?.let {
                "${it.toDouble().creditsLabel()} credits" +
                    if (data.summaries.isNotEmpty()) " earned" else ""
            },
            data.summaries.size.takeIf { it > 0 }
                ?.let { "$it ${if (it == 1) "semester" else "semesters"}" },
        )
        if (facts.isNotEmpty()) {
            Spacer(Modifier.height(Space.md))
            Text(
                facts.joinToString("  ·  "),
                Modifier.testTag("grades.facts"),
                style = MaterialTheme.typography.labelLarge.nums(),
                color = scheme.onSurfaceVariant,
            )
        }
    }
}

/** One printed summary row; every absent field is simply left out. */
@Composable
private fun SummaryRow(summary: GradesSummaryRecord, title: String, index: Int) {
    val scheme = MaterialTheme.colorScheme
    Column(Modifier.fillMaxWidth().testTag("grades.summary.$index")) {
        Row(verticalAlignment = Alignment.Top) {
            Column(Modifier.weight(1f)) {
                Text(
                    title,
                    style = MaterialTheme.typography.titleSmallEmphasized,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                val detail = listOfNotNull(
                    summary.registeredCourses?.let { "$it courses" },
                    // Printed 0 stays 0, as in the PDF table.
                    summary.failedCourses?.let { "$it failed" },
                    creditsFact(summary),
                    summary.resultDate?.takeIf { it.isNotBlank() }?.let { "Declared $it" },
                )
                if (detail.isNotEmpty()) {
                    Spacer(Modifier.height(Space.xs))
                    Text(
                        detail.joinToString("  ·  "),
                        style = MaterialTheme.typography.bodySmall.nums(),
                        color = scheme.onSurfaceVariant,
                    )
                }
            }
            val figures = listOfNotNull(
                summary.sgpa?.takeIf { it.isFinite() }?.let { "SGPA" to it },
                summary.cgpa?.takeIf { it.isFinite() }?.let { "CGPA" to it },
            )
            if (figures.isNotEmpty()) {
                Spacer(Modifier.width(Space.md))
                Column(horizontalAlignment = Alignment.End) {
                    figures.forEach { (label, value) ->
                        Text(
                            "$label ${value.gpaLabel()}",
                            style = MaterialTheme.typography.titleSmallEmphasized.nums(),
                        )
                    }
                }
            }
        }
    }
}

private fun creditsFact(summary: GradesSummaryRecord): String? {
    val earned = summary.earnedCredits?.takeIf { it.isFinite() }
    val registered = summary.registeredCredits?.takeIf { it.isFinite() }
    return when {
        earned != null && registered != null ->
            "${earned.toDouble().creditsLabel()} of ${registered.toDouble().creditsLabel()} credits"
        earned != null -> "${earned.toDouble().creditsLabel()} credits earned"
        registered != null -> "${registered.toDouble().creditsLabel()} credits registered"
        else -> null
    }
}

/** One course row, only when the record carries course rows. */
@Composable
private fun CourseCard(course: GradesCourseRecord, modifier: Modifier = Modifier) {
    val scheme = MaterialTheme.colorScheme
    val name = course.courseName?.takeIf { it.isNotBlank() }
        ?: course.courseCode.ifBlank { "Course" }
    SectionCard(
        modifier.fillMaxWidth().testTag("grades.course.${course.courseCode}"),
        shape = AppTheme.shapes.extraLargeIncreased,
    ) {
        Row(verticalAlignment = Alignment.Top) {
            Column(Modifier.weight(1f)) {
                Text(
                    name,
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.SemiBold,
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
                val detail = listOfNotNull(
                    course.credits?.takeIf { it.isFinite() }
                        ?.let { "${it.toDouble().creditsLabel()} credits" },
                    course.gradePoints?.takeIf { it.isFinite() }
                        ?.let { "${it.toDouble().creditsLabel()} grade points" },
                    course.totalMarks?.takeIf { it.isFinite() }
                        ?.let { "${it.toDouble().creditsLabel()} marks" },
                )
                if (detail.isNotEmpty()) {
                    Spacer(Modifier.height(Space.xs))
                    Text(
                        detail.joinToString("  ·  "),
                        style = MaterialTheme.typography.bodySmall.nums(),
                        color = scheme.onSurfaceVariant,
                    )
                }
            }
            course.grade?.takeIf { it.isNotBlank() }?.let { grade ->
                Spacer(Modifier.width(Space.md))
                Text(
                    grade,
                    Modifier.testTag("grades.course.${course.courseCode}.grade"),
                    style = MaterialTheme.typography.headlineSmallEmphasized.nums(),
                )
            }
        }
    }
}
