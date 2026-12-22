package mitaoemate.ui.system

import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MotionScheme
import androidx.compose.material3.Shapes
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner

@Immutable
data class StyleShapes(
    val scale: Float = 1f,
) {
    // resolveDesign passes the normalized 0..1.5 cornerScale, but this token is also
    // directly constructible: a NaN/±∞ scale would otherwise reach RoundedCornerShape
    // as a NaN/∞ Dp. NaN falls back to 1; ±∞ clamps to the bound, exactly as
    // DesignConfig.normalized() treats cornerScale (isFinite() here sent both
    // infinities to 1, so StyleShapes(+∞) disagreed with the normalized config).
    // `scale` itself stays raw so equals/copy semantics are unchanged.
    private val cleanScale: Float = if (scale.isNaN()) 1f else scale.coerceIn(0f, 1.5f)

    private fun r(base: Float): Dp = (base * cleanScale).coerceAtLeast(0f).dp
    private fun rounded(base: Float): Shape = if (cleanScale <= 0.02f) RectangleShape else RoundedCornerShape(r(base))

    val bar: Shape = rounded(3f)
    val tight: Shape = rounded(4f)
    val extraSmall: Shape = rounded(6f)
    val small: Shape = rounded(8f)
    val chip: Shape = rounded(10f)
    val medium: Shape = rounded(12f)
    val tile: Shape = rounded(14f)
    val large: Shape = rounded(16f)
    val inset: Shape = rounded(18f)
    val largeIncreased: Shape = rounded(20f)
    val panel: Shape = rounded(22f)
    val extraLarge: Shape = rounded(24f)
    val card: Shape = rounded(26f)
    val extraLargeIncreased: Shape = rounded(28f)
    val dialog: Shape = rounded(32f)
    val pill: Shape = if (cleanScale <= 0.02f) RectangleShape else CircleShape

    fun cornerRadius(baseDp: Dp): Dp {
        // coerceAtLeast passes NaN through, so a non-finite base (e.g. a slide
        // scale gone NaN) would hand layout a NaN radius despite cleanScale.
        val base = if (baseDp.value.isFinite()) baseDp.value else 0f
        return (base * cleanScale).coerceAtLeast(0f).dp
    }

    fun toMaterialShapes(): Shapes = Shapes(
        extraSmall = if (cleanScale <= 0.02f) RoundedCornerShape(0.dp) else RoundedCornerShape(r(6f)),
        small = if (cleanScale <= 0.02f) RoundedCornerShape(0.dp) else RoundedCornerShape(r(8f)),
        medium = if (cleanScale <= 0.02f) RoundedCornerShape(0.dp) else RoundedCornerShape(r(12f)),
        large = if (cleanScale <= 0.02f) RoundedCornerShape(0.dp) else RoundedCornerShape(r(16f)),
        largeIncreased = if (cleanScale <= 0.02f) RoundedCornerShape(0.dp) else RoundedCornerShape(r(20f)),
        extraLarge = if (cleanScale <= 0.02f) RoundedCornerShape(0.dp) else RoundedCornerShape(r(24f)),
        extraLargeIncreased = if (cleanScale <= 0.02f) RoundedCornerShape(0.dp) else RoundedCornerShape(r(28f)),
        extraExtraLarge = if (cleanScale <= 0.02f) RoundedCornerShape(0.dp) else RoundedCornerShape(r(36f)),
    )
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Immutable
class StyleMotion(val id: String) : MotionScheme {
    private val defaultSpatial: FiniteAnimationSpec<Any>
    private val fastSpatial: FiniteAnimationSpec<Any>
    private val slowSpatial: FiniteAnimationSpec<Any>
    private val defaultEffects: FiniteAnimationSpec<Any>
    private val fastEffects: FiniteAnimationSpec<Any>
    private val slowEffects: FiniteAnimationSpec<Any>

    init {
        when (id) {
            MOTION_FLUID -> {
                defaultSpatial = spring(dampingRatio = 0.72f, stiffness = 520f)
                fastSpatial = spring(dampingRatio = 0.74f, stiffness = 980f)
                slowSpatial = spring(dampingRatio = 0.76f, stiffness = 320f)
                defaultEffects = spring(dampingRatio = 0.95f, stiffness = 1800f)
                fastEffects = spring(dampingRatio = 1f, stiffness = 3200f)
                slowEffects = spring(dampingRatio = 0.95f, stiffness = 900f)
            }
            MOTION_SNAPPY -> {
                defaultSpatial = spring(dampingRatio = 0.96f, stiffness = 2400f)
                fastSpatial = spring(dampingRatio = 1f, stiffness = 4200f)
                slowSpatial = spring(dampingRatio = 0.95f, stiffness = 1400f)
                defaultEffects = tween(90)
                fastEffects = tween(50)
                slowEffects = tween(140)
            }
            MOTION_GENTLE -> {
                defaultSpatial = spring(dampingRatio = 0.84f, stiffness = 420f)
                fastSpatial = spring(dampingRatio = 0.86f, stiffness = 820f)
                slowSpatial = spring(dampingRatio = 0.88f, stiffness = 260f)
                defaultEffects = spring(dampingRatio = 1f, stiffness = 1400f)
                fastEffects = spring(dampingRatio = 1f, stiffness = 2400f)
                slowEffects = spring(dampingRatio = 1f, stiffness = 750f)
            }
            MOTION_REDUCED -> {
                defaultSpatial = tween(1)
                fastSpatial = tween(1)
                slowSpatial = tween(1)
                defaultEffects = tween(80)
                fastEffects = tween(50)
                slowEffects = tween(100)
            }
            else -> {
                defaultSpatial = spring(dampingRatio = 0.86f, stiffness = 1100f)
                fastSpatial = spring(dampingRatio = 0.85f, stiffness = 2000f)
                slowSpatial = spring(dampingRatio = 0.88f, stiffness = 650f)
                defaultEffects = spring(dampingRatio = 1f, stiffness = 3200f)
                fastEffects = spring(dampingRatio = 1f, stiffness = 5500f)
                slowEffects = spring(dampingRatio = 1f, stiffness = 1800f)
            }
        }
    }

    @Suppress("UNCHECKED_CAST")
    override fun <T> defaultSpatialSpec(): FiniteAnimationSpec<T> = defaultSpatial as FiniteAnimationSpec<T>

    @Suppress("UNCHECKED_CAST")
    override fun <T> fastSpatialSpec(): FiniteAnimationSpec<T> = fastSpatial as FiniteAnimationSpec<T>

    @Suppress("UNCHECKED_CAST")
    override fun <T> slowSpatialSpec(): FiniteAnimationSpec<T> = slowSpatial as FiniteAnimationSpec<T>

    @Suppress("UNCHECKED_CAST")
    override fun <T> defaultEffectsSpec(): FiniteAnimationSpec<T> = defaultEffects as FiniteAnimationSpec<T>

    @Suppress("UNCHECKED_CAST")
    override fun <T> fastEffectsSpec(): FiniteAnimationSpec<T> = fastEffects as FiniteAnimationSpec<T>

    @Suppress("UNCHECKED_CAST")
    override fun <T> slowEffectsSpec(): FiniteAnimationSpec<T> = slowEffects as FiniteAnimationSpec<T>
}

@Immutable
data class ResolvedDesign(
    val config: DesignConfig,
    val registry: ThemeRegistry,
    val surface: SurfaceRenderer,
    val controls: ControlRenderer,
    val navBar: NavBarRenderer,
    val atmosphere: AtmosphereRenderer?,
    val shapes: StyleShapes,
    val motion: StyleMotion,
    val fontFamily: FontFamily,
) {
    val needsBackdrop: Boolean
        get() = surface.needsBackdrop || controls.needsBackdrop || navBar.needsBackdrop

    fun param(key: String, default: Float, min: Float = 0f, max: Float = 1f): Float =
        config.param(key, default, min, max)

    fun dp(base: Dp): Dp {
        // Same bounds as DesignConfig.normalized, re-applied here so a manually
        // constructed ResolvedDesign cannot hand layout a NaN/∞/negative density:
        // NaN falls back to 1, ±∞ clamps to 0.85/1.15 as normalized() does.
        val density = if (config.densityScale.isNaN()) 1f else config.densityScale.coerceIn(0.85f, 1.15f)
        val cleanBase = if (base.value.isFinite()) base.value else 0f
        return (cleanBase * density).dp
    }
}

val LocalDesign = staticCompositionLocalOf {
    resolveDesign(DesignConfig.Default, ThemeRegistry.Default, FontFamily.Default)
}

fun resolveDesign(
    config: DesignConfig,
    registry: ThemeRegistry,
    baseSansFont: FontFamily,
): ResolvedDesign {
    val clean = config.normalized()
    val font = when (clean.fontId) {
        FONT_MONO -> FontFamily.Monospace
        FONT_SERIF -> FontFamily.Serif
        else -> baseSansFont
    }
    return ResolvedDesign(
        config = clean,
        registry = registry,
        surface = registry.surface(clean.surfaceId),
        controls = registry.controls(clean.controlsId),
        navBar = registry.navBar(clean.navBarId),
        atmosphere = if (clean.atmosphereId == ATMOSPHERE_NONE) null else registry.atmosphere(clean.atmosphereId),
        shapes = StyleShapes(clean.cornerScale),
        motion = StyleMotion(clean.motionId),
        fontFamily = font,
    )
}

/** True when system reduced-motion is on or the user chose [MOTION_REDUCED]. */
@Composable
fun isReducedMotion(): Boolean {
    val design = LocalDesign.current
    if (design.config.motionId == MOTION_REDUCED) return true
    return rememberSystemReducedMotion()
}

/**
 * Renders the active [AtmosphereRenderer] over the shell. Pointer-passthrough, pauses when the
 * lifecycle is not RESUMED, and hides at intensity ~0. Reduced motion does not hide it here:
 * each renderer gates its own animation on [isReducedMotion] and draws its static form instead.
 */
@Composable
fun AtmosphereHost(modifier: Modifier = Modifier) {
    val design = LocalDesign.current
    val atmosphere = design.atmosphere
    // Same bounds as normalized(), re-applied for a manually built design:
    // NaN falls back to the 0.7 default, ±∞ clamps (raw NaN hid the overlay,
    // raw >1 handed renderers an out-of-contract intensity).
    val rawIntensity = design.config.atmosphereIntensity
    val intensity = (if (rawIntensity.isNaN()) 0.7f else rawIntensity).coerceIn(0f, 1f)
    if (!rememberIsResumed()) return
    Box(modifier.fillMaxSize()) {
        if (atmosphere != null && intensity > 0.01f) {
            atmosphere.Overlay(Modifier.fillMaxSize(), intensity)
        }
        ThemeEffectsOverlay(Modifier.fillMaxSize())
    }
}

@Composable
internal expect fun rememberSystemReducedMotion(): Boolean

@Composable
internal fun rememberIsResumed(): Boolean {
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    var active by remember(lifecycle) { mutableStateOf(lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED)) }
    DisposableEffect(lifecycle) {
        val obs = LifecycleEventObserver { _, _ ->
            active = lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED)
        }
        lifecycle.addObserver(obs)
        onDispose { lifecycle.removeObserver(obs) }
    }
    return active
}
