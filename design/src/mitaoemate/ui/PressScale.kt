package mitaoemate.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.*

@Composable
fun PressScale(
    onPress: () -> Unit,
    modifier: Modifier = Modifier,
    semanticsLabel: String? = null,
    scale: Float = 0.98f,
    content: @Composable () -> Unit,
) {
    // tappable multiplies its own 0.97 bounce by pressedScale, so divide it back out:
    // [scale] is the total pressed scale callers asked for (0.95 meant 0.95, not 0.92).
    // Role.Button: without it TalkBack announces a clickable with no button role.
    val safeScale = if (scale.isFinite()) scale.coerceIn(0.8f, 1f) else 0.98f
    Box(
        modifier.tappable(onPress, role = Role.Button, haptic = true, pressedScale = safeScale / 0.97f)
            // Blank is no label (Surface guards the same way): an empty
            // contentDescription left TalkBack a nameless button stop.
            .then(semanticsLabel?.takeIf { it.isNotBlank() }?.let { label -> Modifier.semantics { contentDescription = label } } ?: Modifier),
    ) { content() }
}
