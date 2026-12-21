package mitaoemate.features.developer

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.async
import kotlinx.coroutines.runBlocking

class ShareLogsTest {
    @Test
    fun releaseBuildNeverExportsOrShares() = runBlocking {
        var exported = false
        var shared: String? = null
        val handed = shareLogs(
            debugBuild = false,
            export = { exported = true; "/cache/share/mitaoemate-log.jsonl" },
            share = { path -> shared = path; true },
        )
        assertFalse(handed)
        assertFalse(exported, "release must not even stage the log export")
        assertEquals(null, shared)
    }

    @Test
    fun debugBuildSharesTheStagedExport() = runBlocking {
        var shared: String? = null
        val handed = shareLogs(
            debugBuild = true,
            export = { "/cache/share/mitaoemate-log.jsonl" },
            share = { path -> shared = path; true },
        )
        assertTrue(handed)
        assertEquals("/cache/share/mitaoemate-log.jsonl", shared)
    }

    @Test
    fun failedExportSharesNothing() = runBlocking {
        var shared: String? = null
        val handed = shareLogs(
            debugBuild = true,
            export = { null },
            share = { path -> shared = path; true },
        )
        assertFalse(handed)
        assertEquals(null, shared)
    }

    @Test
    fun secondTapWhileExportingIsDroppedAndGuardResets() = runBlocking {
        val gate = CompletableDeferred<Unit>()
        var exports = 0
        val first = async {
            shareLogs(
                debugBuild = true,
                export = { exports++; gate.await(); "/cache/share/mitaoemate-log.jsonl" },
                share = { true },
            )
        }
        // Let the first export reach the gate, then tap again.
        while (exports == 0) kotlinx.coroutines.yield()
        assertFalse(shareLogs(debugBuild = true, export = { exports++; "/cache/share/x" }, share = { true }))
        assertEquals(1, exports, "the dropped tap must not stage a second export over the same file")
        gate.complete(Unit)
        assertTrue(first.await())
        // Guard released: a later share works again.
        assertTrue(shareLogs(debugBuild = true, export = { "/cache/share/mitaoemate-log.jsonl" }, share = { true }))
    }

    @Test
    fun refusedShareReportsFalse() = runBlocking {
        assertFalse(shareLogs(debugBuild = true, export = { "/cache/share/x" }, share = { false }))
    }

    @Test
    fun throwingExportOrShareReportsFalseAndGuardResets() = runBlocking {
        // Callers launch from a tap with no handler: a throw is "not shared",
        // never a crash, and must not wedge the one-at-a-time guard.
        assertFalse(shareLogs(debugBuild = true, export = { throw IllegalStateException("disk") }, share = { true }))
        assertFalse(shareLogs(debugBuild = true, export = { "/cache/share/x" }, share = { throw IllegalStateException("no activity") }))
        assertTrue(shareLogs(debugBuild = true, export = { "/cache/share/x" }, share = { true }))
    }

    @Test
    fun cancelledExportRethrowsAndGuardResets() = runBlocking {
        // Cancellation is not "not shared": it must propagate (the catch for
        // Exception below it would otherwise swallow it, since
        // CancellationException is an Exception), and the guard must reset.
        var rethrown = false
        try {
            shareLogs(debugBuild = true, export = { throw CancellationException("left screen") }, share = { true })
        } catch (e: CancellationException) {
            assertEquals("left screen", e.message)
            rethrown = true
        }
        assertTrue(rethrown)
        assertTrue(shareLogs(debugBuild = true, export = { "/cache/share/x" }, share = { true }))
    }
}
