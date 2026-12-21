package mitaoemate.features.timetable

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt
import mitaoemate.core.AttendanceCourse
import mitaoemate.data.Settings
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Tone
import mitaoemate.ui.nums

/**
 * No counted class yet: the producer reads this as safe with canSkip 0 (advice
 * "No classes yet"), which must not surface here as the on-the-line "don't skip".
 * [AttendanceCourse.sessionsHeld] is checked too, so a corrupt cache with a
 * positive total but no counted session gets the same honest reading.
 */
internal fun noClassesYet(c: AttendanceCourse): Boolean = c.total <= 0 || c.sessionsHeld <= 0

/**
 * Rounded percent digits, or null when there is no honest figure: no counted
 * class yet, or a non-finite percent from drifted core data (roundToInt would
 * throw on NaN/Infinity, as the attendance feature's percentLabel guards).
 */
internal fun percentDigits(c: AttendanceCourse): String? =
    // Clamped like progressFraction: a drifted 140 / -5 must not print as "140%" / "-5%"
    // beside a ring that shows 100% / 0%.
    if (noClassesYet(c) || !c.percent.isFinite()) null else "${c.percent.coerceIn(0.0, 100.0).roundToInt()}"

/**
 * Ring fill in 0..1; a non-finite or out-of-range percent never reaches the
 * indicator raw, and no counted class ([noClassesYet]) is an empty ring —
 * never a partial arc around the "–" from a corrupt nonzero percent. Shared
 * by the pill, the class sheet's box and the watch list.
 */
internal fun progressFraction(c: AttendanceCourse): Float =
    if (noClassesYet(c) || !c.percent.isFinite()) 0f else (c.percent / 100).toFloat().coerceIn(0f, 1f)

@Composable
@ReadOnlyComposable
fun toneOf(c: AttendanceCourse): Tone = when {
    // Debarred overrides every standing, even no-classes-yet (the attendance
    // feature's Standing does the same): a debarred course that is also "safe"
    // with skips in hand must never read green.
    c.debarred -> AppTheme.tones.danger
    noClassesYet(c) -> MaterialTheme.colorScheme.run { Tone(outline, surfaceContainerHigh, onSurfaceVariant) }
    !c.safe -> AppTheme.tones.danger
    c.canSkip <= 0 -> AppTheme.tones.warning
    else -> AppTheme.tones.success
}

fun skipHint(c: AttendanceCourse): String = when {
    // Never "skip N" for a debarred course, however safe its percentage looks.
    c.debarred -> "debarred"
    noClassesYet(c) -> "no classes yet"
    // Drifted counts never print raw: "need 0" / "skip -1" are not advice.
    !c.safe -> if (c.mustAttend > 0) "need ${c.mustAttend}" else "don't skip"
    c.canSkip <= 0 -> "don't skip"
    else -> "skip ${c.canSkip}"
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun AttendancePill(record: AttendanceCourse, modifier: Modifier = Modifier, hint: Boolean = true) {
    val tone = toneOf(record)
    val noClasses = noClassesYet(record)
    // No counted class has no percentage: "–", never the producer's placeholder 0%.
    val percent = percentDigits(record)?.let { "$it%" } ?: "–"
    // Debarred is a status, not skip advice: it shows even with skip advice off.
    val skips = hint && (record.debarred || Settings.current.effectiveSkipAdvice())
    Row(
        modifier.clearAndSetSemantics {
            contentDescription = when {
                record.debarred && noClasses -> "Debarred, no classes yet"
                record.debarred -> "$percent attendance, debarred"
                noClasses -> "No classes yet"
                else -> "$percent attendance${if (skips) ", ${skipHint(record)}" else ""}"
            }
        },
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        CircularProgressIndicator(
            progress = { progressFraction(record) },
            modifier = Modifier.size(14.dp),
            color = tone.base,
            trackColor = tone.subtle,
            strokeWidth = 2.5.dp,
            gapSize = 0.dp,
        )
        Text(percent, style = MaterialTheme.typography.labelMediumEmphasized.nums(), color = tone.onSubtle, maxLines = 1, softWrap = false)
        if (skips) {
            Text(skipHint(record), style = MaterialTheme.typography.labelSmall.nums(), color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, softWrap = false)
        }
    }
}
