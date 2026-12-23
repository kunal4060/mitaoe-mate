package mitaoemate.features.attendance

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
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
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.composables.icons.lucide.ChevronRight
import com.composables.icons.lucide.ClipboardList
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.AppTheme
import mitaoemate.ui.EmptyView
import mitaoemate.ui.KindChip
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.LocalOpenDetail
import mitaoemate.ui.RollingText
import mitaoemate.ui.SectionCard
import mitaoemate.ui.Space
import mitaoemate.ui.StatusChip
import mitaoemate.ui.ThemeBadge
import mitaoemate.ui.UpdatedFooter
import mitaoemate.ui.autoMirrored
import mitaoemate.ui.neutralTone
import mitaoemate.ui.nums
import mitaoemate.ui.system.BadgeRole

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
 * verdict does arrive it renders as-is. The Vitap cookie badge
 * and progress line therefore carry no standing colour, shape
 * change or threshold tick either: accent for a printed percent,
 * neutral circle when ERP printed none — colouring against an
 * unconfirmed line would be the same guessed verdict in paint.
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
    // The badge figure is always the ERP-printed percent; absent
    // (or drifted out of range) reads "–", never the computed
    // figure in its place.
    val percent = course.erpPercent?.toDouble()?.takeIf { it.isFinite() && it in 0.0..100.0 }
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
            PercentBadge(course.courseCode, percent)
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(Space.xs)) {
                Row(verticalAlignment = Alignment.Top) {
                    Text(
                        course.courseName.ifBlank { course.courseCode },
                        Modifier.weight(1f),
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                    if (tappable) {
                        Icon(
                            Lucide.ChevronRight.autoMirrored(),
                            null,
                            Modifier
                                .padding(start = Space.xs, top = 2.dp)
                                .size(20.dp)
                                .testTag("attendance.course.${course.courseCode}.chevron"),
                            tint = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
                KindAndMetaRow(course)
                AttendanceLine(percent)
                CountsRow(course)
            }
        }
        if (!course.countsAddUp) {
            Text(
                "ERP's counts for this course don't add up — shown as printed.",
                Modifier.padding(top = Space.sm).testTag("attendance.course.${course.courseCode}.mismatch"),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        plannerLine(course)?.let { line ->
            StatusChip(
                line,
                AppTheme.tones.accentTone,
                Modifier.padding(top = Space.sm).testTag("attendance.course.${course.courseCode}.planner"),
            )
        }
    }
}

/**
 * The Vitap signature (DESIGN-AUDIT §4.1): a 62dp cookie badge
 * (BadgeRole.Status) holding the ERP percent, tone.subtle fill
 * with tone.onSubtle ink, titleLargeEmphasized W800 at 19sp —
 * 16sp once the label passes 3 chars, as Vitap does for "100%".
 * ERP prints two decimals where Vitap prints integers, so a
 * 7-char label ("100.00%") steps down once more to stay inside
 * the cookie instead of spilling over its edge. No standing
 * variant or success/warning/danger tone: MITAOE's threshold is
 * unconfirmed, so a printed percent is accent Cookie9 (variant
 * 0) and an unprinted one the neutral Circle (variant 3) — the
 * NoClasses silhouette, saying "no figure", not "below the line".
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun PercentBadge(courseCode: String, percent: Double?) {
    val tone = if (percent == null) neutralTone else AppTheme.tones.accentTone
    val label = erpPercentLabel(percent)
    ThemeBadge(
        role = BadgeRole.Status,
        fill = tone.subtle,
        modifier = Modifier.size(62.dp).testTag("attendance.course.$courseCode.badge"),
        variant = if (percent == null) 3 else 0,
    ) {
        RollingText(
            label,
            style = MaterialTheme.typography.titleLargeEmphasized.nums(
                fontSize = when {
                    label.length <= 3 -> 19.sp
                    label.length <= 6 -> 16.sp
                    else -> 13.sp
                },
                fontWeight = FontWeight.W800,
                letterSpacing = (-0.5).sp,
            ),
            color = tone.onSubtle,
        )
    }
}

/**
 * KindChip + code, as on the Vitap card. The chip is only the
 * Theory/Lab pair KindChip can say; any other ERP course type
 * rides verbatim on a neutral chip rather than being renamed
 * "Theory". Component and faculty follow the code where ERP
 * printed them, one ellipsised line as before.
 */
@Composable
private fun KindAndMetaRow(course: AttendanceCourseRecord) {
    val type = course.courseType.trim()
    val meta = listOfNotNull(
        course.courseCode.takeIf { it.isNotBlank() && it != course.courseName },
        course.component?.takeIf { it.isNotBlank() },
        course.facultyName?.takeIf { it.isNotBlank() },
    ).joinToString(" · ")
    if (type.isEmpty() && meta.isEmpty()) return
    Row(
        horizontalArrangement = Arrangement.spacedBy(Space.sm),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        when {
            type.contains("lab", ignoreCase = true) -> KindChip(lab = true)
            type.contains("theory", ignoreCase = true) -> KindChip(lab = false)
            type.isNotEmpty() -> StatusChip(type, neutralTone)
        }
        if (meta.isNotEmpty()) {
            Text(
                meta,
                Modifier.weight(1f),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

/**
 * The attendance progress line under the title: the ERP percent
 * as a filled track in the badge's accent, empty when ERP
 * printed no percent. No threshold tick — Vitap's 75% tick
 * marks a confirmed rule, and MITAOE's is not confirmed yet.
 * Decorative next to the badge figure, so it carries no
 * semantics of its own (an unprinted percent must not read
 * back as 0% progress).
 */
@Composable
private fun AttendanceLine(percent: Double?) {
    AppTheme.design.controls.ProgressTrack(
        progress = percent?.let { (it / 100.0).toFloat() } ?: 0f,
        color = AppTheme.tones.accentTone.base,
        modifier = Modifier
            .fillMaxWidth()
            .padding(top = 2.dp)
            .clearAndSetSemantics { },
        height = 8.dp,
        trackColor = MaterialTheme.colorScheme.surfaceContainerHighest,
        haloColor = AppTheme.colors.card,
    )
}

/**
 * Attended/held and Absent/OD on one compact line, figures
 * exactly as ERP printed them — Absent is ERP's column, never
 * total − present, and an unprinted OD stays "–", never 0.
 * FlowRow so a large font scale wraps the Absent/OD half to a
 * second line instead of ellipsising a figure away. The
 * Absent/OD half keeps the old columns' testTag and TalkBack
 * line (the dash said out loud as unprinted).
 */
@Composable
private fun CountsRow(course: AttendanceCourseRecord) {
    val absentOd = CourseAbsentOdRecord(
        courseCode = course.courseCode,
        courseType = course.courseType,
        absent = course.classesAbsent.coerceAtMost(Int.MAX_VALUE.toUInt()).toInt(),
        od = course.classesOd?.coerceAtMost(Int.MAX_VALUE.toUInt())?.toInt(),
    )
    FlowRow(
        Modifier.fillMaxWidth().padding(top = 2.dp),
        horizontalArrangement = Arrangement.spacedBy(Space.sm),
        verticalArrangement = Arrangement.spacedBy(2.dp),
        itemVerticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            "${course.classesPresent}/${course.classesTotal} present",
            style = MaterialTheme.typography.bodySmall.nums(),
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            maxLines = 1,
        )
        Text(
            absentOdCells(absentOd).joinToString(" · ") { "${it.label} ${it.value}" },
            Modifier
                .testTag("attendance.course.absent_od")
                .clearAndSetSemantics { contentDescription = absentOdDescription(absentOd) },
            style = MaterialTheme.typography.bodySmall.nums(fontWeight = FontWeight.SemiBold),
            color = MaterialTheme.colorScheme.onSurface,
            maxLines = 1,
        )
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
