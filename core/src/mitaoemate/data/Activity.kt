package mitaoemate.data

import kotlin.coroutines.cancellation.CancellationException
import mitaoemate.core.ActivityEntry
import mitaoemate.core.ActivityRun
import mitaoemate.core.TrackEnd
import mitaoemate.observability.Inspector
import mitaoemate.observability.Log

val ActivityEntry.isRunning: Boolean get() = run is ActivityRun.Running

val ActivityEntry.ms: Long?
    get() = when (val r = run) {
        is ActivityRun.Done -> r.ms
        is ActivityRun.Failed -> r.ms
        is ActivityRun.Cancelled -> r.ms
        ActivityRun.Running -> null
    }

val ActivityEntry.problem: Problem? get() = (run as? ActivityRun.Failed)?.problem

/**
 * Work that talks to ERP, for the app bar ("Refreshing attendance…") and its recent-activity
 * sheet. Rust keeps the list (running entries oldest first, then finished newest first) in
 * [AppStore.view.activity]. Each entry is one flow, so "Details" opens it in the Inspector.
 */
object Activity {
    /**
     * Rust's list cut to the current account's epoch ([Inspector.historyCutoff], LOW-7):
     * the tracker is process-wide and sign-out does not clear it, so unfiltered the next
     * account inherited the previous one's labels, failures and offline state here too.
     * Reading the cutoff also observes the identity, applying a sign-out or switch that
     * no Inspector surface has read since.
     */
    val entries: List<ActivityEntry>
        get() {
            val since = Inspector.historyCutoff()
            return AppStore.view.activity.filter { it.startedAt >= since }
        }

    val latestFinished: ActivityEntry? get() = entries.firstOrNull { !it.isRunning }

    val offline: Boolean get() = latestFinished?.problem?.kind == ProblemKind.OFFLINE

    suspend fun <T> track(label: String, flow: String, block: suspend () -> T): T {
        // Awaited inside the same containment as trackStart below: a terminal
        // boot failure completing await() with its Error stopped the block
        // from ever running, though tracking is only observability — the
        // block (which may have a local fallback) must get its own chance
        // and fail, if it must, on its own terms. Cancellation still
        // cancels: failBoot converts a boot CancellationException, so one
        // arriving here is the caller's.
        val core = try {
            AppCore.await()
        } catch (e: CancellationException) {
            throw e
        } catch (e: Throwable) {
            Log.warn("activity", "track unavailable: ${e::class.simpleName}", flow)
            null
        }
        // Tracking is observability, never the work: a start/end that throws (the
        // push into the shell rides these calls) must not stop the block, mask its
        // failure, or turn its success into a failure the caller retries. Logged
        // by class only, like the other housekeeping paths.
        val id = try {
            core?.trackStart(flow, label)
        } catch (e: Throwable) {
            // No CancellationException carve-out: trackStart/trackEnd are
            // non-suspending, so one thrown here is the native call's own,
            // not the caller's cancellation (a cancelled caller still
            // cancels at the block's first suspension) — rethrowing it
            // stopped the block, or turned its success into a cancellation.
            // Throwable, not Exception: a native-load Error from the shell push
            // must not stop the block either (as enforceStoreCap's housekeeping).
            Log.warn("activity", "track start failed: ${e::class.simpleName}", flow)
            null
        }
        fun end(make: () -> TrackEnd) {
            val trackId = id ?: return
            try {
                core?.trackEnd(flow, trackId, make())
            } catch (e: Throwable) {
                Log.warn("activity", "track end failed: ${e::class.simpleName}", flow)
            }
        }
        return try {
            block().also { end { TrackEnd.Done } }
        } catch (e: CancellationException) {
            end { TrackEnd.Cancelled }
            throw e
        } catch (e: Throwable) {
            end { TrackEnd.Failed(problemOf(e, flow)) }
            throw e
        }
    }

    fun snapshot(): Map<String, Any?> {
        val all = entries
        return mapOf(
            "running" to all.filter { it.isRunning }.map { it.label },
            "recent" to all.filterNot { it.isRunning }.take(5).map {
                mapOf("label" to it.label, "ms" to it.ms, "problem" to it.problem?.kind?.name, "flow" to it.flow)
            },
        )
    }
}
