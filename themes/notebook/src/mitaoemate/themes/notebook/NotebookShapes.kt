package mitaoemate.themes.notebook

import androidx.compose.runtime.Immutable
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Outline
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin

/** Cubic handle ratio that makes a quarter Bézier read as a circular corner. */
private const val KAPPA = 0.5523f

/**
 * A sheet of paper: gently rounded corners, with the top-right corner folded back as a dog-ear
 * when [dogEar] is non-zero. The fold itself is painted by [PaperContainerImpl].
 */
@Immutable
data class NotebookPaperShape(
    val corner: Dp = 8.dp,
    val dogEar: Dp = 0.dp,
) : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline {
        val w = size.width
        val h = size.height
        if (!w.isFinite() || !h.isFinite() || w <= 0f || h <= 0f) return Outline.Generic(Path())
        val limit = minOf(w, h) / 2f
        // NaN Dp passes coerceIn and would poison every path coordinate.
        val r = if (corner.value.isFinite()) with(density) { corner.toPx() }.coerceIn(0f, limit) else 0f
        val ear = if (dogEar.value.isFinite()) with(density) { dogEar.toPx() }.coerceIn(0f, limit) else 0f
        return Outline.Generic(paperPath(w, h, r, ear, layoutDirection == LayoutDirection.Rtl))
    }
}

/**
 * Builds the paper outline; the dog-ear replaces the top end corner (top-right in LTR,
 * top-left in RTL) with a diagonal cut, so the fold mirrors with the layout direction.
 */
internal fun paperPath(w: Float, h: Float, r: Float, ear: Float, rtl: Boolean = false): Path {
    val k = r * KAPPA
    val path = Path()
    if (!rtl) {
        path.moveTo(r, 0f)
        if (ear > 0f) {
            path.lineTo(w - ear, 0f)
            path.lineTo(w, ear)
        } else {
            path.lineTo(w - r, 0f)
            path.cubicTo(w - r + k, 0f, w, r - k, w, r)
        }
        path.lineTo(w, h - r)
        path.cubicTo(w, h - r + k, w - r + k, h, w - r, h)
        path.lineTo(r, h)
        path.cubicTo(r - k, h, 0f, h - r + k, 0f, h - r)
        path.lineTo(0f, r)
        path.cubicTo(0f, r - k, r - k, 0f, r, 0f)
    } else {
        path.moveTo(w - r, 0f)
        if (ear > 0f) {
            path.lineTo(ear, 0f)
            path.lineTo(0f, ear)
        } else {
            path.lineTo(r, 0f)
            path.cubicTo(r - k, 0f, 0f, r - k, 0f, r)
        }
        path.lineTo(0f, h - r)
        path.cubicTo(0f, h - r + k, r - k, h, r, h)
        path.lineTo(w - r, h)
        path.cubicTo(w - r + k, h, w, h - r + k, w, h - r)
        path.lineTo(w, r)
        path.cubicTo(w, r - k, w - r + k, 0f, w - r, 0f)
    }
    path.close()
    return path
}

/**
 * Inked rubber-stamp seal: a circle (or ellipse) whose rim ripples into [lobes] soft scallops,
 * shallow enough that centred figures like `100%` keep their room.
 */
@Immutable
data class RubberStampShape(
    val lobes: Int = 16,
    val depth: Float = 0.055f,
) : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline =
        // Cap lobes: steps = lobes * 10 overflows/hangs on an unbounded count.
        Outline.Generic(stampPath(size, lobes.coerceIn(6, 64), if (depth.isFinite()) depth.coerceIn(0f, 0.2f) else 0.055f))
}

internal val DefaultRubberStampShape = RubberStampShape()

private fun stampPath(size: Size, lobes: Int, depth: Float): Path {
    val path = Path()
    if (!size.width.isFinite() || !size.height.isFinite() || size.minDimension <= 0f) return path
    val cx = size.width / 2f
    val cy = size.height / 2f
    val steps = lobes * 10
    val twoPi = (2.0 * PI).toFloat()
    val start = (-PI / 2.0).toFloat()
    for (i in 0 until steps) {
        val a = start + twoPi * i / steps
        // Lobe peaks sit on the unit circle so the seal never exceeds its layout bounds.
        val s = 1f - depth * (0.5f - 0.5f * cos(lobes * (a - start)))
        val x = cx + cx * s * cos(a)
        val y = cy + cy * s * sin(a)
        if (i == 0) path.moveTo(x, y) else path.lineTo(x, y)
    }
    path.close()
    return path
}
