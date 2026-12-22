@file:OptIn(ExperimentalForeignApi::class)

package mitaoemate.data

import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.cinterop.addressOf
import kotlinx.cinterop.convert
import kotlinx.cinterop.usePinned
import platform.Foundation.NSFileManager
import platform.Foundation.NSFileSize
import platform.Foundation.NSFileType
import platform.Foundation.NSFileTypeRegular
import platform.Foundation.NSNumber
import platform.Foundation.NSUUID
import platform.posix.fclose
import platform.posix.fopen
import platform.posix.fwrite
import mitaoemate.core.FolderFile
import mitaoemate.platform.PlatformLock
import mitaoemate.platform.absolutePath
import mitaoemate.platform.deleteFileIfExists
import mitaoemate.platform.makeFolder
import mitaoemate.platform.withPlatformLock

/**
 * `Documents/mitaoemate`. A file's URI is its path in Documents (`mitaoemate/pass.pdf`), as the
 * Documents folder itself moves with app updates.
 *
 * Name claiming is atomic, never check-then-overwrite: every save lands first
 * under a UUID staging name in the same folder, then `moveItemAtPath` claims
 * the display name — that move fails if the destination exists, so a file
 * created in the folder between the free-name scan and the claim (Files app,
 * another save) is never silently replaced; the claim retries with the next
 * ` (n)` suffix instead. The scan itself is case-insensitive (APFS is by
 * default, and the Docs index must not hold two URIs differing only by case)
 * and bounded, so a folder full of collisions fails instead of looping.
 */
actual object Downloads {
    private const val SUBDIR = "mitaoemate"
    private const val MAX_NAME_ATTEMPTS = 1_000

    /** APFS/HFS+ cap a single path component at 255 UTF-8 bytes. */
    private const val MAX_COMPONENT_BYTES = 255
    private val lock = PlatformLock()

    actual fun label(): String = "On My iPhone"

    internal fun save(name: String, bytes: ByteArray): String {
        makeFolder(absolutePath(SUBDIR))
        // Stage in-folder: the claim below is then a same-volume rename, and
        // a failed claim leaves no partial file under a display name. The
        // write itself is outside the lock; only the claim is serialised.
        val staging = "$SUBDIR/.staging-${NSUUID().UUIDString}"
        try {
            writeStaging(staging, bytes)
            return withPlatformLock(lock) { claim(staging, name) }
        } finally {
            deleteFileIfExists(staging)
        }
    }

    /**
     * [bytes] to the staging file in chunks, straight from the array: the
     * shared writeFileBytes copies the whole array into an NSData and then
     * writes it atomically (a second full copy on disk), doubling the peak
     * for a file the caller already holds whole. Neither copy buys anything
     * here — the staging name is unique and invisible, a partial staging
     * file is swept at startup, and the claim rename is the atomic step.
     */
    private fun writeStaging(staging: String, bytes: ByteArray) {
        val file = fopen(absolutePath(staging), "wb") ?: error("can't save the file")
        var failure: Throwable? = null
        try {
            if (bytes.isNotEmpty()) {
                bytes.usePinned { pinned ->
                    var offset = 0
                    while (offset < bytes.size) {
                        val chunk = minOf(64 * 1024, bytes.size - offset)
                        check(fwrite(pinned.addressOf(offset), 1u, chunk.convert(), file) == chunk.convert<ULong>()) {
                            "can't save the file"
                        }
                        offset += chunk
                    }
                }
            }
        } catch (e: Throwable) {
            failure = e
        }
        // A buffered tail that fails to flush is a short file, not a save.
        if (fclose(file) != 0 && failure == null) failure = IllegalStateException("can't save the file")
        failure?.let { throw it }
    }

    /**
     * Only a regular file may enter the folder: a directory would be claimed
     * whole (its entry size passing every cap check upstream), registered as
     * a document [list] then skips, and a symlink would claim a name whose
     * reads and shares follow it to a file outside the folder.
     */
    private fun requireRegularFile(path: String) {
        val type = NSFileManager.defaultManager.attributesOfItemAtPath(path, error = null)?.get(NSFileType)
        check(type == NSFileTypeRegular) { "can't save the file" }
    }

    /** Moves the finished download at [path] in as [name]. */
    internal fun adopt(path: String, name: String): String = withPlatformLock(lock) {
        // One spelling for both steps: requireRegularFile judged [path] as
        // given (cwd-relative) while claim moved absolutePath(path)
        // (Documents-relative), so a relative path was checked against one
        // file and claimed another.
        val source = absolutePath(path)
        requireRegularFile(source)
        makeFolder(absolutePath(SUBDIR))
        claim(source, name)
    }

    /**
     * Copies the file at [path] in as [name] without holding it in memory
     * (`copyItemAtPath` streams in the kernel): the import path for a picked
     * file, whose source must stay where it is. Same atomic claim as [adopt].
     */
    internal fun copy(path: String, name: String): String {
        // Before the copy, not at the claim: copying a directory tree into
        // staging first would spend the disk the import cap exists to bound.
        requireRegularFile(path)
        makeFolder(absolutePath(SUBDIR))
        // Copy to staging first (outside the lock, so a 50 MiB import does
        // not block other saves), then claim the display name by rename.
        val staging = "$SUBDIR/.staging-${NSUUID().UUIDString}"
        try {
            check(NSFileManager.defaultManager.copyItemAtPath(path, toPath = absolutePath(staging), error = null)) {
                "can't save the file"
            }
            return withPlatformLock(lock) { claim(staging, name) }
        } finally {
            deleteFileIfExists(staging)
        }
    }

    /** Drops staging orphans a crash left behind. Call once at startup, before any save. */
    internal fun sweepStaging() = withPlatformLock(lock) {
        val dir = absolutePath(SUBDIR)
        NSFileManager.defaultManager.contentsOfDirectoryAtPath(dir, error = null)
            ?.filterIsInstance<String>()
            // Only the exact staging shape this object mints: a student's own
            // ".staging-report.pdf" dropped in the folder is not an orphan.
            ?.filter { isStagingName(it) }
            ?.forEach { deleteFileIfExists("$SUBDIR/$it") }
    }

    /** [source] into the folder as [name], ` (n)`-suffixed past every collision. Lock held. */
    private fun claim(source: String, name: String): String {
        val taken = existingNames()
        repeat(MAX_NAME_ATTEMPTS) { attempt ->
            val candidate = candidateName(name, attempt)
            if (candidate.lowercase() in taken) return@repeat
            val dest = absolutePath("$SUBDIR/$candidate")
            val landed = NSFileManager.defaultManager.moveItemAtPath(absolutePath(source), toPath = dest, error = null)
            if (landed) return "$SUBDIR/$candidate"
            // Lost a race for this name: try the next suffix. Any other
            // failure (source gone, volume full) is not a collision — fail
            // now instead of retrying it a thousand times.
            // Attributes, not fileExists: a broken symlink raced into the
            // name is still a collision to suffix past, but fileExists
            // follows it and reports the name free, aborting the save.
            if (NSFileManager.defaultManager.attributesOfItemAtPath(dest, error = null) == null) {
                error("can't save the file")
            }
            taken += candidate.lowercase()
        }
        error("can't save the file: too many files with this name")
    }

    private fun isStagingName(name: String): Boolean {
        val rest = name.removePrefix(".staging-")
        return rest.length == 36 && rest.withIndex().all { (i, c) ->
            if (i in setOf(8, 13, 18, 23)) c == '-' else c in '0'..'9' || c in 'a'..'f' || c in 'A'..'F'
        }
    }

    private fun existingNames(): MutableSet<String> =
        NSFileManager.defaultManager.contentsOfDirectoryAtPath(absolutePath(SUBDIR), error = null)
            ?.filterIsInstance<String>()?.mapTo(mutableSetOf()) { it.lowercase() } ?: mutableSetOf()

    /**
     * [name] itself, then `stem (n).ext`. The stem is trimmed so the whole
     * component — suffix and extension included — fits 255 UTF-8 bytes: a
     * 120-char stem of 4-byte characters (the common cap is in chars) would
     * otherwise be uncreatable on iOS while Android's provider accepts it.
     */
    private fun candidateName(name: String, attempt: Int): String {
        // One path component, whatever the caller handed over: a separator
        // in the name (or in what reads as its extension, "a.b/c.pdf") would
        // claim a path under a subdirectory — or outside the folder with
        // ".." — instead of a file in it, and a control character rides
        // into the index and the Files app raw. fileNameOf already strips
        // both; this is the last line, not a second policy.
        val clean = name.substringAfterLast('/').substringAfterLast('\\')
            .map { if (it < ' ' || it == '\u007f') '_' else it }.joinToString("")
        val dot = clean.lastIndexOf('.')
        // Never claim a dotfile: list() skips hidden names and sweepStaging
        // owns the ".staging-" namespace, so a claimed ".staging-x.pdf"
        // would vanish from reconcile and be deleted at the next startup.
        // Bounded before the byte-trimming loops below: they re-encode on
        // every dropped character, so an unbounded stem/extension (a caller
        // that skipped fileNameOf's caps) made them quadratic. 255 chars
        // always fill the 255-byte component budget, so the result is the
        // same as trimming the whole string.
        val stem = (if (dot > 0) clean.substring(0, dot) else clean).trimStart('.', ' ').take(MAX_COMPONENT_BYTES)
        val suffix = if (attempt == 0) "" else " ($attempt)"
        // The extension is capped too: one longer than the whole component
        // budget left a negative stem budget and a still-oversized
        // "document.<300 chars>", so the claim failed and the download was
        // lost instead of landing truncated.
        var ext = if (dot > 0) clean.substring(dot).take(MAX_COMPONENT_BYTES) else ""
        while (ext.encodeToByteArray().size > MAX_COMPONENT_BYTES / 2 && ext.isNotEmpty()) {
            ext = ext.dropLast(1).dropLastWhile { it.isHighSurrogate() }
        }
        if (ext == ".") ext = ""
        val budget = MAX_COMPONENT_BYTES - suffix.encodeToByteArray().size - ext.encodeToByteArray().size
        var trimmed = stem
        while (trimmed.encodeToByteArray().size > budget && trimmed.isNotEmpty()) {
            trimmed = trimmed.dropLast(1).dropLastWhile { it.isHighSurrogate() }.trimEnd()
        }
        return (trimmed.ifEmpty { "document" }) + suffix + ext
    }

    /** Every file in the folder, or null when it can't be read. */
    internal fun list(): List<FolderFile>? {
        val dir = absolutePath(SUBDIR)
        makeFolder(dir)
        return NSFileManager.defaultManager.contentsOfDirectoryAtPath(dir, error = null)?.filterIsInstance<String>()?.mapNotNull { name ->
            val about = NSFileManager.defaultManager.attributesOfItemAtPath("$dir/$name", error = null)
            if (name.startsWith(".") || about?.get(NSFileType) != NSFileTypeRegular) return@mapNotNull null
            FolderFile("$SUBDIR/$name", name, (about?.get(NSFileSize) as? NSNumber)?.longLongValue ?: 0L)
        }
    }
}
