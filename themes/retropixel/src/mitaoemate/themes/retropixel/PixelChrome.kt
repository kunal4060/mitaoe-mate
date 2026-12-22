package mitaoemate.themes.retropixel

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt

private const val ICON_SHADOW_ALPHA = 0.22f

// Odd so the dash starts and ends on a lit pixel and sits centred.
private const val DITHER_CELLS = 11

/**
 * Icon with a hard, zero-blur 1dp ink drop-shadow behind it, like a sprite printed on a cartridge
 * label. The offset snaps to whole device pixels so the shadow edge stays crisp.
 */
@Composable
internal fun PixelShadowIcon(icon: ImageVector, contentDescription: String?, modifier: Modifier, tint: Color) {
    val scheme = MaterialTheme.colorScheme
    // A black shadow on a pure-black OLED surface is invisible; the pack's
    // surface hard shadow already swaps to the primary there.
    val ink = when {
        scheme.surface.luminance() < 0.005f -> scheme.primary
        scheme.surface.luminance() < 0.5f -> Color.Black
        else -> scheme.onSurface
    }
    // matchParentSize children do not size the Box: without a size in the
    // caller's modifier the icon would collapse to 0dp instead of Icon's
    // 24dp default that every other pack's ThemedIcon keeps.
    Box(modifier.defaultMinSize(minWidth = 24.dp, minHeight = 24.dp), propagateMinConstraints = true) {
        // Shadow follows the tint's alpha: a faded/hidden icon must not leave a solid shadow.
        if (tint.alpha > 0.01f) {
            Icon(
                icon,
                contentDescription = null,
                modifier = Modifier.matchParentSize().offset {
                    val px = 1.dp.roundToPx().coerceAtLeast(1)
                    IntOffset(px, px)
                },
                tint = ink.copy(alpha = ICON_SHADOW_ALPHA * tint.alpha.coerceIn(0f, 1f)),
            )
        }
        Icon(icon, contentDescription, Modifier.matchParentSize(), tint = tint)
    }
}

/**
 * 8-bit header rule under the top bar: a 2dp ink line, a stepped hard shadow row beneath it,
 * accent/ink/accent corner ticks at both ends and a dithered accent dash in the centre.
 */
@Composable
internal fun PixelTopBarRule(modifier: Modifier) {
    val scheme = MaterialTheme.colorScheme
    val dark = scheme.surface.luminance() < 0.5f
    val ink = pixelInkBorder(scheme, dark).copy(alpha = 0.9f)
    val accent = scheme.primary
    val shade = (if (dark) Color.Black else scheme.onSurface).copy(alpha = if (dark) 0.34f else 0.10f)
    val dither = accent.copy(alpha = 0.6f)
    Canvas(modifier.fillMaxWidth().height(4.dp)) {
        val u = 2.dp.toPx().roundToInt().toFloat().coerceAtLeast(1f)
        val w = size.width
        // An unbounded width would send the dither start and end ticks to
        // infinity; the Nothing header rule guards the same case.
        if (!w.isFinite() || w < u * 8f) return@Canvas
        val cell = Size(u, u)

        drawRect(ink, Offset.Zero, Size(w, u))
        // Shadow steps in by the tick run so the rule reads as a raised pixel ledge.
        drawRect(shade, Offset(u * 3f, u), Size(w - u * 6f, u))
        repeat(3) { i ->
            val c = if (i % 2 == 0) accent else ink
            drawRect(c, Offset(u * i, u), cell)
            drawRect(c, Offset(w - u * (i + 1), u), cell)
        }
        if (w > u * (DITHER_CELLS + 8)) {
            val start = ((w - u * DITHER_CELLS) / 2f).roundToInt().toFloat()
            for (i in 0 until DITHER_CELLS step 2) {
                drawRect(dither, Offset(start + u * i, u), cell)
            }
        }
    }
}
