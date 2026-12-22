package mitaoemate.features.calendar

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.*
import mitaoemate.core.AcademicCalendar
import mitaoemate.ui.AppTheme
import mitaoemate.ui.formatDay
import mitaoemate.ui.nums
import mitaoemate.ui.labelMediumSemiBold

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun Outlook(cal: AcademicCalendar, modifier: Modifier = Modifier) {
    val scheme = MaterialTheme.colorScheme
    val tones = AppTheme.tones
    // daysLeft counts instructional days after today, so on the last
    // class day itself it is 0 while today's classes still remain;
    // the label must say "after today", not claim none are left.
    val days = if (cal.daysLeft <= 0) "No class days after today" else "${cal.daysLeft} class ${if (cal.daysLeft == 1) "day" else "days"} left after today"
    // A holiday already past (stale calendar) is not the next one.
    val nextHoliday = cal.nextHoliday?.takeIf { it.day >= cal.today }
    val said = days + (nextHoliday?.let { h -> " · Next holiday ${formatDay(h.day, "EEE d MMM")}" + if (h.named && h.title.isNotBlank()) ", ${displayTitle(h.title)}" else "" } ?: "")
    val label = MaterialTheme.typography.labelMediumSemiBold
    val tile = MaterialTheme.shapes.extraSmall
    Row(
        modifier.fillMaxWidth().height(IntrinsicSize.Min).clip(MaterialTheme.shapes.extraLarge)
            .testTag("calendar.outlook").clearAndSetSemantics { contentDescription = said },
        horizontalArrangement = Arrangement.spacedBy(3.dp),
    ) {
        val left = tones.accentTone
        Column(Modifier.weight(1f).fillMaxHeight().background(left.subtle, tile).padding(horizontal = 16.dp, vertical = 14.dp)) {
            if (cal.daysLeft <= 0) {
                Text(days, style = MaterialTheme.typography.titleLargeEmphasized, color = scheme.onSurface)
            } else {
                Text("${cal.daysLeft}", style = MaterialTheme.typography.displayMediumEmphasized.nums(fontSize = 46.sp, lineHeight = 46.sp), color = scheme.onSurface)
                Text(
                    "class ${if (cal.daysLeft == 1) "day" else "days"} left after today",
                    Modifier.padding(top = 6.dp),
                    style = label,
                    color = left.onSubtle.copy(alpha = 0.8f),
                )
            }
        }
        nextHoliday?.let { h ->
            val right = tones.success
            Column(Modifier.weight(1f).fillMaxHeight().background(right.subtle, tile).padding(horizontal = 16.dp, vertical = 14.dp)) {
                Text("Next holiday", style = label, color = right.onSubtle.copy(alpha = 0.8f))
                Text(
                    formatDay(h.day, "EEE d MMM"),
                    Modifier.padding(top = 4.dp),
                    style = MaterialTheme.typography.titleLargeEmphasized.nums(fontSize = 19.sp, fontWeight = FontWeight.ExtraBold),
                    color = scheme.onSurface,
                )
                if (h.named && h.title.isNotBlank()) {
                    // Capped as in DayLine: a paragraph-length holiday
                    // title must not stretch the tile down the screen.
                    Text(displayTitle(h.title), Modifier.padding(top = 2.dp), style = MaterialTheme.typography.bodyMedium, color = right.onSubtle, maxLines = 2, overflow = TextOverflow.Ellipsis)
                }
            }
        }
    }
}
