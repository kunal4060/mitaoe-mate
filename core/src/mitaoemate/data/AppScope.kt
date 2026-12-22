package mitaoemate.data

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineExceptionHandler
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.withContext
import mitaoemate.observability.Log
import mitaoemate.platform.isMissingPlatformApi

/**
 * Process-wide scope on the main dispatcher for work that must outlive a screen or activity
 * (writes, page fetches, broadcast receivers, exit refreshes). Uses [SupervisorJob] so one
 * failure never cancels siblings, and logs uncaught errors.
 */
val AppScope: CoroutineScope = CoroutineScope(
    SupervisorJob() + Dispatchers.Main.immediate + CoroutineExceptionHandler { _, e ->
        // Class only: exception text can embed a bare secret/PII/path
        // the log scrubber cannot key on, and the log is shareable.
        // Contained: a log pipeline that itself throws (its platform
        // fallback is not total) must not turn a handled coroutine failure
        // into a process crash from inside the exception handler.
        runCatching { Log.warn("app", "uncaught coroutine error: ${e::class.simpleName}") }
    },
)

/**
 * [block] (system-service calls, disk) on [Dispatchers.IO]: the main thread only draws. A failure
 * is logged as "[what] failed" and gives null, never a crash: OEM builds (Samsung One UI) block,
 * throw, or omit flagged platform methods (`LinkageError`) in calls that AOSP doesn't.
 */
suspend fun <T> offMain(src: String, what: String, flow: String? = null, block: suspend () -> T): T? =
    try {
        withContext(Dispatchers.IO) { block() }
    } catch (e: CancellationException) {
        throw e
    } catch (e: Throwable) {
        val missing = e.isMissingPlatformApi()
        if (e !is Exception && !missing) throw e
        // Contained, as in the handler above: offMain promises null, never
        // a crash, and that promise includes its own logging.
        runCatching { Log.warn(src, "$what ${if (missing) "unavailable" else "failed"}: ${e::class.simpleName}", flow) }
        null
    }
