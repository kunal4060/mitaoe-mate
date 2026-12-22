package mitaoemate.features.calendar

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.draw.*
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.*
import androidx.compose.ui.unit.*
import mitaoemate.core.CalendarEvent
import mitaoemate.core.CalendarEventPart
import mitaoemate.core.CalendarMark
import mitaoemate.core.CalendarMonth
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Dot
import mitaoemate.ui.Space
import mitaoemate.ui.StatusChip
import mitaoemate.ui.ToneBadge
import mitaoemate.ui.formatDay
import mitaoemate.ui.neutralTone
import mitaoemate.ui.nums
import mitaoemate.ui.labelMediumSemiBold

@Composable
fun MonthEvents(month: CalendarMonth, today: Int, modifier: Modifier = Modifier) {
    val scheme = MaterialTheme.colorScheme
    if (month.events.isEmpty()) {
        // Marked days with no event rows (partial parse) are not a month
        // of regular classes; only claim that when nothing is marked.
        val marked = month.days.any { it.mark != null && it.mark != CalendarMark.CLASSES }
        Text(
            if (marked) "No events listed for this month." else "Regular classes all month.",
            modifier.fillMaxWidth().padding(vertical = Space.lg),
            style = MaterialTheme.typography.bodyMedium,
            color = scheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
        )
        return
    }
    // Whole calendar month, not the listed span: a partial parse truncated
    // at the head or tail made an event starting in the missing head read
    // as "starts before this month", and today in the missing tail lost
    // the Next chip for the current month.
    val firstOfMonth = month.days.minOfOrNull { it.day }?.let { fullMonthRange(it).first } ?: return
    // Date order is not guaranteed by the parser; sort, and "next" is the earliest
    // not-yet-finished event, not whichever row happened to come first. By
    // index, not equality: two identical rows must not both claim "Next".
    // Effective end: an inverted range renders as a single day at its
    // first (EventRow), so past/next must judge that day too, not the
    // earlier last that dimmed a future event and skipped it as next.
    val events = month.events.sortedWith(compareBy({ it.first }, { maxOf(it.first, it.last) }, { it.title }))
    // "Next" only in the month containing today: browsing a future
    // month, its first upcoming event is not the next event overall
    // (an earlier one may sit in a month before it), and the chip
    // would claim otherwise.
    val lastOfMonth = fullMonthRange(month.days.maxOf { it.day }).last
    val next = if (today in firstOfMonth..lastOfMonth) events.indexOfFirst { maxOf(it.first, it.last) >= today } else -1
    Column(modifier.fillMaxWidth().clip(MaterialTheme.shapes.extraLarge), verticalArrangement = Arrangement.spacedBy(3.dp)) {
        events.forEachIndexed { i, event ->
            EventRow(event, startsBefore = event.first < firstOfMonth, past = maxOf(event.first, event.last) < today, today = today.takeIf { i == next })
        }
    }
}

private val DATE_WIDTH = 48.dp

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun EventRow(event: CalendarEvent, startsBefore: Boolean, past: Boolean, today: Int?) {
    val scheme = MaterialTheme.colorScheme
    val tone = markTone(event.mark) ?: neutralTone
    val days = event.last.toLong() - event.first.toLong() + 1L
    // An inverted range (bad parse) renders as a single day, never "−2 days".
    val range = event.last > event.first
    val mixed = event.parts.size > 1
    val subtitle = listOfNotNull(
        if (range) "${formatDay(event.first, if (sameMonth(event)) "EEE d" else "EEE d MMM")} – ${formatDay(event.last, "EEE d MMM")}" else null,
        if (range && !mixed) "$days days" else null,
    ).joinToString(" · ")
    Column(
        Modifier.fillMaxWidth().alpha(if (past) 0.5f else 1f).background(AppTheme.colors.card, MaterialTheme.shapes.extraSmall)
            .testTag("calendar.event.${event.firstDate}").padding(horizontal = Space.lg, vertical = Space.md),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(
                // heightIn, not a fixed height: at large font scales the
                // weekday + day number clipped inside 52.dp.
                Modifier.width(DATE_WIDTH).heightIn(min = 52.dp)
                    .background(tone.subtle, MaterialTheme.shapes.large),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.Center,
            ) {
                Text(
                    formatDay(event.first, if (startsBefore) "MMM" else "EEE"),
                    style = MaterialTheme.typography.labelSmallEmphasized,
                    color = tone.onSubtle,
                )
                Text(formatDay(event.first, "d"), style = MaterialTheme.typography.titleLarge.nums(fontWeight = FontWeight.ExtraBold, color = tone.onSubtle, lineHeight = 22.sp))
            }
            Spacer(Modifier.width(14.dp))
            Column(Modifier.weight(1f)) {
                // Blank title: name the mark, as DayLine/MonthGrid do,
                // instead of an unlabelled row.
                Text(displayTitle(event.title.ifBlank { markLabel(event.mark) }), style = MaterialTheme.typography.titleSmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
                if (subtitle.isNotEmpty()) {
                    Text(subtitle, Modifier.padding(top = 2.dp), style = MaterialTheme.typography.bodySmall.nums(color = scheme.onSurfaceVariant))
                }
                today?.let {
                    val inDays = event.first.toLong() - it.toLong()
                    StatusChip(
                        when {
                            inDays < 0L -> "Now"
                            inDays == 0L -> "Next · today"
                            inDays == 1L -> "Next · in 1 day"
                            else -> "Next · in $inDays days"
                        },
                        tone,
                        Modifier.padding(top = Space.xs).testTag("calendar.next"),
                        solid = true,
                    )
                }
            }
            Spacer(Modifier.width(Space.sm))
            ToneBadge(markLabel(event.mark), tone = tone)
        }
        if (mixed) {
            Spacer(Modifier.height(Space.sm))
            Column(Modifier.padding(start = DATE_WIDTH + 14.dp), verticalArrangement = Arrangement.spacedBy(Space.xs)) {
                // Date order, like the events above: part rows need not
                // arrive sorted either.
                event.parts.sortedWith(compareBy({ it.first }, { maxOf(it.first, it.last) }, { it.title })).forEach { PartLine(it) }
            }
        }
    }
}

@Composable
private fun PartLine(part: CalendarEventPart) {
    val scheme = MaterialTheme.colorScheme
    val tone = markTone(part.mark) ?: neutralTone
    // Cross-month parts carry the month on both ends ("Mon 29 Sep – Wed 1 Oct"),
    // otherwise the end date reads as the same month.
    val days = when {
        part.last <= part.first -> formatDay(part.first, "EEE d MMM")
        formatDay(part.first, "yyyy-MM") == formatDay(part.last, "yyyy-MM") ->
            "${formatDay(part.first, "EEE d")} – ${formatDay(part.last, "EEE d")}"
        else -> "${formatDay(part.first, "EEE d MMM")} – ${formatDay(part.last, "EEE d MMM")}"
    }
    Row(
        Modifier.fillMaxWidth().background(scheme.surfaceContainerHigh, MaterialTheme.shapes.small).padding(horizontal = Space.md, vertical = Space.sm),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Dot(size = 6.dp, color = if (hollow(part.mark)) Color.Transparent else tone.base, ring = if (hollow(part.mark)) tone.base else null)
        Spacer(Modifier.width(Space.sm))
        Text(days, Modifier.widthIn(min = 96.dp, max = 150.dp), style = MaterialTheme.typography.labelMediumSemiBold.nums(color = scheme.onSurfaceVariant))
        Text(displayTitle(part.title.ifBlank { markLabel(part.mark) }), style = MaterialTheme.typography.bodyMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
    }
}

// By epoch day, like PartLine: drifted date strings must not hide the
// start month of a cross-month range (or invent one within a month).
private fun sameMonth(event: CalendarEvent) =
    formatDay(event.first, "yyyy-MM") == formatDay(event.last, "yyyy-MM")
