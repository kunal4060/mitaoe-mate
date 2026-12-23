package mitaoemate.themes.liquidglass

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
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
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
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
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.AbsoluteAlignment
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.drawOutline
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.lerp as lerpDp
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
import mitaoemate.ui.sliderKeys
import mitaoemate.ui.Feature
import mitaoemate.ui.FloatingNavBarPad
import mitaoemate.ui.floatingNavBarHeight
import mitaoemate.ui.Tone
import mitaoemate.ui.rememberHaptics
import mitaoemate.ui.system.ActionPhase
import mitaoemate.ui.system.AtmosphereRenderer
import mitaoemate.ui.system.BadgeRole
import mitaoemate.ui.system.ButtonKind
import mitaoemate.ui.system.ControlRenderer
import mitaoemate.ui.system.DesignConfig
import mitaoemate.ui.system.DesignPreset
import mitaoemate.ui.system.IconActionKind
import mitaoemate.ui.system.LocalDesign
import mitaoemate.ui.system.MOTION_FLUID
import mitaoemate.ui.system.NavBarRenderer
import mitaoemate.ui.system.PreviewKind
import mitaoemate.ui.system.SharedNavItem
import mitaoemate.ui.system.SurfaceRenderer
import mitaoemate.ui.system.SurfaceRole
import mitaoemate.ui.system.ThemePack
import mitaoemate.ui.system.ThemePalette
import mitaoemate.ui.system.isReducedMotion
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sin

private const val LIQUID_CRYSTAL_PALETTE_ID = "liquid_crystal"

/**
 * Liquid Glass theme pack inspired by optical refraction physics:
 * refracting lenses, spring press-swell, droplet merge actions, clear flip/slide lenses,
 * and glossy Fresnel rims.
 */
object LiquidGlassPack : ThemePack {
    override val id = LIQUID_GLASS_ID

    override val preset = DesignPreset(
        id = LIQUID_GLASS_ID,
        label = "Liquid Glass",
        tagline = "Refracting lenses, spring swell & glossy rims",
        badge = "Lab",
        config = DesignConfig(
            presetId = LIQUID_GLASS_ID,
            surfaceId = LIQUID_GLASS_ID,
            controlsId = LIQUID_GLASS_ID,
            navBarId = LIQUID_GLASS_ID,
            atmosphereId = LIQUID_GLASS_GLOW_ATMOSPHERE_ID,
            paletteId = LIQUID_CRYSTAL_PALETTE_ID,
            motionId = MOTION_FLUID,
            cornerScale = 1.1f,
            atmosphereIntensity = 0.45f,
            params = mapOf(
                PARAM_GLASS_BLUR to 0.55f,
                PARAM_GLASS_REFRACTION to 0.65f,
                PARAM_GLASS_DISPERSION to 0.45f,
                PARAM_GLASS_TINT to 0.28f,
                PARAM_GLASS_RIM to 0.75f,
            ),
        ),
        previewPrimary = Color(0xFF0063C4),
        previewSurface = Color(0xFFEAF1F9),
        previewAccent = Color(0xFF67D4FF),
        previewKind = PreviewKind.Glass,
    )

    override val surfaces: List<SurfaceRenderer> = listOf(LiquidGlassSurfaceRenderer)
    override val controls: List<ControlRenderer> = listOf(LiquidGlassControlRenderer)
    override val navBars: List<NavBarRenderer> = listOf(LiquidGlassNavBarRenderer)
    override val atmospheres: List<AtmosphereRenderer> = listOf(LiquidGlassGlowAtmosphere)
    override val palettes: List<ThemePalette> = listOf(CrystalGlassPalette)
}

private val CrystalGlassPalette = ThemePalette(
    id = LIQUID_CRYSTAL_PALETTE_ID,
    label = "Crystal Glass",
    primarySwatch = Color(0xFF0063C4),
    accentSwatch = Color(0xFF67D4FF),
    surfaceSwatch = Color(0xFFEAF1F9),
    resolve = ::resolveCrystalGlassPalette,
)

private fun resolveCrystalGlassPalette(dark: Boolean, pureBlack: Boolean): Pair<ColorScheme, AppPalette> {
    val scheme = if (!dark) {
        lightColorScheme(
            primary = Color(0xFF0063C4),
            onPrimary = Color(0xFFFFFFFF),
            primaryContainer = Color(0xFFD4EBFF),
            onPrimaryContainer = Color(0xFF002B54),
            inversePrimary = Color(0xFF7AD6FF),
            secondary = Color(0xFF3B5C7A),
            onSecondary = Color(0xFFFFFFFF),
            secondaryContainer = Color(0xFFDAE9F7),
            onSecondaryContainer = Color(0xFF0E2F4C),
            tertiary = Color(0xFF5B5CE6),
            onTertiary = Color(0xFFFFFFFF),
            tertiaryContainer = Color(0xFFE3E4FF),
            onTertiaryContainer = Color(0xFF1A1B66),
            background = Color(0xFFEAF1F9),
            onBackground = Color(0xFF0D1726),
            surface = Color(0xFFEAF1F9),
            onSurface = Color(0xFF0D1726),
            surfaceVariant = Color(0xFFDCE6F2),
            onSurfaceVariant = Color(0xFF3E526B),
            surfaceTint = Color(0xFF0063C4),
            inverseSurface = Color(0xFF172233),
            inverseOnSurface = Color(0xFFEEF4FA),
            error = Color(0xFFC82838),
            onError = Color(0xFFFFFFFF),
            errorContainer = Color(0xFFFFDAD8),
            onErrorContainer = Color(0xFF490610),
            outline = Color(0xFF64788F),
            outlineVariant = Color(0xFF808A96),
            scrim = Color(0xFF0A1424),
            surfaceBright = Color(0xFFFFFFFF),
            surfaceDim = Color(0xFFD7E2EE),
            surfaceContainerLowest = Color(0xFFFFFFFF),
            surfaceContainerLow = Color(0xFFF4F8FD),
            surfaceContainer = Color(0xFFECF3FA),
            surfaceContainerHigh = Color(0xFFE1EBF6),
            surfaceContainerHighest = Color(0xFFD6E3F1),
            // Fixed roles are identical in light, dark and pure-black (M3 definition):
            // light accent tones, dark on-Fixed text, variant readable on FixedDim.
            primaryFixed = Color(0xFFD4EBFF),
            primaryFixedDim = Color(0xFFA8D8FF),
            onPrimaryFixed = Color(0xFF002B54),
            onPrimaryFixedVariant = Color(0xFF0059B0),
            secondaryFixed = Color(0xFFDAE9F7),
            secondaryFixedDim = Color(0xFFB9D2EA),
            onSecondaryFixed = Color(0xFF0E2F4C),
            onSecondaryFixedVariant = Color(0xFF395977),
            tertiaryFixed = Color(0xFFE3E4FF),
            tertiaryFixedDim = Color(0xFFC5C7FF),
            onTertiaryFixed = Color(0xFF1A1B66),
            onTertiaryFixedVariant = Color(0xFF4041C3),
        )
    } else {
        val bg = if (pureBlack) Color.Black else Color(0xFF070D17)
        val lowest = if (pureBlack) Color.Black else Color(0xFF050911)
        val low = if (pureBlack) Color(0xFF0F1624) else Color(0xFF111A2B)
        val mid = if (pureBlack) Color(0xFF141E30) else Color(0xFF162238)
        val high = if (pureBlack) Color(0xFF1B273E) else Color(0xFF1E2D47)
        val highest = if (pureBlack) Color(0xFF23324E) else Color(0xFF273959)
        darkColorScheme(
            primary = Color(0xFF67D4FF),
            onPrimary = Color(0xFF031B29),
            primaryContainer = Color(0xFF0E3954),
            onPrimaryContainer = Color(0xFFD4F3FF),
            inversePrimary = Color(0xFF0063C4),
            secondary = Color(0xFFA2C4E4),
            onSecondary = Color(0xFF0C2236),
            secondaryContainer = Color(0xFF182A42),
            onSecondaryContainer = Color(0xFFD8EEFF),
            tertiary = Color(0xFFA78BFA),
            onTertiary = Color(0xFF21104F),
            tertiaryContainer = Color(0xFF33236B),
            onTertiaryContainer = Color(0xFFEBE4FF),
            background = bg,
            onBackground = Color(0xFFF0F6FC),
            surface = bg,
            onSurface = Color(0xFFF0F6FC),
            surfaceVariant = Color(0xFF1C2940),
            onSurfaceVariant = Color(0xFFAEC6DE),
            surfaceTint = Color(0xFF67D4FF),
            inverseSurface = Color(0xFFEEF4FA),
            inverseOnSurface = Color(0xFF101929),
            error = Color(0xFFFF6B7A),
            onError = Color(0xFF38000A),
            errorContainer = Color(0xFF66111D),
            onErrorContainer = Color(0xFFFFDADB),
            outline = Color(0xFF5D7494),
            outlineVariant = Color(0xFF436091),
            scrim = Color.Black,
            surfaceBright = Color(0xFF2B3E5E),
            surfaceDim = lowest,
            surfaceContainerLowest = lowest,
            surfaceContainerLow = low,
            surfaceContainer = mid,
            surfaceContainerHigh = high,
            surfaceContainerHighest = highest,
            primaryFixed = Color(0xFFD4EBFF),
            primaryFixedDim = Color(0xFFA8D8FF),
            onPrimaryFixed = Color(0xFF002B54),
            onPrimaryFixedVariant = Color(0xFF0059B0),
            secondaryFixed = Color(0xFFDAE9F7),
            secondaryFixedDim = Color(0xFFB9D2EA),
            onSecondaryFixed = Color(0xFF0E2F4C),
            onSecondaryFixedVariant = Color(0xFF395977),
            tertiaryFixed = Color(0xFFE3E4FF),
            tertiaryFixedDim = Color(0xFFC5C7FF),
            onTertiaryFixed = Color(0xFF1A1B66),
            onTertiaryFixedVariant = Color(0xFF4041C3),
        )
    }
    val accent = Tone(
        base = scheme.primary,
        subtle = if (dark) Color(0xFF0F2D42) else Color(0xFFDDF0FF),
        onSubtle = scheme.onPrimaryContainer,
    )
    return scheme to AppPalette.fromSeed(scheme, dark, accent, scheme.primary)
}

object LiquidGlassSurfaceRenderer : SurfaceRenderer {
    override val id = LIQUID_GLASS_ID
    override val label = "Liquid Glass"
    override val needsBackdrop get() = liveGlassPlatformCapable
    override val params = LiquidGlassThemeParams

    @Composable
    override fun containerShape(role: SurfaceRole, fallback: Shape): Shape {
        val shapes = LocalDesign.current.shapes
        return when (role) {
            SurfaceRole.Chip -> CircleShape
            SurfaceRole.Card, SurfaceRole.Dialog -> RoundedCornerShape(shapes.cornerRadius(26.dp))
            SurfaceRole.Tile, SurfaceRole.TilePrimary, SurfaceRole.Panel ->
                RoundedCornerShape(shapes.cornerRadius(22.dp))
            SurfaceRole.Toast -> RoundedCornerShape(shapes.cornerRadius(28.dp))
            SurfaceRole.Sheet -> RoundedCornerShape(
                topStart = shapes.cornerRadius(28.dp),
                topEnd = shapes.cornerRadius(28.dp),
            )
            SurfaceRole.TopBar, SurfaceRole.Input -> fallback
        }
    }

    @Composable
    override fun badgeShape(role: BadgeRole, variant: Int): Shape = when (role) {
        BadgeRole.Avatar, BadgeRole.Watermark -> CircleShape
        BadgeRole.Hero, BadgeRole.Status -> if (variant == 1) RoundedCornerShape(34) else CircleShape
        BadgeRole.Icon -> RoundedCornerShape(36)
    }

    @Composable
    override fun Badge(
        role: BadgeRole,
        fill: Color,
        modifier: Modifier,
        variant: Int,
        borderColor: Color?,
        content: @Composable BoxScope.() -> Unit,
    ) = GlassBadgeImpl(
        shape = badgeShape(role, variant),
        role = role,
        fill = fill,
        modifier = modifier,
        borderColor = borderColor,
        content = content,
    )

    @Composable
    override fun TopBarDecoration(modifier: Modifier) = GlassTopBarHairline(modifier)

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
        val glass = rememberLiquidGlassParams()
        val dark = scheme.surface.luminance() < 0.5f

        // Plain, legible content panels with only a subtle translucent specular edge.
        if (role == SurfaceRole.Panel) {
            val panelFill = lerp(fill, scheme.surface, if (dark) 0.12f else 0.16f)
            val edgeColor = borderColor ?: if (dark) {
                Color.White.copy(alpha = (0.10f * glass.rim).coerceIn(0.04f, 0.16f))
            } else {
                scheme.outlineVariant.copy(alpha = (0.45f * (0.4f + 0.6f * glass.rim)).coerceIn(0.18f, 0.55f))
            }
            val borderW = (1f * design.config.borderScale.finiteOr(1f)).coerceIn(0.5f, 2f).dp
            Box(
                modifier = modifier
                    .clip(shape)
                    .background(panelFill, shape)
                    .border(borderW, edgeColor, shape)
                    .then(if (onClick != null) Modifier.clickable(role = Role.Button, onClick = onClick) else Modifier)
                    .padding(padding),
                content = content,
            )
            return
        }

        val tintColor = when (role) {
            SurfaceRole.TilePrimary -> fill
            SurfaceRole.Dialog, SurfaceRole.Sheet, SurfaceRole.Toast ->
                lerp(fill, if (dark) scheme.surfaceContainerHigh else Color.White, if (dark) 0.2f else 0.45f)
            SurfaceRole.TopBar ->
                lerp(scheme.surface, if (dark) scheme.surfaceContainerHigh else Color.White, 0.35f)
            SurfaceRole.Input ->
                lerp(fill, scheme.surfaceContainerLow, 0.4f)
            else ->
                lerp(fill, if (dark) scheme.surfaceContainerHigh else Color.White, if (dark) 0.15f else 0.35f)
        }

        // Minimum tint wherever text sits on the glass: at 0.80, muted text stays
        // >= 4.5:1 even over a pure black (light) / pure white (dark) backdrop.
        // The user's frost setting can only add tint above the floor.
        val tintAlpha = when (role) {
            SurfaceRole.Dialog, SurfaceRole.Sheet -> (glass.tint + 0.42f).coerceIn(0.80f, 0.92f)
            SurfaceRole.Toast -> (glass.tint + 0.34f).coerceIn(0.80f, 0.92f)
            SurfaceRole.TilePrimary -> (glass.tint + 0.48f).coerceIn(0.88f, 0.94f)
            SurfaceRole.TopBar -> (glass.tint + 0.24f).coerceIn(0.80f, 0.92f)
            SurfaceRole.Input -> (glass.tint + 0.30f).coerceIn(0.80f, 0.92f)
            SurfaceRole.Chip -> (glass.tint + 0.12f).coerceIn(0.80f, 0.92f)
            SurfaceRole.Card, SurfaceRole.Tile, SurfaceRole.Panel -> (glass.tint + 0.22f).coerceIn(0.80f, 0.92f)
        }

        val elevationDp = when (role) {
            SurfaceRole.Dialog, SurfaceRole.Sheet -> 12f
            SurfaceRole.Toast -> 10f
            SurfaceRole.Card, SurfaceRole.TilePrimary -> 4f
            SurfaceRole.Tile, SurfaceRole.Chip -> 2f
            else -> 0f
        } * design.config.shadowScale.finiteOr(1f).coerceIn(0f, 2f)

        val lensBoost = when (role) {
            SurfaceRole.Toast, SurfaceRole.Chip -> 0.06f
            SurfaceRole.Dialog, SurfaceRole.Sheet -> 0.03f
            else -> 0.04f
        }
        val refractionScale = when (role) {
            SurfaceRole.Input -> 0.55f
            SurfaceRole.Dialog, SurfaceRole.Sheet -> 0.80f
            else -> 1.0f
        }
        val rimScale = when (role) {
            SurfaceRole.Input -> 0.70f
            SurfaceRole.Toast, SurfaceRole.Chip -> 1.15f
            else -> 1.0f
        }

        val shellModifier = modifier
            .then(
                if (elevationDp > 0.2f) {
                    Modifier.graphicsLayer {
                        shadowElevation = elevationDp.dp.toPx()
                        this.shape = shape
                        clip = false
                    }
                } else {
                    Modifier
                },
            )
            // Clip before clickable so the default ripple follows the glass shape
            // instead of spilling as a rectangle past the rounded corners.
            .then(if (onClick != null) Modifier.clip(shape).clickable(role = Role.Button, onClick = onClick) else Modifier)

        GlassLensBackdrop(
            shape = shape,
            tintColor = tintColor,
            tintAlpha = tintAlpha,
            params = glass,
            modifier = shellModifier,
            lensBoost = lensBoost,
            refractionScale = refractionScale,
            rimScale = rimScale,
            borderColor = borderColor,
            contentPadding = padding,
            dark = dark,
            content = content,
        )
    }
}

object LiquidGlassControlRenderer : ControlRenderer {
    override val id = LIQUID_GLASS_ID
    override val label = "Liquid Glass"
    override val needsBackdrop get() = liveGlassPlatformCapable
    override val params = LiquidGlassThemeParams

    override fun iconOverride(featureId: String): ImageVector? = liquidGlassIcon(featureId)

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
        val glass = rememberLiquidGlassParams()
        val reduced = isReducedMotion()
        val dark = scheme.surface.luminance() < 0.5f
        val enabled = onPress != null

        val interactionSource = remember { MutableInteractionSource() }
        val pressed by interactionSource.collectIsPressedAsState()
        val swell by animateFloatAsState(
            targetValue = if (pressed && enabled) 1.045f else 1f,
            animationSpec = if (reduced) tween(1) else spring(dampingRatio = 0.62f, stiffness = 620f),
            label = "glass.btn.swell",
        )

        val pillShape = design.shapes.pill
        val style = when (kind) {
            ButtonKind.Primary -> GlassControlStyle(
                tintColor = scheme.primary,
                tintAlpha = (0.88f + glass.tint * 0.06f).coerceIn(0.88f, 0.94f),
                contentColor = scheme.onPrimary,
                rimScale = 1.15f,
            )
            ButtonKind.Danger -> GlassControlStyle(
                tintColor = scheme.error,
                tintAlpha = (0.88f + glass.tint * 0.06f).coerceIn(0.88f, 0.94f),
                contentColor = scheme.onError,
                rimScale = 1.15f,
            )
            ButtonKind.Tonal -> GlassControlStyle(
                tintColor = lerp(scheme.secondaryContainer, if (dark) scheme.primary else Color.White, 0.18f),
                tintAlpha = (0.80f + glass.tint * 0.10f).coerceIn(0.80f, 0.90f),
                contentColor = scheme.onSecondaryContainer,
                rimScale = 1.05f,
            )
            ButtonKind.Outline -> GlassControlStyle(
                tintColor = if (dark) scheme.surfaceContainerHigh else Color.White,
                tintAlpha = (0.80f + glass.tint * 0.10f).coerceIn(0.80f, 0.90f),
                contentColor = scheme.onSurface,
                rimScale = 1.25f,
            )
            ButtonKind.Ghost -> GlassControlStyle(
                tintColor = if (dark) Color.White else scheme.primary,
                tintAlpha = if (pressed) 0.14f else 0.0f,
                contentColor = scheme.primary,
                rimScale = if (pressed) 0.75f else 0.0f,
            )
        }
        val tintColor = style.tintColor
        val tintAlpha = style.tintAlpha
        val contentColor = style.contentColor
        val rimScale = style.rimScale

        val btnModifier = modifier
            .defaultMinSize(minHeight = size.min)
            .graphicsLayer {
                scaleX = swell
                scaleY = swell
                alpha = if (enabled) 1f else 0.55f
            }
            .clickable(
                interactionSource = interactionSource,
                indication = null,
                enabled = enabled,
                role = Role.Button,
                onClick = { onPress?.invoke() },
            )

        if (kind == ButtonKind.Ghost) {
            // One static structure for both press states: swapping Box <-> GlassLensBackdrop
            // on press disposed the clickable's gesture detector mid-gesture, cancelling
            // the press (and often the click). The wash is a plain translucent fill; the
            // static fallback tint floor would otherwise make it near-solid primary under
            // primary text.
            Box(
                modifier = btnModifier
                    .clip(pillShape)
                    .background(tintColor.copy(alpha = tintAlpha), pillShape)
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
            return
        }

        GlassLensBackdrop(
            shape = pillShape,
            tintColor = tintColor,
            tintAlpha = tintAlpha,
            params = glass,
            modifier = btnModifier,
            lensBoost = if (pressed) 0.10f else 0.05f,
            refractionScale = if (pressed) 1.2f else 1.0f,
            rimScale = rimScale,
            borderColor = if (kind == ButtonKind.Outline) scheme.outline.copy(alpha = 0.35f) else null,
            contentAlignment = Alignment.Center,
            contentPadding = size.padding,
            dark = dark,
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
        val glass = rememberLiquidGlassParams()
        val reduced = isReducedMotion()
        val dark = scheme.surface.luminance() < 0.5f

        val merged = phase != ActionPhase.Idle
        val interactive = phase == ActionPhase.Idle && onPress != null
        val interactionSource = remember { MutableInteractionSource() }
        val pressed by interactionSource.collectIsPressedAsState()

        val swell by animateFloatAsState(
            targetValue = if (pressed && interactive) 1.04f else 1f,
            animationSpec = if (reduced) tween(1) else spring(dampingRatio = 0.62f, stiffness = 620f),
            label = "glass.action.swell",
        )
        // One shared, lightly damped spring so gap, droplet and bridge move as a single liquid body.
        val mergeProgress by animateFloatAsState(
            targetValue = if (merged) 1f else 0f,
            animationSpec = if (reduced) tween(1) else spring(dampingRatio = 0.8f, stiffness = 360f),
            label = "glass.action.merge",
        )
        val dropletGap by animateDpAsState(
            targetValue = if (merged) 0.dp else 8.dp,
            animationSpec = if (reduced) tween(1) else spring(dampingRatio = 0.8f, stiffness = 360f),
            label = "glass.action.gap",
        )
        val dropletDiameter by animateDpAsState(
            targetValue = if (merged) 0.dp else size.min,
            animationSpec = if (reduced) tween(1) else spring(dampingRatio = 0.8f, stiffness = 360f),
            label = "glass.action.drop",
        )
        // Absorb wobble: the pill bulges toward the droplet mid-merge, then settles.
        val absorb = if (reduced) 0f else sin(PI.toFloat() * mergeProgress.coerceIn(0f, 1f))
        val baseTint by animateColorAsState(
            targetValue = if (phase == ActionPhase.Done) tones.success.base else scheme.primary,
            animationSpec = if (reduced) tween(1) else spring(dampingRatio = 0.85f, stiffness = 460f),
            label = "glass.action.tint",
        )
        val contentColor = if (phase == ActionPhase.Done) scheme.surface else scheme.onPrimary
        val pillShape = design.shapes.pill
        val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
        val tintAlpha = (0.88f + glass.tint * 0.06f).coerceIn(0.88f, 0.94f)

        val label = when (phase) {
            ActionPhase.Idle -> idleLabel
            ActionPhase.Busy -> busyLabel
            ActionPhase.Done -> doneLabel
        }

        // Merge verb: idle shows main glass pill + floating circular arrow droplet 8.dp on the trailing side
        // joined by a concave liquid bridge; Busy/Done melts the droplet smoothly into the pill.
        Layout(
            modifier = modifier
                .graphicsLayer {
                    scaleX = swell
                    scaleY = swell
                    alpha = if (interactive || merged) 1f else 0.45f
                }
                .clickable(
                    interactionSource = interactionSource,
                    indication = null,
                    enabled = interactive,
                    role = Role.Button,
                    onClick = { onPress?.invoke() },
                ),
            content = {
                // 0: Main glass pill
                GlassLensBackdrop(
                    shape = pillShape,
                    tintColor = baseTint,
                    tintAlpha = tintAlpha,
                    params = glass,
                    modifier = Modifier
                        .defaultMinSize(minHeight = size.min)
                        .graphicsLayer {
                            // Bulge toward the droplet: trailing edge is the left edge in RTL.
                            transformOrigin = TransformOrigin(if (rtl) 0f else 1f, 0.5f)
                            scaleX = 1f + 0.035f * absorb
                            scaleY = 1f - 0.02f * absorb
                        },
                    lensBoost = if (pressed) 0.09f else 0.05f + 0.04f * absorb,
                    rimScale = 1.15f,
                    contentAlignment = Alignment.Center,
                    contentPadding = size.padding,
                    dark = dark,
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
                                    ActionPhase.Done -> Icon(
                                        Lucide.Check,
                                        contentDescription = null,
                                        modifier = Modifier.size(18.dp),
                                    )
                                    ActionPhase.Idle -> icon?.let {
                                        Icon(it, contentDescription = null, modifier = Modifier.size(18.dp))
                                    }
                                }
                                Text(label, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            }
                        }
                    }
                }

                // 1: Surface-tension bridge spanning the gap, tapering into the shrinking droplet
                Canvas(Modifier) {
                    drawLiquidBridge(
                        tint = baseTint,
                        tintAlpha = tintAlpha,
                        dropHalf = dropletDiameter.toPx() * 0.5f,
                        merge = mergeProgress,
                        rim = glass.rim,
                        // placeRelative mirrors the bridge position in RTL but not its
                        // drawing, so the pill/droplet ends swap sides there.
                        mirror = rtl,
                    )
                }

                // 2: Separate floating circular arrow droplet
                val arrowAlpha = (1f - mergeProgress * 1.7f).coerceIn(0f, 1f)
                GlassLensBackdrop(
                    shape = CircleShape,
                    tintColor = baseTint,
                    tintAlpha = tintAlpha,
                    params = glass,
                    lensBoost = 0.09f,
                    refractionScale = 1.15f,
                    rimScale = 1.2f,
                    contentAlignment = Alignment.Center,
                    dark = dark,
                ) {
                    if (arrowAlpha > 0.02f) {
                        Icon(
                            Lucide.ArrowRight.autoMirrored(),
                            contentDescription = null,
                            modifier = Modifier
                                .size(18.dp)
                                .graphicsLayer {
                                    alpha = arrowAlpha
                                    scaleX = 0.7f + 0.3f * arrowAlpha
                                    scaleY = 0.7f + 0.3f * arrowAlpha
                                },
                            tint = contentColor,
                        )
                    }
                }
            },
        ) { measurables, constraints ->
            val minH = size.min.roundToPx()
            val gapPx = dropletGap.roundToPx().coerceAtLeast(0)
            // A height-capped parent (maxHeight < 48dp) must shrink the droplet
            // and pill floor, not measure with minHeight > maxHeight (throws).
            // Likewise a width-capped parent narrower than droplet + gap drops
            // the droplet instead of placing it past the layout's right edge
            // with a zero-width pill.
            val dropPx = if (constraints.hasBoundedWidth && constraints.maxWidth < minH + gapPx) {
                0
            } else {
                dropletDiameter.roundToPx().coerceIn(0, constraints.maxHeight)
            }
            val reserved = if (dropPx > 0) dropPx + gapPx else 0
            val maxPillW = (constraints.maxWidth - reserved).coerceAtLeast(0)
            // A minWidth wider than pill + droplet stretches the pill to fill
            // it; otherwise the layout reported minWidth with dead space (and
            // clickable area) trailing the droplet.
            val minPillW = maxOf(
                if (constraints.hasFixedWidth) maxPillW else 0,
                (constraints.minWidth - reserved).coerceAtLeast(0),
            ).coerceAtMost(maxPillW)

            val pillPlaceable = measurables[0].measure(
                constraints.copy(
                    minWidth = minPillW,
                    maxWidth = maxPillW,
                    minHeight = maxOf(constraints.minHeight, minH).coerceAtMost(constraints.maxHeight),
                ),
            )
            val h = pillPlaceable.height.coerceIn(constraints.minHeight, constraints.maxHeight)
            val overlap = (h * 0.24f).roundToInt()
            val bridgeW = if (dropPx > 2) (gapPx + overlap * 2).coerceAtLeast(0) else 0
            val bridgePlaceable = measurables[1].measure(Constraints.fixed(width = bridgeW, height = h))
            val dropPlaceable = measurables[2].measure(Constraints.fixed(width = dropPx, height = dropPx))

            val totalW = (pillPlaceable.width + reserved).coerceIn(constraints.minWidth, constraints.maxWidth)
            layout(totalW, h) {
                if (dropPx > 2 && bridgePlaceable.width > 0) {
                    bridgePlaceable.placeRelative((pillPlaceable.width - overlap).coerceAtLeast(0), 0)
                }
                pillPlaceable.placeRelative(0, 0)
                if (dropPx > 0) {
                    val dropX = pillPlaceable.width + gapPx
                    val dropY = (h - dropPlaceable.height) / 2
                    dropPlaceable.placeRelative(dropX, dropY)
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
        val glass = rememberLiquidGlassParams()
        val reduced = isReducedMotion()
        val dark = scheme.surface.luminance() < 0.5f
        val enabled = onPress != null

        val interactionSource = remember { MutableInteractionSource() }
        val pressed by interactionSource.collectIsPressedAsState()
        val swell by animateFloatAsState(
            targetValue = if (pressed && enabled) 1.08f else 1f,
            animationSpec = if (reduced) tween(1) else spring(dampingRatio = 0.60f, stiffness = 640f),
            label = "glass.icon.swell",
        )

        val style = when (kind) {
            IconActionKind.Filled -> GlassControlStyle(
                tintColor = scheme.primary,
                tintAlpha = (0.88f + glass.tint * 0.06f).coerceIn(0.88f, 0.94f),
                contentColor = scheme.onPrimary,
                rimScale = 1.2f,
            )
            IconActionKind.Tonal -> GlassControlStyle(
                tintColor = lerp(scheme.secondaryContainer, if (dark) scheme.primary else Color.White, 0.15f),
                tintAlpha = (0.80f + glass.tint * 0.10f).coerceIn(0.80f, 0.90f),
                contentColor = scheme.onSecondaryContainer,
                rimScale = 1.1f,
            )
            IconActionKind.Outline -> GlassControlStyle(
                tintColor = if (dark) scheme.surfaceContainerHigh else Color.White,
                tintAlpha = (0.80f + glass.tint * 0.10f).coerceIn(0.80f, 0.90f),
                contentColor = scheme.onSurface,
                rimScale = 1.3f,
            )
            IconActionKind.Plain -> GlassControlStyle(
                tintColor = if (dark) scheme.surfaceContainerHigh else Color.White,
                tintAlpha = if (pressed) 0.88f else 0.80f,
                contentColor = scheme.onSurface,
                rimScale = if (pressed) 1.1f else 0.70f,
            )
        }
        val tintColor = style.tintColor
        val tintAlpha = style.tintAlpha
        val contentColor = style.contentColor
        val rimScale = style.rimScale

        GlassLensBackdrop(
            shape = CircleShape,
            tintColor = tintColor,
            tintAlpha = tintAlpha,
            params = glass,
            modifier = modifier
                .size(48.dp) // 48dp touch target (DESIGN-REVIEW P1 #10, as in Expressive)
                .semantics { contentDescription = label }
                .graphicsLayer {
                    scaleX = swell
                    scaleY = swell
                    alpha = if (enabled) 1f else 0.55f
                }
                .clickable(
                    interactionSource = interactionSource,
                    indication = null,
                    enabled = enabled,
                    role = Role.Button,
                    onClick = { onPress?.invoke() },
                ),
            lensBoost = if (pressed) 0.12f else 0.06f,
            refractionScale = if (pressed) 1.25f else 1.0f,
            rimScale = rimScale,
            borderColor = if (kind == IconActionKind.Outline) scheme.outline.copy(alpha = 0.35f) else null,
            contentAlignment = Alignment.Center,
            dark = dark,
        ) {
            CompositionLocalProvider(LocalContentColor provides contentColor) {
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
        val glass = rememberLiquidGlassParams()
        val reduced = isReducedMotion()
        val dark = scheme.surface.luminance() < 0.5f

        val interactionSource = remember { MutableInteractionSource() }
        val pressed by interactionSource.collectIsPressedAsState()
        val swell by animateFloatAsState(
            targetValue = when {
                !enabled -> 1f
                pressed -> 1.045f
                selected -> 1.02f
                else -> 1f
            },
            animationSpec = if (reduced) tween(1) else spring(dampingRatio = 0.64f, stiffness = 620f),
            label = "glass.chip.swell",
        )
        val tintColor by animateColorAsState(
            targetValue = if (selected) {
                scheme.primary
            } else {
                if (dark) scheme.surfaceContainerHigh else Color.White
            },
            animationSpec = if (reduced) tween(1) else spring(dampingRatio = 0.85f, stiffness = 500f),
            label = "glass.chip.tint",
        )
        val tintAlpha by animateFloatAsState(
            targetValue = if (selected) {
                (0.88f + glass.tint * 0.06f).coerceIn(0.88f, 0.94f)
            } else {
                (0.80f + glass.tint * 0.10f).coerceIn(0.80f, 0.90f)
            },
            animationSpec = if (reduced) tween(1) else spring(dampingRatio = 0.85f, stiffness = 500f),
            label = "glass.chip.alpha",
        )
        val contentColor by animateColorAsState(
            targetValue = if (selected) scheme.onPrimary else scheme.onSurface,
            animationSpec = if (reduced) tween(1) else tween(140),
            label = "glass.chip.content",
        )

        GlassLensBackdrop(
            shape = design.shapes.pill,
            tintColor = tintColor,
            tintAlpha = tintAlpha,
            params = glass,
            modifier = modifier
                .defaultMinSize(minHeight = 34.dp)
                .semantics { this.selected = selected; toggleableState = if (selected) ToggleableState.On else ToggleableState.Off }
                .graphicsLayer {
                    scaleX = swell
                    scaleY = swell
                    alpha = if (enabled) 1f else 0.55f
                }
                .clickable(
                    interactionSource = interactionSource,
                    indication = null,
                    enabled = enabled,
                    role = Role.Checkbox,
                    onClick = onClick,
                ),
            lensBoost = if (selected || pressed) 0.08f else 0.04f,
            rimScale = if (selected) 1.25f else 0.95f,
            contentAlignment = Alignment.Center,
            contentPadding = PaddingValues(horizontal = 14.dp, vertical = 7.dp),
            dark = dark,
        ) {
            CompositionLocalProvider(LocalContentColor provides contentColor) {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    icon?.let { Icon(it, contentDescription = null, modifier = Modifier.size(16.dp)) }
                    Text(label, style = MaterialTheme.typography.labelLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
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
    ) = GlassSwitchImpl(checked, onCheckedChange, modifier, enabled)

    @Composable
    override fun Slider(
        value: Float,
        onValueChange: (Float) -> Unit,
        modifier: Modifier,
        valueRange: ClosedFloatingPointRange<Float>,
        enabled: Boolean,
        onValueChangeFinished: (() -> Unit)?,
    ) = GlassSliderImpl(value, onValueChange, modifier, valueRange, enabled, onValueChangeFinished)

    @Composable
    override fun SlideToConfirm(
        label: String,
        confirmedLabel: String,
        confirmed: Boolean,
        onConfirm: () -> Unit,
        modifier: Modifier,
        enabled: Boolean,
    ) = GlassSlideToConfirmImpl(label, confirmedLabel, confirmed, onConfirm, modifier, enabled)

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
    ) = GlassProgressTrackImpl(progress, color, modifier, height, trackColor, haloColor, threshold, marker)

    @Composable
    override fun SegmentedChrome(
        modifier: Modifier,
        content: @Composable BoxScope.() -> Unit,
    ) = GlassSegmentedChromeImpl(modifier, content)

    @Composable
    override fun SegmentedPill(
        modifier: Modifier,
        fill: Color,
        borderColor: Color?,
    ) = GlassSegmentedPillImpl(modifier, fill, borderColor)

    @Composable
    override fun ThemedIcon(
        icon: ImageVector,
        contentDescription: String?,
        modifier: Modifier,
        tint: Color,
    ) = GlassThemedIcon(icon, contentDescription, modifier, tint)
}

@Composable
private fun GlassBadgeImpl(
    shape: Shape,
    role: BadgeRole,
    fill: Color,
    modifier: Modifier,
    borderColor: Color?,
    content: @Composable BoxScope.() -> Unit,
) {
    val scheme = MaterialTheme.colorScheme
    val design = LocalDesign.current
    val glass = rememberLiquidGlassParams()
    val dark = scheme.surface.luminance() < 0.5f
    val borderScale = design.config.borderScale.finiteOr(1f).coerceIn(0.6f, 1.8f)

    // Distinguish bold jewel fills (primary, success.base, accent) from subtle tonal containers
    val isSolidFill = fill.alpha >= 0.95f && abs(fill.luminance() - scheme.surface.luminance()) > 0.24f
    // Badge content (initials, %) is text: same tint floor as other glass, watermark aside.
    val baseAlpha = if (isSolidFill) 0.88f else 0.80f
    val tintAlpha = when {
        role == BadgeRole.Watermark -> if (fill.alpha < 0.95f) (fill.alpha * 0.55f).coerceIn(0f, 0.55f) else 0.55f
        fill.alpha < 0.95f -> (fill.alpha * baseAlpha).coerceIn(0.80f, baseAlpha)
        else -> baseAlpha
    }
    // Color.Transparent is black at alpha 0: with the tint floor applied it rendered as
    // near-opaque black glass. A transparent fill gets the surface colour instead.
    val tintColor = if (fill.alpha > 0.005f) fill.copy(alpha = 1f) else scheme.surfaceContainerHigh
    val elevationDp = if (fill.alpha > 0.05f && role != BadgeRole.Watermark) {
        (if (role == BadgeRole.Hero || role == BadgeRole.Status) 4f else 2f) *
            design.config.shadowScale.finiteOr(1f).coerceIn(0f, 2f)
    } else {
        0f
    }
    val rim = (glass.rim * 1.25f).coerceIn(0.25f, 1.4f)

    val badgeModifier = modifier.then(
        if (elevationDp > 0.2f) {
            Modifier.graphicsLayer {
                shadowElevation = elevationDp.dp.toPx()
                this.shape = shape
                clip = false
            }
        } else {
            Modifier
        },
    )

    GlassLensBackdrop(
        shape = shape,
        tintColor = tintColor,
        tintAlpha = tintAlpha,
        params = glass,
        modifier = badgeModifier,
        lensBoost = 0.10f,
        refractionScale = 1.20f,
        blurScale = 0.65f,
        rimScale = 1.35f,
        borderColor = borderColor,
        contentAlignment = Alignment.Center,
        dark = dark,
        clearLens = role == BadgeRole.Watermark,
    ) {
        // Jewel interior: depth shadow, upper-left key + crescent, lower-right caustic focus
        Box(Modifier.matchParentSize().drawBehind { drawJewelInterior(tintColor, isSolidFill, dark, rim) })

        content()

        // Faceted Fresnel rim (even over avatar photos): eased dual-pole outer stroke plus a thin
        // inset caustic on the lower-right where light focuses back through the jewel.
        Box(
            Modifier
                .matchParentSize()
                .drawBehind {
                    if (size.width <= 2f || size.height <= 2f) return@drawBehind
                    val outline = shape.createOutline(size, layoutDirection, this)
                    val tlAlpha = ((if (dark) 0.54f else 0.90f) * rim).coerceIn(0f, 0.96f)
                    val brAlpha = ((if (dark) 0.26f else 0.50f) * rim).coerceIn(0f, 0.72f)
                    val strokePx = (1.35.dp.toPx() * borderScale).coerceAtLeast(1f)
                    drawOutline(
                        outline = outline,
                        brush = Brush.linearGradient(
                            colorStops = arrayOf(
                                0.0f to Color.White.copy(alpha = tlAlpha),
                                0.18f to Color.White.copy(alpha = tlAlpha * 0.55f),
                                0.4f to Color.White.copy(alpha = (tlAlpha * 0.14f).coerceIn(0f, 0.26f)),
                                0.7f to Color.White.copy(alpha = brAlpha * 0.12f),
                                0.88f to Color.White.copy(alpha = brAlpha * 0.6f),
                                1.0f to Color.White.copy(alpha = brAlpha),
                            ),
                            start = Offset.Zero,
                            end = Offset(size.width, size.height),
                        ),
                        style = Stroke(width = strokePx),
                    )
                    val inset = strokePx + 1.6.dp.toPx()
                    val inner = Size(size.width - inset * 2f, size.height - inset * 2f)
                    if (inner.minDimension > 4f) {
                        val innerOutline = shape.createOutline(inner, layoutDirection, this)
                        val causticAlpha = ((if (dark) 0.16f else 0.28f) * rim).coerceIn(0f, 0.36f)
                        translate(left = inset, top = inset) {
                            drawOutline(
                                outline = innerOutline,
                                brush = Brush.linearGradient(
                                    colorStops = arrayOf(
                                        0.0f to Color.Transparent,
                                        0.6f to Color.Transparent,
                                        1.0f to Color.White.copy(alpha = causticAlpha),
                                    ),
                                    start = Offset.Zero,
                                    end = Offset(inner.width, inner.height),
                                ),
                                style = Stroke(width = (strokePx * 0.7f).coerceAtLeast(0.75f)),
                            )
                        }
                    }
                },
        )
    }
}

@Composable
private fun GlassProgressTrackImpl(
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
    val glass = rememberLiquidGlassParams()
    val dark = scheme.surface.luminance() < 0.5f
    // coerceIn passes NaN through; a 0/0 progress would reach the canvas as NaN geometry.
    val clamped = if (progress.isFinite()) progress.coerceIn(0f, 1f) else 0f
    // A NaN threshold/marker draws nothing below; it must not reserve the
    // extra tick height either (layout jump for a value that never renders).
    val safeThreshold = threshold?.takeIf { it.isFinite() }
    val safeMarker = marker?.takeIf { it.isFinite() }
    val extra = if (safeThreshold != null || safeMarker != null) 8.dp else 0.dp
    val trackTint = lerp(trackColor, if (dark) scheme.surfaceContainerHighest else Color.White, if (dark) 0.20f else 0.36f)
    val trackAlpha = if (dark) 0.44f else 0.56f
    val liquidStart = lerp(color, Color.White, if (dark) 0.06f else 0.12f)
    val liquidTip = lerp(color, Color.White, if (dark) 0.20f else 0.16f)
    val tickInk = if (dark) Color.White.copy(alpha = 0.94f) else scheme.onSurface.copy(alpha = 0.84f)
    // Preserve caller translucency: forcing alpha made a transparent fill render opaque grey.
    val colorAlpha = if (color.alpha.isFinite()) color.alpha.coerceIn(0f, 1f) else 0f
    val haloAlpha = (if (haloColor.alpha.isFinite()) haloColor.alpha.coerceIn(0f, 1f) else 0f) * 0.88f

    // Negative/NaN height: Modifier.height throws / NaN geometry (Nothing clamps).
    val safeHeight = if (height.value.isFinite()) height.coerceIn(0.dp, 24.dp) else 8.dp
    // Mirror in RTL like the slider: the liquid fill grows from the start (right) edge.
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
    Canvas(
        modifier
            .fillMaxWidth()
            .height(safeHeight + extra)
            .graphicsLayer { scaleX = if (rtl) -1f else 1f },
    ) {
        val h = safeHeight.toPx()
        if (size.width <= 1f || h <= 1f) return@Canvas
        val top = (size.height - h) / 2f
        val r = h * 0.5f
        val radius = CornerRadius(r, r)

        // Translucent frosted glass capsule track
        drawRoundRect(
            brush = Brush.verticalGradient(
                colors = listOf(
                    trackTint.copy(alpha = (trackAlpha + 0.10f).coerceAtMost(0.85f)),
                    trackTint.copy(alpha = trackAlpha),
                ),
                startY = top,
                endY = top + h,
            ),
            topLeft = Offset(0f, top),
            size = Size(size.width, h),
            cornerRadius = radius,
        )

        // Luminous filled liquid bar with glossy white top highlight streak (25% alpha)
        val rawFillW = (size.width * clamped).coerceIn(0f, size.width)
        if (rawFillW > 0.5f) {
            val fillW = rawFillW.coerceAtLeast(min(h, size.width))
            drawRoundRect(
                brush = Brush.horizontalGradient(
                    colors = listOf(liquidStart.copy(alpha = colorAlpha * 0.90f), color, liquidTip),
                    startX = 0f,
                    endX = fillW.coerceAtLeast(1f),
                ),
                topLeft = Offset(0f, top),
                size = Size(fillW, h),
                cornerRadius = radius,
            )
            val streakInsetX = (h * 0.22f).coerceAtMost(fillW * 0.25f)
            val streakW = (fillW - streakInsetX * 2f).coerceAtLeast(0f)
            val streakH = (h * 0.38f).coerceAtLeast(1f)
            if (streakW > 1f) {
                drawRoundRect(
                    brush = Brush.verticalGradient(
                        colors = listOf(
                            Color.White.copy(alpha = 0.25f),
                            Color.White.copy(alpha = 0.05f),
                            Color.Transparent,
                        ),
                        startY = top + h * 0.08f,
                        endY = top + h * 0.08f + streakH,
                    ),
                    topLeft = Offset(streakInsetX, top + h * 0.08f),
                    size = Size(streakW, streakH),
                    cornerRadius = CornerRadius(streakH * 0.5f, streakH * 0.5f),
                )
            }
        }

        // Subtle glass rim around the capsule track
        val rimAlpha = ((if (dark) 0.34f else 0.72f) * glass.rim).coerceIn(0.10f, 0.88f)
        if (!dark) {
            drawRoundRect(
                color = Color.Black.copy(alpha = 0.07f),
                topLeft = Offset(0f, top),
                size = Size(size.width, h),
                cornerRadius = radius,
                style = Stroke(width = 0.85.dp.toPx()),
            )
        }
        drawRoundRect(
            brush = Brush.verticalGradient(
                colors = listOf(
                    Color.White.copy(alpha = rimAlpha),
                    Color.White.copy(alpha = (rimAlpha * 0.16f).coerceIn(0f, 0.25f)),
                    Color.White.copy(alpha = (rimAlpha * 0.42f).coerceIn(0f, 0.55f)),
                ),
                startY = top,
                endY = top + h,
            ),
            topLeft = Offset(0f, top),
            size = Size(size.width, h),
            cornerRadius = radius,
            style = Stroke(width = 0.9.dp.toPx()),
        )

        // Crisp glass threshold tick
        safeThreshold?.let { t ->
            val padX = 2.dp.toPx()
            val x = (size.width * t.coerceIn(0f, 1f)).coerceIn(padX, (size.width - padX).coerceAtLeast(padX))
            val cap = 1.5.dp.toPx()
            drawLine(haloColor.copy(alpha = haloAlpha), Offset(x, cap), Offset(x, size.height - cap), 5.5.dp.toPx(), StrokeCap.Round)
            drawLine(tickInk, Offset(x, cap), Offset(x, size.height - cap), 2.4.dp.toPx(), StrokeCap.Round)
            drawLine(
                color = Color.White.copy(alpha = if (dark) 0.65f else 0.78f),
                start = Offset(x - 0.35.dp.toPx(), cap + 0.5.dp.toPx()),
                end = Offset(x - 0.35.dp.toPx(), size.height - cap - 0.5.dp.toPx()),
                strokeWidth = 0.9.dp.toPx(),
                cap = StrokeCap.Round,
            )
        }

        // Crisp glass bead marker
        safeMarker?.let { m ->
            val rad = 4.dp.toPx()
            val cx = (size.width * m.coerceIn(0f, 1f)).coerceIn(r, (size.width - r).coerceAtLeast(r))
            val cy = size.height * 0.5f
            drawCircle(haloColor.copy(alpha = haloAlpha), rad + 1.8.dp.toPx(), Offset(cx, cy))
            drawCircle(tickInk, rad, Offset(cx, cy))
            drawCircle(Color.White.copy(alpha = 0.85f), rad * 0.36f, Offset(cx - rad * 0.28f, cy - rad * 0.28f))
        }
    }
}

@Composable
private fun GlassSegmentedChromeImpl(
    modifier: Modifier,
    content: @Composable BoxScope.() -> Unit,
) {
    val scheme = MaterialTheme.colorScheme
    val design = LocalDesign.current
    val glass = rememberLiquidGlassParams()
    val dark = scheme.surface.luminance() < 0.5f
    val pillShape = design.shapes.pill
    val trackTint = if (dark) scheme.surfaceContainerHigh else Color.White
    val trackAlpha = (glass.tint + if (dark) 0.16f else 0.28f).coerceIn(0.24f, 0.66f)
    val specularBorder = if (dark) {
        Color.White.copy(alpha = (0.18f * glass.rim).coerceIn(0.08f, 0.26f))
    } else {
        scheme.outlineVariant.copy(alpha = 0.42f)
    }

    GlassLensBackdrop(
        shape = pillShape,
        tintColor = trackTint,
        tintAlpha = trackAlpha,
        params = glass,
        modifier = modifier,
        lensBoost = 0.03f,
        refractionScale = 0.85f,
        blurScale = 0.90f,
        rimScale = 1.15f,
        borderColor = specularBorder,
        contentAlignment = Alignment.Center,
        contentPadding = PaddingValues(4.dp),
        dark = dark,
        clearLens = true,
        content = content,
    )
}

@Composable
private fun GlassSegmentedPillImpl(
    modifier: Modifier,
    fill: Color,
    borderColor: Color?,
) {
    val scheme = MaterialTheme.colorScheme
    val design = LocalDesign.current
    val glass = rememberLiquidGlassParams()
    val dark = scheme.surface.luminance() < 0.5f
    val pillShape = design.shapes.pill
    val borderScale = design.config.borderScale.finiteOr(1f).coerceIn(0.6f, 1.8f)

    // Travel verb: luminous glossy glass lens pill gliding inside the frosted track
    val baseAlpha = (0.88f + glass.tint * 0.06f).coerceIn(0.88f, 0.94f)
    val tintAlpha = if (fill.alpha < 0.95f) (fill.alpha * baseAlpha).coerceIn(0f, baseAlpha) else baseAlpha
    // Transparent fill: tintColor's black RGB at the fallback tint floor rendered a
    // near-opaque black pill; clearLens keeps it at tintAlpha (0) instead.
    val tintColor = if (fill.alpha > 0.005f) fill.copy(alpha = 1f) else Color.Transparent
    val elevationDp = 3f * design.config.shadowScale.finiteOr(1f).coerceIn(0f, 2f)
    val rim = (glass.rim * 1.25f).coerceIn(0.25f, 1.4f)

    val pillModifier = modifier.then(
        if (elevationDp > 0.2f) {
            Modifier.graphicsLayer {
                shadowElevation = elevationDp.dp.toPx()
                this.shape = pillShape
                clip = false
            }
        } else {
            Modifier
        },
    )

    GlassLensBackdrop(
        shape = pillShape,
        tintColor = tintColor,
        tintAlpha = tintAlpha,
        params = glass,
        modifier = pillModifier,
        lensBoost = 0.10f,
        refractionScale = 1.20f,
        blurScale = 0.35f,
        rimScale = 1.30f,
        borderColor = borderColor,
        contentAlignment = Alignment.Center,
        dark = dark,
        clearLens = fill.alpha <= 0.005f,
    ) {
        Box(
            Modifier
                .matchParentSize()
                .drawBehind {
                    if (size.width <= 2f || size.height <= 2f) return@drawBehind
                    val outline = pillShape.createOutline(size, layoutDirection, this)
                    drawOutline(
                        outline = outline,
                        brush = Brush.verticalGradient(
                            colors = listOf(
                                Color.White.copy(alpha = ((if (dark) 0.24f else 0.40f) * rim).coerceIn(0f, 0.48f)),
                                Color.Transparent,
                            ),
                            startY = 0f,
                            endY = size.height * 0.52f,
                        ),
                    )
                    val tlAlpha = ((if (dark) 0.50f else 0.88f) * rim).coerceIn(0f, 0.94f)
                    val brAlpha = ((if (dark) 0.24f else 0.48f) * rim).coerceIn(0f, 0.68f)
                    drawOutline(
                        outline = outline,
                        brush = Brush.linearGradient(
                            colorStops = arrayOf(
                                0.0f to Color.White.copy(alpha = tlAlpha),
                                0.44f to Color.White.copy(alpha = (tlAlpha * 0.14f).coerceIn(0f, 0.26f)),
                                1.0f to Color.White.copy(alpha = brAlpha),
                            ),
                            start = Offset.Zero,
                            end = Offset(size.width, size.height),
                        ),
                        style = Stroke(width = (1.2.dp.toPx() * borderScale).coerceAtLeast(1f)),
                    )
                },
        )
    }
}

@Composable
private fun GlassSwitchImpl(
    checked: Boolean,
    onCheckedChange: ((Boolean) -> Unit)?,
    modifier: Modifier,
    enabled: Boolean,
) {
        val scheme = MaterialTheme.colorScheme
        val glass = rememberLiquidGlassParams()
        val reduced = isReducedMotion()
        val haptics = rememberHaptics()
        val density = LocalDensity.current
        val scope = rememberCoroutineScope()
        val dark = scheme.surface.luminance() < 0.5f

        val latestChecked by rememberUpdatedState(checked)
        val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
        val latestOnChange by rememberUpdatedState(onCheckedChange)
        val interactive = enabled && onCheckedChange != null

        val interactionSource = remember { MutableInteractionSource() }
        val pressed by interactionSource.collectIsPressedAsState()
        var dragging by remember { mutableStateOf(false) }
        var dragProgress by remember { mutableFloatStateOf(0f) }

        val progress = remember { Animatable(if (checked) 1f else 0f) }
        LaunchedEffect(checked) {
            if (!dragging) {
                progress.animateTo(
                    targetValue = if (checked) 1f else 0f,
                    animationSpec = if (reduced) tween(1) else spring(dampingRatio = 0.68f, stiffness = 560f),
                )
            }
        }
        LaunchedEffect(interactive) {
            if (!interactive && dragging) {
                dragging = false
                progress.animateTo(
                    targetValue = if (latestChecked) 1f else 0f,
                    animationSpec = if (reduced) tween(1) else spring(dampingRatio = 0.68f, stiffness = 560f),
                )
            }
        }

        val trackW = 58.dp
        val trackH = 32.dp
        val pad = 3.dp
        val crossing = abs(progress.value - 0.5f) < 0.42f
        val lensActive = interactive && (pressed || dragging || crossing)

        // Flip verb: knob swells into a wider clear refracting glass lens while pressed or crossing
        val lensFactor by animateFloatAsState(
            targetValue = if (lensActive) 1f else 0f,
            animationSpec = if (reduced) tween(1) else spring(dampingRatio = 0.64f, stiffness = 540f),
            label = "glass.switch.lens",
        )
        val thumbW = lerpDp(26.dp, 36.dp, lensFactor)
        val thumbH = lerpDp(26.dp, 29.dp, lensFactor)
        val trackTint by animateColorAsState(
            targetValue = if (progress.value >= 0.5f) {
                scheme.primary
            } else {
                if (dark) scheme.surfaceContainerHighest else scheme.outlineVariant
            },
            animationSpec = if (reduced) tween(1) else spring(dampingRatio = 0.85f, stiffness = 480f),
            label = "glass.switch.track",
        )

        val maxTravelPx = with(density) { (trackW - pad * 2 - thumbW).toPx().coerceAtLeast(1f) }
        // toggleable, not clickable: semantics must carry the checked state TalkBack announces.
        val toggle = if (onCheckedChange != null) {
            Modifier.toggleable(
                value = checked,
                interactionSource = interactionSource,
                indication = null,
                enabled = enabled,
                role = Role.Switch,
                onValueChange = { next ->
                    haptics.toggle(next)
                    latestOnChange?.invoke(next)
                },
            )
        } else {
            // Read-only switch: still announce role + state to TalkBack.
            Modifier.semantics {
                role = Role.Switch
                toggleableState = if (checked) ToggleableState.On else ToggleableState.Off
                if (!enabled) disabled()
            }
        }

        // 48dp minimum touch target around the 32dp track (M3 Switch gets this from
        // minimumInteractiveComponentSize internally; a custom track must add it).
        Box(
            modifier = modifier
                .minimumInteractiveComponentSize()
                .graphicsLayer { alpha = if (enabled) 1f else 0.55f }
                .then(toggle)
                .pointerInput(interactive, rtl, density) {
                    if (!interactive) return@pointerInput
                    detectHorizontalDragGestures(
                        onDragStart = { dragging = true; dragProgress = progress.value.coerceIn(0f, 1f) },
                        onDragEnd = {
                            dragging = false
                            val next = dragProgress >= 0.5f
                            scope.launch {
                                progress.animateTo(
                                    if (next) 1f else 0f,
                                    if (reduced) tween(1) else spring(dampingRatio = 0.68f, stiffness = 560f),
                                )
                            }
                            if (next != latestChecked) {
                                haptics.toggle(next)
                                latestOnChange?.invoke(next)
                            }
                        },
                        onDragCancel = {
                            dragging = false
                            scope.launch {
                                progress.animateTo(
                                    if (latestChecked) 1f else 0f,
                                    if (reduced) tween(1) else spring(dampingRatio = 0.68f, stiffness = 560f),
                                )
                            }
                        },
                    ) { change, dragAmount ->
                        change.consume()
                        // Denominator matches the swollen lens thumb (36dp): the knob's
                        // visual travel while dragging is trackW - pad*2 - thumbW, so
                        // dividing by the resting 26dp travel made the knob lag the finger.
                        val travel = with(density) { (trackW - pad * 2 - 36.dp).toPx().coerceAtLeast(1f) }
                        // Accumulate synchronously: queued snapTo launches can run after
                        // onDragEnd, which must decide from the final position, and a stale
                        // snap must not cancel the settle animation. RTL drags mirror.
                        dragProgress = (dragProgress + (if (rtl) -dragAmount else dragAmount) / travel).coerceIn(0f, 1f)
                        val target = dragProgress
                        scope.launch { if (dragging) progress.snapTo(target) }
                    }
                },
            contentAlignment = Alignment.Center,
        ) {
            GlassLensBackdrop(
                shape = CircleShape,
                tintColor = trackTint,
                tintAlpha = if (progress.value >= 0.5f) 0.72f else if (dark) 0.44f else 0.52f,
                params = glass,
                modifier = Modifier.size(width = trackW, height = trackH),
                lensBoost = 0.03f,
                blurScale = 0.75f,
                rimScale = 0.9f,
                contentAlignment = Alignment.CenterStart,
                dark = dark,
            ) {
                // Clamp spring overshoot (damping 0.68): past 1 the knob leaves
                // the clipped track and looks like it shrinks into the edge.
                val offsetPx = ((if (rtl) -1f else 1f) * progress.value.coerceIn(0f, 1f) * maxTravelPx).roundToInt()
                val knobAlpha = (0.94f - lensFactor * 0.68f).coerceIn(0.20f, 0.94f)
                Box(
                    Modifier
                        .padding(horizontal = pad)
                        .offset { IntOffset(offsetPx, 0) }
                        .size(width = thumbW, height = thumbH)
                        .graphicsLayer {
                            shadowElevation = (3f + 4f * lensFactor).dp.toPx()
                            shape = CircleShape
                            clip = false
                        },
                ) {
                    GlassLensBackdrop(
                        shape = CircleShape,
                        tintColor = Color.White,
                        tintAlpha = knobAlpha,
                        params = glass,
                        modifier = Modifier.fillMaxSize(),
                        lensBoost = 0.06f + 0.10f * lensFactor,
                        refractionScale = 0.8f + 0.65f * lensFactor,
                        blurScale = (0.5f - 0.35f * lensFactor).coerceAtLeast(0.1f),
                        rimScale = 1.0f + 0.45f * lensFactor,
                        dark = dark,
                    ) {}
                }
            }
        }
    }

@Composable
private fun GlassSliderImpl(
    value: Float,
    onValueChange: (Float) -> Unit,
    modifier: Modifier,
    valueRange: ClosedFloatingPointRange<Float>,
    enabled: Boolean,
    onValueChangeFinished: (() -> Unit)?,
) {
        val scheme = MaterialTheme.colorScheme
        val glass = rememberLiquidGlassParams()
        val reduced = isReducedMotion()
        val density = LocalDensity.current
        val dark = scheme.surface.luminance() < 0.5f

        val latestRange by rememberUpdatedState(valueRange)
        val latestOnChange by rememberUpdatedState(onValueChange)
        val latestOnFinished by rememberUpdatedState(onValueChangeFinished)

        var trackWidthPx by remember { mutableFloatStateOf(1f) }
        var active by remember { mutableStateOf(false) }
        var focused by remember { mutableStateOf(false) }
        val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
        // Disabling mid-drag restarts pointerInput without onDragCancel;
        // a stranded active=true re-swells the lens on re-enable.
        LaunchedEffect(enabled) { if (!enabled) active = false }

        // Finite, sorted bounds: reversed/NaN/∞ ranges must not reach
        // geometry, semantics, or the caller's onValueChange.
        val lo = minOf(valueRange.start, valueRange.endInclusive).takeIf { it.isFinite() } ?: 0f
        val hi = maxOf(maxOf(valueRange.start, valueRange.endInclusive).takeIf { it.isFinite() } ?: 1f, lo)
        // Double span: a finite Float range wider than Float.MAX_VALUE (e.g.
        // -3e38..3e38) overflows hi - lo to infinity, pinning the fraction to 0
        // and handing NaN (0 * infinity) to onValueChange, as in the sibling packs.
        val span = hi.toDouble() - lo.toDouble()
        // NaN value would survive coerceIn and crash roundToInt on the thumb offset.
        val fraction = if (span > 0.0 && value.isFinite()) {
            ((value.toDouble() - lo.toDouble()) / span).coerceIn(0.0, 1.0).toFloat()
        } else {
            0f
        }
        fun valueAt(norm: Float, rangeLo: Float, rangeHi: Float): Float {
            val n = if (norm.isFinite()) norm.coerceIn(0f, 1f).toDouble() else 0.0
            return (rangeLo.toDouble() + n * (rangeHi.toDouble() - rangeLo.toDouble()))
                .coerceIn(rangeLo.toDouble(), rangeHi.toDouble()).toFloat()
        }

        // Slide verb: glass thumb widens into a clear magnifying lens while dragged
        val lensFactor by animateFloatAsState(
            targetValue = if (active && enabled) 1f else 0f,
            animationSpec = if (reduced) tween(1) else spring(dampingRatio = 0.65f, stiffness = 520f),
            label = "glass.slider.lens",
        )
        val thumbW = lerpDp(28.dp, 40.dp, lensFactor)
        val thumbH = lerpDp(22.dp, 28.dp, lensFactor)
        val thumbHalfPx = with(density) { (thumbW * 0.5f).toPx() }
        val maxThumbHalfPx = with(density) { 20.dp.toPx() }

        fun dispatchForX(x: Float) {
            if (!x.isFinite()) return
            val usable = (trackWidthPx - maxThumbHalfPx * 2f).coerceAtLeast(1f)
            val rawNorm = ((x - maxThumbHalfPx) / usable).coerceIn(0f, 1f)
            val norm = if (rtl) 1f - rawNorm else rawNorm
            val range = latestRange
            val rangeLo = minOf(range.start, range.endInclusive).takeIf { it.isFinite() } ?: 0f
            val rangeHi = maxOf(
                maxOf(range.start, range.endInclusive).takeIf { it.isFinite() } ?: 1f,
                rangeLo,
            )
            latestOnChange(valueAt(norm, rangeLo, rangeHi))
        }

        val clampedValue = if (value.isFinite()) value.coerceIn(lo, hi) else lo
        Box(
            modifier = modifier
                .fillMaxWidth()
                .height(48.dp)
                .graphicsLayer { alpha = if (enabled) 1f else 0.55f }
                .onSizeChanged { trackWidthPx = it.width.toFloat().coerceAtLeast(1f) }
                .semantics {
                    progressBarRangeInfo = ProgressBarRangeInfo(clampedValue, lo..hi)
                    if (!enabled) disabled()
                    if (enabled) {
                        setProgress { target ->
                            if (!target.isFinite()) return@setProgress false
                            latestOnChange(target.coerceIn(lo, hi))
                            latestOnFinished?.invoke()
                            true
                        }
                    }
                }
                .onFocusChanged { focused = it.isFocused }
                .then(
                    if (focused && enabled) {
                        Modifier.border(2.dp, scheme.primary, RoundedCornerShape(12.dp))
                    } else {
                        Modifier
                    },
                )
                .sliderKeys(enabled, rtl) { delta ->
                    val target = valueAt(fraction + delta, lo, hi)
                    if (target != clampedValue) {
                        latestOnChange(target)
                        latestOnFinished?.invoke()
                    }
                }
                // Tap + horizontal drag only: the previous any-direction drag consumed
                // vertical gestures, so scrolling a page by dragging on the slider
                // changed the value instead of scrolling.
                .pointerInput(enabled, rtl, maxThumbHalfPx) {
                    if (!enabled) return@pointerInput
                    detectTapGestures { offset ->
                        dispatchForX(offset.x)
                        latestOnFinished?.invoke()
                    }
                }
                .pointerInput(enabled, rtl, maxThumbHalfPx) {
                    if (!enabled) return@pointerInput
                    detectHorizontalDragGestures(
                        onDragStart = { offset ->
                            active = true
                            dispatchForX(offset.x)
                        },
                        onDragEnd = {
                            active = false
                            latestOnFinished?.invoke()
                        },
                        onDragCancel = {
                            active = false
                            latestOnFinished?.invoke()
                        },
                    ) { change, _ ->
                        change.consume()
                        dispatchForX(change.position.x)
                    }
                },
            contentAlignment = Alignment.CenterStart,
        ) {
            // Sleek frosted glass track with glowing active fill
            val trackBg = if (dark) scheme.surfaceContainerHighest.copy(alpha = 0.55f) else scheme.outlineVariant.copy(alpha = 0.45f)
            val activeGlow = scheme.primary
            Canvas(
                Modifier
                    .fillMaxWidth()
                    // 20dp = maxThumbHalfPx: the track ends where the thumb centre
                    // stops, so the fill edge meets the thumb centre at every
                    // fraction (at 12dp it lagged/led the centre by up to 8dp).
                    .padding(horizontal = 20.dp)
                    .height(8.dp)
                    .graphicsLayer { scaleX = if (rtl) -1f else 1f },
            ) {
                val r = CornerRadius(size.height * 0.5f, size.height * 0.5f)
                drawRoundRect(color = trackBg, cornerRadius = r)
                val fillW = (size.width * fraction).coerceIn(0f, size.width)
                if (fillW > 0.5f) {
                    drawRoundRect(
                        brush = Brush.horizontalGradient(
                            colors = listOf(activeGlow.copy(alpha = 0.85f), activeGlow),
                            endX = fillW.coerceAtLeast(1f),
                        ),
                        size = Size(fillW, size.height),
                        cornerRadius = r,
                    )
                }
                drawRoundRect(
                    brush = Brush.verticalGradient(
                        colors = listOf(
                            Color.White.copy(alpha = if (dark) 0.25f else 0.55f),
                            Color.Transparent,
                        ),
                    ),
                    cornerRadius = r,
                    style = Stroke(width = 0.8.dp.toPx()),
                )
            }

            // Magnifying glass thumb pill
            val usablePx = (trackWidthPx - maxThumbHalfPx * 2f).coerceAtLeast(1f)
            val centerPx = maxThumbHalfPx + fraction * usablePx
            val leftPx = (centerPx - thumbHalfPx).roundToInt()
            val thumbTintAlpha = (0.88f - lensFactor * 0.66f).coerceIn(0.18f, 0.88f)
            Box(
                Modifier
                    .offset { IntOffset(if (rtl) -leftPx else leftPx, 0) }
                    .size(width = thumbW, height = thumbH)
                    .graphicsLayer {
                        shadowElevation = (4f + 5f * lensFactor).dp.toPx()
                        shape = CircleShape
                        clip = false
                    },
            ) {
                GlassLensBackdrop(
                    shape = CircleShape,
                    tintColor = Color.White,
                    tintAlpha = thumbTintAlpha,
                    params = glass,
                    modifier = Modifier.fillMaxSize(),
                    lensBoost = 0.06f + 0.12f * lensFactor,
                    refractionScale = 0.9f + 0.55f * lensFactor,
                    blurScale = (0.45f - 0.30f * lensFactor).coerceAtLeast(0.10f),
                    rimScale = 1.1f + 0.45f * lensFactor,
                    dark = dark,
                ) {}
            }
        }
    }

@Composable
private fun GlassSlideToConfirmImpl(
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
        val glass = rememberLiquidGlassParams()
        val reduced = isReducedMotion()
        val haptics = rememberHaptics()
        val density = LocalDensity.current
        val scope = rememberCoroutineScope()
        val dark = scheme.surface.luminance() < 0.5f

        val progress = remember { Animatable(if (confirmed) 1f else 0f) }
        var dragging by remember { mutableStateOf(false) }
        var dragProgress by remember { mutableFloatStateOf(0f) }
        var crossedThreshold by remember { mutableStateOf(false) }
        var focused by remember { mutableStateOf(false) }
        // One confirm per arming: until the parent flips `confirmed` (or the
        // reset below re-arms after a rejection), a second slide or TalkBack
        // double-tap must not fire onConfirm again (same latch as Expressive).
        var fired by remember { mutableStateOf(false) }
        // Thumb sits at CenterStart (right in RTL); offset/drag are physical, so both flip sign in RTL.
        val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
        var trackWidthPx by remember { mutableFloatStateOf(1f) }
        val latestOnConfirm by rememberUpdatedState(onConfirm)
        val latestConfirmed by rememberUpdatedState(confirmed)
        val latestReduced by rememberUpdatedState(reduced)
        fun fire(): Boolean {
            if (fired) return false
            fired = true
            latestOnConfirm()
            return true
        }
        // Controlled component: if the parent never flips `confirmed`
        // (rejected / async failure), the thumb must not stay parked at the
        // end under an unconfirmed label. Give a synchronous flip a beat.
        suspend fun resetIfUnconfirmed() {
            delay(400)
            if (!latestConfirmed && !dragging) {
                progress.animateTo(
                    0f,
                    if (latestReduced) tween(1) else spring(dampingRatio = 0.72f, stiffness = 520f),
                )
                fired = false
            }
        }

        LaunchedEffect(confirmed) {
            // Confirming mid-drag restarts pointerInput without onDragCancel;
            // clear the drag or the thumb strands short of the confirmed end.
            if (confirmed) dragging = false
            // Parent reset (confirmed true -> false) re-arms; initial false is a no-op.
            if (!confirmed) fired = false
            if (!dragging) {
                progress.animateTo(
                    targetValue = if (confirmed) 1f else 0f,
                    animationSpec = if (reduced) tween(1) else spring(dampingRatio = 0.78f, stiffness = 560f),
                )
            }
        }
        LaunchedEffect(enabled) {
            if (!enabled && dragging) {
                dragging = false
                progress.animateTo(
                    targetValue = if (latestConfirmed) 1f else 0f,
                    animationSpec = if (reduced) tween(1) else spring(dampingRatio = 0.72f, stiffness = 520f),
                )
            }
        }

        val lensFactor by animateFloatAsState(
            targetValue = if (dragging && enabled && !confirmed) 1f else 0f,
            animationSpec = if (reduced) tween(1) else spring(dampingRatio = 0.64f, stiffness = 520f),
            label = "glass.slide.lens",
        )

        val thumbW = lerpDp(46.dp, 56.dp, lensFactor)
        val thumbH = 46.dp
        val pad = 4.dp
        val thumbPx = with(density) { thumbW.toPx() }
        val padPx = with(density) { pad.toPx() }
        val pillShape = design.shapes.pill

        val trackTint by animateColorAsState(
            targetValue = if (confirmed) {
                tones.success.subtle
            } else {
                if (dark) scheme.surfaceContainerHigh else Color.White
            },
            animationSpec = if (reduced) tween(1) else spring(dampingRatio = 0.85f, stiffness = 480f),
            label = "glass.slide.track",
        )
        val accentColor by animateColorAsState(
            targetValue = if (confirmed || progress.value >= 0.82f) tones.success.base else scheme.primary,
            animationSpec = if (reduced) tween(1) else tween(120),
            label = "glass.slide.accent",
        )

        GlassLensBackdrop(
            shape = pillShape,
            tintColor = trackTint,
            // Label sits on this track: tint floor keeps text contrast off the backdrop (P1 #9).
            tintAlpha = if (confirmed) 0.72f else (0.62f + glass.tint * 0.20f).coerceIn(0.62f, 0.82f),
            params = glass,
            modifier = modifier
                .fillMaxWidth()
                .height(54.dp)
                .graphicsLayer { alpha = if (enabled || confirmed) 1f else 0.45f }
                .semantics(mergeDescendants = true) {
                    contentDescription = if (confirmed) confirmedLabel else label
                    // Confirmed is a completed state at full alpha, not a disabled action.
                    if (!enabled && !confirmed) disabled()
                    // TalkBack path: the slide gesture alone is not operable (DESIGN-REVIEW P2 #17).
                    // Role.Button so it is announced as a button; onClick label null, else
                    // TalkBack repeats the contentDescription as the action.
                    if (enabled && !confirmed) {
                        role = Role.Button
                        onClick(label = null) {
                            if (fire()) scope.launch { resetIfUnconfirmed() }
                            true
                        }
                    }
                }
                .onFocusChanged { focused = it.isFocused }
                .then(
                    if (focused && enabled && !confirmed) {
                        Modifier.border(2.dp, scheme.primary, pillShape)
                    } else {
                        Modifier
                    },
                )
                .confirmKeys(enabled, confirmed) { if (fire()) scope.launch { resetIfUnconfirmed() } }
                .onSizeChanged { trackWidthPx = it.width.toFloat().coerceAtLeast(1f) },
            lensBoost = 0.04f,
            rimScale = 1.05f,
            contentAlignment = Alignment.Center,
            dark = dark,
        ) {
            // Progressive luminous wake trailing behind the sliding glass lens
            Box(
                Modifier
                    .fillMaxSize()
                    .drawBehind {
                        val p = progress.value.coerceIn(0f, 1f)
                        if (p > 0.01f) {
                            val wakeW = (padPx + thumbPx * 0.5f + p * (size.width - thumbPx - padPx * 2f))
                                .coerceIn(0f, size.width)
                            val r = CornerRadius(size.height * 0.5f, size.height * 0.5f)
                            drawRoundRect(
                                brush = Brush.horizontalGradient(
                                    colors = listOf(
                                        accentColor.copy(alpha = 0.16f + 0.20f * p),
                                        accentColor.copy(alpha = 0.34f + 0.22f * p),
                                    ),
                                    startX = if (rtl) size.width else 0f,
                                    endX = if (rtl) size.width - wakeW else wakeW.coerceAtLeast(1f),
                                ),
                                topLeft = Offset(if (rtl) size.width - wakeW else 0f, 0f),
                                size = Size(wakeW, size.height),
                                cornerRadius = r,
                            )
                        }
                    },
            )

            Text(
                text = if (confirmed) confirmedLabel else label,
                // Keep the label clear of the thumb at the start edge (pad + the
                // swollen 56dp lens, logical start so RTL mirrors with the thumb)
                // and ellipsise instead of clipping under it, as the other packs do.
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(start = 64.dp, end = 16.dp)
                    .graphicsLayer {
                        alpha = if (confirmed) 1f else (1f - progress.value * 0.65f).coerceIn(0.30f, 1f)
                    },
                style = MaterialTheme.typography.labelLarge,
                color = if (confirmed) tones.success.onSubtle else scheme.onSurface,
                textAlign = TextAlign.Center,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )

            val travelPx = (trackWidthPx - thumbPx - padPx * 2f).coerceAtLeast(1f)
            val thumbTintAlpha = if (confirmed) {
                0.84f
            } else {
                (0.76f - lensFactor * 0.32f).coerceIn(0.36f, 0.84f)
            }

            // Drag verb: refracting glass lens thumb that glows and swells while sliding
            Box(
                Modifier
                    .align(Alignment.CenterStart)
                    .padding(pad)
                    // Clamp spring overshoot: past 1 the thumb slides out of the clipped track.
                    .offset { IntOffset(((if (rtl) -1f else 1f) * progress.value.coerceIn(0f, 1f) * travelPx).roundToInt(), 0) }
                    .size(width = thumbW, height = thumbH)
                    .graphicsLayer {
                        shadowElevation = (4f + 6f * lensFactor).dp.toPx()
                        shape = pillShape
                        clip = false
                    }
                    .pointerInput(enabled, confirmed, rtl, density) {
                        if (!enabled || confirmed) return@pointerInput
                        detectHorizontalDragGestures(
                            onDragStart = {
                                dragging = true
                                dragProgress = progress.value.coerceIn(0f, 1f)
                                crossedThreshold = false
                            },
                            onDragEnd = {
                                dragging = false
                                val finalProgress = dragProgress
                                scope.launch {
                                    if (latestConfirmed) {
                                        progress.animateTo(
                                            1f,
                                            if (reduced) tween(1) else spring(dampingRatio = 0.78f, stiffness = 700f),
                                        )
                                    } else if (finalProgress >= 0.82f) {
                                        haptics.confirm()
                                        progress.animateTo(
                                            1f,
                                            if (reduced) tween(1) else spring(dampingRatio = 0.78f, stiffness = 700f),
                                        )
                                        // Reset even when fire() is false: an earlier
                                        // TalkBack/keyboard fire whose reset was skipped
                                        // because this drag was running would otherwise
                                        // leave the thumb parked at the end, latched,
                                        // under an unconfirmed label.
                                        fire()
                                        resetIfUnconfirmed()
                                    } else {
                                        progress.animateTo(
                                            0f,
                                            if (reduced) tween(1) else spring(dampingRatio = 0.72f, stiffness = 520f),
                                        )
                                        // A re-drag below the threshold after firing re-arms.
                                        if (!latestConfirmed) fired = false
                                    }
                                }
                            },
                            onDragCancel = {
                                dragging = false
                                scope.launch {
                                    progress.animateTo(
                                        if (latestConfirmed) 1f else 0f,
                                        if (reduced) tween(1) else spring(dampingRatio = 0.72f, stiffness = 520f),
                                    )
                                    if (!latestConfirmed) fired = false
                                }
                            },
                        ) { change, dragAmount ->
                            change.consume()
                            // Denominator matches the swollen lens thumb (56dp): captured thumbPx
                            // was the resting 46dp and stale inside pointerInput, so the knob
                            // lagged the finger while dragging (same fix as the glass switch).
                            val currentTravel = (trackWidthPx - with(density) { 56.dp.toPx() } - padPx * 2f).coerceAtLeast(1f)
                            // Accumulate synchronously: queued snapTo launches can run after
                            // onDragEnd, which must decide from the final position, and a stale
                            // snap must not cancel the settle animation.
                            dragProgress = (dragProgress + (if (rtl) -dragAmount else dragAmount) / currentTravel).coerceIn(0f, 1f)
                            val next = dragProgress
                            if (next >= 0.82f && !crossedThreshold) {
                                crossedThreshold = true
                                haptics.threshold()
                            } else if (next < 0.78f && crossedThreshold) {
                                crossedThreshold = false
                            }
                            scope.launch { if (dragging) progress.snapTo(next) }
                        }
                    },
            ) {
                GlassLensBackdrop(
                    shape = pillShape,
                    tintColor = accentColor,
                    tintAlpha = thumbTintAlpha,
                    params = glass,
                    modifier = Modifier.fillMaxSize(),
                    lensBoost = 0.06f + 0.10f * lensFactor,
                    refractionScale = 1.0f + 0.45f * lensFactor,
                    blurScale = (0.45f - 0.25f * lensFactor).coerceAtLeast(0.15f),
                    rimScale = 1.2f + 0.35f * lensFactor,
                    contentAlignment = Alignment.Center,
                    dark = dark,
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
    }

object LiquidGlassNavBarRenderer : NavBarRenderer {
    override val id = LIQUID_GLASS_ID
    override val label = "Glass Lens"
    override val needsBackdrop get() = liveGlassPlatformCapable
    override val params = LiquidGlassThemeParams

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
        val glass = rememberLiquidGlassParams()
        val density = LocalDensity.current
        val dark = scheme.surface.luminance() < 0.5f

        val maxWidth = (tabs.size * 94).dp.coerceIn(216.dp, 388.dp)
        val barShape = design.shapes.pill
        val cornerScale = design.config.cornerScale

        val barTint = if (dark) scheme.surfaceContainerHigh else Color.White
        val barTintAlpha = (glass.tint + if (dark) 0.14f else 0.24f).coerceIn(0.85f, 0.94f)
        // Clear luminous magnifying lens so active labels stay crisp on both monochrome (Graphite) and colored palettes.
        val lensTint = if (dark) Color.White else lerp(Color.White, scheme.primary, 0.08f)
        val lensTintAlpha = if (dark) 0.10f else 0.56f
        val activeTint = if (dark) scheme.onSurface else scheme.primary
        val inactiveTint = scheme.onSurfaceVariant

        val latestPosition by rememberUpdatedState(position)
        val latestLift by rememberUpdatedState(lift)
        val latestVelocity by rememberUpdatedState(dragVelocity)
        val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl

        var barRootPos by remember { mutableStateOf(Offset.Zero) }
        var barSize by remember { mutableStateOf(IntSize.Zero) }

        val padPx = with(density) { FloatingNavBarPad.toPx() }
        val shadowDp = (12f * design.config.shadowScale.finiteOr(1f).coerceIn(0f, 2f)).dp

        // Travel verb: floating refracting glass bar + moving magnifying clear lens pill
        Box(
            modifier = modifier
                .padding(horizontal = 12.dp)
                .widthIn(max = maxWidth)
                .fillMaxWidth()
                .height(floatingNavBarHeight())
                .graphicsLayer {
                    shadowElevation = shadowDp.toPx()
                    shape = barShape
                    clip = false
                }
                .onGloballyPositioned { coords ->
                    val nextPos = coords.positionInRoot()
                    if (nextPos != barRootPos) barRootPos = nextPos
                    if (coords.size != barSize) barSize = coords.size
                },
        ) {
            GlassLensBackdrop(
                shape = barShape,
                tintColor = barTint,
                tintAlpha = barTintAlpha,
                params = glass,
                modifier = Modifier
                    .fillMaxSize()
                    .then(trackModifier),
                lensBoost = 0.03f,
                refractionScale = 0.85f,
                blurScale = 1.0f,
                rimScale = 1.0f,
                dark = dark,
                rootPositionOverride = { barRootPos },
            ) {
                // AbsoluteTopLeft: the lens translationX is a physical left; TopStart would
                // re-base it at the right edge in RTL and push the lens off the bar.
                Box(Modifier.fillMaxSize(), contentAlignment = AbsoluteAlignment.TopLeft) {
                    // Moving clear magnifying lens pill behind the tab icons
                    if (barSize.width > 4 && barSize.height > 4) {
                        val trackW = (barSize.width - padPx * 2f).coerceAtLeast(1f)
                        val trackH = (barSize.height - padPx * 2f).coerceAtLeast(1f)
                        val slotW = trackW / tabs.size
                        val lensWidthDp = with(density) { slotW.toDp() }
                        val lensHeightDp = with(density) { trackH.toDp() }

                        fun computeLensLeft(pos: Float, liftNow: Float, vel: Float): Pair<Float, Pair<Float, Float>> {
                            val frac = abs(pos - pos.roundToInt()) * 2f
                            val speedStretch = (abs(vel.takeIf { it.isFinite() } ?: 0f) * 3.0f).coerceIn(0f, 1f)
                            val stretchX = maxOf(frac * 0.18f, speedStretch * 0.22f) + liftNow * 0.08f
                            val stretchY = liftNow * 0.14f + frac * 0.03f
                            // Row lays tabs out right-to-left in RTL; the indicator follows (position is a logical index).
                            val centerX = if (rtl) barSize.width - padPx - (pos + 0.5f) * slotW else padPx + (pos + 0.5f) * slotW
                            val scaledW = slotW * (1f + stretchX)
                            val minCenter = padPx * (1f - 0.35f * liftNow) + scaledW * 0.5f
                            val maxCenter = (barSize.width - padPx * (1f - 0.35f * liftNow) - scaledW * 0.5f)
                                .coerceAtLeast(minCenter)
                            val clampedCenter = centerX.coerceIn(minCenter, maxCenter)
                            return (clampedCenter - slotW * 0.5f) to (stretchX to stretchY)
                        }

                        GlassLensBackdrop(
                            shape = barShape,
                            tintColor = lensTint,
                            tintAlpha = lensTintAlpha,
                            params = glass,
                            modifier = Modifier
                                .size(width = lensWidthDp, height = lensHeightDp)
                                .graphicsLayer {
                                    val count = tabs.size
                                    val pos = latestPosition().takeIf { it.isFinite() }?.coerceIn(0f, (count - 1).toFloat()) ?: 0f
                                    val liftNow = latestLift().takeIf { it.isFinite() }?.coerceIn(0f, 1.5f) ?: 0f
                                    val (left, stretches) = computeLensLeft(pos, liftNow, latestVelocity())
                                    translationX = left
                                    translationY = padPx
                                    scaleX = 1f + stretches.first
                                    scaleY = 1f + stretches.second
                                },
                            lensBoost = 0.12f,
                            refractionScale = 1.25f,
                            blurScale = 0.28f,
                            rimScale = 1.25f,
                            dark = dark,
                            clearLens = true,
                            rootPositionOverride = {
                                val count = tabs.size
                                val pos = latestPosition().takeIf { it.isFinite() }?.coerceIn(0f, (count - 1).toFloat()) ?: 0f
                                val liftNow = latestLift().takeIf { it.isFinite() }?.coerceIn(0f, 1.5f) ?: 0f
                                val (left, _) = computeLensLeft(pos, liftNow, latestVelocity())
                                Offset(barRootPos.x + left, barRootPos.y + padPx)
                            },
                        ) {}
                    }

                    // Crisp labels & icons using SharedNavItem
                    Row(
                        Modifier
                            .fillMaxSize()
                            .padding(FloatingNavBarPad),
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
                                modifier = Modifier
                                    .weight(1f)
                                    .fillMaxHeight()
                                    .then(itemModifier(index, feature)),
                            )
                        }
                    }

                    // Dynamic specular caustic highlight sweeping across the lens during lift/travel
                    Box(
                        Modifier
                            .fillMaxSize()
                            .drawBehind {
                                val count = tabs.size
                                if (count <= 0 || size.width <= 4f || size.height <= 4f) return@drawBehind
                                val pad = FloatingNavBarPad.toPx()
                                val trackW = (size.width - pad * 2f).coerceAtLeast(1f)
                                val trackH = (size.height - pad * 2f).coerceAtLeast(1f)
                                val pos = latestPosition().takeIf { it.isFinite() }?.coerceIn(0f, (count - 1).toFloat()) ?: 0f
                                val slotW = trackW / count
                                val liftNow = latestLift().takeIf { it.isFinite() }?.coerceIn(0f, 1.5f) ?: 0f
                                val frac = abs(pos - pos.roundToInt()) * 2f
                                val speedStretch = (abs(latestVelocity().takeIf { it.isFinite() } ?: 0f) * 3.0f).coerceIn(0f, 1f)
                                val stretch = maxOf(frac * 0.18f, speedStretch * 0.22f) + liftNow * 0.08f

                                val pillW = (slotW * (1f + stretch)).coerceAtMost(trackW)
                                val pillH = (trackH * (1f + liftNow * 0.14f + frac * 0.03f)).coerceAtMost(size.height - 2f)
                                val centerX = if (rtl) size.width - pad - (pos + 0.5f) * slotW else pad + (pos + 0.5f) * slotW
                                val minLeft = pad * (1f - 0.35f * liftNow)
                                val maxLeft = (size.width - minLeft - pillW).coerceAtLeast(minLeft)
                                val left = (centerX - pillW * 0.5f).coerceIn(minLeft, maxLeft)
                                val top = (size.height - pillH) * 0.5f
                                val r = (pillH * 0.5f) * cornerScale.finiteOr(1f).coerceIn(0f, 1f)
                                val radius = CornerRadius(r, r)

                                val activeMotion = maxOf(liftNow, frac * 0.8f, speedStretch * 0.6f)
                                val glossAlpha = ((0.06f + 0.14f * activeMotion) * glass.rim).coerceIn(0f, 0.24f)
                                if (glossAlpha > 0.005f) {
                                    drawRoundRect(
                                        brush = Brush.verticalGradient(
                                            colors = listOf(Color.White.copy(alpha = glossAlpha), Color.Transparent),
                                            startY = top,
                                            endY = top + pillH * 0.55f,
                                        ),
                                        topLeft = Offset(left, top),
                                        size = Size(pillW, pillH),
                                        cornerRadius = radius,
                                    )
                                }

                                val rimAlpha = ((if (dark) 0.28f else 0.65f) + activeMotion * 0.28f) * glass.rim
                                if (rimAlpha > 0.01f) {
                                    drawRoundRect(
                                        brush = Brush.linearGradient(
                                            colorStops = arrayOf(
                                                0.0f to Color.White.copy(alpha = rimAlpha.coerceIn(0f, 0.92f)),
                                                0.48f to Color.White.copy(alpha = (rimAlpha * 0.12f).coerceIn(0f, 0.3f)),
                                                1.0f to Color.White.copy(alpha = (rimAlpha * 0.52f).coerceIn(0f, 0.7f)),
                                            ),
                                            start = Offset(left, top),
                                            end = Offset(left + pillW, top + pillH),
                                        ),
                                        topLeft = Offset(left, top),
                                        size = Size(pillW, pillH),
                                        cornerRadius = radius,
                                        style = Stroke(width = (1.dp + (activeMotion * 0.45f).dp).toPx()),
                                    )
                                }
                            },
                    )
                }
            }
        }
    }
}

private data class GlassControlStyle(
    val tintColor: Color,
    val tintAlpha: Float,
    val contentColor: Color,
    val rimScale: Float,
)
