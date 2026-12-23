package mitaoemate.features.timetable

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import com.composables.icons.lucide.CalendarX
import com.composables.icons.lucide.Lucide
import mitaoemate.data.istDay
import mitaoemate.data.istMinute
import mitaoemate.ui.AppTheme
import mitaoemate.ui.EmptyView
import mitaoemate.ui.Space
import mitaoemate.ui.Surface
import mitaoemate.ui.isoWeekday
import mitaoemate.ui.rememberNow
import mitaoemate.ui.system.SurfaceRole

/**
 * The timetable on the clean bridge record: a Today card (today's
 * class count, the class under way now and the next class to start,
 * wrapping into the coming week) over the weekly slots grouped by
 * weekday Mon→Sun, each showing the course name when the Course
 * Registered join filled it, else the course code as printed. No
 * room/faculty/agenda surface: the ERP timetable prints neither, and
 * absent stays absent. "Now" is IST, as ERP prints its times.
 */
@Composable
internal fun TimetableScreen(record: TimetableRecord, demo: Boolean) {
    Column(Modifier.fillMaxSize().testTag("screen.timetable")) {
        if (demo) {
            DemoDataLabel(
                Modifier.padding(start = Space.sm, end = Space.sm, top = Space.xs, bottom = Space.xs),
            )
        }
        if (record.slots.isEmpty()) {
            // Empty slots do not prove the student is unregistered or
            // ERP has no classes (ERP's Today's table can be empty
            // while its Class table is filled), so say only what came
            // back.
            Column(Modifier.testTag("timetable.empty")) {
                EmptyView(
                    Lucide.CalendarX,
                    "No timetable yet",
                    message = "No classes came back from ERP for this semester yet. Pull down to check again.",
                )
            }
            return
        }
        // Minute tick: Now/Next roll over on the minute boundary and
        // at IST midnight, without a pull-to-refresh.
        val nowMs by rememberNow()
        val todayIso = isoWeekday(istDay(nowMs))
        val minuteNow = istMinute(nowMs)
        val todayNext = todayAndNext(record.slots, todayIso, minuteNow)
        val byWeekday = record.slots
            .sortedWith(compareBy({ weekdayIndex(it.weekday) }, { it.startMin?.toInt() ?: Int.MAX_VALUE }))
            .groupBy { it.weekday }
        LazyColumn(
            contentPadding = PaddingValues(Space.md),
            verticalArrangement = Arrangement.spacedBy(Space.sm),
        ) {
            item(key = "today") { TodayCard(todayIso, minuteNow, todayNext) }
            for ((weekday, slots) in byWeekday) {
                item(key = "day-$weekday") {
                    Text(
                        if (weekdayIndex(weekday) == todayIso) {
                            "${weekdayName(weekday)} · Today"
                        } else {
                            weekdayName(weekday)
                        },
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.Bold,
                        modifier = Modifier.padding(top = Space.sm),
                    )
                }
                // Indexed key: ERP can print the same slot+course twice,
                // and a content-only key would crash the lazy list.
                itemsIndexed(
                    slots,
                    key = { index, slot -> "$index-${slot.weekday}-${slot.slotLabel}-${slot.courseCode}" },
                ) { _, slot -> SlotRow(slot) }
            }
        }
    }
}

/** Today at a glance: count, the class under way, and the next to start. */
@Composable
private fun TodayCard(todayIso: Int, minuteNow: Int, todayNext: TodayNext) {
    val tone = AppTheme.tones.accentTone
    Surface(
        modifier = Modifier.fillMaxWidth().testTag("timetable.today"),
        padding = PaddingValues(horizontal = Space.md, vertical = Space.sm),
        color = tone.subtle,
        role = SurfaceRole.Card,
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(Space.xs)) {
            Text(
                "Today · ${weekdayName(weekdayLabel(todayIso))}",
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.Bold,
                color = tone.onSubtle,
            )
            Text(
                when (val count = todayNext.todaySlots.size) {
                    0 -> "No classes today"
                    1 -> "1 class today"
                    else -> "$count classes today"
                } + if (todayNext.todayDone) " · done for today" else "",
                style = MaterialTheme.typography.bodyMedium,
                color = tone.onSubtle,
            )
            todayNext.current?.let { slot ->
                Text(
                    "Now: ${slotTitle(slot)} · ${slotTime(slot)}",
                    style = MaterialTheme.typography.bodyLarge,
                    fontWeight = FontWeight.Bold,
                    color = tone.onSubtle,
                    modifier = Modifier.testTag("timetable.now"),
                )
            }
            Text(
                nextLine(todayNext, minuteNow),
                style = MaterialTheme.typography.bodyMedium,
                color = tone.onSubtle,
                modifier = Modifier.testTag("timetable.next"),
            )
        }
    }
}

private fun nextLine(todayNext: TodayNext, minuteNow: Int): String {
    val next = todayNext.next
        // Slots exist (the empty week is the screen's empty state) but
        // none carries a usable weekday+time, so no next class can be
        // worked out — say that instead of inventing one.
        ?: return "Next class can't be worked out — ERP slots carry no times."
    val whenLabel = when (todayNext.nextDayOffset) {
        0 -> "today"
        1 -> "tomorrow"
        7 -> "next ${weekdayName(next.weekday)}"
        else -> weekdayName(next.weekday)
    }
    val startsIn = if (todayNext.nextDayOffset == 0) {
        next.startMin?.let { " · in ${spanText(it.toInt() - minuteNow)}" }.orEmpty()
    } else {
        ""
    }
    return "Next: ${slotTitle(next)} · $whenLabel · ${slotTime(next)}$startsIn"
}

private fun slotTitle(slot: TimetableSlotRecord): String =
    slot.courseName?.takeIf { it.isNotBlank() } ?: slot.courseCode

private fun spanText(minutes: Int): String = when {
    minutes < 60 -> "${minutes.coerceAtLeast(0)}m"
    minutes % 60 == 0 -> "${minutes / 60}h"
    else -> "${minutes / 60}h ${minutes % 60}m"
}

/**
 * Today/next over the weekly slots. A slot only places in the week
 * when its weekday label is one the bridge prints (`Mon`…`Sun`) and
 * it carries a start minute; unplaceable slots still list below but
 * never become a guessed Now/Next.
 */
internal data class TodayNext(
    val todaySlots: List<TimetableSlotRecord>,
    /** Under way right now (start ≤ now < end), earliest first. */
    val current: TimetableSlotRecord?,
    /** Next class to start, wrapping up to the same weekday next week. */
    val next: TimetableSlotRecord?,
    /** 0 = today, 1 = tomorrow, …, 7 = same weekday next week. */
    val nextDayOffset: Int,
    /** Every timed class today has ended. */
    val todayDone: Boolean,
)

internal fun todayAndNext(
    slots: List<TimetableSlotRecord>,
    todayIso: Int,
    minuteNow: Int,
): TodayNext {
    val placed = slots.filter { weekdayIndex(it.weekday) in 1..7 }
    val todaySlots = placed
        .filter { weekdayIndex(it.weekday) == todayIso }
        .sortedBy { it.startMin?.toInt() ?: Int.MAX_VALUE }
    val current = todaySlots
        .filter { slot ->
            val start = slot.startMin?.toInt()
            val end = slot.endMin?.toInt()
            start != null && end != null && start <= minuteNow && minuteNow < end
        }
        .minByOrNull { it.startMin!!.toInt() }
    var next: TimetableSlotRecord? = null
    var nextDayOffset = 0
    for (offset in 0..7) {
        val weekday = (todayIso - 1 + offset) % 7 + 1
        next = placed
            .filter { slot ->
                val start = slot.startMin?.toInt()
                weekdayIndex(slot.weekday) == weekday && start != null &&
                    (offset > 0 || start > minuteNow)
            }
            .minByOrNull { it.startMin!!.toInt() }
        if (next != null) {
            nextDayOffset = offset
            break
        }
    }
    val timedToday = todaySlots.filter { it.startMin != null }
    val todayDone = timedToday.isNotEmpty() && current == null &&
        timedToday.all { (it.endMin?.toInt() ?: it.startMin!!.toInt()) <= minuteNow }
    return TodayNext(todaySlots, current, next, nextDayOffset, todayDone)
}

/** `Mon`→1 … `Sun`→7 (ISO); anything else sorts after the week. */
internal fun weekdayIndex(weekday: String): Int = when (weekday.trim()) {
    "Mon" -> 1
    "Tue" -> 2
    "Wed" -> 3
    "Thu" -> 4
    "Fri" -> 5
    "Sat" -> 6
    "Sun" -> 7
    else -> 8
}

private fun weekdayLabel(iso: Int): String = when (iso) {
    1 -> "Mon"
    2 -> "Tue"
    3 -> "Wed"
    4 -> "Thu"
    5 -> "Fri"
    6 -> "Sat"
    else -> "Sun"
}

@Composable
private fun SlotRow(slot: TimetableSlotRecord) {
    Row(
        Modifier.fillMaxWidth().padding(vertical = Space.xs),
        horizontalArrangement = Arrangement.spacedBy(Space.md),
    ) {
        Text(
            slotTime(slot),
            style = MaterialTheme.typography.bodyMedium,
            modifier = Modifier.weight(1f),
        )
        Column(Modifier.weight(2f)) {
            Text(
                slotTitle(slot),
                style = MaterialTheme.typography.bodyLarge,
            )
            if (!slot.courseName.isNullOrBlank()) {
                Text(
                    slot.courseCode,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
    }
}

/** `09:00–10:00` from parsed minutes, else the ERP slot label verbatim. */
internal fun slotTime(slot: TimetableSlotRecord): String {
    val start = slot.startMin ?: return slot.slotLabel
    val end = slot.endMin ?: return clock(start)
    return "${clock(start)}–${clock(end)}"
}

private fun clock(minutes: UShort): String {
    val total = minutes.toInt()
    return "%02d:%02d".format(total / 60, total % 60)
}

private fun weekdayName(weekday: String): String = when (weekday.trim()) {
    "Mon" -> "Monday"
    "Tue" -> "Tuesday"
    "Wed" -> "Wednesday"
    "Thu" -> "Thursday"
    "Fri" -> "Friday"
    "Sat" -> "Saturday"
    "Sun" -> "Sunday"
    else -> weekday
}
