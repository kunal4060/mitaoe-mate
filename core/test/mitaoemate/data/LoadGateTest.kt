@file:OptIn(ExperimentalAtomicApi::class)

package mitaoemate.data

import kotlin.concurrent.atomics.AtomicInt
import kotlin.concurrent.atomics.ExperimentalAtomicApi
import kotlin.concurrent.atomics.incrementAndFetch
import kotlin.coroutines.CoroutineContext
import kotlin.coroutines.cancellation.CancellationException
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.supervisorScope
import kotlinx.coroutines.withTimeout

class LoadGateTest {
    /**
     * An awaiter provably suspended inside [gate]: it runs on a one-thread
     * dispatcher with a marker queued behind it, and the marker can only run
     * once the awaiter has entered and suspended. Without that, load() below
     * could publish before the awaiter even starts, and the test would pass
     * on the cached-value path it is not about.
     */
    private suspend fun CoroutineScope.pendingAwait(gate: LoadGate<String>): Deferred<String> {
        val single = Dispatchers.IO.limitedParallelism(1)
        val pending = async(single) { gate.await() }
        withTimeout(2_000) { async(single) { }.await() }
        assertFalse(pending.isCompleted)
        return pending
    }

    @Test
    fun `await suspends until load succeeds and later calls reuse cached value`() = runBlocking {
        val gate = LoadGate<String>()
        val calls = AtomicInt(0)
        assertNull(gate.getOrNull())

        val pending = pendingAwait(gate)
        val loaded = gate.load {
            calls.incrementAndFetch()
            "settings"
        }

        assertEquals("settings", loaded)
        assertEquals("settings", gate.getOrNull())
        withTimeout(2_000) {
            assertEquals("settings", pending.await())
            assertEquals("settings", gate.load { calls.incrementAndFetch(); "second" })
            assertEquals("settings", gate.ensureLoaded { calls.incrementAndFetch(); "third" })
        }
        assertEquals(1, calls.load())
    }

    @Test
    fun `await with no loader times out instead of hanging and does not poison the gate`() = runBlocking {
        val gate = LoadGate<String>(timeoutMs = 50)

        val thrown = assertFailsWith<IllegalStateException> { gate.await() }
        assertEquals("settings load timed out after 50ms", thrown.message)
        assertNull(gate.getOrNull())

        // The timeout was that caller's only: a later load still publishes to everyone.
        assertEquals("settings", gate.load { "settings" })
        assertEquals("settings", gate.await())
        assertEquals("settings", gate.ensureLoaded { "second" })
    }

    @Test
    fun `cancelling an awaiter does not poison the gate`() = runBlocking {
        val gate = LoadGate<String>()
        val pending = pendingAwait(gate)
        pending.cancel()
        assertFailsWith<CancellationException> { pending.await() }
        assertNull(gate.getOrNull())
        // The cancelled caller was that caller's only: a later load still
        // publishes, and ensureLoaded reuses it without a second open.
        assertEquals("settings", gate.load { "settings" })
        assertEquals("settings", gate.await())
        assertEquals("settings", gate.ensureLoaded { "second" })
    }

    @Test
    fun `load failure unblocks await and ensureLoaded exceptionally without retrying`() = runBlocking {
        val gate = LoadGate<String>()
        val calls = AtomicInt(0)

        supervisorScope {
            val pending = pendingAwait(gate)
            val thrown = assertFailsWith<IllegalStateException> {
                gate.load {
                    calls.incrementAndFetch()
                    error("corrupt settings")
                }
            }
            assertEquals("corrupt settings", thrown.message)
            assertNull(gate.getOrNull())

            withTimeout(2_000) {
                val fromAwait = assertFailsWith<IllegalStateException> { pending.await() }
                assertEquals("corrupt settings", fromAwait.message)
                val fromEnsure = assertFailsWith<IllegalStateException> {
                    gate.ensureLoaded { calls.incrementAndFetch(); "retry" }
                }
                assertEquals("corrupt settings", fromEnsure.message)
                val fromLoad = assertFailsWith<IllegalStateException> {
                    gate.load { calls.incrementAndFetch(); "retry" }
                }
                assertEquals("corrupt settings", fromLoad.message)
            }
            assertEquals(1, calls.load())
        }
    }

    @Test
    fun `ensureLoaded times out while its own initializer is stuck and does not start a second one`() = runBlocking {
        val gate = LoadGate<String>(timeoutMs = 100)
        val calls = AtomicInt(0)
        val entered = CompletableDeferred<Unit>()
        val release = CompletableDeferred<Unit>()

        try {
            // The initializer blocks its thread synchronously, so cancellation cannot preempt it;
            // the caller must still fail at its timeout instead of hanging until release.
            val thrown = assertFailsWith<IllegalStateException> {
                withTimeout(2_000) {
                    gate.ensureLoaded {
                        calls.incrementAndFetch()
                        entered.complete(Unit)
                        runBlocking { release.await() }
                        "settings"
                    }
                }
            }
            assertEquals("settings load timed out after 100ms", thrown.message)
            withTimeout(2_000) { entered.await() }
            assertNull(gate.getOrNull())

            // A later caller joins the same stuck initializer: bounded again, no second open.
            assertFailsWith<IllegalStateException> {
                withTimeout(2_000) { gate.ensureLoaded { calls.incrementAndFetch(); "second" } }
            }
            assertEquals(1, calls.load())

            // The timeout did not poison the gate: the stuck initializer still publishes.
            // Poll for the publish instead of gate.await(): await is bounded by
            // this gate's 100ms timeout, so a slow-to-resume initializer thread
            // would fail the test on scheduling, not on the publish it proves.
            release.complete(Unit)
            withTimeout(2_000) {
                while (gate.getOrNull() == null) delay(5)
                assertEquals("settings", gate.await())
                assertEquals("settings", gate.ensureLoaded { calls.incrementAndFetch(); "third" })
            }
            assertEquals(1, calls.load())
        } finally {
            // A failed assert must not leave the initializer's thread blocked for the process life.
            release.complete(Unit)
        }
    }

    @Test
    fun `ensureLoaded times out while a synchronous load initializer is stuck`() = runBlocking {
        val gate = LoadGate<String>(timeoutMs = 100)
        val calls = AtomicInt(0)
        val entered = CompletableDeferred<Unit>()
        val release = CompletableDeferred<Unit>()

        try {
            val loading = async(Dispatchers.IO) {
                gate.load {
                    calls.incrementAndFetch()
                    entered.complete(Unit)
                    runBlocking { release.await() }
                    "settings"
                }
            }
            withTimeout(2_000) { entered.await() }

            // Joining a stuck load must fail at the timeout, not block behind it.
            val thrown = assertFailsWith<IllegalStateException> {
                withTimeout(2_000) { gate.ensureLoaded { calls.incrementAndFetch(); "second" } }
            }
            assertEquals("settings load timed out after 100ms", thrown.message)
            assertEquals(1, calls.load())

            release.complete(Unit)
            withTimeout(2_000) {
                assertEquals("settings", loading.await())
                assertEquals("settings", gate.ensureLoaded { calls.incrementAndFetch(); "third" })
            }
            assertEquals(1, calls.load())
        } finally {
            // A failed assert must not leave the load thread blocked (runBlocking would wait on it).
            release.complete(Unit)
        }
    }

    @Test
    fun `cancelling an ensureLoaded caller does not cancel the initializer`() = runBlocking {
        val gate = LoadGate<String>()
        val calls = AtomicInt(0)
        val entered = CompletableDeferred<Unit>()
        val release = CompletableDeferred<Unit>()
        try {
            val caller = async(Dispatchers.IO) {
                gate.ensureLoaded {
                    calls.incrementAndFetch()
                    entered.complete(Unit)
                    runBlocking { release.await() }
                    "settings"
                }
            }
            withTimeout(2_000) { entered.await() }
            caller.cancel()
            assertFailsWith<CancellationException> { caller.await() }
            // The initializer is detached: it still publishes for everyone else,
            // and no second open runs for the next caller.
            release.complete(Unit)
            withTimeout(2_000) {
                assertEquals("settings", gate.await())
                assertEquals("settings", gate.ensureLoaded { calls.incrementAndFetch(); "second" })
            }
            assertEquals(1, calls.load())
        } finally {
            release.complete(Unit)
        }
    }

    @Test
    fun `non-positive timeout is rejected at construction`() {
        assertFailsWith<IllegalArgumentException> { LoadGate<String>(timeoutMs = 0) }
        assertFailsWith<IllegalArgumentException> { LoadGate<String>(timeoutMs = -1) }
    }

    @Test
    fun `initializer CancellationException fails awaiters instead of cancelling them`() = runBlocking {
        val gate = LoadGate<String>()
        val calls = AtomicInt(0)

        val thrown = assertFailsWith<IllegalStateException> {
            gate.load {
                calls.incrementAndFetch()
                throw CancellationException("initializer cancelled")
            }
        }
        assertEquals("settings load cancelled", thrown.message)
        assertTrue(thrown.cause is CancellationException)

        // Awaiters get the same failure, not a CancellationException that would
        // silently cancel their coroutine, and the gate stays poisoned (no retry).
        supervisorScope {
            val fromAwait = assertFailsWith<IllegalStateException> { gate.await() }
            assertEquals("settings load cancelled", fromAwait.message)
            val fromEnsure = assertFailsWith<IllegalStateException> {
                gate.ensureLoaded { calls.incrementAndFetch(); "retry" }
            }
            assertEquals("settings load cancelled", fromEnsure.message)
        }
        assertEquals(1, calls.load())
        assertNull(gate.getOrNull())
    }

    @Test
    fun `a dispatcher that refuses the launch does not brick the gate`() = runBlocking {
        // 500ms, not 100: the recovery ensureLoaded below must dispatch and
        // publish inside this same gate timeout, and 100ms judges IO
        // scheduling on a loaded machine, not the claim release.
        val gate = LoadGate<String>(timeoutMs = 500)
        val calls = AtomicInt(0)
        val refusing = object : CoroutineDispatcher() {
            override fun dispatch(context: CoroutineContext, block: Runnable) {
                error("dispatcher closed")
            }
        }

        // Whether the refusal throws to this caller or lands in the load scope's
        // handler (surfacing here as the bounded timeout), the claim is released:
        // the next caller can still load, and open runs exactly once, for it.
        assertFailsWith<IllegalStateException> {
            withTimeout(2_000) { gate.ensureLoaded(refusing) { calls.incrementAndFetch(); "never" } }
        }
        withTimeout(2_000) {
            assertEquals("settings", gate.ensureLoaded { calls.incrementAndFetch(); "settings" })
            assertEquals("settings", gate.await())
        }
        assertEquals(1, calls.load())
    }

    @Test
    fun `a dispatcher that refuses with CancellationException does not brick or cancel the caller`() = runBlocking {
        // 500ms for the recovery load's dispatch, as above.
        val gate = LoadGate<String>(timeoutMs = 500)
        val calls = AtomicInt(0)
        val refusing = object : CoroutineDispatcher() {
            override fun dispatch(context: CoroutineContext, block: Runnable) {
                // How a closed executor dispatcher refuses: cancellation, which
                // never reaches a CoroutineExceptionHandler.
                throw CancellationException("dispatcher closed")
            }
        }

        // The refusal is the dispatcher's, not this caller's: it must surface as
        // a plain failure (not cancel this coroutine), and the claim must be
        // released so the next caller can still load, exactly once.
        assertFailsWith<IllegalStateException> {
            withTimeout(2_000) { gate.ensureLoaded(refusing) { calls.incrementAndFetch(); "never" } }
        }
        withTimeout(2_000) {
            assertEquals("settings", gate.ensureLoaded { calls.incrementAndFetch(); "settings" })
            assertEquals("settings", gate.await())
        }
        assertEquals(1, calls.load())
    }

    @Test
    fun `a caller joining a claim whose dispatch is refused re-claims instead of timing out`() = runBlocking {
        val gate = LoadGate<String>(timeoutMs = 2_000)
        val calls = AtomicInt(0)
        val dispatchEntered = CompletableDeferred<Unit>()
        val releaseDispatch = CompletableDeferred<Unit>()
        val refusing = object : CoroutineDispatcher() {
            override fun dispatch(context: CoroutineContext, block: Runnable) {
                // Hold the claim open until the joiner below has provably
                // joined it, then refuse as a closed executor would.
                dispatchEntered.complete(Unit)
                runBlocking { releaseDispatch.await() }
                throw CancellationException("dispatcher closed")
            }
        }

        try {
            val first = async(Dispatchers.IO) {
                runCatching { gate.ensureLoaded(refusing) { calls.incrementAndFetch(); "never" } }
            }
            withTimeout(2_000) { dispatchEntered.await() }

            // The joiner, provably suspended inside ensureLoaded (marker queued
            // behind it on a one-thread dispatcher) while the first claim is held.
            val single = Dispatchers.IO.limitedParallelism(1)
            val joined = async(single) { gate.ensureLoaded { calls.incrementAndFetch(); "settings" } }
            withTimeout(2_000) { async(single) { }.await() }
            assertFalse(joined.isCompleted)

            releaseDispatch.complete(Unit)
            assertTrue(withTimeout(2_000) { first.await() }.isFailure)
            // Not a 2s timeout on an unstarted gate: the joiner re-claims and loads.
            assertEquals("settings", withTimeout(2_000) { joined.await() })
            assertEquals(1, calls.load())
        } finally {
            // A failed assert must not leave the dispatch thread blocked in runBlocking,
            // which would hang this test's runBlocking on its child instead of failing.
            releaseDispatch.complete(Unit)
        }
    }

    @Test
    fun `blank or relative files dir is rejected before the gate can be poisoned`() = runBlocking {
        assertFailsWith<IllegalArgumentException> { Settings.load("") }
        assertFailsWith<IllegalArgumentException> { Settings.load("  ") }
        assertFailsWith<IllegalArgumentException> { Settings.ensureLoaded("") }
        // Relative paths open a relative settings.json just like a blank one.
        assertFailsWith<IllegalArgumentException> { Settings.load(".") }
        assertFailsWith<IllegalArgumentException> { Settings.load("settings") }
        assertFailsWith<IllegalArgumentException> { Settings.ensureLoaded("files/settings") }
        // The filesystem root is absolute but is never an app files dir —
        // and neither are its aliases, which resolve to the root (or out of
        // the named dir) while passing a length-and-prefix check.
        assertFailsWith<IllegalArgumentException> { Settings.load("/") }
        assertFailsWith<IllegalArgumentException> { Settings.load("//") }
        assertFailsWith<IllegalArgumentException> { Settings.load("/.") }
        assertFailsWith<IllegalArgumentException> { Settings.load("/..") }
        assertFailsWith<IllegalArgumentException> { Settings.load("/a/..") }
        assertFailsWith<IllegalArgumentException> { Settings.ensureLoaded("//files") }
        // A NUL could truncate the path in native handling; never a files dir.
        assertFailsWith<IllegalArgumentException> { Settings.load("/files\u0000/evil") }
        assertFailsWith<IllegalArgumentException> { Settings.load("/files\n/evil") }
        // Dot segments anywhere, not just ones resolving to the root.
        assertFailsWith<IllegalArgumentException> { Settings.load("/a/./b") }
        assertFailsWith<IllegalArgumentException> { Settings.load("/a/b/../c") }
    }

    @Test
    fun `snapshot survives the native tunables call and carries background fields`() {
        // Before the .so loads tunables() throws an Error; the state dump that
        // consumes this map must still get the Kotlin-side settings.
        val snapshot = Settings.snapshot()
        assertTrue("backgroundSync" in snapshot)
        assertTrue("liveUpdatesOff" in snapshot)
        assertTrue("downloadFolder" in snapshot)
        // Presence only, never the value. Not assertEquals(false, ...): this
        // process may already have booted a signed-in core (the iOS AppCore
        // test shares it), so the boolean's value is order-dependent.
        assertTrue(snapshot["student"] is Boolean)
        // The same presence-only rule for every other student-owned value:
        // a regression putting the raw contact/course/sheet/avatar path (or
        // the chosen folder's URI) into the dump must fail here, whatever
        // account this process booted.
        for (key in listOf("avatar", "otpSource", "outingContact", "messTimings", "messSheet", "syncCourse")) {
            assertTrue(snapshot[key] is Boolean, key)
        }
        assertTrue(snapshot["downloadFolder"] in setOf("chosen", "default", "unasked"))
        // The paused label is student-facing text; presence only, like the rest.
        assertTrue(snapshot["syncPaused"] is Boolean)
    }
}
