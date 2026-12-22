package mitaoemate.features.exams

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import mitaoemate.ui.AppTheme
import mitaoemate.ui.StatusChip
import mitaoemate.ui.Space
import mitaoemate.ui.Tone
import mitaoemate.ui.formatDay
import mitaoemate.ui.nums

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun DayHeader(day: Int, today: Int, count: Int, modifier: Modifier = Modifier) {
    val tones = AppTheme.tones
    val scheme = MaterialTheme.colorScheme
    // Long diff: Int subtraction wraps for corrupt extreme days.
    val (label, tone) = when (val days = day.toLong() - today.toLong()) {
        0L -> "Today" to tones.danger
        1L -> "Tomorrow" to tones.warning
        -1L -> "Yesterday" to tones.accentTone
        else -> if (days > 0) "In $days days" to tones.accentTone else "${-days} days ago" to tones.accentTone
    }
    Row(
        modifier.fillMaxWidth().padding(start = 2.dp, top = Space.md, end = 2.dp, bottom = Space.xs).testTag("exams.day.$day"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        DateBlock(day, tone)
        Spacer(Modifier.width(Space.md))
        // Weighted (not fill) with ellipsis: unweighted, the date + chip +
        // count overflowed the row on narrow screens / large fonts instead
        // of the date giving way.
        Text(
            formatDay(day, "EEE d MMM").uppercase(),
            Modifier.weight(1f, fill = false),
            style = MaterialTheme.typography.titleSmallEmphasized.nums(),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Spacer(Modifier.width(Space.sm))
        StatusChip(label, tone)
        Spacer(Modifier.weight(1f))
        if (count > 1) Text("$count exams", style = MaterialTheme.typography.labelMedium, color = scheme.onSurfaceVariant, maxLines = 1)
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun DateBlock(day: Int, tone: Tone, modifier: Modifier = Modifier) {
    Column(
        modifier.widthIn(min = 46.dp).heightIn(min = 50.dp).background(tone.subtle, AppTheme.shapes.large).padding(horizontal = 6.dp, vertical = 4.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(formatDay(day, "EEE").uppercase(), style = MaterialTheme.typography.labelSmall, color = tone.onSubtle)
        Text(formatDay(day, "d"), style = MaterialTheme.typography.titleMediumEmphasized.nums(), color = tone.onSubtle)
    }
}
