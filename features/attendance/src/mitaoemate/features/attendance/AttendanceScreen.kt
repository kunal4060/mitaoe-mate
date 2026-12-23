package mitaoemate.features.attendance

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.ChevronRight
import com.composables.icons.lucide.ClipboardList
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.AppTheme
import mitaoemate.ui.EmptyView
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.LocalOpenDetail
import mitaoemate.ui.SectionCard
import mitaoemate.ui.Space
import mitaoemate.ui.UpdatedFooter
import mitaoemate.ui.autoMirrored
import mitaoemate.ui.nums

/**
 * The attendance screen on the clean bridge record: ERP's overall
 * summary boxes verbatim above the course rows, each row showing
 * the ERP-printed percent as the badge figure, Present/Total and
 * Absent/OD exactly as printed (unprinted OD is "–", never 0).
 *
 * No standing, skip or attend verdict is derived here: MITAOE's
 * attendance threshold and OD-counting rule are unmeasured, so
 * the record's planner verdicts are null and the screen says so
 * once, instead of planning against an assumed target. When a
 * verdict does arrive it renders as-is.
 */
@Composable
internal fun AttendanceScreen(record: AttendanceRecord, demo: Boolean) {
    val bridge = record.toBridgeRecord()
    Column(Modifier.fillMaxSize().testTag("screen.attendance")) {
        if (demo) {
            DemoDataLabel(
                Modifier.padding(start = Space.sm, end = Space.sm, top = Space.xs, bottom = Space.xs),
            )
        }
        if (record.courses.isEmpty() && record.summaryTotal == 0u) {
            // Scrollable like PageScaffold's own empty state, so the
            // pull-to-refresh the message promises actually engages
            // (a non-scrollable child gives the pull nothing to pull).
            Column(
                Modifier.fillMaxSize().verticalScroll(rememberScrollState()),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.Center,
            ) {
                EmptyView(
                    Lucide.ClipboardList,
                    "No attendance yet",
                    Modifier.testTag("attendance.empty"),
                    message = "No attendance came back from ERP for this semester yet. Pull down to check again.",
                )
            }
            return
        }
        LazyColumn(
            Modifier.fillMaxSize().testTag("attendance.list"),
            contentPadding = PaddingValues(
                start = Space.sm,
                top = Space.xs,
                end = Space.sm,
                bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg,
            ),
            verticalArrangement = Arrangement.spacedBy(Space.md),
        ) {
            item("summary") {
                OverallSummaryCard(bridge.summary)
            }
            if (record.courses.any { it.skippable == null && it.classesNeeded == null }) {
                item("planner-unknown") {
                    Text(
                        "Skip/attend advice isn't shown: MITAOE's attendance threshold and OD counting rule aren't confirmed yet, so the app won't plan against a guessed target. The figures above are ERP's own.",
                        Modifier
                            .fillMaxWidth()
                            .padding(horizontal = Space.xs)
                            .testTag("attendance.planner_unknown"),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
            // Index in the key: ERP can print two rows sharing code,
            // type and component (Shape B has no component at all),
            // and duplicate LazyColumn keys crash the screen.
            itemsIndexed(
                record.courses,
                key = { index, course ->
                    "$index-${course.courseCode}-${course.courseType}-${course.component.orEmpty()}"
                },
            ) { _, course ->
                CourseRow(course)
            }
            item("updated") { UpdatedFooter() }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun CourseRow(course: AttendanceCourseRecord) {
    val openDetail = LocalOpenDetail.current
    // The detail item is the raw ERP course code, no prefix: it is
    // the ATTENDANCE_DETAIL watch key. A blank code has no history
    // to open, so that row is not clickable and shows no chevron.
    val tappable = course.courseCode.isNotBlank()
    SectionCard(
        Modifier
            .fillMaxWidth()
            .testTag("attendance.course.${course.courseCode}"),
        onClick = if (tappable) {
            { openDetail.open(course.courseCode, course.courseName) }
        } else {
            null
        },
        shape = AppTheme.shapes.extraLargeIncreased,
    ) {
        Row(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(Space.md),
            verticalAlignment = Alignment.Top,
        ) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(Space.xs)) {
                Text(
                    course.courseName.ifBlank { course.courseCode },
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.Bold,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                val meta = listOfNotNull(
                    course.courseCode.takeIf { it.isNotBlank() && it != course.courseName },
                    course.courseType.takeIf { it.isNotBlank() },
                    course.component?.takeIf { it.isNotBlank() },
                    course.facultyName?.takeIf { it.isNotBlank() },
                ).joinToString(" · ")
                if (meta.isNotEmpty()) {
                    Text(
                        meta,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            Row(verticalAlignment = Alignment.CenterVertically) {
                // The badge is always the ERP-printed percent; absent
                // reads "–", never the computed figure in its place.
                Text(
                    erpPercentLabel(course.erpPercent?.toDouble()),
                    style = MaterialTheme.typography.headlineSmallEmphasized.nums(fontWeight = FontWeight.W800),
                    color = MaterialTheme.colorScheme.onSurface,
                    maxLines = 1,
                )
                if (tappable) {
                    Icon(
                        Lucide.ChevronRight.autoMirrored(),
                        null,
                        Modifier
                            .padding(start = Space.xs)
                            .size(20.dp)
                            .testTag("attendance.course.${course.courseCode}.chevron"),
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        }
        Text(
            "${course.classesPresent}/${course.classesTotal} present",
            Modifier.padding(top = Space.sm),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        AbsentOdColumns(
            CourseAbsentOdRecord(
                courseCode = course.courseCode,
                courseType = course.courseType,
                absent = course.classesAbsent.coerceAtMost(Int.MAX_VALUE.toUInt()).toInt(),
                od = course.classesOd?.coerceAtMost(Int.MAX_VALUE.toUInt())?.toInt(),
            ),
            Modifier.padding(top = Space.sm),
        )
        if (!course.countsAddUp) {
            Text(
                "ERP's counts for this course don't add up — shown as printed.",
                Modifier.padding(top = Space.sm).testTag("attendance.course.${course.courseCode}.mismatch"),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        plannerLine(course)?.let { line ->
            Text(
                line,
                Modifier.padding(top = Space.sm).testTag("attendance.course.${course.courseCode}.planner"),
                style = MaterialTheme.typography.bodyMedium,
                fontWeight = FontWeight.SemiBold,
            )
        }
    }
}

/**
 * The planner verdict line, only when the record actually carries
 * one. Null verdicts (unmeasured rule) render nothing here — the
 * screen's one planner-unknown note covers them.
 */
internal fun plannerLine(course: AttendanceCourseRecord): String? = when {
    course.classesNeeded != null && course.classesNeeded > 0u ->
        "Attend ${course.classesNeeded} in a row to reach the threshold"
    course.skippable != null && course.skippable > 0u ->
        "Can skip ${course.skippable}"
    course.skippable == 0u && course.classesNeeded == 0u -> "Don't skip"
    else -> null
}
