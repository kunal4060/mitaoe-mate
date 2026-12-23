package mitaoemate.features.attendance

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import mitaoemate.ui.Space

/**
 * The semester label at the top of the attendance screen: a plain
 * label, never a picker. MasterSoft has no app-wide semester choice
 * for the student to make here, and the app cannot fetch an earlier
 * semester, so there is no selector, disabled or otherwise, and no
 * note explaining one. The row renders only when the ERP record
 * itself printed a semester label; with none printed there is no
 * row and no "Current semester" fallback invented for it.
 */

/**
 * The label for [record], or null when the ERP printed no semester.
 * The printed semester rides verbatim when it already says "Sem…",
 * else prefixed, with the printed session after it where captured.
 * A session alone is not a semester label, so it never stands in
 * for one.
 */
internal fun attendanceSemesterLabel(record: AttendanceRecord): String? {
    val semester = record.semester?.trim()?.takeIf { it.isNotEmpty() } ?: return null
    val session = record.session?.trim()?.takeIf { it.isNotEmpty() }
    val name = if (semester.contains("sem", ignoreCase = true)) semester else "Semester $semester"
    return if (session == null) name else "$name · $session"
}

/** The plain semester label row; callers mount it only for a non-null [label]. */
@Composable
internal fun AttendanceSemesterRow(
    label: String,
    modifier: Modifier = Modifier,
) {
    Row(
        modifier.fillMaxWidth().testTag("attendance.semester")
            .semantics(mergeDescendants = true) { contentDescription = "Semester: $label" },
        horizontalArrangement = Arrangement.spacedBy(Space.sm),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            "Semester",
            style = MaterialTheme.typography.titleSmall,
            fontWeight = FontWeight.SemiBold,
        )
        Text(
            label,
            Modifier.weight(1f).testTag("attendance.semester.label"),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.End,
        )
    }
}
