package mitaoemate.features.timetable

import androidx.compose.animation.*
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.FlaskConical
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Undo2
import mitaoemate.core.DayClass
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Button
import mitaoemate.ui.ButtonSize
import mitaoemate.ui.ButtonVariant
import mitaoemate.ui.StatusChip
import mitaoemate.ui.autoMirrored
import mitaoemate.ui.clock
import mitaoemate.ui.formatDay
import mitaoemate.ui.nums

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun DayHeading(day: Int, isToday: Boolean, slots: List<DayClass>, note: String?, isLabFat: Boolean, onToday: () -> Unit, h24: Boolean) {
    // The day's span only when it is a span inside the day: a reversed or
    // drifted slot would otherwise print "10:00 AM – 9:00 AM" (or a wrapped
    // clock time) as the day's hours.
    val range = if (slots.isEmpty()) null else {
        val start = slots.minOf { it.slot.start }
        val end = slots.maxOf { it.slot.end }
        if (start in 0 until 24 * 60 && end in 1..24 * 60 && start < end) {
            "${clock(start, h24)} – ${clock(end, h24)}"
        } else {
            null
        }
    }
    val summary = listOfNotNull(formatDay(day, "d MMMM"), range).joinToString("  ·  ")
    Row(verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    if (isToday) "Today" else formatDay(day, "EEEE"),
                    style = MaterialTheme.typography.displaySmallEmphasized,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (!note.isNullOrBlank()) {
                    Spacer(Modifier.width(8.dp))
                    StatusChip(
                        note,
                        if (isLabFat) AppTheme.tones.warning else AppTheme.tones.accentTone,
                        Modifier.weight(1f, fill = false).testTag("timetable.day.note"),
                        icon = if (isLabFat) Lucide.FlaskConical else null,
                    )
                }
            }
            Text(
                if (isToday) "${formatDay(day, "EEEE")}, $summary" else summary,
                Modifier.fitDown(),
                style = MaterialTheme.typography.bodyMedium.nums(),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                softWrap = false,
            )
        }
        AnimatedVisibility(!isToday, enter = fadeIn() + scaleIn(initialScale = 0.8f), exit = fadeOut() + scaleOut(targetScale = 0.8f)) {
            Row {
                Spacer(Modifier.width(8.dp))
                Button(
                    onToday,
                    Modifier.testTag("timetable.today"),
                    variant = ButtonVariant.Tonal,
                    size = ButtonSize.Sm,
                    prefix = Lucide.Undo2.autoMirrored(),
                ) {
                    Text("Today")
                }
            }
        }
    }
}
