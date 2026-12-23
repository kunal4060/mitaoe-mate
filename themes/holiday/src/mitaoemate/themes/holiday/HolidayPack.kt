package mitaoemate.themes.holiday

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ProvideTextStyle
import androidx.compose.material3.Surface as M3Surface
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Outline
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.coerceAtLeast
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.ArrowRight
import com.composables.icons.lucide.Check
import com.composables.icons.lucide.Lucide
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import mitaoemate.ui.AppPalette
import mitaoemate.ui.AppTheme
import mitaoemate.ui.autoMirrored
import mitaoemate.ui.ButtonSize
import mitaoemate.ui.confirmKeys
import mitaoemate.ui.Feature
import mitaoemate.ui.floatingNavBarHeight
import mitaoemate.ui.FloatingNavBarPad
import mitaoemate.ui.Tone
import mitaoemate.ui.rememberHaptics
import mitaoemate.ui.system.ActionPhase
import mitaoemate.ui.system.BadgeRole
import mitaoemate.ui.system.ButtonKind
import mitaoemate.ui.system.ControlRenderer
import mitaoemate.ui.system.DesignConfig
import mitaoemate.ui.system.DesignPreset
import mitaoemate.ui.system.FONT_SANS
import mitaoemate.ui.system.IconActionKind
import mitaoemate.ui.system.LocalDesign
import mitaoemate.ui.system.MOTION_GENTLE
import mitaoemate.ui.system.NavBarRenderer
import mitaoemate.ui.system.PreviewKind
import mitaoemate.ui.system.SharedNavItem
import mitaoemate.ui.system.SurfaceRenderer
import mitaoemate.ui.system.SurfaceRole
import mitaoemate.ui.system.ThemePack
import mitaoemate.ui.system.ThemePalette
import mitaoemate.ui.system.ThemeParam
import mitaoemate.ui.system.isReducedMotion
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.roundToInt
import kotlin.math.sin

const val HOLIDAY_PACK_ID = "holiday"
const val HOLIDAY_FROST_SURFACE_ID = "holiday_frost"
const val HOLIDAY_GLOW_CONTROLS_ID = "holiday_glow"
const val HOLIDAY_BAR_NAV_ID = "holiday_bar"
const val HOLIDAY_SNOW_ATMOSPHERE_ID = "holiday_snow"
const val WINTER_GALA_PALETTE_ID = "winter_gala"

const val PARAM_SNOW = "holiday.snow"
const val PARAM_WIND = "holiday.wind"
const val PARAM_SPARKLE = "holiday.sparkle"
const val PARAM_FROST = "holiday.frost"
const val PARAM_GOLD = "holiday.gold"

val ParamSnow = ThemeParam(PARAM_SNOW, "Snow amount", 0.65f, 0f, 1f)
val ParamWind = ThemeParam(PARAM_WIND, "Wind sway", 0.45f, 0f, 1f)
val ParamSparkle = ThemeParam(PARAM_SPARKLE, "New Year sparkle", 0.6f, 0f, 1f)
val ParamFrost = ThemeParam(PARAM_FROST, "Frost edge sheen", 0.65f, 0f, 1f)
val ParamGold = ThemeParam(PARAM_GOLD, "Warm gold rim", 0.75f, 0f, 1f)

/**
 * Config scales with a finite fallback: resolveDesign normalizes them, but a manually
 * constructed ResolvedDesign can carry NaN, and coerceIn/coerceAtLeast pass NaN through
 * into border widths, shadow elevations and corner radii (NaN Dp / CornerRadius) —
 * the switch and slide borders take the width directly, with no `> 0.dp` guard.
 */
private val DesignConfig.borderScaleSafe: Float get() = if (borderScale.isFinite()) borderScale else 1f
// Clamp to the normalized ranges too: a finite-but-negative cornerScale made a
// negative CornerRadius and a huge shadowScale a huge elevation (NaN-only guard missed both).
private val DesignConfig.shadowScaleSafe: Float get() = if (shadowScale.isFinite()) shadowScale.coerceIn(0f, 2f) else 1f
private val DesignConfig.cornerScaleSafe: Float get() = if (cornerScale.isFinite()) cornerScale.coerceIn(0f, 1.5f) else 1f

private val ChampagneGoldLight = Color(0xFFD4A017)
private val ChampagneGoldBright = Color(0xFFFCD34D)
private val HollyCrimsonLight = Color(0xFFB91C1C)
private val HollyCrimsonDark = Color(0xFFF87171)
private val FrostWhite = Color(0xFFF3FAFF)
private val SnowWarmWhite = Color(0xFFFFFDF8)

/**
 * Seasonal Holiday theme pack celebrating Christmas and New Year: winter evergreen & holly tones,
 * warm champagne-gold rims, frosted snow-cap edges, multi-depth snowfall, and midnight gold sparkles.
 */
object HolidayPack : ThemePack {
    override val id = HOLIDAY_PACK_ID

    override val preset = DesignPreset(
        id = HOLIDAY_PACK_ID,
        label = "Holiday",
        tagline = "Christmas snow, evergreen & New Year gold",
        badge = "Xmas & NY",
        config = DesignConfig(
            presetId = HOLIDAY_PACK_ID,
            surfaceId = HOLIDAY_FROST_SURFACE_ID,
            controlsId = HOLIDAY_GLOW_CONTROLS_ID,
            navBarId = HOLIDAY_BAR_NAV_ID,
            atmosphereId = HOLIDAY_SNOW_ATMOSPHERE_ID,
            paletteId = WINTER_GALA_PALETTE_ID,
            fontId = FONT_SANS,
            motionId = MOTION_GENTLE,
            cornerScale = 1.05f,
            borderScale = 1.1f,
            shadowScale = 1f,
            atmosphereIntensity = 0.72f,
            params = mapOf(
                PARAM_SNOW to 0.65f,
                PARAM_WIND to 0.45f,
                PARAM_SPARKLE to 0.6f,
                PARAM_FROST to 0.65f,
                PARAM_GOLD to 0.75f,
            ),
        ),
        previewPrimary = Color(0xFF14532D),
        previewSurface = Color(0xFFF9F7F2),
        previewAccent = Color(0xFFC81E3A),
        previewKind = PreviewKind.Festive,
    )

    override val surfaces = listOf(HolidayFrostSurfaceRenderer)
    override val controls = listOf(HolidayGlowControlRenderer)
    override val navBars = listOf(HolidayBarNavRenderer)
    override val atmospheres = listOf(HolidayAtmosphere)
    override val palettes = listOf(WinterGalaPalette)
}

val WinterGalaPalette = ThemePalette(
    id = WINTER_GALA_PALETTE_ID,
    label = "Winter & Gold",
    primarySwatch = Color(0xFF165B33),
    accentSwatch = Color(0xFFD4A017),
    surfaceSwatch = Color(0xFFFAF8F3),
    resolve = ::winterGalaColorScheme,
)

private fun winterGalaColorScheme(dark: Boolean, pureBlack: Boolean): Pair<ColorScheme, AppPalette> {
    val scheme = if (!dark) {
        lightColorScheme(
            primary = Color(0xFF165B33),
            onPrimary = Color(0xFFFFFFFF),
            primaryContainer = Color(0xFFD5EFE0),
            onPrimaryContainer = Color(0xFF0A2E19),
            inversePrimary = Color(0xFF6EE7B7),
            secondary = Color(0xFF916A0B),
            onSecondary = Color(0xFFFFFFFF),
            secondaryContainer = Color(0xFFF7E9C4),
            onSecondaryContainer = Color(0xFF332300),
            tertiary = HollyCrimsonLight,
            onTertiary = Color(0xFFFFFFFF),
            tertiaryContainer = Color(0xFFFEE2E2),
            onTertiaryContainer = Color(0xFF450A0A),
            background = Color(0xFFF3EDE2),
            onBackground = Color(0xFF16211A),
            surface = Color(0xFFF3EDE2),
            onSurface = Color(0xFF16211A),
            surfaceVariant = Color(0xFFE4DDD0),
            onSurfaceVariant = Color(0xFF46564B),
            surfaceTint = Color(0xFF165B33),
            inverseSurface = Color(0xFF212E26),
            inverseOnSurface = Color(0xFFF3F1EA),
            error = Color(0xFFB91C1C),
            onError = Color(0xFFFFFFFF),
            errorContainer = Color(0xFFFEE2E2),
            onErrorContainer = Color(0xFF450A0A),
            outline = Color(0xFF728076),
            outlineVariant = Color(0xFF8D877C),
            scrim = Color.Black,
            surfaceBright = Color(0xFFFFFDF9),
            surfaceDim = Color(0xFFE4DDD0),
            surfaceContainerLowest = Color(0xFFFFFDF9),
            surfaceContainerLow = Color(0xFFF6F1E7),
            surfaceContainer = Color(0xFFEDE6D9),
            surfaceContainerHigh = Color(0xFFE6DEC9),
            surfaceContainerHighest = Color(0xFFDDD4BE),
            // Fixed roles are identical in light, dark and pure-black (M3 definition):
            // light accent tones, dark on-Fixed text, variant readable on FixedDim.
            primaryFixed = Color(0xFFD5EFE0),
            primaryFixedDim = Color(0xFFA9DFC0),
            onPrimaryFixed = Color(0xFF0A2E19),
            onPrimaryFixedVariant = Color(0xFF165B33),
            secondaryFixed = Color(0xFFF7E9C4),
            secondaryFixedDim = Color(0xFFEFD894),
            onSecondaryFixed = Color(0xFF332300),
            onSecondaryFixedVariant = Color(0xFF7A5808),
            tertiaryFixed = Color(0xFFFEE2E2),
            tertiaryFixedDim = Color(0xFFFECACA),
            onTertiaryFixed = Color(0xFF450A0A),
            onTertiaryFixedVariant = Color(0xFF991B1B),
        )
    } else {
        val bg = if (pureBlack) Color.Black else Color(0xFF0C1612)
        val lowest = if (pureBlack) Color.Black else Color(0xFF08100D)
        val low = if (pureBlack) Color(0xFF101B16) else Color(0xFF121F1A)
        val mid = if (pureBlack) Color(0xFF15241D) else Color(0xFF172721)
        val high = if (pureBlack) Color(0xFF1C2E26) else Color(0xFF1E322A)
        val highest = if (pureBlack) Color(0xFF243A30) else Color(0xFF263E35)
        darkColorScheme(
            primary = Color(0xFF5CE1A6),
            onPrimary = Color(0xFF042416),
            primaryContainer = Color(0xFF13442D),
            onPrimaryContainer = Color(0xFFD1FAE5),
            inversePrimary = Color(0xFF165B33),
            secondary = ChampagneGoldBright,
            onSecondary = Color(0xFF332300),
            secondaryContainer = Color(0xFF1D342A),
            onSecondaryContainer = Color(0xFFFDE68A),
            tertiary = HollyCrimsonDark,
            onTertiary = Color(0xFF450A0A),
            tertiaryContainer = Color(0xFF661A1E),
            onTertiaryContainer = Color(0xFFFEE2E2),
            background = bg,
            onBackground = Color(0xFFEBF2EE),
            surface = bg,
            onSurface = Color(0xFFEBF2EE),
            surfaceVariant = Color(0xFF22352D),
            onSurfaceVariant = Color(0xFFA7BDB1),
            surfaceTint = Color(0xFF6EE7B7),
            inverseSurface = Color(0xFFEBF2EE),
            inverseOnSurface = Color(0xFF14211B),
            error = Color(0xFFFFB4AB),
            onError = Color(0xFF690005),
            errorContainer = Color(0xFF93000A),
            onErrorContainer = Color(0xFFFFDAD6),
            outline = Color(0xFF6E8A7C),
            outlineVariant = Color(0xFF466B5B),
            scrim = Color.Black,
            surfaceBright = Color(0xFF2B443A),
            surfaceDim = bg,
            surfaceContainerLowest = lowest,
            surfaceContainerLow = low,
            surfaceContainer = mid,
            surfaceContainerHigh = high,
            surfaceContainerHighest = highest,
            primaryFixed = Color(0xFFD5EFE0),
            primaryFixedDim = Color(0xFFA9DFC0),
            onPrimaryFixed = Color(0xFF0A2E19),
            onPrimaryFixedVariant = Color(0xFF165B33),
            secondaryFixed = Color(0xFFF7E9C4),
            secondaryFixedDim = Color(0xFFEFD894),
            onSecondaryFixed = Color(0xFF332300),
            onSecondaryFixedVariant = Color(0xFF7A5808),
            tertiaryFixed = Color(0xFFFEE2E2),
            tertiaryFixedDim = Color(0xFFFECACA),
            onTertiaryFixed = Color(0xFF450A0A),
            onTertiaryFixedVariant = Color(0xFF991B1B),
        )
    }

    val accentTone = if (!dark) {
        Tone(
            base = scheme.primary,
            subtle = Color(0xFFE4F4EB),
            onSubtle = scheme.onPrimaryContainer,
        )
    } else {
        Tone(
            base = scheme.primary,
            subtle = Color(0xFF153A2A),
            onSubtle = scheme.onPrimaryContainer,
        )
    }
    return scheme to AppPalette.fromSeed(scheme, dark, accentTone, Color(0xFF165B33))
}

private fun goldAccentColor(dark: Boolean): Color = if (dark) ChampagneGoldBright else ChampagneGoldLight

private fun hollyAccentColor(dark: Boolean): Color = if (dark) HollyCrimsonDark else HollyCrimsonLight

/**
 * Soft, plump, scalloped winter snowflake/star silhouette built with smooth cubic curves
 * between gentle outer lobes and inner valleys so centered badges (`100%`, icons) fit cleanly.
 */
@Immutable
data class FestiveStarShape(
    val points: Int = 8,
    val innerRatio: Float = 0.80f,
) : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline {
        // Cap points: an unbounded count makes the vertex loop an OOM/hang, not a badge.
        val path = buildFestiveStarPath(size, points.coerceIn(3, 64), if (innerRatio.isFinite()) innerRatio.coerceIn(0.45f, 0.96f) else 0.80f)
        return Outline.Generic(path)
    }
}

/**
 * Smooth festive bauble silhouette paired with a warm champagne-gold ornament ring
 * and subtle snowy top specular arc drawn inside [HolidayFrostSurfaceRenderer.Badge].
 */
val FestiveOrnamentShape: Shape = CircleShape

private val DefaultFestiveStarShape = FestiveStarShape()

private fun buildFestiveStarPath(size: Size, points: Int, innerRatio: Float): Path {
    val path = Path()
    val w = size.width
    val h = size.height
    if (!w.isFinite() || !h.isFinite() || w <= 0f || h <= 0f) return path

    val cx = w * 0.5f
    val cy = h * 0.5f
    val rx = cx
    val ry = cy
    val totalVertices = points * 2
    val step = (PI / points).toFloat()
    val startAngle = (-PI * 0.5).toFloat()
    val outerHandle = step * 0.42f
    val innerHandle = step * 0.38f

    fun radiusScale(index: Int): Float = if (index % 2 == 0) 1f else innerRatio
    fun handleScale(index: Int): Float = if (index % 2 == 0) outerHandle else innerHandle

    path.moveTo(cx + rx * cos(startAngle), cy + ry * sin(startAngle))

    for (i in 0 until totalVertices) {
        val next = (i + 1) % totalVertices
        val a0 = startAngle + i * step
        val a1 = startAngle + (i + 1) * step

        val r0 = radiusScale(i)
        val r1 = radiusScale(next)
        val c0 = cos(a0)
        val s0 = sin(a0)
        val c1 = cos(a1)
        val s1 = sin(a1)

        val x0 = cx + rx * r0 * c0
        val y0 = cy + ry * r0 * s0
        val x1 = cx + rx * r1 * c1
        val y1 = cy + ry * r1 * s1

        val h0 = r0 * handleScale(i)
        val h1 = r1 * handleScale(next)

        // Tangent to ellipse at angle a in increasing-angle direction is (-rx * sin(a), ry * cos(a)).
        path.cubicTo(
            x0 - rx * h0 * s0,
            y0 + ry * h0 * c0,
            x1 + rx * h1 * s1,
            y1 - ry * h1 * c1,
            x1,
            y1,
        )
    }
    path.close()
    return path
}

object HolidayFrostSurfaceRenderer : SurfaceRenderer {
    override val id = HOLIDAY_FROST_SURFACE_ID
    override val label = "Holiday Frost"
    override val params = listOf(ParamFrost, ParamGold)

    @Composable
    override fun containerShape(role: SurfaceRole, fallback: Shape): Shape {
        val shapes = LocalDesign.current.shapes
        return when (role) {
            SurfaceRole.Card, SurfaceRole.Dialog -> RoundedCornerShape(shapes.cornerRadius(24.dp))
            SurfaceRole.Tile, SurfaceRole.TilePrimary, SurfaceRole.Panel -> RoundedCornerShape(shapes.cornerRadius(20.dp))
            // CircleShape would stay pill-round at cornerScale 0 (square design);
            // the caller's fallback already encodes that scale.
            SurfaceRole.Chip -> if (shapes.scale <= 0.02f) fallback else CircleShape
            else -> fallback
        }
    }

    @Composable
    override fun badgeShape(role: BadgeRole, variant: Int): Shape = when (role) {
        BadgeRole.Hero, BadgeRole.Status, BadgeRole.Watermark -> DefaultFestiveStarShape
        BadgeRole.Icon, BadgeRole.Avatar -> FestiveOrnamentShape
    }

    @Composable
    override fun Badge(
        role: BadgeRole,
        fill: Color,
        modifier: Modifier,
        variant: Int,
        borderColor: Color?,
        content: @Composable BoxScope.() -> Unit,
    ) = FestiveBadgeImpl(role, fill, modifier, variant, borderColor, content)

    @Composable
    override fun TopBarDecoration(modifier: Modifier) = FestiveGarlandImpl(modifier)

    @Composable
    override fun Container(
        role: SurfaceRole,
        modifier: Modifier,
        shape: Shape,
        fill: Color,
        borderColor: Color?,
        onClick: (() -> Unit)?,
        padding: PaddingValues,
        content: @Composable BoxScope.() -> Unit,
    ) {
        val scheme = MaterialTheme.colorScheme
        val design = LocalDesign.current
        val dark = scheme.surface.luminance() < 0.5f
        val frost = design.param(PARAM_FROST, 0.65f)
        val gold = design.param(PARAM_GOLD, 0.75f)
        val borderScale = design.config.borderScaleSafe

        val warmTint = if (dark) Color(0xFF14241D) else Color(0xFFFFFDF8)
        val surfaceFill = when (role) {
            SurfaceRole.TilePrimary -> fill
            SurfaceRole.Dialog, SurfaceRole.Sheet, SurfaceRole.Toast -> lerp(fill, warmTint, if (dark) 0.14f else 0.25f)
            SurfaceRole.TopBar, SurfaceRole.Input -> lerp(fill, warmTint, 0.08f)
            else -> lerp(fill, warmTint, if (dark) 0.12f else 0.18f)
        }

        val roleFrostFactor = when (role) {
            SurfaceRole.Card, SurfaceRole.Panel, SurfaceRole.Dialog, SurfaceRole.Sheet -> 1f
            SurfaceRole.Tile, SurfaceRole.TilePrimary, SurfaceRole.Toast -> 0.78f
            SurfaceRole.Chip -> 0.55f
            SurfaceRole.TopBar, SurfaceRole.Input -> 0.35f
        }
        val frostStrength = (frost * roleFrostFactor).coerceIn(0f, 1f)

        val baseBorder = borderColor ?: when (role) {
            SurfaceRole.TilePrimary -> scheme.primary.copy(alpha = 0.45f)
            SurfaceRole.Panel -> scheme.outlineVariant
            else -> scheme.outlineVariant
        }
        val goldColor = goldAccentColor(dark)
        val goldFactor = when (role) {
            SurfaceRole.Card, SurfaceRole.Dialog, SurfaceRole.Sheet, SurfaceRole.Toast -> gold
            SurfaceRole.Tile, SurfaceRole.TilePrimary, SurfaceRole.Panel -> gold * 0.8f
            SurfaceRole.Chip -> gold * 0.72f
            SurfaceRole.TopBar, SurfaceRole.Input -> gold * 0.42f
        }.coerceIn(0f, 1f)

        val borderWidth = if (borderScale <= 0.02f) {
            0.dp
        } else {
            val baseDp = if (borderColor != null || role == SurfaceRole.Dialog || role == SurfaceRole.Toast) 1.15f else 0.9f
            (baseDp * borderScale).coerceIn(0.5f, 2.4f).dp
        }

        val borderBrush = Brush.linearGradient(
            colors = listOf(
                lerp(baseBorder, goldColor.copy(alpha = if (dark) 0.56f else 0.62f), goldFactor * 0.85f),
                lerp(baseBorder, scheme.primary.copy(alpha = if (dark) 0.34f else 0.32f), 0.35f),
                lerp(baseBorder, goldColor.copy(alpha = if (dark) 0.42f else 0.48f), goldFactor * 0.65f),
            ),
        )

        val frostHighlight = if (dark) FrostWhite else Color.White
        val frostEdgeCool = if (dark) Color(0xFFBFE6FF) else Color(0xFFD9EEFA)

        val m = modifier
            .clip(shape)
            .background(surfaceFill, shape)
            .drawWithContent {
                drawContent()
                if (frostStrength > 0.02f && size.height > 0f) {
                    // Soft snow-cap frost sheen kept shallow at the top rim so text contrast stays crisp.
                    val capHeight = (size.height * 0.22f).coerceAtMost(34.dp.toPx())
                    val topAlpha = (if (dark) 0.13f else 0.42f) * frostStrength
                    drawRect(
                        brush = Brush.verticalGradient(
                            colors = listOf(
                                frostHighlight.copy(alpha = topAlpha),
                                frostEdgeCool.copy(alpha = topAlpha * 0.28f),
                                Color.Transparent,
                            ),
                            startY = 0f,
                            endY = capHeight,
                        ),
                        topLeft = Offset.Zero,
                        size = Size(size.width, capHeight),
                    )
                    drawLine(
                        brush = Brush.horizontalGradient(
                            colors = listOf(
                                Color.Transparent,
                                frostHighlight.copy(alpha = (if (dark) 0.28f else 0.72f) * frostStrength),
                                goldColor.copy(alpha = (if (dark) 0.22f else 0.34f) * goldFactor),
                                frostHighlight.copy(alpha = (if (dark) 0.24f else 0.65f) * frostStrength),
                                Color.Transparent,
                            ),
                        ),
                        start = Offset(0f, 0.75.dp.toPx()),
                        end = Offset(size.width, 0.75.dp.toPx()),
                        strokeWidth = 1.25.dp.toPx(),
                    )
                }
            }
            .then(if (borderWidth > 0.dp) Modifier.border(borderWidth, borderBrush, shape) else Modifier)
            .then(if (onClick != null) Modifier.clickable(role = Role.Button, onClick = onClick) else Modifier)
            .padding(padding)

        Box(m, content = content)
    }
}

@Composable
private fun FestiveBadgeImpl(
    role: BadgeRole,
    fill: Color,
    modifier: Modifier,
    variant: Int,
    borderColor: Color?,
    content: @Composable BoxScope.() -> Unit,
) {
    val scheme = MaterialTheme.colorScheme
    val design = LocalDesign.current
    val dark = scheme.surface.luminance() < 0.5f
    val gold = design.param(PARAM_GOLD, 0.75f)
    val frost = design.param(PARAM_FROST, 0.65f)
    val borderScale = design.config.borderScaleSafe
    val goldColor = goldAccentColor(dark)
    val shape = HolidayFrostSurfaceRenderer.badgeShape(role, variant)
    val isOrnament = role == BadgeRole.Icon || role == BadgeRole.Avatar

    val borderWidth = if (borderScale <= 0.02f && borderColor == null) {
        0.dp
    } else {
        val baseDp = when {
            borderColor != null -> 1.35f
            role == BadgeRole.Hero -> 1.4f
            isOrnament -> 1.3f
            else -> 1.2f
        }
        (baseDp * borderScale.coerceAtLeast(0.5f)).coerceIn(0.6f, 2.4f).dp
    }

    val goldAlpha = (if (dark) 0.74f else 0.82f) * (0.35f + 0.65f * gold)
    val topRim = lerp(FrostWhite, ChampagneGoldBright, 0.68f).copy(alpha = goldAlpha)
    val midRim = borderColor?.let { lerp(it, goldColor, 0.45f * gold) }
        ?: goldColor.copy(alpha = (if (dark) 0.60f else 0.70f) * (0.32f + 0.68f * gold))
    val bottomRim = lerp(midRim, goldColor, 0.5f * gold).copy(alpha = (if (dark) 0.52f else 0.60f) * (0.32f + 0.68f * gold))
    val rimBrush = Brush.linearGradient(colors = listOf(topRim, midRim, bottomRim))

    Box(
        modifier = modifier
            .clip(shape)
            .background(fill, shape)
            .drawBehind {
                if (size.minDimension <= 0f) return@drawBehind
                if (!isOrnament && frost > 0.04f) {
                    // Subtle snowy top-edge frost glaze behind star badge content so text stays crisp.
                    drawRect(
                        brush = Brush.verticalGradient(
                            colors = listOf(
                                FrostWhite.copy(alpha = (if (dark) 0.22f else 0.44f) * frost),
                                Color.Transparent,
                            ),
                            startY = 0f,
                            endY = size.height * 0.44f,
                        ),
                    )
                }
                if (gold > 0.05f && role != BadgeRole.Avatar) {
                    drawRect(
                        brush = Brush.verticalGradient(
                            colors = listOf(
                                Color.Transparent,
                                goldColor.copy(alpha = (if (dark) 0.14f else 0.12f) * gold),
                            ),
                            startY = size.height * 0.58f,
                            endY = size.height,
                        ),
                    )
                }
            }
            .drawWithContent {
                drawContent()
                if (isOrnament && frost > 0.04f && size.minDimension > 0f) {
                    // Glossy snow-cap specular arc inside festive bauble ornaments.
                    val inset = (size.minDimension * 0.14f).coerceAtLeast(3.dp.toPx())
                    val arcW = (size.width - inset * 2f).coerceAtLeast(0f)
                    val arcH = (size.height - inset * 2f).coerceAtLeast(0f)
                    if (arcW > 0f && arcH > 0f) {
                        val specularAlpha = (if (dark) 0.38f else 0.68f) * frost * if (role == BadgeRole.Avatar) 0.72f else 1f
                        drawArc(
                            brush = Brush.horizontalGradient(
                                colors = listOf(
                                    Color.Transparent,
                                    FrostWhite.copy(alpha = specularAlpha),
                                    Color.White.copy(alpha = specularAlpha),
                                    Color.Transparent,
                                ),
                                startX = inset,
                                endX = size.width - inset,
                            ),
                            startAngle = -132f,
                            sweepAngle = 84f,
                            useCenter = false,
                            topLeft = Offset(inset, inset),
                            size = Size(arcW, arcH),
                            style = Stroke(
                                width = (size.minDimension * 0.055f).coerceIn(1.2.dp.toPx(), 2.4.dp.toPx()),
                                cap = StrokeCap.Round,
                            ),
                        )
                    }
                }
            }
            .then(if (borderWidth > 0.dp) Modifier.border(borderWidth, rimBrush, shape) else Modifier),
        contentAlignment = Alignment.Center,
        content = content,
    )
}

object HolidayGlowControlRenderer : ControlRenderer {
    override val id = HOLIDAY_GLOW_CONTROLS_ID
    override val label = "Holiday Glow"
    override val params = listOf(ParamGold, ParamFrost)

    @Composable
    override fun Button(
        onPress: (() -> Unit)?,
        modifier: Modifier,
        kind: ButtonKind,
        size: ButtonSize,
        prefix: ImageVector?,
        content: @Composable RowScope.() -> Unit,
    ) {
        val scheme = MaterialTheme.colorScheme
        val design = LocalDesign.current
        val dark = scheme.surface.luminance() < 0.5f
        val gold = design.param(PARAM_GOLD, 0.75f)
        val frost = design.param(PARAM_FROST, 0.65f)
        val shape = design.shapes.pill
        val enabled = onPress != null
        val goldColor = goldAccentColor(dark)
        val hollyColor = hollyAccentColor(dark)

        val fillColor = when (kind) {
            ButtonKind.Primary -> scheme.primary
            ButtonKind.Tonal -> lerp(scheme.primaryContainer, if (dark) Color(0xFF1A3A2C) else Color(0xFFEDF7F2), 0.3f)
            ButtonKind.Outline -> if (dark) scheme.surfaceContainerLow.copy(alpha = 0.65f) else SnowWarmWhite.copy(alpha = 0.85f)
            ButtonKind.Ghost -> Color.Transparent
            ButtonKind.Danger -> if (dark) scheme.error else hollyColor
        }
        val contentColor = when (kind) {
            ButtonKind.Primary -> scheme.onPrimary
            ButtonKind.Tonal -> scheme.onPrimaryContainer
            ButtonKind.Outline -> scheme.primary
            ButtonKind.Ghost -> scheme.primary
            ButtonKind.Danger -> if (dark) scheme.onError else Color.White
        }

        val borderWidth = if (kind == ButtonKind.Ghost || design.config.borderScaleSafe <= 0.02f) {
            0.dp
        } else {
            val base = when (kind) {
                ButtonKind.Primary, ButtonKind.Danger -> 1.25f
                ButtonKind.Outline -> 1.15f
                ButtonKind.Tonal -> 1.0f
                ButtonKind.Ghost -> 0f
            }
            (base * design.config.borderScaleSafe).coerceIn(0.6f, 2.4f).dp
        }

        val borderBrush = when (kind) {
            ButtonKind.Primary, ButtonKind.Danger -> Brush.verticalGradient(
                colors = listOf(
                    lerp(Color.White.copy(alpha = 0.45f), ChampagneGoldBright, gold).copy(alpha = 0.72f * (0.4f + 0.6f * gold)),
                    goldColor.copy(alpha = 0.42f * (0.35f + 0.65f * gold)),
                ),
            )
            ButtonKind.Tonal, ButtonKind.Outline -> Brush.linearGradient(
                colors = listOf(
                    scheme.primary.copy(alpha = if (dark) 0.45f else 0.38f),
                    FrostWhite.copy(alpha = (if (dark) 0.26f else 0.75f) * frost),
                    goldColor.copy(alpha = 0.48f * gold),
                ),
            )
            ButtonKind.Ghost -> Brush.linearGradient(listOf(Color.Transparent, Color.Transparent))
        }

        val showSheen = (kind == ButtonKind.Primary || kind == ButtonKind.Danger || kind == ButtonKind.Tonal) && frost > 0.05f

        Box(
            modifier = modifier
                .defaultMinSize(minHeight = size.min)
                .alpha(if (enabled) 1f else 0.55f)
                .clip(shape)
                .background(fillColor, shape)
                .drawBehind {
                    if (showSheen) {
                        val sheenAlpha = when (kind) {
                            ButtonKind.Primary, ButtonKind.Danger -> if (dark) 0.14f else 0.22f
                            else -> if (dark) 0.10f else 0.34f
                        } * frost
                        drawRect(
                            brush = Brush.verticalGradient(
                                colors = listOf(
                                    Color.White.copy(alpha = sheenAlpha),
                                    Color.Transparent,
                                ),
                                startY = 0f,
                                endY = this.size.height * 0.55f,
                            ),
                        )
                    }
                }
                .then(if (borderWidth > 0.dp) Modifier.border(borderWidth, borderBrush, shape) else Modifier)
                .clickable(enabled = enabled, role = Role.Button, onClick = { onPress?.invoke() })
                .padding(size.padding),
            contentAlignment = Alignment.Center,
        ) {
            CompositionLocalProvider(LocalContentColor provides contentColor) {
                ProvideTextStyle(MaterialTheme.typography.labelLarge) {
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(size.gap, Alignment.CenterHorizontally),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        prefix?.let { Icon(it, contentDescription = null, modifier = Modifier.size(18.dp)) }
                        content()
                    }
                }
            }
        }
    }

    @Composable
    override fun ActionButton(
        phase: ActionPhase,
        onPress: (() -> Unit)?,
        modifier: Modifier,
        size: ButtonSize,
        idleLabel: String,
        busyLabel: String,
        doneLabel: String,
        icon: ImageVector?,
    ) {
        val scheme = MaterialTheme.colorScheme
        val tones = AppTheme.tones
        val design = LocalDesign.current
        val dark = scheme.surface.luminance() < 0.5f
        val gold = design.param(PARAM_GOLD, 0.75f)
        val reduced = isReducedMotion()
        val shape = design.shapes.pill
        val goldColor = goldAccentColor(dark)

        val label = when (phase) {
            ActionPhase.Idle -> idleLabel
            ActionPhase.Busy -> busyLabel
            ActionPhase.Done -> doneLabel
        }
        val enabled = phase == ActionPhase.Idle && onPress != null

        val targetFill = when (phase) {
            ActionPhase.Idle -> scheme.primary
            ActionPhase.Busy -> lerp(scheme.primary, goldColor, if (dark) 0.16f else 0.14f)
            ActionPhase.Done -> tones.success.base
        }
        val targetContent = when (phase) {
            ActionPhase.Done -> if (dark) scheme.surface else Color.White
            else -> scheme.onPrimary
        }
        val fill by animateColorAsState(targetFill, label = "holiday.action.fill")
        val contentColor by animateColorAsState(targetContent, label = "holiday.action.content")

        val sheenPos = if (phase == ActionPhase.Busy && !reduced) {
            val transition = rememberInfiniteTransition(label = "holiday.action.sheen")
            val t by transition.animateFloat(
                initialValue = -0.35f,
                targetValue = 1.35f,
                animationSpec = infiniteRepeatable(tween(1500, easing = LinearEasing), RepeatMode.Restart),
                label = "holiday.action.sheen.pos",
            )
            t
        } else {
            -1f
        }

        val borderWidth = if (design.config.borderScaleSafe <= 0.02f) {
            0.dp
        } else {
            (1.3f * design.config.borderScaleSafe).coerceIn(0.6f, 2.4f).dp
        }
        val rimBrush = Brush.linearGradient(
            colors = listOf(
                ChampagneGoldBright.copy(alpha = (if (phase == ActionPhase.Done) 0.9f else 0.72f) * (0.35f + 0.65f * gold)),
                goldColor.copy(alpha = 0.55f * (0.35f + 0.65f * gold)),
            ),
        )

        Box(
            modifier = modifier
                .defaultMinSize(minHeight = size.min)
                .alpha(if (phase == ActionPhase.Idle && onPress == null) 0.55f else 1f)
                .clip(shape)
                .background(fill, shape)
                .drawBehind {
                    drawRect(
                        brush = Brush.verticalGradient(
                            colors = listOf(
                                ChampagneGoldBright.copy(alpha = (if (dark) 0.14f else 0.22f) * gold),
                                Color.Transparent,
                            ),
                            startY = 0f,
                            endY = this.size.height * 0.55f,
                        ),
                    )
                    if (sheenPos >= -0.35f && this.size.width > 0f) {
                        val cx = sheenPos * this.size.width
                        val band = this.size.width * 0.28f
                        drawRect(
                            brush = Brush.horizontalGradient(
                                colors = listOf(
                                    Color.Transparent,
                                    ChampagneGoldBright.copy(alpha = 0.34f * (0.4f + 0.6f * gold)),
                                    Color.Transparent,
                                ),
                                startX = cx - band,
                                endX = cx + band,
                            ),
                        )
                    }
                }
                .then(if (borderWidth > 0.dp) Modifier.border(borderWidth, rimBrush, shape) else Modifier)
                .clickable(enabled = enabled, role = Role.Button, onClick = { onPress?.invoke() })
                .padding(size.padding),
            contentAlignment = Alignment.Center,
        ) {
            CompositionLocalProvider(LocalContentColor provides contentColor) {
                ProvideTextStyle(MaterialTheme.typography.labelLarge) {
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(size.gap, Alignment.CenterHorizontally),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        when (phase) {
                            ActionPhase.Busy -> CircularProgressIndicator(
                                modifier = Modifier.size(16.dp),
                                strokeWidth = 2.dp,
                                color = contentColor,
                            )
                            ActionPhase.Done -> Icon(Lucide.Check, contentDescription = null, modifier = Modifier.size(18.dp))
                            ActionPhase.Idle -> icon?.let { Icon(it, contentDescription = null, modifier = Modifier.size(18.dp)) }
                        }
                        Text(label, maxLines = 1)
                    }
                }
            }
        }
    }

    @Composable
    override fun IconAction(
        onPress: (() -> Unit)?,
        label: String,
        modifier: Modifier,
        kind: IconActionKind,
        content: @Composable () -> Unit,
    ) {
        val scheme = MaterialTheme.colorScheme
        val design = LocalDesign.current
        val dark = scheme.surface.luminance() < 0.5f
        val gold = design.param(PARAM_GOLD, 0.75f)
        val frost = design.param(PARAM_FROST, 0.65f)
        val shape = design.shapes.pill
        val enabled = onPress != null
        val goldColor = goldAccentColor(dark)

        val bgColor = when (kind) {
            IconActionKind.Plain -> Color.Transparent
            IconActionKind.Tonal -> scheme.primaryContainer.copy(alpha = if (dark) 0.72f else 0.85f)
            IconActionKind.Outline -> if (dark) scheme.surfaceContainerLow.copy(alpha = 0.65f) else SnowWarmWhite.copy(alpha = 0.85f)
            IconActionKind.Filled -> scheme.primary
        }
        val iconTint = when (kind) {
            IconActionKind.Plain -> scheme.onSurfaceVariant
            IconActionKind.Tonal -> scheme.onPrimaryContainer
            IconActionKind.Outline -> scheme.primary
            IconActionKind.Filled -> scheme.onPrimary
        }

        val borderWidth = if (kind == IconActionKind.Plain || design.config.borderScaleSafe <= 0.02f) {
            0.dp
        } else {
            (1.05f * design.config.borderScaleSafe).coerceIn(0.55f, 2.2f).dp
        }
        val rimBrush = Brush.linearGradient(
            colors = listOf(
                goldColor.copy(alpha = (if (kind == IconActionKind.Filled) 0.72f else 0.52f) * (0.35f + 0.65f * gold)),
                FrostWhite.copy(alpha = (if (dark) 0.25f else 0.7f) * frost),
            ),
        )

        Box(
            modifier = modifier
                .size(48.dp) // 48dp touch target (DESIGN-REVIEW P1 #10, as in Expressive)
                .alpha(if (enabled) 1f else 0.55f)
                .clip(shape)
                .background(bgColor, shape)
                .then(if (borderWidth > 0.dp) Modifier.border(borderWidth, rimBrush, shape) else Modifier)
                .clickable(enabled = enabled, role = Role.Button, onClick = { onPress?.invoke() })
                .semantics { contentDescription = label },
            contentAlignment = Alignment.Center,
        ) {
            CompositionLocalProvider(LocalContentColor provides iconTint) {
                content()
            }
        }
    }

    @Composable
    override fun ChoiceChip(
        selected: Boolean,
        onClick: () -> Unit,
        label: String,
        modifier: Modifier,
        icon: ImageVector?,
        enabled: Boolean,
    ) {
        val scheme = MaterialTheme.colorScheme
        val design = LocalDesign.current
        val dark = scheme.surface.luminance() < 0.5f
        val gold = design.param(PARAM_GOLD, 0.75f)
        val frost = design.param(PARAM_FROST, 0.65f)
        val shape = design.shapes.chip
        val goldColor = goldAccentColor(dark)
        val hollyColor = hollyAccentColor(dark)

        val bg by animateColorAsState(
            targetValue = if (selected) {
                scheme.primaryContainer
            } else {
                if (dark) scheme.surfaceContainerLow else SnowWarmWhite
            },
            label = "holiday.chip.bg",
        )
        val fg by animateColorAsState(
            targetValue = if (selected) scheme.onPrimaryContainer else scheme.onSurfaceVariant,
            label = "holiday.chip.fg",
        )
        val borderWidth = if (design.config.borderScaleSafe <= 0.02f) {
            0.dp
        } else {
            val base = if (selected) 1.35f else 0.9f
            (base * design.config.borderScaleSafe).coerceIn(0.55f, 2.2f).dp
        }
        val borderBrush = if (selected) {
            Brush.linearGradient(
                colors = listOf(
                    goldColor.copy(alpha = 0.85f * (0.4f + 0.6f * gold)),
                    hollyColor.copy(alpha = if (dark) 0.68f else 0.58f),
                    goldColor.copy(alpha = 0.75f * (0.4f + 0.6f * gold)),
                ),
            )
        } else {
            Brush.linearGradient(
                colors = listOf(
                    scheme.outlineVariant,
                    FrostWhite.copy(alpha = (if (dark) 0.16f else 0.65f) * frost),
                ),
            )
        }

        Box(
            modifier = modifier
                .defaultMinSize(minHeight = 36.dp)
                .alpha(if (enabled) 1f else 0.55f)
                .clip(shape)
                .background(bg, shape)
                .then(if (borderWidth > 0.dp) Modifier.border(borderWidth, borderBrush, shape) else Modifier)
                .clickable(enabled = enabled, role = Role.Checkbox, onClick = onClick)
                .semantics { this.selected = selected; toggleableState = if (selected) ToggleableState.On else ToggleableState.Off }
                .padding(horizontal = 12.dp, vertical = 7.dp),
            contentAlignment = Alignment.Center,
        ) {
            CompositionLocalProvider(LocalContentColor provides fg) {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    if (icon != null) {
                        Icon(
                            icon,
                            contentDescription = null,
                            modifier = Modifier.size(16.dp),
                            tint = if (selected) hollyColor else fg,
                        )
                    } else if (selected) {
                        Box(
                            Modifier
                                .size(6.dp)
                                .clip(CircleShape)
                                .background(hollyColor),
                        )
                    }
                    Text(label, style = MaterialTheme.typography.labelLarge, maxLines = 1)
                }
            }
        }
    }

    @Composable
    override fun Switch(
        checked: Boolean,
        onCheckedChange: ((Boolean) -> Unit)?,
        modifier: Modifier,
        enabled: Boolean,
    ) = FestiveSwitchImpl(checked, onCheckedChange, modifier, enabled)

    @Composable
    override fun Slider(
        value: Float,
        onValueChange: (Float) -> Unit,
        modifier: Modifier,
        valueRange: ClosedFloatingPointRange<Float>,
        enabled: Boolean,
        onValueChangeFinished: (() -> Unit)?,
    ) = FestiveSliderImpl(value, onValueChange, modifier, valueRange, enabled, onValueChangeFinished)

    @Composable
    override fun SlideToConfirm(
        label: String,
        confirmedLabel: String,
        confirmed: Boolean,
        onConfirm: () -> Unit,
        modifier: Modifier,
        enabled: Boolean,
    ) = FestiveSlideToConfirmImpl(label, confirmedLabel, confirmed, onConfirm, modifier, enabled)

    @Composable
    override fun ProgressTrack(
        progress: Float,
        color: Color,
        modifier: Modifier,
        height: Dp,
        trackColor: Color,
        haloColor: Color,
        threshold: Float?,
        marker: Float?,
    ) = FestiveProgressTrackImpl(progress, color, modifier, height, trackColor, haloColor, threshold, marker)

    @Composable
    override fun SegmentedChrome(
        modifier: Modifier,
        content: @Composable BoxScope.() -> Unit,
    ) = FestiveSegmentedChromeImpl(modifier, content)

    @Composable
    override fun SegmentedPill(
        modifier: Modifier,
        fill: Color,
        borderColor: Color?,
    ) = FestiveSegmentedPillImpl(modifier, fill, borderColor)

    override fun iconOverride(featureId: String): ImageVector? = holidayIcon(featureId)

    @Composable
    override fun ThemedIcon(
        icon: ImageVector,
        contentDescription: String?,
        modifier: Modifier,
        tint: Color,
    ) = FestiveHaloIconImpl(icon, contentDescription, modifier, tint)
}

/** Lucide-weight icon over a soft champagne halo that fades out entirely as `holiday.gold` drops to 0. */
@Composable
private fun FestiveHaloIconImpl(
    icon: ImageVector,
    contentDescription: String?,
    modifier: Modifier,
    tint: Color,
) {
    val dark = MaterialTheme.colorScheme.surface.luminance() < 0.5f
    val gold = LocalDesign.current.param(PARAM_GOLD, 0.75f)
    // Bright gold reads as warm light on spruce night; the deeper gold keeps contrast on snow cream.
    val haloColor = if (dark) ChampagneGoldBright else lerp(ChampagneGoldLight, ChampagneGoldBright, 0.4f)
    val haloAlpha = (if (dark) 0.22f else 0.16f) * gold
    Icon(
        icon,
        contentDescription,
        modifier.drawBehind {
            if (haloAlpha <= 0.01f || size.minDimension <= 0f) return@drawBehind
            val radius = size.minDimension * 0.64f
            drawCircle(
                brush = Brush.radialGradient(
                    colors = listOf(
                        haloColor.copy(alpha = haloAlpha),
                        haloColor.copy(alpha = haloAlpha * 0.38f),
                        Color.Transparent,
                    ),
                    center = center,
                    radius = radius,
                ),
                radius = radius,
                center = center,
            )
        },
        tint = tint,
    )
}

/**
 * Top-bar garland: a champagne hairline fading in from both edges toward a centred New Year
 * sparkle, flanked by a holly berry and an evergreen bead on each side. Static (it is always on screen).
 */
@Composable
private fun FestiveGarlandImpl(modifier: Modifier) {
    val scheme = MaterialTheme.colorScheme
    val dark = scheme.surface.luminance() < 0.5f
    val gold = LocalDesign.current.param(PARAM_GOLD, 0.75f)
    val goldColor = goldAccentColor(dark)
    val holly = hollyAccentColor(dark)
    val evergreen = scheme.primary
    val starPath = remember { Path() }

    Canvas(modifier.fillMaxWidth().height(6.dp)) {
        if (size.width <= 0f) return@Canvas
        val strength = 0.35f + 0.65f * gold
        val cx = size.width / 2f
        val cy = size.height / 2f
        val inset = 20.dp.toPx()
        val gap = 19.dp.toPx()
        val lineColor = goldColor.copy(alpha = (if (dark) 0.5f else 0.58f) * strength)

        if (cx - gap > inset) {
            val hair = 0.8.dp.toPx()
            drawLine(
                brush = Brush.horizontalGradient(listOf(Color.Transparent, lineColor), startX = inset, endX = cx - gap),
                start = Offset(inset, cy),
                end = Offset(cx - gap, cy),
                strokeWidth = hair,
                cap = StrokeCap.Round,
            )
            drawLine(
                brush = Brush.horizontalGradient(listOf(lineColor, Color.Transparent), startX = cx + gap, endX = size.width - inset),
                start = Offset(cx + gap, cy),
                end = Offset(size.width - inset, cy),
                strokeWidth = hair,
                cap = StrokeCap.Round,
            )
        }

        for (side in listOf(-1f, 1f)) {
            drawCircle(holly.copy(alpha = if (dark) 0.82f else 0.78f), 1.3.dp.toPx(), Offset(cx + side * 9.dp.toPx(), cy))
            drawCircle(evergreen.copy(alpha = if (dark) 0.78f else 0.72f), 1.05.dp.toPx(), Offset(cx + side * 14.dp.toPx(), cy))
        }

        val arm = size.height / 2f
        val waist = arm * 0.2f
        drawCircle(goldColor.copy(alpha = (if (dark) 0.2f else 0.14f) * gold), arm * 1.25f, Offset(cx, cy))
        starPath.reset()
        starPath.moveTo(cx, cy - arm)
        starPath.cubicTo(cx + waist * 0.4f, cy - waist, cx + waist, cy - waist * 0.4f, cx + arm, cy)
        starPath.cubicTo(cx + waist, cy + waist * 0.4f, cx + waist * 0.4f, cy + waist, cx, cy + arm)
        starPath.cubicTo(cx - waist * 0.4f, cy + waist, cx - waist, cy + waist * 0.4f, cx - arm, cy)
        starPath.cubicTo(cx - waist, cy - waist * 0.4f, cx - waist * 0.4f, cy - waist, cx, cy - arm)
        starPath.close()
        drawPath(starPath, goldColor.copy(alpha = 0.95f * strength))
        drawCircle(SnowWarmWhite.copy(alpha = 0.9f * strength), 0.6.dp.toPx(), Offset(cx, cy))
    }
}

@Composable
private fun FestiveSwitchImpl(
    checked: Boolean,
    onCheckedChange: ((Boolean) -> Unit)?,
    modifier: Modifier,
    enabled: Boolean,
) {
        val scheme = MaterialTheme.colorScheme
        val design = LocalDesign.current
        val dark = scheme.surface.luminance() < 0.5f
        val gold = design.param(PARAM_GOLD, 0.75f)
        val goldColor = goldAccentColor(dark)
        val hollyColor = hollyAccentColor(dark)

        val reduced = isReducedMotion()
        val thumbProgress by animateFloatAsState(
            targetValue = if (checked) 1f else 0f,
            // Reduced motion: snap instead of springing (sibling packs do the same).
            animationSpec = if (reduced) tween(1) else spring(dampingRatio = 0.8f, stiffness = 620f),
            label = "holiday.switch.pos",
        )
        val trackStart by animateColorAsState(
            targetValue = if (checked) scheme.primary else scheme.surfaceContainerHighest,
            label = "holiday.switch.trackStart",
        )
        val trackEnd by animateColorAsState(
            targetValue = if (checked) {
                lerp(scheme.primary, hollyColor, if (dark) 0.22f else 0.18f)
            } else {
                scheme.surfaceContainerHigh
            },
            label = "holiday.switch.trackEnd",
        )
        val trackBorder by animateColorAsState(
            targetValue = if (checked) {
                goldColor.copy(alpha = 0.78f * (0.4f + 0.6f * gold))
            } else {
                scheme.outline.copy(alpha = 0.55f)
            },
            label = "holiday.switch.border",
        )

        val interactionModifier = if (onCheckedChange != null) {
            Modifier.toggleable(
                value = checked,
                enabled = enabled,
                role = Role.Switch,
                onValueChange = onCheckedChange,
            )
        } else {
            // Read-only switch: still announce role + state to TalkBack.
            Modifier.semantics {
                role = Role.Switch
                toggleableState = if (checked) ToggleableState.On else ToggleableState.Off
                if (!enabled) disabled()
            }
        }

        val density = LocalDensity.current
        val trackW = 52.dp
        val trackH = 32.dp
        val thumbSize = 24.dp
        val pad = 4.dp
        val travelPx = with(density) { (trackW - thumbSize - pad * 2).toPx() }
        val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl

        Box(
            modifier = modifier
                .width(trackW)
                .height(trackH)
                .alpha(if (enabled) 1f else 0.55f)
                .clip(CircleShape)
                .background(Brush.horizontalGradient(if (rtl) listOf(trackEnd, trackStart) else listOf(trackStart, trackEnd)), CircleShape)
                .then(
                    if (design.config.borderScaleSafe <= 0.02f) Modifier
                    else Modifier.border(
                        (1.2f * design.config.borderScaleSafe).coerceIn(0.6f, 2.4f).dp,
                        trackBorder,
                        CircleShape,
                    ),
                )
                .then(interactionModifier)
                .padding(pad),
            contentAlignment = Alignment.CenterStart,
        ) {
            Box(
                modifier = Modifier
                    .offset { IntOffset(((if (rtl) -1f else 1f) * thumbProgress.coerceIn(0f, 1f) * travelPx).roundToInt(), 0) }
                    .size(thumbSize)
                    .drawBehind {
                        if (checked && gold > 0.05f) {
                            drawCircle(
                                color = ChampagneGoldBright.copy(alpha = 0.28f * gold),
                                radius = size.minDimension * 0.68f,
                            )
                        }
                    }
                    .clip(CircleShape)
                    .background(SnowWarmWhite, CircleShape)
                    .border(
                        width = if (checked) 1.5.dp else 1.dp,
                        color = if (checked) goldColor else scheme.outlineVariant,
                        shape = CircleShape,
                    ),
                contentAlignment = Alignment.Center,
            ) {
                if (checked) {
                    Icon(
                        Lucide.Check,
                        contentDescription = null,
                        modifier = Modifier.size(13.dp),
                        tint = if (dark) Color(0xFF0A3A22) else scheme.primary,
                    )
                }
            }
        }
    }

/** Fraction of [value] in [lo]..[hi] in Double: a finite Float range wider than
 *  Float.MAX_VALUE (e.g. -3e38..3e38) overflows the span to infinity in Float and
 *  the fraction/value degenerate to NaN, which coerceIn passes through. */
internal fun holidaySliderFraction(value: Float, lo: Float, hi: Float): Float {
    // NaN bounds make span NaN (span <= 0 is false) and -inf..+inf makes the
    // quotient NaN; coerceIn passes NaN through to the thumb position.
    if (!value.isFinite() || !lo.isFinite() || !hi.isFinite()) return 0f
    val span = hi.toDouble() - lo.toDouble()
    if (span <= 0.0) return 0f
    return ((value.toDouble() - lo.toDouble()) / span).coerceIn(0.0, 1.0).toFloat()
}

internal fun holidaySliderValue(norm: Float, lo: Float, hi: Float): Float {
    // Reversed bounds would make coerceIn(lo, hi) below throw; non-finite
    // bounds would hand NaN/infinity to onValueChange.
    if (!lo.isFinite() || !hi.isFinite()) return if (lo.isFinite()) lo else 0f
    if (hi <= lo) return lo
    val n = if (norm.isFinite()) norm.coerceIn(0f, 1f).toDouble() else 0.0
    return (lo.toDouble() + n * (hi.toDouble() - lo.toDouble()))
        .coerceIn(lo.toDouble(), hi.toDouble()).toFloat()
}

@Composable
private fun FestiveSliderImpl(
    value: Float,
    onValueChange: (Float) -> Unit,
    modifier: Modifier,
    valueRange: ClosedFloatingPointRange<Float>,
    enabled: Boolean,
    onValueChangeFinished: (() -> Unit)?,
) {
        val scheme = MaterialTheme.colorScheme
        val design = LocalDesign.current
        val dark = scheme.surface.luminance() < 0.5f
        val gold = design.param(PARAM_GOLD, 0.75f)
        val frost = design.param(PARAM_FROST, 0.65f)
        val goldColor = goldAccentColor(dark)

        // Non-finite value/range must not reach semantics or onValueChange as NaN/∞
        // (coerceIn passes NaN through); mirror the sibling packs' slider guard.
        val rangeStart = if (valueRange.start.isFinite()) valueRange.start else 0f
        val safeEnd = maxOf(if (valueRange.endInclusive.isFinite()) valueRange.endInclusive else rangeStart, rangeStart)
        val clampedValue = if (value.isFinite()) value.coerceIn(rangeStart, safeEnd) else rangeStart
        val fraction = holidaySliderFraction(clampedValue, rangeStart, safeEnd)

        val latestOnChange by rememberUpdatedState(onValueChange)
        val latestOnFinished by rememberUpdatedState(onValueChangeFinished)
        val latestRange by rememberUpdatedState(valueRange)
        val density = LocalDensity.current
        val thumbRadiusPx = with(density) { 11.dp.toPx() }
        val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
        var widthPx by remember { mutableFloatStateOf(1f) }
        var focused by remember { mutableStateOf(false) }

        fun valueForX(x: Float): Float {
            val usable = (widthPx - thumbRadiusPx * 2f).coerceAtLeast(1f)
            val rawF = ((x - thumbRadiusPx) / usable).coerceIn(0f, 1f)
            val f = if (rtl) 1f - rawF else rawF
            val lo = if (latestRange.start.isFinite()) latestRange.start else 0f
            val hi = maxOf(if (latestRange.endInclusive.isFinite()) latestRange.endInclusive else lo, lo)
            return holidaySliderValue(f, lo, hi)
        }

        val trackInactive = scheme.surfaceContainerHighest
        val trackActiveStart = scheme.primary
        val trackActiveEnd = lerp(scheme.primary, goldColor, 0.28f * gold)

        Box(
            modifier = modifier
                .fillMaxWidth()
                .height(48.dp)
                .alpha(if (enabled) 1f else 0.55f)
                .onSizeChanged { widthPx = it.width.toFloat().coerceAtLeast(1f) }
                .semantics {
                    progressBarRangeInfo = ProgressBarRangeInfo(clampedValue, rangeStart..safeEnd)
                    if (!enabled) disabled()
                    if (enabled) {
                        setProgress { target ->
                            val clamped = if (target.isFinite()) target.coerceIn(rangeStart, safeEnd) else rangeStart
                            latestOnChange(clamped)
                            latestOnFinished?.invoke()
                            true
                        }
                    }
                }
                // Keyboard/D-pad path: without focusable the slider is skipped entirely.
                // Left/Right adjust (consumed, so focus does not escape sideways);
                // Up/Down stay free for focus traversal.
                .onPreviewKeyEvent { event ->
                    if (!enabled || event.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
                    // Step in fraction space: a Float span step overflows to infinity
                    // on a wider-than-Float.MAX_VALUE range and jumps to the bound.
                    val step = 0.05f
                    // Physical direction: in RTL the thumb moves left as the value grows.
                    val delta = when (event.key) {
                        Key.DirectionRight -> if (rtl) -step else step
                        Key.DirectionLeft -> if (rtl) step else -step
                        else -> return@onPreviewKeyEvent false
                    }
                    val target = holidaySliderValue(fraction + delta, rangeStart, safeEnd)
                    if (target != clampedValue) {
                        latestOnChange(target)
                        latestOnFinished?.invoke()
                    }
                    true
                }
                .onFocusChanged { focused = it.isFocused }
                .focusable(enabled = enabled)
                // Key on rtl/thumbRadiusPx too: valueForX captures both, so a layout-direction
                // or density change must restart the gesture detectors, not reuse stale values.
                .pointerInput(enabled, rtl, thumbRadiusPx) {
                    if (!enabled) return@pointerInput
                    detectTapGestures { offset ->
                        latestOnChange(valueForX(offset.x))
                        latestOnFinished?.invoke()
                    }
                }
                .pointerInput(enabled, rtl, thumbRadiusPx) {
                    if (!enabled) return@pointerInput
                    detectHorizontalDragGestures(
                        onDragEnd = { latestOnFinished?.invoke() },
                        onDragCancel = { latestOnFinished?.invoke() },
                    ) { change, _ ->
                        change.consume()
                        latestOnChange(valueForX(change.position.x))
                    }
                },
            contentAlignment = Alignment.Center,
        ) {
            Canvas(Modifier.fillMaxSize().graphicsLayer { scaleX = if (rtl) -1f else 1f }) {
                val cy = size.height * 0.5f
                val startX = thumbRadiusPx
                val endX = (size.width - thumbRadiusPx).coerceAtLeast(startX)
                val thumbX = startX + (endX - startX) * fraction
                val trackH = 6.dp.toPx()

                // Inactive frosted winter track.
                drawLine(
                    color = trackInactive,
                    start = Offset(startX, cy),
                    end = Offset(endX, cy),
                    strokeWidth = trackH,
                    cap = StrokeCap.Round,
                )

                // Active evergreen-to-gold track.
                if (thumbX > startX) {
                    drawLine(
                        brush = Brush.horizontalGradient(
                            colors = listOf(trackActiveStart, trackActiveEnd),
                            startX = startX,
                            endX = thumbX,
                        ),
                        start = Offset(startX, cy),
                        end = Offset(thumbX, cy),
                        strokeWidth = trackH,
                        cap = StrokeCap.Round,
                    )
                    if (frost > 0.05f) {
                        drawLine(
                            color = Color.White.copy(alpha = (if (dark) 0.22f else 0.42f) * frost),
                            start = Offset(startX, cy - trackH * 0.22f),
                            end = Offset(thumbX, cy - trackH * 0.22f),
                            strokeWidth = 1.2.dp.toPx(),
                            cap = StrokeCap.Round,
                        )
                    }
                }

                // Warm golden halo behind thumb.
                if (gold > 0.05f) {
                    drawCircle(
                        brush = Brush.radialGradient(
                            colors = listOf(
                                ChampagneGoldBright.copy(alpha = (if (dark) 0.36f else 0.32f) * gold),
                                Color.Transparent,
                            ),
                            center = Offset(thumbX, cy),
                            radius = thumbRadiusPx * 1.65f,
                        ),
                        radius = thumbRadiusPx * 1.65f,
                        center = Offset(thumbX, cy),
                    )
                }

                // Snow-white thumb with warm golden rim.
                drawCircle(
                    color = SnowWarmWhite,
                    radius = thumbRadiusPx * 0.92f,
                    center = Offset(thumbX, cy),
                )
                drawCircle(
                    color = goldColor,
                    radius = thumbRadiusPx * 0.92f,
                    center = Offset(thumbX, cy),
                    style = Stroke(width = 2.dp.toPx()),
                )
                drawCircle(
                    color = scheme.primary,
                    radius = thumbRadiusPx * 0.34f,
                    center = Offset(thumbX, cy),
                )
                // Visible keyboard focus: ring around the thumb.
                if (focused && enabled) {
                    drawCircle(
                        color = scheme.primary,
                        radius = thumbRadiusPx * 1.3f,
                        center = Offset(thumbX, cy),
                        style = Stroke(width = 2.dp.toPx()),
                    )
                }
            }
        }
    }

@Composable
private fun FestiveSlideToConfirmImpl(
    label: String,
    confirmedLabel: String,
    confirmed: Boolean,
    onConfirm: () -> Unit,
    modifier: Modifier,
    enabled: Boolean,
) {
        val scheme = MaterialTheme.colorScheme
        val tones = AppTheme.tones
        val design = LocalDesign.current
        val dark = scheme.surface.luminance() < 0.5f
        val gold = design.param(PARAM_GOLD, 0.75f)
        val frost = design.param(PARAM_FROST, 0.65f)
        val shapes = design.shapes
        val goldColor = goldAccentColor(dark)
        val latestOnConfirm by rememberUpdatedState(onConfirm)
        val latestConfirmed by rememberUpdatedState(confirmed)
        val reduced = isReducedMotion()
        val latestReduced by rememberUpdatedState(reduced)
        val haptics = rememberHaptics()
        val density = LocalDensity.current
        val scope = rememberCoroutineScope()
        val progress = remember { Animatable(if (confirmed) 1f else 0f) }
        // Thumb sits at CenterStart (right in RTL); offset/drag are physical, so both flip sign in RTL.
        val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
        var dragging by remember { mutableStateOf(false) }
        var dragGen by remember { mutableStateOf(0) }
        var focused by remember { mutableStateOf(false) }
        var dragProgress by remember { mutableFloatStateOf(0f) }
        // One confirm per arming: until the parent flips `confirmed` (or the reset
        // below re-arms after a rejection), a second slide or TalkBack double-tap
        // must not fire onConfirm again (same latch as Expressive's slide).
        var fired by remember { mutableStateOf(false) }
        var trackWidthPx by remember { mutableFloatStateOf(1f) }
        val thumbPx = with(density) { 48.dp.toPx() }
        val padPx = with(density) { 4.dp.toPx() }

        // Reduced motion: settle instantly instead of springing the thumb across the track.
        suspend fun settle(target: Float, damping: Float, stiffness: Float) {
            if (latestReduced) progress.snapTo(target)
            else progress.animateTo(target, spring(dampingRatio = damping, stiffness = stiffness))
        }
        LaunchedEffect(confirmed, enabled, reduced) {
            // Disabling mid-drag restarts pointerInput without onDragCancel, which
            // would strand the thumb mid-track; settle it and clear the drag state.
            if (!enabled) dragging = false
            // A reduced-motion toggle mid-drag must not settle the thumb out
            // from under the finger; the drag's own snap/end decides.
            if (!dragging || confirmed) settle(if (confirmed) 1f else 0f, 0.85f, 700f)
        }
        // Parent reset (confirmed true -> false) re-arms; the initial false is a no-op.
        LaunchedEffect(confirmed) { if (!confirmed) fired = false }
        fun fire(): Boolean {
            if (fired) return false
            fired = true
            latestOnConfirm()
            return true
        }
        // Controlled component: if the parent never flips `confirmed`
        // (rejected/async failure), the thumb must not stay parked at the
        // end under an unconfirmed label, and the latch re-arms. The delay
        // is also the window in which a second confirm must not fire.
        suspend fun resetIfUnconfirmed() {
            delay(400)
            if (!latestConfirmed && !dragging) {
                settle(0f, 0.78f, 620f)
                fired = false
            }
        }
        // TalkBack/keyboard confirm: same feedback as the drag path (thumb travels
        // to the end, confirm haptic) and the same re-arm if the parent never flips.
        fun assistConfirm() {
            if (fire()) {
                haptics.confirm()
                scope.launch {
                    settle(1f, 0.82f, 750f)
                    resetIfUnconfirmed()
                }
            }
        }

        val colorSpec = if (reduced) tween<Color>(0) else spring<Color>(dampingRatio = 1f, stiffness = 3200f)
        val trackFill by animateColorAsState(
            targetValue = if (confirmed) tones.success.subtle else scheme.surfaceContainerHigh,
            animationSpec = colorSpec,
            label = "holiday.slide.track",
        )
        val thumbFill by animateColorAsState(
            targetValue = if (confirmed) tones.success.base else scheme.primary,
            animationSpec = colorSpec,
            label = "holiday.slide.thumb",
        )
        val trackBorder = Brush.linearGradient(
            colors = listOf(
                FrostWhite.copy(alpha = (if (dark) 0.25f else 0.75f) * frost),
                goldColor.copy(alpha = 0.58f * (0.35f + 0.65f * gold)),
                scheme.outlineVariant,
            ),
        )
        val thumbRim = Brush.verticalGradient(
            colors = listOf(
                ChampagneGoldBright.copy(alpha = 0.9f * (0.4f + 0.6f * gold)),
                goldColor.copy(alpha = 0.7f * (0.4f + 0.6f * gold)),
            ),
        )

        Box(
            modifier = modifier
                .fillMaxWidth()
                .height(56.dp) // 48dp thumb + 4dp pad each side (was 52dp track / 44dp thumb)
                .alpha(if (enabled || confirmed) 1f else 0.55f)
                .semantics(mergeDescendants = true) {
                    contentDescription = if (confirmed) confirmedLabel else label
                    // Confirmed is a completed state at full alpha, not a disabled action.
                    if (!enabled && !confirmed) disabled()
                    // TalkBack path: the slide gesture alone is not operable (DESIGN-REVIEW P2 #17).
                    // onClick label null, else TalkBack repeats the contentDescription.
                    if (enabled && !confirmed) {
                        role = Role.Button
                        onClick(label = null) { assistConfirm(); true }
                    }
                }
                // Keyboard/D-pad/switch path: shared confirmKeys (per-key hold flags,
                // focus-loss reset; the hand-rolled single flag let Space+Enter double-fire).
                .onFocusChanged { focused = it.isFocused }
                .confirmKeys(enabled, confirmed) { assistConfirm() }
                .clip(shapes.pill)
                .background(trackFill)
                .drawBehind {
                    val p = progress.value.coerceIn(0f, 1f)
                    if (p > 0.01f && !confirmed) {
                        val trailW = (padPx + thumbPx * 0.5f + p * trackWidthPx).coerceAtMost(size.width)
                        drawRect(
                            brush = Brush.horizontalGradient(
                                colors = listOf(
                                    scheme.primary.copy(alpha = if (dark) 0.24f else 0.16f),
                                    goldColor.copy(alpha = (if (dark) 0.24f else 0.22f) * gold),
                                ),
                                startX = if (rtl) size.width else 0f,
                                endX = if (rtl) size.width - trailW else trailW,
                            ),
                            topLeft = Offset(if (rtl) size.width - trailW else 0f, 0f),
                            size = Size(trailW, size.height),
                        )
                    }
                    if (frost > 0.05f) {
                        drawRect(
                            brush = Brush.verticalGradient(
                                colors = listOf(
                                    Color.White.copy(alpha = (if (dark) 0.12f else 0.42f) * frost),
                                    Color.Transparent,
                                ),
                                startY = 0f,
                                endY = size.height * 0.42f,
                            ),
                        )
                    }
                }
                // Visible keyboard focus: thicker solid rim replaces the frosted gradient.
                .then(
                    when {
                        focused && enabled && !confirmed -> Modifier.border(2.5.dp, scheme.primary, shapes.pill)
                        design.config.borderScaleSafe <= 0.02f -> Modifier
                        else -> Modifier.border(
                            (1.15f * design.config.borderScaleSafe).coerceIn(0.6f, 2.4f).dp,
                            trackBorder,
                            shapes.pill,
                        )
                    },
                )
                .onSizeChanged { trackWidthPx = (it.width - thumbPx - padPx * 2f).coerceAtLeast(1f) },
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text = if (confirmed) confirmedLabel else label,
                // Keep the label clear of the thumb at the start edge (RTL mirrors
                // with the thumb) and ellipsise instead of clipping under it.
                modifier = Modifier.fillMaxWidth().padding(start = 56.dp, end = 16.dp),
                style = MaterialTheme.typography.labelLarge,
                color = if (confirmed) tones.success.onSubtle else scheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                textAlign = TextAlign.Center,
            )
            Box(
                modifier = Modifier
                    .align(Alignment.CenterStart)
                    .padding(4.dp)
                    .offset { IntOffset(((if (rtl) -1f else 1f) * progress.value.coerceIn(0f, 1f) * trackWidthPx).roundToInt(), 0) }
                    .size(48.dp)
                    .clip(shapes.pill)
                    .background(thumbFill)
                    .border(1.5.dp, thumbRim, shapes.pill)
                    .pointerInput(enabled, confirmed, rtl) {
                        if (!enabled || confirmed) return@pointerInput
                        detectHorizontalDragGestures(
                            onDragStart = { dragGen++; dragging = true; dragProgress = progress.value.coerceIn(0f, 1f) },
                            onDragEnd = {
                                dragging = false
                                dragGen++
                                val finalProgress = dragProgress
                                scope.launch {
                                    if (finalProgress >= 0.82f) {
                                        haptics.confirm()
                                        settle(1f, 0.82f, 750f)
                                        fire()
                                        resetIfUnconfirmed()
                                    } else {
                                        settle(0f, 0.78f, 620f)
                                        // If the assist path already fired during this
                                        // drag, re-arming now would let a second
                                        // confirm through while the first is still
                                        // being processed; wait out the rejection
                                        // window instead (also covers a reset that
                                        // was skipped mid-drag, else the latch sticks).
                                        if (fired && !latestConfirmed) resetIfUnconfirmed()
                                    }
                                }
                            },
                            onDragCancel = {
                                dragging = false
                                dragGen++
                                // Cancel also fires when enabled/confirmed flips mid-drag;
                                // resetting then would fight the confirmed settle to 1.
                                scope.launch {
                                    if (!latestConfirmed) {
                                        settle(0f, 0.8f, 620f)
                                        // Same latch rule as drag-end: an assist
                                        // confirm fired mid-drag keeps its window.
                                        if (fired) resetIfUnconfirmed()
                                    }
                                }
                            },
                        ) { _, drag ->
                            // Accumulate synchronously: queued snapTo launches can run after
                            // onDragEnd, which must decide from the final position, and a stale
                            // snap must not cancel the settle animation.
                            dragProgress = (dragProgress + (if (rtl) -drag else drag) / trackWidthPx).coerceIn(0f, 1f)
                            val target = dragProgress
                            val gen = dragGen
                            // A snap queued by a previous drag must not land in this one.
                            scope.launch { if (dragging && gen == dragGen) progress.snapTo(target) }
                        }
                    },
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    imageVector = if (confirmed) Lucide.Check else Lucide.ArrowRight.autoMirrored(),
                    contentDescription = null,
                    modifier = Modifier.size(20.dp),
                    tint = if (confirmed) scheme.surface else scheme.onPrimary,
                )
            }
        }
    }

@Composable
private fun FestiveProgressTrackImpl(
    progress: Float,
    color: Color,
    modifier: Modifier,
    height: Dp,
    trackColor: Color,
    haloColor: Color,
    threshold: Float?,
    marker: Float?,
) {
    val scheme = MaterialTheme.colorScheme
    val design = LocalDesign.current
    val dark = scheme.surface.luminance() < 0.5f
    val gold = design.param(PARAM_GOLD, 0.75f)
    val frost = design.param(PARAM_FROST, 0.65f)
    val cornerScale = design.config.cornerScaleSafe
    val borderScale = design.config.borderScaleSafe
    val goldColor = goldAccentColor(dark)
    val ink = scheme.onSurface

    // NaN progress/threshold/marker would draw at NaN coordinates (coerceIn passes
    // NaN through); a non-finite/negative height would size the canvas negatively.
    val clamped = if (progress.isFinite()) progress.coerceIn(0f, 1f) else 0f
    val safeThreshold = threshold?.takeIf { it.isFinite() }
    val safeMarker = marker?.takeIf { it.isFinite() }
    val safeHeight = if (height.value.isFinite()) height.coerceAtLeast(0.dp) else 8.dp
    val extra = if (safeThreshold != null || safeMarker != null) 8.dp else 0.dp
    val frostedTrack = lerp(trackColor, if (dark) Color(0xFF15261E) else SnowWarmWhite, if (dark) 0.28f else 0.42f)
    val fillEnd = lerp(color, ChampagneGoldBright, (if (dark) 0.26f else 0.20f) * gold)
    val clipPath = remember { Path() }
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl

    // Mirrored in RTL so fill, threshold and marker run from the start edge.
    Canvas(modifier.fillMaxWidth().height(safeHeight + extra).graphicsLayer { scaleX = if (rtl) -1f else 1f }) {
        if (size.width <= 0f || size.height <= 0f) return@Canvas
        val h = safeHeight.toPx()
        val top = (size.height - h) / 2f
        val r = (h / 2f) * (if (cornerScale.isFinite()) cornerScale.coerceIn(0f, 1f) else 1f)
        val radius = CornerRadius(r, r)

        // Warm frosted winter capsule track.
        drawRoundRect(
            color = frostedTrack,
            topLeft = Offset(0f, top),
            size = Size(size.width, h),
            cornerRadius = radius,
        )
        if (frost > 0.04f) {
            clipPath.reset()
            clipPath.addRoundRect(RoundRect(0f, top, size.width, top + h, radius))
            clipPath(clipPath) {
                drawRect(
                    brush = Brush.verticalGradient(
                        colors = listOf(
                            FrostWhite.copy(alpha = (if (dark) 0.10f else 0.48f) * frost),
                            Color.Transparent,
                        ),
                        startY = top,
                        endY = top + h * 0.55f,
                    ),
                    topLeft = Offset(0f, top),
                    size = Size(size.width, h * 0.55f),
                )
            }
        }

        // Luminous festive progress fill with subtle diagonal candy-ribbon/frost sheen.
        if (clamped > 0f) {
            val fillW = (size.width * clamped).coerceIn(h.coerceAtMost(size.width), size.width)
            clipPath.reset()
            clipPath.addRoundRect(RoundRect(0f, top, fillW, top + h, radius))
            clipPath(clipPath) {
                drawRect(
                    brush = Brush.horizontalGradient(
                        colors = listOf(color, fillEnd),
                        startX = 0f,
                        endX = fillW,
                    ),
                    topLeft = Offset(0f, top),
                    size = Size(fillW, h),
                )
                if (frost > 0.04f) {
                    val stripeStep = (h * 1.45f).coerceAtLeast(10.dp.toPx())
                    val stripeWidth = (h * 0.36f).coerceAtLeast(2.2.dp.toPx())
                    val stripeColor = FrostWhite.copy(alpha = (if (dark) 0.18f else 0.28f) * frost)
                    var x = -h
                    while (x < fillW + h) {
                        drawLine(
                            color = stripeColor,
                            start = Offset(x, top + h),
                            end = Offset(x + h * 0.85f, top),
                            strokeWidth = stripeWidth,
                        )
                        x += stripeStep
                    }
                    drawRect(
                        brush = Brush.verticalGradient(
                            colors = listOf(
                                Color.White.copy(alpha = (if (dark) 0.24f else 0.38f) * frost),
                                Color.Transparent,
                            ),
                            startY = top,
                            endY = top + h * 0.48f,
                        ),
                        topLeft = Offset(0f, top),
                        size = Size(fillW, h * 0.48f),
                    )
                }
            }
        }

        // Delicate golden capsule rim framing the entire winter track.
        if (borderScale > 0.02f) {
            val strokePx = (0.95f * borderScale).coerceIn(0.55f, 1.8f).dp.toPx()
            val half = strokePx * 0.5f
            val innerW = (size.width - strokePx).coerceAtLeast(0f)
            val innerH = (h - strokePx).coerceAtLeast(0f)
            if (innerW > 0f && innerH > 0f) {
                drawRoundRect(
                    brush = Brush.linearGradient(
                        colors = listOf(
                            goldColor.copy(alpha = (if (dark) 0.44f else 0.50f) * (0.35f + 0.65f * gold)),
                            FrostWhite.copy(alpha = (if (dark) 0.20f else 0.62f) * frost),
                            goldColor.copy(alpha = (if (dark) 0.36f else 0.42f) * (0.35f + 0.65f * gold)),
                        ),
                        start = Offset(0f, top),
                        end = Offset(size.width, top + h),
                    ),
                    topLeft = Offset(half, top + half),
                    size = Size(innerW, innerH),
                    cornerRadius = CornerRadius((r - half).coerceAtLeast(0f), (r - half).coerceAtLeast(0f)),
                    style = Stroke(width = strokePx),
                )
            }
        }

        // Warm gold-haloed threshold tick.
        safeThreshold?.let { t ->
            val x = (size.width * t.coerceIn(0f, 1f)).coerceIn(2.dp.toPx(), (size.width - 2.dp.toPx()).coerceAtLeast(2.dp.toPx()))
            val cap = 1.5.dp.toPx()
            drawLine(haloColor, Offset(x, cap), Offset(x, size.height - cap), 7.dp.toPx(), StrokeCap.Round)
            if (gold > 0.04f) {
                drawLine(
                    color = ChampagneGoldBright.copy(alpha = (if (dark) 0.55f else 0.58f) * (0.35f + 0.65f * gold)),
                    start = Offset(x, cap),
                    end = Offset(x, size.height - cap),
                    strokeWidth = 5.dp.toPx(),
                    cap = StrokeCap.Round,
                )
            }
            drawLine(
                color = lerp(ink, goldColor, if (dark) 0.55f else 0.32f),
                start = Offset(x, cap),
                end = Offset(x, size.height - cap),
                strokeWidth = 2.6.dp.toPx(),
                cap = StrokeCap.Round,
            )
        }

        safeMarker?.let { m ->
            val rad = 4.dp.toPx()
            val edge = (h / 2f).coerceAtMost(size.width * 0.5f)
            val cx = (size.width * m.coerceIn(0f, 1f)).coerceIn(edge, (size.width - edge).coerceAtLeast(edge))
            val cy = size.height / 2f
            drawCircle(haloColor, rad + 2.5.dp.toPx(), Offset(cx, cy))
            drawCircle(SnowWarmWhite, rad, Offset(cx, cy))
            drawCircle(goldColor, rad, Offset(cx, cy), style = Stroke(width = 1.6.dp.toPx()))
            drawCircle(scheme.primary, rad * 0.36f, Offset(cx, cy))
        }
    }
}

@Composable
private fun FestiveSegmentedChromeImpl(
    modifier: Modifier,
    content: @Composable BoxScope.() -> Unit,
) {
    val scheme = MaterialTheme.colorScheme
    val design = LocalDesign.current
    val dark = scheme.surface.luminance() < 0.5f
    val gold = design.param(PARAM_GOLD, 0.75f)
    val frost = design.param(PARAM_FROST, 0.65f)
    val borderScale = design.config.borderScaleSafe
    val shape = design.shapes.pill
    val goldColor = goldAccentColor(dark)

    val containerFill = if (dark) {
        lerp(scheme.surfaceContainerHigh, Color(0xFF10221A), 0.55f)
    } else {
        lerp(scheme.surfaceContainerLow, SnowWarmWhite, 0.62f)
    }
    val borderWidth = if (borderScale <= 0.02f) {
        0.dp
    } else {
        (1.1f * borderScale).coerceIn(0.6f, 2.2f).dp
    }
    val borderBrush = Brush.linearGradient(
        colors = listOf(
            lerp(scheme.outlineVariant, goldColor, 0.72f * gold).copy(alpha = if (dark) 0.58f else 0.68f),
            lerp(scheme.outlineVariant, FrostWhite, (if (dark) 0.35f else 0.75f) * frost).copy(alpha = if (dark) 0.45f else 0.80f),
            lerp(scheme.outlineVariant, goldColor, 0.62f * gold).copy(alpha = if (dark) 0.52f else 0.60f),
        ),
    )

    Box(
        modifier = modifier
            .clip(shape)
            .background(containerFill, shape)
            .drawBehind {
                if (frost > 0.04f && size.height > 0f) {
                    drawRect(
                        brush = Brush.verticalGradient(
                            colors = listOf(
                                FrostWhite.copy(alpha = (if (dark) 0.11f else 0.50f) * frost),
                                Color.Transparent,
                            ),
                            startY = 0f,
                            endY = size.height * 0.44f,
                        ),
                    )
                }
            }
            .then(if (borderWidth > 0.dp) Modifier.border(borderWidth, borderBrush, shape) else Modifier),
        content = content,
    )
}

@Composable
private fun FestiveSegmentedPillImpl(
    modifier: Modifier,
    fill: Color,
    borderColor: Color?,
) {
    val scheme = MaterialTheme.colorScheme
    val design = LocalDesign.current
    val dark = scheme.surface.luminance() < 0.5f
    val gold = design.param(PARAM_GOLD, 0.75f)
    val frost = design.param(PARAM_FROST, 0.65f)
    val borderScale = design.config.borderScaleSafe
    val shape = design.shapes.pill
    val goldColor = goldAccentColor(dark)

    val pillBrush = Brush.verticalGradient(
        colors = listOf(
            lerp(fill, if (dark) ChampagneGoldBright else SnowWarmWhite, (if (dark) 0.14f else 0.22f) * gold),
            fill,
        ),
    )
    val borderWidth = if (borderScale <= 0.02f && borderColor == null) {
        0.dp
    } else {
        (1.25f * borderScale.coerceAtLeast(0.5f)).coerceIn(0.65f, 2.2f).dp
    }
    val rimHighlight = ChampagneGoldBright.copy(alpha = (if (dark) 0.86f else 0.92f) * (0.4f + 0.6f * gold))
    val rimBase = borderColor?.let { lerp(it, goldColor, 0.55f * gold) }
        ?: goldColor.copy(alpha = (if (dark) 0.64f else 0.74f) * (0.35f + 0.65f * gold))
    val rimBrush = Brush.linearGradient(
        colors = listOf(
            rimHighlight,
            lerp(rimBase, FrostWhite.copy(alpha = rimBase.alpha), 0.28f * frost),
            rimBase,
        ),
    )

    Box(
        modifier = modifier
            .drawBehind {
                if (gold > 0.05f && size.width > 0f && size.height > 0f) {
                    val glowPad = 1.5.dp.toPx()
                    val r = (size.height * 0.5f) * design.config.cornerScaleSafe.coerceIn(0f, 1f)
                    drawRoundRect(
                        color = goldColor.copy(alpha = (if (dark) 0.14f else 0.16f) * gold),
                        topLeft = Offset(-glowPad, -glowPad),
                        size = Size(size.width + glowPad * 2f, size.height + glowPad * 2f),
                        cornerRadius = CornerRadius(r + glowPad, r + glowPad),
                    )
                }
            }
            .clip(shape)
            .background(pillBrush, shape)
            .drawBehind {
                if (frost > 0.04f && size.height > 0f) {
                    drawRect(
                        brush = Brush.verticalGradient(
                            colors = listOf(
                                FrostWhite.copy(alpha = (if (dark) 0.16f else 0.38f) * frost),
                                Color.Transparent,
                            ),
                            startY = 0f,
                            endY = size.height * 0.55f,
                        ),
                    )
                }
            }
            .then(if (borderWidth > 0.dp) Modifier.border(borderWidth, rimBrush, shape) else Modifier),
    )
}

object HolidayBarNavRenderer : NavBarRenderer {
    override val id = HOLIDAY_BAR_NAV_ID
    override val label = "Holiday Bar"
    override val params = listOf(ParamFrost, ParamGold)

    @Composable
    override fun Draw(
        tabs: List<Feature>,
        position: () -> Float,
        modifier: Modifier,
        trackModifier: Modifier,
        lift: () -> Float,
        dragVelocity: () -> Float,
        filledIcon: (Feature) -> ImageVector,
        itemModifier: @Composable (index: Int, feature: Feature) -> Modifier,
    ) {
        if (tabs.isEmpty()) return
        val scheme = MaterialTheme.colorScheme
        val design = LocalDesign.current
        val dark = scheme.surface.luminance() < 0.5f
        val frost = design.param(PARAM_FROST, 0.65f)
        val gold = design.param(PARAM_GOLD, 0.75f)
        val goldColor = goldAccentColor(dark)

        val maxWidth = (tabs.size * 94).dp.coerceIn(216.dp, 388.dp)
        val barShape = design.shapes.pill
        val barBg = lerp(
            scheme.surfaceContainerHigh,
            if (dark) Color(0xFF12231B) else SnowWarmWhite,
            if (dark) 0.35f else 0.55f,
        ).copy(alpha = if (dark) 0.96f else 0.97f)

        val barRimWidth = if (design.config.borderScaleSafe <= 0.02f) {
            0.dp
        } else {
            (1.1f * design.config.borderScaleSafe).coerceIn(0.6f, 2.2f).dp
        }
        val barRimBrush = Brush.verticalGradient(
            colors = listOf(
                lerp(
                    scheme.outlineVariant,
                    FrostWhite,
                    (if (dark) 0.42f else 0.75f) * frost,
                ).copy(alpha = if (dark) 0.65f else 0.9f),
                lerp(
                    scheme.outlineVariant,
                    goldColor,
                    0.7f * gold,
                ).copy(alpha = if (dark) 0.52f else 0.62f),
            ),
        )

        val restPillFill = if (dark) {
            lerp(scheme.primaryContainer, Color(0xFF1A4331), 0.35f).copy(alpha = 0.72f)
        } else {
            scheme.primaryContainer.copy(alpha = 0.84f)
        }
        val restPillGoldRim = goldColor.copy(alpha = (if (dark) 0.58f else 0.65f) * (0.35f + 0.65f * gold))
        val activeGoldRim = ChampagneGoldBright.copy(alpha = (if (dark) 0.9f else 0.95f) * (0.4f + 0.6f * gold))
        val activeTint = if (dark) scheme.primary else scheme.onPrimaryContainer
        val inactiveTint = scheme.onSurfaceVariant

        val latestPosition by rememberUpdatedState(position)
        val latestLift by rememberUpdatedState(lift)
        val latestVelocity by rememberUpdatedState(dragVelocity)
        val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
        val cornerScale = design.config.cornerScaleSafe

        M3Surface(
            modifier = modifier
                .padding(horizontal = 12.dp)
                .widthIn(max = maxWidth)
                .fillMaxWidth()
                .height(floatingNavBarHeight()),
            shape = barShape,
            color = barBg,
            shadowElevation = (10f * design.config.shadowScaleSafe).coerceAtLeast(0f).dp,
            tonalElevation = 2.dp,
        ) {
            Box(
                Modifier
                    .fillMaxSize()
                    .then(if (barRimWidth > 0.dp) Modifier.border(barRimWidth, barRimBrush, barShape) else Modifier)
                    .then(trackModifier),
            ) {
                Box(
                    Modifier
                        .fillMaxSize()
                        .drawBehind {
                            val count = tabs.size
                            if (count <= 0) return@drawBehind

                            // Crisp winter snow-frost shimmer along the top rim of the dock.
                            if (frost > 0.04f) {
                                val topSheenH = size.height * 0.32f
                                drawRect(
                                    brush = Brush.verticalGradient(
                                        colors = listOf(
                                            FrostWhite.copy(alpha = (if (dark) 0.14f else 0.52f) * frost),
                                            Color.Transparent,
                                        ),
                                        startY = 0f,
                                        endY = topSheenH,
                                    ),
                                    topLeft = Offset.Zero,
                                    size = Size(size.width, topSheenH),
                                )
                            }

                            val pad = FloatingNavBarPad.toPx()
                            val trackW = (size.width - pad * 2f).coerceAtLeast(1f)
                            val trackH = (size.height - pad * 2f).coerceAtLeast(1f)
                            val pos = latestPosition().takeIf { it.isFinite() }?.coerceIn(0f, (count - 1).toFloat()) ?: 0f
                            val slotW = trackW / count

                            val liftNow = latestLift().takeIf { it.isFinite() }?.coerceIn(0f, 1f) ?: 0f
                            val frac = abs(pos - pos.roundToInt()) * 2f
                            val speedStretch = (abs(latestVelocity().takeIf { it.isFinite() } ?: 0f) * 2.8f).coerceIn(0f, 1f)
                            val stretch = maxOf(frac * 0.15f, speedStretch * 0.18f) + liftNow * 0.06f

                            val pillW = (slotW * (1f + stretch)).coerceAtMost(trackW)
                            val extraH = pad * 1.1f * liftNow
                            val pillH = trackH + extraH
                            // Row lays tabs out right-to-left in RTL; the indicator follows (position is a logical index).
                            val centerX = if (rtl) size.width - pad - (pos + 0.5f) * slotW else pad + (pos + 0.5f) * slotW
                            val minLeft = pad - (pad * 0.5f * liftNow)
                            val maxLeft = (size.width - minLeft - pillW).coerceAtLeast(minLeft)
                            val left = (centerX - pillW * 0.5f).coerceIn(minLeft, maxLeft)
                            val top = (size.height - pillH) * 0.5f
                            val r = (pillH * 0.5f) * (if (cornerScale.isFinite()) cornerScale.coerceIn(0f, 1f) else 1f)
                            val radius = CornerRadius(r, r)

                            val activeMotion = maxOf(liftNow, frac * 0.7f)

                            // Soft warm golden glow behind the active indicator pill.
                            if (gold > 0.05f) {
                                val glowPad = 2.dp.toPx()
                                drawRoundRect(
                                    color = goldColor.copy(alpha = (if (dark) 0.14f else 0.18f) * gold * (1f + activeMotion * 0.35f)),
                                    topLeft = Offset(left - glowPad, top - glowPad),
                                    size = Size(pillW + glowPad * 2f, pillH + glowPad * 2f),
                                    cornerRadius = CornerRadius(r + glowPad, r + glowPad),
                                )
                            }

                            val fillAlpha = restPillFill.alpha * (1f - liftNow * 0.28f)
                            drawRoundRect(
                                color = restPillFill.copy(alpha = fillAlpha),
                                topLeft = Offset(left, top),
                                size = Size(pillW, pillH),
                                cornerRadius = radius,
                            )

                            // Top warm-frost specular sheen inside the active pill.
                            val sheenAlpha = ((0.12f + liftNow * 0.12f) * (0.35f + 0.65f * frost)).coerceIn(0f, 0.26f)
                            if (sheenAlpha > 0.004f) {
                                drawRoundRect(
                                    brush = Brush.verticalGradient(
                                        colors = listOf(
                                            Color.White.copy(alpha = sheenAlpha),
                                            Color.Transparent,
                                        ),
                                        startY = top,
                                        endY = top + pillH * 0.68f,
                                    ),
                                    topLeft = Offset(left, top),
                                    size = Size(pillW, pillH),
                                    cornerRadius = radius,
                                )
                            }

                            // Warm champagne-gold border rim around the sliding pill.
                            val rimColor = lerp(restPillGoldRim, activeGoldRim, activeMotion)
                            drawRoundRect(
                                brush = Brush.linearGradient(
                                    colors = listOf(
                                        rimColor,
                                        lerp(rimColor, FrostWhite.copy(alpha = rimColor.alpha), 0.3f * frost),
                                        rimColor,
                                    ),
                                    start = Offset(left, top),
                                    end = Offset(left + pillW, top + pillH),
                                ),
                                topLeft = Offset(left, top),
                                size = Size(pillW, pillH),
                                cornerRadius = radius,
                                style = Stroke(width = (1.15.dp + (activeMotion * 0.45f).dp).toPx()),
                            )
                        },
                )

                Row(
                    Modifier.fillMaxSize().padding(FloatingNavBarPad),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    tabs.forEachIndexed { index, feature ->
                        SharedNavItem(
                            feature = feature,
                            index = index,
                            position = position,
                            activeTint = activeTint,
                            inactiveTint = inactiveTint,
                            filledIcon = filledIcon,
                            modifier = Modifier.weight(1f).fillMaxHeight().then(itemModifier(index, feature)),
                        )
                    }
                }
            }
        }
    }
}
