package mitaoemate.data

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class ProblemCopyTest {
    @Test
    fun unexpectedCopyNamesNoDebugOnlyDetails() {
        // Details is the Inspector flow log, blocked in release: the
        // generic message must not send a release student to it (the
        // same rule Rust's UNEXPECTED test pins in problem/tests.rs).
        val problem = problemOf(RuntimeException("boom"), "timetable.open")
        assertEquals(ProblemKind.UNEXPECTED, problem.kind)
        assertEquals("Something went wrong", problem.title)
        assertEquals(
            "Try again in a moment — if it keeps happening, update MITAOE Mate and try again.",
            problem.message,
        )
        assertTrue("Details" !in problem.message, problem.message)
        assertTrue(problem.retryable)
    }
}
