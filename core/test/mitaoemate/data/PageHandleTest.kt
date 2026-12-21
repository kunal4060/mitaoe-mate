package mitaoemate.data

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import mitaoemate.core.PageId
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.cancel
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout

class PageHandleTest {
    /**
     * [handle]'s refresh and reloadCache, both provably suspended inside it.
     *
     * They run on a one-thread dispatcher with a marker queued behind them:
     * the marker can only run once both have entered and suspended on the
     * watch, so close/failOpen below cannot land before either starts and
     * silently degrade this to the already-closed calls. (Signalling entry
     * from the test coroutine itself proved nothing: the signal ran before
     * the call it was meant to bracket.)
     */
    private suspend fun CoroutineScope.pending(handle: PageHandle<String>): Pair<Deferred<Unit>, Deferred<Unit>> {
        val single = Dispatchers.IO.limitedParallelism(1)
        val refresh = async(single) { handle.refresh("pull") }
        val reload = async(single) { handle.reloadCache() }
        withTimeout(2_000) { async(single) { }.await() }
        assertFalse(refresh.isCompleted)
        assertFalse(reload.isCompleted)
        return refresh to reload
    }

    @Test
    fun `early close unblocks refresh and reloadCache without hanging`() = runBlocking {
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
        try {
            val handle = PageHandle<String>("test_close", scope) { null }
            val (pendingRefresh, pendingReload) = pending(handle)
            handle.close()
            withTimeout(2_000) {
                pendingRefresh.await()
                pendingReload.await()
                // Subsequent calls on an already-closed handle must also return promptly.
                handle.refresh("retry")
                handle.reloadCache()
            }
        } finally {
            scope.cancel()
        }
    }

    @Test
    fun `watch open failure unblocks refresh and reloadCache without hanging`() = runBlocking {
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
        try {
            val handle = PageHandle<String>("test_fail_open", scope) { null }
            val (pendingRefresh, pendingReload) = pending(handle)
            handle.failOpen(IllegalStateException("watch init failed"))
            withTimeout(2_000) {
                pendingRefresh.await()
                pendingReload.await()
                handle.refresh("retry")
                handle.reloadCache()
            }
        } finally {
            scope.cancel()
        }
    }

    @Test
    fun `page cache is account-scoped across a switch`() {
        // A snapshot queued before sign-out can put after Histories.clear();
        // the next student (same page/item/semester) must not read it back.
        PageMemoryCache.clear()
        try {
            val departed = PageCacheKey(PageId.Attendance, "", "sem-1", "student-a")
            val next = PageCacheKey(PageId.Attendance, "", "sem-1", "student-b")
            PageMemoryCache.put(departed, "a-data", 1L)
            assertNull(PageMemoryCache.get(next))
            assertEquals("a-data", PageMemoryCache.get(departed)?.data)
        } finally {
            // Process-wide cache: a failed assert must not leave student-a's
            // entry behind for whatever test runs next in this process.
            PageMemoryCache.clear()
        }
    }

    @Test
    fun `histories arriving after a clear are dropped`() {
        Histories.clear()
        try {
            val started = Histories.generation()
            assertTrue(Histories.applyArrived(started, listOf("course-1")))
            assertEquals(1, Histories.arrived["course-1"])
            // Sign-out / switch while a sync is in flight: its late result must
            // not repopulate the next student's counts.
            Histories.clear()
            assertFalse(Histories.applyArrived(started, listOf("course-1")))
            assertNull(Histories.arrived["course-1"])
            assertTrue(Histories.applyArrived(Histories.generation(), listOf("course-1")))
            assertEquals(1, Histories.arrived["course-1"])
        } finally {
            Histories.clear()
        }
    }
}
