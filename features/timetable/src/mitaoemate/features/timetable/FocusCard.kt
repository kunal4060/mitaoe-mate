package mitaoemate.features.timetable

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import mitaoemate.core.AttendanceCourse
import mitaoemate.core.DayClass
import mitaoemate.data.istSecond
import mitaoemate.ui.AppTheme
import mitaoemate.ui.StatusChip
import mitaoemate.ui.flashOnChange
import mitaoemate.ui.tappable
import mitaoemate.ui.Tone
import mitaoemate.ui.clock
import mitaoemate.ui.compactMinutes
import mitaoemate.ui.dayLabel
import mitaoemate.ui.formatMinutes
import mitaoemate.ui.nums
import mitaoemate.ui.rememberNow

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun FocusCard(
    d: AgendaDay,
    today: Int,
    attendance: List<AttendanceCourse>,
    h24: Boolean,
    onOpen: (DayClass) -> Unit,
    insights: Boolean = true,
    onBoundary: () -> Unit = {},
) {
    val c = d.current ?: d.next ?: return
    val s = c.slot
    val live = d.current != null
    val scheme = MaterialTheme.colorScheme
    val tones = AppTheme.tones
    val container = when {
        live -> tones.accent
        d.isToday -> tones.accentTone.subtle
        else -> scheme.surfaceContainerLow
    }
    val content = when {
        live -> tones.onAccent
        d.isToday -> tones.accentTone.onSubtle
        else -> scheme.onSurface
    }
    val secondary = if (d.isToday) content.copy(alpha = 0.82f) else scheme.onSurfaceVariant
    val labFat = c in d.labFats
    Card(
        // Press scale + haptic via tappable, as the other cards;
        // Card(onClick) alone is ripple-only. The flash marks the
        // Now/Next rollover when the hero's class changes under it.
        modifier = Modifier
            .fillMaxWidth()
            .flashOnChange(listOf(c.slot.code, c.slot.start, live), AppTheme.shapes.extraLargeIncreased, tones.accent)
            .tappable({ onOpen(c) }, slotTitle(s), Role.Button, haptic = true, pressedScale = 0.98f)
            .testTag("timetable.focus"),
        shape = AppTheme.shapes.extraLargeIncreased,
        colors = CardDefaults.cardColors(containerColor = container, contentColor = content),
    ) {
        Column(Modifier.padding(20.dp)) {
            val label = when {
                live -> "Now"
                !d.isToday -> "First class · ${dayLabel(d.day.day, today)}"
                d.beforeFirst -> "First class"
                else -> "Next"
            }
            if (live) StatusChip(label, Tone(tones.accent, tones.onAccent, tones.accent)) else StatusChip(label, tones.accentTone, solid = d.isToday)
            Spacer(Modifier.height(10.dp))
            Row(verticalAlignment = Alignment.Top) {
                Column(Modifier.weight(1f)) {
                    Text(slotTitle(s), style = MaterialTheme.typography.headlineSmallEmphasized, maxLines = 3, overflow = TextOverflow.Ellipsis)
                    Spacer(Modifier.height(4.dp))
                    Text(
                        // Long maths, capped at a day: extreme drift ends overflowed Int
                        // (a negative duration) or printed a multi-week class length.
                        "${clock(s.start, h24)} – ${clock(s.end, h24)}" +
                            (s.end.toLong() - s.start).takeIf { it in 1L..24L * 60 }?.let { " · ${formatMinutes(it.toInt())}" }.orEmpty(),
                        style = MaterialTheme.typography.bodyMedium.nums(),
                        color = secondary,
                    )
                    if (s.faculty.isNotBlank()) {
                        Text(s.faculty, style = MaterialTheme.typography.bodyMedium, color = secondary, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                    val last = insights && d.isLastClass(c)
                    val clash = insights && c in d.clashes
                    if (labFat || last || clash) {
                        Spacer(Modifier.height(10.dp))
                        ClassTags(labFat = labFat, lastClass = last, clash = clash)
                    }
                    // A Lab FAT doesn't count towards attendance.
                    val record = if (!insights || labFat) null else attendance.forSlot(s)
                    if (record != null) {
                        Spacer(Modifier.height(10.dp))
                        // On the accent fills the pill sits on the surface, so its tone stays readable.
                        AttendancePill(record, if (d.isToday) Modifier.background(scheme.surface, AppTheme.shapes.pill).padding(start = 6.dp, end = 9.dp, top = 3.dp, bottom = 3.dp) else Modifier)
                    }
                }
                if (s.room.isNotBlank() || s.block.isNotBlank()) {
                    Spacer(Modifier.width(12.dp))
                    RoomTile(
                        s.room,
                        s.block,
                        fill = when {
                            live -> tones.onAccent
                            d.isToday -> scheme.surface
                            else -> scheme.surfaceContainerHighest
                        },
                        onFill = if (live) tones.accent else content,
                        size = if (live) 92.dp else 84.dp,
                        blockColor = secondary,
                    )
                }
            }
            if (d.isToday) {
                Spacer(Modifier.height(16.dp))
                Countdown(if (live) s.end else s.start, ends = live, onReached = onBoundary)
            }
            if (live) {
                Spacer(Modifier.height(12.dp))
                // Read in the draw lambda only: the line moves each second without recomposing.
                val now = rememberNow(1_000)
                LinearWavyProgressIndicator(
                    progress = { liveClassProgress(s.start, s.end, istSecond(now.value)) },
                    modifier = Modifier.fillMaxWidth().testTag("timetable.progress"),
                    color = content,
                    trackColor = content.copy(alpha = 0.24f),
                )
                d.next?.let { n -> UpNext(n, d.minuteNow, h24, content) { onOpen(n) } }
            }
        }
    }
}

/**
 * Fraction of a live class elapsed at [secondOfDay] (IST), clamped
 * to 0..1; a non-positive span reads complete. Long duration: an
 * extreme drift end overflowed the Int subtraction and pinned the
 * bar at 0 for a live class.
 */
internal fun liveClassProgress(startMin: Int, endMin: Int, secondOfDay: Int): Float {
    val duration = endMin.toLong() - startMin
    if (duration <= 0) return 1f
    return ((secondOfDay / 60f - startMin) / duration.toFloat()).coerceIn(0f, 1f)
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun UpNext(c: DayClass, minuteNow: Int, h24: Boolean, content: Color, onOpen: () -> Unit) {
    val gap = c.slot.start - minuteNow
    Spacer(Modifier.height(14.dp))
    Row(
        Modifier
            .fillMaxWidth()
            .clip(AppTheme.shapes.largeIncreased)
            .background(content.copy(alpha = 0.12f))
            .tappable(onOpen, "Open ${slotTitle(c.slot)}", Role.Button, haptic = true, pressedScale = 0.98f)
            .testTag("timetable.focus.next")
            .padding(horizontal = 14.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text("Up next", style = MaterialTheme.typography.labelMedium)
            Text(slotTitle(c.slot), style = MaterialTheme.typography.titleSmallEmphasized, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(
                listOfNotNull(
                    clock(c.slot.start, h24),
                    c.slot.room.takeIf { it.isNotBlank() }?.let { "Room $it" },
                    c.slot.block.takeIf { it.isNotBlank() && !it.trim().equals(c.slot.room.trim(), ignoreCase = true) },
                ).joinToString(" · "),
                style = MaterialTheme.typography.bodySmall.nums(), maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
        }
        Spacer(Modifier.width(8.dp))
        Text(if (gap <= 0) "now" else "in ${compactMinutes(gap.coerceAtMost(24 * 60))}", style = MaterialTheme.typography.labelLargeEmphasized.nums())
    }
}
