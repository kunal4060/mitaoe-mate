package mitaoemate.features.timetable

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Coffee
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.AppTheme
import mitaoemate.ui.clock
import mitaoemate.ui.compactMinutes
import mitaoemate.ui.nums

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun GapRow(
    previousEnd: Int,
    nextStart: Int,
    isNow: Boolean,
    done: Boolean,
    minuteNow: Int,
    h24: Boolean,
    timeWidth: Dp = timeColumnWidth(h24),
) {
    val scheme = MaterialTheme.colorScheme
    val color = if (isNow) scheme.primary else scheme.onSurfaceVariant
    val rail = if (done) AppTheme.tones.accent else scheme.outlineVariant
    // Long maths capped at a day: extreme drift times overflowed Int and
    // printed a gap of thousands of hours (or wrapped to a plausible one).
    val length = if (isNow) "${compactMinutes((nextStart.toLong() - minuteNow).coerceIn(0L, 24L * 60).toInt())} left" else compactMinutes((nextStart.toLong() - previousEnd).coerceIn(0L, 24L * 60).toInt())
    Row(
        Modifier
            .fillMaxWidth()
            .drawBehind {
                // Padding start is the right edge in RTL; drawBehind x is physical.
                val fromStart = (timeWidth + RailGap + RailX).toPx()
                val x = if (layoutDirection == LayoutDirection.Rtl) size.width - fromStart else fromStart
                val dash = PathEffect.dashPathEffect(floatArrayOf(3.dp.toPx(), 4.dp.toPx()))
                drawLine(rail, Offset(x, 0f), Offset(x, size.height), 2.dp.toPx(), pathEffect = dash)
            }
            .padding(start = timeWidth + RailGap, end = 16.dp)
            .testTag("timetable.gap.$previousEnd"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.width(Rail).padding(vertical = 9.dp)) {
            // offset(x) is layout-direction aware: RailX-10 centres on the rail in LTR and RTL alike;
            // flipping it for RTL (as if offset were physical) put the icon 4dp off the rail.
            Box(Modifier.offset(x = RailX - 10.dp).size(20.dp).background(scheme.surface, AppTheme.shapes.pill), Alignment.Center) {
                Icon(Lucide.Coffee, null, Modifier.size(14.dp), tint = color)
            }
        }
        Spacer(Modifier.width(14.dp))
        Text(
            buildAnnotatedString {
                withStyle(SpanStyle(fontWeight = FontWeight.W600, color = if (isNow) color else scheme.onSurface)) { append("Free until ${clock(nextStart, h24)}") }
                append("  ·  $length")
            },
            Modifier.weight(1f, fill = false),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            style = MaterialTheme.typography.bodyMedium.nums(),
            color = color,
        )
    }
}
