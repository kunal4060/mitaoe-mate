package mitaoemate.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import mitaoemate.ui.system.BadgeRole

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun EmptyView(
    icon: ImageVector,
    title: String,
    modifier: Modifier = Modifier,
    message: String? = null,
    action: (@Composable () -> Unit)? = null,
) {
    val scheme = MaterialTheme.colorScheme
    Column(
        modifier.padding(horizontal = Space.xl, vertical = 48.dp).widthIn(max = 420.dp).testTag("empty"),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        ThemeBadge(BadgeRole.Hero, scheme.surfaceContainerHighest, Modifier.size(80.dp), variant = 2) {
            Icon(icon, null, Modifier.size(32.dp), tint = scheme.onSurfaceVariant)
        }
        // No spacer when nothing follows the badge: a bare icon kept a
        // trailing xl gap inflating the empty state's height.
        if (title.isNotBlank() || !message.isNullOrBlank() || action != null) Spacer(Modifier.height(Space.xl))
        // Heading, as ListGroup/SectionCard/AppDialog titles are: an empty
        // screen's title is the landmark TalkBack heading navigation lands on.
        // A blank title is no heading: it left an empty landmark (and its line
        // height) for TalkBack heading navigation to land on.
        if (title.isNotBlank()) Text(title, Modifier.semantics { heading() }, style = MaterialTheme.typography.titleLargeEmphasized, textAlign = TextAlign.Center)
        message?.takeIf { it.isNotBlank() }?.let {
            if (title.isNotBlank()) Spacer(Modifier.height(Space.xs))
            Text(it, style = MaterialTheme.typography.bodyMedium, color = scheme.onSurfaceVariant, textAlign = TextAlign.Center)
        }
        action?.let {
            if (title.isNotBlank() || !message.isNullOrBlank()) Spacer(Modifier.height(Space.lg))
            it()
        }
    }
}
