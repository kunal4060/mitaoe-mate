package mitaoemate

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertSame
import kotlin.test.assertTrue
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.runBlocking

class WidgetAttemptTest {
    @Test
    fun successPassesThrough() {
        assertEquals(42, widgetAttempt { 42 }.getOrThrow())
    }

    @Test
    fun exceptionDegrades() {
        val failure = IllegalStateException("no cache")
        assertSame(failure, widgetAttempt<Unit> { throw failure }.exceptionOrNull())
    }

    @Test
    fun linkageErrorDegrades() {
        // A failed Rust .so load reaches cached() as an Error, not an Exception;
        // it must degrade to the empty face instead of aborting provideGlance.
        val unsatisfied = UnsatisfiedLinkError("libmitaoemate.so")
        assertSame(unsatisfied, widgetAttempt<Unit> { throw unsatisfied }.exceptionOrNull())
        val missingClass = NoClassDefFoundError("mitaoemate/core/Core")
        assertSame(missingClass, widgetAttempt<Unit> { throw missingClass }.exceptionOrNull())
    }

    @Test
    fun linkageErrorDegradesFromSuspendBlock() {
        // cached()/loadSettings() run suspend blocks through the guard.
        val result = runBlocking {
            widgetAttempt { throw UnsatisfiedLinkError("libmitaoemate.so") }
        }
        assertTrue(result.exceptionOrNull() is UnsatisfiedLinkError)
    }

    @Test
    fun cancellationStillCancels() {
        assertFailsWith<CancellationException> {
            widgetAttempt<Unit> { throw CancellationException("cancelled") }
        }
    }

    @Test
    fun outOfMemoryStillPropagates() {
        // Deliberate: VM distress is not degraded to an empty face.
        assertFailsWith<OutOfMemoryError> {
            widgetAttempt<Unit> { throw OutOfMemoryError("test") }
        }
    }
}
