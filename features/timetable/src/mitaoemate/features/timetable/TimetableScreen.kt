package mitaoemate.features.timetable

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import com.composables.icons.lucide.CalendarX
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.EmptyView
import mitaoemate.ui.Space

/**
 * The timetable on the clean bridge record: weekly slots grouped by
 * weekday in bridge order (Mon→Sun, then start time), each showing
 * the course name when the Course Registered join filled it, else
 * the course code as printed. No room/faculty/agenda surface: the
 * ERP timetable prints neither, and absent stays absent.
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
        val byWeekday = record.slots.groupBy { it.weekday }
        LazyColumn(
            contentPadding = PaddingValues(Space.md),
            verticalArrangement = Arrangement.spacedBy(Space.sm),
        ) {
            for ((weekday, slots) in byWeekday) {
                item(key = "day-$weekday") {
                    Text(
                        weekdayName(weekday),
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.Bold,
                        modifier = Modifier.padding(top = Space.sm),
                    )
                }
                items(slots, key = { "${it.weekday}-${it.slotLabel}-${it.courseCode}" }) { slot ->
                    SlotRow(slot)
                }
            }
        }
    }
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
                slot.courseName?.takeIf { it.isNotBlank() } ?: slot.courseCode,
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

private fun weekdayName(weekday: String): String = when (weekday) {
    "Mon" -> "Monday"
    "Tue" -> "Tuesday"
    "Wed" -> "Wednesday"
    "Thu" -> "Thursday"
    "Fri" -> "Friday"
    "Sat" -> "Saturday"
    "Sun" -> "Sunday"
    else -> weekday
}
