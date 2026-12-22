package mitaoemate.themes.cyberpunk

import androidx.compose.runtime.Immutable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Outline
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import mitaoemate.ui.system.BadgeRole

/** Minor corner cut as a fraction of the major cut on asymmetric HUD frames. */
private const val ASYM_MINOR = 0.4f

/** How far a 45° chamfer moves along each axis when its edge is offset inward by 1px (√2 − 1). */
private const val CHAMFER_INSET = 0.414f

/** cos(45°): unit step along a chamfer edge or its normal. */
private const val DIAG = 0.7071f

internal const val ALPHA_EPS = 0.005f

internal fun majorCut(width: Float, height: Float, cutPx: Float): Float {
    // coerceIn passes NaN through (every comparison is false), so non-finite inputs
    // must fall back explicitly or the path is built from NaN coordinates.
    val maxCut = (minOf(width, height) * 0.5f).takeIf { it.isFinite() }?.coerceAtLeast(0f) ?: 0f
    return if (cutPx.isFinite()) cutPx.coerceIn(0f, maxCut) else 0f
}

internal fun minorCut(major: Float, asymmetric: Boolean): Float =
    if (!major.isFinite() || major <= 0f) 0f else if (asymmetric) major * ASYM_MINOR else major

/**
 * Eight-point 45° chamfered rectangle. Asymmetric frames cut the top-right and bottom-left corners
 * deeper than the top-left and bottom-right, the signature HUD silhouette. [inset] offsets every
 * edge inward (cuts shrink with it) so a centred stroke of width `2 * inset` stays inside the bounds.
 */
fun cyberChamferPath(
    width: Float,
    height: Float,
    cutPx: Float,
    asymmetric: Boolean = false,
    inset: Float = 0f,
): Path {
    val w = if (width.isFinite()) width.coerceAtLeast(0f) else 0f
    val h = if (height.isFinite()) height.coerceAtLeast(0f) else 0f
    val major = majorCut(w, h, cutPx)
    val minor = minorCut(major, asymmetric)
    // An inset past half the short side would invert the path (r < l); clamp it.
    val safeInset = if (inset.isFinite()) inset.coerceIn(0f, minOf(w, h) * 0.5f) else 0f
    var big = (major - safeInset * CHAMFER_INSET).coerceAtLeast(0f)
    var small = (minor - safeInset * CHAMFER_INSET).coerceAtLeast(0f)
    // The inner box shrinks by 2*inset per side while each cut shrinks by only
    // CHAMFER_INSET*inset, so past a modest inset big + small outgrows the inner
    // width/height and the edge segments reverse (the progress bar's clip at the
    // default bevel: cut = barH/2, inset = 2.5dp on a 10dp bar). Scale both cuts
    // down together — keeping the asymmetry ratio — so every point stays inside
    // the inset box and no segment runs backwards.
    val inner = minOf(w, h) - safeInset * 2f
    if (big + small > inner) {
        val scale = if (inner > 0f) inner / (big + small) else 0f
        big *= scale
        small *= scale
    }
    val l = safeInset
    val t = safeInset
    val r = w - safeInset
    val b = h - safeInset
    return Path().apply {
        moveTo(l + small, t)
        lineTo(r - big, t)
        lineTo(r, t + big)
        lineTo(r, b - small)
        lineTo(r - small, b)
        lineTo(l + big, b)
        lineTo(l, b - big)
        lineTo(l, t + small)
        close()
    }
}

/** Parallelogram leaning right by [skew]: bottom edge starts at [x], top edge at `x + skew`. */
internal fun parallelogram(x: Float, y: Float, width: Float, height: Float, skew: Float): Path {
    // A non-finite coordinate would hand the canvas a NaN path; draw nothing instead.
    // Finite inputs can still overflow to an infinite corner (x + skew + width), and
    // a negative extent (a bar cell computed from a too-small size) painted a reversed
    // bar over its neighbour instead of nothing.
    if (!x.isFinite() || !y.isFinite() || !width.isFinite() || !height.isFinite() || !skew.isFinite()) return Path()
    if (width <= 0f || height <= 0f) return Path()
    if (!(x + skew).isFinite() || !(x + skew + width).isFinite() ||
        !(x + width).isFinite() || !(y + height).isFinite()
    ) return Path()
    return Path().apply {
        moveTo(x + skew, y)
        lineTo(x + skew + width, y)
        lineTo(x + width, y + height)
        lineTo(x, y + height)
        close()
    }
}

internal fun diamondPath(cx: Float, cy: Float, r: Float): Path {
    // As parallelogram: finite inputs can overflow to an infinite corner, and a
    // negative radius drew the same diamond as its absolute value instead of nothing.
    if (!cx.isFinite() || !cy.isFinite() || !r.isFinite() || r <= 0f) return Path()
    if (!(cx + r).isFinite() || !(cx - r).isFinite() || !(cy + r).isFinite() || !(cy - r).isFinite()) return Path()
    return Path().apply {
        moveTo(cx, cy - r)
        lineTo(cx + r, cy)
        lineTo(cx, cy + r)
        lineTo(cx - r, cy)
        close()
    }
}

/** Compose [Shape] backed by [cyberChamferPath]; used for HUD panels, buttons and icon badges. */
@Immutable
data class CyberChamferShape(val bevelDp: Dp, val asymmetric: Boolean = false) : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline {
        val cut = with(density) { bevelDp.toPx() }
        // NaN fails `cut < 0.5f`, so a non-finite bevel must fall back explicitly.
        if (!cut.isFinite() || cut < 0.5f) return Outline.Rectangle(sanitizedRect(size))
        return Outline.Generic(cyberChamferPath(size.width, size.height, cut, asymmetric))
    }
}

/** Regular-ish octagon readout for hero and metric badges; [cutFraction] of the short side per corner. */
@Immutable
data class CyberOctagonShape(val cutFraction: Float = 0.3f) : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline {
        // coerceIn passes NaN through; a NaN fraction is no cut, not a NaN path.
        val fraction = if (cutFraction.isFinite()) cutFraction.coerceIn(0f, 0.5f) else 0f
        val cut = minOf(size.width, size.height) * fraction
        if (!cut.isFinite() || cut < 0.5f) return Outline.Rectangle(sanitizedRect(size))
        return Outline.Generic(cyberChamferPath(size.width, size.height, cut))
    }
}

/** [size] as a rect with non-finite/negative extents floored to empty. */
private fun sanitizedRect(size: Size): Rect = Rect(
    0f,
    0f,
    if (size.width.isFinite()) size.width.coerceAtLeast(0f) else 0f,
    if (size.height.isFinite()) size.height.coerceAtLeast(0f) else 0f,
)

internal fun cyberBadgeShape(role: BadgeRole, t: CyberTuning): Shape = when (role) {
    BadgeRole.Icon -> CyberChamferShape(t.cut(5f), asymmetric = true)
    BadgeRole.Hero, BadgeRole.Status, BadgeRole.Avatar, BadgeRole.Watermark -> CyberOctagonShape(octFraction(t.bevel))
}

/** Cut in px matching [cyberBadgeShape] so rims and reticles trace the clip exactly. */
internal fun DrawScope.badgeCutPx(role: BadgeRole, t: CyberTuning): Float {
    val raw = if (role == BadgeRole.Icon) t.cut(5f).toPx() else size.minDimension * octFraction(t.bevel)
    // The clip shape clamps its cut to half the short side (majorCut); an unclamped
    // rim cut on a badge smaller than twice the cut traced a deeper chamfer than
    // the clip it was meant to match.
    return majorCut(size.width, size.height, raw)
}

/** Two soft wide strokes under a frame edge: a cheap neon bloom without blur. */
internal fun DrawScope.drawNeonHalo(path: Path, color: Color, rimPx: Float, glow: Float) {
    // NaN fails every <= comparison, so non-finite glow/rim must bail explicitly
    // rather than reach Stroke/Color as NaN; a hot-press glow over 1 clamps alpha.
    // The alpha test is negated for the same reason: a NaN alpha passed
    // `alpha <= ALPHA_EPS` as false and reached drawPath as a NaN-alpha stroke.
    if (!glow.isFinite() || glow <= 0.01f || !(color.alpha > ALPHA_EPS) || !rimPx.isFinite() || rimPx <= 0f) return
    drawPath(path, color.copy(alpha = (color.alpha * 0.10f * glow).coerceIn(0f, 1f)), style = Stroke(width = rimPx * 7f, join = StrokeJoin.Miter))
    drawPath(path, color.copy(alpha = (color.alpha * 0.22f * glow).coerceIn(0f, 1f)), style = Stroke(width = rimPx * 3.2f, join = StrokeJoin.Miter))
}

/**
 * Full HUD frame at the origin: neon bloom, chamfered body, top sheen, crisp inset rim and the
 * top-left / bottom-right L-bracket corner ticks. Shared by [hudFrame] and Canvas-drawn controls.
 */
internal fun DrawScope.drawHudFrame(
    w: Float,
    h: Float,
    fill: Color,
    rim: Color,
    cutPx: Float,
    asymmetric: Boolean,
    rimPx: Float,
    glow: Float,
    tickA: Color = Color.Transparent,
    tickB: Color = Color.Transparent,
    tickLenPx: Float = 0f,
    sheen: Color = Color.Transparent,
) {
    // NaN fails `w < 1f`; a non-finite extent must draw nothing, not a NaN gradient.
    if (!w.isFinite() || !h.isFinite() || w < 1f || h < 1f) return
    val safeRimPx = if (rimPx.isFinite()) rimPx.coerceAtLeast(0f) else 0f
    val body = cyberChamferPath(w, h, cutPx, asymmetric)
    // Bloom first so an opaque body hides its inner half and the glow only spills outward.
    drawNeonHalo(body, rim, safeRimPx, glow)
    if (fill.alpha > ALPHA_EPS) drawPath(body, fill)
    if (sheen.alpha > ALPHA_EPS) {
        drawPath(body, Brush.verticalGradient(listOf(sheen, Color.Transparent), startY = 0f, endY = h * 0.65f))
    }
    if (rim.alpha > ALPHA_EPS && safeRimPx > 0f) {
        drawPath(
            cyberChamferPath(w, h, cutPx, asymmetric, safeRimPx / 2f),
            rim,
            style = Stroke(width = safeRimPx, join = StrokeJoin.Miter),
        )
    }
    if (tickLenPx.isFinite() && tickLenPx > 0f) {
        drawHudTicks(w, h, cutPx, asymmetric, tickLenPx, maxOf(safeRimPx, 1f) * 2f, tickA, tickB, glow)
    }
}

/** Glowing L-brackets that wrap the top-left and bottom-right chamfers. */
internal fun DrawScope.drawHudTicks(
    w: Float,
    h: Float,
    cutPx: Float,
    asymmetric: Boolean,
    lenPx: Float,
    widthPx: Float,
    topLeft: Color,
    bottomRight: Color,
    glow: Float,
) {
    if (!w.isFinite() || !h.isFinite() || !lenPx.isFinite() || !widthPx.isFinite() || widthPx <= 0f) return
    val minor = minorCut(majorCut(w, h, cutPx), asymmetric)
    val i = widthPx / 2f
    val c = (minor - i * CHAMFER_INSET).coerceAtLeast(0f)
    // Also fit inside the frame: i + c + len past the far edge drew the bracket
    // outside the element on a small frame with a wide tick stroke.
    val len = lenPx.coerceAtMost(minOf(minOf(w, h) * 0.4f, (minOf(w, h) - i - c).coerceAtLeast(0f)))
    if (len <= 0f) return
    if (topLeft.alpha > ALPHA_EPS) {
        val p = Path().apply {
            moveTo(i, i + c + len)
            lineTo(i, i + c)
            lineTo(i + c, i)
            lineTo(i + c + len, i)
        }
        drawTick(p, topLeft, widthPx, glow)
    }
    if (bottomRight.alpha > ALPHA_EPS) {
        val p = Path().apply {
            moveTo(w - i, h - i - c - len)
            lineTo(w - i, h - i - c)
            lineTo(w - i - c, h - i)
            lineTo(w - i - c - len, h - i)
        }
        drawTick(p, bottomRight, widthPx, glow)
    }
}

private fun DrawScope.drawTick(path: Path, color: Color, widthPx: Float, glow: Float) {
    if (glow.isFinite() && glow > 0.01f) {
        drawPath(
            path,
            color.copy(alpha = (color.alpha * 0.28f * glow).coerceIn(0f, 1f)),
            style = Stroke(width = widthPx * 3.2f, cap = StrokeCap.Butt, join = StrokeJoin.Miter),
        )
    }
    drawPath(path, color, style = Stroke(width = widthPx, cap = StrokeCap.Butt, join = StrokeJoin.Miter))
}

/**
 * Inner targeting reticles: a short stroke parallel to each chamfer, [gap] px inside it. Top-left
 * and bottom-right take the two accent colours; the other corners echo [first] faintly.
 */
internal fun DrawScope.drawChamferReticles(
    w: Float,
    h: Float,
    cut: Float,
    gap: Float,
    first: Color,
    second: Color,
    widthPx: Float,
) {
    if (!w.isFinite() || !h.isFinite() || !widthPx.isFinite() || widthPx <= 0f) return
    // Clamp to the chamfer the clip actually has (half the short side, as
    // majorCut): an over-large cut put the reticle centres past the middle and
    // across the opposite corners; a NaN cut fails `cut < 6f` and drew NaN lines.
    val safeCut = majorCut(w, h, cut)
    if (safeCut < 6f) return
    // Gap/width were only floored: a gap past the cut put the reticle centre past
    // the middle (painting over the opposite corners or outside the element,
    // which drawBehind does not clip), and a stroke wider than the chamfer
    // painted past its corners. Both clamp to the chamfer they annotate.
    val safeGap = if (gap.isFinite()) gap.coerceIn(0f, safeCut) else 0f
    val safeWidth = widthPx.coerceAtMost(safeCut)
    val len = safeCut * 0.55f
    val faint = first.copy(alpha = first.alpha * 0.35f)
    reticle(0f, 0f, 1f, 1f, safeCut, safeGap, len, first, safeWidth)
    reticle(w, h, -1f, -1f, safeCut, safeGap, len, second, safeWidth)
    reticle(w, 0f, -1f, 1f, safeCut, safeGap, len, faint, safeWidth)
    reticle(0f, h, 1f, -1f, safeCut, safeGap, len, faint, safeWidth)
}

private fun DrawScope.reticle(
    cornerX: Float,
    cornerY: Float,
    sx: Float,
    sy: Float,
    cut: Float,
    gap: Float,
    len: Float,
    color: Color,
    widthPx: Float,
) {
    // Negated: a NaN alpha passed `alpha <= ALPHA_EPS` as false and drew a
    // NaN-alpha line (the faint copy inherits a NaN first alpha the same way).
    if (!(color.alpha > ALPHA_EPS)) return
    val mx = cornerX + sx * (cut / 2f + gap * DIAG)
    val my = cornerY + sy * (cut / 2f + gap * DIAG)
    val dx = sx * DIAG * len / 2f
    val dy = -sy * DIAG * len / 2f
    drawLine(color, Offset(mx - dx, my - dy), Offset(mx + dx, my + dy), widthPx, StrokeCap.Butt)
}

/** Draws [drawHudFrame] behind the element; the bloom may spill a few dp past its bounds. */
internal fun Modifier.hudFrame(
    fill: Color,
    rim: Color,
    cut: Dp,
    asymmetric: Boolean = false,
    rimWidth: Dp = 1.dp,
    glow: Float = 0f,
    tickA: Color = Color.Transparent,
    tickB: Color = Color.Transparent,
    tickLen: Dp = 0.dp,
    sheen: Color = Color.Transparent,
): Modifier = drawBehind {
    drawHudFrame(
        w = size.width,
        h = size.height,
        fill = fill,
        rim = rim,
        cutPx = cut.toPx(),
        asymmetric = asymmetric,
        rimPx = rimWidth.toPx(),
        glow = glow,
        tickA = tickA,
        tickB = tickB,
        tickLenPx = tickLen.toPx(),
        sheen = sheen,
    )
}
