package mitaoemate.features.timetable

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.*
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.dp
import mitaoemate.data.istSecond
import mitaoemate.ui.RollingText
import mitaoemate.ui.nums
import mitaoemate.ui.rememberNow

/**
 * Seconds until today's [targetMinute] (India time), never negative. The target is
 * clamped to the day first: a drifted end past midnight (or an extreme value, whose
 * `* 60` would overflow Int and read as already reached) counts to midnight, as
 * [mitaoemate.ui.clock] wraps the displayed time and the weekly grid clamps geometry.
 */
internal fun countdownSeconds(targetMinute: Int, istSecond: Int): Int =
    (targetMinute.coerceIn(0, 24 * 60) * 60 - istSecond.coerceIn(0, 24 * 3600 - 1)).coerceAtLeast(0)

/**
 * "12:05 until it ends" (or starts, unless [ends]) to today's [targetMinute] (India time), large.
 * Ticks once a second on its own, so only this text recomposes, not the agenda.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun Countdown(targetMinute: Int, ends: Boolean, modifier: Modifier = Modifier, onReached: () -> Unit = {}) {
    val latestOnReached by rememberUpdatedState(onReached)
    val seconds = countdownSeconds(targetMinute, istSecond(rememberNow(1_000).value))
    LaunchedEffect(targetMinute, ends, seconds == 0) {
        if (seconds == 0) latestOnReached()
    }
    val h = seconds / 3600
    val m = seconds % 3600 / 60
    val s = seconds % 60
    val mm = m.toString().padStart(2, '0')
    val ss = s.toString().padStart(2, '0')
    val value = if (h > 0) "$h:$mm:$ss" else "$m:$ss"
    val prefix = if (ends) "Ends in" else "Starts in"
    // Spoken form must match the ticking value: truncating to whole minutes announced
    // "0 minutes" for the last 59 seconds and "1 minutes" at 90 seconds.
    val spoken = listOfNotNull(
        if (h > 0) "$h ${if (h == 1) "hour" else "hours"}" else null,
        if (m > 0) "$m ${if (m == 1) "minute" else "minutes"}" else null,
        if (s > 0 || (h == 0 && m == 0)) "$s ${if (s == 1) "second" else "seconds"}" else null,
    ).joinToString(" ")
    Row(
        // fitDown: at a large font scale "1:23:45 until it starts" measured
        // wider than the card and clipped instead of shrinking to fit.
        modifier.testTag("timetable.countdown").clearAndSetSemantics { contentDescription = "$prefix $spoken" }.fitDown(),
        verticalAlignment = Alignment.Bottom,
    ) {
        // Per-digit roll as the seconds tick, the RollingText signature
        // the attendance/marks figures already use.
        RollingText(value, Modifier.alignByBaseline(), style = MaterialTheme.typography.displayMediumEmphasized.nums())
        Spacer(Modifier.width(8.dp))
        Text(if (ends) "until it ends" else "until it starts", Modifier.alignByBaseline(), maxLines = 1, style = MaterialTheme.typography.titleSmall)
    }
}
