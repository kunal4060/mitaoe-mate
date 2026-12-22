package mitaoemate.features.attendance

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.graphics.*
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.*
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.withContext
import mitaoemate.core.AttendanceCourse
import mitaoemate.core.AttendancePlan
import mitaoemate.core.attendanceThreshold
import mitaoemate.data.AppCore
import mitaoemate.data.attempt
import mitaoemate.observability.flow
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Space
import mitaoemate.ui.Tone
import mitaoemate.ui.connected
import mitaoemate.ui.nums

@Composable
internal fun rememberOutlook(key: Any?): Map<String, AttendancePlan> {
    // Key-tagged: produceState keeps its old value across a key change,
    // so an untagged map would pair the previous data's plan (left, to
    // spare, not-posted) with the refreshed courses until the IO read
    // lands — numbers from two different snapshots on one card.
    val loaded by produceState<Pair<Any?, Map<String, AttendancePlan>>?>(null, key) {
        value = key to withContext(Dispatchers.IO) {
            attempt { flow("attendance.outlook") { id -> AppCore.await().attendanceOutlook(id) } }.getOrDefault(emptyList())
        }.let { plans ->
            // First wins, like every distinctBy reading of a drifted
            // list here: associate{} kept the last duplicate plan.
            buildMap { for (plan in plans) if (plan.key !in this) put(plan.key, plan.plan) }
        }
    }
    return loaded?.takeIf { it.first == key }?.second ?: emptyMap()
}

/**
 * The one definition every attendance surface shares: "left" is classes still
 * to come; classes already held but not posted yet are not left. "Open" adds
 * those not-posted classes back, because must-attend / can-miss / max are
 * worked out over left + not posted (their outcome is still unknown).
 */
internal val AttendancePlan.left: Int get() = upcoming
// Saturating, like the core's plan maths: a drifted unposted count near
// Int.MAX_VALUE must not wrap open negative and hide the outlook cells.
// Each term clamps at 0 first: a drifted negative upcoming/unposted is
// none of that kind, never a subtraction from the other kind (16 left
// with unposted -1 is 16 open, not 15; the calculator's must + can-miss
// split this figure beside the "16 left" it prints).
internal val AttendancePlan.open: Int
    get() = (upcoming.coerceAtLeast(0).toLong() + unposted.coerceAtLeast(0))
        .coerceAtMost(Int.MAX_VALUE.toLong()).toInt()

/**
 * The outlook's spare/needed cell as (count, label), count null for the
 * "short of" reading. Must-attend and can-miss split [open], so a drifted
 * figure past it cannot print as-is: needing more than every open class
 * is the short-of reading the core encodes as a null must-attend, and
 * can-miss caps at open rather than promising misses that don't exist.
 */
internal fun outlookSpare(
    showSkip: Boolean,
    safe: Boolean,
    mustAttend: Int?,
    canMiss: Int,
    open: Int,
    threshold: Int,
): Pair<String?, String>? {
    if (!showSkip) return null
    // A drifted negative open is no open classes, not a bar every
    // must-attend clears into "short of"; the threshold printed is a
    // percent, so it clamps like every other percent here.
    val openCount = open.coerceAtLeast(0)
    val must = mustAttend?.coerceAtLeast(0)
    return when {
        must == null || must > openCount -> null to "short of ${threshold.coerceIn(0, 100)}%"
        // Below by the reported figure but the counts already finish
        // at the target: "0 needed" says nothing, spare does.
        !safe && must > 0 -> "$must" to "needed"
        else -> "${canMiss.coerceIn(0, openCount)}" to "to spare"
    }
}

/**
 * Best finish as a whole percent, cut not rounded, from the plan's own
 * counts in exact integer arithmetic: flooring the core's float
 * `bestPercent` can read a just-under-75% finish as "75% max" beside a
 * "short of 75%" cell. Null when nothing is held or open (no finish).
 */
internal val AttendancePlan.bestLabel: String?
    get() {
        val open = open.toLong()
        val total = held.coerceAtLeast(0).toLong() + open
        if (total <= 0) return null
        val best = (attended.coerceAtLeast(0).toLong() + open) * 100 / total
        return "${best.coerceIn(0, 100)}%"
    }

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun OutlookLine(course: AttendanceCourse, plan: AttendancePlan, showSkip: Boolean, tone: Tone, modifier: Modifier = Modifier) {
    val scheme = MaterialTheme.colorScheme
    val threshold = remember { attendanceThreshold() }
    val open = plan.open
    // A drifted negative upcoming/must/can-miss must not print "-5 left"
    // beside the not-posted count that kept open above zero.
    val left = plan.left.coerceAtLeast(0)
    // A blank horizon is no horizon: "left till " names nothing.
    val untilName = plan.until?.let { examDisplayName(it) }?.takeIf { it.isNotBlank() }
    val until = untilName?.let { "left till $it" } ?: "left"
    // Debarred outranks Safe: no "to spare" beside a Debarred pill
    // (the needed/short-of reading below the line still shows).
    val spare = outlookSpare(showSkip && !(course.debarred && course.safe), course.safe, plan.mustAttend, plan.canMiss, open, threshold)
    val best = plan.bestLabel ?: "–"
    // Single-sentence TalkBack description for the outlook cells.
    val sentence = when {
        open > 0 -> listOfNotNull(
            "$left $until",
            "${plan.unposted} not posted".takeIf { plan.unposted > 0 },
            spare?.let { (n, what) -> listOfNotNull(n, what).joinToString(" ") },
            "$best max",
        ).joinToString("  ·  ")
        untilName == null -> "No classes left this semester"
        else -> "No classes before $untilName"
    }
    Row(
        modifier.fillMaxWidth().height(IntrinsicSize.Min).testTag("attendance.course.${course.key}.outlook").clearAndSetSemantics { contentDescription = sentence },
        horizontalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        if (open == 0) {
            Cell(Modifier.weight(1f), AppTheme.shapes.large, scheme.surfaceContainer) {
                Text(sentence, style = MaterialTheme.typography.labelLarge.nums(), color = scheme.onSurfaceVariant, textAlign = TextAlign.Center)
            }
            return@Row
        }
        val count = if (spare != null) 3 else 2
        val outer = AppTheme.shapes.cornerRadius(16.dp)
        val inner = AppTheme.shapes.cornerRadius(6.dp)
        Cell(Modifier.weight(1.35f), connected(0, count, outer, inner), scheme.surfaceContainer) {
            Value(AnnotatedString("$left"), scheme.onSurface)
            Key(until, scheme.onSurfaceVariant)
        }
        spare?.let { (n, what) ->
            val alert = n == null
            Cell(Modifier.weight(1f), connected(1, count, outer, inner), if (alert) tone.subtle else scheme.surfaceContainer) {
                if (alert) Value(AnnotatedString(what), tone.onSubtle, MaterialTheme.typography.labelLargeEmphasized)
                else {
                    Value(AnnotatedString(n), scheme.onSurface)
                    Key(what, scheme.onSurfaceVariant)
                }
            }
        }
        Cell(Modifier.weight(1f), connected(count - 1, count, outer, inner), scheme.surfaceContainer) {
            Value(AnnotatedString(best), scheme.onSurface)
            Key("max", scheme.onSurfaceVariant)
        }
    }
}

@Composable
private fun Cell(modifier: Modifier, shape: Shape, fill: Color, content: @Composable ColumnScope.() -> Unit) = Column(
    modifier.fillMaxHeight().background(fill, shape).padding(horizontal = Space.xs, vertical = Space.sm),
    verticalArrangement = Arrangement.Center,
    horizontalAlignment = Alignment.CenterHorizontally,
    content = content,
)

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Value(text: AnnotatedString, color: Color, style: TextStyle = MaterialTheme.typography.titleSmallEmphasized.copy(fontWeight = FontWeight.Bold)) =
    Text(text, style = style.nums(), color = color, maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center)

@Composable
private fun Key(text: String, color: Color) =
    Text(text, style = MaterialTheme.typography.labelSmall, color = color, maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center)
