@file:OptIn(ExperimentalForeignApi::class)

package mitaoemate.data

import kotlin.test.Test
import kotlin.test.assertContentEquals
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.IO
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.withTimeout
import platform.Foundation.NSDate
import platform.Foundation.NSRunLoop
import platform.Foundation.NSUUID
import platform.Foundation.dateWithTimeIntervalSinceNow
import platform.Foundation.runUntilDate
import platform.Foundation.timeIntervalSince1970
import mitaoemate.core.DocSort
import mitaoemate.platform.deleteFileIfExists
import mitaoemate.platform.filesDir
import mitaoemate.platform.readFileBytes
import mitaoemate.platform.writeFileBytes

/** The whole start on the real ports, signed out and with its server on a closed local port. */
class AppCoreIosTest {
    /** Runs [block] off the main thread while the main queue keeps going, as in the app. */
    @OptIn(ExperimentalCoroutinesApi::class)
    private fun test(block: suspend () -> Unit) {
        val run = CoroutineScope(Dispatchers.IO).async { withTimeout(30_000) { block() } }
        // withTimeout only cancels at suspension points: a block hung in
        // non-cancellable code (sync IO, a Rust call) never completes the
        // async, so bound the spin itself or the suite hangs with no failure.
        val deadline = NSDate().timeIntervalSince1970 + 35.0
        while (!run.isCompleted) {
            if (NSDate().timeIntervalSince1970 >= deadline) {
                run.cancel()
                error("test block did not finish within 35s")
            }
            NSRunLoop.currentRunLoop.runUntilDate(NSDate.dateWithTimeIntervalSinceNow(0.01))
        }
        run.getCompleted()
    }

    private suspend fun until(what: String, check: () -> Boolean) {
        repeat(500) { if (check()) return else delay(10) }
        error("never: $what")
    }

    @Test fun startsAndKeepsDocs() {
        AppCore.startIos()
        AppCore.startIos()
        test {
            assertNotNull(AppCore.await())
            docs()
        }
    }

    private suspend fun docs() {
        // Scoped to this run's ids and file names, and cleaned up in the
        // finally: this runs against the real Documents folder, so wiping
        // every doc/download (or deleting whatever top-level entries boot
        // created, settings included) would destroy a developer's data and
        // make the result depend on what a previous run left behind.
        Docs.loaded()
        val previousSort = Docs.sort
        val tag = NSUUID().UUIDString.take(8).lowercase()
        val id1 = "erp:test-$tag-1"
        val id2 = "erp:test-$tag-2"
        val stem = "b_pass-$tag"
        val notesName = "notes-$tag.txt"
        try {
            val bytes = byteArrayOf(1, 2, 3)
            val first = Docs.save("a/b:pass-$tag", "application/pdf", bytes, "erp", id = id1)
            assertEquals("mitaoemate/$stem.pdf", first.uri)
            assertTrue(Docs.exists(first))
            assertContentEquals(bytes, Docs.readBytes(first))
            assertEquals("$filesDir/mitaoemate/$stem.pdf", Docs.pathOf(first))
            assertEquals("application/pdf", Docs.mimeOf(first.file))

            // The same id again replaces the file; the same name under another id doesn't.
            val again = Docs.save("$stem.pdf", null, byteArrayOf(4), "erp", id = id1)
            assertFalse(Docs.exists(first))
            val other = Docs.save(again.file, null, byteArrayOf(5), "erp", id = id2)
            assertContentEquals(byteArrayOf(4), Docs.readBytes(again))
            assertContentEquals(byteArrayOf(5), Docs.readBytes(other))

            Docs.rename(id1, "Pass-$tag")
            until("renamed") { Docs.byId(id1)?.name == "Pass-$tag" }
            Docs.sort = DocSort.NAME_ASCENDING
            until("sorted") { Docs.sort == DocSort.NAME_ASCENDING }

            // What the student does in the Files app.
            deleteFileIfExists(assertNotNull(other.uri))
            writeFileBytes("mitaoemate/$notesName", "hello".encodeToByteArray())
            Docs.refresh()
            until("caught up") { Docs.byId(id2) == null && Docs.docs.any { it.file == notesName } }

            Docs.remove(id1)
            until("removed") { Docs.byId(id1) == null }
            assertNull(readFileBytes(assertNotNull(again.uri)))
        } finally {
            // Only this run's entries/files, and the sort it borrowed. Every
            // step is guarded: one cleanup failure must not skip the rest
            // (the borrowed sort included) or mask the real failure.
            runCatching { Docs.remove(id1) }
            runCatching { Docs.remove(id2) }
            runCatching { deleteFileIfExists("mitaoemate/$notesName") }
            runCatching {
                Docs.refresh()
                until("notes cleaned up") { Docs.docs.none { it.file == notesName } }
            }
            // Await the restore like the change itself: the setter lands
            // asynchronously, and an unawaited restore leaks this run's sort
            // into whatever runs next in the shared Documents folder.
            runCatching {
                Docs.sort = previousSort
                until("sort restored") { Docs.sort == previousSort }
            }
        }
    }
}
