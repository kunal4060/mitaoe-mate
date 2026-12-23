package mitaoemate.themes.liquidglass

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import mitaoemate.ui.system.AtmosphereRenderer
import mitaoemate.ui.system.isReducedMotion
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin

internal const val LIQUID_GLASS_GLOW_ATMOSPHERE_ID = "liquid_glass_glow"

/**
 * The pack's own atmosphere (it previously borrowed Expressive's `aurora_glow`): two slow
 * refraction pools in the palette's primary/tertiary, at the same alpha the borrowed aurora
 * used so the preset's look does not jump, plus a few static specular droplet specks.
 * Holds still under reduced motion.
 */
object LiquidGlassGlowAtmosphere : AtmosphereRenderer {
    override val id = LIQUID_GLASS_GLOW_ATMOSPHERE_ID
    override val label = "Refraction Glow"

    @Composable
    override fun Overlay(modifier: Modifier, intensity: Float) {
        val scheme = MaterialTheme.colorScheme
        val reduced = isReducedMotion()
        val phase = if (reduced) {
            0.25f
        } else {
            val transition = rememberInfiniteTransition(label = "liquid.glow")
            val t by transition.animateFloat(
                0f,
                1f,
                infiniteRepeatable(tween(14_000, easing = LinearEasing), RepeatMode.Restart),
                label = "liquid.glow.phase",
            )
            t
        }
        // coerceIn passes NaN through; it would reach every alpha below.
        val safeIntensity = if (intensity.isFinite()) intensity.coerceIn(0f, 1f) else 0f
        if (safeIntensity <= 0f) return
        Canvas(modifier) {
            // An unbounded size would centre the pools at Infinity.
            if (!size.width.isFinite() || !size.height.isFinite()) return@Canvas
            val a = (0.18f * safeIntensity).coerceIn(0f, 0.28f)
            val rad = phase * (2f * PI.toFloat())
            val c1 = Offset(size.width * (0.25f + 0.18f * cos(rad)), size.height * 0.08f)
            val c2 = Offset(size.width * (0.78f + 0.14f * sin(rad)), size.height * 0.14f)
            drawCircle(
                Brush.radialGradient(
                    listOf(scheme.primary.copy(alpha = a), Color.Transparent),
                    c1,
                    size.width * 0.65f,
                ),
                radius = size.width * 0.65f,
                center = c1,
            )
            drawCircle(
                Brush.radialGradient(
                    listOf(scheme.tertiary.copy(alpha = a * 0.85f), Color.Transparent),
                    c2,
                    size.width * 0.55f,
                ),
                radius = size.width * 0.55f,
                center = c2,
            )
            // Specular specks: deterministic droplet glints, far below content contrast.
            val speck = scheme.primary.copy(alpha = a * 0.9f)
            for (i in 0 until 12) {
                val fx = ((i * 73 + 19) % 97) / 97f
                val fy = ((i * 41 + 11) % 89) / 89f
                drawCircle(
                    color = speck,
                    radius = (1.1f + (i % 3) * 0.7f).dp.toPx(),
                    center = Offset(fx * size.width, fy * size.height * 0.6f),
                )
            }
        }
    }
}
