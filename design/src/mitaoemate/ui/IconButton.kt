package mitaoemate.ui

import androidx.compose.foundation.layout.size
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.unit.dp
import mitaoemate.ui.system.IconActionKind

@Composable
fun IconButton(icon: ImageVector, onPress: (() -> Unit)?, label: String, modifier: Modifier = Modifier) =
    // Icon description null: the renderer's semantics already carry [label]; repeating it
    // on the icon made TalkBack announce every icon button twice.
    IconButton(onPress, label, modifier) { Icon(icon, null, Modifier.size(18.dp)) }

@Composable
fun IconButton(onPress: (() -> Unit)?, label: String, modifier: Modifier = Modifier, content: @Composable () -> Unit) =
    AppTheme.design.controls.IconAction(onPress, label, modifier.focusRing().minimumInteractiveComponentSize(), IconActionKind.Outline, content)

@Composable
fun IconAction(
    icon: ImageVector,
    onPress: (() -> Unit)?,
    label: String,
    modifier: Modifier = Modifier,
    kind: IconActionKind = IconActionKind.Plain,
) = AppTheme.design.controls.IconAction(onPress, label, modifier.focusRing().minimumInteractiveComponentSize(), kind) { Icon(icon, null, Modifier.size(18.dp)) }

@Composable
fun IconAction(
    onPress: (() -> Unit)?,
    label: String,
    modifier: Modifier = Modifier,
    kind: IconActionKind = IconActionKind.Plain,
    content: @Composable () -> Unit,
) = AppTheme.design.controls.IconAction(onPress, label, modifier.focusRing().minimumInteractiveComponentSize(), kind, content)
