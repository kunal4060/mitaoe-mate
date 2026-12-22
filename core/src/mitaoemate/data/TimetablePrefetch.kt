package mitaoemate.data

import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.IO
import kotlinx.coroutines.launch
import mitaoemate.core.ErpAttendanceCourse
import mitaoemate.core.Core
import mitaoemate.core.TimetableDay
import mitaoemate.observability.Log
import mitaoemate.observability.flow
import mitaoemate.platform.AtomicRef
import mitaoemate.platform.nowMs

data class TimetableExtraData(
    val days: List<TimetableDay>,
    val attendance: List<ErpAttendanceCourse>,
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
        // In Long: istDay saturates at Int.MIN_VALUE under a huge clock shift,
        // and today - offset then wrapped to a far-future Monday.
        val from = (today.toLong() - (today.toLong() + 3).mod(7))
            .coerceIn(Int.MIN_VALUE.toLong(), Int.MAX_VALUE.toLong()).toInt()
        val deferred = CompletableDeferred<TimetableExtraData?>()
        val entry = Entry(from, deferred)
        current.set(entry)
        AppScope.launch(Dispatchers.IO) {
            // Not runCatching: it swallowed CancellationException (the scope
            // then kept running as if alive) — and an Error must still
            // complete the deferred, or consume() hangs on it forever.
            val result = try {
                flow("timetable.days") { id ->
                    val days = attempt { core.timetableDays(id, from, WINDOW) }.getOrNull()
                        ?.takeIf { it.size >= MIN_DAYS }
                        ?: return@flow null
                    // Attendance is the optional extra: even a native Error
                    // reading it must not discard the days already fetched
                    // (attempt caught only Exception, so an Error nulled the
                    // whole prefetch in the outer catch).
                    val attendance = try {
                        core.cachedAttendance(id)?.courses.orEmpty()
                    } catch (e: CancellationException) {
                        throw e
                    } catch (_: Throwable) {
                        emptyList()
                    }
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
            } catch (e: CancellationException) {
                deferred.complete(null)
                current.compareAndSet(entry, null)
                throw e
            } catch (_: Throwable) {
                null
            }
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
        val e = current.get() ?: return null
        if (e.from != from) {
            current.compareAndSet(e, null)
            return null
        }
        // Claim after the await, not before: claiming first meant a consumer
        // cancelled while waiting (screen left) destroyed the prefetch for
        // the next mount. The CAS is still the one-shot claim — two
        // consumers awaiting the same entry, only the CAS winner gets it,
        // and a clear()/start() landing during the wait drops the result
        // instead of handing the departed student's week to the next screen.
        val result = e.deferred.await()
        return if (current.compareAndSet(e, null)) result else null
    }

    fun clear() {
        current.set(null)
    }
}
