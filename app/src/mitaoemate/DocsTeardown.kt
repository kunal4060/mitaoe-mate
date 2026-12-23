package mitaoemate

import android.content.Context
import android.net.Uri
import java.io.File
import java.util.concurrent.atomic.AtomicBoolean
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import mitaoemate.data.AppScope
import mitaoemate.data.AppStore
import mitaoemate.data.Downloads
import mitaoemate.observability.Log

/**
 * The Kotlin half of the Docs sign-out teardown.
 *
 * Rust's `docs_teardown` deletes `docs/` (index, downloads bookkeeping,
 * pending) and empties the shell list, but the downloaded files themselves
 * live in the student's SAF download folder, which only Kotlin can reach.
 * Left there, they are not merely orphaned: the next student's first Docs
 * open reconciles the folder against the empty index and re-adds every
 * file as a new "folder" document, so the library the core just tore down
 * resurrects whole for whoever signs in next.
 *
 * By the time STUDENT_FORGOTTEN reaches the app the index is already gone,
 * so the URIs to delete cannot be read back then. [watch] therefore keeps
 * the last non-empty library's URIs in memory (URIs only, never names),
 * and [clearForgotten] — called synchronously from the cleanup handler,
 * before its async work — captures and clears that snapshot, so a file the
 * next student saves while the deletes run is never in the captured list.
 *
 * Only tracked library URIs are deleted, never a folder listing: the
 * student may have chosen a folder that also holds their own files, and
 * sign-out must not wipe those. The price is the case this cannot see — a
 * sign-out in a process where [watch] never ran (a background-process demo
 * gate) leaves the files for reconcile to resurrect; closing that needs
 * the core to hand the URIs to the platform cleanup before it deletes the
 * index.
 */
internal object DocsTeardown {
    private val watching = AtomicBoolean(false)

    /** Last non-empty library's file URIs; guarded by [lock]. */
    private val lock = Any()
    private var tracked: List<String> = emptyList()

    /** Starts the snapshot collector once per process; later calls do nothing. */
    fun watch() {
        if (!watching.compareAndSet(false, true)) return
        AppScope.launch {
            AppStore.flow
                .map { view -> view.docs.mapNotNull { it.uri } }
                .distinctUntilChanged()
                .collect { uris ->
                    // Empty is teardown (or a library the student emptied
                    // by hand): keep the last non-empty snapshot either
                    // way. Deleting an already-deleted URI at sign-out is
                    // a logged no-op; clearing here on the teardown push
                    // would lose the very list the cleanup needs, since
                    // that push can land while the account still reads
                    // signed in.
                    if (uris.isNotEmpty()) synchronized(lock) { tracked = uris }
                }
        }
    }

    /**
     * Captures the forgotten student's tracked URIs and deletes their
     * files, plus any staged share copies of their documents. Synchronous
     * capture, async deletes: see the class doc for why the capture cannot
     * wait for the cleanup's launched work.
     */
    fun clearForgotten(context: Context) {
        val uris = synchronized(lock) { tracked.also { tracked = emptyList() } }
        val app = context.applicationContext
        AppScope.launch {
            var deleted = 0
            var failed = 0
            for (raw in uris) {
                try {
                    val uri = Uri.parse(raw)
                    // Downloads.delete re-checks the managed-URI guard and
                    // forgets the bookkeeping entry (already torn down, so
                    // a no-op) before removing the file; exists() is the
                    // postcondition, since a provider refusing the delete
                    // only logs inside Downloads.
                    Downloads.delete(uri)
                    if (withContext(Dispatchers.IO) { Downloads.exists(uri) }) failed++ else deleted++
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Throwable) {
                    failed++
                    Log.warn("docs", "forgotten file not deleted: ${e::class.simpleName}")
                }
            }
            // Staged copies for the share/open chooser are the student's
            // documents sitting in cache (DocsAndroid.stageCopy prunes
            // them only after a day): they leave with the student too.
            val staged = withContext(Dispatchers.IO) {
                File(app.cacheDir, "share").listFiles()
                    ?.filter { it.isDirectory && it.name.startsWith("docs-") }
                    ?.count { it.deleteRecursively() } ?: 0
            }
            // Counts only, never names or URIs (the docs log contract).
            if (uris.isNotEmpty() || staged > 0) {
                Log.info(
                    "docs",
                    "forgotten files cleared",
                    fields = mapOf(
                        "tracked" to "${uris.size}",
                        "deleted" to "$deleted",
                        "failed" to "$failed",
                        "staged" to "$staged",
                    ),
                )
            }
            if (failed > 0) {
                // A survivor is re-added by the next Docs reconcile; say
                // so loudly instead of reporting a clean teardown.
                Log.warn("docs", "forgotten files remain in the download folder", fields = mapOf("failed" to "$failed"))
            }
        }
    }
}
