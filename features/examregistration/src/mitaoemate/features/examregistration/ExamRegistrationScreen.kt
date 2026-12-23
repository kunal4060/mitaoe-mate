package mitaoemate.features.examregistration

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.SquareCheckBig
import mitaoemate.ui.AppTheme
import mitaoemate.ui.EmptyView
import mitaoemate.ui.GroupItem
import mitaoemate.ui.ListGroup
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.Space
import mitaoemate.ui.StatusChip

/**
 * Exam registration, the bridge record rendered as printed
 * ([ExamRegistrationRecord]): the EXAM REGISTRATION grid rows in ERP
 * order, semester/session and the bridge's registered count from
 * the record, each row's status verbatim and unclassified (the same
 * neutral chip whatever the ERP printed — only the bridge's count
 * treats `REGISTERED` specially), and unmapped columns verbatim in
 * `extra`. Absent fields stay absent: nothing is invented here.
 * [data] comes from ExamRegistrationPage: the bridge record over
 * the page watch for a real account, the labelled demo bundle only
 * on the explicit demo account. Read-only: no button registers,
 * submits, pays or opens a form — that stays on the ERP itself.
 */
@Composable
internal fun ExamRegistrationScreen(data: ExamRegistrationRecord, isDemo: Boolean) {
    Column(Modifier.fillMaxSize()) {
        if (isDemo) {
            DemoDataLabel(
                Modifier.padding(
                    start = Space.lg,
                    end = Space.lg,
                    top = Space.xs,
                    bottom = Space.xs,
                ),
            )
        }
        if (data.rows.isEmpty()) {
            EmptyView(
                Lucide.SquareCheckBig,
                "No exam registration yet",
                Modifier.testTag("exam-registration.empty"),
                message = if (isDemo) {
                    "This is the demo account — fictional registration rows would appear here."
                } else {
                    "Your exam registration from ERP will appear here once it is printed."
                },
            )
            return@Column
        }
        LazyColumn(
            Modifier.fillMaxSize().testTag("exam-registration.list"),
            contentPadding = PaddingValues(
                bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg,
            ),
        ) {
            item("exam-registration.summary") {
                val parts = buildList {
                    data.semester?.clean()?.takeIf { it.isNotEmpty() }?.let(::add)
                    data.session?.clean()?.takeIf { it.isNotEmpty() }?.let(::add)
                    add("${data.registeredCount} registered")
                }
                ListGroup(title = null) {
                    GroupItem(
                        title = "Exam registration",
                        tag = "exam-registration.summary",
                        icon = Lucide.SquareCheckBig,
                        supporting = parts.joinToString(" · "),
                    )
                }
            }
            item("exam-registration.rows") {
                ListGroup(
                    title = "Courses",
                    footer = if (isDemo) {
                        "Fictional demo rows — not printed in ERP."
                    } else {
                        "Course, semester and status as printed in ERP."
                    },
                ) {
                    data.rows.forEachIndexed { index, row ->
                        GroupItem(
                            title = examRegistrationTitle(row),
                            // Index included: two rows can share a
                            // course (regular + backlog semesters),
                            // and duplicate test tags make the rows
                            // indistinguishable.
                            tag = "exam-registration.row.$index",
                            icon = Lucide.SquareCheckBig,
                            supporting = examRegistrationSupporting(row, data.semester),
                            trailing = {
                                val status = row.status?.clean()?.takeIf { it.isNotEmpty() }
                                if (status != null) {
                                    StatusChip(
                                        label = status,
                                        tone = AppTheme.tones.accentTone,
                                        modifier = Modifier.padding(start = Space.sm),
                                    )
                                }
                            },
                        )
                    }
                }
            }
        }
    }
}

/** Printed text with padding/whitespace runs removed; nothing else changes. */
private fun String.clean(): String = trim().replace(Regex("\\s+"), " ")

/** Course name as printed, else its code, else a plain label — never blank. */
internal fun examRegistrationTitle(row: ExamRegistrationRowRecord): String =
    row.courseName?.clean()?.takeIf { it.isNotEmpty() }
        ?: row.courseCode?.clean()?.takeIf { it.isNotEmpty() }
        ?: "Exam registration row"

/**
 * The line under a row: code (unless it already is the title), the
 * row's own semester when it differs from the record's, then the
 * verbatim extra columns. The status is not repeated here — it is
 * the trailing chip, verbatim. Blank label/value extras are
 * dropped, never rendered as empty claims.
 */
internal fun examRegistrationSupporting(
    row: ExamRegistrationRowRecord,
    recordSemester: String?,
): String? {
    val title = examRegistrationTitle(row)
    val parts = buildList {
        row.courseCode?.clean()?.takeIf { it.isNotEmpty() && it != title }?.let(::add)
        val semester = row.semester?.clean()?.takeIf { it.isNotEmpty() }
        if (semester != null && !semester.equals(recordSemester?.clean(), ignoreCase = true)) {
            add(semester)
        }
        row.extra.forEach { field ->
            val label = field.label.clean()
            val value = field.value.clean()
            if (label.isNotEmpty() && value.isNotEmpty()) add("$label: $value")
        }
    }
    return parts.joinToString(" · ").takeIf { it.isNotEmpty() }
}
