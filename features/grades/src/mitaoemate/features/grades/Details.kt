package mitaoemate.features.grades

import mitaoemate.data.orNull
import androidx.compose.runtime.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.withContext
import mitaoemate.core.GradeDetails
import mitaoemate.data.Activity
import mitaoemate.data.AppCore
import mitaoemate.data.problemOf
import mitaoemate.observability.Log
import mitaoemate.observability.flow
import mitaoemate.ui.showToast
import mitaoemate.data.attempt

/**
 * Map key for one course's breakdown. Length-prefixed: a plain
 * `"$semester/$courseId"` collides when an id itself contains "/"
 * (semester "a/b" + course "c" vs semester "a" + course "b/c"), which
 * would show one course's breakdown under another.
 */
internal fun detailsKey(semester: String, courseId: String): String = "${semester.length}:$semester/$courseId"

/**
 * Per-course mark breakdown: reads cached data on expand and fetches
 * only when uncached or a cut-off is ERP's "#" placeholder; refresh always fetches.
 */
@Stable
internal class Details {
    val loaded = mutableStateMapOf<String, GradeDetails>()
    val loading = mutableStateMapOf<String, Unit>()
    val failed = mutableStateMapOf<String, Unit>()

    suspend fun open(semester: String, courseId: String) {
        val key = detailsKey(semester, courseId)
        if (key in loading || loaded[key]?.placeholder == false) return
        flow("grades.details") { id ->
            val saved = loaded[key] ?: orNull { withContext(Dispatchers.IO) { AppCore.await().cachedGradeDetails(id, semester, courseId) } }
            // A duplicate row (or a refresh) can land fresher details
            // while this cache read is in flight; the stale saved copy
            // must not overwrite them and then suppress the fetch.
            val current = loaded[key]
            if (current == null && saved != null) loaded[key] = saved
            val effective = current ?: saved
            Log.info("ui.grades", "details open", id, mapOf("course" to courseId, "saved" to "${saved != null}", "placeholder" to "${effective?.placeholder}"))
            if (effective == null || effective.placeholder) fetch(id, semester, courseId, "open")
        }
    }

    suspend fun refresh(semester: String, courseId: String) = flow("grades.details") { id -> fetch(id, semester, courseId, "button") }

    private suspend fun fetch(id: String, semester: String, courseId: String, trigger: String) {
        val key = detailsKey(semester, courseId)
        if (key in loading) return
        loading[key] = Unit
        try {
            attempt {
                val fresh = Activity.track("Refreshing grade details", id) {
                    withContext(Dispatchers.IO) { AppCore.await().fetchGradeDetails(id, semester, courseId) }
                }
                loaded[key] = fresh
                failed.remove(key)
                Log.info("ui.grades", "details fresh", id, mapOf("course" to courseId, "trigger" to trigger, "sections" to "${fresh.sections.size}"))
            }.onFailure { e ->
                failed[key] = Unit
                val problem = problemOf(e, id).copy(userInitiated = trigger == "button")
                Log.warn("ui.grades", "details not fetched", id, mapOf("course" to courseId, "trigger" to trigger, "kind" to problem.kind.name))
                // Only for the button (or with "Show background errors").
                showToast(problem)
            }
        } finally {
            loading.remove(key)
        }
    }
}
