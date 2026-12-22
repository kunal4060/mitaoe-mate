package mitaoemate

import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class OpenRequestTest {
    private fun pending(
        expiresAtMs: Long = 10_000,
        expectedTopKey: String? = null,
        conditional: Boolean = false,
        screen: String = "docs",
    ) = OpenRequest.Pending(1, screen, expiresAtMs, expectedTopKey, conditional, null, null)

    @Test
    fun `a stale open is dropped`() {
        // Made while no shell was up (boot, sign-in): by the time the shell appears it has
        // expired, so it must not yank the student to that screen then.
        assertFalse(openRequestLands(pending(expiresAtMs = 1_000), "timetable", now = 1_001))
        assertTrue(openRequestLands(pending(expiresAtMs = 1_000), "timetable", now = 1_000))
    }

    @Test
    fun `an import finishing after the student moved on does not hijack navigation`() {
        val import = pending(expectedTopKey = "timetable", conditional = true)
        assertFalse(openRequestLands(import, "attendance", now = 5_000))
        assertFalse(openRequestLands(import, "detail:coursepage", now = 5_000))
    }

    @Test
    fun `an import finishing where the student still is lands in Docs`() {
        val import = pending(expectedTopKey = "timetable", conditional = true)
        assertTrue(openRequestLands(import, "timetable", now = 5_000))
        // Already in Docs themselves: landing is a no-op, not a hijack.
        assertTrue(openRequestLands(import, "docs", now = 5_000))
    }

    @Test
    fun `a cold-start import lands on whatever the shell opens on, while fresh`() {
        // No shell was up when the share arrived, so there is no expected screen; freshness
        // is the only guard.
        val import = pending(expectedTopKey = null, conditional = true)
        assertTrue(openRequestLands(import, "timetable", now = 5_000))
        assertFalse(openRequestLands(pending(expiresAtMs = 1_000, conditional = true), "timetable", now = 5_000))
    }

    @Test
    fun `an import landing does not replace a waiting outside open`() {
        // Notification tap during boot, then a shared-file import finishes before the
        // shell is up: the screen the student asked for must survive.
        val open = OpenRequest()
        open.request("inbox")
        open.requestIfStillOn("docs", null, "Added to Docs", "The shared file is in Docs.")
        assertEquals("inbox", open.pending?.screen)
        // With nothing waiting, the import landing is recorded as before.
        val idle = OpenRequest()
        idle.requestIfStillOn("docs", "timetable", null, null)
        assertEquals("docs", idle.pending?.screen)
    }

    @Test
    fun `a replaced or suppressed import keeps its dropped toast queued for the shell`() {
        // The shell only toasts a dropped request it consumes, so a conditional import
        // replaced by an outside open (or a second import), or suppressed by a waiting
        // outside open, used to lose the single-file completion toast entirely.
        val replaced = OpenRequest()
        replaced.requestIfStillOn("docs", "timetable", "Added to Docs", "The shared file is in Docs.")
        replaced.request("inbox")
        assertEquals("inbox", replaced.pending?.screen)
        assertEquals(listOf("Added to Docs" to "The shared file is in Docs."), replaced.takeOrphanedToasts())
        // Taking clears the queue: the shell must not re-toast on the next request.
        assertEquals(emptyList(), replaced.takeOrphanedToasts())

        val suppressed = OpenRequest()
        suppressed.request("inbox")
        suppressed.requestIfStillOn("docs", null, "Added to Docs", "The shared file is in Docs.")
        assertEquals("inbox", suppressed.pending?.screen)
        assertEquals(listOf("Added to Docs" to "The shared file is in Docs."), suppressed.takeOrphanedToasts())

        val secondImport = OpenRequest()
        secondImport.requestIfStillOn("docs", "timetable", "Added to Docs", "The shared file is in Docs.")
        secondImport.requestIfStillOn("docs", "timetable", "Added to Docs", "The shared file is in Docs.")
        // Identical consecutive toasts collapse instead of queueing a duplicate.
        assertEquals(listOf("Added to Docs" to "The shared file is in Docs."), secondImport.takeOrphanedToasts())

        // A burst while no shell is up is capped, oldest first out, never unbounded.
        val burst = OpenRequest()
        burst.request("inbox")
        repeat(OpenRequest.MAX_ORPHANED_TOASTS + 2) { i ->
            burst.requestIfStillOn("docs", null, "Added $i", "body $i")
        }
        assertEquals(
            (2..OpenRequest.MAX_ORPHANED_TOASTS + 1).map { "Added $it" to "body $it" },
            burst.takeOrphanedToasts(),
        )
    }

    @Test
    fun `expiry is judged on the monotonic clock, not the wall clock`() {
        // A wall-clock step must neither keep a stale request alive nor drop a
        // fresh one: the stored expiry is monotonic-now plus the TTL.
        val open = OpenRequest()
        // Bracket the request: the expiry is monotonic-now plus the TTL, so it lies
        // between the two readings plus the TTL however long the test process stalls
        // between them (a fixed slack window flaked on a >5s stall, and a wall-clock
        // expiry would land nowhere near either bound).
        val before = monotonicMs()
        open.request("inbox")
        val after = monotonicMs()
        val expires = open.pending?.expiresAtMs ?: 0L
        assertTrue(
            expires in (before + OpenRequest.EXTERNAL_TTL_MS)..(after + OpenRequest.EXTERNAL_TTL_MS),
            "$expires not in ${before + OpenRequest.EXTERNAL_TTL_MS}..${after + OpenRequest.EXTERNAL_TTL_MS}",
        )
    }

    @Test
    fun `an outside open is not conditional on the current screen`() {
        assertTrue(openRequestLands(pending(screen = "inbox"), "settings", now = 5_000))
    }
}
