package mitaoemate.ui

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.ChevronRight
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Sparkles
import androidx.compose.material3.Surface

val LocalOpenInsights = staticCompositionLocalOf<(() -> Unit)?> { null }

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun InsightsHint(modifier: Modifier = Modifier) {
    val open = LocalOpenInsights.current
    val content: @Composable () -> Unit = {
        Row(Modifier.padding(start = Space.md, top = Space.sm, end = Space.sm, bottom = Space.sm), verticalAlignment = Alignment.CenterVertically) {
            Icon(Lucide.Sparkles, null, Modifier.size(16.dp), tint = MaterialTheme.colorScheme.primary)
            Spacer(Modifier.width(Space.sm))
            // weight(fill = false): at large font scales the unweighted text
            // measured wider than the screen, clipping itself and pushing the
            // chevron off the pill; capped, it wraps inside instead.
            Text("Turn on Insights in Settings for tips & calculators", Modifier.weight(1f, fill = false), style = MaterialTheme.typography.labelLarge)
            if (open != null) Icon(Lucide.ChevronRight.autoMirrored(), null, Modifier.padding(start = Space.xs).size(16.dp))
        }
    }
    Box(modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
        // 48dp floor (P1 #10): the pill was ~36dp tall (labelLarge + 8dp pads),
        // and Surface(onClick) adds no minimum interactive size of its own.
        // Both branches, so the hint does not change height when an opener appears.
        if (open != null) {
            Surface(
                onClick = open,
                shape = CircleShape,
                color = MaterialTheme.colorScheme.surfaceContainerHigh,
                contentColor = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.minimumInteractiveComponentSize().testTag("insights.hint"),
                content = content,
            )
        } else {
            // No opener in this composition: a plain hint, not a disabled button
            // (which TalkBack announces as dimmed/disabled and Material dims).
            Surface(
                shape = CircleShape,
                color = MaterialTheme.colorScheme.surfaceContainerHigh,
                contentColor = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.minimumInteractiveComponentSize().testTag("insights.hint"),
                content = content,
            )
        }
    }
}
