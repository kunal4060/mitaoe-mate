package mitaoemate.features.coursepage

import androidx.compose.animation.*
import androidx.compose.foundation.layout.size
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import mitaoemate.ui.AppTheme

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun FileChip(icon: ImageVector, label: String, busy: Boolean, onPress: () -> Unit, modifier: Modifier = Modifier, tonal: Boolean = false, solid: Boolean = false) {
    val motion = MaterialTheme.motionScheme
    val tones = AppTheme.tones
    val (fill, onFill) = if (solid) tones.accent to tones.onAccent else tones.accentTone.subtle to tones.accentTone.onSubtle
    AssistChip(
        { if (!busy) onPress() },
        // One line: an ERP material label can be filename-long, and a wrapping
        // chip would grow taller than its FlowRow neighbours.
        { Text(label, style = MaterialTheme.typography.labelLarge, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        // Busy stays enabled (no grey-out mid-download) but is announced, and taps no-op.
        modifier.semantics { if (busy) stateDescription = "Downloading" },
        leadingIcon = {
            AnimatedContent(busy, transitionSpec = { (fadeIn(motion.fastEffectsSpec()) + scaleIn(motion.fastSpatialSpec())) togetherWith fadeOut(motion.fastEffectsSpec()) }, label = "file-chip") { loading ->
                if (loading) LoadingIndicator(Modifier.size(AssistChipDefaults.IconSize), if (tonal && solid) onFill else LoadingIndicatorDefaults.indicatorColor)
                else Icon(icon, null, Modifier.size(AssistChipDefaults.IconSize))
            }
        },
        shape = if (tonal) AppTheme.shapes.extraLarge else AppTheme.shapes.medium,
        colors = if (tonal) AssistChipDefaults.assistChipColors(containerColor = fill, labelColor = onFill, leadingIconContentColor = onFill)
        else AssistChipDefaults.assistChipColors(),
        border = if (tonal) null else AssistChipDefaults.assistChipBorder(enabled = true),
    )
}
