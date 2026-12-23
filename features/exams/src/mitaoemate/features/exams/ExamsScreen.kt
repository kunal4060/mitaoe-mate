package mitaoemate.features.exams

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import com.composables.icons.lucide.CalendarX
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.AppTheme
import mitaoemate.ui.EmptyView
import mitaoemate.ui.GroupItem
import mitaoemate.ui.ListGroup
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.Space
import mitaoemate.ui.StatusChip

/**
 * Exam Time Table, the bridge record rendered as printed
 * (`ErpExamSchedule` via [ExamsRecord]): sittings in the bridge's
 * date→start order, grouped by their printed date, regular/backlog
 * counts rendered from the record, never recomputed. No venue or
 * seat is shown — the record carries none (seats live on the Admit
 * Card page) and none is invented here. [data] comes from
 * ExamsPage: the bridge record over the page watch for a real
 * account, the labelled demo bundle only on the explicit demo
 * account. The improvement-exam entry stays disabled: demo
 * unconditionally, and no FFI gateway is wired yet
 * (ImprovementExamSeam.kt).
 */
@Composable
internal fun ExamsScreen(data: ExamsRecord, isDemo: Boolean) {
    Column(Modifier.fillMaxSize()) {
        if (isDemo) {
            DemoDataLabel(
                Modifier.padding(start = Space.lg, end = Space.lg, top = Space.sm, bottom = Space.xs),
            )
        }
        // The same identity-first verdict that chose the bundle
        // (examsDataSource, via isDemo — account username and the
        // shell's LocalUser together): DEMO2026 is demo-disabled
        // even before its standing flips, and a real identity in
        // either slice on a stale Demo standing is not
        // demo-disabled. Re-judging the account here broke that.
        ImprovementExamEntry(
            demo = isDemo,
            gateway = null,
            onOpen = {},
        )
        if (data.exams.isEmpty()) {
            EmptyView(
                Lucide.CalendarX,
                "No exam schedule yet",
                Modifier.testTag("exams.empty"),
                message = "Your exam time table will appear here once ERP publishes it.",
            )
            return@Column
        }
        // Group on the cleaned printed date: the same sitting date
        // padded two ways in a cache envelope is one day, not two
        // headings. The date text itself is never reformatted — the
        // ERP's printed date (ISO or raw) is what the student checks
        // against the portal, so no timezone or locale conversion
        // may shift it here.
        val byDate = data.exams.groupBy { it.date.clean() }
        LazyColumn(
            Modifier.fillMaxSize().testTag("exams.list"),
            contentPadding = PaddingValues(
                bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg,
            ),
        ) {
            item("exams.summary") {
                val parts = buildList {
                    data.semester?.clean()?.takeIf { it.isNotEmpty() }?.let(::add)
                    add("${data.regularCount} regular")
                    if (data.backlogCount > 0u) add("${data.backlogCount} backlog")
                }
                ListGroup(title = null, modifier = Modifier.animateItem()) {
                    GroupItem(
                        title = "Exam time table",
                        tag = "exams.summary",
                        supporting = parts.joinToString(" · "),
                    )
                }
            }
            items(byDate.entries.toList(), key = { it.key }) { (date, sittings) ->
                ListGroup(title = date, modifier = Modifier.animateItem()) {
                    sittings.forEachIndexed { index, exam ->
                        GroupItem(
                            title = examTitle(exam),
                            tag = "exams.paper.$date.$index.${exam.courseCode.clean()}",
                            supporting = examSupporting(exam, data.semester),
                            trailing = {
                                StatusChip(
                                    label = exam.registrationKind.clean(),
                                    tone = if (exam.isBacklog) {
                                        AppTheme.tones.warning
                                    } else {
                                        AppTheme.tones.accentTone
                                    },
                                    modifier = Modifier.padding(start = Space.sm),
                                )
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
internal fun examTitle(exam: ExamRecord): String =
    exam.courseName?.clean()?.takeIf { it.isNotEmpty() }
        ?: exam.courseCode.clean().ifEmpty { "Exam" }

/**
 * The line under a sitting: code (unless it already is the title),
 * the slot, and the sitting's own semester when it differs from the
 * record's. The per-row semester matters on real data: the ERP
 * widget prints Semester per row and the bridge record's semester
 * stays null, so dropping the row value hid which semester a
 * backlog/other-semester sitting belongs to.
 *
 * The slot is the ERP's printed label verbatim whenever one exists
 * (named slots like "Slot 2" and AM/PM ranges included — the label
 * is the exact text, minutes are only derived from some shapes).
 * Only a blank label falls back to the derived start/end minutes,
 * formatted 24-hour; corrupt minutes (past the day, end before
 * start) yield no time rather than an invented one.
 */
internal fun examSupporting(exam: ExamRecord, recordSemester: String?): String? {
    val title = examTitle(exam)
    val parts = buildList {
        exam.courseCode.clean().takeIf { it.isNotEmpty() && it != title }?.let(::add)
        examSlotText(exam)?.let(::add)
        val semester = exam.semester?.clean()?.takeIf { it.isNotEmpty() }
        if (semester != null && !semester.equals(recordSemester?.clean(), ignoreCase = true)) {
            add(semester)
        }
    }
    return parts.joinToString(" · ").takeIf { it.isNotEmpty() }
}

/** Printed slot label, else the derived minutes, else nothing. See [examSupporting]. */
internal fun examSlotText(exam: ExamRecord): String? {
    exam.slotLabel.clean().takeIf { it.isNotEmpty() }?.let { return it }
    val start = exam.startMin?.toInt()?.takeIf { it < 1440 }
    val end = exam.endMin?.toInt()?.takeIf { it <= 1440 }
        ?.takeIf { start == null || it >= start }
    return when {
        start != null && end != null && end > start ->
            "${minutesText(start)} - ${minutesText(end)}"
        // A lone end would read as the start time; show nothing
        // rather than a time the student could arrive by.
        start != null -> minutesText(start)
        else -> null
    }
}

private fun minutesText(minutes: Int): String =
    "${(minutes / 60).toString().padStart(2, '0')}:${(minutes % 60).toString().padStart(2, '0')}"
