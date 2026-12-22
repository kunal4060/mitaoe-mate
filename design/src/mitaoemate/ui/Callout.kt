package mitaoemate.ui

import androidx.compose.foundation.layout.*
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.unit.dp
import mitaoemate.ui.system.SurfaceRole

/** A quiet tinted note: an icon, an optional [title], [text], and [extra] (links, buttons) below. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun Callout(
    icon: ImageVector,
    tone: Tone,
    text: String,
    modifier: Modifier = Modifier,
    title: String? = null,
    extra: (@Composable () -> Unit)? = null,
) {
    // Nothing to say and nothing below: an icon alone in a tinted box.
    if (title.isNullOrBlank() && text.isBlank() && extra == null) return
    val design = AppTheme.design
    design.surface.Container(
        role = SurfaceRole.Tile,
        modifier = modifier.fillMaxWidth(),
        shape = design.shapes.large,
        fill = tone.subtle,
        borderColor = null,
        onClick = null,
        padding = PaddingValues(Space.md),
    ) {
        Column {
            // An extra-only callout (blank title and text) still drew the
            // icon row: a stray glyph above the links/buttons.
            val hasText = !title.isNullOrBlank() || text.isNotBlank()
            if (hasText) {
                Row(horizontalArrangement = Arrangement.spacedBy(Space.sm)) {
                    Icon(icon, null, Modifier.padding(top = 1.dp).size(18.dp), tint = tone.base)
                    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        // Blank title/text rendered empty lines (plus their spacing).
                        title?.takeIf { it.isNotBlank() }?.let { Text(it, style = MaterialTheme.typography.titleSmallEmphasized, color = tone.onSubtle) }
                        if (text.isNotBlank()) Text(text, style = MaterialTheme.typography.bodySmall, color = tone.onSubtle)
                    }
                }
            }
            // Only with an extra under text: the spacer alone added dead
            // space under every plain callout (all current callers pass
            // no extra), and above an extra-only callout's content.
            extra?.let {
                if (hasText) Spacer(Modifier.height(Space.xs))
                it()
            }
        }
    }
}
