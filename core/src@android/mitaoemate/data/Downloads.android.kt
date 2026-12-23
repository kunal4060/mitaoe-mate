package mitaoemate.data

import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.DocumentsContract
import android.provider.MediaStore
import androidx.compose.runtime.*
import java.io.File
import java.io.InputStream
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineExceptionHandler
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import mitaoemate.core.DownloadAction
import mitaoemate.core.DownloadFolder
import mitaoemate.core.FolderFile
import mitaoemate.core.SettingChange
import mitaoemate.observability.Log
import mitaoemate.observability.flow

/**
 * A folder the student chose (Storage Access Framework tree, persistable permission) or, by
 * default, Downloads/mitaoemate (on API 28, where MediaStore Downloads does not exist yet and
 * no storage permission is declared, the app's own external Downloads/mitaoemate instead).
 * The first save asks which ([prompt], drawn by the design module's
 * `DownloadFolderPrompt`). Rust owns the saved-files bookkeeping (`docs/downloads.json`), so
 * changing the folder moves those files (and only those), and [onMoved] tells Docs (a view over
 * this folder) where each went. Log src `downloads`: counts only.
 */
actual object Downloads {
    private const val DEFAULT_LABEL = "Downloads/mitaoemate"
    const val SUBDIR = "mitaoemate"
    private val scope = CoroutineScope(
        SupervisorJob() + Dispatchers.IO +
            CoroutineExceptionHandler { _, e -> Log.warn("downloads", "uncaught: ${e::class.simpleName}") },
    )
    private val lock = Mutex()

    /** One folder change at a time: two picks racing on the IO pool must apply in pick order. */
    private val chooseLock = Mutex()
    private var app: Context? = null

    private val ctx: Context get() = checkNotNull(app) { "Downloads.init not called" }

    val folder: Uri? get() = (Settings.current.downloadFolder as? DownloadFolder.Chosen)?.uri?.let(Uri::parse)

    /**
     * Told where moved files went, and awaited before the move is done: Docs'
     * index remap must land before [moving] clears, or a reconcile in between
     * lists the new folder against the old URIs and drops every moved entry.
     * Invoked outside [lock] (see [choose]) so the remap's own lock waits
     * cannot deadlock against a save/delete waiting on [lock].
     */
    var onMoved: (suspend (Map<String, String>) -> Unit)? = null

    /**
     * True from a folder pick being applied until its files are moved and
     * [onMoved] has remapped Docs: [list] answers null meanwhile, so Docs'
     * reconcile defers instead of judging a half-moved folder.
     */
    @Volatile
    internal var moving: Boolean = false
        private set

    var prompt by mutableStateOf<CompletableDeferred<Unit>?>(null)
        private set

    @Synchronized
    fun init(context: Context) {
        if (app != null) return
        app = context.applicationContext
    }

    /**
     * Waits, the first time, for the student to pick where files go; then the chosen folder, or
     * null for Downloads/mitaoemate. Saves at once share one prompt. Throws if permission for
     * the picked folder can't be kept or the pick can't be saved (see [choose]), rather than
     * saving somewhere else; the next save asks again.
     */
    suspend fun target(): Uri? {
        // The saved folder must be read before judging it unasked: a save
        // racing boot (a share import staged at cold start) otherwise saw
        // the boot default, sprang the first-save prompt over a folder the
        // student had already chosen, and a pick there overwrote that
        // choice and moved every file. A settings load failure degrades to
        // the prompt, as in Docs' staged-import resume.
        app?.let { context ->
            try {
                Settings.ensureLoaded(context)
            } catch (e: CancellationException) {
                throw e
            } catch (_: Throwable) {
            }
        }
        val ask = withContext(Dispatchers.Main.immediate) {
            if (Settings.current.downloadFolder != DownloadFolder.Unasked) null
            else prompt ?: CompletableDeferred<Unit>().also { prompt = it }
        }
        ask?.await()
        return folder
    }

    /**
     * The default folder's display name, API-aware: Downloads/mitaoemate on API 29+,
     * the app's own App Downloads/mitaoemate on API 28. Distinct from [label], which
     * names the chosen folder when one is set — the folder dialog's default row must
     * keep naming the default even then.
     */
    fun defaultLabel(): String =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) DEFAULT_LABEL else "App $DEFAULT_LABEL"

    actual fun label(): String = folder?.let { tree ->
        // A restored/corrupt setting may not name a tree URI at all; Settings draws this
        // label in composition, so a malformed value must read as a folder, not crash it.
        runCatching { DocumentsContract.getTreeDocumentId(tree).substringAfterLast(':') }
            .getOrNull()?.ifEmpty { "Chosen folder" } ?: "Chosen folder"
    } ?: defaultLabel()

    suspend fun save(name: String, mime: String, bytes: ByteArray, flow: String? = null): Uri =
        saveStream(name, mime, flow) { bytes.inputStream() }.first

    suspend fun save(name: String, mime: String, flow: String? = null, open: () -> InputStream): Uri =
        saveStream(name, mime, flow, open).first

    internal suspend fun saveStream(name: String, mime: String, flow: String? = null, open: () -> InputStream): Pair<Uri, Long> {
        target()
        // Cleaned once, here, so the bookkeeping records the name/type actually written
        // (a replayed legacy entry's raw values must not be re-recorded as they were).
        val cleanName = cleanName(name)
        val cleanMime = cleanMime(mime)
        return lock.withLock {
            // NonCancellable once the lock is held and the write starts: cancellation
            // delivered after the file landed but before [record] (or before this
            // returns to a staged import, which then keeps its staging copy for
            // resume) would orphan the written file in the folder — reconcile adds
            // it, and resume imports the staged copy a second time. Waiting for
            // the prompt/lock above stays cancellable; the copy itself is local.
            withContext(NonCancellable) {
                val (uri, bytes) = withContext(Dispatchers.IO) { write(folder, cleanName, cleanMime, open) }
                val count = record(uri, cleanName, cleanMime, flow ?: "downloads.save")
                Log.info("downloads", "saved", flow, mapOf("bytes" to "$bytes", "chosen" to "${folder != null}", "count" to "$count"))
                uri to bytes
            }
        }
    }

    suspend fun delete(uri: Uri) {
        lock.withLock {
            val context = app ?: return@withLock
            // Bookkeeping first: if the Forget persist fails it throws and entry and file
            // both stay, so the delete can simply be retried. Deleting the file first
            // would leave the entry pointing at a file that is gone.
            val core = AppCore.await()
            withContext(Dispatchers.IO) { core.downloadAction("downloads.delete", DownloadAction.Forget(uri.toString())) }
            // NonCancellable: the Forget has landed, so a cancelled caller must not strand the
            // file in the folder for Docs reconcile to resurrect as a new document.
            withContext(NonCancellable + Dispatchers.IO) { delete(context, uri) }
        }
    }

    fun exists(uri: Uri): Boolean = runCatching { ctx.contentResolver.openFileDescriptor(uri, "r")?.use { true } ?: false }.getOrDefault(false)

    /**
     * Every file in the folder now, or null when it can't be read (permission gone). In the
     * default folder Android shows the app only the files it saved itself. Disk/binder: off the
     * main thread.
     */
    internal fun list(): List<FolderFile>? = runCatching<List<FolderFile>?> {
        // Mid-move the folder is a partial view (new folder, files still
        // arriving, index not yet remapped): null, so reconcile defers.
        if (moving) return@runCatching null
        val resolver = ctx.contentResolver
        val tree = folder
        if (tree != null) {
            val children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree))
            val columns = arrayOf(DocumentsContract.Document.COLUMN_DOCUMENT_ID, DocumentsContract.Document.COLUMN_DISPLAY_NAME, DocumentsContract.Document.COLUMN_SIZE, DocumentsContract.Document.COLUMN_MIME_TYPE)
            resolver.query(children, columns, null, null, null)?.use { c ->
                // Column positions are the provider's to choose (a third-party SAF
                // provider may answer with its own column set/order): read by name,
                // and a missing column makes the whole listing untrustworthy (null,
                // reconcile skips) rather than scrambled ids/names/sizes.
                val idCol = c.getColumnIndex(DocumentsContract.Document.COLUMN_DOCUMENT_ID)
                val nameCol = c.getColumnIndex(DocumentsContract.Document.COLUMN_DISPLAY_NAME)
                val sizeCol = c.getColumnIndex(DocumentsContract.Document.COLUMN_SIZE)
                val mimeCol = c.getColumnIndex(DocumentsContract.Document.COLUMN_MIME_TYPE)
                if (idCol < 0 || nameCol < 0 || sizeCol < 0 || mimeCol < 0) return@use null
                buildList<FolderFile> {
                    while (c.moveToNext()) {
                        if (c.getString(mimeCol) == DocumentsContract.Document.MIME_TYPE_DIR) continue
                        // One provider row with no id/name must not lose the whole listing
                        // (reconcile would skip, or a null name would reach Rust): skip it.
                        val id = c.getString(idCol)?.takeIf { it.isNotEmpty() } ?: continue
                        val name = c.getString(nameCol)?.takeIf { it.isNotEmpty() } ?: continue
                        add(FolderFile(DocumentsContract.buildDocumentUriUsingTree(tree, id).toString(), name, c.getLong(sizeCol).coerceAtLeast(0)))
                    }
                }
            }
        } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val columns = arrayOf(MediaStore.MediaColumns._ID, MediaStore.MediaColumns.DISPLAY_NAME, MediaStore.MediaColumns.SIZE)
            val where = "${MediaStore.MediaColumns.RELATIVE_PATH} = ?"
            resolver.query(MediaStore.Downloads.EXTERNAL_CONTENT_URI, columns, where, arrayOf("${Environment.DIRECTORY_DOWNLOADS}/$SUBDIR/"), null)?.use { c ->
                val idCol = c.getColumnIndex(MediaStore.MediaColumns._ID)
                val nameCol = c.getColumnIndex(MediaStore.MediaColumns.DISPLAY_NAME)
                val sizeCol = c.getColumnIndex(MediaStore.MediaColumns.SIZE)
                if (idCol < 0 || nameCol < 0 || sizeCol < 0) return@use null
                buildList<FolderFile> {
                    while (c.moveToNext()) {
                        val name = c.getString(nameCol)?.takeIf { it.isNotEmpty() } ?: continue
                        add(FolderFile(android.content.ContentUris.withAppendedId(MediaStore.Downloads.EXTERNAL_CONTENT_URI, c.getLong(idCol)).toString(), name, c.getLong(sizeCol).coerceAtLeast(0)))
                    }
                }
            }
        } else {
            // API 28 (minSdk): MediaStore.Downloads does not exist yet (added in
            // Q), so the query above would throw NoClassDefFoundError and the
            // default folder would never list — reconcile could never catch up
            // with files deleted/renamed/added there. [write] lands plain files
            // in one of these roots (the app's own external Downloads, or the
            // internal fallback when no external storage is mounted); both are
            // readable without any storage permission, so list them all. A root
            // that exists but can't be listed is a partial-listing hazard
            // (reconcile would read its files as deleted): null instead.
            val seen = mutableSetOf<String>()
            buildList<FolderFile> {
                for (root in downloadRoots(ctx)) {
                    if (!root.isDirectory) continue
                    val files = root.listFiles() ?: return@runCatching null
                    for (file in files) {
                        if (!file.isFile || file.name.isEmpty()) continue
                        val canonical = runCatching { file.canonicalPath }.getOrDefault(file.path)
                        if (seen.add(canonical)) add(FolderFile(Uri.fromFile(file).toString(), file.name, file.length().coerceAtLeast(0)))
                    }
                }
            }
        }
    }.onFailure { Log.warn("downloads", "list failed: ${it::class.simpleName}") }.getOrNull()

    /**
     * The student chose [tree] (null: Downloads/mitaoemate), from the prompt or Settings. Takes the
     * permission, then moves what the app saved in the background; [onFailed] gets how many files
     * could not be moved (including ones whose move/forget bookkeeping could not be saved; those
     * stay tracked where they were). Files whose old place is positively gone are just forgotten;
     * files that merely can't be opened (permission gone, storage unavailable) count as failed
     * and stay tracked, so the old folder's grant is kept for them. If the permission
     * can't be kept or the pick can't be saved, nothing is applied or moved and the prompt's
     * awaiters fail instead of hanging or saving into the previous folder; the setting stays
     * as it was, so the next save asks again.
     */
    fun choose(tree: Uri?, onFailed: (Int) -> Unit = {}) {
        val context = app ?: return
        scope.launch {
            // Serialized, with [old] read inside: two picks in quick succession (the prompt
            // and Settings, say) otherwise race on the IO pool, apply out of order, and
            // release/move against a folder that is no longer the previous one.
            chooseLock.withLock {
                val old = folder
                var settled = false
                var appliedPick = false
                // Settles the prompt (if any) exactly once: clears it so the dialog closes, then
                // releases its awaiters, or fails them when [error] is set.
                suspend fun settlePrompt(error: Throwable? = null) {
                    if (settled) return
                    settled = true
                    val waiting = withContext(Dispatchers.Main.immediate) {
                        prompt.also { prompt = null }
                    }
                    if (error == null) waiting?.complete(Unit) else waiting?.completeExceptionally(error)
                }
                try {
                    // Only a SAF tree can be a download folder: a plain document or
                    // other content URI applied as the setting would make every
                    // later list/write throw on getTreeDocumentId, with the folder
                    // stuck until re-picked. The picker only returns trees; this
                    // refuses anything else before a grant or the setting is touched.
                    if (tree != null && (tree.authority == null || !DocumentsContract.isTreeUri(tree))) {
                        settlePrompt(IllegalStateException("chosen folder is not a folder"))
                        return@withLock
                    }
                    // The picker's grant lasts until the process ends; take persistable permission before
                    // completing the prompt or moving files so every write has durable access.
                    if (tree != null) {
                        val granted = offMain("downloads", "folder permission") {
                            context.contentResolver.takePersistableUriPermission(
                                tree,
                                Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION,
                            )
                        }
                        if (granted == null) {
                            settlePrompt(IllegalStateException("couldn't keep permission for the chosen folder"))
                            return@withLock
                        }
                    }
                    // From here the setting may name the new folder while its
                    // files and Docs' remap are still in flight: [moving]
                    // keeps reconcile from judging that half-moved state.
                    // Cleared in the finally below, whatever path is taken.
                    moving = true
                    val applied = Settings.apply(SettingChange.DownloadFolder(tree?.let { DownloadFolder.Chosen(it.toString()) } ?: DownloadFolder.Default))
                    if (!applied) {
                        // The setting still names the old folder: fail the waiting save instead of
                        // releasing it into that folder against the pick, and move nothing. Give back
                        // the grant just taken unless it is the old folder's own (same tree, even
                        // spelled as a different URI string: releasing it would drop the grant
                        // the still-current folder relies on).
                        if (tree != null && !sameFolder(tree, old)) runCatching {
                            context.contentResolver.releasePersistableUriPermission(
                                tree,
                                Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION,
                            )
                        }.onFailure { Log.warn("downloads", "release permission failed: ${it::class.simpleName}") }
                        settlePrompt(IllegalStateException("couldn't save the chosen folder"))
                        return@withLock
                    }
                    appliedPick = true
                    settlePrompt()
                    // No same-folder early return: re-picking the current folder is how a
                    // partially failed move is retried (its files still sit in the previous
                    // folder, tracked), and [move] skips whatever already landed here.
                    flow("downloads.move") { f ->
                        val (failed, moves) = lock.withLock { move(context, tree, f) }
                        // Awaited here, outside [lock] but before [moving]
                        // clears: Docs' remap landing is what makes the new
                        // folder safe to reconcile against the index.
                        if (moves.isNotEmpty()) onMoved?.invoke(moves)
                        // Release the old folder's grant only when everything moved (or was already
                        // gone): a file that failed to move still lives there and its saved entry
                        // still points at it, so releasing would leave it inaccessible. Keeping the
                        // grant keeps those entries openable, as the failure toast says.
                        // Never when old IS the current folder (a same-folder retry):
                        // releasing it would drop the grant the folder relies on.
                        if (old != null && failed == 0 && !sameFolder(old, tree)) runCatching {
                            context.contentResolver.releasePersistableUriPermission(
                                old,
                                Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION,
                            )
                        }.onFailure { Log.warn("downloads", "release permission failed: ${it::class.simpleName}", f) }
                        if (failed > 0) withContext(Dispatchers.Main) { onFailed(failed) }
                    }
                } catch (e: Exception) {
                    // Never leave the prompt's awaiters hanging on an unexpected failure
                    // (core unavailable mid-move, say), and never crash the process for it:
                    // the setting and any unmoved files stay as they are for a retry.
                    Log.warn("downloads", "choose failed: ${e::class.simpleName}")
                    settlePrompt(e)
                    // The pick was already applied and the prompt released, so a
                    // whole-move failure (core unavailable before the saved list
                    // could even be read) has no per-file count to report — but
                    // staying silent would leave the student believing every
                    // file moved. Report at least one unmoved; the old grant is
                    // kept (the release below the move never ran) for a retry.
                    if (appliedPick) withContext(Dispatchers.Main) { onFailed(1) }
                } finally {
                    moving = false
                }
            }
        }
    }

    /** True when [a] and [b] name the same download folder, however their URIs are spelled. */
    private fun sameFolder(a: Uri?, b: Uri?): Boolean {
        if (a == b) return true
        if (a == null || b == null) return false
        return runCatching {
            a.authority != null && a.authority == b.authority &&
                DocumentsContract.getTreeDocumentId(a) == DocumentsContract.getTreeDocumentId(b)
        }.getOrDefault(false)
    }

    /**
     * True when [uri] already lives in the destination folder [to] (null: the default
     * Downloads/mitaoemate), so [move] must leave it alone. A save released by the folder
     * prompt can land in the new folder before the move runs; copying it onto itself would
     * duplicate it as "name (1)", delete the original the save just registered, and leave
     * Docs pointing at the deleted copy until reconcile. The same applies to files left in
     * the destination by an earlier, partially failed move.
     */
    private fun inDestination(uri: Uri, to: Uri?): Boolean = runCatching {
        if (to != null) {
            val treeId = DocumentsContract.getTreeDocumentId(to)
            val documentId = runCatching { DocumentsContract.getDocumentId(uri) }.getOrNull()
            uri.authority != null && uri.authority == to.authority &&
                ((DocumentsContract.isTreeUri(uri) && DocumentsContract.getTreeDocumentId(uri) == treeId) ||
                    // Some providers hand back a plain document URI, not a tree one; for
                    // path-like document ids, descent from the tree root still shows.
                    documentId == treeId || documentId?.startsWith("$treeId/") == true)
        } else {
            // A MediaStore id alone does not say where the file lives now: the student
            // may have moved it to another Downloads subfolder in Files (same id), and
            // skipping it would leave it outside the folder Docs lists. Ask its path.
            (uri.authority == MediaStore.AUTHORITY && uri.path.orEmpty().startsWith("/external/downloads/") &&
                ctx.contentResolver.query(uri, arrayOf(MediaStore.MediaColumns.RELATIVE_PATH), null, null, null)?.use { c ->
                    c.moveToFirst() && c.getString(0)?.trimEnd('/') == "${Environment.DIRECTORY_DOWNLOADS}/$SUBDIR"
                } == true) ||
                (uri.scheme == "file" && uri.path?.let { File(it).parentFile }
                    ?.let { it.name == SUBDIR && it.parentFile?.name == Environment.DIRECTORY_DOWNLOADS } == true)
        }
    }.getOrDefault(false)

    /** Moves the saved files to [to]; returns how many failed and where the rest went (old URI to new), for [onMoved]. */
    private suspend fun move(context: Context, to: Uri?, flow: String): Pair<Int, Map<String, String>> {
        val core = AppCore.await()
        val items = withContext(Dispatchers.IO) { core.downloadsSavedList(flow) }
        val resolver = context.contentResolver
        val moves = mutableMapOf<String, String>()
        val listings = mutableMapOf<String, Set<String>?>()
        var moved = 0
        var gone = 0
        var failed = 0
        for (item in items) {
            val from = Uri.parse(item.uri)
            // A legacy/corrupt saved entry must not turn the move into copying this
            // app's private files (or deleting them) via a planted file:// or
            // own-provider URI: only managed download-folder files move.
            if (!isManagedUri(context, from)) {
                Log.warn("downloads", "move refused unmanaged uri", flow)
                failed++
                continue
            }
            if (inDestination(from, to)) continue
            val source = withContext(Dispatchers.IO) {
                runCatching { resolver.openInputStream(from) }
                    .onFailure { Log.warn("downloads", "move open failed: ${it::class.simpleName}", flow) }
                    .getOrNull()
            }
            if (source == null) {
                // An open failure alone (revoked grant, SD card unavailable, a null
                // stream) does not prove the file is gone: forgetting it here would
                // silently drop its tracking, let choose() release the old grant
                // (failed == 0), and leave Docs reconcile to delete its entry.
                // Only forget a positively-gone file; anything else counts failed,
                // stays tracked where it was, and keeps the old grant.
                val confirmedGone = withContext(Dispatchers.IO) { positivelyGone(context, from, listings) }
                if (!confirmedGone) {
                    failed++
                    continue
                }
                // A failed Forget persist leaves the entry tracked: count it failed
                // (the student is told via onFailed) and keep going, instead of
                // aborting the whole move or counting it forgotten.
                attempt {
                    withContext(Dispatchers.IO) { core.downloadAction(flow, DownloadAction.Forget(item.uri)) }
                }.onSuccess { gone++ }
                    .onFailure { e ->
                        Log.warn("downloads", "move forget not saved: ${e::class.simpleName}", flow)
                        failed++
                    }
                continue
            }
            val uri = withContext(Dispatchers.IO) {
                runCatching { source.use { stream -> write(to, item.name, item.mime) { stream }.first } }
            }.getOrElse { e ->
                Log.warn("downloads", "move write failed: ${e::class.simpleName}", flow)
                failed++
                continue
            }
            // Bookkeeping before deleting the old file: if the Moved persist fails,
            // the entry still points at the old URI, so keep that file, drop the new
            // copy, and count it failed — never report it moved (onMoved included).
            attempt {
                withContext(Dispatchers.IO) { core.downloadAction(flow, DownloadAction.Moved(from.toString(), uri.toString())) }
            }.onSuccess {
                // The copy landed and bookkeeping points at it, but a refused
                // delete leaves a duplicate in the old folder: count it failed
                // so choose() keeps the old grant and tells the student, instead
                // of releasing the grant over the leftover.
                if (!withContext(Dispatchers.IO) { delete(context, from) }) failed++
                moves[from.toString()] = uri.toString()
                moved++
            }.onFailure { e ->
                Log.warn("downloads", "move not saved: ${e::class.simpleName}", flow)
                withContext(Dispatchers.IO) { delete(context, uri) }
                failed++
            }
        }
        Log.info("downloads", "moved", flow, mapOf("moved" to "$moved", "gone" to "$gone", "failed" to "$failed", "chosen" to "${to != null}"))
        return failed to moves
    }

    /**
     * Whether [uri]'s file is positively gone, as opposed to merely unopenable: the place it
     * lived is still readable and the file is not there. A plain file's parent directory still
     * exists but the file doesn't; a MediaStore query succeeds with no row; a chosen folder's
     * tree root still lists (so its grant and volume are present — a revoked grant or an
     * unmounted SD card fails the listing instead) and the document is not among its children
     * ([write] creates direct children of the root). Any other URI, and any probe failure, is
     * not proof. [listings] caches each tree root's children (null: listing failed) for one
     * move, so a dead grant is probed once, not once per file. Disk/binder: off the main thread.
     */
    private fun positivelyGone(context: Context, uri: Uri, listings: MutableMap<String, Set<String>?>): Boolean {
        val resolver = context.contentResolver
        return runCatching {
            when {
                uri.scheme == "file" -> uri.path?.let { File(it) }?.let { it.parentFile?.isDirectory == true && !it.exists() } ?: false
                uri.authority == MediaStore.AUTHORITY ->
                    resolver.query(uri, arrayOf(MediaStore.MediaColumns._ID), null, null, null)?.use { !it.moveToFirst() } ?: false
                DocumentsContract.isTreeUri(uri) -> {
                    val authority = uri.authority
                    if (authority == null) {
                        false
                    } else {
                        val treeId = DocumentsContract.getTreeDocumentId(uri)
                        val tree = DocumentsContract.buildTreeDocumentUri(authority, treeId)
                        val key = tree.toString()
                        if (key !in listings) {
                            listings[key] = runCatching {
                                val children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, treeId)
                                resolver.query(children, arrayOf(DocumentsContract.Document.COLUMN_DOCUMENT_ID), null, null, null)?.use { c ->
                                    buildSet<String> { while (c.moveToNext()) c.getString(0)?.let(::add) }
                                }
                            }.onFailure { Log.warn("downloads", "move gone check failed: ${it::class.simpleName}") }.getOrNull()
                        }
                        val children = listings[key]
                        children != null && DocumentsContract.getDocumentId(uri) !in children
                    }
                }
                else -> false
            }
        }.onFailure { Log.warn("downloads", "move gone check failed: ${it::class.simpleName}") }.getOrDefault(false)
    }

    private fun write(tree: Uri?, rawName: String, rawMime: String, open: () -> InputStream): Pair<Uri, Long> =
        // The input is opened first and held under use for the whole write: a
        // create/insert/mkdir failure before the copy used to leave the caller's
        // stream (a staged import's file, a move's source) unclosed, one leaked
        // fd per failed save. Opening first also fails before any empty
        // provider document is created for an unreadable source.
        open().use { input -> writeOpened(tree, rawName, rawMime, input) }

    private fun writeOpened(tree: Uri?, rawName: String, rawMime: String, input: InputStream): Pair<Uri, Long> {
        val context = ctx
        val resolver = context.contentResolver
        // Defence at the sink: callers pass a cleaned file name, but a legacy/corrupt saved
        // entry replayed by move() must not turn into a path outside the folder (the API 28
        // branch joins the name onto a directory) or a nameless provider document.
        val name = cleanName(rawName)
        val mime = cleanMime(rawMime)
        if (tree != null) {
            val parent = DocumentsContract.buildDocumentUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree))
            val doc = DocumentsContract.createDocument(resolver, parent, mime, name) ?: error("can't create the file")
            try {
                val bytes = (resolver.openOutputStream(doc) ?: error("can't write the file")).use { input.copyTo(it) }
                return doc to bytes
            } catch (e: Throwable) {
                runCatching { DocumentsContract.deleteDocument(resolver, doc) }
                    .onFailure { Log.warn("downloads", "partial SAF cleanup failed: ${it::class.simpleName}") }
                throw e
            }
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val values = ContentValues().apply {
                put(MediaStore.MediaColumns.DISPLAY_NAME, name)
                put(MediaStore.MediaColumns.MIME_TYPE, mime)
                put(MediaStore.MediaColumns.RELATIVE_PATH, "${Environment.DIRECTORY_DOWNLOADS}/$SUBDIR")
                put(MediaStore.MediaColumns.IS_PENDING, 1)
            }
            val uri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values) ?: error("can't create the file")
            try {
                val bytes = (resolver.openOutputStream(uri) ?: error("can't write the file")).use { input.copyTo(it) }
                // Publishing must land: a silently still-pending file is invisible to the
                // student in Files/Downloads even though the app can open it.
                check(resolver.update(uri, ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }, null, null) == 1) {
                    "can't publish the file"
                }
                return uri to bytes
            } catch (e: Throwable) {
                runCatching { resolver.delete(uri, null, null) }
                    .onFailure { Log.warn("downloads", "partial MediaStore cleanup failed: ${it::class.simpleName}") }
                throw e
            }
        }
        // API 28: no storage permission is declared, so the default folder is the
        // app's own external Downloads (readable/writable without a grant).
        val dir = context.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS)
            ?.let { File(it, SUBDIR) }
            ?.takeIf { (it.isDirectory || it.mkdirs()) && it.canWrite() }
            // getExternalFilesDir is null with no external storage mounted (and
            // its folder may be uncreatable/unwritable); the app-private files
            // dir still lets the save land instead of crashing.
            ?: File(File(context.filesDir, Environment.DIRECTORY_DOWNLOADS), SUBDIR).apply { mkdirs() }
        check(dir.isDirectory) { "can't create the file" }
        var file = File(dir, name)
        var n = 1
        while (file.exists()) file = File(dir, "${name.substringBeforeLast('.')} (${n++})" + (name.substringAfterLast('.', "").takeIf { it.isNotEmpty() }?.let { ".$it" } ?: ""))
        try {
            val bytes = file.outputStream().use { input.copyTo(it) }
            return Uri.fromFile(file) to bytes
        } catch (e: Throwable) {
            if (!file.delete() && file.exists()) Log.warn("downloads", "partial file cleanup failed")
            throw e
        }
    }

    /**
     * True when [uri] can only name a file this app manages in a download folder: a
     * plain file under the app's own Downloads/mitaoemate (or the legacy files/docs,
     * never its index.json), a MediaStore Downloads row, or another provider's
     * document (SAF grant-gated by that provider). Our own providers and every other
     * file:// path are refused, so a corrupt index/saved entry cannot make Docs or a
     * folder move read, copy out or delete this app's private stores.
     */
    internal fun isManagedUri(context: Context, uri: Uri): Boolean = runCatching {
        when (uri.scheme) {
            "file" -> {
                val file = uri.path?.let { File(it).canonicalFile } ?: return@runCatching false
                if (file.name == "index.json" && file.parentFile?.name == "docs") return@runCatching false
                managedRoots(context).any { file.path.startsWith(it.path + File.separator) }
            }
            "content" -> {
                val authority = uri.authority?.lowercase() ?: return@runCatching false
                val own = context.packageName.lowercase()
                authority != own && !authority.startsWith("$own.") &&
                    (authority != MediaStore.AUTHORITY || uri.path.orEmpty().startsWith("/external/downloads/"))
            }
            else -> false
        }
    }.getOrDefault(false)

    /** The plain-file download folders [write]'s API 28 branch can land in. */
    private fun downloadRoots(context: Context): List<File> = listOfNotNull(
        context.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS)?.let { File(it, SUBDIR) },
        File(context.filesDir, "${Environment.DIRECTORY_DOWNLOADS}/$SUBDIR"),
    )

    private fun managedRoots(context: Context): List<File> =
        (downloadRoots(context) + File(context.filesDir, "docs"))
            .mapNotNull { runCatching { it.canonicalFile }.getOrNull() }

    /**
     * A plain file name for the sink: no path, no controls or bidi overrides (a
     * replayed legacy name must not display as another type in Files), no
     * provider-hostile punctuation, never a hidden or bare ".pdf" name, and
     * capped in chars and UTF-8 bytes like `Docs.fileNameOf` — an over-long
     * legacy name otherwise fails every SAF/MediaStore/API 28 write and its
     * folder move can never succeed on retry.
     */
    private fun cleanName(raw: String): String {
        val name = raw.substringAfterLast('/').substringAfterLast('\\').trim()
        if (name.isEmpty() || name == "." || name == "..") return "document"
        val ext = name.substringAfterLast('.', "").lowercase()
            .takeIf { '.' in name && it.isNotEmpty() && it.length <= 5 && it.all(Char::isLetterOrDigit) }
        var base = (if (ext != null) name.substringBeforeLast('.') else name)
            .replace(Regex("""[\\/:*?"<>|\u0000-\u001f\u007f-\u009f\u200e\u200f\u202a-\u202e\u2066-\u2069\ufeff]"""), "_")
            .trim('.', ' ')
            .take(120)
            // Trim before the surrogate drop: trimming ". " off
            // "...<high surrogate>. " after it would leave the lone
            // surrogate as the name's last char.
            .trimEnd('.', ' ')
            .dropLastWhile { it.isHighSurrogate() }
        while (base.encodeToByteArray().size > 180) {
            base = base.dropLast(1).trimEnd('.', ' ').dropLastWhile { it.isHighSurrogate() }
        }
        if (base.isEmpty()) base = "document"
        return base + (ext?.let { ".$it" } ?: "")
    }

    /** A plain type/subtype for the sink: parameters, wildcards and controls never reach a provider. */
    private fun cleanMime(raw: String): String = raw.substringBefore(';').trim().lowercase()
        .takeIf { it.matches(Regex("""[a-z0-9][a-z0-9!#$&^_.+\-]*/[a-z0-9][a-z0-9!#$&^_.+\-]*""")) }
        ?: "application/octet-stream"

    /**
     * Deletes [uri]'s file; true when the provider/file actually removed it. A
     * silent false/0 (permission gone, provider refused) used to read as success:
     * a folder move then released the old grant over a duplicate left behind,
     * and a just-written file whose bookkeeping failed stayed orphaned with no
     * trace beyond reconcile re-adding it.
     */
    private fun delete(context: Context, uri: Uri): Boolean {
        if (!isManagedUri(context, uri)) {
            Log.warn("downloads", "delete refused unmanaged uri")
            return false
        }
        val deleted = runCatching {
            when {
                uri.scheme == "file" -> uri.path?.let { path -> File(path).let { it.delete() || !it.exists() } } ?: false
                DocumentsContract.isDocumentUri(context, uri) && uri.authority != MediaStore.AUTHORITY -> DocumentsContract.deleteDocument(context.contentResolver, uri)
                else -> context.contentResolver.delete(uri, null, null) > 0
            }
        }.onFailure { Log.warn("downloads", "delete failed: ${it::class.simpleName}") }.getOrDefault(false)
        if (!deleted) Log.warn("downloads", "delete did not remove the file")
        return deleted
    }

    /**
     * Remembers the just-written [uri] as saved. If the persist fails it throws (the
     * save caller sees the failure, and nothing is logged or registered as
     * saved) and the untracked file is dropped instead of orphaned, mirroring
     * `Docs.register`.
     */
    private suspend fun record(uri: Uri, name: String, mime: String, flow: String): Int {
        try {
            val core = AppCore.await()
            // NonCancellable once the persist starts, as in Docs.register: cancellation
            // delivered after Rust saved the entry must not delete the tracked file.
            withContext(NonCancellable + Dispatchers.IO) {
                core.downloadAction(flow, DownloadAction.Saved(name, uri.toString(), mime))
            }
            // The count is log-only: its failure (or the caller's cancellation) after
            // the entry landed must not drop the file the bookkeeping now points at.
            return attempt {
                withContext(NonCancellable + Dispatchers.IO) { core.downloadsSavedList(flow).size }
            }.getOrDefault(-1)
        } catch (e: Exception) {
            // NonCancellable: when [e] is the caller's cancellation, a plain withContext
            // would throw before deleting and orphan the untracked file.
            app?.let { context -> withContext(NonCancellable + Dispatchers.IO) { delete(context, uri) } }
            throw e
        }
    }
}
