package mitaoemate.ui

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp

@Composable
fun SectionHeader(title: String, modifier: Modifier = Modifier, trailing: (@Composable () -> Unit)? = null) {
    // Blank title is absent (as SectionCard guards it), not an empty heading
    // TalkBack stops on over a padded blank row.
    if (title.isBlank() && trailing == null) return
    val colors = AppTheme.colors
    val type = AppTheme.type
    Row(modifier.padding(start = 2.dp, top = Space.lg, end = 2.dp, bottom = Space.sm + 2.dp), verticalAlignment = Alignment.CenterVertically) {
        if (title.isNotBlank()) {
            Text(title, Modifier.weight(1f).semantics { heading() }, style = type.lg.copy(fontWeight = FontWeight.W700, color = colors.foreground))
        } else {
            Spacer(Modifier.weight(1f))
        }
        trailing?.let { ProvideTextStyle(type.sm.copy(color = colors.mutedForeground), it) }
    }
}
