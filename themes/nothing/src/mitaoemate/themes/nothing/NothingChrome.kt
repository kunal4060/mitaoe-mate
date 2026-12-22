package mitaoemate.themes.nothing

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.*
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.PathMeasure
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.addOutline
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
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
import mitaoemate.ui.sliderKeys
import mitaoemate.ui.rememberHaptics
import mitaoemate.ui.system.ActionPhase
import mitaoemate.ui.system.ButtonKind
import mitaoemate.ui.system.IconActionKind
import mitaoemate.ui.system.LocalDesign
import mitaoemate.ui.system.ResolvedDesign
import mitaoemate.ui.system.isReducedMotion
import kotlin.math.abs
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.roundToInt

internal const val PARAM_DOTS = "nothing.dots"
internal const val PARAM_RED = "nothing.red"
internal const val PARAM_GLYPH = "nothing.glyph"
internal const val DEFAULT_DOTS = 0.70f
internal const val DEFAULT_RED = 0.85f
internal const val DEFAULT_GLYPH = 0.50f

/** Nothing's signature LED red: the only chromatic accent the pack draws on its own. */
internal val NothingRed = Color(0xFFD71921)

/** Nav icons already sit above the dock LED, so the dock turns the per-icon micro-dot off. */
internal val LocalNothingIconLed = staticCompositionLocalOf { true }

internal class NothingTuning(val dots: Float, val red: Float, val glyph: Float)

internal fun ResolvedDesign.nothingTuning() = NothingTuning(
    dots = param(PARAM_DOTS, DEFAULT_DOTS),
    red = param(PARAM_RED, DEFAULT_RED),
    glyph = param(PARAM_GLYPH, DEFAULT_GLYPH),
)

internal fun ColorScheme.isNothingDark(): Boolean = surface.luminance() < 0.5f

/** Black or white ink for marks drawn on [fill]; see-through fills take the scheme's surface ink. */
@Composable
@ReadOnlyComposable
internal fun inkOn(fill: Color): Color = when {
    fill.alpha < 0.5f -> MaterialTheme.colorScheme.onSurface
    fill.luminance() > 0.45f -> Color.Black
    else -> Color.White
}

/** Round-capped zero-length dashes spaced evenly over [path], so the outline never shows a seam. */
private fun perforation(path: Path, dotPx: Float, gapPx: Float): Stroke {
    val length = PathMeasure().apply { setPath(path, true) }.length
    val pitch = dotPx + gapPx
    // NaN length/pitch makes roundToInt() throw; a zero/negative pitch or an
    // unbounded outline saturates the dash count. Fall back to a plain stroke.
    if (!length.isFinite() || length <= 0f || !dotPx.isFinite() || dotPx <= 0f ||
        !pitch.isFinite() || pitch <= 0f
    ) {
        return Stroke(width = if (dotPx.isFinite() && dotPx > 0f) dotPx else 1f, cap = StrokeCap.Round)
    }
    val count = (length / pitch).roundToInt().coerceIn(1, 10_000)
    val interval = if (length > 0f) length / count else pitch
    return Stroke(
        width = dotPx,
        cap = StrokeCap.Round,
        pathEffect = PathEffect.dashPathEffect(floatArrayOf(0.01f, (interval - 0.01f).coerceAtLeast(0.01f)), 0f),
    )
}

/** Perforated dot outline inset by half a dot so the whole dot stays inside the clip. */
internal fun Modifier.perforatedOutline(
    shape: Shape,
    color: Color,
    dot: Dp = 1.6.dp,
    gap: Dp = 3.4.dp,
): Modifier = if (!color.alpha.isFinite() || color.alpha <= 0.01f) {
    this
} else {
    drawWithCache {
        val dotPx = dot.toPx()
        val inner = Size((size.width - dotPx).coerceAtLeast(0f), (size.height - dotPx).coerceAtLeast(0f))
        val path = Path().apply { addOutline(shape.createOutline(inner, layoutDirection, this@drawWithCache)) }
        path.translate(Offset(dotPx / 2f, dotPx / 2f))
        val style = perforation(path, dotPx, gap.toPx())
        onDrawBehind { drawPath(path, color, style = style) }
    }
}

internal fun DrawScope.drawDottedCircle(center: Offset, radius: Float, color: Color, dotPx: Float, gapPx: Float) {
    val path = Path().apply { addOval(androidx.compose.ui.geometry.Rect(center, radius)) }
    drawPath(path, color, style = perforation(path, dotPx, gapPx))
}

private fun DrawScope.drawPerforatedPill(topLeft: Offset, pill: Size, color: Color, dotPx: Float, gapPx: Float) {
    if (color.alpha <= 0.01f) return
    val r = pill.height / 2f
    val path = Path().apply {
        addRoundRect(RoundRect(topLeft.x, topLeft.y, topLeft.x + pill.width, topLeft.y + pill.height, CornerRadius(r, r)))
    }
    drawPath(path, color, style = perforation(path, dotPx, gapPx))
}

/** The red status LED: a crisp core plus a soft halo whose reach follows the Glyph pulse knob. */
internal fun DrawScope.drawLed(center: Offset, radius: Float, strength: Float, glow: Float = DEFAULT_GLYPH) {
    // coerceIn passes NaN through: it would reach the alpha and radius below.
    val s = if (strength.isFinite()) strength.coerceIn(0f, 1f) else 0f
    if (s <= 0.01f || !radius.isFinite() || radius <= 0f ||
        !center.x.isFinite() || !center.y.isFinite()
    ) return
    val g = if (glow.isFinite()) glow.coerceIn(0f, 1f) else 0f
    drawCircle(NothingRed.copy(alpha = (0.08f + 0.16f * g) * s), radius * (1.9f + g * 1.2f), center)
    drawCircle(NothingRed.copy(alpha = 0.45f + 0.55f * s), radius, center)
}

@Composable
internal fun pressScale(
    interaction: MutableInteractionSource,
    enabled: Boolean,
    pressedScale: Float = 0.96f,
): State<Float> {
    val pressed by interaction.collectIsPressedAsState()
    return animateFloatAsState(
        targetValue = if (enabled && pressed) pressedScale else 1f,
        animationSpec = LocalDesign.current.motion.fastSpatialSpec(),
        label = "nothing.press",
    )
}

internal fun Modifier.dockShadow(color: Color): Modifier =
    shadow(elevation = 12.dp, shape = CircleShape, clip = false, ambientColor = color, spotColor = color)

@Composable
private fun nothingLabelStyle() = MaterialTheme.typography.labelLarge.copy(
    fontWeight = FontWeight.SemiBold,
    letterSpacing = 0.6.sp,
)

/** Monochrome icon with a red micro-dot on emphasised (primary / on-primary tinted) icons. */
@Composable
internal fun NothingThemedIcon(icon: ImageVector, contentDescription: String?, modifier: Modifier, tint: Color) {
    val scheme = MaterialTheme.colorScheme
    val red = LocalDesign.current.param(PARAM_RED, DEFAULT_RED)
    val active = LocalNothingIconLed.current && red > 0.01f && (tint == scheme.primary || tint == scheme.onPrimary)
    val led = if (active) {
        Modifier.drawWithContent {
            drawContent()
            val r = size.minDimension * 0.08f
            // Top-end corner: in RTL the end side is the left.
            val ledX = if (layoutDirection == LayoutDirection.Rtl) r * 0.6f else size.width - r * 0.6f
            drawLed(Offset(ledX, r * 0.6f), r, red, 0f)
        }
    } else {
        Modifier
    }
    Icon(icon, contentDescription, modifier.then(led), tint = tint)
}

private fun buttonColors(kind: ButtonKind, scheme: ColorScheme, pressed: Boolean): Pair<Color, Color> = when (kind) {
    ButtonKind.Primary -> scheme.primary to scheme.onPrimary
    ButtonKind.Tonal -> scheme.surfaceContainerHighest to scheme.onSurface
    ButtonKind.Outline, ButtonKind.Ghost -> (if (pressed) scheme.surfaceContainerHigh else Color.Transparent) to scheme.onSurface
    ButtonKind.Danger -> NothingRed to Color.White
}

@Composable
internal fun NothingButtonImpl(
    onPress: (() -> Unit)?,
    modifier: Modifier,
    kind: ButtonKind,
    size: ButtonSize,
    prefix: ImageVector?,
    content: @Composable RowScope.() -> Unit,
) {
    val scheme = MaterialTheme.colorScheme
    val tuning = LocalDesign.current.nothingTuning()
    val enabled = onPress != null
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val scale = pressScale(interaction, enabled)
    val (base, fg) = buttonColors(kind, scheme, enabled && pressed)
    val fill = if (enabled && pressed && base.alpha > 0.5f) lerp(base, fg, 0.10f) else base
    val outline = if (kind == ButtonKind.Outline) scheme.onSurface.copy(alpha = 0.30f + 0.50f * tuning.dots) else Color.Transparent

    Row(
        modifier = modifier
            .defaultMinSize(minHeight = size.min)
            .graphicsLayer {
                scaleX = scale.value
                scaleY = scale.value
                alpha = if (enabled) 1f else 0.55f
            }
            .clip(CircleShape)
            .background(fill, CircleShape)
            .perforatedOutline(CircleShape, outline)
            .clickable(
                interactionSource = interaction,
                indication = null,
                enabled = enabled,
                role = Role.Button,
                onClick = { onPress?.invoke() },
            )
            .padding(size.padding),
        horizontalArrangement = Arrangement.spacedBy(size.gap, Alignment.CenterHorizontally),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        CompositionLocalProvider(LocalContentColor provides fg, LocalTextStyle provides nothingLabelStyle()) {
            prefix?.let { Icon(it, null, Modifier.size(18.dp)) }
            content()
        }
    }
}

@Composable
internal fun NothingActionButtonImpl(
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
    val dark = scheme.isNothingDark()
    val enabled = phase == ActionPhase.Idle && onPress != null
    val interaction = remember { MutableInteractionSource() }
    val scale = pressScale(interaction, enabled)
    val fill by animateColorAsState(
        targetValue = when (phase) {
            ActionPhase.Idle -> scheme.primary
            ActionPhase.Busy -> scheme.primaryContainer
            ActionPhase.Done -> tones.success.base
        },
        label = "nothing.action.fill",
    )
    val fg = when (phase) {
        ActionPhase.Idle -> scheme.onPrimary
        ActionPhase.Busy -> scheme.onPrimaryContainer
        ActionPhase.Done -> if (dark) Color.Black else Color.White
    }
    val label = when (phase) {
        ActionPhase.Idle -> idleLabel
        ActionPhase.Busy -> busyLabel
        ActionPhase.Done -> doneLabel
    }

    Row(
        modifier = modifier
            .defaultMinSize(minHeight = size.min)
            .graphicsLayer {
                scaleX = scale.value
                scaleY = scale.value
                alpha = if (phase == ActionPhase.Idle && onPress == null) 0.4f else 1f
            }
            .clip(CircleShape)
            .background(fill, CircleShape)
            .clickable(
                interactionSource = interaction,
                indication = null,
                enabled = enabled,
                role = Role.Button,
                onClick = { onPress?.invoke() },
            )
            .padding(size.padding),
        horizontalArrangement = Arrangement.spacedBy(size.gap, Alignment.CenterHorizontally),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        CompositionLocalProvider(LocalContentColor provides fg, LocalTextStyle provides nothingLabelStyle()) {
            when (phase) {
                ActionPhase.Busy -> DotMatrixLoader(fg, Modifier.size(width = 22.dp, height = 8.dp))
                ActionPhase.Done -> Icon(Lucide.Check, null, Modifier.size(18.dp))
                ActionPhase.Idle -> icon?.let { Icon(it, null, Modifier.size(18.dp)) }
            }
            Text(label, maxLines = 1)
        }
    }
}

/** Three LEDs lighting in turn; the lit one picks up the red accent. Static under reduced motion. */
@Composable
private fun DotMatrixLoader(color: Color, modifier: Modifier) {
    val red = LocalDesign.current.param(PARAM_RED, DEFAULT_RED)
    val phase: State<Float> = if (isReducedMotion()) {
        remember { mutableFloatStateOf(1f) }
    } else {
        rememberInfiniteTransition(label = "nothing.loader").animateFloat(
            initialValue = 0f,
            targetValue = 3f,
            animationSpec = infiniteRepeatable(tween(900, easing = LinearEasing), RepeatMode.Restart),
            label = "nothing.loader.phase",
        )
    }
    val lit = lerp(color, NothingRed, red)
    Canvas(modifier) {
        val count = 3
        val r = minOf(size.height / 2f, size.width / (count * 3f))
        val step = (size.width - r * 2f) / (count - 1)
        val active = floor(phase.value).toInt().coerceIn(0, count - 1)
        for (i in 0 until count) {
            val c = if (i == active) lit else color.copy(alpha = 0.28f)
            drawCircle(c, r, Offset(r + step * i, size.height / 2f))
        }
    }
}

@Composable
internal fun NothingIconActionImpl(
    onPress: (() -> Unit)?,
    label: String,
    modifier: Modifier,
    kind: IconActionKind,
    content: @Composable () -> Unit,
) {
    val scheme = MaterialTheme.colorScheme
    val tuning = LocalDesign.current.nothingTuning()
    val enabled = onPress != null
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val scale = pressScale(interaction, enabled, pressedScale = 0.92f)
    val pressFill = if (enabled && pressed) scheme.surfaceContainerHigh else Color.Transparent
    val (fill, fg) = when (kind) {
        IconActionKind.Plain, IconActionKind.Outline -> pressFill to scheme.onSurface
        IconActionKind.Tonal -> scheme.surfaceContainerHighest to scheme.onSurface
        IconActionKind.Filled -> scheme.primary to scheme.onPrimary
    }
    val outline = if (kind == IconActionKind.Outline) scheme.onSurface.copy(alpha = 0.30f + 0.50f * tuning.dots) else Color.Transparent

    Box(
        modifier = modifier
            .size(48.dp) // 48dp touch target (DESIGN-REVIEW P1 #10, as in Expressive)
            .semantics { contentDescription = label }
            .graphicsLayer {
                scaleX = scale.value
                scaleY = scale.value
                alpha = if (enabled) 1f else 0.55f
            }
            .clip(CircleShape)
            .background(fill, CircleShape)
            .perforatedOutline(CircleShape, outline, dot = 1.5.dp, gap = 2.6.dp)
            .clickable(
                interactionSource = interaction,
                indication = null,
                enabled = enabled,
                role = Role.Button,
                onClick = { onPress?.invoke() },
            ),
        contentAlignment = Alignment.Center,
    ) {
        CompositionLocalProvider(LocalContentColor provides fg) { content() }
    }
}

@Composable
internal fun NothingChoiceChipImpl(
    selected: Boolean,
    onClick: () -> Unit,
    label: String,
    modifier: Modifier,
    icon: ImageVector?,
    enabled: Boolean,
) {
    val scheme = MaterialTheme.colorScheme
    val tuning = LocalDesign.current.nothingTuning()
    val interaction = remember { MutableInteractionSource() }
    val scale = pressScale(interaction, enabled)
    val fill by animateColorAsState(if (selected) scheme.primary else Color.Transparent, label = "nothing.chip.fill")
    val fg = if (selected) scheme.onPrimary else scheme.onSurface
    val outline = if (selected) Color.Transparent else scheme.onSurface.copy(alpha = 0.22f + 0.45f * tuning.dots)
    val showLed = selected && tuning.red > 0.01f

    Row(
        modifier = modifier
            .defaultMinSize(minHeight = 36.dp)
            .graphicsLayer {
                scaleX = scale.value
                scaleY = scale.value
                alpha = if (enabled) 1f else 0.55f
            }
            .clip(CircleShape)
            .background(fill, CircleShape)
            .perforatedOutline(CircleShape, outline, dot = 1.4.dp, gap = 2.8.dp)
            .then(
                // The LED lives in the end padding so selecting a chip never changes its width.
                if (showLed) {
                    Modifier.drawWithContent {
                        drawContent()
                        // End padding is on the left in RTL; a physical right
                        // offset would sit in the start padding instead.
                        val ledX = if (layoutDirection == LayoutDirection.Rtl) 7.dp.toPx() else size.width - 7.dp.toPx()
                        drawLed(Offset(ledX, size.height / 2f), 1.8.dp.toPx(), tuning.red, 0.2f)
                    }
                } else {
                    Modifier
                },
            )
            .selectable(
                selected = selected,
                interactionSource = interaction,
                indication = null,
                enabled = enabled,
                role = Role.Checkbox,
                onClick = onClick,
            )
            .semantics { toggleableState = if (selected) ToggleableState.On else ToggleableState.Off }
            .padding(horizontal = 14.dp, vertical = 7.dp),
        horizontalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterHorizontally),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        icon?.let { Icon(it, null, Modifier.size(16.dp), tint = fg) }
        Text(
            label,
            style = MaterialTheme.typography.labelMedium.copy(
                fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                letterSpacing = 0.4.sp,
            ),
            color = fg,
            maxLines = 1,
        )
    }
}

@Composable
internal fun NothingSwitchImpl(
    checked: Boolean,
    onCheckedChange: ((Boolean) -> Unit)?,
    modifier: Modifier,
    enabled: Boolean,
) {
    val scheme = MaterialTheme.colorScheme
    val design = LocalDesign.current
    val tuning = design.nothingTuning()
    val reduced = isReducedMotion()
    val thumb by animateFloatAsState(
        targetValue = if (checked) 1f else 0f,
        animationSpec = if (reduced) tween(1) else design.motion.fastSpatialSpec(),
        label = "nothing.switch.thumb",
    )
    // Fluid/gentle motion springs overshoot past 0..1: unclamped, the knob
    // leaves the track, its radius grows past the pad and the outline alpha
    // goes negative.
    val thumbClamped = thumb.coerceIn(0f, 1f)
    val trackFill by animateColorAsState(
        if (checked) scheme.primary else scheme.surfaceContainerHigh,
        label = "nothing.switch.track",
    )
    val thumbFill by animateColorAsState(
        if (checked) scheme.onPrimary else scheme.onSurfaceVariant,
        label = "nothing.switch.knob",
    )
    val outline = scheme.onSurface.copy(alpha = (0.22f + 0.45f * tuning.dots) * (1f - thumbClamped))
    // A brief LED flare when the switch turns on, sized by the Glyph pulse knob.
    val flare = remember { Animatable(0f) }
    var last by remember { mutableStateOf(checked) }
    LaunchedEffect(checked) {
        if (checked && !last && !reduced && tuning.glyph > 0.01f) {
            flare.snapTo(1f)
            flare.animateTo(0f, tween(520, easing = FastOutSlowInEasing))
        } else if (!checked) {
            // Turning off mid-flare cancels animateTo; without this the flare
            // froze part-way and the next on-crossing drew an oversized LED.
            flare.snapTo(0f)
        }
        last = checked
    }
    val toggle = if (onCheckedChange != null) {
        Modifier.toggleable(value = checked, enabled = enabled, role = Role.Switch, onValueChange = onCheckedChange)
    } else {
        // Read-only switch: still announce role + state to TalkBack.
        Modifier.semantics {
            role = Role.Switch
            toggleableState = if (checked) ToggleableState.On else ToggleableState.Off
            if (!enabled) disabled()
        }
    }
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl

    // 48dp minimum touch target around the 30dp track (M3 Switch gets this from
    // minimumInteractiveComponentSize internally; a custom track must add it).
    Box(
        modifier
            .minimumInteractiveComponentSize()
            .graphicsLayer { alpha = if (enabled) 1f else 0.55f }
            .then(toggle),
        contentAlignment = Alignment.Center,
    ) {
        Canvas(Modifier.size(width = 52.dp, height = 30.dp)) {
            val h = size.height
            drawRoundRect(trackFill, cornerRadius = CornerRadius(h / 2f, h / 2f))
            val dot = 1.4.dp.toPx()
            drawPerforatedPill(Offset(dot / 2f, dot / 2f), Size(size.width - dot, h - dot), outline, dot, 2.6.dp.toPx())
            val pad = 4.dp.toPx()
            val onR = h / 2f - pad
            val radius = lerp(onR * 0.62f, onR, thumbClamped)
            val cx = lerp(pad + onR, size.width - pad - onR, if (rtl) 1f - thumbClamped else thumbClamped)
            val c = Offset(cx, h / 2f)
            drawCircle(thumbFill, radius, c)
            if (thumbClamped > 0.5f) {
                val ledR = 2.4.dp.toPx() * (1f + 0.6f * flare.value * tuning.glyph)
                drawLed(c, ledR, tuning.red * ((thumbClamped - 0.5f) * 2f), tuning.glyph * 0.6f)
            }
        }
    }
}

private fun lerp(start: Float, stop: Float, fraction: Float): Float = start + (stop - start) * fraction

/** Finite, sorted slider bounds: a reversed/NaN/∞ range must not reach geometry or semantics. */
private fun ClosedFloatingPointRange<Float>.safeBounds(): Pair<Float, Float> {
    val lo = minOf(start, endInclusive).takeIf { it.isFinite() } ?: 0f
    val hi = maxOf(start, endInclusive).takeIf { it.isFinite() } ?: 1f
    return lo to maxOf(hi, lo)
}

@Composable
internal fun NothingSliderImpl(
    value: Float,
    onValueChange: (Float) -> Unit,
    modifier: Modifier,
    valueRange: ClosedFloatingPointRange<Float>,
    enabled: Boolean,
    onValueChangeFinished: (() -> Unit)?,
) {
    val scheme = MaterialTheme.colorScheme
    val tuning = LocalDesign.current.nothingTuning()
    val (lo, hi) = valueRange.safeBounds()
    // Double span: a finite Float range wider than Float.MAX_VALUE (e.g.
    // -3e38..3e38) overflows hi - lo to infinity, pinning the fraction to 0
    // and handing NaN (0 * infinity) to onValueChange, as in the sibling packs.
    val span = hi.toDouble() - lo.toDouble()
    // NaN value would survive coerceIn and reach the canvas as NaN geometry.
    val fraction = if (value.isFinite() && span > 0.0) {
        ((value.toDouble() - lo.toDouble()) / span).coerceIn(0.0, 1.0).toFloat()
    } else {
        0f
    }
    fun valueAt(norm: Float, rangeLo: Float, rangeHi: Float): Float {
        val n = if (norm.isFinite()) norm.coerceIn(0f, 1f).toDouble() else 0.0
        return (rangeLo.toDouble() + n * (rangeHi.toDouble() - rangeLo.toDouble()))
            .coerceIn(rangeLo.toDouble(), rangeHi.toDouble()).toFloat()
    }
    val latestOnValueChange by rememberUpdatedState(onValueChange)
    val latestOnFinished by rememberUpdatedState(onValueChangeFinished)
    val latestRange by rememberUpdatedState(valueRange)
    var widthPx by remember { mutableFloatStateOf(1f) }
    val thumbPx = with(LocalDensity.current) { 22.dp.toPx() }
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl

    fun dispatchAtX(x: Float) {
        val usable = (widthPx - thumbPx).coerceAtLeast(1f)
        val rawNorm = ((x - thumbPx / 2f) / usable).coerceIn(0f, 1f)
        val norm = if (rtl) 1f - rawNorm else rawNorm
        if (!x.isFinite()) return
        val (rangeLo, rangeHi) = latestRange.safeBounds()
        latestOnValueChange(valueAt(norm, rangeLo, rangeHi))
    }

    val lit = scheme.primary
    val hole = scheme.onSurfaceVariant.copy(alpha = 0.35f)
    val core = lerp(scheme.onPrimary, NothingRed, tuning.red)
    val clampedValue = if (value.isFinite()) value.coerceIn(lo, hi) else lo

    Canvas(
        modifier
            .fillMaxWidth()
            .height(48.dp)
            .graphicsLayer { alpha = if (enabled) 1f else 0.55f }
            .semantics {
                progressBarRangeInfo = ProgressBarRangeInfo(clampedValue, lo..hi)
                if (enabled) {
                    setProgress { target ->
                        // coerceIn passes NaN through to the caller otherwise.
                        if (!target.isFinite()) return@setProgress false
                        latestOnValueChange(target.coerceIn(lo, hi))
                        latestOnFinished?.invoke()
                        true
                    }
                } else {
                    disabled()
                }
            }
            .onSizeChanged { widthPx = it.width.toFloat().coerceAtLeast(1f) }
            .sliderKeys(enabled, rtl) { delta ->
                val target = valueAt(fraction + delta, lo, hi)
                if (target != clampedValue) {
                    latestOnValueChange(target)
                    latestOnFinished?.invoke()
                }
            }
            .pointerInput(enabled, rtl) {
                if (!enabled) return@pointerInput
                detectTapGestures { offset ->
                    dispatchAtX(offset.x)
                    latestOnFinished?.invoke()
                }
            }
            .pointerInput(enabled, rtl) {
                if (!enabled) return@pointerInput
                detectHorizontalDragGestures(
                    onDragStart = { offset -> dispatchAtX(offset.x) },
                    onDragEnd = { latestOnFinished?.invoke() },
                    onDragCancel = { latestOnFinished?.invoke() },
                ) { change, _ ->
                    change.consume()
                    dispatchAtX(change.position.x)
                }
            }
            // Innermost layer: drawing mirrors, pointer/semantics above stay physical.
            .graphicsLayer { scaleX = if (rtl) -1f else 1f },
    ) {
        val cy = size.height / 2f
        val padX = thumbPx / 2f
        val railW = (size.width - padX * 2f).coerceAtLeast(1f)
        val count = (railW / 8.dp.toPx()).toInt().coerceIn(6, 48) + 1
        val step = railW / (count - 1)
        val thumbX = padX + railW * fraction
        for (i in 0 until count) {
            val x = padX + step * i
            if (x <= thumbX) {
                drawCircle(lit, 1.9.dp.toPx(), Offset(x, cy))
            } else {
                drawCircle(hole, 1.4.dp.toPx(), Offset(x, cy))
            }
        }
        val center = Offset(thumbX, cy)
        drawCircle(lit, thumbPx / 2f, center)
        drawCircle(core, 2.6.dp.toPx(), center)
    }
}

@Composable
internal fun NothingSlideToConfirmImpl(
    label: String,
    confirmedLabel: String,
    confirmed: Boolean,
    onConfirm: () -> Unit,
    modifier: Modifier,
    enabled: Boolean,
) {
    val scheme = MaterialTheme.colorScheme
    val tones = AppTheme.tones
    val dark = scheme.isNothingDark()
    val design = LocalDesign.current
    val tuning = design.nothingTuning()
    val reduced = isReducedMotion()
    val haptics = rememberHaptics()
    val density = LocalDensity.current
    val scope = rememberCoroutineScope()
    val latestOnConfirm by rememberUpdatedState(onConfirm)
    val latestConfirmed by rememberUpdatedState(confirmed)
    val progress = remember { Animatable(if (confirmed) 1f else 0f) }
    // Thumb sits at CenterStart (right in RTL); offset/drag are physical, so both flip sign in RTL.
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
    var dragging by remember { mutableStateOf(false) }
    var dragProgress by remember { mutableFloatStateOf(0f) }
    // One confirm per arming: until the parent flips `confirmed` (or the reset
    // below re-arms after a rejection), a second slide or TalkBack double-tap
    // must not fire onConfirm again (same latch as Expressive's slide).
    var fired by remember { mutableStateOf(false) }
    // Generation of the latest fire: a reset scheduled by an earlier fire
    // must not settle/re-arm a newer fire that happened during its delay
    // (re-drag below threshold re-arms, so a second slide can fire inside
    // the first reset's 400ms window and would lose its grace period).
    var fireGeneration by remember { mutableIntStateOf(0) }
    var travelPx by remember { mutableFloatStateOf(1f) }
    val thumbSize = 46.dp
    val pad = 5.dp
    val thumbPx = with(density) { thumbSize.toPx() }
    val padPx = with(density) { pad.toPx() }
    val latestReduced by rememberUpdatedState(reduced)
    // pointerInput below is keyed only on enabled/confirmed/rtl, so a motion
    // change in Theme Studio would otherwise leave settle on the old spec.
    val latestDesign by rememberUpdatedState(design)
    // Reduced motion: settle instantly instead of springing across the track.
    suspend fun settle(target: Float, fast: Boolean) {
        if (latestReduced) {
            progress.snapTo(target)
        } else {
            progress.animateTo(
                target,
                if (fast) latestDesign.motion.fastSpatialSpec() else latestDesign.motion.defaultSpatialSpec(),
            )
        }
    }
    fun fire(): Boolean {
        if (fired) return false
        fired = true
        fireGeneration++
        latestOnConfirm()
        return true
    }
    // Controlled component: if the parent never flips `confirmed` (rejected /
    // async failure), the thumb must not stay parked at the end under an
    // unconfirmed label. Give a synchronous flip a beat to land first.
    suspend fun resetIfUnconfirmed() {
        val generation = fireGeneration
        delay(400)
        if (generation == fireGeneration && !latestConfirmed && !dragging) {
            settle(0f, fast = false)
            fired = false
        }
    }

    LaunchedEffect(confirmed) {
        // Confirming mid-drag restarts pointerInput without onDragCancel;
        // clear the drag or snapTo launches keep fighting the settle.
        if (confirmed) dragging = false
        // Parent reset (confirmed true -> false) re-arms; initial false is a no-op.
        if (!confirmed) fired = false
        if (!dragging) settle(if (confirmed) 1f else 0f, fast = true)
    }
    LaunchedEffect(enabled) {
        // Disabling mid-drag likewise strands the thumb mid-track.
        if (!enabled && dragging) {
            dragging = false
            settle(if (latestConfirmed) 1f else 0f, fast = false)
        }
    }

    val wave: State<Float> = if (reduced || confirmed || !enabled) {
        remember { mutableFloatStateOf(-1f) }
    } else {
        rememberInfiniteTransition(label = "nothing.slide").animateFloat(
            initialValue = 0f,
            targetValue = 1f,
            animationSpec = infiniteRepeatable(tween(1400, easing = LinearEasing), RepeatMode.Restart),
            label = "nothing.slide.wave",
        )
    }
    val trackFill by animateColorAsState(
        if (confirmed) tones.success.subtle else scheme.surfaceContainerHigh,
        label = "nothing.slide.track",
    )
    val thumbFill by animateColorAsState(
        if (confirmed) tones.success.base else scheme.primary,
        label = "nothing.slide.thumb",
    )
    val outline = scheme.onSurface.copy(alpha = 0.18f + 0.40f * tuning.dots)
    val chevron = scheme.onSurface
    val trail = scheme.primary.copy(alpha = 0.10f)

    Box(
        modifier = modifier
            .fillMaxWidth()
            .height(56.dp)
            .graphicsLayer { alpha = if (enabled) 1f else 0.5f }
            .semantics(mergeDescendants = true) {
                contentDescription = if (confirmed) confirmedLabel else label
                if (!enabled) disabled()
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
            .confirmKeys(enabled, confirmed) { if (fire()) scope.launch { resetIfUnconfirmed() } }
            .clip(CircleShape)
            .background(trackFill, CircleShape)
            .perforatedOutline(CircleShape, outline)
            .drawBehind {
                val p = progress.value.coerceIn(0f, 1f)
                val trailW = padPx + thumbPx + travelPx * p
                if (p > 0.01f) {
                    drawRoundRect(trail, Offset(if (rtl) size.width - trailW else 0f, 0f), Size(trailW, size.height), CornerRadius(size.height / 2f, size.height / 2f))
                }
                drawDotChevrons(wave.value, 1f - p, chevron, tuning.red, rtl)
            }
            .onSizeChanged { travelPx = (it.width - thumbPx - padPx * 2f).coerceAtLeast(1f) },
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = if (confirmed) confirmedLabel else label,
            modifier = Modifier.fillMaxWidth().padding(start = thumbSize + pad * 2, end = 52.dp),
            style = nothingLabelStyle(),
            color = if (confirmed) tones.success.onSubtle else scheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Box(
            modifier = Modifier
                .align(Alignment.CenterStart)
                .padding(pad)
                // Clamp spring overshoot: past 1 the thumb slides out of the clipped track.
                .offset { IntOffset(((if (rtl) -1f else 1f) * progress.value.coerceIn(0f, 1f) * travelPx).roundToInt(), 0) }
                .size(thumbSize)
                .clip(CircleShape)
                .background(thumbFill, CircleShape)
                .pointerInput(enabled, confirmed, rtl) {
                    if (!enabled || confirmed) return@pointerInput
                    detectHorizontalDragGestures(
                        onDragStart = { dragging = true; dragProgress = progress.value.coerceIn(0f, 1f) },
                        onDragEnd = {
                            dragging = false
                            val finalProgress = dragProgress
                            scope.launch {
                                if (latestConfirmed) {
                                    settle(1f, fast = true)
                                } else if (finalProgress >= 0.82f) {
                                    // Already latched by an earlier fire: a second
                                    // confirm buzz would promise a confirm that
                                    // fire() below will not deliver.
                                    if (!fired) haptics.confirm()
                                    settle(1f, fast = true)
                                    // Reset even when fire() is false: an earlier
                                    // TalkBack/keyboard fire whose reset was skipped
                                    // because this drag was running would otherwise
                                    // leave the thumb parked at the end, latched,
                                    // under an unconfirmed label.
                                    fire()
                                    resetIfUnconfirmed()
                                } else {
                                    settle(0f, fast = false)
                                    // A re-drag below the threshold after firing re-arms.
                                    if (!latestConfirmed) fired = false
                                }
                            }
                        },
                        onDragCancel = {
                            dragging = false
                            scope.launch {
                                settle(if (latestConfirmed) 1f else 0f, fast = false)
                                if (!latestConfirmed) fired = false
                            }
                        },
                    ) { change, drag ->
                        change.consume()
                        // Accumulate synchronously: queued snapTo launches can run after
                        // onDragEnd, which must decide from the final position, and a stale
                        // snap must not cancel the settle animation.
                        dragProgress = (dragProgress + (if (rtl) -drag else drag) / travelPx).coerceIn(0f, 1f)
                        val target = dragProgress
                        scope.launch { if (dragging) progress.snapTo(target) }
                    }
                },
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                imageVector = if (confirmed) Lucide.Check else Lucide.ArrowRight.autoMirrored(),
                contentDescription = null,
                modifier = Modifier.size(20.dp),
                tint = if (confirmed) (if (dark) Color.Black else Color.White) else scheme.onPrimary,
            )
        }
    }
}

/** Three dot-matrix chevrons near the track end; a light wave runs through them toward the goal. */
private fun DrawScope.drawDotChevrons(wave: Float, visibility: Float, color: Color, red: Float, rtl: Boolean) {
    // NaN visibility/wave would pass the comparisons and reach the alpha.
    if (!visibility.isFinite() || visibility <= 0.02f || !size.width.isFinite()) return
    val safeWave = if (wave.isFinite()) wave else -1f
    val safeRed = if (red.isFinite()) red.coerceIn(0f, 1f) else 0f
    val u = 2.4.dp.toPx()
    val r = 1.1.dp.toPx()
    val sign = if (rtl) -1f else 1f
    val endX = if (rtl) 22.dp.toPx() else size.width - 22.dp.toPx()
    val cy = size.height / 2f
    // Each chevron is five dots: two arms meeting at a tip.
    val shape = floatArrayOf(-1f, -2f, 0f, -1f, 1f, 0f, 0f, 1f, -1f, 2f)
    for (c in 0 until 3) {
        val tipX = endX - sign * (2 - c) * u * 2.6f
        val glow = if (safeWave < 0f) {
            0.55f
        } else {
            val d = abs(safeWave - c / 3f).let { minOf(it, 1f - it) }
            (1f - d * 3f).coerceIn(0f, 1f)
        }
        val alpha = ((0.18f + 0.62f * glow) * visibility).coerceIn(0f, 1f)
        for (k in shape.indices step 2) {
            val tip = k == 4
            val base = if (tip && c == 2) lerp(color, NothingRed, safeRed) else color
            drawCircle(base.copy(alpha = alpha), r, Offset(tipX + sign * shape[k] * u, cy + shape[k + 1] * u))
        }
    }
}

@Composable
internal fun NothingProgressTrackImpl(
    progress: Float,
    color: Color,
    modifier: Modifier,
    height: Dp,
    trackColor: Color,
    haloColor: Color,
    threshold: Float?,
    marker: Float?,
) {
    val tuning = LocalDesign.current.nothingTuning()
    val ink = MaterialTheme.colorScheme.onSurface
    val markerColor = lerp(ink, NothingRed, tuning.red)
    // coerceIn passes NaN through; (NaN * count).roundToInt() below would throw.
    val clamped = if (progress.isFinite()) progress.coerceIn(0f, 1f) else 0f
    // A NaN threshold/marker draws nothing below; it must not reserve the
    // extra tick height either (layout jump for a value that never renders).
    val safeThreshold = threshold?.takeIf { it.isFinite() }
    val safeMarker = marker?.takeIf { it.isFinite() }
    val extra = if (safeThreshold != null || safeMarker != null) 8.dp else 0.dp
    // Dp.coerceIn passes NaN through to the Canvas height.
    val dotDp = if (height.value.isFinite()) height.coerceIn(4.dp, 10.dp) else 8.dp
    // Mirror in RTL like the slider: lit dots grow from the start (right) edge.
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl

    Canvas(
        modifier
            .fillMaxWidth()
            .height(dotDp + extra)
            .graphicsLayer { scaleX = if (rtl) -1f else 1f },
    ) {
        val d = dotDp.toPx()
        // Unbounded width would make the dot count (and loop) effectively endless.
        if (!size.width.isFinite() || size.width < d * 3f) return@Canvas
        val gap = max(d * 0.55f, 2.dp.toPx())
        // Cap the count too: a huge-but-finite width loops just as long as
        // an infinite one (a phone-width track is only a few dozen dots).
        val count = ((size.width + gap) / (d + gap)).toInt().coerceIn(2, 512)
        val step = (size.width - d) / (count - 1)
        val cy = size.height / 2f
        val litCount = when {
            clamped <= 0.001f -> 0
            clamped >= 0.999f -> count
            else -> (clamped * count).roundToInt().coerceIn(1, count)
        }
        for (i in 0 until count) {
            val c = Offset(d / 2f + step * i, cy)
            if (i < litCount) drawCircle(color, d / 2f, c) else drawCircle(trackColor, d / 2f * 0.72f, c)
        }
        safeThreshold?.let { t ->
            val x = d / 2f + (size.width - d) * t.coerceIn(0f, 1f)
            val cap = 1.5.dp.toPx()
            drawLine(haloColor, Offset(x, cap), Offset(x, size.height - cap), 6.dp.toPx(), StrokeCap.Round)
            val tickR = 1.2.dp.toPx()
            for (y in floatArrayOf(cap + tickR, cy, size.height - cap - tickR)) drawCircle(ink, tickR, Offset(x, y))
        }
        safeMarker?.let { m ->
            val index = (m.coerceIn(0f, 1f) * (count - 1)).roundToInt()
            val c = Offset(d / 2f + step * index, cy)
            drawCircle(haloColor, d / 2f + 2.5.dp.toPx(), c)
            drawCircle(markerColor.copy(alpha = 0.18f * (0.5f + tuning.glyph)), d / 2f + 2.dp.toPx(), c)
            drawCircle(markerColor, d / 2f, c)
        }
    }
}

@Composable
internal fun NothingSegmentedChromeImpl(modifier: Modifier, content: @Composable BoxScope.() -> Unit) {
    val scheme = MaterialTheme.colorScheme
    val tuning = LocalDesign.current.nothingTuning()
    val rail = scheme.surfaceContainerHigh
    // TopStart anchors the logical row; ConnectedChoice's pill aligns AbsoluteTopLeft (physical offset).
    Box(
        modifier = modifier
            .clip(CircleShape)
            .background(rail, CircleShape)
            .perforatedOutline(CircleShape, inkOn(rail).copy(alpha = 0.30f * tuning.dots), dot = 1.4.dp, gap = 3.dp)
            .padding(3.dp),
        contentAlignment = Alignment.TopStart,
        content = content,
    )
}

@Composable
internal fun NothingSegmentedPillImpl(modifier: Modifier, fill: Color, borderColor: Color?) {
    val red = LocalDesign.current.param(PARAM_RED, DEFAULT_RED)
    Box(
        modifier
            .clip(CircleShape)
            .background(fill, CircleShape)
            .then(if (borderColor != null) Modifier.border(1.dp, borderColor, CircleShape) else Modifier)
            .drawBehind {
                // Only wide pills get the LED: narrow week-strip days have no free room for it.
                if (red > 0.01f && fill.alpha > 0.5f && size.width >= size.height * 2.2f) {
                    // Start side of the pill: the right in RTL, where the
                    // segment label also starts.
                    val ledX = if (layoutDirection == LayoutDirection.Rtl) {
                        size.width - size.height * 0.42f
                    } else {
                        size.height * 0.42f
                    }
                    drawLed(Offset(ledX, size.height / 2f), 1.8.dp.toPx(), red, 0.2f)
                }
            },
    )
}

internal const val TWO_PI = 6.2831855f
