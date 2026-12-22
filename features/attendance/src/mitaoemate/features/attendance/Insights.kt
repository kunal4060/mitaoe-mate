package mitaoemate.features.attendance

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Flame
import com.composables.icons.lucide.Lucide
import mitaoemate.core.AttendanceDetail
import mitaoemate.ui.AppTheme
import mitaoemate.ui.SectionCard
import mitaoemate.ui.Space
import mitaoemate.ui.Tone
import mitaoemate.ui.connected
import mitaoemate.ui.formatDay
import mitaoemate.ui.nums

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun Insights(detail: AttendanceDetail) {
    val tones = AppTheme.tones
    // Drifted negative counts read as none, not "-2 present"; the posted
    // sum is Long so near-Int.MAX counts cannot wrap it negative and
    // flip the "never missed" logic below.
    val present = detail.present.coerceAtLeast(0)
    val onDuty = detail.onDuty.coerceAtLeast(0)
    val absent = detail.absent.coerceAtLeast(0)
    // A streak is consecutive present/on-duty classes, so it cannot
    // outrun those counts: a drifted streak beside no posted classes
    // must not read "5 in a row · no posted classes yet".
    val streak = minOf(
        detail.streak.coerceAtLeast(0).toLong(),
        present.toLong() + onDuty,
    ).toInt()
    // "Never missed" needs posted classes behind it: all-OTHER history (or
    // an absent count with no last-missed day) must not claim it.
    val posted = present.toLong() + onDuty + absent
    val lastMissed = detail.lastMissed
    val note = listOfNotNull(
        "$streak in a row".takeIf { streak >= 3 },
        when {
            lastMissed != null -> "last missed ${formatDay(lastMissed, "d MMM")}"
            absent > 0 -> "$absent missed"
            posted > 0 -> "never missed"
            else -> "no posted classes yet"
        },
    ).joinToString(" · ").replaceFirstChar { it.uppercase() }
    var shown by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { shown = true }
    val grow by animateFloatAsState(if (shown) 1f else 0f, MaterialTheme.motionScheme.slowSpatialSpec())
    // Labelled by source: these counts tally the date-wise history
    // rows, so they can differ from ERP's Absent/OD columns above.
    SectionCard(
        Modifier.fillMaxWidth().testTag("attendance.detail.insights"),
        title = "Class history",
        shape = AppTheme.shapes.extraLargeIncreased,
    ) {
        val parts = listOf(present to tones.success.base, onDuty to tones.accentTone.base, absent to tones.danger.base).filter { it.first > 0 }
        val outer = AppTheme.shapes.cornerRadius(9.dp)
        val inner = AppTheme.shapes.cornerRadius(4.dp)
        // Neutral track behind the segments, so an all-OTHER history (no
        // segments) still shows a bar instead of an 18dp blank.
        Box(
            Modifier.fillMaxWidth().height(18.dp)
                .background(MaterialTheme.colorScheme.surfaceContainerHighest, connected(0, 1, outer, inner)),
        ) {
            Row(Modifier.fillMaxWidth(grow.coerceIn(0.01f, 1f)).fillMaxHeight(), horizontalArrangement = Arrangement.spacedBy(3.dp)) {
                parts.forEachIndexed { i, (count, color) ->
                    Box(Modifier.weight(count.toFloat()).fillMaxHeight().background(color, connected(i, parts.size, outer, inner)))
                }
            }
        }
        Row(Modifier.padding(top = Space.md)) {
            Counts(Modifier.weight(1f), present to "present" to tones.success, onDuty to "on duty" to tones.accentTone)
            Counts(Modifier, absent to "absent" to tones.danger)
        }
        HorizontalDivider(Modifier.padding(top = Space.md), color = MaterialTheme.colorScheme.outlineVariant)
        Row(Modifier.padding(top = Space.md), verticalAlignment = Alignment.CenterVertically) {
            Icon(Lucide.Flame, null, Modifier.size(16.dp), tint = tones.success.base)
            Text(
                buildAnnotatedString {
                    val bold = if (streak >= 3) "$streak in a row".length else 0
                    withStyle(SpanStyle(fontWeight = FontWeight.Bold, color = MaterialTheme.colorScheme.onSurface)) { append(note.take(bold)) }
                    append(note.drop(bold))
                },
                Modifier.padding(start = Space.sm),
                style = MaterialTheme.typography.bodySmall.nums(),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun Counts(modifier: Modifier, vararg parts: Pair<Pair<Int, String>, Tone>) = Text(
    buildAnnotatedString {
        parts.forEachIndexed { i, (part, tone) ->
            if (i > 0) append("  ·  ")
            withStyle(SpanStyle(fontWeight = FontWeight.Bold, color = tone.onSubtle)) { append("${part.first}") }
            append(" ${part.second}")
        }
    },
    modifier,
    style = MaterialTheme.typography.bodyMedium.nums(),
    color = MaterialTheme.colorScheme.onSurfaceVariant,
)
