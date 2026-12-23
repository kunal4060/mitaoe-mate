package mitaoemate.features.timetable

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.dp
import kotlin.math.floor
import kotlin.math.roundToInt
import mitaoemate.core.AttendanceCourse
import mitaoemate.data.Settings
import mitaoemate.ui.AppTheme
import mitaoemate.ui.RollingText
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
 * The percent figure the timetable shows, before formatting: ERP's printed
 * percent when ERP printed one, else the app-computed percent (the producer's
 * [AttendanceCourse.percent] is already that fallback). Null when there is no
 * honest figure: no counted class yet, or both figures absent/non-finite in
 * drifted core data. Shared by the pill, the class sheet's box and the watch
 * list, so all three read the same figure.
 */
internal fun displayedPercent(c: AttendanceCourse): Double? =
    if (noClassesYet(c)) null
    else c.reportedPercent?.takeIf { it.isFinite() } ?: c.percent.takeIf { it.isFinite() }

/** True when [displayedPercent] is the app's computed figure, not ERP's print. */
internal fun isComputedPercent(c: AttendanceCourse): Boolean =
    displayedPercent(c) != null && c.reportedPercent?.isFinite() != true

/**
 * Percent digits at the figure's own precision, or null when absent (the
 * surfaces print "–"). An ERP-printed percent keeps ERP's precision
 * (89.23% stays "89.23", never rounded to "89"; trailing zeros ERP did not
 * print are not invented, so 85.0 reads "85"). Four decimals are kept, not
 * two: rounding to hundredths turned an ERP-printed 74.996 into "75"
 * beside a "need N" hint, crossing the line the figure itself sits below,
 * and four decimals is the most the f32 bridge value can honestly carry
 * (89.23 arrives as 89.230003… and still reads "89.23"). The
 * computed fallback is a whole percent, floored so an estimate never
 * overstates attendance or rounds across the 75% line (74.6% is "74% est.",
 * never "75% est." beside a "need N" hint); [percentLabel] marks it estimated.
 * Either figure clamps to 0–100 like the ring: a drifted 140 / -5 must not
 * print as "140%" / "-5%" beside a ring that shows 100% / 0%.
 */
internal fun percentDigits(c: AttendanceCourse): String? {
    val value = displayedPercent(c)?.coerceIn(0.0, 100.0) ?: return null
    if (isComputedPercent(c)) return "${floor(value + 1e-9).toInt()}"
    val tenThousandths = (value * 10_000).roundToInt()
    val whole = tenThousandths / 10_000
    val fraction = (tenThousandths % 10_000).toString().padStart(4, '0').trimEnd('0')
    return if (fraction.isEmpty()) "$whole" else "$whole.$fraction"
}

/**
 * The pill/watch percent as printed: ERP's figure verbatim ("89.23%"), the
 * computed figure labelled as the estimate it is ("85% est."), or "–" when
 * neither exists. A computed percent must never sit in ERP's place unmarked.
 */
internal fun percentLabel(c: AttendanceCourse): String =
    percentDigits(c)?.let { if (isComputedPercent(c)) "$it% est." else "$it%" } ?: "–"

/**
 * Ring fill in 0..1 from the same figure [percentLabel] prints; a non-finite
 * or out-of-range percent never reaches the indicator raw, and no counted
 * class ([noClassesYet]) is an empty ring — never a partial arc around the
 * "–" from a corrupt nonzero percent.
 */
internal fun progressFraction(c: AttendanceCourse): Float =
    displayedPercent(c)?.let { (it / 100).toFloat().coerceIn(0f, 1f) } ?: 0f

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
    // ERP's figure verbatim, a computed figure labelled "est.", or "–" when
    // neither exists — never the producer's placeholder 0%.
    val percent = percentLabel(record)
    // Spoken form of the same figure: "89.23% attendance", or the computed
    // one named as estimated rather than read out as "85% est. attendance".
    val spoken = percentDigits(record)?.let {
        if (isComputedPercent(record)) "$it% attendance, estimated" else "$it% attendance"
    }
    // Debarred is a status, not skip advice: it shows even with skip advice off.
    val skips = hint && (record.debarred || Settings.current.effectiveSkipAdvice())
    Row(
        modifier.clearAndSetSemantics {
            contentDescription = when {
                record.debarred && noClasses -> "Debarred, no classes yet"
                record.debarred -> spoken?.let { "$it, debarred" } ?: "Debarred"
                noClasses -> "No classes yet"
                spoken == null -> "Attendance percentage unavailable${if (skips) ", ${skipHint(record)}" else ""}"
                else -> "$spoken${if (skips) ", ${skipHint(record)}" else ""}"
            }
        },
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        // Ring eases to a refreshed percent; the figure rolls with it.
        val ring by animateFloatAsState(
            progressFraction(record),
            MaterialTheme.motionScheme.slowSpatialSpec(),
            label = "pill.ring",
        )
        CircularProgressIndicator(
            progress = { ring },
            modifier = Modifier.size(14.dp),
            color = tone.base,
            trackColor = tone.subtle,
            strokeWidth = 2.5.dp,
            gapSize = 0.dp,
        )
        RollingText(percent, style = MaterialTheme.typography.labelMediumEmphasized.nums(), color = tone.onSubtle)
        if (skips) {
            Text(skipHint(record), style = MaterialTheme.typography.labelSmall.nums(), color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, softWrap = false)
        }
    }
}
