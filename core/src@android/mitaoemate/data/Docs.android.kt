package mitaoemate.data

import android.app.DownloadManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import android.webkit.MimeTypeMap
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import java.io.File
import java.io.FilterInputStream
import java.io.InputStream
import java.util.UUID
import java.util.concurrent.atomic.AtomicReference
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.async
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import mitaoemate.core.Doc
import mitaoemate.core.DownloadFolder
import mitaoemate.core.DocAction
import mitaoemate.core.FileLink
import mitaoemate.core.FolderFile
import mitaoemate.core.Header
import mitaoemate.core.HttpRequest
import mitaoemate.observability.Log
import mitaoemate.observability.flow

/** A shared or picked file over [Docs.MAX_IMPORT_BYTES]: the import is aborted and its partial copy deleted. */
class DocImportTooLargeException : IllegalStateException("file exceeds ${Docs.MAX_IMPORT_BYTES} bytes")

/** A shared or opened file whose type is outside the manifest's spreadsheet/PDF/image list: nothing is copied. */
class DocImportUnsupportedException : IllegalStateException("shared file type is not a spreadsheet, PDF or image")

/**
 * A shared or picked file whose bytes [Docs.stageImport] has already copied into app-private
 * staging, waiting for [Docs.importStaged] to save it into the download folder and Docs. The
 * staging copy is what survives process death: the temporary URI grant a share arrives with
 * does not, and saving can wait indefinitely (the first-save folder prompt, the downloads lock,
 * core start), so the bytes are secured first and the grant is never held across those waits.
 */
class StagedDocImport internal constructor(
    internal val id: String,
    internal val fileName: String,
    internal val mime: String?,
    internal val readyFile: File,
    internal val metaFile: File,
    internal val sourceUri: Uri?,
    internal val persistableTaken: Boolean,
)

actual object Docs : DocLibrary() {
    /** Safety re-check interval in case an OEM removes a cancelled download without broadcasting. */
    private const val DOWNLOAD_RECHECK_MS = 30_000L

    /**
     * Largest file [import] copies into Docs (50 MiB). A share intent is another app's say-so,
     * so an unbounded copy could fill the download folder; ERP downloads are not capped here.
     */
    const val MAX_IMPORT_BYTES = 50L * 1024 * 1024

    /** Largest file [readBytes] loads whole for the image/text viewers (64 MiB). */
    private const val MAX_READ_BYTES = 64L * 1024 * 1024

    private var app: Context? = null

    private val ctx: Context get() = checkNotNull(app) { "Docs.init not called" }

    /**
     * Staged imports this process is staging or saving right now, by id. [resumeStagedImports]
     * skips these: a recreated activity in the same process must not sweep up a file a live
     * import is still copying or about to save, and import it a second time. A claim is held
     * from [stageImport] until [importStaged] finishes with the file either way.
     */
    private val stagedActive = mutableSetOf<String>()

    /** One resume sweep at a time, so two activity recreations cannot import the same staged file. */
    private val resumeLock = Mutex()

    /**
     * Starts loading the index from Rust off the main thread and resumes ERP downloads still
     * to copy; later calls do nothing.
     */
    @Synchronized
    fun init(context: Context) {
        if (app != null) return
        val ctx = context.applicationContext
        Downloads.init(ctx)
        // Docs follow their files when the student picks another folder.
        // Awaited by Downloads before the move counts as done (reconcile
        // defers meanwhile): firing this off in the scope let a Docs open
        // during a long move reconcile the new folder against the old URIs
        // and drop every moved entry before the remap landed.
        Downloads.onMoved = { moves ->
            // Files already moved; a failed remap persist leaves the old URIs in the
            // index for reconcile to catch up, so log it instead of failing the move.
            attempt { act("docs.remap", DocAction.Remap(moves)) }
                .onFailure { Log.warn("docs", "remap not saved: ${it::class.simpleName}") }
        }
        app = ctx
        scope.launch {
            load { Settings.load(ctx) }
            attempt {
                val pending = flow("docs.resume") { f -> AppCore.await().docsDownloadsPending(f) }
                pending.forEach { watch(ctx, it.id, it.name, it.source) }
            }
        }
    }

    /** Where [doc]'s file is; null while still being migrated from app storage. */
    fun uriOf(doc: Doc): Uri? = doc.uri?.let(Uri::parse)

    /**
     * True when an own-provider [path] names a file under the share/docs roots
     * and is not the Docs index. Judged on the normalized segments, not the
     * raw spelling: the provider collapses empty and "." segments when it
     * resolves the path, so "/docs//index.json", "/docs/./index.json" and
     * "/docs/index.json/" are the index itself however they are spelled, and
     * an exact-string exclusion let all three through.
     */
    private fun ownStagedPath(path: String): Boolean {
        val segments = path.split('/').filter { it.isNotEmpty() }
        return segments.size >= 2 && segments[0] in setOf("share", "docs") &&
            segments.none { it == "." || it == ".." } &&
            segments.joinToString("/") != "docs/index.json"
    }

    /**
     * [doc]'s content URI in the download folder, shared as is; a plain file (Android 9 and older,
     * when the public Downloads wasn't writable) goes through the app's FileProvider instead.
     * Null while the document is still being moved there from app storage.
     * Throws [IllegalArgumentException] for a plain file outside every
     * FileProvider root (API 28 public Downloads): callers catch exactly
     * that and stage a copy under `cache/share` instead.
     */
    fun shareableUriOf(context: Context, doc: Doc): Uri? = uriOf(doc)?.let { uri ->
        // A doc record must never turn into a grant on this app's private stores:
        // our own providers are allowlisted to the share/docs roots only (the logs root,
        // any other root, and any ".." segment are refused), whatever the index says,
        // and authority matching is case-insensitive. A student's doc in Downloads
        // (content://) or a staged/docs file through the provider still shares.
        val own = context.packageName.lowercase()
        val authority = uri.authority?.lowercase()
        var ownAllowed = false
        if (authority == own || authority?.startsWith("$own.") == true) {
            val path = uri.path.orEmpty()
            // Never the index itself: files/docs/index.json sits under the docs root.
            val allowed = uri.scheme == "content" && ownStagedPath(path)
            if (!allowed) return@let null
            ownAllowed = true
        }
        if (uri.scheme != "file" && uri.scheme != "content") return@let null
        // The same managed-file gate the viewers use ([fileOf]): without it a
        // corrupt index entry naming any other content URI this app can read
        // (a MediaStore row outside Downloads, another provider's document it
        // holds a grant for) was handed out with a read grant by the share/open
        // intents, even though opening it in Docs was refused. A plain file
        // staged under cache/share (the FileProvider's share root) still shares.
        if (!ownAllowed && !Downloads.isManagedUri(context, uri)) {
            val stagedShare = uri.scheme == "file" && uri.path?.let { path ->
                runCatching {
                    val file = File(path).canonicalFile
                    val root = File(context.cacheDir, "share").canonicalFile
                    file.path.startsWith(root.path + File.separator)
                }.getOrDefault(false)
            } == true
            if (!stagedShare) return@let null
        }
        val path = uri.path
        if (uri.scheme == "file" && path != null) {
            FileProvider.getUriForFile(context, "${context.packageName}.logs", File(path))
        } else {
            uri
        }
    }

    override fun pathOf(doc: Doc): String? = shareableUriOf(ctx, doc)?.toString()

    override fun mimeOf(fileName: String, fallback: String?): String =
        MimeTypeMap.getSingleton().getMimeTypeFromExtension(fileName.substringAfterLast('.', "").lowercase()) ?: fallback ?: "application/octet-stream"

    // A MIME may arrive with parameters or upper case ("Application/PDF; charset=binary");
    // MimeTypeMap knows only the bare lowercase type (as iOS already normalizes).
    override fun extensionOf(mime: String): String? =
        MimeTypeMap.getSingleton().getExtensionFromMimeType(mime.substringBefore(';').trim().lowercase())

    override suspend fun deleteFile(uri: String) {
        Downloads.delete(Uri.parse(uri))
    }

    override fun listFiles(): List<FolderFile>? = Downloads.list()

    override fun folderMoving(): Boolean = Downloads.moving

    /**
     * [doc]'s file URI, refused unless it names a managed download-folder file
     * ([Downloads.isManagedUri]) or this app's staged/docs provider roots: a corrupt
     * index entry pointing at a private file or own-provider path must not turn the
     * viewers into a read of the app's own stores, as [shareableUriOf] already refuses
     * for sharing.
     */
    private fun fileOf(doc: Doc): Uri {
        val uri = uriOf(doc) ?: error("not in the download folder yet")
        val own = ctx.packageName.lowercase()
        val authority = uri.authority?.lowercase()
        val path = uri.path.orEmpty()
        val ownStaged = uri.scheme == "content" &&
            (authority == own || authority?.startsWith("$own.") == true) &&
            ownStagedPath(path)
        if (!ownStaged && !Downloads.isManagedUri(ctx, uri)) error("can't open the file")
        return uri
    }

    override fun exists(doc: Doc): Boolean =
        runCatching { Downloads.exists(fileOf(doc)) }.getOrDefault(false)

    fun open(doc: Doc): ParcelFileDescriptor =
        ctx.contentResolver.openFileDescriptor(fileOf(doc), "r") ?: error("can't open the file")

    override fun readBytes(doc: Doc): ByteArray =
        (ctx.contentResolver.openInputStream(fileOf(doc)) ?: error("can't open the file")).use { input ->
            // Bounded: reconcile can add any file the student drops in the folder, and an
            // unbounded read of a huge image/text would OOM the viewer instead of failing it.
            BoundedInputStream(input, MAX_READ_BYTES) { IllegalStateException("file too large to open") }.readBytes()
        }

    /**
     * Runs [block] on a temporary copy of [doc] in the cache, for APIs that need a [File] (a zip
     * reader); the copy is deleted after.
     */
    fun <T> withFile(doc: Doc, block: (File) -> T): T {
        // fileNameOf, not the raw index name: a folder-reconciled name can be long enough
        // (or carry separators/controls) to make the cache copy uncreatable.
        val tmp = File(File(ctx.cacheDir, "docs").apply { mkdirs() }, "${UUID.randomUUID()}-${fileNameOf(doc.file, null)}")
        try {
            // Bounded like readBytes: reconcile can add any size file the student drops
            // in the folder, and an unbounded cache copy would fill the disk first.
            (ctx.contentResolver.openInputStream(fileOf(doc)) ?: error("can't open the file")).use { input ->
                BoundedInputStream(input, MAX_READ_BYTES) { IllegalStateException("file too large to open") }
                    .use { bounded -> tmp.outputStream().use(bounded::copyTo) }
            }
            return block(tmp)
        } finally {
            tmp.delete()
        }
    }

    override suspend fun save(name: String, mime: String?, bytes: ByteArray, source: String, id: String?, flow: String?): Doc =
        add(name, mime, source, id, flow, bytes.size.toLong()) { bytes.inputStream() }

    suspend fun save(name: String, mime: String?, file: File, source: String, id: String? = null, flow: String? = null): Doc =
        add(name, mime, source, id, flow, file.length()) { file.inputStream() }

    /**
     * Copies [uri] into Docs. By default only the manifest's shared types (spreadsheets, PDF,
     * images) are accepted: an explicit SEND/VIEW intent naming MainActivity bypasses the
     * manifest filter, so the type is re-validated here, before any bytes are copied, whatever
     * route the file arrived by. The Docs picker passes [restrictToSharedTypes] false — the
     * student picked the file themselves, and the picker also offers text, JSON and XML.
     *
     * Our own providers' URIs are refused whatever [restrictToSharedTypes] says, before the
     * resolver is touched: same-UID reads of e.g. content://<package>.logs/... need no grant,
     * so an explicit intent from another app naming a guessed log/doc/share path would otherwise
     * copy that private file into the download folder and Docs. Nothing legitimate imports one —
     * the picker cannot offer our FileProvider, and a doc already here needs no re-import.
     * MainActivity.received refuses these silently first; this is the defence at the copy sink.
     */
    suspend fun import(context: Context, uri: Uri, flow: String? = null, restrictToSharedTypes: Boolean = true): Doc =
        importStaged(context, stageImport(context, uri, restrictToSharedTypes), flow)

    /**
     * Validates [uri] exactly as [import] documents, then copies its bytes at once into
     * app-private staging and returns the staged file for [importStaged]. Copying promptly is
     * the point: a share's read grant is temporary — it dies with the process (and a recreated
     * activity is not handed the share again) — while saving into Docs can wait on the
     * first-save folder prompt, the downloads lock and core start. Staging first means none of
     * those waits, nor the rest of a SEND_MULTIPLE batch queued ahead of this file, is spent
     * holding a grant that process death would revoke; a staged file left behind by a death is
     * finished by [resumeStagedImports] on a later launch. When the sender offered a persistable
     * grant (a document picker does; most shares do not) it is taken before copying and released
     * by [importStaged], so even a death mid-copy can be retried from the source URI; when none
     * was offered, taking it throws and the immediate copy is the only protection, as it must be.
     * The copy is counted as it streams (never held whole in memory): past [MAX_IMPORT_BYTES]
     * the read throws, the partial staging copy is deleted and nothing is registered.
     */
    suspend fun stageImport(context: Context, uri: Uri, restrictToSharedTypes: Boolean = true): StagedDocImport {
        // Only another app's content URIs, refused at the sink whatever route the file
        // arrived by (as [resumeStagedImports] already requires of a staged source): a
        // file:// path could point into this app's own private files.
        require(uri.scheme == "content") { "only content URIs can be imported" }
        // Authority and host both, lowercased: userinfo/port tricks hide in one or the other.
        val own = context.packageName.lowercase()
        val authority = uri.authority?.lowercase()
        val host = uri.host?.lowercase()
        require(
            authority != own && authority?.startsWith("$own.") != true &&
                host != own && host?.startsWith("$own.") != true
        ) { "own provider URI cannot be imported" }
        val resolver = context.contentResolver
        val (display, mime) = withContext(Dispatchers.IO) {
            val name = resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
                ?.use { c ->
                    // A provider may answer without the column, or with a null/blank name:
                    // fall back instead of failing the import on the cursor shape.
                    val column = c.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                    if (column >= 0 && c.moveToFirst()) c.getString(column)?.takeIf { it.isNotBlank() } else null
                }
                ?: "Document"
            name to resolver.getType(uri)
        }
        if (restrictToSharedTypes && !isSharedDocType(display, mime)) throw DocImportUnsupportedException()
        val fileName = fileNameOf(display, mime)
        val id = UUID.randomUUID().toString()
        // Honour the claim: proceeding on a failed one would write over the
        // staging files of the import that already owns this id.
        check(claimStaged(id)) { "can't stage the file" }
        val dir = stagingDir(context)
        val meta = File(dir, "$id.meta")
        val part = File(dir, "$id.part")
        val ready = File(dir, "$id.ready")
        var staged: StagedDocImport? = null
        try {
            // Best effort, after validation so a refused file never consumes a persisted-grant
            // slot: only a grant the sender marked persistable can be taken, anything else
            // throws here. Off the main thread: it is a binder call to another app.
            // NonCancellable, briefly: a cancellation landing after the grant is taken but
            // before its result returns would leak the persisted-grant slot with no sidecar
            // naming it for resume to release.
            val persistableTaken = withContext(NonCancellable + Dispatchers.IO) {
                runCatching {
                    resolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
                }.isSuccess
            }
            // The MIME is provider say-so and lands in the sidecar: cap it there.
            val created = StagedDocImport(id, fileName, mime?.take(128), ready, meta, uri, persistableTaken)
            staged = created
            withContext(Dispatchers.IO) {
                dir.mkdirs()
                // The sidecar first, written whole then renamed: a death during the copy
                // leaves enough to retry it from the source (persistable grant permitting)
                // or to clean up, never an anonymous blob or a half-written sidecar naming
                // a truncated source URI.
                val metaTmp = File(dir, "$id.meta.tmp")
                metaTmp.writeText(stagedMeta(created))
                check(metaTmp.renameTo(meta)) { "can't stage the file" }
                BoundedInputStream(resolver.openInputStream(uri) ?: error("can't read the file"), MAX_IMPORT_BYTES)
                    .use { input -> part.outputStream().use(input::copyTo) }
                // Only a complete copy is renamed ready; resume imports .ready files as they are
                // and treats a lone .part as the interrupted copy it is.
                check(part.renameTo(ready)) { "can't stage the file" }
            }
            return created
        } catch (e: CancellationException) {
            // The caller went away (its screen left composition), not the file: keep the
            // sidecar, partial copy and any persistable grant for [resumeStagedImports],
            // exactly as process death would. Only the claim is given back. If the
            // cancellation landed before the sidecar rename, write it now — without it
            // resume would sweep the partial copy as an orphan and leak the grant.
            staged?.let { created ->
                withContext(NonCancellable + Dispatchers.IO) {
                    runCatching {
                        if (!meta.isFile) {
                            dir.mkdirs()
                            meta.writeText(stagedMeta(created))
                        }
                    }.onFailure { Log.warn("docs", "staged sidecar not kept: ${it::class.simpleName}") }
                }
            }
            unclaimStaged(id)
            throw e
        } catch (e: Exception) {
            // A failure this process saw is terminal (too large, unreadable, grant already gone):
            // leave nothing for resume to retry. Process death runs no catch, which is exactly
            // the case the staged files are kept for.
            withContext(NonCancellable + Dispatchers.IO) {
                part.delete(); ready.delete(); meta.delete(); File(dir, "$id.meta.tmp").delete()
            }
            staged?.let { releasePersistable(context, it) }
            unclaimStaged(id)
            throw e
        }
    }

    /**
     * Saves a [stageImport]ed file into the download folder and registers it in Docs, then
     * deletes the staging copy and releases any persistable grant. A failure seen here is
     * terminal — staging is deleted, not left for resume — while process death during the save
     * (folder prompt unanswered, say), or the caller being cancelled while it waits, leaves
     * the staged file for [resumeStagedImports].
     */
    suspend fun importStaged(context: Context, staged: StagedDocImport, flow: String? = null): Doc {
        try {
            val (dest, size) = Downloads.saveStream(staged.fileName, mimeOf(staged.fileName, staged.mime), flow) {
                staged.readyFile.inputStream()
            }
            // The bytes are in the download folder now, so the staging copy goes before
            // registering: a death during register leaves an orphan file there, which Docs'
            // reconcile re-adds, instead of a staged copy resume would import a second time.
            // NonCancellable: cancellation between the save landing and this delete
            // would leave the staging copy for resume to import a second time.
            withContext(NonCancellable + Dispatchers.IO) { staged.readyFile.delete(); staged.metaFile.delete() }
            return register(dest.toString(), staged.fileName, size, "import", null, flow)
        } catch (e: CancellationException) {
            // Caller gone while waiting (folder prompt, downloads lock): the staged copy
            // stays for resume instead of being deleted as if the file had failed. If the
            // save had already landed, staging is already deleted above and reconcile
            // owns the orphan, as with process death.
            throw e
        } catch (e: Exception) {
            withContext(NonCancellable + Dispatchers.IO) { staged.readyFile.delete(); staged.metaFile.delete() }
            throw e
        } finally {
            releasePersistable(context, staged)
            unclaimStaged(staged.id)
        }
    }

    /**
     * Finishes staged imports a previous process left behind (killed mid-copy, or at the folder
     * prompt, or before registering): each complete staging copy is saved into Docs, and an
     * interrupted copy is retried from its source URI when its grant survived (persistable) and
     * dropped when it did not. Returns how many files landed in Docs, for a toast — never a
     * navigation: by the time this runs the share is long past. Staged files this process is
     * actively importing are skipped, as is the whole sweep while the download folder is still
     * unasked: relaunching for an unrelated reason must not spring the folder prompt for a file
     * shared days ago, so those stay staged until a folder has been chosen some other way.
     */
    suspend fun resumeStagedImports(context: Context): Int = resumeLock.withLock {
        val appContext = context.applicationContext
        // Throwable, not attempt's Exception: the settings gate poisons with
        // whatever its initializer threw (a native-load Error included), and
        // that escaping here skipped the whole sweep — and the caller's toast
        // handling, whose attempt is Exception-only too. Degrade to the boot
        // default below instead: Unasked returns 0 and the staged files wait
        // for a later launch. Cancellation still cancels.
        try {
            Settings.ensureLoaded(appContext)
        } catch (e: CancellationException) {
            throw e
        } catch (_: Throwable) {
        }
        // The index load syncs AppStore, so the folder setting read below is the saved one,
        // not the boot default a cold start would otherwise judge by.
        attempt { loaded() }
        if (Settings.current.downloadFolder == DownloadFolder.Unasked) return@withLock 0
        val dir = stagingDir(appContext)
        val metas = withContext(Dispatchers.IO) {
            val files = dir.listFiles().orEmpty()
            // Orphans with no sidecar (a death between the sidecar rename and the copy, or
            // a leftover .meta.tmp) name nothing resume can finish: drop them, unless this
            // process is staging that id right now (its claim says so).
            val known = files.filter { it.name.endsWith(".meta") }
                .map { it.name.removeSuffix(".meta") }.toSet()
            files.filter { file ->
                val orphanId = listOf(".part", ".ready", ".meta.tmp")
                    .firstOrNull { file.name.endsWith(it) }?.let { file.name.removeSuffix(it) }
                orphanId != null && (file.name.endsWith(".meta.tmp") || orphanId !in known)
            }.forEach { orphan ->
                // The full id the suffix was stripped from, not up to the
                // first dot: claiming a shorter id could delete a file
                // whose real id a live import holds.
                val orphanId = listOf(".part", ".ready", ".meta.tmp")
                    .firstOrNull { orphan.name.endsWith(it) }?.let { orphan.name.removeSuffix(it) }
                    ?: return@forEach
                if (claimStaged(orphanId)) {
                    orphan.delete()
                    unclaimStaged(orphanId)
                }
            }
            // Oldest first, so a batch interrupted mid-way finishes in share order.
            files.filter { it.name.endsWith(".meta") }
                .sortedWith(compareBy({ it.lastModified() }, { it.name }))
        }
        var added = 0
        // The claim held for the meta being finished, given back in the
        // finally below however the sweep ends: attempt rethrows the
        // caller's cancellation (an activity recreation mid-sweep), and
        // a claim leaked that way made every later sweep in this process
        // skip that staged file as if a live import still owned it.
        var claimedId: String? = null
        try {
            for (meta in metas) {
                val id = meta.name.removeSuffix(".meta")
                if (!claimStaged(id)) continue
                claimedId = id
                val staged = attempt { readStagedMeta(appContext, id, meta) }.getOrNull()
                if (staged == null) {
                    // An unreadable sidecar names nothing resume can finish; drop it and
                    // its copy — but first give back any persistable grant its lines
                    // still name, or that slot leaks for good (persisted grants are
                    // capped per app, and nothing else will ever name this source).
                    withContext(Dispatchers.IO) {
                        runCatching {
                            if (meta.length() <= 64 * 1024) {
                                val lines = meta.readText().lines()
                                if (lines.getOrNull(3) == "1") {
                                    lines.getOrNull(2)?.takeIf { it.isNotBlank() }
                                        ?.let { releasePersistableGrant(appContext, Uri.parse(it), exceptId = id) }
                                }
                            }
                        }
                        File(dir, "$id.part").delete(); File(dir, "$id.ready").delete(); meta.delete()
                    }
                    unclaimStaged(id)
                    continue
                }
                // importStaged unclaims and releases the grant; the retry path below hands it a
                // completed staging copy, or cleans up itself when the source is gone for good.
                val ready = attempt {
                    if (withContext(Dispatchers.IO) { staged.readyFile.isFile }) {
                        staged
                    } else {
                        val uri = staged.sourceUri ?: error("no source to retry")
                        val own = appContext.packageName.lowercase()
                        val authority = uri.authority?.lowercase()
                        val host = uri.host?.lowercase()
                        check(
                            uri.scheme == "content" && authority != own && authority?.startsWith("$own.") != true &&
                                host != own && host?.startsWith("$own.") != true,
                        ) { "staged source is not importable" }
                        val part = File(dir, "$id.part")
                        withContext(Dispatchers.IO) {
                            BoundedInputStream(
                                appContext.contentResolver.openInputStream(uri) ?: error("can't read the file"),
                                MAX_IMPORT_BYTES,
                            ).use { input -> part.outputStream().use(input::copyTo) }
                            check(part.renameTo(staged.readyFile)) { "can't stage the file" }
                        }
                        staged
                    }
                }.getOrNull()
                if (ready == null) {
                    Log.warn("docs", "staged import source gone, dropped")
                    withContext(Dispatchers.IO) { File(dir, "$id.part").delete(); staged.readyFile.delete(); meta.delete() }
                    releasePersistable(appContext, staged)
                    unclaimStaged(id)
                    continue
                }
                attempt { flow("docs.import.resume") { f -> importStaged(appContext, ready, f) } }
                    .onSuccess { added++ }
                    .onFailure { Log.warn("docs", "staged import resume failed: ${it::class.simpleName}") }
            }
        } finally {
            claimedId?.let(::unclaimStaged)
        }
        if (added > 0) Log.info("docs", "staged imports resumed", fields = mapOf("added" to "$added"))
        added
    }

    private fun stagingDir(context: Context): File = File(context.applicationContext.filesDir, "docs-import-staging")

    /** True when this process was not already staging or saving [id]; the caller then owns it. */
    private fun claimStaged(id: String): Boolean = synchronized(stagedActive) { stagedActive.add(id) }

    private fun unclaimStaged(id: String) {
        synchronized(stagedActive) { stagedActive.remove(id) }
    }

    private fun releasePersistable(context: Context, staged: StagedDocImport) {
        if (!staged.persistableTaken) return
        val uri = staged.sourceUri ?: return
        releasePersistableGrant(context, uri, exceptId = staged.id)
    }

    /**
     * Releases [uri]'s persistable read grant, unless another staged import's
     * sidecar still names the same source with a grant taken: taking the same
     * URI twice is one grant, so the first import to finish releasing it would
     * strand the second one's resume-after-death retry (its sidecar claims a
     * grant that is gone). The last sidecar to go releases it.
     */
    private fun releasePersistableGrant(context: Context, uri: Uri, exceptId: String) {
        val stillNeeded = runCatching {
            stagingDir(context).listFiles().orEmpty()
                .filter { it.name.endsWith(".meta") && it.name != "$exceptId.meta" && it.length() <= 64 * 1024 }
                .any { meta ->
                    val lines = runCatching { meta.readText().lines() }.getOrNull()
                    lines?.getOrNull(3) == "1" && lines.getOrNull(2) == uri.toString()
                }
        }.getOrDefault(false)
        if (stillNeeded) return
        runCatching {
            context.applicationContext.contentResolver.releasePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }.onFailure { Log.warn("docs", "release import permission failed: ${it::class.simpleName}") }
    }

    /** The sidecar: file name, MIME, source URI and persistable flag, one per line. */
    private fun stagedMeta(staged: StagedDocImport): String = listOf(
        staged.fileName,
        staged.mime.orEmpty().replace('\n', ' ').replace('\r', ' '),
        staged.sourceUri?.toString().orEmpty(),
        if (staged.persistableTaken) "1" else "0",
    ).joinToString("\n")

    private suspend fun readStagedMeta(context: Context, id: String, meta: File): StagedDocImport {
        val lines = withContext(Dispatchers.IO) {
            // The sidecar is four short lines; anything huge is not one resume wrote.
            check(meta.length() <= 64 * 1024) { "staged meta too large" }
            meta.readText().lines()
        }
        val fileName = lines.getOrElse(0) { "" }.takeIf { it.isNotBlank() } ?: error("staged meta has no name")
        return StagedDocImport(
            id,
            // Re-cleaned on the way in: the sidecar is app-private, but a name is a path segment
            // in the download folder and is never trusted raw.
            fileNameOf(fileName, lines.getOrNull(1)?.take(128)?.takeIf { it.isNotBlank() }),
            lines.getOrNull(1)?.take(128)?.takeIf { it.isNotBlank() },
            File(stagingDir(context), "$id.ready"),
            meta,
            lines.getOrNull(2)?.takeIf { it.isNotBlank() }?.let(Uri::parse),
            lines.getOrNull(3) == "1",
        )
    }

    /**
     * The document [id] from Docs when [reuse] and its file is still there (second: true), else
     * [fetch]ed by Rust to a temporary file and saved as [id] named [name], replacing any old copy
     * so app-fetched files open offline later. The temporary file is deleted once saved.
     */
    suspend fun keep(id: String, source: String, flow: String, name: String, mime: String?, reuse: Boolean = true, fetch: suspend () -> File): Pair<Doc, Boolean> {
        if (reuse) kept(id)?.let { return it to true }
        val file = fetch()
        return try {
            save(name, mime, file, source, id, flow) to false
        } finally {
            withContext(NonCancellable + Dispatchers.IO) { file.delete() }
        }
    }

    /**
     * The app's own no-redirect transport fetches the file (as on iOS), [fetchDoc] following
     * redirects by hand so the ERP cookie is re-gated at every hop. DownloadManager must not:
     * it re-sends request headers across its redirect hops, leaking the session to whatever
     * host a redirect names. The partial file sits in the cache and goes once saved, so a
     * stopped download leaves nothing in the app's storage.
     */
    override suspend fun download(id: String, source: String, flow: String, reuse: Boolean, link: suspend () -> FileLink): Pair<Doc, Boolean> =
        download(ctx, id, source, flow, reuse, link)

    suspend fun download(context: Context, id: String, source: String, flow: String, reuse: Boolean, link: suspend () -> FileLink): Pair<Doc, Boolean> {
        if (reuse) kept(id)?.let { return it to true }
        val l = link()
        Log.info("docs", "download started", flow, mapOf("source" to source))
        return fetchAndSave(context, l.url, l.cookie, l.name, l.mime, source, id, flow) to false
    }

    /**
     * A download the ERP WebView asked for: [url] fetched in-process like [download], never
     * through DownloadManager — it re-sends the headers it was given across its own redirect
     * hops, so a [cookie]/[referer] gated to ERP for the first URL would still ride to
     * whatever host a redirect names. Here [fetchDoc] follows redirects by hand over the
     * no-redirect transport and re-gates both at every hop ([erpRefererFor] latches the
     * referer to an ERP start, as [fetchDoc] latches the cookie), and [blocked] is
     * re-checked before every hop is sent, so a redirect onto a refused route throws
     * [DocDownloadBlockedException] unfetched. Saved as "$source:$name", replacing an
     * earlier download of the same name, as the DownloadManager watch did; no system
     * progress notification, and a process death mid-download loses it (the partial file
     * sits in the cache).
     */
    suspend fun downloadUrl(
        context: Context,
        url: String,
        cookie: String,
        referer: String?,
        userAgent: String?,
        name: String,
        mime: String?,
        source: String,
        flow: String?,
        blocked: (String) -> Boolean,
    ): Doc = fetchAndSave(context, url, cookie, name, mime, source, "$source:$name", flow, blocked) { hop ->
        buildList {
            erpRefererFor(url, hop, referer)?.let { add(Header("Referer", it)) }
            userAgent?.takeIf { it.isNotEmpty() }?.let { add(Header("User-Agent", it)) }
        }
    }

    /**
     * [url]'s file into Docs as [id]: fetched hop by hop ([fetchDoc] over the no-redirect
     * transport, the cookie re-gated at every hop, [extraHeaders] adding a hop's own
     * headers, [blocked] hops refused before they are sent) to a temporary cache file, then
     * [save]d. The temporary file goes once saved, so a stopped download leaves nothing in
     * the app's storage. Runs on [scope], so it finishes even if the caller's screen goes.
     */
    private suspend fun fetchAndSave(
        context: Context,
        url: String,
        cookie: String,
        name: String,
        mime: String?,
        source: String,
        id: String,
        flow: String?,
        blocked: (String) -> Boolean = { false },
        extraHeaders: (hop: String) -> List<Header> = { emptyList() },
    ): Doc {
        AppCore.await()
        val net = checkNotNull(AppCore.net)
        return scope.async {
            val tmp = File(File(context.cacheDir, "docs").apply { mkdirs() }, "${UUID.randomUUID()}-download")
            try {
                val status = fetchDoc(url, cookie) { hop, hopCookie ->
                    if (blocked(hop)) throw DocDownloadBlockedException()
                    // A redirect may name any scheme; only web hops are ever fetched.
                    check(hop.startsWith("https://", ignoreCase = true) || hop.startsWith("http://", ignoreCase = true)) { "Download failed" }
                    val headers = buildList {
                        hopCookie?.let { add(Header("Cookie", it)) }
                        addAll(extraHeaders(hop))
                    }
                    val answer = net.httpSend(HttpRequest("GET", hop, headers, ByteArray(0), timeoutMs = 0u, connectTimeoutMs = 0u, downloadTo = tmp.path))
                    DocHop(answer.status.toInt(), answer.headers.firstOrNull { it.name.equals("location", ignoreCase = true) }?.value)
                }
                check(status == 200) { "Download failed" }
                save(name, mime, tmp, source, id, flow)
            } finally {
                withContext(Dispatchers.IO) { tmp.delete() }
            }
        }.await()
    }

    private class Finished(val name: String, val size: Long)

    private fun queryDownload(manager: DownloadManager, downloadId: Long): Triple<Int, Int, Finished>? =
        manager.query(DownloadManager.Query().setFilterById(downloadId))?.use { c ->
            if (!c.moveToFirst()) return@use null
            fun text(column: String) = c.getString(c.getColumnIndexOrThrow(column)).orEmpty()
            Triple(
                c.getInt(c.getColumnIndexOrThrow(DownloadManager.COLUMN_STATUS)),
                c.getInt(c.getColumnIndexOrThrow(DownloadManager.COLUMN_REASON)),
                Finished(Uri.parse(text(DownloadManager.COLUMN_LOCAL_URI)).lastPathSegment.orEmpty(), c.getLong(c.getColumnIndexOrThrow(DownloadManager.COLUMN_TOTAL_SIZE_BYTES))),
            )
        }

    private suspend fun finished(context: Context, manager: DownloadManager, downloadId: Long): Finished {
        val appContext = context.applicationContext
        val signalRef = AtomicReference(CompletableDeferred<Unit>())
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(c: Context?, intent: Intent?) {
                if (intent?.getLongExtra(DownloadManager.EXTRA_DOWNLOAD_ID, -1L) == downloadId) {
                    signalRef.get().complete(Unit)
                }
            }
        }
        ContextCompat.registerReceiver(
            appContext,
            receiver,
            IntentFilter(DownloadManager.ACTION_DOWNLOAD_COMPLETE),
            ContextCompat.RECEIVER_EXPORTED,
        )
        try {
            while (true) {
                val next = CompletableDeferred<Unit>()
                signalRef.set(next)
                val row = withContext(Dispatchers.IO) { queryDownload(manager, downloadId) }
                when (row?.first) {
                    DownloadManager.STATUS_SUCCESSFUL -> return row.third
                    DownloadManager.STATUS_FAILED, null -> {
                        manager.remove(downloadId)
                        error(if (row?.first == DownloadManager.STATUS_FAILED) "Download failed" else "Download was cancelled")
                    }
                    else -> withTimeoutOrNull(DOWNLOAD_RECHECK_MS) { next.await() }
                }
            }
        } finally {
            runCatching { appContext.unregisterReceiver(receiver) }
        }
    }

    /**
     * A DownloadManager download an older version enqueued, resumed from the pending list at
     * [init]: once it finishes, [add]s it as [name] from [source] (the same name from the
     * same source replaces the earlier one), then removes the DownloadManager copy. New
     * downloads never go through DownloadManager — it re-sends request headers across its
     * redirect hops ([downloadUrl]) — so this only drains ones already in flight at upgrade.
     */
    private fun watch(context: Context, downloadId: Long, name: String, source: String) {
        scope.launch {
            flow("docs.download") { f ->
                val manager = context.getSystemService(DownloadManager::class.java)
                attempt {
                    val done = finished(context, manager, downloadId)
                    val file = manager.getUriForDownloadedFile(downloadId) ?: error("no file")
                    add(name, null, source, "$source:$name", f, done.size) { context.contentResolver.openInputStream(file) ?: error("can't read the file") }
                    manager.remove(downloadId)
                }.onFailure { Log.warn("docs", "download failed: ${it::class.simpleName}", f) }
                AppCore.await().docAction(f, DocAction.DownloadFinished(downloadId))
            }
        }
    }

    private suspend fun add(name: String, mime: String?, source: String, id: String?, flow: String?, @Suppress("UNUSED_PARAMETER") size: Long, open: () -> InputStream): Doc {
        val fileName = fileNameOf(name, mime)
        // Outside the lock: the first save may wait for the student to pick a folder.
        val (uri, written) = Downloads.saveStream(fileName, mimeOf(fileName, mime), flow, open)
        // The bytes actually in the folder, not the caller's claim ([size] is a
        // DownloadManager total or a pre-copy length, either of which can disagree).
        return register(uri.toString(), fileName, written, source, id, flow)
    }
}

/**
 * Counts bytes as they are read and throws [DocImportTooLargeException] past [maxBytes]. A bulk
 * read asks for at most one byte beyond the cap, so the chunk that crosses it is never handed
 * to the writer: at most [maxBytes] reach disk before the abort.
 */
private class BoundedInputStream(
    input: InputStream,
    private val maxBytes: Long,
    private val tooLarge: () -> Exception = { DocImportTooLargeException() },
) : FilterInputStream(input) {
    private var total = 0L

    override fun read(): Int {
        val byte = super.read()
        if (byte != -1 && ++total > maxBytes) throw tooLarge()
        return byte
    }

    override fun read(bytes: ByteArray, offset: Int, length: Int): Int {
        if (length == 0) return 0
        if (total > maxBytes) throw tooLarge()
        val read = super.read(bytes, offset, minOf(length.toLong(), maxBytes - total + 1).toInt())
        if (read > 0) {
            total += read
            if (total > maxBytes) throw tooLarge()
        }
        return read
    }

    override fun skip(count: Long): Long {
        val skipped = super.skip(count)
        total += skipped
        if (total > maxBytes) throw tooLarge()
        return skipped
    }
}
