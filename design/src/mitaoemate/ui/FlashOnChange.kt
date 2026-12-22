package mitaoemate.ui

import androidx.compose.animation.core.*
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.dp
import mitaoemate.ui.system.isReducedMotion

/**
 * A brief outline glow when [key] changes (not on first composition). The draw modifier is
 * only attached while a flash is running: the previous latch flipped active on the first
 * change and never back, so every card that had ever flashed kept a drawWithContent (and a
 * conditional remember/LaunchedEffect) for the rest of its life.
 */
@Composable
fun Modifier.flashOnChange(key: Any?, shape: Shape, color: Color = MaterialTheme.colorScheme.primary): Modifier {
    val glow = remember { Animatable(0f) }
    var last by remember { mutableStateOf(key) }
    var flashing by remember { mutableStateOf(false) }
    val reduced = isReducedMotion()
    LaunchedEffect(key, reduced) {
        // Reduced motion: no glow at all; checked before the unchanged-key exit
        // so flipping it on mid-flash clears the frozen outline the cancelled
        // effect would otherwise leave behind.
        if (reduced) {
            last = key
            flashing = false
            glow.snapTo(0f)
            return@LaunchedEffect
        }
        if (key == last) return@LaunchedEffect
        last = key
        flashing = true
        glow.animateTo(1f, tween(Motion.MEDIUM))
        glow.animateTo(0f, tween(Motion.LINGER, easing = EaseOut))
        // A newer key cancels this effect mid-animation and leaves flashing set, so the
        // replacement effect continues from the current glow instead of dropping the
        // modifier for a frame.
        flashing = false
    }
    if (!flashing) return this
    return drawWithContent {
        drawContent()
        // A collapsed element has no outline to glow: the 2dp stroke alone
        // painted a stray line/dot where the card used to be.
        if (glow.value > 0f && size.width > 0f && size.height > 0f) {
            drawOutline(
                shape.createOutline(size, layoutDirection, this),
                // Scale the colour's own alpha; replacing it made a translucent tone opaque.
                color.copy(alpha = color.alpha * glow.value),
                style = Stroke(2.dp.toPx()),
            )
        }
    }
}
