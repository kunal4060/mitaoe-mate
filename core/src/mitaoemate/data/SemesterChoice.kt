package mitaoemate.data

import androidx.compose.runtime.*
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.withContext
import mitaoemate.core.PageActivity
import mitaoemate.core.SemesterState
import mitaoemate.core.Semesters
import mitaoemate.observability.Log
import mitaoemate.observability.flow

/**
 * ERP's semester labels and the one to display, from Rust's shell ([AppStore]).
 * [selected] is label-only: it names the term for headers/pickers and is never
 * a precondition — no page load, cache key, watch, refresh or cache clear in
 * the Kotlin core is keyed on it, and [selected] being null (label not learned
 * yet, or learning it failed: see [problem]) gates nothing. Picking another
 * label therefore reloads and clears nothing here; any screen that shows
 * label-specific data owns that choice itself. [readCache]/[refresh]/[pick]
 * exist for the explicit label surfaces (settings, picker, developer reset)
 * only — page code must not call them as a pre-step.
 */
object SemesterChoice {
    val state: SemesterState get() = AppStore.view.semesters

    val semesters: Semesters? get() = (state as? SemesterState.Ready)?.semesters

    val selected: String? get() = semesters?.selected

    val loading: Boolean
        get() = state.let { it is SemesterState.Loading || (it as? SemesterState.Ready)?.activity is PageActivity.Refreshing }

    val problem: Problem?
        get() = when (val s = state) {
            is SemesterState.Failed -> s.problem
            is SemesterState.Ready -> (s.activity as? PageActivity.Stale)?.problem
            SemesterState.None, SemesterState.Loading -> null
        }

    /**
     * The cached label list and pick, without the network; returned too, since
     * [state] shows it only once Rust's push lands. Explicit label surfaces
     * only — never a page-load pre-step.
     */
    suspend fun readCache(flow: String): Semesters? =
        (offMain("ui.semesters", "read cache", flow) { AppCore.await().semesterReadCache(flow) } as? SemesterState.Ready)?.semesters

    suspend fun refresh(trigger: String) = flow("semesters.refresh") { f ->
        offMain("ui.semesters", "refresh", f) { AppCore.await().semesterRefresh(f, trigger) }
    }

    /**
     * Picks the label [id]: null when it took (or was already the pick), else the
     * [Problem] to show. Callers must surface it — a failed pick used to vanish
     * into [AppScope]'s log, leaving ChooseSemester's Continue looking dead and
     * the settings sheet dismissing as if the pick had worked. A successful pick
     * clears no cache (page mirror, histories, timetable prefetch): those are
     * account-scoped, and the label is not a partition of them.
     */
    suspend fun pick(id: String): Problem? = flow("semesters.select") { f ->
        // Throwable, not attempt's Exception: the contract is null-or-Problem,
        // and a native Error escaping left Continue looking dead again.
        try {
            withContext(Dispatchers.IO) { AppCore.await().semesterPick(f, id) }
            null
        } catch (e: CancellationException) {
            throw e
        } catch (e: Throwable) {
            Log.warn("ui.semesters", "pick failed: ${e::class.simpleName}", f, mapOf("semester" to id))
            problemOf(e, f).copy(userInitiated = true)
        }
    }

}
