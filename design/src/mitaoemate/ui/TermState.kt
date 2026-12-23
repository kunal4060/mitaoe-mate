package mitaoemate.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import mitaoemate.core.PageActivity
import mitaoemate.data.PageState
import mitaoemate.data.Problem
import mitaoemate.data.ProblemKind

/**
 * MITAOE direct entry (docs/SEMESTER-SYSTEM-FIX-H-23DEC.md): no screen
 * asks the student to choose a semester first — the ERP page prints the
 * current semester/session and the fetch reads it. Until that term is
 * discovered a semester screen (timetable, attendance, marks) degrades
 * in place instead of trapping the shell behind a picker: the loading
 * caption below while the first fetch runs, and [termUnknownState]'s
 * retryable in-screen problem when the core still reports the legacy
 * SEMESTER_NEEDED. The rest of the shell stays reachable either way.
 */

/**
 * [state] with a SEMESTER_NEEDED problem rewritten wherever the watch
 * surfaces it: the full-screen [PageState.Failed] when nothing is
 * cached, and the stale-refresh toast when cached data stayed on
 * screen ([PageState.Ready] + [PageActivity.Stale]). The core's copy
 * for that kind is the English current-term wording; the
 * title/message become the localised current-term copy and the
 * problem is always retryable: re-fetching is exactly how the term
 * gets discovered, and [PageScaffold] wires that retry to the page
 * refresh, which reconciles the semester first (Page.kt
 * `needsSemesterReconciliation`). Every other kind passes through untouched (an offline or
 * sign-in failure is never masked as a missing term), and a state the
 * remap leaves alone keeps its identity.
 */
fun <T> termUnknownState(state: PageState<T>, strings: AppStrings): PageState<T> = when (state) {
    is PageState.Failed -> {
        val problem = termUnknownProblem(state.problem, strings)
        if (problem === state.problem) state else PageState.Failed(problem)
    }
    is PageState.Ready -> {
        val activity = state.activity
        if (activity is PageActivity.Stale) {
            val problem = termUnknownProblem(activity.problem, strings)
            if (problem === activity.problem) state else state.copy(activity = PageActivity.Stale(problem))
        } else {
            state
        }
    }
    is PageState.Loading -> state
}

private fun termUnknownProblem(problem: Problem, strings: AppStrings): Problem =
    if (problem.kind != ProblemKind.SEMESTER_NEEDED) {
        problem
    } else {
        problem.copy(
            title = strings.noSemesters,
            message = strings.noSemestersBody,
            retryable = true,
        )
    }

/**
 * The inline loading caption a semester screen shows over its skeleton
 * while the first fetch discovers the current term from the ERP page.
 * A polite live region, as [PageScaffold]'s loading state is: the
 * skeleton carries no semantics, so without this a screen reader sat
 * in silence for the whole load.
 */
@Composable
fun TermLoadingLine(modifier: Modifier = Modifier) {
    val label = appStrings.currentTermLoading
    Box(
        modifier.fillMaxWidth().padding(horizontal = Space.page, vertical = Space.sm)
            .testTag("term.loading")
            .semantics {
                contentDescription = label
                liveRegion = LiveRegionMode.Polite
            },
        Alignment.Center,
    ) {
        UpdatedLine(0, refreshing = true, busy = label)
    }
}
