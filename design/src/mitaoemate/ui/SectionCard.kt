package mitaoemate.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import mitaoemate.ui.system.SurfaceRole

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun SectionCard(
    modifier: Modifier = Modifier,
    title: String? = null,
    subtitle: String? = null,
    action: (@Composable () -> Unit)? = null,
    onClick: (() -> Unit)? = null,
    shape: Shape = AppTheme.shapes.large,
    content: @Composable ColumnScope.() -> Unit,
) {
    val design = AppTheme.design
    val pad = design.dp(Space.lg)
    val resolvedShape = design.surface.containerShape(SurfaceRole.Card, shape)
    design.surface.Container(
        role = SurfaceRole.Card,
        modifier = modifier,
        shape = resolvedShape,
        fill = AppTheme.colors.card,
        borderColor = null,
        onClick = onClick,
        padding = PaddingValues(pad),
    ) {
        // Blank title/subtitle is absent, not an empty heading row / blank line.
        val headingText = title?.takeIf { it.isNotBlank() }
        val sub = subtitle?.takeIf { it.isNotBlank() }
        Column {
            if (headingText != null || action != null) {
                Row(
                    Modifier.padding(bottom = if (sub == null) Space.md else 2.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    // No title, no Text: an empty one is a blank TalkBack stop
                    // next to the action it was only spacing for.
                    if (headingText != null) {
                        Text(
                            headingText,
                            // Heading for TalkBack navigation, as ListGroup titles have;
                            // not on a clickable card, where it would merge into the button.
                            Modifier.weight(1f).then(if (onClick == null) Modifier.semantics { heading() } else Modifier),
                            style = MaterialTheme.typography.titleMediumEmphasized,
                        )
                    } else {
                        Spacer(Modifier.weight(1f))
                    }
                    action?.invoke()
                }
            }
            sub?.let {
                Text(
                    it,
                    Modifier.padding(bottom = Space.md),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            content()
        }
    }
}
