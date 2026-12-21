package mitaoemate.ui

import androidx.compose.runtime.Composable
import mitaoemate.data.Downloads

internal actual val DOWNLOAD_DEFAULT_LABEL: String get() = Downloads.label()

@Composable
internal actual fun rememberDownloadFolderPicker(onDone: () -> Unit, onCancelled: () -> Unit): () -> Unit = onDone

internal actual fun chooseDefaultDownloadFolder() = Unit

internal actual fun hasPendingDownloadFolderPrompt(): Boolean = false

internal actual fun dismissDownloadFolderPrompt() = Unit
