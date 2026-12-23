package mitaoemate.features.timetable

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import mitaoemate.core.CalendarMark
import mitaoemate.core.ClassDay
import mitaoemate.core.ClassSlot
import mitaoemate.core.TimetableDay
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Surface
import mitaoemate.ui.ThemeBadge
import mitaoemate.ui.Tone
import mitaoemate.ui.clock
import mitaoemate.ui.dayOfMonth
import mitaoemate.ui.formatDay
import mitaoemate.ui.nums
import mitaoemate.ui.system.BadgeRole
import mitaoemate.ui.tappable
import mitaoemate.ui.system.SurfaceRole

// off marks a no-classes row: only those merge into a run. Exam rows also have no slots,
// but a paper day is not a day off and must never absorb (or be absorbed by) one. A run
// merges on mark + title: a blank-titled holiday and a plain no-class day both read
// "No classes", but they are not the same kind of day off (tone/detail differ).
private class AheadRow(val date: Int, val till: Int?, val title: String, val detail: String?, val tone: Tone?, val slots: List<ClassSlot>, val off: Boolean = false, val mark: CalendarMark? = null)

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun WeekAhead(from: Int, days: (Int) -> TimetableDay?, onOpen: (Int) -> (() -> Unit)?, h24: Boolean) {
    val tones = AppTheme.tones
    val rows = mutableListOf<AheadRow>()
    for (date in from + 1..from + 7) {
        // Past the loaded window nothing is known about the day; rendering it as
        // "No classes" invents a day off (the last window Sunday did exactly that).
        val day = days(date) ?: break
        val papers = day.papers
        val slots = meeting(day)
        if (papers.isNotEmpty()) {
            // A day with one of your papers is an exam day whatever the calendar says.
            // Earliest paper first, as in FreeDayCard: list order is not a time order.
            val paper = papers.sortedWith(compareBy({ it.start == null }, { it.start ?: Int.MAX_VALUE })).first()
            rows += AheadRow(
                date, null,
                listOf(paper.name, paper.course).filter { it.isNotBlank() }
                    .distinctBy { it.trim().lowercase() }.joinToString(" · ").ifBlank { "Exam" },
                // Classes that still meet on a paper day are part of the day ahead;
                // an exam-only row read as a day with nothing else on.
                listOfNotNull(
                    paper.start?.let { clock(it, h24) },
                    if (papers.size > 1) "+${papers.size - 1} more" else null,
                    if (slots.isEmpty()) null else "${slots.size} ${if (slots.size == 1) "class" else "classes"}",
                ).joinToString("  ·  "),
                tones.warning, slots.map { it.slot },
            )
        } else if (slots.isNotEmpty()) {
            val fats = slots.filter { it.state == ClassDay.LAB_FAT }.map { it.slot.code }.filter { it.isNotBlank() }.distinct()
            rows += AheadRow(
                date, null, "${slots.size} ${if (slots.size == 1) "class" else "classes"}",
                listOfNotNull(
                    // A reversed drift slot (end before start) must not print a backwards range.
                    "${clock(slots.minOf { it.slot.start }, h24)} – ${clock(maxOf(slots.maxOf { it.slot.end }, slots.minOf { it.slot.start }), h24)}",
                    if (fats.isEmpty()) null else "Lab FAT ${fats.joinToString(", ")}",
                    if (day.lastClassDay) "Last class day" else null,
                ).joinToString("  ·  "),
                null, slots.map { it.slot },
            )
        } else {
            val mark = day.mark
            val named = mark == CalendarMark.HOLIDAY || mark == CalendarMark.NO_CLASSES || mark == CalendarMark.EXAM
            val title = if (named) day.title.orEmpty().ifBlank { "No classes" } else "No classes"
            val detail = if (mark == CalendarMark.HOLIDAY && day.named) "Holiday" else null
            val prev = rows.lastOrNull()
            // Detail must match too: a named and an unnamed holiday with the same title
            // merged into one run, keeping whichever detail came first for both days.
            if (prev != null && prev.off && prev.mark == mark && prev.title == title && prev.detail == detail && date - 1 == (prev.till ?: prev.date)) {
                rows[rows.lastIndex] = AheadRow(prev.date, date, title, prev.detail, prev.tone, emptyList(), off = true, mark = mark)
                continue
            }
            rows += AheadRow(
                date, null, title,
                detail,
                when (mark) {
                    CalendarMark.HOLIDAY -> tones.success
                    CalendarMark.EXAM -> tones.warning
                    else -> null
                },
                emptyList(),
                off = true,
                mark = mark,
            )
        }
    }
    // A run of days off that carries on past the week shows its real end (as far as the window goes).
    rows.lastOrNull()?.takeIf { it.off }?.let { tail ->
        var till = tail.till ?: tail.date
        while (true) {
            val next = days(till + 1) ?: break
            // Compare the title the row would show, not the raw calendar title: a blank-titled
            // holiday row reads "No classes", and a following exam-paper day ends the run
            // even though it also has no meeting classes.
            val mark = next.mark
            val named = mark == CalendarMark.HOLIDAY || mark == CalendarMark.NO_CLASSES || mark == CalendarMark.EXAM
            val title = if (named) next.title.orEmpty().ifBlank { "No classes" } else "No classes"
            val detail = if (mark == CalendarMark.HOLIDAY && next.named) "Holiday" else null
            if (mark != tail.mark || title != tail.title || detail != tail.detail || meeting(next).isNotEmpty() || next.papers.isNotEmpty()) break
            till++
        }
        if (till != tail.date) rows[rows.lastIndex] = AheadRow(tail.date, till, tail.title, tail.detail, tail.tone, emptyList(), off = true, mark = tail.mark)
    }
    if (rows.isEmpty()) return
    val classRows = rows.filter { it.slots.isNotEmpty() }
    val span = if (classRows.isEmpty()) null else classRows.minOf { r -> r.slots.minOf { it.start } }.let { start ->
        // Reversed drift slots must not invert the shared DayBar span.
        start to maxOf(classRows.maxOf { r -> r.slots.maxOf { it.end } }, start)
    }
    val scheme = MaterialTheme.colorScheme

    Column(Modifier.fillMaxWidth().testTag("timetable.weekahead")) {
        // The range the rows actually cover: shorter at the window's end, longer when a
        // day-off run carries past the week.
        SectionTitle("Week ahead", "${formatDay(from + 1, "d MMM")} – ${formatDay(rows.maxOf { it.till ?: it.date }, "d MMM")}")
        Surface(
            modifier = Modifier.fillMaxWidth(),
            padding = PaddingValues(vertical = 8.dp),
            color = MaterialTheme.colorScheme.surfaceContainerLow,
            role = SurfaceRole.Card,
        ) {
            Column(Modifier.fillMaxWidth()) {
                for (r in rows) {
                    val open = onOpen(r.date)
                    Row(
                        Modifier
                            .fillMaxWidth()
                            // Press scale + haptic like the cards; a null
                            // open stays inert (tappable's null path).
                            .tappable(open, "Open ${formatDay(r.date, "EEEE")}", Role.Button, haptic = true, pressedScale = 0.98f)
                            .padding(horizontal = 16.dp, vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        ThemeBadge(
                            role = BadgeRole.Icon,
                            fill = r.tone?.subtle ?: scheme.surfaceContainerHigh,
                            modifier = Modifier.width(48.dp).heightIn(min = 48.dp),
                            variant = 3,
                        ) {
                            Column(
                                Modifier.padding(vertical = 6.dp),
                                horizontalAlignment = Alignment.CenterHorizontally,
                            ) {
                                Text(formatDay(r.date, "EEE"), style = MaterialTheme.typography.labelSmall, color = r.tone?.onSubtle ?: scheme.onSurfaceVariant)
                                Text("${dayOfMonth(r.date)}", style = MaterialTheme.typography.titleMediumEmphasized.nums(), color = r.tone?.onSubtle ?: scheme.onSurface)
                            }
                        }
                        Spacer(Modifier.width(14.dp))
                        Column(Modifier.weight(1f)) {
                            Text(r.title, style = MaterialTheme.typography.titleSmallEmphasized, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            val detail = listOfNotNull(r.till?.let { "Till ${formatDay(it, "EEE d MMM")}" }, r.detail).filter { it.isNotEmpty() }.joinToString("  ·  ")
                            if (detail.isNotEmpty()) Text(detail, style = MaterialTheme.typography.bodySmall.nums(), color = scheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            if (r.slots.isNotEmpty()) {
                                Spacer(Modifier.height(4.dp))
                                DayBar(r.slots, minuteNow = null, span = span)
                            }
                        }
                    }
                }
            }
        }
    }
}
