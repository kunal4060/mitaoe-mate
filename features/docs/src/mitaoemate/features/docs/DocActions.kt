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
    // The sheet's own scope ends with it; [act] runs on the screen's [scope].
    val sheetScope = rememberCoroutineScope()
    var dialog by remember { mutableStateOf<String?>(null) }
    val sheet = rememberAppSheetState()
    fun act(name: String, handoff: Boolean = false, block: suspend (String) -> Unit) {
        // Claimed synchronously on the tap, as the screen's own handoffs are:
        // claiming inside the launch left a frame where a card tap could also claim.
        if (handoff && !claimHandoff()) return
        scope.launch {
            try {
                attempt {
                    flow("docs.$name") { f ->
                        block(f)
                        Log.info(SRC, name, f, mapOf("kind" to doc.kind.name, "count" to "${Docs.docs.size}"))
                    }
                }.onFailure { e ->
                    Log.warn(SRC, "$name failed: ${e::class.simpleName}")
                    showToast("Something went wrong", "Please try again.")
                }
            } finally {
                if (handoff) releaseHandoff()
            }
        }
    }
    var closing by remember { mutableStateOf(false) }
    fun close(then: () -> Unit) {
        // The sheet stays tappable while it animates away: a double tap ran the action
        // twice (two share choosers, stacked dialogs).
        if (closing) return
        closing = true
        sheetScope.launch { sheet.hide() }.invokeOnCompletion { then() }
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
                    Action(Lucide.Share2, "Share", "docs.action.share") { close { onDismiss(); act("share", handoff = true) { shareSingleDoc(doc) } } }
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
                { onDismiss(); act("rename") { Docs.rename(doc.id, name.text.toString().trim()) } },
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
            { onDismiss(); act("delete") { Docs.remove(doc.id) } },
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
