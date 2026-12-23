package mitaoemate.data

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlin.coroutines.cancellation.CancellationException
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
    fun `watch open cancellation fails the calls instead of cancelling them`() = runBlocking {
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
        try {
            val handle = PageHandle<String>("test_fail_cancel", scope) { null }
            val (pendingRefresh, pendingReload) = pending(handle)
            // An opener's CancellationException is a failed open, not the
            // refresh caller's cancellation: both calls return normally.
            handle.failOpen(CancellationException("opener cancelled"))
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
    fun `try again reconciles the semester only for a current-term problem`() {
        fun problem(kind: ProblemKind) = Problem(
            kind, "t", "m", "f", retryable = true, userInitiated = true, scope = null,
        )
        // Term undiscovered (unnamed / conflict / invalid / discovery
        // fetch-or-parse all arrive as SEMESTER_NEEDED): PageHandle
        // refresh runs SemesterChoice.refresh("retry") first.
        assertTrue(needsSemesterReconciliation(problem(ProblemKind.SEMESTER_NEEDED)))
        // The page's own failures and no problem: page refresh only,
        // no duplicate semester fetch repeating the same failure.
        assertFalse(needsSemesterReconciliation(problem(ProblemKind.OFFLINE)))
        assertFalse(needsSemesterReconciliation(problem(ProblemKind.SIGN_IN_NEEDED)))
        assertFalse(needsSemesterReconciliation(problem(ProblemKind.UNEXPECTED)))
        assertFalse(needsSemesterReconciliation(null))
    }

    @Test
    fun `page cache evicts the least recently used entry past the cap`() {
        PageMemoryCache.clear()
        try {
            fun key(item: String) = PageCacheKey(PageId.ATTENDANCE, item, "sem-1", "student-a")
            for (i in 0 until 12) PageMemoryCache.put(key("i$i"), "d$i", 1L)
            // Touching i0 makes i1 the eldest; the 13th put evicts i1 only.
            assertEquals("d0", PageMemoryCache.get(key("i0"))?.data)
            PageMemoryCache.put(key("i12"), "d12", 1L)
            assertNull(PageMemoryCache.get(key("i1")))
            assertEquals("d0", PageMemoryCache.get(key("i0"))?.data)
            assertEquals("d12", PageMemoryCache.get(key("i12"))?.data)
            // Re-putting an existing key refreshes its recency and timestamp:
            // i2 (now eldest after the i0 touch and i12 put) goes next, not i0.
            PageMemoryCache.put(key("i0"), "d0-new", 2L)
            assertEquals(2L, PageMemoryCache.get(key("i0"))?.updatedAt)
            assertEquals("d0-new", PageMemoryCache.get(key("i0"))?.data)
            PageMemoryCache.put(key("i13"), "d13", 1L)
            assertNull(PageMemoryCache.get(key("i2")))
            assertEquals("d0-new", PageMemoryCache.get(key("i0"))?.data)
            // remove drops exactly its key.
            PageMemoryCache.remove(key("i0"))
            assertNull(PageMemoryCache.get(key("i0")))
            assertEquals("d13", PageMemoryCache.get(key("i13"))?.data)
        } finally {
            PageMemoryCache.clear()
        }
    }

    @Test
    fun `page cache is account-scoped across a switch`() {
        // A snapshot queued before sign-out can put after Histories.clear();
        // the next student (same page/item/semester) must not read it back.
        PageMemoryCache.clear()
        try {
            val departed = PageCacheKey(PageId.ATTENDANCE, "", "sem-1", "student-a")
            val next = PageCacheKey(PageId.ATTENDANCE, "", "sem-1", "student-b")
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
            // Duplicate keys in one batch count once each; an empty batch applies.
            assertTrue(Histories.applyArrived(Histories.generation(), listOf("course-1", "course-1")))
            assertEquals(3, Histories.arrived["course-1"])
            assertTrue(Histories.applyArrived(Histories.generation(), emptyList()))
            // The same clear drops the page cache: a departed student's Ready
            // page must not survive sign-out in the process-local mirror.
            val key = PageCacheKey(PageId.ATTENDANCE, "", "sem-1", "student-a")
            PageMemoryCache.put(key, "a-data", 1L)
            Histories.clear()
            assertNull(PageMemoryCache.get(key))
        } finally {
            Histories.clear()
        }
    }
}
