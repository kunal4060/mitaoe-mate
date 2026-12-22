package mitaoemate.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.rememberUpdatedState
import mitaoemate.data.Downloads

internal actual val DOWNLOAD_DEFAULT_LABEL: String get() = Downloads.label()

internal actual const val DOWNLOAD_FOLDER_CHOOSABLE: Boolean = false

@Composable
// No folder to pick on iOS, so "Choose folder" chooses nothing: report it as
// cancelled, not done, so no caller can mistake it for a choice having been made.
internal actual fun rememberDownloadFolderPicker(onDone: () -> Unit, onCancelled: () -> Unit): () -> Unit {
    // Read through updated state, as on Android: returning onCancelled itself
    // froze the first composition's callback into any lambda a caller kept
    // across recompositions, so a later cancel could settle a stale dialog.
    val latestCancelled = rememberUpdatedState(onCancelled)
    return { latestCancelled.value() }
}

internal actual fun chooseDefaultDownloadFolder() = Unit

internal actual fun hasPendingDownloadFolderPrompt(): Boolean = false

internal actual fun dismissDownloadFolderPrompt() = Unit
