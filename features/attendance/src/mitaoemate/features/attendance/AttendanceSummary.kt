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
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import mitaoemate.ui.AppTheme
import mitaoemate.ui.SectionCard
import mitaoemate.ui.Space
import mitaoemate.ui.connected
import mitaoemate.ui.nums

/**
 * Overall summary + per-course Absent/OD columns: Kotlin-side seam
 * over the ERP bridge record, mirroring the Fees/Notices mirror
 * pattern (`FeesModel.kt`) until the FFI increment lands.
 *
 * Exact FFI gap (22 Dec 2026): the bridge record exists in Rust —
 * `ErpAttendance` / `ErpAttendanceCourse` in
 * `rust/vmate-core/src/erp_bridge.rs`, carrying the ERP summary
 * boxes verbatim (`summary_total` / `summary_present` /
 * `summary_absent` / `summary_od` / `summary_percent`,
 * `summary_matches_courses`) and per-course `classes_absent` /
 * `classes_od: Option<u32>` — but it stops there. Unlike
 * `ErpFees` / `ErpNotices` it has not moved to
 * `rust/vmate-domain/src/erp_pages.rs`, has no
 * `#[cfg_attr(feature = "ffi", boltffi::data)]`, no
 * `PageId` / `PageContent` variant, no watch row, and therefore no
 * generated Kotlin type. What Kotlin has today is the legacy
 * record: `mitaoemate.core.Attendance` (`semesterId`, `updatedAt`,
 * `courses`) and `AttendanceCourse` (`attended`, `total`,
 * `reportedPercent`, standing fields — no absent, no OD, and no
 * summary anywhere on the page record).
 *
 * So [AttendanceBridgeSeam.record] is null and nothing below
 * renders: no summary card, no Absent/OD columns, and above all
 * no invented numbers. In particular absent is never derived as
 * total − attended (that is not ERP's Absent column when OD
 * exists; see the hero stats in CourseDetail.kt), the overall
 * summary is never the sum of the course rows (ERP's summary
 * boxes can legitimately differ — partial table, double-counted
 * OD — and [AttendanceSummaryRecord.matchesCourses] only flags
 * that), and an unprinted per-course OD stays unknown, rendered
 * "–", never 0: Shape A of the ERP attendance table prints no
 * per-subject OD column at all (summary OD is never distributed
 * across subjects), while Shape B prints `Total OD` per subject,
 * where a printed 0 is a real zero and reads "0".
 *
 * When the FFI increment lands (record moved to vmate-domain,
 * boltffi data, PageId/PageContent variant, watch row reading
 * bridge cache envelopes, bindings regen), only the seam's source
 * changes: the generated record feeds [AttendanceBridgeRecord]
 * through a 1:1 field copy and this mirror goes, exactly as
 * `FeesRecord` is scheduled to.
 */

/**
 * ERP's summary boxes above the attendance table, verbatim
 * (`ErpAttendance.summary_*`): never the sum of the course rows.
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
 * (`ErpAttendanceCourse.classes_absent` / `classes_od`). [od] is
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

/**
 * The one data source for the summary and the Absent/OD columns.
 * Null until the FFI increment described above lands — the screen
 * renders neither surface rather than deriving figures the legacy
 * record does not carry.
 */
internal object AttendanceBridgeSeam {
    val record: AttendanceBridgeRecord? = null
}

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
 * The bridge row for one legacy course, or null when there is no
 * record yet, no row for the code, or the match is ambiguous.
 * Matching is by course code (trimmed, case-insensitive — the two
 * records spell the same ERP code) narrowed by the printed
 * Theory/Lab label, so a theory and a lab sharing a code each get
 * their own row. A row whose type label is neither Theory nor Lab
 * (ERP's verbatim other label) can only match on code alone, and
 * only when it is the sole candidate: guessing between two rows
 * would put one subject's absences on another subject's card.
 */
internal fun absentOdFor(
    code: String,
    isLab: Boolean,
    record: AttendanceBridgeRecord?,
): CourseAbsentOdRecord? {
    val wanted = code.trim().uppercase()
    if (wanted.isEmpty() || record == null) return null
    val candidates = record.courses.filter { row ->
        row.courseCode.trim().uppercase() == wanted && when (row.courseType.trim().lowercase()) {
            "theory" -> !isLab
            // Same label vocabulary as erp-proto's CourseType::parse.
            "lab", "laboratory", "practical" -> isLab
            else -> true
        }
    }
    return candidates.singleOrNull()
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
        modifier.fillMaxWidth().testTag("attendance.summary"),
        title = "Overall attendance",
        action = {
            Text(
                summary.percentLabel(),
                style = MaterialTheme.typography.headlineSmallEmphasized.nums(fontWeight = FontWeight.W800),
                color = MaterialTheme.colorScheme.onSurface,
                maxLines = 1,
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
 * row; OD unknown reads "–", never 0. Rendered only when the
 * seam matched a row for the course.
 */
@Composable
internal fun AbsentOdColumns(row: CourseAbsentOdRecord, modifier: Modifier = Modifier) {
    StatCells(absentOdCells(row), modifier.testTag("attendance.course.absent_od"))
}

/** Connected stat boxes, as the course-detail hero lays its counts out. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun StatCells(cells: List<SummaryCell>, modifier: Modifier = Modifier) {
    val outer = AppTheme.shapes.cornerRadius(16.dp)
    val inner = AppTheme.shapes.cornerRadius(6.dp)
    Row(modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(2.dp)) {
        cells.forEachIndexed { i, cell ->
            Column(
                Modifier.weight(1f)
                    .background(MaterialTheme.colorScheme.surfaceContainerHigh, connected(i, cells.size, outer, inner))
                    .padding(horizontal = Space.md, vertical = 10.dp),
            ) {
                Text(
                    cell.value,
                    style = MaterialTheme.typography.titleLargeEmphasized.nums(fontSize = 20.sp, fontWeight = FontWeight.W800),
                    color = MaterialTheme.colorScheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    cell.label,
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}
