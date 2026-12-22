package mitaoemate.features.grades

import androidx.compose.animation.core.*
import androidx.compose.ui.graphics.*
import mitaoemate.ui.Motion
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import mitaoemate.ui.AppTheme
import mitaoemate.ui.nums
import mitaoemate.ui.system.isReducedMotion

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun GpaTrend(points: List<Pair<String, Double>>, modifier: Modifier = Modifier) {
    // A trend needs at least two finite points on the 0–10 scale; anything
    // else (empty, single, NaN, out-of-range drift) draws nothing rather
    // than crashing on minOf or dividing by a zero/NaN scale below.
    // Out-of-range points are dropped, not clamped: clamping relabelled
    // a drift GPA of 100 as a real 10.00 point (and -5 as 0.00).
    val pts = points.filter { it.second.isFinite() && it.second in 0.0..10.0 }
    if (pts.size < 2) return
    val accent = AppTheme.tones.accent
    val hole = AppTheme.tones.accentTone.subtle
    val valueStyle = MaterialTheme.typography.labelMedium.nums(fontWeight = FontWeight.Bold, color = MaterialTheme.colorScheme.onSurface)
    val measurer: TextMeasurer = rememberTextMeasurer()
    // Reduced motion draws the finished trend at once, like the shell.
    val reduced = isReducedMotion()
    val play = remember { !trendDrawn && !reduced }
    val draw = remember { Animatable(if (play) 0f else 1f) }
    val halo = remember { Animatable(if (play) 0f else 1f) }
    LaunchedEffect(Unit) {
        if (!play) return@LaunchedEffect
        trendDrawn = true
        draw.animateTo(1f, tween(Motion.DRAW, easing = EaseOutQuint))
        halo.animateTo(1f, tween(Motion.LINGER, easing = EaseOutQuint))
    }
    // Keep a real scale even when every point sits on a boundary (all 10s
    // or all 0s): hi - lo is the divisor for every point's height.
    var lo = (pts.minOf { it.second } - 0.5).coerceIn(0.0, 10.0)
    var hi = (pts.maxOf { it.second } + 0.3).coerceIn(0.0, 10.0)
    if (hi - lo < 0.3) {
        hi = minOf(10.0, lo + 0.3)
        lo = maxOf(0.0, hi - 0.3)
    }
    Column(
        // Merged: the description already reads every session and value, so
        // the axis labels below must not be separate TalkBack stops.
        modifier.fillMaxWidth().testTag("grades.trend").semantics(mergeDescendants = true) {
            contentDescription = pts.joinToString(", ") { "${it.first} ${it.second.fixed2()}" }
        },
    ) {
        Canvas(Modifier.fillMaxWidth().height(96.dp)) {
            val top = 30.dp.toPx()
            // 10dp footroom: the last point's hole is 8.5dp in radius, so
            // an 8dp margin clipped it flat when the GPA sat at 0.
            val chart = size.height - top - 10.dp.toPx()
            val step = size.width / pts.size
            // Axis labels are a Row (reversed in RTL); Canvas x is physical, so mirror
            // points or each label sits under the wrong session.
            val rtl = layoutDirection == LayoutDirection.Rtl
            val at = pts.mapIndexed { i, (_, gpa) ->
                val cx = if (rtl) size.width - step * (i + 0.5f) else step * (i + 0.5f)
                Offset(cx, top + chart * (1 - ((gpa - lo) / (hi - lo)).toFloat()))
            }
            fun popped(i: Int) = ((draw.value - i.toFloat() / maxOf(1, pts.lastIndex) * (1 - DOT_LEAD)) / DOT_LEAD).coerceIn(0f, 1f)
            fun Path.through() = at.forEachIndexed { i, p -> if (i == 0) moveTo(p.x, p.y) else lineTo(p.x, p.y) }
            val line = Path().apply { through() }
            val area = Path().apply {
                through()
                lineTo(at.last().x, size.height)
                lineTo(at.first().x, size.height)
                close()
            }
            drawPath(area, accent.copy(alpha = 0.12f * ((draw.value - 0.5f) / 0.5f).coerceIn(0f, 1f)))
            val drawn = if (draw.value >= 1f) line else Path().also { out ->
                val measure = PathMeasure().apply { setPath(line, false) }
                measure.getSegment(0f, measure.length * draw.value, out, true)
            }
            drawPath(drawn, accent, style = Stroke(3.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round))
            at.forEachIndexed { i, p ->
                val shown = popped(i)
                if (shown <= 0f) return@forEachIndexed
                val r = (if (i == at.lastIndex) 7 else 5).dp.toPx() * EaseOutBack.transform(shown)
                if (i == at.lastIndex && halo.value in 0.001f..0.999f) {
                    drawCircle(accent.copy(alpha = 0.5f * (1 - halo.value)), r * (1 + 2 * halo.value), p, style = Stroke(2.dp.toPx()))
                }
                drawCircle(hole, r + 1.5.dp.toPx(), p)
                drawCircle(accent, r, p)
                val label = measurer.measure(pts[i].second.fixed2(), valueStyle)
                // Clamp inside the canvas: with many sessions the first and
                // last labels would otherwise centre past the edges and clip.
                val labelX = (p.x - label.size.width / 2f).coerceIn(0f, maxOf(0f, size.width - label.size.width))
                val labelY = maxOf(0f, p.y - r - 6.dp.toPx() - label.size.height)
                drawText(label, topLeft = Offset(labelX, labelY), alpha = shown)
            }
        }
        Row(Modifier.fillMaxWidth()) {
            pts.forEach { (session, _) ->
                Text(session, Modifier.weight(1f), style = MaterialTheme.typography.labelSmall, color = AppTheme.tones.accentTone.onSubtle, textAlign = TextAlign.Center, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

private var trendDrawn = false

private const val DOT_LEAD = 0.15f
