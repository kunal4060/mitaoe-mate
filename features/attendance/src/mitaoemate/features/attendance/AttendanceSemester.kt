package mitaoemate.features.attendance

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.ChevronDown
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.Space

/**
 * Per-page semester choice for Attendance, mirroring where the ERP
 * itself puts it (browser-proven 23 Dec 2026,
 * docs/SEMESTER-SYSTEM-FIX-H-23DEC.md): MasterSoft has no global
 * semester picker — the Attendance Details page carries its own
 * Semester/Session choice, a dropdown showing the current semester
 * (III for that student) with the earlier ones (I, II) offered.
 * Results has its own radios; no other page gets a picker, and
 * nothing here is app-wide state.
 *
 * Why the selector is disabled today: the attendance fetch cannot
 * ask the ERP for another semester yet. The ATTENDANCE page spec's
 * request builder is still `recon_pending`
 * (rust/erp-proto/src/pagespec.rs), so the client falls back to a
 * plain GET of the discovered Attendance Details href — the page
 * as the ERP opens it, current semester only. `Query.term` exists
 * but only keys the cache; the builder ignores it. Fetching with
 * an earlier term would therefore return the current semester's
 * page and cache/show it under the earlier semester's name —
 * mislabelled data, which this app never does. The dropdown's
 * postback shape (form fields, event target, viewstate) is
 * uncaptured, so until that capture lands the honest UI is
 * current-only: the current semester named from the record's own
 * printed labels where the parser captured them, the selector
 * visibly disabled, and the reason stated on screen. No earlier
 * semester is offered, synthesised or guessed — not even the
 * I/II list, which is that one student's ERP options, not every
 * student's.
 */
internal data class AttendanceSemesterChoice(
    /** The semester on screen, named from ERP-printed labels only. */
    val currentLabel: String,
    /** False until the ERP dropdown request is captured and wired. */
    val selectorEnabled: Boolean,
    /** Why only the current semester shows; rendered under the row. */
    val note: String,
)

/**
 * The choice state for [record]. The label is the record's printed
 * semester (verbatim when it already says "Sem…", else prefixed),
 * with the printed session after it where captured; a record with
 * no printed semester (the real parser captures none yet) is
 * "Current semester" — the ERP opens this page on the current
 * semester, and no numeral is invented for it. Demo copy never
 * claims ERP behaviour, and real copy never claims demo limits.
 */
internal fun attendanceSemesterChoice(
    record: AttendanceRecord,
    demo: Boolean,
): AttendanceSemesterChoice {
    val semester = record.semester?.trim()?.takeIf { it.isNotEmpty() }
    val session = record.session?.trim()?.takeIf { it.isNotEmpty() }
    val name = when {
        semester == null -> "Current semester"
        semester.contains("sem", ignoreCase = true) -> semester
        else -> "Semester $semester"
    }
    return AttendanceSemesterChoice(
        currentLabel = if (session == null) name else "$name · $session",
        selectorEnabled = false,
        note = if (demo) {
            "Demo data covers the current semester only; earlier semesters aren't in the demo bundle."
        } else {
            "Only the current semester is shown. Earlier semesters are in the ERP " +
                "Attendance Details dropdown, but the app can't fetch them yet — that " +
                "dropdown's request hasn't been captured, so nothing here is guessed " +
                "or relabelled. Check the ERP for an earlier semester."
        },
    )
}

/**
 * The semester row at the top of the attendance screen: the
 * current semester as a disabled selector chip (the ERP dropdown,
 * mirrored but not yet drivable — see the file doc) with the
 * explanation under it. Local to this screen; picking is
 * impossible, so it can never move any other page's semester.
 */
@Composable
internal fun AttendanceSemesterRow(
    choice: AttendanceSemesterChoice,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier.fillMaxWidth().testTag("attendance.semester"),
        verticalArrangement = Arrangement.spacedBy(Space.xs),
    ) {
        Row(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                "Semester",
                style = MaterialTheme.typography.titleSmall,
                fontWeight = FontWeight.SemiBold,
            )
            FilterChip(
                selected = true,
                enabled = choice.selectorEnabled,
                onClick = {},
                label = { Text(choice.currentLabel) },
                trailingIcon = {
                    Icon(Lucide.ChevronDown, null, Modifier.size(16.dp))
                },
                modifier = Modifier
                    .testTag("attendance.semester.selector")
                    .semantics {
                        contentDescription =
                            "Semester: ${choice.currentLabel}. Selector disabled — " +
                                "earlier semesters can't be fetched in the app yet."
                    },
            )
        }
        Text(
            choice.note,
            Modifier
                .fillMaxWidth()
                .padding(horizontal = Space.xs)
                .testTag("attendance.semester.note"),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}
