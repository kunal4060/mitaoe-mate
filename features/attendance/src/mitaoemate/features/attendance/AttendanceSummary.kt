package mitaoemate.features.attendance

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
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
import kotlin.math.roundToInt
import mitaoemate.ui.AppTheme
import mitaoemate.ui.RollingText
import mitaoemate.ui.SectionCard
import mitaoemate.ui.Space
import mitaoemate.ui.connected
import mitaoemate.ui.flashOnChange
import mitaoemate.ui.nums

/**
 * Overall summary + per-course Absent/OD columns over the ERP
 * bridge record (`ErpAttendance`, fed by `AttendancePage.kt`):
 * ERP's summary boxes verbatim — never the sum of the course rows
 * (they can legitimately differ: partial table, double-counted
 * OD; [AttendanceSummaryRecord.matchesCourses] only flags that) —
 * and per-course Absent/OD exactly as printed. Absent is never
 * derived as total − present (that is not ERP's Absent column
 * when OD exists), and an unprinted per-course OD stays unknown,
 * rendered "–", never 0: Shape A of the ERP attendance table
 * prints no per-subject OD column at all (summary OD is never
 * distributed across subjects), while Shape B prints `Total OD`
 * per subject, where a printed 0 is a real zero and reads "0".
 */

/**
 * ERP's summary boxes above the attendance table, verbatim
 * (`ErpAttendance.summary*`): never the sum of the course rows.
 * [percent] is the overall percent exactly as ERP printed it, at
 * ERP precision; null when ERP printed none, with no computed
 * fallback in its place. [matchesCourses] is the bridge's
 * consistency flag: false warns, never blanks the screen.
 */
internal data class AttendanceSummaryRecord(
    val total: Int,
    val present: Int,
    val absent: Int,
    val od: Int,
    val percent: Double?,
    val matchesCourses: Boolean,
)

/**
 * One course row's Absent/OD columns as ERP printed them
 * (`ErpAttendanceCourse.classesAbsent` / `classesOd`). [od] is
 * null when the table shape prints no per-subject OD (Shape A):
 * unknown, rendered "–", never 0 and never split out of the
 * summary OD. [courseType] is ERP's verbatim Theory/Lab label,
 * kept so a theory and a lab row sharing one course code are
 * never confused for each other.
 */
internal data class CourseAbsentOdRecord(
    val courseCode: String,
    val courseType: String,
    val absent: Int,
    val od: Int?,
)

/** The bridge record as this screen consumes it: summary + rows. */
internal data class AttendanceBridgeRecord(
    val summary: AttendanceSummaryRecord,
    val courses: List<CourseAbsentOdRecord>,
)

/** One labelled figure in the summary card / Absent-OD columns. */
internal data class SummaryCell(val label: String, val value: String)

// ERP counts are u32 in the bridge record; a negative here is
// drift, read as none like every other count on this screen,
// never "-3 absent".
private fun countLabel(count: Int): String = count.coerceAtLeast(0).toString()

/**
 * The summary boxes in ERP's own column order (Total Classes /
 * Present / Absent / OD), values verbatim from the record — the
 * course rows are not summed, here or anywhere.
 */
internal fun overallSummaryCells(summary: AttendanceSummaryRecord): List<SummaryCell> = listOf(
    SummaryCell("Total", countLabel(summary.total)),
    SummaryCell("Present", countLabel(summary.present)),
    SummaryCell("Absent", countLabel(summary.absent)),
    SummaryCell("OD", countLabel(summary.od)),
)

/**
 * Overall percent at ERP precision ("89.23%"), or "–" when ERP
 * printed none: no computed figure takes its place.
 */
internal fun AttendanceSummaryRecord.percentLabel(): String = erpPercentLabel(percent)

/**
 * A course row's Absent/OD columns. Absent is ERP's printed
 * column, never total − attended; OD unknown (Shape A) is "–",
 * never "0" — a printed zero still reads "0".
 */
internal fun absentOdCells(row: CourseAbsentOdRecord): List<SummaryCell> = listOf(
    SummaryCell("Absent", countLabel(row.absent)),
    SummaryCell("OD", row.od?.let { countLabel(it) } ?: "–"),
)

/** TalkBack line for the columns, dash said out loud as unprinted. */
internal fun absentOdDescription(row: CourseAbsentOdRecord): String =
    "${countLabel(row.absent)} absent, " +
        (row.od?.let { "${countLabel(it)} on duty" } ?: "OD not printed")

/**
 * Shown only when the bridge flags summary ≠ course rows: the
 * summary still renders exactly as ERP printed it, the difference
 * is stated, and neither figure is "fixed" into the other.
 */
internal fun summaryMismatchNote(summary: AttendanceSummaryRecord): String? =
    if (summary.matchesCourses) {
        null
    } else {
        "ERP's summary doesn't match the course rows below — both are shown as printed."
    }

/**
 * ERP's overall summary boxes above the course list, verbatim:
 * overall percent at ERP precision, then Total / Present /
 * Absent / OD. Rendered only when the seam carries a record.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun OverallSummaryCard(summary: AttendanceSummaryRecord, modifier: Modifier = Modifier) {
    SectionCard(
        modifier
            .fillMaxWidth()
            // Same change glow as the course cards when ERP's summary
            // boxes move on a refresh.
            .flashOnChange(summary, AppTheme.shapes.extraLargeIncreased, AppTheme.tones.accentTone.base)
            .testTag("attendance.summary"),
        title = "Overall attendance",
        action = {
            // Percent at the cookie-badge size (titleLargeEmphasized,
            // 19sp W800 — DESIGN-AUDIT §4.1), one step over the card's
            // 18sp titleMediumEmphasized title, not headline scale.
            // RollingText, as the badge figure rolls.
            RollingText(
                summary.percentLabel(),
                style = MaterialTheme.typography.titleLargeEmphasized
                    .nums(fontSize = 19.sp, fontWeight = FontWeight.W800),
                color = MaterialTheme.colorScheme.onSurface,
            )
        },
        shape = AppTheme.shapes.extraLargeIncreased,
    ) {
        StatCells(overallSummaryCells(summary), Modifier.testTag("attendance.summary.cells"))
        summaryMismatchNote(summary)?.let { note ->
            Text(
                note,
                Modifier.padding(top = Space.sm).testTag("attendance.summary.mismatch"),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

/**
 * A course card's Absent/OD columns, verbatim from the bridge
 * row; OD unknown reads "–", never 0. Secondary figures on a
 * course card, so single-line inline cells (label left, value
 * right) at body/title-small scale — not the summary's stacked
 * stat tiles repeated on every course.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun AbsentOdColumns(row: CourseAbsentOdRecord, modifier: Modifier = Modifier) {
    val cells = absentOdCells(row)
    val outer = AppTheme.shapes.cornerRadius(12.dp)
    val inner = AppTheme.shapes.cornerRadius(6.dp)
    Row(
        modifier
            .fillMaxWidth()
            .testTag("attendance.course.absent_od")
            // TalkBack hears the dash said out loud ("OD not printed"),
            // not a bare "–" between two numbers.
            .clearAndSetSemantics { contentDescription = absentOdDescription(row) },
        horizontalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        cells.forEachIndexed { i, cell ->
            Row(
                Modifier.weight(1f)
                    .background(
                        MaterialTheme.colorScheme.surfaceContainerHigh,
                        connected(i, cells.size, outer, inner),
                    )
                    .padding(horizontal = Space.sm, vertical = Space.xs),
                horizontalArrangement = Arrangement.spacedBy(Space.xs),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    cell.label,
                    Modifier.weight(1f),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    cell.value,
                    style = MaterialTheme.typography.titleSmallEmphasized.nums(),
                    color = MaterialTheme.colorScheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

/**
 * Connected stat boxes, as the course-detail hero lays its counts
 * out: hairline 2dp gap, outer corners large, inner small
 * (DESIGN-AUDIT §4.2), at compact Vitap density — Space.sm cell
 * padding, value at the 19sp cookie-badge size (§4.1) over a
 * bodySmall label, inside the card's Space.lg padding (§2.4).
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun StatCells(cells: List<SummaryCell>, modifier: Modifier = Modifier) {
    val outer = AppTheme.shapes.cornerRadius(16.dp)
    val inner = AppTheme.shapes.cornerRadius(6.dp)
    Row(modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(2.dp)) {
        cells.forEachIndexed { i, cell ->
            Column(
                Modifier.weight(1f)
                    .background(MaterialTheme.colorScheme.surfaceContainerHigh, connected(i, cells.size, outer, inner))
                    .padding(horizontal = Space.sm, vertical = Space.sm),
            ) {
                RollingText(
                    cell.value,
                    style = MaterialTheme.typography.titleLargeEmphasized
                        .nums(fontSize = 19.sp, fontWeight = FontWeight.W800),
                    color = MaterialTheme.colorScheme.onSurface,
                )
                Text(
                    cell.label,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

/**
 * An ERP-printed percent at ERP precision ("89.23%"), or "–" when
 * ERP printed none: no computed figure takes its place, and
 * trailing zeros the ERP did not print are not invented either
 * (85.0 reads "85%"). A non-finite or out-of-range percent
 * (drifted data — the parser already rejects both) reads as no
 * figure, not "NaN%" and never clamped into an invented 0%/100%
 * the ERP did not print.
 */
internal fun erpPercentLabel(reported: Double?): String {
    val value = reported?.takeIf { it.isFinite() && it in 0.0..100.0 } ?: return "–"
    val hundredths = (value * 100).roundToInt()
    val whole = hundredths / 100
    val fraction = hundredths % 100
    return when {
        fraction == 0 -> "$whole%"
        fraction % 10 == 0 -> "$whole.${fraction / 10}%"
        else -> "$whole.${fraction.toString().padStart(2, '0')}%"
    }
}
