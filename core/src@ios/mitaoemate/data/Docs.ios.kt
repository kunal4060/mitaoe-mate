@file:OptIn(ExperimentalForeignApi::class)

package mitaoemate.data

import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.cinterop.addressOf
import kotlinx.cinterop.convert
import kotlinx.cinterop.usePinned
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.async
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import platform.Foundation.NSFileManager
import platform.Foundation.NSFileSize
import platform.Foundation.NSFileType
import platform.Foundation.NSFileTypeRegular
import platform.Foundation.NSNumber
import platform.Foundation.NSTemporaryDirectory
import platform.Foundation.NSUUID
import platform.UniformTypeIdentifiers.UTType
import platform.posix.fclose
import platform.posix.fopen
import platform.posix.fread
import mitaoemate.core.Doc
import mitaoemate.core.FileLink
import mitaoemate.core.FolderFile
import mitaoemate.core.Header
import mitaoemate.core.HttpRequest
import mitaoemate.host.IosNetPort
import mitaoemate.platform.absolutePath
import mitaoemate.platform.deleteFileIfExists
import mitaoemate.platform.filesDir

/** A picked file over [Docs.MAX_IMPORT_BYTES]: the import is aborted and its partial copy deleted. */
class DocImportTooLargeException : IllegalStateException("file exceeds ${Docs.MAX_IMPORT_BYTES} bytes")

actual object Docs : DocLibrary() {
    /** Largest picked file [importFile] copies in (50 MiB, as Android's `MAX_IMPORT_BYTES`). */
    internal const val MAX_IMPORT_BYTES = 50L * 1024 * 1024

    /** Largest file [readBytes] loads whole for the image/text viewers (64 MiB, as Android). */
    private const val MAX_READ_BYTES = 64L * 1024 * 1024

    /** Starts loading the index from Rust off the main thread. Called once, by [AppCore]. */
    internal fun init() {
        Downloads.sweepStaging()
        scope.launch { load { Settings.load(filesDir) } }
    }

    private fun sizeOf(path: String): Long? =
        (NSFileManager.defaultManager.attributesOfItemAtPath(path, error = null)?.get(NSFileSize) as? NSNumber)?.longLongValue

    override fun mimeOf(fileName: String, fallback: String?): String =
        UTType.typeWithFilenameExtension(fileName.substringAfterLast('.', "").lowercase())?.preferredMIMEType ?: fallback ?: "application/octet-stream"

    // A MIME may arrive with parameters ("application/pdf; charset=binary"); UTType knows only the type itself.
    override fun extensionOf(mime: String): String? =
        UTType.typeWithMIMEType(mime.substringBefore(';').trim().lowercase())?.preferredFilenameExtension

    /**
     * [uri] only when it names a regular file directly in the download folder
     * (`mitaoemate/<name>`, the only shape [Downloads] mints and its listing
     * returns). Without this a corrupt index entry naming an absolute path or
     * a `../` climb out of the folder turned the viewers, share/open and
     * delete into a read/share/delete of the app's own stores, as Android's
     * `fileOf`/`shareableUriOf` already refuse there. A directory or symlink
     * in the folder is refused too: deleting the first would remove it
     * recursively, and reading/sharing the second follows it outside.
     */
    private fun managedUri(uri: String?): String? {
        if (uri == null || !uri.startsWith("mitaoemate/")) return null
        val name = uri.removePrefix("mitaoemate/")
        if (name.isEmpty() || '/' in name || name.startsWith(".")) return null
        val type = NSFileManager.defaultManager
            .attributesOfItemAtPath(absolutePath(uri), error = null)?.get(NSFileType)
        return uri.takeIf { type == NSFileTypeRegular }
    }

    override fun exists(doc: Doc): Boolean = managedUri(doc.uri) != null

    override fun readBytes(doc: Doc): ByteArray {
        val uri = managedUri(doc.uri) ?: error("can't open the file")
        // Bounded before the read, as on Android: reconcile can add any file
        // the student drops in the folder, and loading a huge image/text
        // whole would OOM the viewer instead of failing it. Size first —
        // checking after the read allocates the file before rejecting it.
        val size = sizeOf(absolutePath(uri)) ?: error("can't open the file")
        check(size in 0..MAX_READ_BYTES) { "file too large to open" }
        // Straight into the result array: readFileBytes loads an NSData
        // whole and then copies it into a ByteArray, so a file at the cap
        // cost twice 64 MiB before the viewer saw a byte.
        val bytes = ByteArray(size.toInt())
        val file = fopen(absolutePath(uri), "rb") ?: error("can't open the file")
        try {
            var offset = 0
            while (offset < bytes.size) {
                val chunk = minOf(64 * 1024, bytes.size - offset)
                val read = bytes.usePinned { fread(it.addressOf(offset), 1u, chunk.convert(), file) }
                // A short read is a file shrinking under the viewer: fail
                // instead of handing it a zero-padded tail.
                if (read == 0uL) error("can't open the file")
                offset += read.toInt()
            }
            // One probe byte: a file that grew past the checked size must
            // fail, never truncate silently at the old size (and a file at
            // the cap that grew is over it, whatever the check just saw).
            val probe = ByteArray(1)
            val extra = probe.usePinned { fread(it.addressOf(0), 1u, 1u, file) }
            check(extra == 0uL) { "file too large to open" }
        } finally {
            fclose(file)
        }
        return bytes
    }

    override fun pathOf(doc: Doc): String? = managedUri(doc.uri)?.let(::absolutePath)

    override suspend fun deleteFile(uri: String) {
        withContext(Dispatchers.IO) { if (managedUri(uri) != null) deleteFileIfExists(uri) }
    }

    override fun listFiles(): List<FolderFile>? = Downloads.list()

    override suspend fun save(name: String, mime: String?, bytes: ByteArray, source: String, id: String?, flow: String?): Doc {
        val uri = withContext(Dispatchers.IO) { Downloads.save(fileNameOf(name, mime), bytes) }
        return register(uri, uri.substringAfterLast('/'), bytes.size.toLong(), source, id, flow)
    }

    /**
     * The finished file at [path] into Docs as [name], moved as it is (as Android's file
     * save): a WebKit download is already on disk, so its bytes never pass through memory.
     * [path] is consumed by the move; a failed register drops the moved file, as [save]'s does.
     */
    suspend fun saveFile(path: String, name: String, mime: String?, source: String, id: String?, flow: String?): Doc {
        val (uri, size) = withContext(Dispatchers.IO) {
            val uri = Downloads.adopt(path, fileNameOf(name, mime))
            // Measured on the adopted file, not the source before the move (as
            // [importFile] measures its copy): a source still being written or
            // truncated between a pre-move size check and the claim would
            // otherwise be registered at a size its bytes never had.
            val size = sizeOf(absolutePath(uri))
            if (size == null) {
                // Not registered, so the adopted file must not stay for
                // reconcile to adopt as a document whose save reported failure.
                deleteFileIfExists(uri)
                error("no file")
            }
            uri to size
        }
        return register(uri, uri.substringAfterLast('/'), size, source, id, flow)
    }

    /**
     * A picked file at [path] into Docs, copied on disk — never read whole
     * into memory (the old import held the file, then copied it again into
     * an `NSData` on write, so a large PDF cost twice its size on the heap).
     * Capped at [MAX_IMPORT_BYTES] as on Android, checked before the copy
     * and again on the copy, so a source growing mid-copy cannot slip past.
     * [path] itself is left alone; the caller owns deleting a picker copy.
     */
    suspend fun importFile(path: String, name: String, flow: String?): Doc {
        val (uri, size) = withContext(Dispatchers.IO) {
            val before = sizeOf(path) ?: error("can't read the file")
            if (before > MAX_IMPORT_BYTES) throw DocImportTooLargeException()
            val uri = Downloads.copy(path, fileNameOf(name, mimeOf(name)))
            val size = sizeOf(absolutePath(uri))
            if (size == null || size > MAX_IMPORT_BYTES) {
                // Either way the copy must not stay: reconcile would adopt a
                // file whose import reported failure (and may be over the cap).
                deleteFileIfExists(uri)
                if (size == null) error("can't save the file") else throw DocImportTooLargeException()
            }
            uri to size
        }
        return register(uri, uri.substringAfterLast('/'), size, "import", null, flow)
    }

    override suspend fun download(id: String, source: String, flow: String, reuse: Boolean, link: suspend () -> FileLink): Pair<Doc, Boolean> {
        if (reuse) kept(id)?.let { return it to true }
        val l = link()
        AppCore.await()
        val net = checkNotNull(AppCore.net)
        return scope.async {
            val (uri, size) = fetch(net, l)
            register(uri, uri.substringAfterLast('/'), size, source, id, flow)
        }.await() to false
    }

    /**
     * [link]'s file into the download folder, over the app's own NSURLSession: it knows ERP's
     * incomplete certificate chain. Redirects are followed by hand ([fetchDoc], as on Android):
     * the session cookie is latched to an ERP start and re-gated at every hop, so a redirect
     * off ERP (or down to http) never carries it, and a download starting off ERP never gains
     * it by redirecting onto ERP. Each hop truncates [tmp] (the net port opens it "wb"), so
     * only the final hop's bytes — and its saved size — are adopted.
     */
    internal suspend fun fetch(net: IosNetPort, link: FileLink): Pair<String, Long> {
        val tmp = NSTemporaryDirectory() + NSUUID().UUIDString
        try {
            var savedSize = 0uL
            val status = fetchDoc(link.url, link.cookie) { hop, hopCookie ->
                // A redirect may name any scheme; only web hops are ever fetched.
                check(hop.startsWith("https://", ignoreCase = true) || hop.startsWith("http://", ignoreCase = true)) { "Download failed" }
                val headers = hopCookie?.let { listOf(Header("Cookie", it)) } ?: emptyList()
                val answer = net.httpSend(HttpRequest("GET", hop, headers, ByteArray(0), timeoutMs = 0u, connectTimeoutMs = 0u, downloadTo = tmp))
                savedSize = answer.savedSize ?: 0uL
                DocHop(answer.status.toInt(), answer.headers.firstOrNull { it.name.equals("location", ignoreCase = true) }?.value)
            }
            check(status == 200) { "Download failed" }
            // The bytes on disk must be the bytes the transport counted: a
            // short write that still reported success would otherwise be
            // adopted and indexed at the wrong size as a corrupt file.
            check(sizeOf(tmp)?.toULong() == savedSize) { "Download failed" }
            return Downloads.adopt(tmp, fileNameOf(link.name, link.mime)) to savedSize.toLong()
        } finally {
            deleteFileIfExists(tmp)
        }
    }
}
