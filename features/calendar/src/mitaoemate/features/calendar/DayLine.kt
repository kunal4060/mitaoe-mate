package mitaoemate.features.calendar

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import mitaoemate.core.CalendarDay
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Dot
import mitaoemate.ui.StatusChip
import mitaoemate.ui.formatDay
import mitaoemate.ui.neutralTone
import mitaoemate.ui.nums

@Composable
fun DayLine(day: CalendarDay, today: Int, modifier: Modifier = Modifier) {
    val scheme = MaterialTheme.colorScheme
    val tone = day.mark?.let { markTone(it) }
    // Long diff: Int subtraction wraps for corrupt extreme days, and
    // -Int.MIN_VALUE is still negative ("-2147483648 days ago").
    val away = when (val d = day.day.toLong() - today.toLong()) {
        0L -> "Today"
        1L -> "Tomorrow"
        -1L -> "1 day ago"
        else -> if (d > 0) "In $d days" else "${-d} days ago"
    }
    Row(
        modifier.fillMaxWidth().background(tone?.subtle ?: scheme.surfaceContainerHigh, MaterialTheme.shapes.large).padding(horizontal = 14.dp, vertical = 10.dp).testTag("calendar.selected"),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        val hollow = day.mark?.let(::hollow) == true
        if (tone != null) Dot(size = 8.dp, color = if (hollow) Color.Transparent else tone.base, ring = if (hollow) tone.base else null)
        Column(Modifier.weight(1f)) {
            Text(formatDay(day.day, "EEE d MMM"), style = MaterialTheme.typography.labelLarge.nums(color = scheme.onSurface))
            // A marked day with a blank label is still on the calendar;
            // name its mark (as MonthGrid's TalkBack label does) instead
            // of claiming it isn't listed.
            // Capped: an ERP label of paragraph length must not push
            // the away chip off the card or stretch it down the screen.
            Text(
                day.label.ifBlank { day.mark?.let { markLabel(it) } ?: "Not on the calendar" }.let { displayTitle(it) },
                style = MaterialTheme.typography.bodyMedium,
                color = scheme.onSurfaceVariant,
                maxLines = 3,
                overflow = TextOverflow.Ellipsis,
            )
        }
        StatusChip(away, (tone ?: neutralTone).copy(subtle = AppTheme.colors.card), Modifier.testTag("calendar.selected.away"))
    }
}
