package mitaoemate.features.timetable

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.*
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.*
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import mitaoemate.core.ClassKind
import mitaoemate.core.ClassSlot
import mitaoemate.ui.AppTheme

@Composable
fun DayBar(slots: List<ClassSlot>, minuteNow: Int?, modifier: Modifier = Modifier, span: Pair<Int, Int>? = null) {
    val scheme = MaterialTheme.colorScheme
    val tones = AppTheme.tones
    if (slots.isEmpty() && span == null) return
    val start = span?.first ?: slots.minOf { it.start }
    val end = span?.second ?: slots.maxOf { it.end }
    val length = (end.toLong() - start).coerceIn(1, 24 * 60).toInt()
    Canvas(modifier.fillMaxWidth().height(12.dp)) {
        // Timeline starts at the start edge: right in RTL (Canvas x is physical).
        val rtl = layoutDirection == LayoutDirection.Rtl
        fun x(minute: Int) = ((minute.toLong() - start) / length.toFloat()).coerceIn(0f, 1f) * size.width
        fun mx(minute: Int) = if (rtl) size.width - x(minute) else x(minute)
        val h = 6.dp.toPx()
        val top = (size.height - h) / 2
        val r = CornerRadius(h / 2)
        drawRoundRect(scheme.surfaceContainerHighest, Offset(0f, top + h / 2 - 1.dp.toPx()), Size(size.width, 2.dp.toPx()), CornerRadius(1.dp.toPx()))
        for (slot in slots) {
            // Reversed/zero drift paints no segment, and a slot wholly
            // outside the span must not leave a minimum-width segment
            // clamped onto the bar's edge as if it met there.
            if (slot.end <= slot.start || slot.end <= start || slot.start >= end) continue
            val tone = if (slot.kind == ClassKind.LAB) tones.lab else tones.accentTone
            val width = maxOf(h, x(slot.end) - x(slot.start) - 2.dp.toPx()).coerceAtMost(size.width)
            // A minimum-width segment at the day's edge must stay inside the bar, not paint past it.
            val left = (if (rtl) size.width - x(slot.end) + 1.dp.toPx() else x(slot.start) + 1.dp.toPx())
                .coerceIn(0f, maxOf(0f, size.width - width))
            drawRoundRect(if (minuteNow == null) tone.base else tone.subtle, Offset(left, top), Size(width, h), r)
            if (minuteNow != null && minuteNow > slot.start) {
                val done = if (slot.end > slot.start) {
                    ((minuteNow.toLong() - slot.start) / (slot.end.toLong() - slot.start)).toFloat().coerceIn(0f, 1f)
                } else {
                    1f
                }
                if (rtl) {
                    clipRect(left = left + width * (1f - done)) { drawRoundRect(tone.base, Offset(left, top), Size(width, h), r) }
                } else {
                    clipRect(right = left + width * done) { drawRoundRect(tone.base, Offset(left, top), Size(width, h), r) }
                }
            }
        }
        if (minuteNow != null && minuteNow in start..end) {
            drawRoundRect(scheme.onSurface, Offset((mx(minuteNow) - 1.5.dp.toPx()).coerceIn(0f, maxOf(0f, size.width - 3.dp.toPx())), 0f), Size(3.dp.toPx(), size.height), CornerRadius(1.5.dp.toPx()))
        }
    }
}
