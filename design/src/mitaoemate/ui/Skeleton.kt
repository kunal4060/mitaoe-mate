package mitaoemate.ui

import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import mitaoemate.ui.system.isReducedMotion

@Composable
fun Skeleton(modifier: Modifier = Modifier, width: Dp? = null, height: Dp = 14.dp, radius: Dp = Radii.sm) {
    val scheme = MaterialTheme.colorScheme
    // coerceAtLeast passes NaN through (it compares greater than everything), and a
    // NaN/Infinity Dp crashes layout: a non-finite size is no size. A finite but
    // absurd size (1e9.dp from a corrupt ratio) overflows px conversion the same
    // way, so clamp magnitude too — no placeholder is wider than a tall tablet.
    fun Dp.finiteOr(fallback: Dp) = if (value.isFinite()) coerceIn(0.dp, 4096.dp) else fallback
    val scaledRadius = AppTheme.shapes.cornerRadius(radius.finiteOr(0.dp))
    // Reduced motion: a static mid-tone, no infinite pulse (the one animation in
    // design that never settles, so the one reduced-motion users feel most).
    // Keep the State, not its value: `by` here read the pulse during composition,
    // so every animation frame recomposed every Skeleton on the loading screen
    // (SkeletonList alone is 15+) despite the draw-phase comment below.
    val pulse = if (isReducedMotion()) null else rememberInfiniteTransition("skeleton").animateFloat(
        0f, 1f, infiniteRepeatable(tween(1100), RepeatMode.Reverse), "pulse",
    )
    Box(
        modifier.then(if (width != null) Modifier.width(width.finiteOr(0.dp)) else Modifier.fillMaxWidth()).height(height.finiteOr(14.dp)).drawBehind {
            // Read in the draw phase, so the pulse doesn't recompose.
            val c = lerp(scheme.surfaceContainerHigh, scheme.surfaceContainerHighest, pulse?.value ?: 0.5f)
            drawRoundRect(c, cornerRadius = CornerRadius(scaledRadius.toPx()))
        },
    )
}
