package mitaoemate.ui

import androidx.compose.foundation.border
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.foundation.layout.RowScope
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import mitaoemate.ui.system.ActionPhase
import mitaoemate.ui.system.ButtonKind

enum class ButtonVariant { Primary, Tonal, Outline, Ghost, Danger }

/**
 * Visible keyboard/D-pad focus for every control wrapper. Several theme renderers use
 * `indication = null` with only a pressed state, so without this a keyboard user tabs
 * through invisible focus. `hasFocus` (self or descendant) because the focusable
 * clickable/toggleable lives inside the renderer, below this modifier.
 */
@Composable
fun Modifier.focusRing(shape: Shape = CircleShape): Modifier {
    var focused by remember { mutableStateOf(false) }
    return onFocusChanged { focused = it.hasFocus }
        .then(if (focused) Modifier.border(2.dp, MaterialTheme.colorScheme.primary, shape) else Modifier)
}

enum class ButtonSize(val min: Dp, val padding: PaddingValues, val gap: Dp) {
    // 48dp floor for both sizes (DESIGN-REVIEW P1 #10): Md was 44dp, Sm 40dp. The visual
    // difference between sizes is padding/type, not a sub-48dp touch target.
    Md(48.dp, PaddingValues(horizontal = 20.dp, vertical = 10.dp), 8.dp),
    Sm(48.dp, PaddingValues(horizontal = 16.dp, vertical = 8.dp), 6.dp),
}

@Composable
fun Button(
    onPress: (() -> Unit)?,
    modifier: Modifier = Modifier,
    variant: ButtonVariant = ButtonVariant.Primary,
    size: ButtonSize = ButtonSize.Md,
    prefix: ImageVector? = null,
    content: @Composable RowScope.() -> Unit,
) {
    val kind = when (variant) {
        ButtonVariant.Primary -> ButtonKind.Primary
        ButtonVariant.Tonal -> ButtonKind.Tonal
        ButtonVariant.Outline -> ButtonKind.Outline
        ButtonVariant.Ghost -> ButtonKind.Ghost
        ButtonVariant.Danger -> ButtonKind.Danger
    }
    // minimumInteractiveComponentSize at the wrapper so every theme renderer (all 7)
    // gets the 48dp floor without each pack remembering it.
    AppTheme.design.controls.Button(onPress, modifier.focusRing().minimumInteractiveComponentSize(), kind, size, prefix, content)
}

@Composable
fun ActionButton(
    phase: ActionPhase,
    onPress: (() -> Unit)?,
    idleLabel: String,
    modifier: Modifier = Modifier,
    busyLabel: String = "Working…",
    doneLabel: String = "Done",
    size: ButtonSize = ButtonSize.Md,
    icon: ImageVector? = null,
) = AppTheme.design.controls.ActionButton(phase, onPress, modifier.focusRing().minimumInteractiveComponentSize(), size, idleLabel, busyLabel, doneLabel, icon)

@Composable
fun ChoiceChip(
    selected: Boolean,
    onClick: () -> Unit,
    label: String,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
    enabled: Boolean = true,
) = AppTheme.design.controls.ChoiceChip(selected, onClick, label, modifier.focusRing().minimumInteractiveComponentSize(), icon, enabled)

@Composable
fun AppSwitch(
    checked: Boolean,
    onCheckedChange: ((Boolean) -> Unit)?,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
) = AppTheme.design.controls.Switch(checked, onCheckedChange, modifier.focusRing().minimumInteractiveComponentSize(), enabled)

@Composable
fun AppSlider(
    value: Float,
    onValueChange: (Float) -> Unit,
    modifier: Modifier = Modifier,
    valueRange: ClosedFloatingPointRange<Float> = 0f..1f,
    enabled: Boolean = true,
    onValueChangeFinished: (() -> Unit)? = null,
) {
    // Sanitized at the wrapper, as the 48dp floor is: only the expressive
    // renderer guards a reversed/non-finite range or a NaN/out-of-range
    // value, and the theme renderers handed those straight to their slider
    // maths (coerceIn throws on a reversed range, NaN poisons the thumb).
    // Same usable test as the expressive renderer: a reversed range keeps
    // its bounds (swapped) instead of becoming 0..1 and emitting values the
    // caller never asked for; a degenerate (5..5) or wider-than-Float range
    // divides by a zero/infinite width in slider maths, so it renders
    // disabled on a safe track and swallows changes.
    val rawLo = minOf(valueRange.start, valueRange.endInclusive)
    val rawHi = maxOf(valueRange.start, valueRange.endInclusive)
    val usable = rawLo.isFinite() && rawHi.isFinite() && rawHi > rawLo && (rawHi - rawLo).isFinite()
    val range = if (usable) rawLo..rawHi else 0f..1f
    val safeValue = if (usable && value.isFinite()) value.coerceIn(range.start, range.endInclusive) else range.start
    AppTheme.design.controls.Slider(
        safeValue,
        { next -> if (usable && next.isFinite()) onValueChange(next.coerceIn(range.start, range.endInclusive)) },
        modifier.focusRing().minimumInteractiveComponentSize(),
        range,
        enabled && usable,
        if (usable) onValueChangeFinished else null,
    )
}

@Composable
fun SlideToConfirm(
    label: String,
    confirmed: Boolean,
    onConfirm: () -> Unit,
    modifier: Modifier = Modifier,
    confirmedLabel: String = "Confirmed",
    enabled: Boolean = true,
) = AppTheme.design.controls.SlideToConfirm(label, confirmedLabel, confirmed, onConfirm, modifier.focusRing().minimumInteractiveComponentSize(), enabled)
