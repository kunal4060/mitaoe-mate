package mitaoemate.ui

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp

val LocalUpdated = staticCompositionLocalOf<Pair<Long, Boolean>?> { null }

@Composable
fun UpdatedFooter(modifier: Modifier = Modifier) {
    val (updatedAt, refreshing) = LocalUpdated.current ?: return
    if (updatedAt <= 0L && !refreshing) return // no blank padded footer
    Box(modifier.fillMaxWidth().padding(vertical = Space.md), Alignment.Center) { UpdatedLine(updatedAt, refreshing) }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun UpdatedLine(updatedAt: Long, refreshing: Boolean, modifier: Modifier = Modifier, busy: String = "Updating…") {
    val now by rememberNow()
    if (updatedAt <= 0L && !refreshing) return
    Row(modifier.testTag("page.updated"), verticalAlignment = Alignment.CenterVertically) {
        if (refreshing) {
            LoadingIndicator(Modifier.size(18.dp))
            Spacer(Modifier.width(Space.xs))
        }
        Text(
            when {
                // A blank busy label (caller had no activity text) still says
                // what the spinner means instead of showing an empty line.
                refreshing -> busy.ifBlank { "Updating…" }
                // Clamp before scaling, as ago() does: a corrupt seconds stamp past
                // MAX/1000 wrapped negative and read as a date in the distant past.
                updatedAt > 0 -> "Updated ${relativeTime(updatedAt.coerceAtMost(Long.MAX_VALUE / 1000) * 1000, now)}"
                else -> ""
            },
            style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}
