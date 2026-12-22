package mitaoemate.features.docs

import mitaoemate.ui.autoMirrored
import mitaoemate.ui.rememberHaptics
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.*
import androidx.compose.ui.graphics.*
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.*
import androidx.compose.ui.text.font.*
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.*
import com.composables.icons.lucide.ExternalLink
import com.composables.icons.lucide.FileX
import com.composables.icons.lucide.LocateFixed
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Minus
import com.composables.icons.lucide.Plus
import com.composables.icons.lucide.Search
import com.composables.icons.lucide.X
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import mitaoemate.core.Doc
import mitaoemate.core.DocKind
import mitaoemate.data.Docs
import mitaoemate.data.attempt
import mitaoemate.observability.Log
import mitaoemate.observability.StateRegistry
import mitaoemate.observability.flow
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Button
import mitaoemate.ui.ButtonVariant
import mitaoemate.ui.ChoiceChip
import mitaoemate.ui.EmptyView
import mitaoemate.ui.IconAction
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.Space
import mitaoemate.ui.showToast
import mitaoemate.ui.system.IconActionKind

@Composable
internal fun DocViewer(id: String) {
    // No early returns anywhere in this file: a return out of a composable (or a
    // labelled return out of an inline composable lambda such as `key`) made the
    // compiler emit a $$$$$NON_LOCAL_RETURN$$$$$ synthetic that D8 cannot dex
    // (App Build #55). Branch instead; the UI shown is unchanged.
    if (!Docs.isLoaded) {
        Loading()
    } else {
        val doc = Docs.byId(id)
        if (doc == null) {
            EmptyView(Lucide.FileX, "Document not found", Modifier.testTag("docs.viewer.missing"))
        } else {
            LaunchedEffect(id, doc.uri) {
                flow("docs.view") { f ->
                    Log.info(SRC, "view", f, mapOf("kind" to doc.kind.name, "bytes" to "${doc.size}"))
                    // Not marked opened here: existence is not viewing. A
                    // corrupt/unreadable file, an unsupported preview and a
                    // FILE kind's "Open with…" placeholder all exist, and
                    // marking them put a document that was never seen atop
                    // Recently opened and in Continue viewing. DocContent
                    // marks it once a preview actually renders (external
                    // opens already mark on their own success).
                }
            }
            LaunchedEffect(doc) { StateRegistry.report("ui.docs.viewer", mapOf("kind" to doc.kind.name, "page" to doc.page, "zoom" to doc.zoom)) }
            Box(Modifier.fillMaxSize().padding(LocalContentPadding.current).testTag("docs.viewer")) { DocContent(doc, embedded = false) }
        }
    }
}

@Composable
internal fun DocContent(doc: Doc, embedded: Boolean) {
    var retry by remember(doc.id) { mutableIntStateOf(0) }
    // Keyed by doc and its file: search text, sheet pick, PDF page/zoom and image zoom are
    // per-document state, and an unkeyed composition reused for the next doc carried them
    // across. The uri belongs in the key too: a re-download/remap under the same id swaps
    // the file, and the old file's `failed` (which is not uri-tagged like the loaders)
    // otherwise gated the new file behind the old one's error, with its page/zoom/search
    // state likewise carried over. The retry key lets a missing/unreadable file be
    // re-checked (restored in the download folder, transient read failure) instead of
    // stranding the user on a dead end.
    key(doc.id, doc.uri, retry) {
        val previewScope = rememberCoroutineScope()
        var markedOpened by remember { mutableStateOf(false) }
        // Once per file, and never for the embedded Continue-viewing peek:
        // merely showing the grid would keep bumping its own timestamp.
        val onPreviewed: () -> Unit = {
            if (!embedded && !markedOpened) {
                markedOpened = true
                previewScope.launch { Docs.opened(doc.id) }
            }
        }
        var failed by remember { mutableStateOf<Throwable?>(null) }
        val fail: (Throwable) -> Unit = { e ->
            Log.warn(SRC, "unreadable: ${e::class.simpleName}", fields = mapOf("kind" to doc.kind.name))
            failed = e
        }
        // The file lives in the download folder, where a file manager can delete it.
        // Tagged with the uri checked (produceState keeps the previous value while a
        // new key's producer runs): an untagged true/false from the old uri gated the
        // new file. The loaders below tag the same way, as PdfDocumentView already did.
        val checked by produceState<Pair<String?, Boolean>?>(null, doc.uri) {
            value = doc.uri to withContext(Dispatchers.IO) { canOpenDoc(doc) }
        }
        val there = checked?.takeIf { it.first == doc.uri }?.second
        val retryAction: (@Composable () -> Unit)? = if (embedded) null else {
            { Button({ retry++ }, Modifier.testTag("docs.viewer.retry"), variant = ButtonVariant.Outline) { Text("Try again") } }
        }
        // One when, in the old early-exit order: still checking, file missing,
        // unreadable, then the preview itself. (See DocViewer for why no return@key.)
        val error = failed
        when {
            there == null -> Loading()
            there == false -> EmptyView(
                Lucide.FileX,
                "File missing",
                Modifier.testTag("docs.viewer.missing_file"),
                message = "It's no longer in your download folder.",
                action = retryAction,
            )
            error != null -> {
                // iOS cannot preview spreadsheets yet; saying "couldn't read" blamed the file.
                val unsupported = error is UnsupportedOperationException
                EmptyView(
                    Lucide.FileX,
                    if (unsupported) "Preview not available here" else "Couldn't read this file",
                    Modifier.testTag("docs.viewer.unreadable"),
                    message = if (unsupported) "This kind of file can't be previewed in the app yet." else null,
                    action = if (unsupported && !embedded) {
                        {
                            val openDocExternally = rememberDocExternalOpener()
                            val scope = rememberCoroutineScope()
                            Button(
                                {
                                    scope.launch {
                                        attempt { openDocExternally(doc) }.onSuccess { opened -> if (opened) Docs.opened(doc.id) }.onFailure { e ->
                                            Log.warn(SRC, "open failed: ${e::class.simpleName}")
                                            showToast("Couldn't open that file", "Please try again.")
                                        }
                                    }
                                },
                                variant = ButtonVariant.Outline,
                            ) { Text("Open with…") }
                        }
                    } else {
                        retryAction
                    },
                )
            }
            doc.kind == DocKind.PDF -> PdfDocumentView(doc, embedded, fail, onPreviewed)
            doc.kind == DocKind.IMAGE -> ImageView(doc, embedded, fail, onPreviewed)
            doc.kind == DocKind.SPREADSHEET -> SheetView(doc, embedded, fail, onPreviewed)
            doc.kind == DocKind.TEXT -> TextView(doc, embedded, fail, onPreviewed)
            else -> {
                val openDocExternally = rememberDocExternalOpener()
                val scope = rememberCoroutineScope()
                EmptyView(
                    Lucide.ExternalLink.autoMirrored(),
                    doc.name,
                    action = {
                        Button(
                            {
                                scope.launch {
                                    attempt { openDocExternally(doc) }.onSuccess { opened -> if (opened) Docs.opened(doc.id) }.onFailure { e ->
                                        Log.warn(SRC, "open failed: ${e::class.simpleName}")
                                        showToast("Couldn't open that file", "Please try again.")
                                    }
                                }
                            },
                            variant = ButtonVariant.Outline,
                        ) { Text("Open with…") }
                    },
                )
            }
        }
    }
}

@Composable
private fun ImageView(doc: Doc, embedded: Boolean, onFailed: (Throwable) -> Unit, onPreviewed: () -> Unit) {
    val loaded by produceState<Pair<String?, ImageBitmap?>?>(null, doc.uri) {
        value = doc.uri to attempt { withContext(Dispatchers.IO) { loadDocImage(doc) } }.onFailure(onFailed).getOrNull()
    }
    val image = loaded?.takeIf { it.first == doc.uri }?.second
    LaunchedEffect(image != null) { if (image != null) onPreviewed() }
    val zoom = rememberZoom()
    Box(Modifier.fillMaxSize().zoomGestures(zoom, list = false).testTag("docs.viewer.image"), Alignment.Center) {
        image?.let { Image(it, doc.name, Modifier.fillMaxSize().zoomed(zoom)) } ?: Loading()
        if (!embedded) ZoomControls(zoom)
    }
}

@Composable
private fun TextView(doc: Doc, embedded: Boolean, onFailed: (Throwable) -> Unit, onPreviewed: () -> Unit) {
    val loaded by produceState<Pair<String?, String?>?>(null, doc.uri) {
        value = doc.uri to attempt { withContext(Dispatchers.IO) { loadDocText(doc) } }.onFailure(onFailed).getOrNull()
    }
    val text = loaded?.takeIf { it.first == doc.uri }?.second
    LaunchedEffect(text != null) { if (text != null) onPreviewed() }
    var query by rememberSaveable { mutableStateOf("") }
    val body = text
    if (body == null) {
        Loading()
    } else {
        val needle = query.trim()
        // One past the cap, so hitting it is known and said instead of silently truncating.
        // A lazy sequence, capped in both branches: split() materialised every line of a
        // 1M-char file (hundreds of thousands of strings) to show the first 100, and the
        // no-search branch never capped the list at all.
        val matches = remember(body, needle) {
            // An empty/whitespace-only file rendered as a blank card,
            // indistinguishable from a preview that never loaded.
            if (body.isBlank()) {
                emptyList()
            } else {
                body.lineSequence()
                    .filter { needle.isEmpty() || it.contains(needle, ignoreCase = true) }
                    .take(101)
                    .toList()
            }
        }
        val lines = matches.take(100)
        val highlight = MaterialTheme.colorScheme.primary.copy(alpha = 0.24f)
        Column(Modifier.fillMaxSize().testTag("docs.viewer.text")) {
            if (!embedded) ViewerSearch(query) { query = it }
            SelectionContainer {
                LazyColumn(Modifier.fillMaxSize().padding(horizontal = Space.sm).background(AppTheme.colors.card, MaterialTheme.shapes.medium).padding(Space.md)) {
                    if (lines.isEmpty()) item { Text(if (body.isBlank()) "This file is empty." else "No matches found.", color = MaterialTheme.colorScheme.onSurfaceVariant) }
                    items(lines) { line ->
                        Text(marked(line, needle, highlight), fontSize = 13.sp, lineHeight = 19.sp)
                    }
                    if (matches.size > lines.size) {
                        item {
                            Text(
                                // With no search these are not "matching" lines, and telling
                                // the student to search more specifically made no sense.
                                if (needle.isEmpty()) "Showing the first 100 lines. Search to find something further down."
                                else "Showing the first 100 matching lines. Search for something more specific to see the rest.",
                                Modifier.padding(top = Space.sm).testTag("docs.viewer.text.truncated"),
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }
            }
        }
    }
}

/**
 * [text] with [needle]'s matches highlighted, for one preview line/cell. Both the text
 * and the span count are capped: a text file's single line can be the whole 1M-char
 * preview and a sheet cell a multi-MB shared string, and laying either out whole — or
 * styling every one of a million single-char matches — hung/OOMed the viewer instead of
 * previewing it. The cut is said with an ellipsis, as the line cap above says its own.
 */
internal fun marked(text: String, needle: String, color: Color): AnnotatedString = buildAnnotatedString {
    val shown = if (text.length > MAX_MARKED_CHARS) {
        // Never leave half a surrogate pair at the cut.
        text.take(MAX_MARKED_CHARS).dropLastWhile { it.isHighSurrogate() } + "…"
    } else {
        text
    }
    append(shown)
    if (needle.isNotEmpty()) {
        // ignoreCase search on the original text: lowercasing first can change its length
        // (e.g. İ -> i̇), shifting every later index and styling the wrong span or past the end.
        var at = shown.indexOf(needle, ignoreCase = true)
        var spans = 0
        while (at >= 0 && spans < MAX_MARKED_SPANS) {
            addStyle(SpanStyle(background = color, fontWeight = FontWeight.ExtraBold), at, at + needle.length)
            spans++
            at = shown.indexOf(needle, at + needle.length, ignoreCase = true)
        }
    }
}

private const val MAX_MARKED_CHARS = 2_000
private const val MAX_MARKED_SPANS = 200

@Composable
private fun SheetView(doc: Doc, embedded: Boolean, onFailed: (Throwable) -> Unit, onPreviewed: () -> Unit) {
    val loaded by produceState<Pair<String?, Map<String, List<List<String>>>?>?>(null, doc.uri) {
        value = doc.uri to attempt { withContext(Dispatchers.IO) { loadDocSpreadsheet(doc) } }.onFailure(onFailed).getOrNull()
    }
    val tables = loaded?.takeIf { it.first == doc.uri }?.second
    LaunchedEffect(tables?.isNotEmpty()) { if (tables?.isNotEmpty() == true) onPreviewed() }
    var sheet by rememberSaveable { mutableIntStateOf(0) }
    var query by rememberSaveable { mutableStateOf("") }
    val data = tables
    if (data == null) {
        Loading()
    } else if (data.isEmpty()) {
        EmptyView(Lucide.FileX, "No readable sheets")
    } else {
        val names = data.keys.toList()
        val picked = sheet.coerceIn(0, names.lastIndex)
        val needle = query.trim()
        val rows = remember(data, picked, needle) {
            data.getValue(names[picked]).filter { row -> row.any { it.isNotEmpty() } && (needle.isEmpty() || row.any { it.contains(needle, ignoreCase = true) }) }
        }
        val highlight = MaterialTheme.colorScheme.primary.copy(alpha = 0.24f)
        val border = AppTheme.colors.border
        Column(Modifier.fillMaxSize().testTag("docs.viewer.sheet")) {
            if (!embedded) ViewerSearch(query) { query = it }
            if (names.size > 1) {
                LazyRow(contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = Space.sm), horizontalArrangement = Arrangement.spacedBy(Space.sm)) {
                    itemsIndexed(names) { i, name -> val haptics = rememberHaptics(); ChoiceChip(i == picked, { haptics.tick(); sheet = i }, name, Modifier.testTag("docs.viewer.sheet.$i")) }
                }
            }
            if (rows.isEmpty()) {
                // Was a blank, zero-width grid: a search with no hits (or an all-empty sheet)
                // looked like the preview had failed to load.
                Text(
                    if (needle.isEmpty()) "This sheet is empty." else "No matches found.",
                    Modifier.padding(Space.md).testTag("docs.viewer.sheet.none"),
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            } else {
                val tableWidth = CELL * (rows.maxOfOrNull { it.size } ?: 0)
                Box(Modifier.fillMaxSize().horizontalScroll(rememberScrollState())) {
                    LazyColumn(Modifier.width(tableWidth + Space.lg).padding(Space.sm)) {
                        items(rows) { row ->
                            Row {
                                row.forEach { cell ->
                                    Text(
                                        marked(cell, needle, highlight),
                                        Modifier.width(CELL).border(0.5.dp, border).padding(6.dp),
                                        style = MaterialTheme.typography.bodySmall,
                                        maxLines = 6,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

private val CELL = 132.dp

@Composable
private fun ViewerSearch(query: String, onChange: (String) -> Unit) {
    TextField(
        mitaoemate.ui.rememberSyncedTextFieldState(query, onChange),
        // Placeholder is not a label (see DocsBars SearchRow).
        Modifier.fillMaxWidth().padding(Space.sm).semantics { contentDescription = "Search document" }.testTag("docs.viewer.search"),
        placeholder = { Text("Search document") },
        leadingIcon = { Icon(Lucide.Search, null) },
        trailingIcon = { if (query.isNotEmpty()) IconAction({ onChange("") }, "Clear search") { Icon(Lucide.X, null) } },
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
        lineLimits = TextFieldLineLimits.SingleLine,
        shape = AppTheme.shapes.pill,
        colors = TextFieldDefaults.colors(focusedIndicatorColor = Color.Transparent, unfocusedIndicatorColor = Color.Transparent),
    )
}

/**
 * Zoom without gestures: pinch/double-tap were the only way in, so a TalkBack or
 * switch user could not zoom an image/PDF at all (the re-centre button only
 * appeared once a gesture had already zoomed). In/out step about the centre.
 */
@Composable
internal fun androidx.compose.foundation.layout.BoxScope.ZoomControls(zoom: ZoomState) {
    Column(
        Modifier.align(Alignment.BottomEnd).padding(Space.md),
        verticalArrangement = Arrangement.spacedBy(Space.sm),
    ) {
        IconAction(
            if (zoom.scale < ZoomState.MAX) ({ zoom.zoomBy(1.5f) }) else null,
            "Zoom in",
            Modifier.testTag("docs.viewer.zoom_in"),
            kind = IconActionKind.Tonal,
        ) { Icon(Lucide.Plus, null) }
        IconAction(
            if (zoom.scale > ZoomState.MIN) ({ zoom.zoomBy(1f / 1.5f) }) else null,
            "Zoom out",
            Modifier.testTag("docs.viewer.zoom_out"),
            kind = IconActionKind.Tonal,
        ) { Icon(Lucide.Minus, null) }
        if (zoom.scale > 1.01f) {
            IconAction(zoom::reset, "Re-centre", Modifier.testTag("docs.viewer.recenter"), kind = IconActionKind.Tonal) {
                Icon(Lucide.LocateFixed, null)
            }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun Loading() = Box(Modifier.fillMaxSize(), Alignment.Center) { LoadingIndicator() }

internal const val SRC = "ui.docs"
