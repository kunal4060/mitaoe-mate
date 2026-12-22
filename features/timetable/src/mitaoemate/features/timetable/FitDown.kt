package mitaoemate.features.timetable

import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.layout
import androidx.compose.ui.unit.Constraints
import kotlin.math.roundToInt

/** Lays content out at natural width and scales down (never up) to fit; [end] aligns right. */
fun Modifier.fitDown(end: Boolean = false): Modifier = layout { measurable, constraints ->
    val p = measurable.measure(constraints.copy(minWidth = 0, maxWidth = Constraints.Infinity))
    val scale = if (constraints.hasBoundedWidth && p.width > constraints.maxWidth) constraints.maxWidth / p.width.toFloat() else 1f
    // The reported size stays inside the incoming constraints: rounding
    // could land a pixel past maxWidth, and a parent-imposed minimum
    // (minWidth/minHeight) must not be under-reported.
    val w = (p.width * scale).roundToInt()
        .coerceIn(constraints.minWidth, if (constraints.hasBoundedWidth) constraints.maxWidth else Int.MAX_VALUE)
    val h = (p.height * scale).roundToInt()
        .coerceIn(constraints.minHeight, if (constraints.hasBoundedHeight) constraints.maxHeight else Int.MAX_VALUE)
    layout(w, h) {
        if (scale >= 1f) {
            p.placeRelative(0, 0)
        } else {
            p.placeWithLayer(0, 0) {
                scaleX = scale
                scaleY = scale
                transformOrigin = androidx.compose.ui.graphics.TransformOrigin(if (end) 1f else 0f, 0f)
                translationX = if (end) (w - p.width).toFloat() else 0f
            }
        }
    }
}
