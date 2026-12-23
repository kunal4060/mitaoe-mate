package mitaoemate.ui

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertIs
import kotlin.test.assertSame
import kotlin.test.assertTrue
import mitaoemate.core.PageActivity
import mitaoemate.data.PageState
import mitaoemate.data.Problem
import mitaoemate.data.ProblemKind

/**
 * Term-undiscovered degradation (TermState.kt): a SEMESTER_NEEDED
 * problem becomes the localised current-term copy with an inline
 * retry, wherever it surfaces; every other problem and state passes
 * through untouched, so the shell is never gated on a semester pick
 * MITAOE's ERP does not ask for.
 */
class TermStateTest {
    private fun problem(kind: ProblemKind, retryable: Boolean = false) = Problem(
        kind,
        "Current term not found yet",
        "We couldn't read a current semester or session from your ERP account yet. Try again, or open the ERP to check your account.",
        "timetable.open",
        retryable = retryable,
        userInitiated = false,
        scope = null,
    )

    @Test
    fun semesterNeededFailureBecomesRetryableCurrentTermCopy() {
        val strings = appStrings(AppLanguage.English)
        val state = termUnknownState(PageState.Failed(problem(ProblemKind.SEMESTER_NEEDED)), strings)
        val failed = assertIs<PageState.Failed>(state)
        assertEquals(strings.noSemesters, failed.problem.title)
        assertEquals(strings.noSemestersBody, failed.problem.message)
        assertTrue(failed.problem.retryable)
        assertEquals(ProblemKind.SEMESTER_NEEDED, failed.problem.kind)
        assertEquals("timetable.open", failed.problem.flow)
    }

    @Test
    fun semesterNeededStaleToastRemapsAndKeepsData() {
        val strings = appStrings(AppLanguage.Hindi)
        val ready = PageState.Ready(
            data = "cached",
            updatedAt = 42L,
            activity = PageActivity.Stale(problem(ProblemKind.SEMESTER_NEEDED)),
        )
        val state = termUnknownState(ready, strings)
        val remapped = assertIs<PageState.Ready<String>>(state)
        assertEquals("cached", remapped.data)
        assertEquals(42L, remapped.updatedAt)
        val stale = assertIs<PageActivity.Stale>(remapped.activity)
        assertEquals(strings.noSemesters, stale.problem.title)
        assertTrue(stale.problem.retryable)
    }

    @Test
    fun otherProblemsAndStatesPassThroughUntouched() {
        val strings = appStrings(AppLanguage.English)
        for (kind in listOf(ProblemKind.OFFLINE, ProblemKind.SIGN_IN_NEEDED, ProblemKind.UNEXPECTED)) {
            val failed = PageState.Failed(problem(kind))
            assertSame(failed, termUnknownState(failed, strings))
            val ready = PageState.Ready("cached", 42L, PageActivity.Stale(problem(kind)))
            assertSame(ready, termUnknownState(ready, strings))
        }
        val loading = PageState.Loading("Waiting")
        assertSame(loading, termUnknownState(loading, strings))
        val idle = PageState.Ready("cached", 42L, PageActivity.Idle)
        assertSame(idle, termUnknownState(idle, strings))
    }
}
