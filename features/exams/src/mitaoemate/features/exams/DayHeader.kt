package mitaoemate.features.exams

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Space
import mitaoemate.ui.Tone
import mitaoemate.ui.formatDay
import mitaoemate.ui.nums

/**
 * Day heading over one printed date, Vitap Mate's `DayHeader`
 * geometry exactly: row padded 2dp / [Space.md] / 2dp / [Space.xs],
 * the 46×50dp-minimum [DateBlock], [Space.md] gap, uppercase
 * `titleSmallEmphasized` date, and the muted "$count exams" tail
 * when the day holds more than one sitting.
 *
 * Content is the printed date only. A strict ISO date
 * (`YYYY-MM-DD`, the bridge's parseable form) earns the Vitap
 * block: weekday and day-of-month are calendar-exact derivations
 * of that printed date, never a timezone conversion, so nothing
 * can shift. Any other printed text renders verbatim in the same
 * row with no block and no weekday — a raw ERP date must not gain
 * an invented weekday. Vitap's Today/Tomorrow/"In N days" chip
 * and its proximity tones are not carried over: they read the
 * clock, not the printed record, so the tone stays the accent
 * (Vitap's default branch) for every day.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun DayHeader(date: String, count: Int, modifier: Modifier = Modifier) {
    val tone = AppTheme.tones.accentTone
    val scheme = MaterialTheme.colorScheme
    val parts = examDayParts(date)
    Row(
        modifier.fillMaxWidth()
            .padding(start = 2.dp, top = Space.md, end = 2.dp, bottom = Space.xs)
            .testTag("exams.day.$date"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (parts != null) {
            DateBlock(parts, tone)
            Spacer(Modifier.width(Space.md))
            Text(parts.title.uppercase(), style = MaterialTheme.typography.titleSmallEmphasized.nums())
            Spacer(Modifier.weight(1f))
        } else {
            Text(
                date.uppercase(),
                Modifier.weight(1f),
                style = MaterialTheme.typography.titleSmallEmphasized.nums(),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        if (count > 1) {
            Text("$count exams", style = MaterialTheme.typography.labelMedium, color = scheme.onSurfaceVariant)
        }
    }
}

/** Vitap `DateBlock`: tone-subtle `shapes.large` block, weekday over day number. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun DateBlock(parts: ExamDayParts, tone: Tone, modifier: Modifier = Modifier) {
    Column(
        modifier.widthIn(min = 46.dp).heightIn(min = 50.dp)
            .background(tone.subtle, AppTheme.shapes.large)
            .padding(horizontal = 6.dp, vertical = 4.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(parts.weekday.uppercase(), style = MaterialTheme.typography.labelSmall, color = tone.onSubtle)
        Text(
            parts.dayOfMonth,
            style = MaterialTheme.typography.titleMediumEmphasized.nums(),
            color = tone.onSubtle,
        )
    }
}

/** The three printed-date pieces [DayHeader] renders; see [examDayParts]. */
internal data class ExamDayParts(
    val weekday: String,
    val dayOfMonth: String,
    val title: String,
)

private val ISO_DATE = Regex("""(\d{4})-(\d{2})-(\d{2})""")
private val DAYS_IN_MONTH = intArrayOf(31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31)

/**
 * [ExamDayParts] for a strict, calendar-valid ISO date, else null
 * (the caller then shows the printed text verbatim). Validation is
 * real calendar validation — `2027-02-30` is raw text, not a date
 * to normalise into March — and the epoch day is Hinnant's
 * days-from-civil, the exact inverse of the design system's
 * `formatDay`, so the weekday shown is the printed date's own.
 */
internal fun examDayParts(date: String): ExamDayParts? {
    val match = ISO_DATE.matchEntire(date.trim()) ?: return null
    val (year, month, day) = match.destructured.toList().map { it.toInt() }
    if (month !in 1..12) return null
    val leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
    val maxDay = if (month == 2 && leap) 29 else DAYS_IN_MONTH[month - 1]
    if (day !in 1..maxDay) return null
    val epochDay = daysFromCivil(year, month, day)
    return ExamDayParts(
        weekday = formatDay(epochDay, "EEE"),
        dayOfMonth = formatDay(epochDay, "d"),
        title = formatDay(epochDay, "EEE d MMM"),
    )
}

/** Howard Hinnant's days_from_civil: proleptic Gregorian epoch day. */
private fun daysFromCivil(yearIn: Int, month: Int, day: Int): Int {
    val year = if (month <= 2) yearIn - 1 else yearIn
    val era = (if (year >= 0) year else year - 399) / 400
    val yoe = year - era * 400
    val mp = if (month > 2) month - 3 else month + 9
    val doy = (153 * mp + 2) / 5 + day - 1
    val doe = yoe * 365 + yoe / 4 - yoe / 100 + doy
    return era * 146097 + doe - 719468
}
