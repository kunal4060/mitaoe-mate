package mitaoemate.features.calendar

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.*
import androidx.compose.ui.draw.*
import androidx.compose.ui.geometry.*
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.drawscope.*
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.*
import mitaoemate.core.CalendarDay
import mitaoemate.core.CalendarMark
import mitaoemate.core.CalendarMonth
import mitaoemate.ui.AppTheme
import mitaoemate.ui.dayOfMonth
import mitaoemate.ui.formatDay
import mitaoemate.ui.nums
import mitaoemate.ui.tappable
import mitaoemate.ui.labelMediumSemiBold

val CELL_HEIGHT: Dp = 48.dp

private val BAND_HEIGHT = 48.dp

fun weeksIn(month: CalendarMonth): Int {
    if (month.days.isEmpty()) return 0
    // Span, not count: a partial parse that drops a day mid-month must not
    // shrink the grid and shift every later day into the wrong weekday.
    // Long span, capped at a real month's six weeks: corrupt extreme days
    // (Int.MIN_VALUE..Int.MAX_VALUE) overflowed the Int span negative —
    // repeat(negative) crashes — and an uncapped span would try to
    // compose millions of week rows from one bad cache entry.
    // Whole calendar month, not the listed span: a partial parse missing
    // the head or tail shrank the grid so the month looked like it began
    // or ended mid-month; the missing days now pad as blank cells.
    val first = fullMonthRange(month.days.minOf { it.day }).first
    val span = fullMonthRange(month.days.maxOf { it.day }).last.toLong() - first.toLong() + 1L
    return ((sundayIndex(first) + span + 6L) / 7L).coerceIn(1L, 6L).toInt()
}

private val WEEKDAYS = listOf("S", "M", "T", "W", "T", "F", "S")

@Composable
fun WeekdayHeader(modifier: Modifier = Modifier) {
    // Single-letter heads are visual only; each day cell names its full date.
    Row(modifier.fillMaxWidth().clearAndSetSemantics { }) {
        WEEKDAYS.forEach {
            Text(
                it,
                Modifier.weight(1f),
                style = MaterialTheme.typography.labelMediumSemiBold,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = TextAlign.Center,
            )
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun MonthGrid(month: CalendarMonth, today: Int, selected: Int?, onDay: (CalendarDay) -> Unit, modifier: Modifier = Modifier) {
    if (month.days.isEmpty()) return
    // Place by epoch day, not list position: missing or duplicated days in a
    // partial parse leave a blank cell instead of shifting the month.
    val byDay = remember(month) { month.days.associateBy { it.day } }
    // From the 1st even when a partial parse dropped the head of the
    // month (weeksIn pads the same way); missing days stay blank.
    val first = remember(month) { fullMonthRange(month.days.minOf { it.day }).first }
    val lead = sundayIndex(first)
    val todayShape = MaterialShapes.Cookie9Sided.toShape()
    Column(modifier.fillMaxWidth()) {
        repeat(weeksIn(month)) { week ->
            Row(Modifier.fillMaxWidth()) {
                repeat(7) { col ->
                    // Long: first - lead wraps for a corrupt Int.MIN_VALUE day.
                    val dayValue = first.toLong() - lead + week * 7L + col
                    val day = dayValue.takeIf { it in Int.MIN_VALUE.toLong()..Int.MAX_VALUE.toLong() }
                        ?.let { byDay[it.toInt()] }
                    Box(Modifier.weight(1f).height(CELL_HEIGHT), Alignment.Center) {
                        if (day != null) {
                            val mark = band(day)
                            // Neighbour lookup in Long too: (dayValue + 1).toInt()
                            // wraps Int.MAX_VALUE + 1 onto Int.MIN_VALUE's cell.
                            fun bandAt(v: Long) = band(
                                v.takeIf { it in Int.MIN_VALUE.toLong()..Int.MAX_VALUE.toLong() }
                                    ?.let { byDay[it.toInt()] },
                            )
                            val runStart = col == 0 || bandAt(dayValue - 1) != mark
                            val runEnd = col == 6 || bandAt(dayValue + 1) != mark
                            DayCell(day, mark, runStart, runEnd, day.day == today, day.day < today, day.day == selected, todayShape, onDay)
                        }
                    }
                }
            }
        }
    }
}

private fun band(day: CalendarDay?): CalendarMark? = day?.mark?.takeUnless { it == CalendarMark.CLASSES }

@Composable
private fun DayCell(
    day: CalendarDay,
    mark: CalendarMark?,
    runStart: Boolean,
    runEnd: Boolean,
    isToday: Boolean,
    past: Boolean,
    selected: Boolean,
    todayShape: Shape,
    onDay: (CalendarDay) -> Unit,
) {
    val scheme = MaterialTheme.colorScheme
    val tones = AppTheme.tones
    val tone = mark?.let { markTone(it) }
    val filled = mark != null && tone != null && !hollow(mark)
    val off = day.mark == CalendarMark.HOLIDAY || day.mark == CalendarMark.NO_CLASSES
    val pastAlpha = if (past) 0.55f else 1f
    val label = remember(day.day, day.title, day.label, day.mark, isToday) {
        // Screen readers get the mark too: a coloured holiday/exam cell with a blank
        // printed title must not read as an ordinary day. The full label
        // (what DayLine shows) comes before the bare mark name, so a day
        // whose title drifted blank still says what it is.
        val said = day.title.takeIf { it.isNotBlank() }?.let { displayTitle(it) }
            ?: day.label.takeIf { it.isNotBlank() }?.let { displayTitle(it) }
            ?: day.mark?.takeUnless { it == CalendarMark.CLASSES }?.let { markLabel(it) }
        // No "selected" here: the semantics property below already
        // announces it, and naming it in the description too made
        // TalkBack say it twice.
        listOfNotNull(
            formatDay(day.day, "EEEE d MMMM"),
            "today".takeIf { isToday },
            said,
        ).joinToString(", ")
    }
    // From the epoch day, like the cell's position and TalkBack date: a
    // plausible-but-drifted date string ("…-15" on the 16th) must not
    // print a different day number than the cell it sits in.
    val dayNumber = "${dayOfMonth(day.day)}"
    Box(
        Modifier.fillMaxWidth().height(BAND_HEIGHT)
            .testTag("calendar.day.${day.date}")
            // No on-click label: it would repeat the content description.
            .tappable({ onDay(day) }, null, Role.Button)
            .semantics(mergeDescendants = true) {
                contentDescription = label
                this.selected = selected
            }
            .then(
                if (tone == null) Modifier
                else Modifier.clipToBounds().drawBehind {
                    // One rounded rect per cell; a side that continues the run reaches past the
                    // clip, so only the run's ends show their corners.
                    val (roundLeft, roundRight) = if (layoutDirection == LayoutDirection.Ltr) runStart to runEnd else runEnd to runStart
                    val stroke = if (filled) 0f else 1.5.dp.toPx()
                    val radius = BAND_HEIGHT.toPx() / 2
                    val left = if (roundLeft) stroke / 2 else -radius * 2
                    val right = if (roundRight) size.width - stroke / 2 else size.width + radius * 2
                    drawRoundRect(
                        (if (filled) tone.subtle else tone.base).copy(alpha = pastAlpha),
                        Offset(left, stroke / 2),
                        Size(right - left, size.height - stroke),
                        CornerRadius(radius - stroke / 2),
                        style = if (filled) Fill else Stroke(stroke),
                    )
                },
            ),
        Alignment.Center,
    ) {
        val baseColor = when {
            isToday -> scheme.onPrimary
            filled -> tone.onSubtle
            off || past -> scheme.onSurfaceVariant
            else -> scheme.onSurface
        }
        val textColor = if (tone != null && past && !isToday) baseColor.copy(alpha = pastAlpha) else baseColor
        Box(
            Modifier.size(36.dp)
                .then(if (isToday) Modifier.background(scheme.primary, todayShape) else Modifier)
                .then(if (selected) Modifier.border(2.dp, tones.accent, MaterialTheme.shapes.medium) else Modifier),
            Alignment.Center,
        ) {
            Text(
                dayNumber,
                style = MaterialTheme.typography.bodyMedium.nums(
                    fontWeight = if (isToday) FontWeight.Bold else FontWeight.Medium,
                    color = textColor,
                ),
            )
        }
    }
}
