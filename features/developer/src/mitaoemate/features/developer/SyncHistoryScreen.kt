package mitaoemate.features.developer

import kotlinx.coroutines.delay
import mitaoemate.data.attempt
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import mitaoemate.data.DAY_MS
import mitaoemate.data.Settings
import mitaoemate.observability.Inspector
import mitaoemate.data.epochDayOf
import mitaoemate.data.minuteOf
import mitaoemate.core.StepState
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Page
import mitaoemate.ui.SYNC_HISTORY
import mitaoemate.ui.clock
import mitaoemate.ui.formatDay
import mitaoemate.ui.is24Hour
import mitaoemate.ui.rememberNow

/**
 * User-facing (Settings -> Notifications), deliberately NOT behind
 * [DeveloperGate] like the Inspector/Flow screens in this module: it shows
 * only background-sync run summaries, never raw log lines, and its run rows
 * hide the Inspector "Details" link in release (see RunDetails).
 */
@Composable
fun SyncHistoryScreen(
    nextRunAt: suspend () -> Long?,
    setting: @Composable (@Composable ColumnScope.(on: Boolean) -> Unit) -> Unit,
) {
    // allRuns directly, not rememberAllRuns(older = true): that falls back to
    // this session's recent runs while the full history reads, and a partial
    // list with no background run in it read here as "None yet" / "No checks
    // yet" until the older checks landed. Null until the whole history is in.
    val all by Inspector.allRuns.collectAsState()
    val runs = remember(all) { all?.filter { it.isBackgroundSync } }
    val unfolded = remember { mutableStateListOf<String>() }
    val s = Settings.current
    // Ticking, so Today/Yesterday and the progress bar do not freeze while open.
    val now by rememberNow(60_000)
    // Re-asked every minute too: asked only on the settings, a next-check
    // time that passes (or a null while offline) would stay frozen on screen
    // for as long as it stays open. The old value shows until the answer lands.
    // The flag beside it keeps "not asked yet" apart from an answered null:
    // conflated, the first query read as "Once the phone is online".
    // A throwing query keeps the old answer: orNull conflated it with an
    // answered null, flashing "Once the phone is online" on a failure. But
    // the kept answer is tagged with the settings it was asked under:
    // produceState keeps its value across a key change, so untagged, a
    // sync-hours change showed the previous interval's next check (forever,
    // if the new query kept failing). The minute tick keeps the same tag,
    // so its failure still keeps the old answer.
    // Re-asked in a loop, not by keying produceState on the minute tick:
    // a key change cancels the in-flight producer, so a nextRunAt slower
    // than a minute was cancelled and restarted every tick and never
    // answered. The loop re-asks a minute after each answer lands.
    val nextAnswer by produceState<NextAnswer?>(null, s.backgroundSync, s.syncHours) {
        while (true) {
            val answer = attempt { nextRunAt() }
            if (answer.isSuccess) value = NextAnswer(s.backgroundSync, s.syncHours, answer.getOrNull())
            delay(60_000)
        }
    }
    val nextState = nextStateFor(nextAnswer, s.backgroundSync, s.syncHours)
    val next = nextState.second
    // By start time, not list position: allRuns is log runs then saved
    // runs, so a newer saved check sits behind an older log one and
    // firstOrNull named the older as the last check.
    val last = runs?.filter { isFinishedCheck(it.running, it.waiting, it.startT, Inspector.startedAt) }?.maxByOrNull { it.startT }
    val card = AppTheme.colors.card
    val h24 = is24Hour()
    Page("Sync history", SYNC_HISTORY) { padding ->
        LazyColumn(contentPadding = padding, verticalArrangement = Arrangement.spacedBy(RUN_GAP)) {
            item("setting") {
                setting { on ->
                    Row(Modifier.padding(top = 8.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        // runs == null is still loading, not "no check ever":
                        // saying None yet there flashed a false empty state.
                        SyncStat("Last check", "sync.last", last?.let { atText(it.startT, h24, now) } ?: if (runs == null) "Loading…" else "None yet", last?.steps?.lastOrNull()?.let { s -> lastStepNote(s.state, s.label, s.reason) })
                        if (on) SyncStat("Next check", "sync.next", next?.let { atText(it, h24, now) } ?: if (nextState.first) "Once the phone is online" else "Loading…", null)
                    }
                    val done = if (on) syncProgress(last?.startT, next, now) else null
                    if (done != null) {
                        LinearProgressIndicator({ done }, Modifier.fillMaxWidth().padding(top = 12.dp).testTag("sync.progress"), drawStopIndicator = {})
                    }
                }
            }
            runItems(runs, Int.MAX_VALUE, card, inset = 16.dp, empty = "No checks yet", unfolded = unfolded)
        }
    }
}

@Composable
private fun RowScope.SyncStat(label: String, tag: String, value: String, note: String?) {
    val scheme = MaterialTheme.colorScheme
    Column(Modifier.weight(1f).background(AppTheme.colors.card, AppTheme.shapes.inset).testTag(tag).padding(horizontal = 12.dp, vertical = 11.dp)) {
        Text(label, style = MaterialTheme.typography.labelMedium, color = scheme.onSurfaceVariant)
        Text(value, style = MaterialTheme.typography.titleSmall, color = scheme.onSurface)
        note?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = scheme.onSurfaceVariant) }
    }
}

/**
 * The last step as the Last-check note. A skipped step's reason is nullable
 * (saved history can carry none, and a bare "skipped: " line gives an empty
 * one): interpolating it raw printed "Skipped: null" / "Skipped: ".
 */
internal fun lastStepNote(state: StepState, label: String, reason: String?): String =
    if (state != StepState.SKIPPED) label
    else reason?.takeIf { it.isNotBlank() }?.let { "Skipped: $it" } ?: "Skipped"

internal fun atText(t: Long, h24: Boolean, now: Long): String {
    // Clamp to the Int epoch-day range epochDayOf/formatDay speak, as
    // relativeTime does: a torn log's startT near a Long extreme overflowed
    // `t + offset`, truncated the day Int, and could wrap the day difference
    // onto Today/Tomorrow for a stamp nowhere near either.
    val limit = Int.MAX_VALUE.toLong() * DAY_MS
    val tc = t.coerceIn(-limit, limit)
    val day = epochDayOf(tc)
    val today = epochDayOf(now.coerceIn(-limit, limit))
    val name = when (day.toLong() - today) {
        0L -> "Today"
        1L -> "Tomorrow"
        -1L -> "Yesterday"
        // Year once it is not this year's: a last check from a previous
        // year read as a recent "Mon 5 Jan" with nothing to date it.
        else -> if (formatDay(day, "yyyy") == formatDay(today, "yyyy")) formatDay(day, "EEE d MMM")
        else formatDay(day, "EEE d MMM yyyy")
    }
    return "$name ${clock(minuteOf(tc), h24)}"
}

/** Elapsed share of the last-to-next interval, clamped; null when there is no sane interval. */
internal fun syncProgress(from: Long?, to: Long?, now: Long): Float? {
    if (from == null || to == null || to <= from) return null
    if (now <= from) return 0f
    if (now >= to) return 1f
    // Double differences: Long subtraction wraps for an interval spanning the
    // extremes (a torn log's startT against a real next-run time), which
    // flipped the bar instead of clamping it.
    return ((now.toDouble() - from.toDouble()) / (to.toDouble() - from.toDouble())).toFloat().coerceIn(0f, 1f)
}

/**
 * A check that has had its chance: finished, or started before this process
 * and still reading running/waiting in saved history (the app was closed
 * under it — it will never finish, so excluding it would hide the most
 * recent check forever). A running/waiting run of this process has not
 * checked yet.
 */
internal fun isFinishedCheck(running: Boolean, waiting: Boolean, startT: Long, startedAt: Long): Boolean =
    !(running || waiting) || startT < startedAt

/** A next-check answer and the settings it was asked under; null [at] is an answered "no wake queued". */
internal class NextAnswer(val backgroundSync: Boolean, val syncHours: Int, val at: Long?)

/**
 * (asked, at) for the current settings: an answer asked under other settings
 * is not this screen's answer yet, so it reads as still loading, never as
 * the previous interval's next check.
 */
internal fun nextStateFor(answer: NextAnswer?, backgroundSync: Boolean, syncHours: Int): Pair<Boolean, Long?> =
    if (answer != null && answer.backgroundSync == backgroundSync && answer.syncHours == syncHours) true to answer.at
    else false to null
