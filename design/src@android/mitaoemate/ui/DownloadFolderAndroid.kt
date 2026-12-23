package mitaoemate.ui

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import mitaoemate.data.Downloads

// A getter, not a const (as on iOS): the default folder is API-aware —
// Downloads/mitaoemate on API 29+, the app's own App Downloads/mitaoemate on
// API 28, where no storage permission is declared — so a compile-time label
// named the wrong folder on API 28. defaultLabel(), not label(): label()
// names the student's chosen folder when one is set, and this row offers
// switching back to the default.
internal actual val DOWNLOAD_DEFAULT_LABEL: String get() = Downloads.defaultLabel()

internal actual const val DOWNLOAD_FOLDER_CHOOSABLE: Boolean = true

@Composable
internal actual fun rememberDownloadFolderPicker(
    onDone: () -> Unit,
    onCancelled: () -> Unit,
): () -> Unit {
    // The dialog stays composed behind the system picker, so a fast double-tap
    // on "Choose folder" launched two pickers stacked: the first pick settled
    // the dialog/prompt, then the second picker was still there to pick or
    // cancel over it. One launch until its result lands.
    val launched = remember { mutableStateOf(false) }
    // Latest callbacks, not the first composition's: the returned lambda can
    // be kept across recompositions (and the launch-failure path below reads
    // it directly), so a stale onCancelled could settle a dialog that has
    // since been replaced.
    val latestDone = rememberUpdatedState(onDone)
    val latestCancelled = rememberUpdatedState(onCancelled)
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { tree: Uri? ->
        launched.value = false
        // Cancelling the system picker is not "done": onDone would close the dialog
        // (Settings) or settle the first-save prompt as if a folder had been chosen.
        if (tree != null) {
            chooseDownloadFolder(tree)
            latestDone.value()
        } else {
            latestCancelled.value()
        }
    }
    return {
        if (!launched.value) {
            launched.value = true
            try {
                picker.launch(null)
            } catch (_: Exception) {
                // No picker is coming (activity finishing): report it as a
                // cancellation instead of crashing the click or wedging the row.
                launched.value = false
                latestCancelled.value()
            }
        }
    }
}

internal actual fun chooseDefaultDownloadFolder() {
    chooseDownloadFolder(null)
}

internal actual fun hasPendingDownloadFolderPrompt(): Boolean = Downloads.prompt != null

internal actual fun dismissDownloadFolderPrompt() {
    // Deliberately a no-op. This used to call Downloads.choose(null), which records
    // the default folder permanently and releases the waiting save into it — so an
    // accidental outside-tap/back-press (or cancelling the system picker, which
    // routes here) silently made the choice the prompt exists to ask about, and it
    // was never asked again. Leaving the prompt pending keeps the dialog up until
    // the student explicitly picks a folder or the default; a core
    // API to abort the waiting save would let dismissal cancel instead.
}

private fun chooseDownloadFolder(tree: Uri?) = Downloads.choose(tree) { failed ->
    showToast("Some files didn't move", "$failed file${if (failed == 1) "" else "s"} stayed in your previous folder.")
}
