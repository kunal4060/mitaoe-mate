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
 * ERP's semesters and the one pages show, from Rust's shell ([AppStore]; Rust keeps the pick and
 * a cache per semester). Pages are keyed on [selected], so picking another semester reloads every
 * open page. A real account's current term is fixed by ERP and picked by background discovery —
 * [selected] being null means discovery has not landed (or failed: see [problem]), not a picker
 * gate; only a demo/backup list with more than one option gates on choosing.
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
     * The cached list and pick (a page fetch caches the list too), without the network; returned
     * too, since [state] shows it only once Rust's push lands.
     */
    suspend fun readCache(flow: String): Semesters? =
        (offMain("ui.semesters", "read cache", flow) { AppCore.await().semesterReadCache(flow) } as? SemesterState.Ready)?.semesters

    suspend fun refresh(trigger: String) = flow("semesters.refresh") { f ->
        offMain("ui.semesters", "refresh", f) { AppCore.await().semesterRefresh(f, trigger) }
    }

    /**
     * Picks [id]: null when it took (or was already the pick), else the [Problem] to show.
     * Callers must surface it — a failed pick used to vanish into [AppScope]'s log, leaving
     * ChooseSemester's Continue looking dead and the settings sheet dismissing as if the
     * pick had worked.
     */
    suspend fun pick(id: String): Problem? = flow("semesters.select") { f ->
        // Throwable, not attempt's Exception: the contract is null-or-Problem,
        // and a native Error escaping left Continue looking dead again.
        val failure = try {
            withContext(Dispatchers.IO) { AppCore.await().semesterPick(f, id) }
            null
        } catch (e: CancellationException) {
            throw e
        } catch (e: Throwable) {
            Log.warn("ui.semesters", "pick failed: ${e::class.simpleName}", f, mapOf("semester" to id))
            problemOf(e, f).copy(userInitiated = true)
        }
        if (failure == null) {
            // The cold-start timetable prefetch ran for the old pick (or before any
            // pick); it must not seed the new semester's timetable screen.
            TimetablePrefetch.clear()
        }
        failure
    }

}
