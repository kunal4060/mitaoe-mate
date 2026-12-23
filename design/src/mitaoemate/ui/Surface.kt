package mitaoemate.ui

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import mitaoemate.ui.system.SurfaceRole

@Composable
fun Surface(
    modifier: Modifier = Modifier,
    onPress: (() -> Unit)? = null,
    padding: PaddingValues = PaddingValues(Space.lg),
    color: Color? = null,
    borderColor: Color? = null,
    semanticsLabel: String? = null,
    role: SurfaceRole = SurfaceRole.Card,
    // Hero cards (§4.4) pass extraLarge (24dp); null keeps the card default.
    shape: Shape? = null,
    content: @Composable () -> Unit,
) {
    val fill = color ?: AppTheme.colors.card
    // A blank label is no label: it still created an empty contentDescription
    // node TalkBack could land on and announce as nothing.
    val label = semanticsLabel?.takeIf { it.isNotBlank() }
    val design = AppTheme.design
    val box = @Composable { m: Modifier ->
        val resolvedShape = design.surface.containerShape(role, shape ?: design.shapes.large)
        design.surface.Container(
            role = role,
            modifier = m,
            shape = resolvedShape,
            fill = fill,
            borderColor = borderColor,
            onClick = null,
            padding = padding,
        ) { content() }
    }
    if (onPress == null) {
        // PressScale carries the label when pressable; without it the label was dropped.
        box(if (label != null) modifier.semantics { contentDescription = label } else modifier)
    } else PressScale(onPress, modifier, label) { box(Modifier) }
}
