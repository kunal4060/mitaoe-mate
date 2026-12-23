package mitaoemate.features.docs

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.grid.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.*
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.FilePlus
import com.composables.icons.lucide.Files
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Search
import com.composables.icons.lucide.Trash2
import kotlinx.coroutines.launch
import mitaoemate.core.Doc
import mitaoemate.core.DocKind
import mitaoemate.core.DocSort
import mitaoemate.core.queryDocs
import mitaoemate.data.AppStore
import mitaoemate.data.Docs
import mitaoemate.data.attempt
import mitaoemate.data.demo
import mitaoemate.data.username
import mitaoemate.observability.Log
import mitaoemate.observability.StateRegistry
import mitaoemate.observability.flow
import mitaoemate.observability.logAction
import mitaoemate.ui.AppDialog
import mitaoemate.ui.Button
import mitaoemate.ui.ButtonVariant
import mitaoemate.ui.EmptyView
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.LocalOpenDetail
import mitaoemate.ui.LocalUser
import mitaoemate.ui.Space
import mitaoemate.ui.showToast

@Composable
internal fun DocsScreen() {
    val scope = rememberCoroutineScope()
    val opener = LocalOpenDetail.current
    val localUser = LocalUser.current
    val openDocExternally = rememberDocExternalOpener()
    val shareMultipleDocs = rememberMultiDocSharer()
    val import = rememberDocImportPicker()
    var query by rememberSaveable { mutableStateOf("") }
    var actions by remember { mutableStateOf<String?>(null) }
    var kind by rememberSaveable { mutableStateOf<DocKind?>(null) }
    var selected by remember { mutableStateOf(emptySet<String>()) }
    var confirmDelete by remember { mutableStateOf(false) }
    // One external handoff at a time: staging a copy for the chooser can take a
    // while, and the card/share button stayed tappable throughout, so a double
    // tap stacked two choosers (and two staged copies). Set synchronously on
    // the tap, before the launch, so the second tap sees it.
    var handingOff by remember { mutableStateOf(false) }
    val all = Docs.docs
    val sort = Docs.sort
    val kinds = remember(all) { all.map { it.kind }.distinct().sorted() }
    // Deleting the last doc of the picked kind must not strand the filter: the chips row hides
    // at one kind, so a stale pick would show "0 of N" with no way to clear it. Ignore a pick
    // with no docs left, and drop it once the library is known non-empty (not while it loads).
    // The same trap at exactly one kind left, when the pick IS that kind: every doc shows,
    // yet the invisible filter still counted as searching ("5 of 5", no Continue viewing)
    // and resurrected when a doc of another kind arrived.
    val pickedKind = kind?.takeIf { kinds.size > 1 && it in kinds }
    LaunchedEffect(all.isEmpty(), kinds, kind, Docs.isLoaded) {
        if (all.isNotEmpty() && kind != null && (kinds.size <= 1 || kind !in kinds)) kind = null
        // An emptied library (sign-out teardown, deleting the last doc)
        // must not keep the old search/filter: both are saveable, so they
        // survived into the next student's first import and hid it behind
        // "0 of 1 documents" for a search they never typed. Only once
        // loaded: before that the library merely looks empty, and clearing
        // there would eat a search restored across process death.
        if (all.isEmpty() && Docs.isLoaded) {
            if (query.isNotEmpty()) query = ""
            if (kind != null) kind = null
        }
    }
    val shown = remember(all, sort, query, pickedKind) { queryDocs(all, sort, query, pickedKind) }
    val searching = query.isNotBlank() || pickedKind != null
    val picked = remember(all, selected) { all.filter { it.id in selected } }
    val selecting = picked.isNotEmpty()
    // A doc removed outside this screen (folder reconcile, another surface) must not leave a
    // stale id selected: if that id is ever re-added it would resurrect as selected, and a
    // delete dialog open at the time would offer to delete "0 documents". The actions
    // sheet's id had the same hole: it vanished with the doc, then resurrected unasked
    // if the id was ever re-added.
    LaunchedEffect(all, confirmDelete, picked.isEmpty(), actions) {
        val live = all.mapTo(mutableSetOf()) { it.id }
        if (selected.any { it !in live }) selected = selected intersect live
        if (confirmDelete && picked.isEmpty()) confirmDelete = false
        if (actions != null && actions !in live) actions = null
    }
    DocsBackHandler(selecting) { selected = emptySet() }
    val toggle = { doc: Doc -> selected = if (doc.id in selected) selected - doc.id else selected + doc.id }

    LaunchedEffect(Unit) { Docs.refresh() }
    LaunchedEffect(all.size, shown.size, sort) {
        StateRegistry.report(SRC, mapOf("docs" to all.size, "shown" to shown.size, "sort" to sort.name, "bytes" to all.sumOf { it.size }, "kinds" to all.groupingBy { it.kind.name }.eachCount()))
    }

    fun open(doc: Doc) {
        // Every kind, not just FILE: the launch below suspends (flow logging)
        // before opener.open, so a double tap on a previewable card stacked
        // two detail screens for the same document.
        if (handingOff) return
        handingOff = true
        scope.launch {
            try {
                flow("docs.open") { f -> Log.info(SRC, "open", f, mapOf("kind" to doc.kind.name)) }
                if (doc.kind == DocKind.FILE) {
                    // The platform opener can throw (no handler, revoked grant, staging failure);
                    // unwrapped it escaped this launch and crashed instead of toasting.
                    attempt { openDocExternally(doc) }
                        // False = nothing opened (already toasted): marking it opened put a
                        // never-opened file at the top of Recently opened.
                        .onSuccess { opened -> if (opened) Docs.opened(doc.id) }
                        .onFailure { e ->
                            Log.warn(SRC, "open failed: ${e::class.simpleName}")
                            showToast("Couldn't open that file", "Please try again.")
                        }
                } else {
                    opener.open(doc.id, doc.name)
                }
            } finally {
                handingOff = false
            }
        }
    }

    // Before the index is read the library looks empty; showing the empty state (and its
    // Import button) then swapping in the grid is a false "you have no documents" flash.
    if (!Docs.isLoaded) return Loading()

    if (all.isEmpty()) {
        return Column(Modifier.fillMaxSize().padding(LocalContentPadding.current)) {
            DemoDataLabel(Modifier.padding(Space.sm))
            Box(Modifier.weight(1f).fillMaxWidth(), Alignment.Center) {
                EmptyView(
                    Lucide.Files,
                    "Your documents",
                    Modifier.testTag("docs.empty"),
                    message = "Downloaded course files, PDFs and documents you import live here.",
                    action = {
                        Button({ import() }, Modifier.testTag("docs.import")) {
                            Icon(Lucide.FilePlus, null, Modifier.size(16.dp))
                            Text("Import a document")
                        }
                    },
                )
            }
        }
    }

    val recent = remember(shown) { shown.filter { it.kind != DocKind.FILE && (it.lastOpenedAt ?: 0L) > 0L }.maxByOrNull { it.lastOpenedAt ?: 0L } }
    // Prefixed and occurrence-counted: a bare doc id as the item key crashed
    // the grid on duplicate keys when it equalled a header key ("search",
    // "count", …) or a duplicate-id twin the index can carry (Docs.remove
    // already has to drop twins). Occurrence keeps twins distinct.
    val docKeys = remember(shown) {
        val seen = mutableMapOf<String, Int>()
        shown.map { doc ->
            val occurrence = seen[doc.id] ?: 0
            seen[doc.id] = occurrence + 1
            "doc:${doc.id}#$occurrence"
        }
    }
    val grid = rememberLazyGridState()
    val bottom = LocalContentPadding.current.calculateBottomPadding()
    // The label's own guarded multi-identity judgement (account username
    // plus the shell's LocalUser, any real identity wins): the pinned
    // label's gate and DemoDataLabel must agree, or a demo account named
    // before its standing flips gets no label at all.
    val account = AppStore.view.account
    val demoAccount = docsDemoAccount(account.demo, account.username, localUser)
    Column(Modifier.fillMaxSize()) {
        // Above the grid, not its first item (the Placement pattern):
        // as a lazy item the label scrolled away with the documents,
        // leaving demo files unlabelled however far they were scrolled.
        // Only for the demo account, so real accounts get no blank gap.
        if (demoAccount) {
            DemoDataLabel(
                Modifier.padding(start = Space.sm, end = Space.sm, top = Space.xs, bottom = Space.xs),
            )
        }
        LazyVerticalGrid(
            GridCells.Adaptive(150.dp),
            Modifier.weight(1f).fillMaxWidth().testTag("docs.grid"),
            grid,
            PaddingValues(start = Space.sm, end = Space.sm, bottom = bottom + Space.lg),
            verticalArrangement = Arrangement.spacedBy(8.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            item(span = { GridItemSpan(maxLineSpan) }, key = "search") { SearchRow(query, { query = it }, sort) }
            if (kinds.size > 1) item(span = { GridItemSpan(maxLineSpan) }, key = "kinds") { KindChips(kinds, pickedKind) { kind = it } }
            item(span = { GridItemSpan(maxLineSpan) }, key = "count") {
                if (selecting) return@item SelectionBar(
                    picked.size,
                    // shown.all{} is vacuously true when a search hides everything, which
                    // labelled the button "Select none" over an empty grid.
                    allShown = shown.isNotEmpty() && shown.all { it.id in selected },
                    onClear = { selected = emptySet() },
                    // Select/deselect only what is shown: clearing everything would silently
                    // drop picks made under another search/filter that the user cannot see.
                    onAll = {
                        selected = if (shown.isNotEmpty() && shown.all { it.id in selected }) {
                            selected - shown.mapTo(mutableSetOf()) { it.id }
                        } else {
                            selected + shown.map { it.id }
                        }
                    },
                    onShare = {
                        if (!handingOff) {
                            handingOff = true
                            scope.launch {
                                try {
                                    // Logged only on a real handoff: a missing file
                                    // or a sheet that never opened returns false
                                    // (already toasted), and logging first claimed
                                    // a share that never happened.
                                    attempt { shareMultipleDocs(picked) }
                                        .onSuccess { shared -> if (shared) scope.logAction("docs.share", SRC, "share ${picked.size}") }
                                        .onFailure { e ->
                                            Log.warn(SRC, "share failed: ${e::class.simpleName}")
                                            showToast("Couldn't share those files", "Please try again.")
                                        }
                                } finally {
                                    handingOff = false
                                }
                            }
                        }
                    },
                    // Not while a share/open handoff is staging these files:
                    // deleting mid-staging failed the share, or the chooser
                    // still offered staged copies of just-deleted documents.
                    onDelete = {
                        if (handingOff) showToast("Still working on those files", "Please wait for it to finish.")
                        else confirmDelete = true
                    },
                    // Same staging guard as delete: the sheet's own delete/rename
                    // bypassed it, so a doc could be deleted mid-share-staging.
                    onMore = picked.singleOrNull()?.let {
                        {
                            if (handingOff) showToast("Still working on those files", "Please wait for it to finish.")
                            else {
                                actions = it.id
                                selected = emptySet()
                            }
                        }
                    },
                )
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f).padding(start = Space.xs)) {
                        Text(
                            if (searching) "${shown.size} of ${all.size} documents" else "${all.size} document${if (all.size == 1) "" else "s"}",
                            style = MaterialTheme.typography.labelLarge,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Text(
                            if (sort == DocSort.RECENTLY_OPENED || sort == DocSort.RECENTLY_ADDED) "${sort.label()} first" else sort.label(),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    Button({ import() }, Modifier.testTag("docs.add")) {
                        Icon(Lucide.FilePlus, null, Modifier.size(16.dp))
                        Text("Add")
                    }
                }
            }
            if (recent != null && !searching) {
                item(span = { GridItemSpan(maxLineSpan) }, key = "recent-${recent.id}") { Recent(recent) { open(recent) } }
            }
            if (shown.isEmpty()) {
                item(span = { GridItemSpan(maxLineSpan) }, key = "none") {
                    EmptyView(Lucide.Search, "No documents found", action = { Button({ query = ""; kind = null }, variant = ButtonVariant.Ghost) { Text(if (pickedKind != null) "Clear filters" else "Clear search") } })
                }
            }
            itemsIndexed(shown, key = { i, _ -> docKeys[i] }) { i, doc ->
                DocCard(doc, i, Modifier.animateItem(), doc.id in selected, selecting, onOpen = { if (selecting) toggle(doc) else open(doc) }, onLongPress = { toggle(doc) })
            }
        }
    }
    actions?.let(Docs::byId)?.let {
        DocActions(
            it,
            scope,
            { actions = null },
            claimHandoff = { if (handingOff) false else { handingOff = true; true } },
            releaseHandoff = { handingOff = false },
        )
    }
    if (confirmDelete && picked.isNotEmpty()) {
        val gone = picked
        AppDialog(
            { confirmDelete = false },
            if (gone.size == 1) "Delete \"${gone.single().name}\"?" else "Delete ${gone.size} documents?",
            "Delete",
            {
                confirmDelete = false
                selected = emptySet()
                scope.launch {
                    // One failure must not strand the rest: a single throw used
                    // to stop the loop with the selection already cleared, so
                    // the remaining documents stayed with no sign which ones.
                    var deleted = 0
                    var failed = 0
                    flow("docs.delete") { f ->
                        gone.forEach { doc ->
                            attempt { Docs.remove(doc.id) }
                                .onSuccess { deleted++ }
                                .onFailure { e ->
                                    failed++
                                    Log.warn(SRC, "delete failed: ${e::class.simpleName}", f)
                                }
                        }
                        Log.info(SRC, "delete", f, mapOf("deleted" to "$deleted", "failed" to "$failed", "count" to "${Docs.docs.size}"))
                    }
                    if (failed > 0) {
                        showToast(
                            if (deleted == 0) "Couldn't delete those documents" else "Deleted $deleted of ${gone.size} documents",
                            "Please try again.",
                        )
                    }
                }
            },
            icon = Lucide.Trash2,
            danger = true,
            confirmTag = "docs.delete.confirm",
        ) {
            Text(
                if (gone.size == 1) "This file will also be removed from your download folder."
                else "These files will also be removed from your download folder.",
            )
        }
    }
}
