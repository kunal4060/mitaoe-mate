package mitaoemate.features.attendance

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Space
import mitaoemate.ui.Tone
import mitaoemate.ui.dayOfMonth
import mitaoemate.ui.formatDay
import mitaoemate.ui.nums

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun PlanCalendar(
    days: List<Int>,
    tag: String,
    toneOf: (Int) -> Tone?,
    onTap: (Int) -> Unit,
    modifier: Modifier = Modifier,
    shape: Shape = AppTheme.shapes.pill,
    // What a marked day means ("attending", "skipping"), for TalkBack: the
    // tone alone does not say it.
    labelOf: (Int) -> String? = { null },
    corner: @Composable BoxScope.(day: Int, tone: Tone?) -> Unit = { _, _ -> },
) {
    val scheme = MaterialTheme.colorScheme
    val open = days.toSet()
    Column(modifier, verticalArrangement = Arrangement.spacedBy(Space.md)) {
        // Sorted: an unsorted plan must not render February above January,
        // and the year belongs in the title across a December–January plan.
        for (first in days.map { firstOfMonth(it) }.distinct().sorted()) {
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(formatDay(first, "MMMM yyyy"), style = MaterialTheme.typography.labelLarge, color = scheme.onSurfaceVariant)
                Row(Modifier.fillMaxWidth().clearAndSetSemantics { }) {
                    for (d in listOf("M", "T", "W", "T", "F", "S", "S")) {
                        Text(d, Modifier.weight(1f), style = MaterialTheme.typography.labelMedium, color = scheme.onSurfaceVariant, textAlign = TextAlign.Center)
                    }
                }
                // firstOfMonth clamps at Int.MIN_VALUE, so `first` can
                // sit mid-month (dom > 1) for that extreme month: offset
                // by dom - 1 in Long throughout (as ClassCalendar's
                // Month does), or the grid labels the 24th "1", shifts
                // every weekday, and taps a day under the wrong number.
                // Normal months have dom == 1 (no offset).
                val dom = dayOfMonth(first)
                val leading = ((first.toLong() - (dom - 1) + 3L).mod(7L)).toInt()
                val length = daysInMonth(first)
                for (week in 0 until (leading + length + 6) / 7) {
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                        for (col in 0 until 7) {
                            val n = week * 7 + col - leading
                            // Long: first + n wraps past Int.MAX_VALUE for
                            // a corrupt extreme month, and the wrapped day
                            // could match a real open day and tap it.
                            val day = (first.toLong() + n - (dom - 1))
                                .takeIf { it in Int.MIN_VALUE.toLong()..Int.MAX_VALUE.toLong() }
                                ?.toInt()?.takeIf { n in 0 until length && it in open }
                            val usable = day != null
                            val tone = day?.let { toneOf(it) }
                            Box(
                                Modifier.weight(1f).height(48.dp)
                                    .then(
                                        when {
                                            tone != null -> Modifier.background(tone.subtle, shape).border(1.5.dp, tone.base, shape)
                                            usable -> Modifier.border(1.dp, scheme.outlineVariant, shape)
                                            else -> Modifier
                                        },
                                    )
                                    .then(
                                        day?.let { d ->
                                            Modifier.clip(shape).clickable(role = Role.Button) { onTap(d) }.testTag("$tag.$d")
                                                .semantics(mergeDescendants = true) {
                                                    contentDescription = formatDay(d, "EEEE d MMMM") +
                                                        (labelOf(d)?.trim()?.takeIf { it.isNotEmpty() }?.let { ", $it" } ?: "")
                                                    selected = tone != null
                                                }
                                        } ?: Modifier.clearAndSetSemantics { },
                                    ),
                                Alignment.Center,
                            ) {
                                if (n !in 0 until length) return@Box
                                day?.let { corner(it, tone) }
                                Text(
                                    "${n + 1}",
                                    style = MaterialTheme.typography.labelLarge.nums(),
                                    fontWeight = if (usable) FontWeight.Bold else FontWeight.Normal,
                                    color = when {
                                        tone != null -> tone.onSubtle
                                        usable -> scheme.onSurface
                                        else -> scheme.onSurfaceVariant.copy(alpha = 0.4f)
                                    },
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}
