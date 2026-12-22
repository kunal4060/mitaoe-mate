package mitaoemate.data

import kotlin.test.Test
import kotlin.test.assertEquals
import mitaoemate.core.PlatformCleanup

class AppCoreCleanupTest {
    private class Holder : CoreHolder()

    @Test
    fun `cleanups before a handler is set replay once when it lands`() {
        val holder = Holder()
        // A widget/worker-started process: the demo gate forgets the student
        // before MainActivity installs the handler. Dropping these would leave
        // the forgotten student's surfaces up.
        holder.cleanUp(PlatformCleanup.STUDENT_FORGOTTEN)
        holder.cleanUp(PlatformCleanup.STUDENT_FORGOTTEN)
        holder.cleanUp(PlatformCleanup.MAIL_SOURCES_CHANGED)

        val seen = mutableListOf<PlatformCleanup>()
        holder.onPlatformCleanup = { seen += it }
        assertEquals(
            listOf(PlatformCleanup.STUDENT_FORGOTTEN, PlatformCleanup.MAIL_SOURCES_CHANGED),
            seen,
        )

        // Once set, later cleanups dispatch directly and a replacement
        // handler replays nothing.
        holder.cleanUp(PlatformCleanup.STUDENT_FORGOTTEN)
        val replacement = mutableListOf<PlatformCleanup>()
        holder.onPlatformCleanup = { replacement += it }
        assertEquals(
            listOf(
                PlatformCleanup.STUDENT_FORGOTTEN,
                PlatformCleanup.MAIL_SOURCES_CHANGED,
                PlatformCleanup.STUDENT_FORGOTTEN,
            ),
            seen,
        )
        assertEquals(emptyList(), replacement)
    }

    @Test
    fun `a throwing handler neither skips replay nor throws to the caller`() {
        val holder = Holder()
        holder.cleanUp(PlatformCleanup.STUDENT_FORGOTTEN)
        holder.cleanUp(PlatformCleanup.MAIL_SOURCES_CHANGED)
        val seen = mutableListOf<PlatformCleanup>()
        // Replay: the first handler throw must not skip the second kind —
        // a skipped STUDENT_FORGOTTEN leaves the forgotten student's
        // surfaces up. Direct dispatch likewise must not throw back into
        // the Rust callback that called cleanUp.
        holder.onPlatformCleanup = { seen += it; error("handler boom") }
        assertEquals(
            listOf(PlatformCleanup.STUDENT_FORGOTTEN, PlatformCleanup.MAIL_SOURCES_CHANGED),
            seen,
        )
        holder.cleanUp(PlatformCleanup.STUDENT_FORGOTTEN)
        assertEquals(3, seen.size)
    }

    @Test
    fun `interleaved duplicates replay once each in first-seen order`() {
        val holder = Holder()
        holder.cleanUp(PlatformCleanup.MAIL_SOURCES_CHANGED)
        holder.cleanUp(PlatformCleanup.STUDENT_FORGOTTEN)
        holder.cleanUp(PlatformCleanup.MAIL_SOURCES_CHANGED)
        val seen = mutableListOf<PlatformCleanup>()
        holder.onPlatformCleanup = { seen += it }
        assertEquals(
            listOf(PlatformCleanup.MAIL_SOURCES_CHANGED, PlatformCleanup.STUDENT_FORGOTTEN),
            seen,
        )
    }

    @Test
    fun `cleanups after the handler is cleared queue for the next one`() {
        val holder = Holder()
        holder.onPlatformCleanup = { }
        holder.onPlatformCleanup = null
        holder.cleanUp(PlatformCleanup.STUDENT_FORGOTTEN)
        val seen = mutableListOf<PlatformCleanup>()
        holder.onPlatformCleanup = { seen += it }
        assertEquals(listOf(PlatformCleanup.STUDENT_FORGOTTEN), seen)
    }

    @Test
    fun `clearing before any handler is set does not drop queued cleanups`() {
        val holder = Holder()
        holder.cleanUp(PlatformCleanup.STUDENT_FORGOTTEN)
        // A null assignment with nothing installed yet (an activity tearing
        // down before it ever installed its handler) must not discard the
        // queue: the next handler still owes the forgotten student its
        // cleanup replay.
        holder.onPlatformCleanup = null
        val seen = mutableListOf<PlatformCleanup>()
        holder.onPlatformCleanup = { seen += it }
        assertEquals(listOf(PlatformCleanup.STUDENT_FORGOTTEN), seen)
    }
}
