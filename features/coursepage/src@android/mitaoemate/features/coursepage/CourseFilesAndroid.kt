package mitaoemate.features.coursepage

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.FileProvider
import java.io.File
import java.util.UUID
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.withContext
import mitaoemate.core.Doc
import mitaoemate.core.FileLink
import mitaoemate.data.Docs
import mitaoemate.data.attempt
import mitaoemate.observability.Log

@Composable
internal actual fun rememberCourseFilePlatform(): CourseFilePlatform {
    val context = LocalContext.current
    // Application context: the platform is remembered and captured by the
    // download coroutine, so holding the Activity would leak it across a
    // rotation for as long as a download/open is in flight. Everything used
    // here (Docs, cacheDir, FileProvider, NEW_TASK startActivity) is
    // application-scoped already.
    return remember(context) { AndroidCourseFilePlatform(context.applicationContext) }
}

private class AndroidCourseFilePlatform(private val context: Context) : CourseFilePlatform {
    override suspend fun download(
        id: String,
        source: String,
        flow: String,
        reuse: Boolean,
        link: suspend () -> FileLink,
    ): Pair<Doc, Boolean> = Docs.download(context, id, source, flow, reuse, link)

    override suspend fun openExternal(doc: Doc, flow: String): Boolean {
        // Docs.mimeOf, as on iOS: an unknown extension is octet-stream, not */*,
        // which would offer the file (with its read grant) to every app that
        // claims any type instead of only generic file handlers.
        val mime = Docs.mimeOf(doc.file)
        // Null while the doc is still moving to the download folder (or its URI is one
        // Docs refuses to share): the file is saved, so report "no viewer" and let the
        // caller say "Saved to Docs" instead of failing a download that succeeded.
        // Any failure to resolve a shareable URI is "no viewer", never a failed
        // download: the file is already saved (same contract as the null case).
        val uri = attempt { shareableUriOf(doc) }.getOrNull() ?: run {
            Log.info("ui.coursepage", "not shareable yet", flow, mapOf("mime" to mime))
            return false
        }
        return try {
            context.startActivity(
                Intent(Intent.ACTION_VIEW)
                    .setDataAndType(uri, mime)
                    .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK),
            )
            true
        } catch (_: ActivityNotFoundException) {
            Log.info("ui.coursepage", "no viewer", flow, mapOf("mime" to mime))
            false
        } catch (_: SecurityException) {
            // A viewer that exists but refuses the grant/intent: same user outcome.
            Log.info("ui.coursepage", "viewer refused", flow, mapOf("mime" to mime))
            false
        } catch (e: Exception) {
            // Any other launch failure is still "no viewer", never a crash or a
            // failed download — the file is saved (the contract above, and what
            // iOS does via attempt). Class name only: messages can carry paths.
            Log.info("ui.coursepage", "viewer failed: ${e::class.simpleName}", flow, mapOf("mime" to mime))
            false
        }
    }

    /**
     * [Docs.shareableUriOf], except a plain file the FileProvider has no root for: on API 28 a
     * doc saved to the public Downloads (or the app's external Downloads) is outside every
     * configured path, so `getUriForFile` throws [IllegalArgumentException]. Stage a copy under
     * `cache/share` (a configured root) and open that instead of failing on a saved file.
     */
    private suspend fun shareableUriOf(doc: Doc): Uri? = try {
        Docs.shareableUriOf(context, doc)
    } catch (_: IllegalArgumentException) {
        // Staging can fail on a saved file (source gone, disk full, a name the
        // filesystem refuses): that is "no viewer" for the caller, never a
        // failed download. attempt rethrows cancellation.
        attempt { stageCopy(doc) }
            .onFailure { e -> Log.warn("ui.coursepage", "stage copy failed: ${e::class.simpleName}") }
            .getOrNull()
    }

    private suspend fun stageCopy(doc: Doc): Uri? {
        val source = Docs.uriOf(doc) ?: return null
        // Only a managed download-folder file may be copied out, as in the docs
        // feature's staging: Docs.exists goes through the core managed-uri
        // guard, so a corrupt index entry naming a file:// path in the app's
        // private stores (which lands here precisely because FileProvider has
        // no root for it) is refused instead of staged and granted to a viewer.
        if (!withContext(Dispatchers.IO) { Docs.exists(doc) }) return null
        val staged = withContext(Dispatchers.IO) {
            // Byte-capped, control/path-stripped name (see stagedCourseFileName):
            // a char cap let multibyte names past the 255-byte filesystem limit.
            val name = stagedCourseFileName(doc.file)
            val share = File(context.cacheDir, "share").apply { mkdirs() }
            pruneStaged(share)
            // A fresh dir per open: re-staging over the same path would truncate the
            // copy a viewer may still be reading. UUID, not id-hash+nanoTime:
            // nanoTime repeats across reboots/processes, so a same-id re-open
            // within the prune week could land on the earlier dir and truncate
            // the copy its viewer still holds (the docs feature already uses UUID).
            // The creation time rides in the name (t<millis>-): pruneStaged ages
            // dirs by it, because lastModified() can read 0 ("unknown") even for
            // a dir created a moment ago, and ageing by that deleted fresh and
            // in-use copies.
            val dir = File(share, "coursepage-t${System.currentTimeMillis()}-${UUID.randomUUID()}").apply { mkdirs() }
            File(dir, name).also { copy ->
                try {
                    (context.contentResolver.openInputStream(source) ?: error("can't open the file")).use { input ->
                        copy.outputStream().use(input::copyTo)
                    }
                } catch (e: Throwable) {
                    copy.delete()
                    dir.delete()
                    throw e
                }
            }
        }
        return FileProvider.getUriForFile(context, "${context.packageName}.logs", staged)
    }

    /**
     * A fresh staged dir per open would otherwise accumulate a full copy of
     * every opened file in the cache forever (and outlive the doc's deletion
     * from Docs). Cache semantics already allow the system to purge these at
     * any time; drop our own copies once they are a week old, by which point
     * no viewer session is plausibly still reopening one. Best-effort: a
     * failed prune never blocks the open. Only `coursepage-` dirs are ours.
     */
    private fun pruneStaged(share: File) {
        val cutoff = System.currentTimeMillis() - STAGED_KEEP_MS
        share.listFiles()?.forEach { old ->
            if (!old.name.startsWith("coursepage-")) return@forEach
            // Age by the t<millis> stamp in the name. Legacy dirs (no stamp)
            // fall back to lastModified(), but only when it is a real time:
            // 0 means "unknown" and can read that way for a dir created a
            // moment ago, so treating unknown as old deleted fresh and
            // in-use copies (a concurrent open's staging, a viewer's file).
            // A legacy unknown-age copy now stays until the system purges
            // the cache — bounded, and only from before the stamp existed.
            val stamped = old.name.removePrefix("coursepage-t").substringBefore('-').toLongOrNull()
            val created = stamped ?: old.lastModified().takeIf { it > 0 }
            if (created != null && created < cutoff) {
                old.deleteRecursively()
            }
        }
    }
}

private const val STAGED_KEEP_MS = 7L * 24 * 60 * 60 * 1000
