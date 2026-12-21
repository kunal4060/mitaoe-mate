package mitaoemate.ui

import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/**
 * Corner shape for item [i] of a connected group of [count]: outer corners on the group's
 * ends, inner corners where items meet. A lone item (or a degenerate count/index from a
 * list that just emptied) is all outer corners instead of a half-inner shape.
 */
fun connected(i: Int, count: Int, outer: Dp, inner: Dp, vertical: Boolean = false): RoundedCornerShape {
    // A NaN/∞ radius crashes layout when the shape is measured.
    fun Dp.safe() = if (value.isFinite()) coerceAtLeast(0.dp) else 0.dp
    val safeOuter = outer.safe()
    val safeInner = inner.safe()
    if (count <= 1) return RoundedCornerShape(safeOuter)
    val index = i.coerceIn(0, count - 1)
    val start = if (index == 0) safeOuter else safeInner
    val end = if (index == count - 1) safeOuter else safeInner
    return if (vertical) RoundedCornerShape(start, start, end, end) else RoundedCornerShape(start, end, end, start)
}
