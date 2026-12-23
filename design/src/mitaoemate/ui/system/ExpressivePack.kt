package mitaoemate.ui.system

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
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
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.material3.Button as M3Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton as M3IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialShapes
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedIconButton
import androidx.compose.material3.Slider as M3Slider
import androidx.compose.material3.SliderState
import androidx.compose.material3.Surface as M3Surface
import androidx.compose.material3.Switch as M3Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.toShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.derivedStateOf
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
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.composables.icons.lucide.ArrowRight
import com.composables.icons.lucide.Check
import com.composables.icons.lucide.Lucide
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import mitaoemate.ui.AppTheme
import mitaoemate.ui.autoMirrored
import mitaoemate.ui.ButtonSize
import mitaoemate.ui.confirmKeys
import mitaoemate.ui.Feature
import mitaoemate.ui.floatingNavBarHeight
import mitaoemate.ui.FloatingNavBarPad
import mitaoemate.ui.rememberHaptics
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.roundToInt
import kotlin.math.sin

/**
 * A config scale safe to turn into Dp/geometry. resolveDesign normalizes, but a
 * manually built ResolvedDesign (preview, test) can carry NaN/∞/huge scales, and
 * coerceIn/coerceAtLeast pass NaN straight through into border widths, shadow
 * elevation and corner radii — NaN Dp crashes layout. Same bounds normalized()
 * applies, re-applied at the point of use (as ResolvedDesign.dp already does).
 */
private fun Float.scaleOr(fallback: Float, min: Float, max: Float): Float =
    // NaN falls back; ±∞ clamps to the bound, exactly as normalized() treats
    // these scales (isFinite() here sent both infinities to the fallback).
    if (isNaN()) fallback else coerceIn(min, max)

const val HAIRLINE_SURFACE_ID = "hairline_flat"
const val AURORA_ATMOSPHERE_ID = "aurora_glow"
const val STARFIELD_ATMOSPHERE_ID = "starfield"

/** Built-in Material 3 Expressive pack: exact visual baseline of mitaoe-mate. */
object ExpressivePack : ThemePack {
    override val id = EXPRESSIVE_ID
    override val preset = DesignPreset(
        id = EXPRESSIVE_ID,
        label = "Material 3",
        tagline = "Expressive tonal surfaces & crisp springs",
        badge = "Default",
        config = DesignConfig.Default,
        previewPrimary = Color(0xFF4F46E5),
        previewSurface = Color(0xFFF5F3F3),
        previewAccent = Color(0xFF4F46E5),
        previewKind = PreviewKind.Rounded,
    )
    override val surfaces = listOf(ExpressiveSurfaceRenderer)
    override val controls = listOf(ExpressiveControlRenderer)
    override val navBars = listOf(ExpressiveNavBarRenderer)
}

/** Extra mix-and-match building blocks shipped in //design (minimal flat surface, ambient glows, extra palettes). */
object BuiltInExtrasPack : ThemePack {
    override val id = "builtin_extras"
    override val surfaces = listOf(HairlineFlatSurfaceRenderer)
    override val atmospheres = listOf(AuroraGlowAtmosphere, StarfieldAtmosphere)
    override val palettes = listOf(
        ThemePalette(
            id = "emerald",
            label = "Emerald",
            primarySwatch = Color(0xFF047857),
            accentSwatch = Color(0xFF065F46), // 7.16:1 on surfaceSwatch (was 2.36:1)
            surfaceSwatch = Color(0xFFF3F8F5),
            resolve = { dark, black -> seededColorScheme(Color(0xFF047857), dark, black) },
        ),
        ThemePalette(
            id = "rose",
            label = "Rose",
            primarySwatch = Color(0xFFBE123C),
            accentSwatch = Color(0xFFD81B4C), // 4.63:1 on surfaceSwatch (was 3.39:1)
            surfaceSwatch = Color(0xFFFBF4F6),
            resolve = { dark, black -> seededColorScheme(Color(0xFFBE123C), dark, black) },
        ),
        ThemePalette(
            id = "amber",
            label = "Amber",
            primarySwatch = Color(0xFFB45309),
            accentSwatch = Color(0xFF92400E), // 6.69:1 on surfaceSwatch (was 2.03:1)
            surfaceSwatch = Color(0xFFFBF8F2),
            resolve = { dark, black -> seededColorScheme(Color(0xFFB45309), dark, black) },
        ),
    )
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
object ExpressiveSurfaceRenderer : SurfaceRenderer {
    override val id = EXPRESSIVE_ID
    override val label = "Material Tonal"

    @Composable
    override fun badgeShape(role: BadgeRole, variant: Int): Shape {
        if (LocalDesign.current.config.cornerScale.scaleOr(1f, 0f, 1.5f) <= 0.05f) return RectangleShape
        return when (role) {
            BadgeRole.Hero -> when (variant % 3) {
                0 -> MaterialShapes.Sunny.toShape()
                1 -> MaterialShapes.Cookie7Sided.toShape()
                else -> MaterialShapes.Cookie9Sided.toShape()
            }
            BadgeRole.Status -> when (variant) {
                0 -> MaterialShapes.Cookie9Sided.toShape()
                1 -> MaterialShapes.Sunny.toShape()
                2 -> MaterialShapes.Burst.toShape()
                else -> CircleShape
            }
            BadgeRole.Icon -> when (variant % 4) {
                0 -> MaterialShapes.Cookie7Sided.toShape()
                1 -> MaterialShapes.Sunny.toShape()
                2 -> MaterialShapes.Clover4Leaf.toShape()
                else -> LocalDesign.current.shapes.inset
            }
            BadgeRole.Avatar -> CircleShape
            BadgeRole.Watermark -> MaterialShapes.Cookie9Sided.toShape()
        }
    }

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
        val design = LocalDesign.current
        val borderWidth = if (borderColor != null) (1f * design.config.borderScale.scaleOr(1f, 0.5f, 2f)).dp else 0.dp
        val m = modifier
            .clip(shape)
            .background(fill, shape)
            .then(if (borderColor != null && borderWidth > 0.dp) Modifier.border(borderWidth, borderColor, shape) else Modifier)
            .then(if (onClick != null) Modifier.clickable(role = Role.Button, onClick = onClick) else Modifier)
            .padding(padding)
        Box(m, content = content)
    }
}

@Composable
fun DefaultBadge(
    shape: Shape,
    fill: Color,
    modifier: Modifier = Modifier,
    borderColor: Color? = null,
    content: @Composable BoxScope.() -> Unit,
) {
    val borderWidth = if (borderColor != null) (1.2f * LocalDesign.current.config.borderScale.scaleOr(1f, 0.5f, 2f)).dp else 0.dp
    Box(
        modifier
            .clip(shape)
            .background(fill, shape)
            .then(if (borderColor != null && borderWidth > 0.dp) Modifier.border(borderWidth, borderColor, shape) else Modifier),
        contentAlignment = Alignment.Center,
        content = content,
    )
}

@Composable
fun DefaultProgressTrack(
    progress: Float,
    color: Color,
    modifier: Modifier = Modifier,
    height: Dp = 8.dp,
    trackColor: Color = MaterialTheme.colorScheme.surfaceContainerHighest,
    haloColor: Color = AppTheme.colors.card,
    threshold: Float? = null,
    marker: Float? = null,
) {
    val ink = MaterialTheme.colorScheme.onSurface
    val cornerScale = LocalDesign.current.config.cornerScale
    // NaN/Infinity from a 0/0 caller ratio must not reach Canvas (NaN sizes throw / vanish).
    val clamped = if (progress.isFinite()) progress.coerceIn(0f, 1f) else 0f
    val safeThreshold = threshold?.takeIf { it.isFinite() }
    val safeMarker = marker?.takeIf { it.isFinite() }
    val safeHeight = if (height.value.isFinite()) height.coerceAtLeast(0.dp) else 8.dp
    val extra = if (safeThreshold != null || safeMarker != null) 8.dp else 0.dp
    // Mirror in RTL like the other six packs' progress tracks: fill grows from the start edge.
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
    Canvas(modifier.fillMaxWidth().height(safeHeight + extra).graphicsLayer { scaleX = if (rtl) -1f else 1f }) {
        val h = safeHeight.toPx()
        val top = (size.height - h) / 2f
        val r = (h / 2f) * (if (cornerScale.isFinite()) cornerScale.coerceIn(0f, 1f) else 1f)
        val radius = CornerRadius(r, r)
        val gap = if (safeThreshold != null || safeMarker != null) 3.dp.toPx() else 0f
        val width = (size.width * clamped).coerceIn(0f, size.width)
        // Minimum fill is one cap wide, but never wider than the track itself:
        // on a track narrower than its height the old coerceAtLeast(h) painted
        // past the canvas edge into whatever sat beside it.
        val fillW = if (width > 0f) width.coerceAtLeast(minOf(h, size.width)) else 0f
        val rest = if (fillW > 0f) fillW + gap else 0f
        if (rest < size.width) drawRoundRect(trackColor, Offset(rest, top), Size(size.width - rest, h), radius)
        if (fillW > 0f) drawRoundRect(color, Offset(0f, top), Size(fillW, h), radius)
        safeThreshold?.let { t ->
            val x = size.width * t.coerceIn(0f, 1f)
            val cap = 1.5.dp.toPx()
            drawLine(haloColor, Offset(x, cap), Offset(x, size.height - cap), 7.dp.toPx(), StrokeCap.Round)
            drawLine(ink, Offset(x, cap), Offset(x, size.height - cap), 3.dp.toPx(), StrokeCap.Round)
        }
        safeMarker?.let { m ->
            val rad = 4.dp.toPx()
            // coerceIn(min, max) throws when the track is narrower than its height.
            val cx = (size.width * m.coerceIn(0f, 1f)).coerceIn(minOf(h / 2f, size.width / 2f), maxOf(size.width - h / 2f, size.width / 2f))
            drawCircle(haloColor, rad + 2.dp.toPx(), Offset(cx, size.height / 2f))
            drawCircle(ink, rad, Offset(cx, size.height / 2f))
        }
    }
}

@Composable
fun DefaultSegmentedChrome(
    modifier: Modifier = Modifier,
    content: @Composable BoxScope.() -> Unit,
) {
    Box(modifier, content = content)
}

@Composable
fun DefaultSegmentedPill(
    modifier: Modifier = Modifier,
    fill: Color,
    borderColor: Color? = null,
) {
    val shape = LocalDesign.current.shapes.pill
    Box(
        modifier
            .clip(shape)
            .background(fill, shape)
            .then(if (borderColor != null) Modifier.border(1.dp, borderColor, shape) else Modifier),
    )
}

object HairlineFlatSurfaceRenderer : SurfaceRenderer {
    override val id = HAIRLINE_SURFACE_ID
    override val label = "Editorial Flat"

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
        val stroke = borderColor ?: scheme.outlineVariant
        val width = (1f * design.config.borderScale.scaleOr(1f, 0.5f, 2f)).dp
        val flatFill = when (role) {
            // Chip keeps its fill like TilePrimary: a solid status chip pairs
            // surface-coloured text with tone.base, and flattening that fill
            // 65% toward the background left the text at ~1.6:1 (white on a
            // 35% emerald wash) instead of the tone's designed contrast.
            SurfaceRole.TilePrimary, SurfaceRole.Chip -> fill
            SurfaceRole.Dialog, SurfaceRole.Sheet, SurfaceRole.Toast -> scheme.surface
            else -> lerp(scheme.background, fill, 0.35f)
        }
        val m = modifier
            .clip(shape)
            .background(flatFill, shape)
            .border(width, stroke, shape)
            .then(if (onClick != null) Modifier.clickable(role = Role.Button, onClick = onClick) else Modifier)
            .padding(padding)
        Box(m, content = content)
    }

    @Composable
    override fun badgeShape(role: BadgeRole, variant: Int): Shape = when (role) {
        BadgeRole.Avatar -> LocalDesign.current.shapes.small
        else -> LocalDesign.current.shapes.chip
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
object ExpressiveControlRenderer : ControlRenderer {
    override val id = EXPRESSIVE_ID
    override val label = "Material 3"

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
        val shapes = ButtonDefaults.shapes(shape = LocalDesign.current.shapes.pill)
        val m = modifier.defaultMinSize(minHeight = size.min)
        val body: @Composable RowScope.() -> Unit = {
            prefix?.let { Icon(it, null, Modifier.size(18.dp)) }
            content()
        }
        val arrangement = Arrangement.spacedBy(size.gap, Alignment.CenterHorizontally)
        when (kind) {
            ButtonKind.Primary -> M3Button(
                onPress ?: {}, modifier = m, enabled = onPress != null, shapes = shapes, contentPadding = size.padding,
            ) { Row(horizontalArrangement = arrangement, verticalAlignment = Alignment.CenterVertically, content = body) }
            ButtonKind.Tonal -> FilledTonalButton(
                onPress ?: {}, modifier = m, enabled = onPress != null, shapes = shapes, contentPadding = size.padding,
            ) { Row(horizontalArrangement = arrangement, verticalAlignment = Alignment.CenterVertically, content = body) }
            ButtonKind.Outline -> OutlinedButton(
                onPress ?: {}, modifier = m, enabled = onPress != null, shapes = shapes, contentPadding = size.padding,
            ) { Row(horizontalArrangement = arrangement, verticalAlignment = Alignment.CenterVertically, content = body) }
            ButtonKind.Ghost -> TextButton(
                onPress ?: {}, modifier = m, enabled = onPress != null, shapes = shapes, contentPadding = size.padding,
            ) { Row(horizontalArrangement = arrangement, verticalAlignment = Alignment.CenterVertically, content = body) }
            ButtonKind.Danger -> M3Button(
                onPress ?: {},
                modifier = m,
                enabled = onPress != null,
                shapes = shapes,
                colors = ButtonDefaults.buttonColors(scheme.error, scheme.onError),
                contentPadding = size.padding,
            ) { Row(horizontalArrangement = arrangement, verticalAlignment = Alignment.CenterVertically, content = body) }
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
        val label = when (phase) {
            ActionPhase.Idle -> idleLabel
            ActionPhase.Busy -> busyLabel
            ActionPhase.Done -> doneLabel
        }
        Button(
            onPress = if (phase == ActionPhase.Idle) onPress else null,
            modifier = modifier,
            kind = ButtonKind.Primary,
            size = size,
            prefix = null,
        ) {
            when (phase) {
                ActionPhase.Busy -> CircularProgressIndicator(Modifier.size(16.dp), strokeWidth = 2.dp, color = MaterialTheme.colorScheme.onPrimary)
                ActionPhase.Done -> Icon(Lucide.Check, null, Modifier.size(18.dp))
                ActionPhase.Idle -> icon?.let { Icon(it, null, Modifier.size(18.dp)) }
            }
            Text(label, maxLines = 1)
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
        val m = modifier.size(48.dp).semantics { contentDescription = label } // was 44dp (P1 #10)
        val enabled = onPress != null
        val shapes = IconButtonDefaults.shapes(shape = LocalDesign.current.shapes.pill)
        when (kind) {
            IconActionKind.Plain -> M3IconButton(onPress ?: {}, modifier = m, enabled = enabled, content = content)
            IconActionKind.Tonal -> FilledTonalIconButton(onPress ?: {}, shapes = shapes, modifier = m, enabled = enabled, content = content)
            IconActionKind.Filled -> FilledIconButton(onPress ?: {}, shapes = shapes, modifier = m, enabled = enabled, content = content)
            IconActionKind.Outline -> OutlinedIconButton(
                onClick = onPress ?: {},
                shapes = shapes,
                modifier = m,
                enabled = enabled,
                border = IconButtonDefaults.outlinedIconButtonBorder(enabled).copy(width = 1.dp),
                content = content,
            )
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
        FilterChip(
            selected = selected,
            onClick = onClick,
            label = { Text(label, maxLines = 1) },
            modifier = modifier,
            enabled = enabled,
            shape = LocalDesign.current.shapes.chip,
            leadingIcon = icon?.let { { Icon(it, null, Modifier.size(16.dp)) } },
        )
    }

    @Composable
    override fun Switch(
        checked: Boolean,
        onCheckedChange: ((Boolean) -> Unit)?,
        modifier: Modifier,
        enabled: Boolean,
    ) {
        M3Switch(
            checked = checked,
            onCheckedChange = onCheckedChange,
            modifier = modifier,
            enabled = enabled,
            thumbContent = if (checked) ({ Icon(Lucide.Check, null, Modifier.size(SwitchDefaults.IconSize)) }) else null,
        )
    }

    @Composable
    override fun Slider(
        value: Float,
        onValueChange: (Float) -> Unit,
        modifier: Modifier,
        valueRange: ClosedFloatingPointRange<Float>,
        enabled: Boolean,
        onValueChangeFinished: (() -> Unit)?,
    ) {
        // A reversed or non-finite range makes coerceIn/SliderState throw; a NaN value
        // (0/0 ratio) poisons the thumb. Normalise once, then sync via SideEffect —
        // writing SliderState during composition can loop recomposition.
        // Degenerate ranges are unusable too, not just reversed/non-finite ones:
        // 5f..5f (and 5f..+∞ / -∞..-5f, which the old per-end fallback collapsed
        // to 5f..5f / 0f..0f) divides by a zero width inside SliderState, and a
        // finite range wider than Float.MAX_VALUE overflows that width to ∞.
        // Render those disabled on a safe 0..1 track and swallow changes, rather
        // than emitting values outside the range the caller asked for.
        val rawLo = minOf(valueRange.start, valueRange.endInclusive)
        val rawHi = maxOf(valueRange.start, valueRange.endInclusive)
        val usable = rawLo.isFinite() && rawHi.isFinite() && rawHi > rawLo && (rawHi - rawLo).isFinite()
        val range = if (usable) rawLo..rawHi else 0f..1f
        // NaN value falls to the start; ±∞ clamps to the bound it points at
        // (isFinite() here parked a +∞ value at the start of the track).
        val coerced = if (usable && !value.isNaN()) value.coerceIn(range.start, range.endInclusive) else range.start
        val state = remember(range) { SliderState(value = coerced, trackRange = range) }
        SideEffect { if (state.value != coerced) state.value = coerced }
        M3Slider(
            state = state,
            onValueChange = { next -> if (usable && next.isFinite()) onValueChange(next.coerceIn(range.start, range.endInclusive)) },
            modifier = modifier,
            enabled = enabled && usable,
            onValueChangeFinished = if (usable) onValueChangeFinished else null,
        )
    }

    @Composable
    override fun SlideToConfirm(
        label: String,
        confirmedLabel: String,
        confirmed: Boolean,
        onConfirm: () -> Unit,
        modifier: Modifier,
        enabled: Boolean,
    ) {
        DefaultSlideToConfirm(label, confirmedLabel, confirmed, onConfirm, modifier, enabled)
    }
}

@Composable
fun DefaultSlideToConfirm(
    label: String,
    confirmedLabel: String,
    confirmed: Boolean,
    onConfirm: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
) {
    val scheme = MaterialTheme.colorScheme
    val tones = AppTheme.tones
    val shapes = LocalDesign.current.shapes
    val haptics = rememberHaptics()
    val density = LocalDensity.current
    val scope = rememberCoroutineScope()
    // pointerInput below is keyed only on enabled/confirmed/rtl, so a swapped
    // onConfirm lambda would otherwise be captured stale by the drag handler.
    val latestOnConfirm by rememberUpdatedState(onConfirm)
    val latestConfirmed by rememberUpdatedState(confirmed)
    val reduced = isReducedMotion()
    val latestReduced by rememberUpdatedState(reduced)
    val progress = remember { Animatable(if (confirmed) 1f else 0f) }
    var dragging by remember { mutableStateOf(false) }
    var dragProgress by remember { mutableFloatStateOf(0f) }
    // One confirm per arming: until the parent flips `confirmed` (or the reset
    // below re-arms after a rejection), a second slide or TalkBack double-tap
    // must not fire onConfirm again.
    var fired by remember { mutableStateOf(false) }
    var trackWidthPx by remember { mutableFloatStateOf(1f) }
    val thumbPx = with(density) { 48.dp.toPx() }
    // Thumb sits at CenterStart (right in RTL); offset/drag are physical, so both flip sign in RTL.
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
    val padPx = with(density) { 4.dp.toPx() }
    // Reduced motion: settle instantly instead of springing the thumb across the track.
    suspend fun settle(target: Float, damping: Float, stiffness: Float) {
        if (latestReduced) progress.snapTo(target)
        else progress.animateTo(target, spring(dampingRatio = damping, stiffness = stiffness))
    }
    LaunchedEffect(confirmed, reduced) { settle(if (confirmed) 1f else 0f, 0.85f, 700f) }
    // Parent reset (confirmed true -> false) re-arms; the initial false is a no-op.
    LaunchedEffect(confirmed) { if (!confirmed) fired = false }
    fun fire(): Boolean {
        if (fired) return false
        fired = true
        latestOnConfirm()
        return true
    }
    // TalkBack/keyboard confirm: same feedback as the drag path (thumb travels
    // to the end, confirm haptic) and the same re-arm if the parent never flips.
    fun assistConfirm() {
        if (fire()) {
            haptics.confirm()
            scope.launch {
                settle(1f, 0.82f, 750f)
                delay(400)
                if (!latestConfirmed && !dragging) {
                    settle(0f, 0.78f, 620f)
                    fired = false
                }
            }
        }
    }
    val colorSpec = if (reduced) tween<Color>(0) else spring<Color>(dampingRatio = 1f, stiffness = 3200f)
    val trackFill by animateColorAsState(if (confirmed) tones.success.subtle else scheme.surfaceContainerHigh, colorSpec, label = "slide.track")
    val thumbFill by animateColorAsState(if (confirmed) tones.success.base else scheme.primary, colorSpec, label = "slide.thumb")
    Box(
        modifier
            .fillMaxWidth()
            .height(56.dp) // 48dp thumb + 4dp pad each side (was 52dp track / 44dp thumb)
            .alpha(if (enabled || confirmed) 1f else 0.5f)
            .semantics(mergeDescendants = true) {
                contentDescription = if (confirmed) confirmedLabel else label
                // Confirmed is a completed state at full alpha, not a disabled
                // action: only the unconfirmed disabled track announces disabled.
                if (!enabled && !confirmed) disabled()
                // TalkBack path: the slide gesture alone is not operable (DESIGN-REVIEW P2 #17).
                // Role.Button so it is announced as a button; onClick label null, else
                // TalkBack repeats the contentDescription as the action ("…, double tap to …").
                if (enabled && !confirmed) {
                    role = Role.Button
                    onClick(label = null) { assistConfirm(); true }
                }
            }
            // Keyboard/D-pad path: semantics onClick alone is not focusable.
            .confirmKeys(enabled, confirmed) { assistConfirm() }
            .clip(shapes.pill)
            .background(trackFill)
            .border(1.dp, scheme.outlineVariant, shapes.pill)
            .onSizeChanged { trackWidthPx = (it.width - thumbPx - padPx * 2f).coerceAtLeast(1f) },
        contentAlignment = Alignment.Center,
    ) {
        Text(
            if (confirmed) confirmedLabel else label,
            // Keep the label clear of the thumb at the start edge (logical start, so
            // RTL mirrors with the thumb) and ellipsise instead of clipping under it.
            modifier = Modifier.fillMaxWidth().padding(start = 56.dp, end = 16.dp),
            style = MaterialTheme.typography.labelLarge,
            color = if (confirmed) tones.success.onSubtle else scheme.onSurfaceVariant,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            textAlign = TextAlign.Center,
        )
        Box(
            Modifier
                .align(Alignment.CenterStart)
                .padding(4.dp)
                // Clamp spring overshoot: past 1 the thumb would slide out of the clipped
                // track and look like it is shrinking into the end edge.
                .offset { IntOffset(((if (rtl) -1f else 1f) * progress.value.coerceIn(0f, 1f) * trackWidthPx).roundToInt(), 0) }
                .size(48.dp)
                .clip(shapes.pill)
                .background(thumbFill)
                .pointerInput(enabled, confirmed, rtl) {
                    if (!enabled || confirmed) return@pointerInput
                    detectHorizontalDragGestures(
                        onDragStart = { dragging = true; dragProgress = progress.value.coerceIn(0f, 1f) },
                        onDragEnd = {
                            dragging = false
                            val finalProgress = dragProgress
                            scope.launch {
                                if (finalProgress >= 0.82f) {
                                    haptics.confirm()
                                    settle(1f, 0.82f, 750f)
                                    fire()
                                    // Controlled component: if the parent never flips
                                    // `confirmed` (rejected/async failure), the thumb must
                                    // not stay parked at the end under an unconfirmed
                                    // label. Give a synchronous flip a beat to land first.
                                    delay(400)
                                    if (!latestConfirmed && !dragging) {
                                        settle(0f, 0.78f, 620f)
                                        fired = false
                                    }
                                } else {
                                    settle(0f, 0.78f, 620f)
                                    // A re-drag back below the threshold after firing
                                    // re-arms, else the latch would stick if the
                                    // delayed reset above was skipped while dragging.
                                    if (!latestConfirmed) fired = false
                                }
                            }
                        },
                        onDragCancel = {
                            dragging = false
                            // Cancel also fires when enabled/confirmed flips mid-drag and
                            // pointerInput restarts; resetting then would fight the
                            // confirmed settle to 1.
                            scope.launch {
                                if (!latestConfirmed) {
                                    settle(0f, 0.8f, 620f)
                                    fired = false
                                }
                            }
                        },
                    ) { _, drag ->
                        // Accumulate synchronously: queued snapTo launches can run after
                        // onDragEnd, which must decide from the final position, and a stale
                        // snap must not cancel the settle animation.
                        dragProgress = (dragProgress + (if (rtl) -drag else drag) / trackWidthPx).coerceIn(0f, 1f)
                        val target = dragProgress
                        scope.launch { if (dragging) progress.snapTo(target) }
                    }
                },
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                if (confirmed) Lucide.Check else Lucide.ArrowRight.autoMirrored(),
                contentDescription = null,
                modifier = Modifier.size(20.dp),
                tint = if (confirmed) scheme.surface else scheme.onPrimary,
            )
        }
    }
}

object ExpressiveNavBarRenderer : NavBarRenderer {
    override val id = EXPRESSIVE_ID
    override val label = "Floating Pill"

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
        val dark = scheme.surface.luminance() < 0.5f
        val maxWidth = (tabs.size * 94).dp.coerceIn(216.dp, 388.dp)
        val barShape = LocalDesign.current.shapes.pill

        val barBg = scheme.surfaceContainerHigh.copy(alpha = if (dark) 0.96f else 0.97f)
        val barRim = scheme.outlineVariant.copy(alpha = if (dark) 0.55f else 0.65f)
        val restPillFill = if (dark) scheme.onSurface.copy(alpha = 0.13f) else scheme.primaryContainer.copy(alpha = 0.72f)
        val restPillRim = if (dark) scheme.onSurface.copy(alpha = 0.10f) else scheme.primary.copy(alpha = 0.16f)
        val glassRim = if (dark) scheme.onSurface.copy(alpha = 0.42f) else scheme.primary.copy(alpha = 0.52f)
        val activeTint = if (dark) scheme.onSurface else scheme.onPrimaryContainer
        val inactiveTint = scheme.onSurfaceVariant
        val sheenColor = scheme.onSurface

        val latestPosition by rememberUpdatedState(position)
        val latestLift by rememberUpdatedState(lift)
        val latestVelocity by rememberUpdatedState(dragVelocity)
        val cornerScale = LocalDesign.current.config.cornerScale
        val rtl = LocalLayoutDirection.current == androidx.compose.ui.unit.LayoutDirection.Rtl

        M3Surface(
            modifier = modifier
                .padding(horizontal = 12.dp)
                .widthIn(max = maxWidth)
                .fillMaxWidth()
                .height(floatingNavBarHeight()),
            shape = barShape,
            color = barBg,
            shadowElevation = (10f * LocalDesign.current.config.shadowScale.scaleOr(1f, 0f, 2f)).dp,
            tonalElevation = 2.dp,
        ) {
            Box(
                Modifier
                    .fillMaxSize()
                    .border(1.dp, barRim, barShape)
                    .then(trackModifier),
            ) {
                Box(
                    Modifier
                        .fillMaxSize()
                        .drawBehind {
                            val count = tabs.size
                            if (count <= 0) return@drawBehind
                            val pad = FloatingNavBarPad.toPx()
                            val trackW = (size.width - pad * 2f).coerceAtLeast(1f)
                            val trackH = (size.height - pad * 2f).coerceAtLeast(1f)
                            // Non-finite pager/lift values would draw NaN geometry (and a
                            // negative lift inverts the left clamp below, which throws).
                            val rawPos = latestPosition()
                            val pos = if (rawPos.isFinite()) rawPos.coerceIn(0f, (count - 1).toFloat()) else 0f
                            val slotW = trackW / count

                            val rawLift = latestLift()
                            val liftNow = if (rawLift.isFinite()) rawLift.coerceIn(0f, 1.2f) else 0f
                            val frac = abs(pos - pos.roundToInt()) * 2f
                            val rawVelocity = latestVelocity()
                            val speedStretch = if (rawVelocity.isFinite()) (abs(rawVelocity) * 2.8f).coerceIn(0f, 1f) else 0f
                            val stretch = maxOf(frac * 0.15f, speedStretch * 0.18f) + liftNow * 0.06f

                            val pillW = (slotW * (1f + stretch)).coerceAtMost(trackW)
                            val extraH = pad * 1.1f * liftNow
                            val pillH = trackH + extraH
                            // Row lays tabs out right-to-left in RTL; the pill follows.
                            val centerX = if (rtl) size.width - pad - (pos + 0.5f) * slotW else pad + (pos + 0.5f) * slotW
                            val minLeft = pad - (pad * 0.5f * liftNow)
                            val maxLeft = (size.width - minLeft - pillW).coerceAtLeast(minLeft)
                            val left = (centerX - pillW * 0.5f).coerceIn(minLeft, maxLeft)
                            val top = (size.height - pillH) * 0.5f
                            val r = (pillH * 0.5f) * cornerScale.scaleOr(1f, 0f, 1f)
                            val radius = CornerRadius(r, r)

                            val activeMotion = maxOf(liftNow, frac * 0.7f).coerceIn(0f, 1f)
                            val fillAlpha = (restPillFill.alpha * (1f - liftNow * 0.35f)).coerceIn(0f, 1f)
                            drawRoundRect(
                                color = restPillFill.copy(alpha = fillAlpha),
                                topLeft = Offset(left, top),
                                size = Size(pillW, pillH),
                                cornerRadius = radius,
                            )

                            val sheenAlpha = (liftNow * 0.12f + frac * 0.06f).coerceIn(0f, 0.16f)
                            if (sheenAlpha > 0.004f) {
                                drawRoundRect(
                                    brush = Brush.verticalGradient(
                                        colors = listOf(sheenColor.copy(alpha = sheenAlpha), Color.Transparent),
                                        startY = top,
                                        endY = top + pillH * 0.75f,
                                    ),
                                    topLeft = Offset(left, top),
                                    size = Size(pillW, pillH),
                                    cornerRadius = radius,
                                )
                            }

                            val rimColor = lerp(restPillRim, glassRim, activeMotion)
                            drawRoundRect(
                                color = rimColor,
                                topLeft = Offset(left, top),
                                size = Size(pillW, pillH),
                                cornerRadius = radius,
                                style = Stroke(width = (1.dp + (activeMotion * 0.35f).dp).toPx()),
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

/** Shared tab item composable reusable by any [NavBarRenderer] in theme modules. */
@Composable
fun SharedNavItem(
    feature: Feature,
    index: Int,
    position: () -> Float,
    activeTint: Color,
    inactiveTint: Color,
    filledIcon: (Feature) -> ImageVector,
    modifier: Modifier = Modifier,
) {
    val controls = LocalDesign.current.controls
    val baseIcon = remember(feature.id, feature.icon, controls) { controls.iconOverride(feature.id) ?: feature.icon }
    val filled = remember(feature.id, baseIcon, controls) { controls.iconOverride(feature.id) ?: filledIcon(feature) }
    val latestPosition by rememberUpdatedState(position)
    // NaN position (empty pager mid-edit) must not reach alpha/scale/lerp; fall back to
    // the first tab, matching the pill renderer's fallback.
    fun proximity(): Float {
        val p = latestPosition()
        return if (p.isFinite()) (1f - abs(p - index)).coerceIn(0f, 1f) else if (index == 0) 1f else 0f
    }
    val emphasized by remember(index) { derivedStateOf { proximity() > 0.5f } }
    // FontScale >= 1.3 (P1 #14): every label at full scale ellipsised inside its slot and
    // clipped against the 62dp pill. Unselected tabs go icon-only (TalkBack still gets the
    // label from the item semantics), the selected label may wrap to two lines, and its
    // effective size is capped at fontScale 1.6 so it fits the slot it now owns.
    // Guarded like floatingNavBarHeight: NaN/0 fontScale would divide into an
    // infinite label size below.
    val fontScale = LocalDensity.current.fontScale.takeIf { it.isFinite() && it > 0f } ?: 1f
    val largeText = fontScale >= 1.3f
    val labelSp = 10.5f * minOf(fontScale, 1.6f) / fontScale
    val labelStyle = MaterialTheme.typography.labelSmall.copy(
        fontSize = labelSp.sp,
        lineHeight = (labelSp * 1.15f).sp,
        letterSpacing = 0.sp,
        fontWeight = if (emphasized) FontWeight.SemiBold else FontWeight.Medium,
    )

    Column(
        modifier.padding(horizontal = 2.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(2.dp, Alignment.CenterVertically),
    ) {
        Box(
            Modifier
                .size(21.dp)
                .graphicsLayer {
                    val s = 1f + 0.07f * proximity()
                    scaleX = s
                    scaleY = s
                },
            contentAlignment = Alignment.Center,
        ) {
            controls.ThemedIcon(
                icon = baseIcon,
                contentDescription = null,
                modifier = Modifier.fillMaxSize().graphicsLayer { alpha = 1f - proximity() },
                tint = inactiveTint,
            )
            controls.ThemedIcon(
                icon = filled,
                contentDescription = null,
                modifier = Modifier.fillMaxSize().graphicsLayer { alpha = proximity() },
                tint = activeTint,
            )
        }
        if (!largeText || emphasized) {
            BasicText(
                feature.label,
                style = labelStyle,
                color = { lerp(inactiveTint, activeTint, proximity()) },
                maxLines = if (largeText) 2 else 1,
                softWrap = largeText,
                overflow = TextOverflow.Ellipsis,
            )
        } else {
            // Reserve one label line under icon-only tabs: without it their icons
            // centred in the full bar height while the selected tab's icon sat a
            // label-line higher, and every icon jumped as emphasis crossed 0.5
            // mid-swipe. (A two-line selected label still sits half a line
            // higher than its neighbours; one line is the common case.)
            Box(Modifier.height((10.5f * minOf(fontScale, 1.6f) * 1.15f).dp))
        }
    }
}

object AuroraGlowAtmosphere : AtmosphereRenderer {
    override val id = AURORA_ATMOSPHERE_ID
    override val label = "Aurora Glow"

    @Composable
    override fun Overlay(modifier: Modifier, intensity: Float) {
        val scheme = MaterialTheme.colorScheme
        val reduced = isReducedMotion()
        val phase = if (reduced) 0.25f else {
            val transition = rememberInfiniteTransition(label = "aurora")
            val t by transition.animateFloat(
                0f,
                1f,
                infiniteRepeatable(tween(14_000, easing = LinearEasing), RepeatMode.Restart),
                label = "aurora.phase",
            )
            t
        }
        val safeIntensity = if (intensity.isFinite()) intensity.coerceIn(0f, 1f) else 0f
        Canvas(modifier) {
            val a = (0.18f * safeIntensity).coerceIn(0f, 0.28f)
            val rad = phase * (2f * PI.toFloat())
            val c1 = Offset(size.width * (0.25f + 0.18f * cos(rad)), size.height * 0.08f)
            val c2 = Offset(size.width * (0.78f + 0.14f * sin(rad)), size.height * 0.14f)
            drawCircle(
                Brush.radialGradient(listOf(scheme.primary.copy(alpha = a), Color.Transparent), c1, size.width * 0.65f),
                radius = size.width * 0.65f,
                center = c1,
            )
            drawCircle(
                Brush.radialGradient(listOf(scheme.tertiary.copy(alpha = a * 0.85f), Color.Transparent), c2, size.width * 0.55f),
                radius = size.width * 0.55f,
                center = c2,
            )
        }
    }
}

object StarfieldAtmosphere : AtmosphereRenderer {
    override val id = STARFIELD_ATMOSPHERE_ID
    override val label = "Starfield"

    @Composable
    override fun Overlay(modifier: Modifier, intensity: Float) {
        val color = MaterialTheme.colorScheme.primary
        val reduced = isReducedMotion()
        val phase = if (reduced) 0.5f else {
            val transition = rememberInfiniteTransition(label = "stars")
            val t by transition.animateFloat(
                0f,
                1f,
                infiniteRepeatable(tween(6_000, easing = LinearEasing), RepeatMode.Restart),
                label = "stars.phase",
            )
            t
        }
        // NaN intensity: roundToInt() throws, and alpha copy would be NaN.
        val safeIntensity = if (intensity.isFinite()) intensity.coerceIn(0f, 1f) else 0f
        // Intensity 0 is off: the base alpha below otherwise still drew 18
        // stars at up to 0.14 alpha for a direct Overlay(0f) call.
        if (safeIntensity <= 0f) return
        val count = (18 + (safeIntensity * 24).roundToInt()).coerceIn(10, 42)
        Canvas(modifier) {
            for (i in 0 until count) {
                val fx = ((i * 73 + 19) % 97) / 97f
                val fy = ((i * 41 + 11) % 89) / 89f
                val twinkle = 0.25f + 0.75f * (0.5f + 0.5f * sin((phase * 2f * PI.toFloat()) + i * 1.7f))
                val r = (1.1f + (i % 3) * 0.65f).dp.toPx()
                drawCircle(
                    color = color.copy(alpha = ((0.14f + 0.22f * safeIntensity) * twinkle).coerceIn(0f, 1f)),
                    radius = r,
                    center = Offset(fx * size.width, fy * size.height * 0.65f),
                )
            }
        }
    }
}
