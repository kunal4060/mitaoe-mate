package mitaoemate.themes.liquidglass

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Outline
import androidx.compose.ui.graphics.RenderEffect
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.drawOutline
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import mitaoemate.ui.system.BackdropState
import mitaoemate.ui.system.LocalBackdrop
import mitaoemate.ui.system.LocalDesign
import mitaoemate.ui.system.ThemeParam
import kotlin.math.min

const val LIQUID_GLASS_ID = "liquid_glass"

const val PARAM_GLASS_BLUR = "glass.blur"
const val PARAM_GLASS_REFRACTION = "glass.refraction"
const val PARAM_GLASS_DISPERSION = "glass.dispersion"
const val PARAM_GLASS_TINT = "glass.tint"
const val PARAM_GLASS_RIM = "glass.rim"

val LiquidGlassThemeParams: List<ThemeParam> = listOf(
    ThemeParam(PARAM_GLASS_BLUR, "Glass blur", 0.55f, 0f, 1f),
    ThemeParam(PARAM_GLASS_REFRACTION, "Lens refraction", 0.65f, 0f, 1f),
    ThemeParam(PARAM_GLASS_DISPERSION, "Chromatic dispersion", 0.45f, 0f, 1f),
    ThemeParam(PARAM_GLASS_TINT, "Frost tint", 0.28f, 0f, 1f),
    ThemeParam(PARAM_GLASS_RIM, "Specular rim", 0.75f, 0f, 1f),
)

@Immutable
data class LiquidGlassParams(
    val blur: Float,
    val refraction: Float,
    val dispersion: Float,
    val tint: Float,
    val rim: Float,
)

@Composable
fun rememberLiquidGlassParams(): LiquidGlassParams {
    val design = LocalDesign.current
    return LiquidGlassParams(
        blur = design.param(PARAM_GLASS_BLUR, 0.55f, 0f, 1f),
        refraction = design.param(PARAM_GLASS_REFRACTION, 0.65f, 0f, 1f),
        dispersion = design.param(PARAM_GLASS_DISPERSION, 0.45f, 0f, 1f),
        tint = design.param(PARAM_GLASS_TINT, 0.28f, 0f, 1f),
        rim = design.param(PARAM_GLASS_RIM, 0.75f, 0f, 1f),
    )
}

/** coerceIn passes NaN through; every glass float crosses into alpha/shader/blur math. */
internal fun Float.finiteOr(fallback: Float): Float = if (isFinite()) this else fallback

@Immutable
internal data class PlatformGlassEffect(
    val renderEffect: RenderEffect?,
    val ownsBaseFillAndRim: Boolean,
)

private fun resolveCornerRadiusPx(
    shape: Shape,
    width: Float,
    height: Float,
    layoutDirection: LayoutDirection,
    density: Density,
): Float {
    if (width <= 2f || height <= 2f) return 0f
    return when (val outline = shape.createOutline(Size(width, height), layoutDirection, density)) {
        is Outline.Rounded -> outline.roundRect.topLeftCornerRadius.x.coerceIn(0f, min(width, height) * 0.5f)
        is Outline.Rectangle -> 0f
        is Outline.Generic -> min(width, height) * 0.5f
    }
}

/**
 * Draws the frosted glass tint, subtle inner vertical gloss, and directional Fresnel specular
 * rim highlight for API 28-32 or when no live [BackdropState] is available.
 */
internal fun DrawScope.drawGlassOverlay(
    shape: Shape,
    tintColor: Color,
    tintAlpha: Float,
    rimStrength: Float,
    dark: Boolean,
    drawBaseFill: Boolean,
    borderColor: Color?,
    borderScale: Float,
) {
    if (size.width <= 2f || size.height <= 2f) return
    val outline = shape.createOutline(size, layoutDirection, this)
    val rim = rimStrength.finiteOr(0f).coerceIn(0f, 1.5f)
    val safeTintAlpha = tintAlpha.finiteOr(0f)
    val safeBorderScale = borderScale.finiteOr(1f)

    if (drawBaseFill) {
        val topAlpha = (safeTintAlpha + if (dark) 0.06f else 0.08f).coerceIn(0f, 0.96f)
        val bottomAlpha = safeTintAlpha.coerceIn(0f, 0.94f)
        val topTint = if (dark) Color.White.copy(alpha = 0.08f) else Color.White.copy(alpha = 0.22f)
        drawOutline(
            outline = outline,
            brush = Brush.verticalGradient(
                colors = listOf(
                    tintColor.copy(alpha = topAlpha),
                    tintColor.copy(alpha = bottomAlpha),
                ),
            ),
        )
        drawOutline(
            outline = outline,
            brush = Brush.verticalGradient(
                colors = listOf(topTint, Color.Transparent),
                startY = 0f,
                endY = size.height * 0.58f,
            ),
        )
    }

    // Subtle outer hairline for light-on-light contrast or caller-specified border tint
    val definitionColor = borderColor ?: if (dark) {
        Color.White.copy(alpha = 0.08f * rim)
    } else {
        Color.Black.copy(alpha = 0.09f * (0.4f + 0.6f * rim))
    }
    val baseStrokePx = (1.dp.toPx() * safeBorderScale.coerceIn(0.5f, 2f)).coerceAtLeast(0.75f)
    if (definitionColor.alpha > 0.005f) {
        drawOutline(outline = outline, color = definitionColor, style = Stroke(width = baseStrokePx))
    }

    // Dual-pole Fresnel rim: bright upper-left key light easing through a quiet waist to a softer
    // lower-right pole. Dense eased stops keep the falloff smooth instead of banded.
    if (rim > 0.02f) {
        val tlAlpha = ((if (dark) 0.44f else 0.86f) * rim).coerceIn(0f, 0.95f)
        val midAlpha = ((if (dark) 0.05f else 0.12f) * rim).coerceIn(0f, 0.5f)
        val brAlpha = ((if (dark) 0.22f else 0.44f) * rim).coerceIn(0f, 0.7f)
        val strokePx = (1.15.dp.toPx() * safeBorderScale.coerceIn(0.6f, 1.8f)).coerceAtLeast(1f)
        drawOutline(
            outline = outline,
            brush = Brush.linearGradient(
                colorStops = arrayOf(
                    0.0f to Color.White.copy(alpha = tlAlpha),
                    0.16f to Color.White.copy(alpha = tlAlpha * 0.62f),
                    0.34f to Color.White.copy(alpha = midAlpha * 1.6f),
                    0.52f to Color.White.copy(alpha = midAlpha),
                    0.74f to Color.White.copy(alpha = midAlpha * 0.7f),
                    0.9f to Color.White.copy(alpha = brAlpha * 0.6f),
                    1.0f to Color.White.copy(alpha = brAlpha),
                ),
                start = Offset.Zero,
                end = Offset(size.width, size.height),
            ),
            style = Stroke(width = strokePx),
        )
        // Secondary internal reflection: a faint inset caustic on the lower-right, only where the
        // Canvas path owns the whole look (AGSL draws its own inset band).
        if (drawBaseFill) drawInsetCaustic(shape, rim, dark, strokePx)
    }
}

private fun DrawScope.drawInsetCaustic(shape: Shape, rim: Float, dark: Boolean, strokePx: Float) {
    val inset = 2.2.dp.toPx() + strokePx
    val inner = Size(size.width - inset * 2f, size.height - inset * 2f)
    if (inner.width <= 2f || inner.height <= 2f) return
    val alpha = ((if (dark) 0.10f else 0.20f) * rim).coerceIn(0f, 0.3f)
    val outline = shape.createOutline(inner, layoutDirection, this)
    translate(left = inset, top = inset) {
        drawOutline(
            outline = outline,
            brush = Brush.linearGradient(
                colorStops = arrayOf(
                    0.0f to Color.Transparent,
                    0.62f to Color.Transparent,
                    0.86f to Color.White.copy(alpha = alpha * 0.55f),
                    1.0f to Color.White.copy(alpha = alpha),
                ),
                start = Offset.Zero,
                end = Offset(inner.width, inner.height),
            ),
            style = Stroke(width = (strokePx * 0.8f).coerceAtLeast(0.75f)),
        )
    }
}

/**
 * Reusable Liquid Glass container that samples [LocalBackdrop] when available:
 * - API 33+: chained blur + AGSL optical lens refraction (`sdRoundedBox`, dome rim bend,
 *   center magnification, RGB chromatic dispersion, dual-pole Fresnel caustics, and tint blending).
 * - API 31-32: native `RenderEffect.createBlurEffect` frosted backdrop + Canvas Fresnel rim.
 * - API 28-30 or when no live backdrop is active: translucent frosted glass with vertical sheen
 *   and directional specular rim highlight for guaranteed legibility.
 */
@Composable
fun GlassLensBackdrop(
    shape: Shape,
    tintColor: Color,
    tintAlpha: Float,
    params: LiquidGlassParams,
    modifier: Modifier = Modifier,
    lensBoost: Float = 0.05f,
    refractionScale: Float = 1f,
    blurScale: Float = 1f,
    rimScale: Float = 1f,
    borderColor: Color? = null,
    contentAlignment: Alignment = Alignment.TopStart,
    contentPadding: PaddingValues = PaddingValues(0.dp),
    dark: Boolean = MaterialTheme.colorScheme.surface.luminance() < 0.5f,
    backdrop: BackdropState? = LocalBackdrop.current,
    rootPositionOverride: (() -> Offset)? = null,
    // Clear lenses (nav lens, segmented track, watermark) carry no text of their own and
    // must stay translucent in the static fallback: the 0.72 tint floor below would turn
    // the dark nav lens into a near-white pill under its near-white active label.
    clearLens: Boolean = false,
    content: @Composable BoxScope.() -> Unit,
) {
    val density = LocalDensity.current
    val layoutDirection = LocalLayoutDirection.current
    val borderScale = LocalDesign.current.config.borderScale

    var myRootPos by remember { mutableStateOf(Offset.Zero) }
    var boxSize by remember { mutableStateOf(IntSize.Zero) }
    // Last layout coordinates, kept without snapshot state so recording them
    // never recomposes. Position state below is only written while a backdrop
    // is live (scroll-frame recompositions otherwise); when a backdrop appears
    // (theme switch into glass) placement may not change, so onGloballyPositioned
    // may not refire and myRootPos would stay at its stale/zero value, sampling
    // the backdrop at the wrong offset until the surface next moves.
    val lastCoords = remember { object { var coords: LayoutCoordinates? = null } }
    LaunchedEffect(backdrop, rootPositionOverride) {
        if (backdrop != null && rootPositionOverride == null) {
            lastCoords.coords?.takeIf { it.isAttached }?.let { coords ->
                val nextPos = coords.positionInRoot()
                if (nextPos != myRootPos) myRootPos = nextPos
            }
        }
    }

    val hasValidSize = boxSize.width > 2 && boxSize.height > 2
    val useLiveBackdrop = backdrop != null && backdrop.ready && hasValidSize && supportsLiveGlassBackdrop()
    // Public params/scales can carry NaN/∞ (coerceIn passes NaN through):
    // a NaN blur radius reaches RenderEffect.createBlurEffect, which throws,
    // and NaN refraction/tint reaches the AGSL uniforms and Canvas alphas.
    val safeParams = LiquidGlassParams(
        blur = params.blur.finiteOr(0.55f).coerceIn(0f, 1f),
        refraction = params.refraction.finiteOr(0.65f).coerceIn(0f, 1f),
        dispersion = params.dispersion.finiteOr(0.45f).coerceIn(0f, 1f),
        tint = params.tint.finiteOr(0.28f).coerceIn(0f, 1f),
        rim = params.rim.finiteOr(0.75f).coerceIn(0f, 1f),
    )
    val safeTintAlpha = tintAlpha.finiteOr(0f)
    val blurRadiusPx = (safeParams.blur * blurScale.finiteOr(1f) * 18f * density.density.finiteOr(1f) * 0.5f)
        .finiteOr(0f).coerceIn(0f, 28f)
    val effectiveRim = (safeParams.rim * rimScale.finiteOr(1f)).finiteOr(0f).coerceIn(0f, 1.4f)
    val w = boxSize.width.toFloat()
    val h = boxSize.height.toFloat()
    val cornerPx = remember(useLiveBackdrop, boxSize, shape, layoutDirection, density) {
        if (useLiveBackdrop) resolveCornerRadiusPx(shape, w, h, layoutDirection, density) else 0f
    }
    val platformEffect = rememberPlatformGlassEffect(
        enabled = useLiveBackdrop,
        width = w,
        height = h,
        cornerRadiusPx = cornerPx,
        blurRadiusPx = blurRadiusPx,
        refraction = (safeParams.refraction * refractionScale.finiteOr(1f)).finiteOr(0f),
        dispersion = (safeParams.dispersion * refractionScale.finiteOr(1f)).finiteOr(0f),
        lensBoost = lensBoost.finiteOr(0f),
        rimStrength = effectiveRim,
        tintColor = tintColor,
        tintAlpha = safeTintAlpha,
        dark = dark,
    )
    val renderEffect = platformEffect.renderEffect

    Box(
        modifier = modifier
            .clip(shape)
            .onGloballyPositioned { coords ->
                lastCoords.coords = coords
                // Position only matters when sampling a live backdrop. Tracking it
                // unconditionally wrote state on every scroll frame for every glass
                // surface in the content tree, recomposing each one per frame.
                if (backdrop != null && rootPositionOverride == null) {
                    val nextPos = coords.positionInRoot()
                    if (nextPos != myRootPos) myRootPos = nextPos
                }
                if (coords.size != boxSize) boxSize = coords.size
            },
        contentAlignment = contentAlignment,
        propagateMinConstraints = true,
    ) {
        if (useLiveBackdrop) {
            val activeBackdrop = checkNotNull(backdrop)
            Box(
                Modifier
                    .matchParentSize()
                    .graphicsLayer {
                        clip = true
                        this.shape = shape
                        this.renderEffect = renderEffect
                    }
                    .drawBehind {
                        if (activeBackdrop.frame >= 0L) {
                            val rawPos = rootPositionOverride?.invoke() ?: myRootPos
                            val pos = if (rawPos.x.isFinite() && rawPos.y.isFinite()) rawPos else Offset.Zero
                            val root = activeBackdrop.rootPosition
                            val dx = -(pos.x - root.x.finiteOr(0f))
                            val dy = -(pos.y - root.y.finiteOr(0f))
                            translate(left = dx, top = dy) {
                                drawLayer(activeBackdrop.layer)
                            }
                        }
                    },
            )
            // When the platform shader owns tint + Fresnel rim (Android API 33+ AGSL), add only a
            // subtle definition hairline; otherwise draw tint gradient + full Canvas Fresnel rim.
            val isAgslActive = platformEffect.ownsBaseFillAndRim
            Box(
                Modifier
                    .matchParentSize()
                    .drawBehind {
                        drawGlassOverlay(
                            shape = shape,
                            tintColor = tintColor,
                            tintAlpha = safeTintAlpha,
                            rimStrength = if (isAgslActive) effectiveRim * 0.32f else effectiveRim,
                            dark = dark,
                            drawBaseFill = !isAgslActive,
                            borderColor = borderColor,
                            borderScale = borderScale,
                        )
                    },
            )
        } else {
            // Fallback frosted glass (API 28-30, low-end gate, or no live backdrop).
            // 0.72 floor: text on a static tint must not depend on what is behind it (P1 #9).
            // Clear lenses keep their live alpha instead (see [clearLens]).
            val fallbackAlpha = if (clearLens) {
                safeTintAlpha.coerceIn(0f, 0.92f)
            } else {
                (safeTintAlpha + if (dark) 0.44f else 0.50f).coerceIn(0.72f, 0.92f)
            }
            Box(
                Modifier
                    .matchParentSize()
                    .drawBehind {
                        drawGlassOverlay(
                            shape = shape,
                            tintColor = tintColor,
                            tintAlpha = fallbackAlpha,
                            rimStrength = effectiveRim,
                            dark = dark,
                            drawBaseFill = true,
                            borderColor = borderColor,
                            borderScale = borderScale,
                        )
                    },
            )
        }

        Box(
            Modifier.padding(contentPadding),
            contentAlignment = contentAlignment,
            content = content,
        )
    }
}

/**
 * Static half of [supportsLiveGlassBackdrop]: whether this platform can ever run the
 * live backdrop (Android API 31+; never iOS). The renderers expose it as
 * `needsBackdrop`, which is read outside composition, so on incapable platforms the
 * shell never records the whole screen into a backdrop layer nobody samples.
 * The dynamic half (low-RAM / battery-saver) still gates blur + shader per
 * composition in [supportsLiveGlassBackdrop]; recording itself is not gated there.
 */
internal expect val liveGlassPlatformCapable: Boolean

/**
 * Whether the glass can bend and blur the live backdrop behind it; without, it draws
 * its own fill and rim. Composable so Android can gate on device tier (low-RAM /
 * battery-saver -> static overlay, DESIGN-REVIEW P1 #15).
 */
@Composable
internal expect fun supportsLiveGlassBackdrop(): Boolean

@Composable
internal expect fun rememberPlatformGlassEffect(
    enabled: Boolean,
    width: Float,
    height: Float,
    cornerRadiusPx: Float,
    blurRadiusPx: Float,
    refraction: Float,
    dispersion: Float,
    lensBoost: Float,
    rimStrength: Float,
    tintColor: Color,
    tintAlpha: Float,
    dark: Boolean,
): PlatformGlassEffect
