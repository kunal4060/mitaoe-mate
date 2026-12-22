package mitaoemate.themes.notebook

import androidx.compose.animation.*
import androidx.compose.animation.core.*
import androidx.compose.foundation.*
import androidx.compose.foundation.gestures.*
import androidx.compose.foundation.interaction.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.*
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.*
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.drawscope.*
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.*
import androidx.compose.ui.layout.*
import androidx.compose.ui.platform.*
import androidx.compose.ui.semantics.*
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.*
import com.composables.icons.lucide.ArrowRight
import com.composables.icons.lucide.Check
import com.composables.icons.lucide.Lucide
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import mitaoemate.ui.AppTheme
import mitaoemate.ui.autoMirrored
import mitaoemate.ui.ButtonSize
import mitaoemate.ui.confirmKeys
import mitaoemate.ui.rememberHaptics
import mitaoemate.ui.system.ActionPhase
import mitaoemate.ui.system.ButtonKind
import mitaoemate.ui.system.IconActionKind
import mitaoemate.ui.system.LocalDesign
import mitaoemate.ui.system.isReducedMotion
import kotlin.math.roundToInt

private const val DISABLED_ALPHA = 0.55f // P3 discoverability floor (was 0.42)

/** Animated 0..1 press depth so controls sink into the page while held. */
@Composable
private fun rememberPressDepth(interaction: MutableInteractionSource): State<Float> {
    val pressed by interaction.collectIsPressedAsState()
    val reduced = isReducedMotion()
    return animateFloatAsState(
        targetValue = if (pressed) 1f else 0f,
        // Reduced motion: sink instantly, no slide into the sheet.
        animationSpec = if (reduced) tween(1) else tween(if (pressed) 60 else 160),
        label = "notebook.press",
    )
}

/**
 * Draws the sheet edge peeking out 2dp below-right and slides the control 1.5dp into it while
 * pressed. [depth] is read in the layer and draw phases only, so pressing never recomposes.
 */
private fun Modifier.paperPress(
    shape: Shape,
    edge: Color,
    shadowScale: Float,
    depth: () -> Float,
): Modifier = this
    .drawWithCache {
        val outline = shape.createOutline(size, layoutDirection, this)
        val offset = 2.dp.toPx()
        // The peeking sheet is the control's shadow: honour shadowScale 0 (flat).
        val sheet = edge.copy(alpha = edge.alpha * (if (shadowScale.isFinite()) shadowScale else 1f).coerceIn(0f, 1f))
        onDrawBehind {
            if (sheet.alpha > 0.01f) translate(offset, offset) { drawOutline(outline, sheet) }
        }
    }
    .graphicsLayer {
        val shift = depth() * 1.5.dp.toPx()
        translationX = shift
        translationY = shift
    }

/** Marker swipe across the lower part of a control, scaled by [amount]. */
private fun DrawScope.markerWash(color: Color, amount: Float) {
    if (amount <= 0.01f) return
    val top = size.height * 0.5f
    drawRect(color.copy(alpha = color.alpha * amount), Offset(0f, top), Size(size.width, size.height - top))
}

@Composable
private fun controlShape(): Shape = RoundedCornerShape(LocalDesign.current.shapes.cornerRadius(10.dp))

@Composable
internal fun InkButtonImpl(
    onPress: (() -> Unit)?,
    modifier: Modifier,
    kind: ButtonKind,
    size: ButtonSize,
    prefix: ImageVector?,
    content: @Composable RowScope.() -> Unit,
) {
    val scheme = MaterialTheme.colorScheme
    val design = LocalDesign.current
    val dark = scheme.isDark()
    val ink = design.param(PARAM_INK, DEFAULT_INK)
    val highlight = design.param(PARAM_HIGHLIGHTER, DEFAULT_HIGHLIGHTER)
    val shape = controlShape()
    val enabled = onPress != null
    val interaction = remember { MutableInteractionSource() }
    val depth = rememberPressDepth(interaction)
    val danger = if (dark) scheme.error else MarginRed

    val fill = when (kind) {
        ButtonKind.Primary -> scheme.primary
        ButtonKind.Tonal -> scheme.primaryContainer
        ButtonKind.Outline -> paperColor(scheme, dark)
        ButtonKind.Ghost -> Color.Transparent
        ButtonKind.Danger -> danger
    }
    val contentColor = when (kind) {
        ButtonKind.Primary -> scheme.onPrimary
        ButtonKind.Tonal -> scheme.onPrimaryContainer
        ButtonKind.Outline, ButtonKind.Ghost -> scheme.primary
        ButtonKind.Danger -> if (dark) scheme.onError else Color.White
    }
    val deepen = if (dark) Color.White else Color.Black
    val border = when (kind) {
        ButtonKind.Primary -> lerp(scheme.primary, deepen, 0.3f)
        ButtonKind.Danger -> lerp(danger, deepen, 0.3f)
        ButtonKind.Tonal, ButtonKind.Outline -> inkLine(scheme, dark, ink)
        ButtonKind.Ghost -> Color.Transparent
    }
    val edgeWidth = if (kind == ButtonKind.Ghost) 0.dp else inkWidth(design, 1.2f)
    val sheet = when {
        kind == ButtonKind.Ghost -> Color.Transparent
        dark -> Color.Black.copy(alpha = 0.45f)
        else -> border.copy(alpha = 0.32f)
    }
    val wash = highlighterColor(dark).copy(alpha = (if (dark) 0.22f else 0.4f) * highlight)
    val washes = kind == ButtonKind.Ghost || kind == ButtonKind.Outline || kind == ButtonKind.Tonal

    Box(
        modifier = modifier
            .defaultMinSize(minHeight = size.min)
            .alpha(if (enabled) 1f else DISABLED_ALPHA)
            .paperPress(shape, sheet, design.config.shadowScale) { depth.value }
            .clip(shape)
            .background(fill, shape)
            .drawBehind { if (washes) markerWash(wash, depth.value) }
            .then(if (edgeWidth > 0.dp) Modifier.border(edgeWidth, border, shape) else Modifier)
            .clickable(
                interactionSource = interaction,
                indication = LocalIndication.current,
                enabled = enabled,
                role = Role.Button,
                onClick = { onPress?.invoke() },
            )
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
internal fun InkActionButtonImpl(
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
    val dark = scheme.isDark()
    val highlight = design.param(PARAM_HIGHLIGHTER, DEFAULT_HIGHLIGHTER)
    val shape = controlShape()
    val reduced = isReducedMotion()
    val interaction = remember { MutableInteractionSource() }
    val depth = rememberPressDepth(interaction)
    val enabled = phase == ActionPhase.Idle && onPress != null
    val label = when (phase) {
        ActionPhase.Idle -> idleLabel
        ActionPhase.Busy -> busyLabel
        ActionPhase.Done -> doneLabel
    }
    val fill by animateColorAsState(
        targetValue = when (phase) {
            ActionPhase.Idle -> scheme.primary
            ActionPhase.Busy -> lerp(scheme.primary, scheme.surface, 0.18f)
            ActionPhase.Done -> tones.success.base
        },
        // Reduced motion: snap, as the slide's colour spec already does.
        animationSpec = if (reduced) tween(1) else spring(),
        label = "notebook.action.fill",
    )
    val contentColor by animateColorAsState(
        targetValue = if (phase == ActionPhase.Done) (if (dark) scheme.surface else Color.White) else scheme.onPrimary,
        animationSpec = if (reduced) tween(1) else spring(),
        label = "notebook.action.content",
    )
    val border = lerp(fill, if (dark) Color.White else Color.Black, 0.3f)
    val sheet = if (dark) Color.Black.copy(alpha = 0.45f) else border.copy(alpha = 0.32f)
    val wash = highlighterColor(dark).copy(alpha = (if (dark) 0.3f else 0.45f) * highlight)

    Box(
        modifier = modifier
            .defaultMinSize(minHeight = size.min)
            .alpha(if (phase == ActionPhase.Idle && onPress == null) DISABLED_ALPHA else 1f)
            .paperPress(shape, sheet, design.config.shadowScale) { depth.value }
            .clip(shape)
            .background(fill, shape)
            .drawBehind {
                if (phase == ActionPhase.Done) {
                    // A confident highlighter underline once ERP has confirmed the action.
                    val h = 3.dp.toPx()
                    drawRect(
                        wash,
                        Offset(this.size.width * 0.18f, this.size.height - h * 2.2f),
                        Size(this.size.width * 0.64f, h),
                    )
                }
            }
            .then(inkWidth(design, 1.2f).let { w -> if (w > 0.dp) Modifier.border(w, border, shape) else Modifier })
            .clickable(
                interactionSource = interaction,
                indication = LocalIndication.current,
                enabled = enabled,
                role = Role.Button,
                onClick = { onPress?.invoke() },
            )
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
                    Text(label, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
        }
    }
}

@Composable
internal fun InkIconActionImpl(
    onPress: (() -> Unit)?,
    label: String,
    modifier: Modifier,
    kind: IconActionKind,
    content: @Composable () -> Unit,
) {
    val scheme = MaterialTheme.colorScheme
    val design = LocalDesign.current
    val dark = scheme.isDark()
    val ink = design.param(PARAM_INK, DEFAULT_INK)
    val highlight = design.param(PARAM_HIGHLIGHTER, DEFAULT_HIGHLIGHTER)
    val shape = RoundedCornerShape(design.shapes.cornerRadius(12.dp))
    val enabled = onPress != null
    val interaction = remember { MutableInteractionSource() }
    val depth = rememberPressDepth(interaction)

    val fill = when (kind) {
        IconActionKind.Plain -> Color.Transparent
        IconActionKind.Tonal -> scheme.primaryContainer
        IconActionKind.Outline -> paperColor(scheme, dark)
        IconActionKind.Filled -> scheme.primary
    }
    val tint = when (kind) {
        IconActionKind.Plain -> scheme.onSurfaceVariant
        IconActionKind.Tonal -> scheme.onPrimaryContainer
        IconActionKind.Outline -> scheme.primary
        IconActionKind.Filled -> scheme.onPrimary
    }
    val border = when (kind) {
        IconActionKind.Plain -> Color.Transparent
        IconActionKind.Filled -> lerp(scheme.primary, if (dark) Color.White else Color.Black, 0.3f)
        else -> inkLine(scheme, dark, ink)
    }
    val edgeWidth = if (kind == IconActionKind.Plain) 0.dp else inkWidth(design, 1.1f)
    val sheet = when {
        kind == IconActionKind.Plain -> Color.Transparent
        dark -> Color.Black.copy(alpha = 0.42f)
        else -> border.copy(alpha = 0.3f)
    }
    val wash = highlighterColor(dark).copy(alpha = (if (dark) 0.26f else 0.45f) * highlight)

    Box(
        modifier = modifier
            .size(48.dp) // 48dp touch target (DESIGN-REVIEW P1 #10, as in Expressive)
            .alpha(if (enabled) 1f else DISABLED_ALPHA)
            .paperPress(shape, sheet, design.config.shadowScale) { depth.value }
            .clip(shape)
            .background(fill, shape)
            .drawBehind {
                if (kind != IconActionKind.Filled) {
                    val p = depth.value
                    if (p > 0.01f) drawCircle(wash.copy(alpha = wash.alpha * p), size.minDimension * 0.42f)
                }
            }
            .then(if (edgeWidth > 0.dp) Modifier.border(edgeWidth, border, shape) else Modifier)
            .clickable(
                interactionSource = interaction,
                indication = LocalIndication.current,
                enabled = enabled,
                role = Role.Button,
                onClick = { onPress?.invoke() },
            )
            .semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) {
        CompositionLocalProvider(LocalContentColor provides tint) { content() }
    }
}

@Composable
internal fun InkChoiceChipImpl(
    selected: Boolean,
    onClick: () -> Unit,
    label: String,
    modifier: Modifier,
    icon: ImageVector?,
    enabled: Boolean,
) {
    val scheme = MaterialTheme.colorScheme
    val design = LocalDesign.current
    val dark = scheme.isDark()
    val ink = design.param(PARAM_INK, DEFAULT_INK)
    val highlight = design.param(PARAM_HIGHLIGHTER, DEFAULT_HIGHLIGHTER)
    val shape = RoundedCornerShape(design.shapes.cornerRadius(6.dp))
    val reduced = isReducedMotion()
    val interaction = remember { MutableInteractionSource() }
    val depth = rememberPressDepth(interaction)
    val paper = paperColor(scheme, dark)
    val washed = lerp(paper, highlighterColor(dark), (if (dark) 0.24f else 0.4f) * (0.4f + 0.6f * highlight))

    val colorSpec = if (reduced) tween<Color>(1) else spring<Color>()
    val bg by animateColorAsState(if (selected) washed else paper, colorSpec, label = "notebook.chip.bg")
    val fg by animateColorAsState(if (selected) scheme.onSurface else scheme.onSurfaceVariant, colorSpec, label = "notebook.chip.fg")
    val border by animateColorAsState(
        targetValue = if (selected) scheme.primary else inkLine(scheme, dark, ink * 0.5f).copy(alpha = 0.7f),
        animationSpec = colorSpec,
        label = "notebook.chip.border",
    )
    val edgeWidth = inkWidth(design, if (selected) 1.4f else 0.9f)
    val sheet = if (selected) (if (dark) Color.Black.copy(alpha = 0.4f) else scheme.primary.copy(alpha = 0.22f)) else Color.Transparent

    Box(
        modifier = modifier
            .defaultMinSize(minHeight = 36.dp)
            .alpha(if (enabled) 1f else DISABLED_ALPHA)
            .paperPress(shape, sheet, design.config.shadowScale) { depth.value }
            .clip(shape)
            .background(bg, shape)
            .then(if (edgeWidth > 0.dp) Modifier.border(edgeWidth, border, shape) else Modifier)
            .clickable(
                interactionSource = interaction,
                indication = LocalIndication.current,
                enabled = enabled,
                role = Role.Checkbox,
                onClick = onClick,
            )
            .semantics { this.selected = selected; toggleableState = if (selected) ToggleableState.On else ToggleableState.Off }
            .padding(horizontal = 12.dp, vertical = 7.dp),
        contentAlignment = Alignment.Center,
    ) {
        CompositionLocalProvider(LocalContentColor provides fg) {
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                when {
                    icon != null -> Icon(icon, null, Modifier.size(16.dp), tint = if (selected) scheme.primary else fg)
                    selected -> Icon(Lucide.Check, null, Modifier.size(14.dp), tint = scheme.primary)
                }
                Text(label, style = MaterialTheme.typography.labelLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

@Composable
internal fun InkSwitchImpl(
    checked: Boolean,
    onCheckedChange: ((Boolean) -> Unit)?,
    modifier: Modifier,
    enabled: Boolean,
) {
    val scheme = MaterialTheme.colorScheme
    val design = LocalDesign.current
    val dark = scheme.isDark()
    val ink = design.param(PARAM_INK, DEFAULT_INK)
    val highlight = design.param(PARAM_HIGHLIGHTER, DEFAULT_HIGHLIGHTER)
    val trackShape = RoundedCornerShape(design.shapes.cornerRadius(10.dp))
    val thumbShape = RoundedCornerShape(design.shapes.cornerRadius(6.dp))
    val reduced = isReducedMotion()
    val position by animateFloatAsState(
        targetValue = if (checked) 1f else 0f,
        // Reduced motion: snap instead of springing (sibling packs do the same).
        animationSpec = if (reduced) tween(1) else spring(dampingRatio = 0.82f, stiffness = 620f),
        label = "notebook.switch.pos",
    )
    val track by animateColorAsState(
        if (checked) scheme.primary else paperColor(scheme, dark),
        if (reduced) tween(1) else spring(),
        label = "notebook.switch.track",
    )
    val inkEdge = inkLine(scheme, dark, ink)
    val trackEdge = if (checked) lerp(scheme.primary, if (dark) Color.White else Color.Black, 0.3f) else inkEdge
    val wash = highlighterColor(dark).copy(alpha = (if (dark) 0.3f else 0.5f) * highlight)
    val density = LocalDensity.current
    val trackW = 52.dp
    val thumb = 22.dp
    val pad = 4.dp
    val travelPx = with(density) { (trackW - thumb - pad * 2).toPx() }
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl

    val haptics = rememberHaptics()
    val toggle = if (onCheckedChange != null) {
        Modifier.toggleable(value = checked, enabled = enabled, role = Role.Switch) { next ->
            haptics.toggle(next)
            onCheckedChange(next)
        }
    } else {
        // Read-only switch: still announce role + state to TalkBack (was a
        // bare Modifier, so the control and its state were invisible to it).
        Modifier.semantics {
            role = Role.Switch
            toggleableState = if (checked) ToggleableState.On else ToggleableState.Off
            if (!enabled) disabled()
        }
    }

    // 48dp minimum touch target around the 30dp track (M3 Switch gets this
    // from minimumInteractiveComponentSize internally; a custom track must
    // add it, as the Liquid Glass switch does).
    Box(
        modifier = modifier
            .minimumInteractiveComponentSize()
            // Clip the toggleable ripple/focus indication to a rounded rect instead
            // of flashing as a sharp rectangle around the rounded track.
            .clip(trackShape)
            .alpha(if (enabled) 1f else DISABLED_ALPHA)
            .then(toggle),
        contentAlignment = Alignment.Center,
    ) {
      Box(
        modifier = Modifier
            .width(trackW)
            .height(30.dp)
            .clip(trackShape)
            .background(track, trackShape)
            .drawBehind {
                // Ruled line through the empty slot, like the track was drawn on the page.
                if (position.coerceIn(0f, 1f) < 0.99f) {
                    val y = size.height / 2f
                    val ruleAlpha = (if (dark) 0.18f else 0.45f) * (1f - position.coerceIn(0f, 1f))
                    drawLine(ruleColor(dark).copy(alpha = ruleAlpha), Offset(10.dp.toPx(), y), Offset(size.width - 10.dp.toPx(), y), 1.dp.toPx())
                }
            }
            .border(inkWidth(design, 1.2f), trackEdge, trackShape)
            .padding(pad),
        contentAlignment = Alignment.CenterStart,
      ) {
        Box(
            modifier = Modifier
                .offset { IntOffset(((if (rtl) -1f else 1f) * position.coerceIn(0f, 1f) * travelPx).roundToInt(), 0) }
                .size(thumb)
                .clip(thumbShape)
                .background(if (dark) ChalkCream else PaperWhite, thumbShape)
                .drawBehind { if (checked) markerWash(wash, 1f) }
                .border(1.2.dp, if (checked) trackEdge else inkEdge, thumbShape),
            contentAlignment = Alignment.Center,
        ) {
            if (checked) Icon(Lucide.Check, null, Modifier.size(13.dp), tint = if (dark) Chalkboard else InkNavy)
        }
      }
    }
}

/** Fraction of [value] in [lo]..[hi] in Double: a finite Float range wider than
 *  Float.MAX_VALUE (e.g. -3e38..3e38) overflows the span to infinity in Float and
 *  the fraction/value degenerate to NaN, which coerceIn passes through. */
internal fun notebookSliderFraction(value: Float, lo: Float, hi: Float): Float {
    if (!value.isFinite()) return 0f
    val span = hi.toDouble() - lo.toDouble()
    if (span <= 0.0) return 0f
    return ((value.toDouble() - lo.toDouble()) / span).coerceIn(0.0, 1.0).toFloat()
}

internal fun notebookSliderValue(norm: Float, lo: Float, hi: Float): Float {
    val n = if (norm.isFinite()) norm.coerceIn(0f, 1f).toDouble() else 0.0
    return (lo.toDouble() + n * (hi.toDouble() - lo.toDouble()))
        .coerceIn(lo.toDouble(), hi.toDouble()).toFloat()
}

@Composable
internal fun RulerSliderImpl(
    value: Float,
    onValueChange: (Float) -> Unit,
    modifier: Modifier,
    valueRange: ClosedFloatingPointRange<Float>,
    enabled: Boolean,
    onValueChangeFinished: (() -> Unit)?,
) {
    val scheme = MaterialTheme.colorScheme
    val design = LocalDesign.current
    val dark = scheme.isDark()
    val ink = design.param(PARAM_INK, DEFAULT_INK)
    val highlight = design.param(PARAM_HIGHLIGHTER, DEFAULT_HIGHLIGHTER)
    // Non-finite value/range must not reach semantics or onValueChange as NaN/∞
    // (coerceIn passes NaN through); mirror the sibling packs' slider guard.
    // Bounds are sorted too: a reversed range (10..0) collapsed to a constant
    // at its start instead of spanning 0..10 as in the Liquid Glass slider.
    val rangeStart = minOf(valueRange.start, valueRange.endInclusive).takeIf { it.isFinite() } ?: 0f
    val safeEnd = maxOf(
        maxOf(valueRange.start, valueRange.endInclusive).takeIf { it.isFinite() } ?: 1f,
        rangeStart,
    )
    val clamped = if (value.isFinite()) value.coerceIn(rangeStart, safeEnd) else rangeStart
    val fraction = notebookSliderFraction(clamped, rangeStart, safeEnd)

    val latestOnChange by rememberUpdatedState(onValueChange)
    val latestOnFinished by rememberUpdatedState(onValueChangeFinished)
    val latestRange by rememberUpdatedState(valueRange)
    val thumbRadiusPx = with(LocalDensity.current) { 10.dp.toPx() }
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
    val interaction = remember { MutableInteractionSource() }
    val focused by interaction.collectIsFocusedAsState()
    var widthPx by remember { mutableFloatStateOf(1f) }

    fun valueForX(x: Float): Float {
        val usable = (widthPx - thumbRadiusPx * 2f).coerceAtLeast(1f)
        val rawF = ((x - thumbRadiusPx) / usable).coerceIn(0f, 1f)
        val f = if (rtl) 1f - rawF else rawF
        val lo = minOf(latestRange.start, latestRange.endInclusive).takeIf { it.isFinite() } ?: 0f
        val hi = maxOf(
            maxOf(latestRange.start, latestRange.endInclusive).takeIf { it.isFinite() } ?: 1f,
            lo,
        )
        return notebookSliderValue(f, lo, hi)
    }

    val inkColor = inkLine(scheme, dark, ink)
    val marker = highlighterColor(dark).copy(alpha = (if (dark) 0.42f else 0.6f) * (0.35f + 0.65f * highlight))
    val active = scheme.primary
    val paper = if (dark) ChalkCream else PaperWhite

    Box(
        modifier = modifier
            .fillMaxWidth()
            .height(48.dp)
            .alpha(if (enabled) 1f else DISABLED_ALPHA)
            .onSizeChanged { widthPx = it.width.toFloat().coerceAtLeast(1f) }
            .semantics {
                progressBarRangeInfo = ProgressBarRangeInfo(clamped, rangeStart..safeEnd)
                if (!enabled) disabled()
                if (enabled) {
                    setProgress { target ->
                        // A NaN target is not a request to jump to the range start.
                        if (!target.isFinite()) return@setProgress false
                        latestOnChange(target.coerceIn(rangeStart, safeEnd))
                        latestOnFinished?.invoke()
                        true
                    }
                }
            }
            // Keyboard/D-pad: Left/Right step 5% of the range, following the thumb's
            // physical direction (mirrored in RTL) and consumed so focus cannot escape
            // sideways; Up/Down stay free for focus traversal.
            .onPreviewKeyEvent { event ->
                if (!enabled || event.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
                // Step in fraction space: a Float span step overflows to infinity
                // on a wider-than-Float.MAX_VALUE range and jumps to the bound.
                val step = 0.05f
                val delta = when (event.key) {
                    Key.DirectionRight -> if (rtl) -step else step
                    Key.DirectionLeft -> if (rtl) step else -step
                    else -> return@onPreviewKeyEvent false
                }
                val target = notebookSliderValue(fraction + delta, rangeStart, safeEnd)
                if (target != clamped) {
                    latestOnChange(target)
                    latestOnFinished?.invoke()
                }
                true
            }
            .focusable(enabled = enabled, interactionSource = interaction)
            .then(
                if (focused && enabled) {
                    Modifier.border(2.dp, active, RoundedCornerShape(design.shapes.cornerRadius(10.dp)))
                } else {
                    Modifier
                },
            )
            // rtl/thumbRadiusPx are keys: valueForX mirrors x in RTL and insets by the
            // thumb radius, so a direction or density change must restart the gesture
            // detectors instead of keeping the stale capture.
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
    ) {
        Canvas(Modifier.fillMaxSize().graphicsLayer { scaleX = if (rtl) -1f else 1f }) {
            val cy = size.height / 2f
            val startX = thumbRadiusPx
            val endX = (size.width - thumbRadiusPx).coerceAtLeast(startX)
            val thumbX = startX + (endX - startX) * fraction
            val hair = 1.2.dp.toPx()

            // Ruler: a thin ink line with ticks every tenth, longer at the ends and middle.
            drawLine(inkColor.copy(alpha = 0.7f), Offset(startX, cy), Offset(endX, cy), hair, StrokeCap.Round)
            for (i in 0..10) {
                val x = startX + (endX - startX) * i / 10f
                val tall = if (i % 5 == 0) 5.dp.toPx() else 2.6.dp.toPx()
                drawLine(inkColor.copy(alpha = 0.55f), Offset(x, cy - tall), Offset(x, cy), hair * 0.8f, StrokeCap.Round)
            }
            if (thumbX > startX) {
                // Translucent marker swipe over the chosen part of the ruler, then the inked stroke.
                drawLine(marker, Offset(startX, cy + 1.dp.toPx()), Offset(thumbX, cy + 1.dp.toPx()), 9.dp.toPx(), StrokeCap.Butt)
                drawLine(active, Offset(startX, cy), Offset(thumbX, cy), 2.4.dp.toPx(), StrokeCap.Round)
            }
            drawCircle(Color.Black.copy(alpha = if (dark) 0.35f else 0.12f), thumbRadiusPx * 0.95f, Offset(thumbX + 1.5.dp.toPx(), cy + 1.5.dp.toPx()))
            drawCircle(paper, thumbRadiusPx * 0.95f, Offset(thumbX, cy))
            drawCircle(active, thumbRadiusPx * 0.95f, Offset(thumbX, cy), style = Stroke(width = 2.dp.toPx()))
            drawCircle(active, thumbRadiusPx * 0.3f, Offset(thumbX, cy))
        }
    }
}

@Composable
internal fun InkSlideToConfirmImpl(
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
    val dark = scheme.isDark()
    val ink = design.param(PARAM_INK, DEFAULT_INK)
    val highlight = design.param(PARAM_HIGHLIGHTER, DEFAULT_HIGHLIGHTER)
    val shape = RoundedCornerShape(design.shapes.cornerRadius(12.dp))
    val thumbShape = RoundedCornerShape(design.shapes.cornerRadius(9.dp))
    val latestOnConfirm by rememberUpdatedState(onConfirm)
    val latestConfirmed by rememberUpdatedState(confirmed)
    val reduced = isReducedMotion()
    val latestReduced by rememberUpdatedState(reduced)
    val haptics = rememberHaptics()
    val density = LocalDensity.current
    val scope = rememberCoroutineScope()
    val progress = remember { Animatable(if (confirmed) 1f else 0f) }
    var dragging by remember { mutableStateOf(false) }
    var focused by remember { mutableStateOf(false) }
    var dragProgress by remember { mutableFloatStateOf(0f) }
    // One confirm per arming: until the parent flips `confirmed` (or the reset
    // below re-arms after a rejection), a second slide or TalkBack double-tap
    // must not fire onConfirm again (same latch as Expressive's slide).
    var fired by remember { mutableStateOf(false) }
    var travelPx by remember { mutableFloatStateOf(1f) }
    // Thumb sits at CenterStart (right in RTL); offset/drag are physical, so both flip sign in RTL.
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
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
        settle(if (confirmed) 1f else 0f, 0.85f, 700f)
    }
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
    val track by animateColorAsState(
        if (confirmed) tones.success.subtle else paperColor(scheme, dark), colorSpec, label = "notebook.slide.track",
    )
    val thumbFill by animateColorAsState(if (confirmed) tones.success.base else scheme.primary, colorSpec, label = "notebook.slide.thumb")
    val edge = inkLine(scheme, dark, ink)
    val marker = highlighterColor(dark).copy(alpha = (if (dark) 0.26f else 0.42f) * (0.35f + 0.65f * highlight))
    val rule = ruleColor(dark).copy(alpha = if (dark) 0.12f else 0.35f)

    Box(
        modifier = modifier
            .fillMaxWidth()
            .height(56.dp) // 48dp thumb + 4dp pad each side (was 52dp track / 44dp thumb)
            .alpha(if (enabled || confirmed) 1f else DISABLED_ALPHA)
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
            .clip(shape)
            .background(track, shape)
            .drawBehind {
                val y = size.height - 12.dp.toPx()
                val ruleStart = if (rtl) size.width - (thumbPx + padPx * 3f) else thumbPx + padPx * 3f
                val ruleEnd = if (rtl) 16.dp.toPx() else size.width - 16.dp.toPx()
                drawLine(rule, Offset(ruleStart, y), Offset(ruleEnd, y), 1.dp.toPx())
                val p = progress.value.coerceIn(0f, 1f)
                if (p > 0.01f && !confirmed) {
                    val trail = (padPx + thumbPx * 0.5f + p * travelPx).coerceAtMost(size.width)
                    drawRect(marker, Offset(if (rtl) size.width - trail else 0f, size.height * 0.3f), Size(trail, size.height * 0.4f))
                }
            }
            .border(
                if (focused && enabled && !confirmed) 2.dp else inkWidth(design, 1.2f),
                if (focused && enabled && !confirmed) scheme.primary else edge,
                shape,
            )
            .onSizeChanged { travelPx = (it.width - thumbPx - padPx * 2f).coerceAtLeast(1f) },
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
                .offset { IntOffset(((if (rtl) -1f else 1f) * progress.value.coerceIn(0f, 1f) * travelPx).roundToInt(), 0) }
                .size(48.dp)
                .clip(thumbShape)
                .background(thumbFill, thumbShape)
                .border(1.4.dp, lerp(thumbFill, if (dark) Color.White else Color.Black, 0.3f), thumbShape)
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
                                    // not stay parked at the end under an unconfirmed label.
                                    delay(400)
                                    if (!latestConfirmed && !dragging) {
                                        settle(0f, 0.78f, 620f)
                                        fired = false
                                    }
                                } else {
                                    settle(0f, 0.78f, 620f)
                                    // Re-drag below threshold after firing re-arms, else the
                                    // latch sticks if the delayed reset was skipped mid-drag.
                                    if (!latestConfirmed) fired = false
                                }
                            }
                        },
                        onDragCancel = {
                            dragging = false
                            // Cancel also fires when enabled/confirmed flips mid-drag;
                            // resetting then would fight the confirmed settle to 1.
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
                tint = if (confirmed) scheme.surface else scheme.onPrimary,
            )
        }
    }
}

/**
 * Highlighter progress: a hand-inked capsule filled by a translucent marker swipe with a slanted
 * chisel end and a second overlapping pass, a threshold rule, and a crisp ink tick at [marker].
 */
@Composable
internal fun HighlighterTrackImpl(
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
    val dark = scheme.isDark()
    val ink = design.param(PARAM_INK, DEFAULT_INK)
    val highlight = design.param(PARAM_HIGHLIGHTER, DEFAULT_HIGHLIGHTER)
    val cornerScale = if (design.config.cornerScale.isFinite()) design.config.cornerScale.coerceIn(0f, 1f) else 1f
    // NaN progress/threshold/marker would draw at NaN coordinates (coerceIn passes
    // NaN through); a non-finite/negative height would size the canvas negatively.
    val clamped = if (progress.isFinite()) progress.coerceIn(0f, 1f) else 0f
    val safeThreshold = threshold?.takeIf { it.isFinite() }
    val safeMarker = marker?.takeIf { it.isFinite() }
    // Cap like the glass track: a huge finite height sized a huge canvas.
    val safeHeight = if (height.value.isFinite()) height.coerceIn(0.dp, 24.dp) else 8.dp
    val extra = if (safeThreshold != null || safeMarker != null) 8.dp else 0.dp
    val paperTrack = lerp(trackColor, paperColor(scheme, dark), if (dark) 0.25f else 0.45f)
    val inkColor = inkLine(scheme, dark, ink)
    val strokeDp = inkWidth(design, 1f)
    val overlap = 0.22f + 0.3f * highlight
    val fillPath = remember { Path() }
    val trackClip = remember { Path() }
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl

    // Mirrored in RTL so fill, threshold and marker run from the start edge.
    Canvas(modifier.fillMaxWidth().height(safeHeight + extra).graphicsLayer { scaleX = if (rtl) -1f else 1f }) {
        if (size.width <= 0f || size.height <= 0f) return@Canvas
        val h = safeHeight.toPx()
        val top = (size.height - h) / 2f
        val r = (h / 2f) * cornerScale
        val radius = CornerRadius(r, r)
        drawRoundRect(paperTrack, Offset(0f, top), Size(size.width, h), radius)

        if (clamped > 0f) {
            val fillW = (size.width * clamped).coerceIn(h.coerceAtMost(size.width), size.width)
            val slant = (h * 0.7f).coerceAtMost(fillW)
            trackClip.reset()
            trackClip.addRoundRect(RoundRect(0f, top, size.width, top + h, radius))
            fillPath.reset()
            fillPath.moveTo(0f, top)
            fillPath.lineTo(fillW, top)
            fillPath.lineTo(fillW - slant, top + h)
            fillPath.lineTo(0f, top + h)
            fillPath.close()
            clipPath(trackClip) {
                drawPath(fillPath, color.copy(alpha = color.alpha * 0.88f))
                // Second marker pass along the lower half, where strokes overlap and deepen.
                if (highlight > 0.04f) {
                    translate(left = -slant * 0.35f, top = h * 0.38f) {
                        drawPath(
                            fillPath,
                            lerp(color, if (dark) Color.White else Color.Black, 0.18f)
                                .copy(alpha = overlap * color.alpha),
                        )
                    }
                }
            }
        }

        if (strokeDp > 0.dp) {
            val s = strokeDp.toPx()
            val half = s / 2f
            drawRoundRect(
                color = inkColor.copy(alpha = 0.8f),
                topLeft = Offset(half, top + half),
                size = Size((size.width - s).coerceAtLeast(0f), (h - s).coerceAtLeast(0f)),
                cornerRadius = CornerRadius((r - half).coerceAtLeast(0f), (r - half).coerceAtLeast(0f)),
                style = Stroke(width = s),
            )
        }

        safeThreshold?.let { t ->
            val x = (size.width * t.coerceIn(0f, 1f)).coerceIn(2.dp.toPx(), (size.width - 2.dp.toPx()).coerceAtLeast(2.dp.toPx()))
            val cap = 1.5.dp.toPx()
            drawLine(haloColor, Offset(x, cap), Offset(x, size.height - cap), 7.dp.toPx(), StrokeCap.Round)
            drawLine(marginColor(dark), Offset(x, cap), Offset(x, size.height - cap), 2.4.dp.toPx(), StrokeCap.Round)
        }

        safeMarker?.let { m ->
            val edge = (h / 2f).coerceAtMost(size.width / 2f)
            val x = (size.width * m.coerceIn(0f, 1f)).coerceIn(edge, (size.width - edge).coerceAtLeast(edge))
            drawLine(haloColor, Offset(x, 0f), Offset(x, size.height), 6.dp.toPx(), StrokeCap.Round)
            drawLine(scheme.onSurface, Offset(x, 0.5.dp.toPx()), Offset(x, size.height - 0.5.dp.toPx()), 2.2.dp.toPx(), StrokeCap.Square)
        }
    }
}

/** Index-tab strip behind `ConnectedChoice` (its pill aligns AbsoluteTopLeft; offsets are physical). */
@Composable
internal fun IndexTabChromeImpl(
    modifier: Modifier,
    content: @Composable BoxScope.() -> Unit,
) {
    val scheme = MaterialTheme.colorScheme
    val design = LocalDesign.current
    val dark = scheme.isDark()
    val ink = design.param(PARAM_INK, DEFAULT_INK)
    val lines = design.param(PARAM_LINES, DEFAULT_LINES)
    val shape = RoundedCornerShape(design.shapes.cornerRadius(12.dp))
    val edgeWidth = inkWidth(design, 1.1f)
    val rule = ruleColor(dark).copy(alpha = (if (dark) 0.1f else 0.32f) * lines)

    Box(
        modifier = modifier
            .clip(shape)
            .background(paperColor(scheme, dark), shape)
            .drawBehind {
                val y = size.height - 3.dp.toPx()
                drawLine(rule, Offset(8.dp.toPx(), y), Offset(size.width - 8.dp.toPx(), y), 1.dp.toPx())
            }
            .then(if (edgeWidth > 0.dp) Modifier.border(edgeWidth, inkLine(scheme, dark, ink).copy(alpha = 0.8f), shape) else Modifier),
        contentAlignment = Alignment.TopStart,
        content = content,
    )
}

/** Selected index tab: the caller's fill, an ink edge and a warm marker underline under the label. */
@Composable
internal fun IndexTabPillImpl(
    modifier: Modifier,
    fill: Color,
    borderColor: Color?,
) {
    val scheme = MaterialTheme.colorScheme
    val design = LocalDesign.current
    val dark = scheme.isDark()
    val ink = design.param(PARAM_INK, DEFAULT_INK)
    val highlight = design.param(PARAM_HIGHLIGHTER, DEFAULT_HIGHLIGHTER)
    val shape = RoundedCornerShape(design.shapes.cornerRadius(10.dp))
    val edge = borderColor ?: lerp(fill, if (fill.luminance() > 0.4f) Color.Black else Color.White, 0.35f)
    val edgeWidth = inkWidth(design, 1.2f).coerceAtLeast(if (borderColor != null) 0.8.dp else 0.dp)
    val wash = highlighterColor(dark).copy(alpha = (if (dark) 0.45f else 0.7f) * highlight)

    Box(
        modifier = modifier
            .clip(shape)
            .background(fill, shape)
            .drawBehind {
                if (highlight > 0.04f) {
                    val h = (size.height * 0.16f).coerceAtLeast(3.dp.toPx())
                    val inset = size.width * 0.2f
                    drawRect(wash, Offset(inset, size.height - h * 1.6f), Size(size.width - inset * 2f, h))
                }
            }
            .then(if (edgeWidth > 0.dp) Modifier.border(edgeWidth, edge.copy(alpha = 0.55f + 0.4f * ink), shape) else Modifier),
    )
}

/**
 * Icon with a soft slanted highlighter dab behind it. Inactive tints (onSurfaceVariant) stay clean
 * so only the emphasised icon, e.g. the active tab, gets marked.
 */
@Composable
internal fun HighlightedIconImpl(
    icon: ImageVector,
    contentDescription: String?,
    modifier: Modifier,
    tint: Color,
) {
    val scheme = MaterialTheme.colorScheme
    val dark = scheme.isDark()
    val highlight = LocalDesign.current.param(PARAM_HIGHLIGHTER, DEFAULT_HIGHLIGHTER)
    val dab = highlighterColor(dark).copy(alpha = (if (dark) 0.26f else 0.42f) * highlight)
    val marks = highlight > 0.04f && tint.alpha > 0.5f && tint != scheme.onSurfaceVariant
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
    Icon(
        icon,
        contentDescription,
        modifier.drawBehind {
            if (!marks || size.minDimension <= 0f) return@drawBehind
            val band = size.height * 0.42f
            rotate(if (rtl) 12f else -12f) {
                drawRoundRect(
                    color = dab,
                    topLeft = Offset(-size.width * 0.08f, size.height * 0.5f),
                    size = Size(size.width * 1.16f, band),
                    cornerRadius = CornerRadius(band * 0.35f, band * 0.35f),
                )
            }
        },
        tint = tint,
    )
}
