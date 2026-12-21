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
}
