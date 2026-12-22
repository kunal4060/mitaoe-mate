package mitaoemate.features.docs

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.input.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.*
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.ExternalLink
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.PencilLine
import com.composables.icons.lucide.Share2
import com.composables.icons.lucide.Trash2
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import mitaoemate.core.Doc
import mitaoemate.data.AppScope
import mitaoemate.data.Docs
import mitaoemate.data.attempt
import mitaoemate.observability.Log
import mitaoemate.observability.flow
import mitaoemate.ui.AppDialog
import mitaoemate.ui.AppSheet
import mitaoemate.ui.AppTheme
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.Space
import mitaoemate.ui.autoMirrored
import mitaoemate.ui.rememberAppSheetState
import mitaoemate.ui.showToast

@OptIn(ExperimentalMaterial3Api::class, ExperimentalComposeUiApi::class)
@Composable
internal fun DocActions(
    doc: Doc,
    scope: CoroutineScope,
    onDismiss: () -> Unit,
    // The screen's one-external-handoff-at-a-time claim: share/open-with here
    // bypassed it, so a FILE card still staging its copy for the chooser plus
    // a share from this sheet stacked two choosers (and two staged copies).
    claimHandoff: () -> Boolean = { true },
    releaseHandoff: () -> Unit = {},
) {
    val shareSingleDoc = rememberSingleDocSharer()
    val openDocExternally = rememberDocExternalOpener()
    // The sheet's own scope ends with it; [act] runs on the screen's [scope]
    // (or AppScope for confirmed writes — see act).
    val sheetScope = rememberCoroutineScope()
    var dialog by remember { mutableStateOf<String?>(null) }
    val sheet = rememberAppSheetState()
    // Block returns whether it actually happened: open-with reports false
    // (and toasts itself) when no app can open the file, and logging that
    // as a plain success made the log claim a handoff that never occurred.
    fun act(name: String, handoff: Boolean = false, outliveScreen: Boolean = false, block: suspend (String) -> Boolean) {
        // Claimed synchronously on the tap, as the screen's own handoffs are:
        // claiming inside the launch left a frame where a card tap could also claim.
        // A refused claim is not silent: the sheet has already closed by the
        // time act runs, so returning quietly read as a dead Share/Open tap
        // (the screen's own multi-share toasts the same words).
        if (handoff && !claimHandoff()) {
            showToast("Still working on those files", "Please wait for it to finish.")
            return
        }
        // Rename/delete are confirmed writes: on the screen scope, backing
        // out of Docs while the write waited for Docs' lock cancelled it
        // silently after the user had confirmed. AppScope is the process
        // scope for writes that must outlive a screen; share/open stay on
        // the screen scope, since their chooser needs the screen's context.
        val job = try {
            (if (outliveScreen) AppScope else scope).launch {
                attempt {
                    flow("docs.$name") { f ->
                        if (block(f)) {
                            Log.info(SRC, name, f, mapOf("kind" to doc.kind.name, "count" to "${Docs.docs.size}"))
                        } else {
                            Log.warn(SRC, "$name not handed off", f, mapOf("kind" to doc.kind.name))
                        }
                    }
                }.onFailure { e ->
                    Log.warn(SRC, "$name failed: ${e::class.simpleName}")
                    showToast("Something went wrong", "Please try again.")
                }
            }
        } catch (e: Throwable) {
            if (handoff) releaseHandoff()
            throw e
        }
        // Released on completion, not in a finally inside the launch: a
        // launch on an already-cancelled screen scope never runs its block
        // (finally included), so the claim leaked and every later share /
        // open-with on that screen was silently dropped. invokeOnCompletion
        // fires exactly once, including for a job that never ran.
        if (handoff) job.invokeOnCompletion { releaseHandoff() }
    }
    var closing by remember { mutableStateOf(false) }
    fun close(then: () -> Unit) {
        // The sheet stays tappable while it animates away: a double tap ran the action
        // twice (two share choosers, stacked dialogs).
        if (closing) return
        closing = true
        // Only on a normal hide: a cancelled hide (back press / dismissal
        // disposing this sheet mid-animation) must not run then(), or the
        // share chooser opened after the user had already backed out —
        // attempt rethrows cancellation, so onSuccess never fires there.
        // A non-cancellation hide failure is caught instead of crashing the
        // sheet scope, and closing resets so the still-open sheet's actions
        // are not dead for the rest of its life.
        sheetScope.launch {
            attempt { sheet.hide() }
                .onSuccess { then() }
                .onFailure { closing = false }
        }
    }

    if (dialog == null) {
        AppSheet(onDismiss, "docs.actions", sheet, MaterialTheme.colorScheme.surface) {
            CompositionLocalProvider(LocalContentPadding provides PaddingValues()) {
                Column(Modifier.fillMaxWidth().navigationBarsPadding().padding(bottom = Space.sm)) {
                    Text(
                        doc.name,
                        Modifier.padding(horizontal = Space.xl).padding(bottom = Space.sm),
                        style = MaterialTheme.typography.titleLargeEmphasized,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Action(Lucide.PencilLine, "Rename", "docs.action.rename") { close { dialog = "rename" } }
                    Action(Lucide.Share2, "Share", "docs.action.share") { close { onDismiss(); act("share", handoff = true) { shareSingleDoc(doc); true } } }
                    Action(Lucide.ExternalLink.autoMirrored(), "Open with…", "docs.action.open_with") { close { onDismiss(); act("open_with", handoff = true) { openDocExternally(doc) } } }
                    Action(Lucide.Trash2, "Delete", "docs.action.delete", AppTheme.tones.danger.base, AppTheme.tones.danger.subtle) { close { dialog = "delete" } }
                }
            }
        }
    }
    when (dialog) {
        "rename" -> {
            val name = remember { TextFieldState(doc.name, TextRange(0, doc.name.length)) }
            val focus = remember { FocusRequester() }
            LaunchedEffect(Unit) { focus.requestFocus() }
            AppDialog(
                onDismiss,
                "Rename document",
                "Save",
                // Trimmed: "  notes  " was saved verbatim, and an unchanged name still
                // fired a rename write.
                { onDismiss(); act("rename", outliveScreen = true) { Docs.rename(doc.id, name.text.toString().trim()); true } },
                confirmEnabled = name.text.isNotBlank() && name.text.toString().trim() != doc.name,
                confirmTag = "docs.rename.save",
            ) {
                OutlinedTextField(
                    name,
                    Modifier.fillMaxWidth().focusRequester(focus).testTag("docs.rename.field"),
                    label = { Text("Document name") },
                    textStyle = MaterialTheme.typography.bodyLarge,
                    lineLimits = TextFieldLineLimits.SingleLine,
                )
            }
        }
        "delete" -> AppDialog(
            onDismiss,
            "Delete \"${doc.name}\"?",
            "Delete",
            { onDismiss(); act("delete", outliveScreen = true) { Docs.remove(doc.id); true } },
            icon = Lucide.Trash2,
            danger = true,
            confirmTag = "docs.delete.confirm",
        ) {
            // Same disclosure as the multi-delete dialog; this one said nothing about
            // the file itself leaving the download folder.
            Text("This file will also be removed from your download folder.")
        }
    }
}

@Composable
private fun Action(icon: ImageVector, label: String, tag: String, tint: Color = Color.Unspecified, fill: Color = Color.Transparent, onClick: () -> Unit) {
    val pill = if (fill == Color.Transparent) Modifier else Modifier.padding(start = Space.md, top = Space.xs, end = Space.md).clip(AppTheme.shapes.pill)
    ListItem(
        modifier = Modifier.testTag(tag).then(pill).clickable(onClickLabel = label, role = Role.Button, onClick = onClick).padding(horizontal = Space.sm),
        leadingContent = { Icon(icon, null, Modifier.padding(end = 4.dp), tint = if (tint == Color.Unspecified) MaterialTheme.colorScheme.onSurfaceVariant else tint) },
        shapes = ListItemDefaults.shapes(RectangleShape),
        colors = ListItemDefaults.colors(containerColor = fill),
        elevation = ListItemDefaults.elevation(0.dp),
        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 8.dp),
    ) { Text(label, color = if (tint == Color.Unspecified) MaterialTheme.colorScheme.onSurface else tint) }
}
