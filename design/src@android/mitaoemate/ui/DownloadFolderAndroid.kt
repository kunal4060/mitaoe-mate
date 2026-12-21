package mitaoemate.ui

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import mitaoemate.data.Downloads

internal actual const val DOWNLOAD_DEFAULT_LABEL: String = Downloads.DEFAULT_LABEL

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
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { tree: Uri? ->
        launched.value = false
        // Cancelling the system picker is not "done": onDone would close the dialog
        // (Settings) or settle the first-save prompt as if a folder had been chosen.
        if (tree != null) {
            chooseDownloadFolder(tree)
            onDone()
        } else {
            onCancelled()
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
                onCancelled()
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
    // the student explicitly picks a folder or "Use Downloads/mitaoemate"; a core
    // API to abort the waiting save would let dismissal cancel instead.
}

private fun chooseDownloadFolder(tree: Uri?) = Downloads.choose(tree) { failed ->
    showToast("Some files didn't move", "$failed file${if (failed == 1) "" else "s"} stayed in your previous folder.")
}
