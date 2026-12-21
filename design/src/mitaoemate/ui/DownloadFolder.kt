package mitaoemate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.ChevronRight
import com.composables.icons.lucide.Download
import com.composables.icons.lucide.FolderOpen
import com.composables.icons.lucide.Lucide

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun DownloadFolderDialog(onDone: () -> Unit, onDismiss: () -> Unit = onDone) {
    // Cancelling the system picker returns to these choices, it does not
    // dismiss the dialog: onCancelled was onDismiss, and in Settings
    // onDismiss is onDone, so backing out of the picker closed the dialog
    // as if a folder had been chosen and the default row was unreachable
    // without reopening it. (The prompt's onDismiss is a no-op, so it
    // already stayed; now both do.)
    val openPicker = rememberDownloadFolderPicker(onDone = onDone, onCancelled = {})
    AlertDialog(
        onDismissRequest = onDismiss,
        modifier = Modifier.tagsAsResourceIds().testTag("downloads.dialog"),
        title = { Text("Download folder") },
        text = {
            Column(Modifier.clip(MaterialTheme.shapes.extraLarge), verticalArrangement = Arrangement.spacedBy(ListItemDefaults.SegmentedGap)) {
                // iOS has no folder to pick: offering "Choose folder" there was a
                // dead row that silently did nothing when tapped.
                if (DOWNLOAD_FOLDER_CHOOSABLE) {
                    Choice(Lucide.FolderOpen, "Choose folder", "downloads.choose", primary = true) { openPicker() }
                }
                Choice(Lucide.Download, "Use $DOWNLOAD_DEFAULT_LABEL", "downloads.default", primary = !DOWNLOAD_FOLDER_CHOOSABLE) { chooseDefaultDownloadFolder(); onDone() }
            }
        },
        confirmButton = {},
    )
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Choice(icon: ImageVector, label: String, tag: String, primary: Boolean, onClick: () -> Unit) {
    val scheme = MaterialTheme.colorScheme
    Row(
        Modifier.fillMaxWidth().heightIn(min = 64.dp).clip(ListItemDefaults.segmentedShapes(1, 3).shape).background(scheme.surfaceContainerHighest)
            .tappable(onClick, label, Role.Button).padding(horizontal = 14.dp, vertical = 10.dp).testTag(tag),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            Modifier.size(40.dp).background(if (primary) scheme.primary else scheme.secondaryContainer, RoundedCornerShape(if (primary) 14.dp else 20.dp)),
            Alignment.Center,
        ) {
            Icon(icon, null, Modifier.size(20.dp), tint = if (primary) scheme.onPrimary else scheme.onSecondaryContainer)
        }
        Text(label, Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge, color = scheme.onSurface)
        Icon(Lucide.ChevronRight.autoMirrored(), null, tint = scheme.onSurfaceVariant)
    }
}

@Composable
fun DownloadFolderPrompt() {
    if (hasPendingDownloadFolderPrompt()) DownloadFolderDialog(onDone = {}, onDismiss = { dismissDownloadFolderPrompt() })
}

// iOS has no folder to choose: files go to the app's Documents.

internal expect val DOWNLOAD_DEFAULT_LABEL: String

/** False where the platform has no folder picker (iOS: files go to Documents). */
internal expect val DOWNLOAD_FOLDER_CHOOSABLE: Boolean

@Composable
internal expect fun rememberDownloadFolderPicker(onDone: () -> Unit, onCancelled: () -> Unit): () -> Unit

internal expect fun chooseDefaultDownloadFolder()

internal expect fun hasPendingDownloadFolderPrompt(): Boolean

internal expect fun dismissDownloadFolderPrompt()
