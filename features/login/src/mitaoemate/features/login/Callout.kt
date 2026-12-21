package mitaoemate.features.login

import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.vector.ImageVector
import mitaoemate.ui.Tone

@Composable
internal fun Callout(icon: ImageVector, tone: Tone, text: String, extra: (@Composable () -> Unit)? = null) =
    mitaoemate.ui.Callout(icon, tone, text, extra = extra)
