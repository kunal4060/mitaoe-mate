package mitaoemate.features.grades

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.composables.icons.lucide.GraduationCap
import com.composables.icons.lucide.Lucide
import mitaoemate.observability.StateRegistry
import mitaoemate.ui.AppTheme
import mitaoemate.ui.EmptyView
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.ScrollToTopOnReselect
import mitaoemate.ui.Space
import mitaoemate.ui.ThemeBadge
import mitaoemate.ui.UpdatedFooter
import mitaoemate.ui.connected
import mitaoemate.ui.heroCookie
import mitaoemate.ui.nums
import mitaoemate.ui.occurrenceKeys
import mitaoemate.ui.system.BadgeRole
import mitaoemate.ui.system.SurfaceRole

/**
 * Vitap connected-segment geometry (DESIGN-AUDIT §4.2): segments
 * of one stack sit [SegmentGap] apart, the stack's outer corners
 * are [SegmentOuter] and the corners where segments meet are
 * [SegmentInner]. The radii ride `cornerRadius`, so a theme pack
 * that squares its corners squares the stack with it; at the
 * default corner scale these are exactly 28dp / 6dp.
 */
private val SegmentGap = 3.dp
private val SegmentOuter = 28.dp
private val SegmentInner = 6.dp

/** Vitap grade-badge size: a 44dp cookie holding the printed grade. */
private val GradeBadgeSize = 44.dp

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
 *
 * Layout is the Vitap grades geometry: an accent hero with the
 * CGPA large (§4.4), then the semester summaries and any course
 * rows as connected segment stacks (§4.2), each course grade in
 * a 44dp [GradeBadge]. Geometry only — every figure and grade
 * shown is one ERP printed, in printed order.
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
        val hasSummaries = data.summaries.isNotEmpty()
        val hasCourses = data.courses.isNotEmpty()
        LazyColumn(
            Modifier.fillMaxSize().testTag("grades.list"),
            listState,
            contentPadding = PaddingValues(
                start = Space.sm,
                top = Space.xs,
                end = Space.sm,
                bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg,
            ),
            // The stacks' 3dp segment gap is the list rhythm; the
            // wider 12dp section gap is restored with padding on
            // the hero, headers, schema note and footer below, so
            // summary and course segments stay individual items
            // and a long course list still recycles.
            verticalArrangement = Arrangement.spacedBy(SegmentGap),
        ) {
            item("grades.headline") {
                HeadlineCard(
                    data,
                    Modifier.animateItem().padding(
                        bottom = if (hasSummaries || hasCourses) Space.md - SegmentGap else 0.dp,
                    ),
                )
            }
            if (hasSummaries) {
                item("grades.summaries.title") {
                    Column(
                        Modifier.padding(
                            start = Space.xs,
                            end = Space.xs,
                            bottom = Space.sm - SegmentGap,
                        ).animateItem(),
                    ) {
                        Text(
                            "Semester results",
                            Modifier.semantics { heading() },
                            style = MaterialTheme.typography.titleMediumEmphasized,
                        )
                        Spacer(Modifier.height(2.dp))
                        Text(
                            // Printed order is all the record guarantees;
                            // no semester number is inferred from position.
                            "As printed by ERP, in printed order",
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
                // A lone row wears the checked radio's semester
                // label; several rows keep printed-order titles.
                val titles = summaryTitles(data.summaries, data.semester)
                itemsIndexed(
                    data.summaries,
                    key = { i, _ -> "grades.summary.$i" },
                ) { i, summary ->
                    SummarySegment(summary, titles[i], i, data.summaries.size, Modifier.animateItem())
                }
            }
            if (hasCourses) {
                item("grades.courses.title") {
                    Text(
                        "Courses",
                        Modifier.padding(
                            start = Space.xs,
                            // With summaries above, the title opens a
                            // new section (12dp); without them the
                            // hero's own bottom padding already did.
                            top = if (hasSummaries) Space.md - SegmentGap else 0.dp,
                            bottom = Space.sm - SegmentGap,
                        ).animateItem(),
                        style = MaterialTheme.typography.titleMediumEmphasized,
                    )
                }
                // Occurrence keys: one course code can be listed
                // twice, and duplicate LazyColumn keys crash. The
                // shared helper suffixes the first occurrence too,
                // so a code literally ending in #1 cannot forge a
                // repeat's key (A, A, A#1).
                val keys = data.courses.occurrenceKeys { it.courseCode }
                itemsIndexed(data.courses, key = { i, _ -> "grades.course.${keys[i]}" }) { i, course ->
                    CourseSegment(course, i, data.courses.size, Modifier.animateItem())
                }
            }
            if (!data.schemaVerified) {
                item("grades.schema") {
                    Text(
                        "Result layout not yet verified against ERP — figures are shown exactly as read.",
                        Modifier.padding(
                            start = Space.xs,
                            top = Space.md - SegmentGap,
                            end = Space.xs,
                        ).animateItem()
                            .testTag("grades.schema_unverified"),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
            item("updated") {
                // Padding on the footer itself: it renders nothing
                // when there is no update line, and a wrapper would
                // leave the padding behind as dead space.
                UpdatedFooter(Modifier.padding(top = Space.md - SegmentGap))
            }
        }
    }
}

/**
 * One segment of a connected stack: card fill, 16dp × 12dp
 * padding, and the [connected] shape for its place in the stack
 * (outer 28dp, inner 6dp, vertical). A lone segment is all
 * outer corners, as [connected] already resolves.
 */
@Composable
private fun Segment(
    index: Int,
    count: Int,
    modifier: Modifier = Modifier,
    content: @Composable () -> Unit,
) {
    val design = AppTheme.design
    design.surface.Container(
        role = SurfaceRole.Card,
        modifier = modifier.fillMaxWidth(),
        shape = design.surface.containerShape(
            SurfaceRole.Card,
            connected(
                index,
                count,
                AppTheme.shapes.cornerRadius(SegmentOuter),
                AppTheme.shapes.cornerRadius(SegmentInner),
                vertical = true,
            ),
        ),
        fill = AppTheme.colors.card,
        borderColor = null,
        onClick = null,
        padding = PaddingValues(horizontal = Space.lg, vertical = Space.md),
    ) {
        content()
    }
}

/**
 * Printed CGPA/SGPA headline as the Vitap accent hero
 * (DESIGN-AUDIT §4.4): accent-subtle fill, extraLarge (24dp)
 * corners, heroCookie watermark, 20dp padding, and the CGPA
 * large in display type. Absent figures stay absent — an
 * unprinted CGPA leaves the hero with its term and facts, never
 * a placeholder figure. The figures mirror the last summary
 * row, so the title is that row's term ([headlineTerm]),
 * labelled latest published — never a later term whose result
 * is not out yet.
 */
@Composable
private fun HeadlineCard(data: GradesRecord, modifier: Modifier = Modifier) {
    val scheme = MaterialTheme.colorScheme
    val tone = AppTheme.tones.accentTone
    val design = AppTheme.design
    design.surface.Container(
        role = SurfaceRole.Card,
        modifier = modifier.fillMaxWidth().testTag("grades.headline"),
        shape = design.surface.containerShape(SurfaceRole.Card, AppTheme.shapes.extraLarge),
        fill = tone.subtle,
        borderColor = null,
        onClick = null,
        padding = PaddingValues(0.dp),
    ) {
        // heroCookie on the full-bleed box, not the padded column:
        // the 220dp watermark offsets +70dp right / −80dp top from
        // the card bounds (§4.4, as Profile's hero draws it), and
        // the Container clip keeps it inside the 24dp corners.
        Box(Modifier.fillMaxWidth().heroCookie()) {
            Column(Modifier.fillMaxWidth().padding(20.dp)) {
                Row(verticalAlignment = Alignment.Top) {
                    Column(Modifier.weight(1f)) {
                        Text(
                            data.headlineTerm() ?: "Results",
                            style = MaterialTheme.typography.titleMedium,
                            fontWeight = FontWeight.SemiBold,
                            color = scheme.onSurface,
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
                            color = tone.onSubtle,
                        )
                    }
                    data.cgpa?.takeIf { it.isFinite() }?.let { cgpa ->
                        Spacer(Modifier.width(Space.md))
                        Column(horizontalAlignment = Alignment.End) {
                            Text(
                                cgpa.gpaLabel(),
                                Modifier.testTag("grades.cgpa"),
                                style = MaterialTheme.typography.displayLargeEmphasized.nums(),
                                color = scheme.onSurface,
                                maxLines = 1,
                            )
                            Text(
                                "CGPA",
                                style = MaterialTheme.typography.labelMedium,
                                color = tone.onSubtle,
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
                        color = tone.onSubtle,
                    )
                }
            }
        }
    }
}

/** One printed summary row as a stack segment; absent fields stay out. */
@Composable
private fun SummarySegment(
    summary: GradesSummaryRecord,
    title: String,
    index: Int,
    count: Int,
    modifier: Modifier = Modifier,
) {
    val scheme = MaterialTheme.colorScheme
    Segment(index, count, modifier.testTag("grades.summary.$index")) {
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

/** One course row as a stack segment, only when the record carries rows. */
@Composable
private fun CourseSegment(
    course: GradesCourseRecord,
    index: Int,
    count: Int,
    modifier: Modifier = Modifier,
) {
    val scheme = MaterialTheme.colorScheme
    val name = course.courseName?.takeIf { it.isNotBlank() }
        ?: course.courseCode.ifBlank { "Course" }
    Segment(index, count, modifier.testTag("grades.course.${course.courseCode}")) {
        Row(verticalAlignment = Alignment.CenterVertically) {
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
                GradeBadge(grade.trim(), course.courseCode)
            }
        }
    }
}

/**
 * The printed grade in a 44dp cookie badge (BadgeRole.Status
 * variant 0, the attendance badge's silhouette at grade size):
 * accent-subtle fill, accent ink, W800 tight-tracked label that
 * steps down as the printed grade lengthens so it stays inside
 * the cookie. One tone for every grade, deliberately: MITAOE's
 * grade scale is unverified, so the badge must not colour-rank
 * letters it cannot order — it shows the grade ERP printed and
 * says nothing about where that grade stands.
 */
@Composable
private fun GradeBadge(grade: String, courseCode: String) {
    val tone = AppTheme.tones.accentTone
    ThemeBadge(
        role = BadgeRole.Status,
        fill = tone.subtle,
        modifier = Modifier.size(GradeBadgeSize),
        variant = 0,
    ) {
        Text(
            grade,
            Modifier.testTag("grades.course.$courseCode.grade")
                .padding(horizontal = 2.dp),
            style = MaterialTheme.typography.titleLargeEmphasized.nums(
                fontSize = when {
                    grade.length <= 2 -> 19.sp
                    grade.length == 3 -> 16.sp
                    else -> 13.sp
                },
                fontWeight = FontWeight.W800,
                letterSpacing = (-0.5).sp,
            ),
            color = tone.onSubtle,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}
