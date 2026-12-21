package mitaoemate.ui

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.foundation.layout.RowScope
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import mitaoemate.ui.system.ActionPhase
import mitaoemate.ui.system.ButtonKind

enum class ButtonVariant { Primary, Tonal, Outline, Ghost, Danger }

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
    AppTheme.design.controls.Button(onPress, modifier.minimumInteractiveComponentSize(), kind, size, prefix, content)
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
) = AppTheme.design.controls.ActionButton(phase, onPress, modifier.minimumInteractiveComponentSize(), size, idleLabel, busyLabel, doneLabel, icon)

@Composable
fun ChoiceChip(
    selected: Boolean,
    onClick: () -> Unit,
    label: String,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
    enabled: Boolean = true,
) = AppTheme.design.controls.ChoiceChip(selected, onClick, label, modifier.minimumInteractiveComponentSize(), icon, enabled)

@Composable
fun AppSwitch(
    checked: Boolean,
    onCheckedChange: ((Boolean) -> Unit)?,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
) = AppTheme.design.controls.Switch(checked, onCheckedChange, modifier.minimumInteractiveComponentSize(), enabled)

@Composable
fun AppSlider(
    value: Float,
    onValueChange: (Float) -> Unit,
    modifier: Modifier = Modifier,
    valueRange: ClosedFloatingPointRange<Float> = 0f..1f,
    enabled: Boolean = true,
    onValueChangeFinished: (() -> Unit)? = null,
) = AppTheme.design.controls.Slider(value, onValueChange, modifier, valueRange, enabled, onValueChangeFinished)

@Composable
fun SlideToConfirm(
    label: String,
    confirmed: Boolean,
    onConfirm: () -> Unit,
    modifier: Modifier = Modifier,
    confirmedLabel: String = "Confirmed",
    enabled: Boolean = true,
) = AppTheme.design.controls.SlideToConfirm(label, confirmedLabel, confirmed, onConfirm, modifier, enabled)
