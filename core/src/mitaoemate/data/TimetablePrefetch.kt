package mitaoemate.data

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.IO
import kotlinx.coroutines.launch
import mitaoemate.core.AttendanceCourse
import mitaoemate.core.Core
import mitaoemate.core.TimetableDay
import mitaoemate.observability.Log
import mitaoemate.observability.flow
import mitaoemate.platform.AtomicRef
import mitaoemate.platform.nowMs

data class TimetableExtraData(
    val days: List<TimetableDay>,
    val attendance: List<AttendanceCourse>,
)

/**
 * Cold-start prefetch of the current IST week's timetable agenda and cached attendance.
 * Launched right after [Core] is created so [TimetableScreen] mounts with data already in memory
 * instead of flashing a skeleton.
 */
object TimetablePrefetch {
    const val WINDOW = 42
    const val MIN_DAYS = 14

    private class Entry(val from: Int, val deferred: CompletableDeferred<TimetableExtraData?>)

    private val current = AtomicRef<Entry?>(null)

    fun start(core: Core) {
        val today = istDay(nowMs())
        val from = today - (today + 3).mod(7)
        val deferred = CompletableDeferred<TimetableExtraData?>()
        val entry = Entry(from, deferred)
        current.set(entry)
        AppScope.launch(Dispatchers.IO) {
            val result = runCatching {
                flow("timetable.days") { id ->
                    val days = attempt { core.timetableDays(id, from, WINDOW) }.getOrNull()
                        ?.takeIf { it.size >= MIN_DAYS }
                        ?: return@flow null
                    val attendance = runCatching { core.cachedAttendance(id)?.courses.orEmpty() }
                        .getOrDefault(emptyList())
                    Log.info(
                        "ui.timetable",
                        "days",
                        id,
                        mapOf(
                            "from" to "$from",
                            "days" to "${days.size}",
                            "attendance" to "${attendance.size}",
                            "prefetch" to "true",
                            "zone_note" to "${zoneNote(nowMs()) != null}",
                            "clock_shift_min" to "$clockShiftMin",
                        ),
                    )
                    TimetableExtraData(days, attendance)
                }
            }.getOrNull()
            deferred.complete(result)
            if (result == null) current.compareAndSet(entry, null)
        }
    }

    /** Atomically returns and clears the prefetched week synchronously if it already completed for [from]. */
    @OptIn(ExperimentalCoroutinesApi::class)
    fun takeIfReady(from: Int): TimetableExtraData? {
        val e = current.get() ?: return null
        if (e.from != from) {
            // Only clear the entry we judged: a clear/start racing us must
            // not lose the newer entry to our stale verdict.
            current.compareAndSet(e, null)
            return null
        }
        if (!e.deferred.isCompleted) return null
        // Claim atomically: two takers (a recompose racing trimMemory's
        // clear, say) must not both hand out the same week.
        if (!current.compareAndSet(e, null)) return null
        return runCatching { e.deferred.getCompleted() }.getOrNull()
    }

    /** Awaits and clears a matching in-flight or completed prefetch for [from], once. */
    suspend fun consume(from: Int): TimetableExtraData? {
        // getAndSet is the claim: the old read-then-null let two consumers
        // (or a consumer racing clear()) both take the same entry.
        val e = current.getAndSet(null) ?: return null
        if (e.from != from) return null
        return e.deferred.await()
    }

    fun clear() {
        current.set(null)
    }
}
