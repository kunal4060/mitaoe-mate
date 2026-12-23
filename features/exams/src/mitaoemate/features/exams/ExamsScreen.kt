package mitaoemate.features.exams

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import com.composables.icons.lucide.CalendarX
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.EmptyView
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.Space
import mitaoemate.ui.nums

/**
 * Exam Time Table, the bridge record rendered as printed
 * (`ErpExamSchedule` via [ExamsRecord]) on Vitap Mate's exam
 * timeline geometry: [Space.sm] side insets, [Space.xs] top,
 * [Space.sm] between lines, a [DayHeader] per printed date and a
 * standalone [ExamCard] per sitting. Sittings keep the bridge's
 * date→start order and its regular/backlog counts, never
 * recomputed. No venue or seat is shown — the record carries
 * none (seats live on the Admit Card page) and none is invented
 * here; the clock is never read either, so nothing is marked
 * next, done or "in N days" off anything but the printed record.
 * [data] comes from ExamsPage: the bridge record over the page
 * watch for a real account, the labelled demo bundle only on the
 * explicit demo account. The improvement-exam entry stays
 * disabled: demo unconditionally, and no FFI gateway is wired yet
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
        // headings. The date text itself is never reformatted beyond
        // DayHeader's calendar-exact ISO rendering — a raw printed
        // date stays verbatim, so no timezone or locale conversion
        // may shift what the student checks against the portal.
        val lines = buildList<ExamLine> {
            data.exams.groupBy { it.date.clean() }.forEach { (date, sittings) ->
                add(ExamLine.Header(date, sittings.size))
                sittings.forEachIndexed { index, exam -> add(ExamLine.Paper(date, index, exam)) }
            }
        }
        LazyColumn(
            Modifier.fillMaxSize().testTag("exams.list"),
            contentPadding = PaddingValues(
                start = Space.sm,
                top = Space.xs,
                end = Space.sm,
                bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg,
            ),
        ) {
            // Vitap's progress line geometry (labelLarge tabular,
            // muted, lg inset, sm below) carrying the record's own
            // semester and counts; its Pips/"written" half reads
            // the clock and is not carried over.
            item("exams.summary") {
                val parts = buildList {
                    data.semester?.clean()?.takeIf { it.isNotEmpty() }?.let(::add)
                    add("${data.regularCount} regular")
                    if (data.backlogCount > 0u) add("${data.backlogCount} backlog")
                }
                Text(
                    parts.joinToString(" · "),
                    Modifier.animateItem()
                        .padding(start = Space.sm, end = Space.sm, bottom = Space.sm)
                        .testTag("exams.summary"),
                    style = MaterialTheme.typography.labelLarge.nums(),
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            itemsIndexed(lines, key = { _, line -> line.key }) { _, line ->
                // The summary line always precedes the timeline, so
                // every line takes Vitap's non-first top gap.
                val item = Modifier.animateItem().padding(top = Space.sm)
                when (line) {
                    is ExamLine.Header -> DayHeader(line.date, line.count, item)
                    is ExamLine.Paper -> ExamCard(
                        exam = line.exam,
                        recordSemester = data.semester,
                        modifier = item.testTag(
                            "exams.paper.${line.date}.${line.index}.${line.exam.courseCode.clean()}",
                        ),
                    )
                }
            }
        }
    }
}

/** One timeline line: a printed-date heading or one sitting under it. */
private sealed interface ExamLine {
    val key: String

    data class Header(val date: String, val count: Int) : ExamLine {
        override val key = "day.$date"
    }

    data class Paper(val date: String, val index: Int, val exam: ExamRecord) : ExamLine {
        override val key = "paper.$date.$index.${exam.courseCode.clean()}"
    }
}

/** Printed text with padding/whitespace runs removed; nothing else changes. */
internal fun String.clean(): String = trim().replace(Regex("\\s+"), " ")

/** Course name as printed, else its code, else a plain label — never blank. */
internal fun examTitle(exam: ExamRecord): String =
    exam.courseName?.clean()?.takeIf { it.isNotEmpty() }
        ?: exam.courseCode.clean().ifEmpty { "Exam" }

/**
 * The line under a card title: the printed course code, unless it
 * already is the title. The slot moved to the card's time column
 * ([examTimeParts]) and the semester to its fact tiles
 * ([examFacts]), so neither repeats here.
 */
internal fun examSupporting(exam: ExamRecord): String? =
    exam.courseCode.clean().takeIf { it.isNotEmpty() && it != examTitle(exam) }

/**
 * The printed slot label verbatim whenever one exists (named
 * slots like "Slot 2" and AM/PM ranges included — the label is
 * the exact text, minutes are only derived from some shapes).
 * Only a blank label falls back to the derived start/end minutes,
 * formatted 24-hour; corrupt minutes (past the day, end before
 * start) yield no time rather than an invented one.
 */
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
