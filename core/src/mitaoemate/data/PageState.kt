package mitaoemate.data

import androidx.compose.runtime.staticCompositionLocalOf
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.flow.MutableSharedFlow
import mitaoemate.core.CoreError
import mitaoemate.core.PageActivity
import mitaoemate.core.problemToasts
import mitaoemate.core.problemOf as rustProblemOf
import mitaoemate.observability.Log

sealed interface PageState<out T> {
    /**
     * Nothing to show yet (no cache; the first fetch runs). [waiting]: the fetch is queued behind
     * other pages ("Waiting for Attendance to finish"), set after a moment (Rust's page watch).
     */
    data class Loading(val waiting: String? = null) : PageState<Nothing>

    data class Ready<T>(val data: T, val updatedAt: Long, val activity: PageActivity = PageActivity.Idle) : PageState<T>

    data class Failed(val problem: Problem) : PageState<Nothing>
}

/**
 * What went wrong, in words for the student (Rust's `Problem`): title, message (says what to do),
 * and the flow it happened in. `userInitiated`: the student asked for the work (a pull, a button,
 * a retry, a submit); false for automatic work (auto refresh, the sweep), which toasts only with
 * [Settings.showBackgroundErrors] ([toasts]).
 */
typealias Problem = mitaoemate.core.Problem

/**
 * SEMESTER_NEEDED: the current term label was not found yet. The selected
 * semester is label-only in the Kotlin core, so this kind triggers no
 * reconciliation, cache read or picker gate here — it surfaces in page state
 * like any other problem, and a retry re-fetches the page directly.
 */
typealias ProblemKind = mitaoemate.core.ProblemKind

val Problem.toasts: Boolean get() = problemToasts(this, Settings.current.showBackgroundErrors)

/**
 * Failures of automatic work that has no screen of its own (calendar and exam-day refreshes, the
 * sweep): [report] passes them on as [toasts] allow; the app shows each as a toast.
 */
object BackgroundProblems {
    val shown = MutableSharedFlow<Problem>(extraBufferCapacity = 1, onBufferOverflow = BufferOverflow.DROP_OLDEST)

    fun report(e: Throwable, flow: String) {
        // Called from failure handlers: mapping/toast-checking is native, and
        // an Error there must not replace the handled failure with a crash.
        try {
            problemOf(e, flow).copy(userInitiated = false).takeIf { it.toasts }?.let { shown.tryEmit(it) }
        } catch (t: Throwable) {
            Log.warn("app", "background problem not shown: ${t::class.simpleName}", flow)
        }
    }
}

fun interface InspectorOpener {
    fun open(flow: String)
}

val LocalInspector = staticCompositionLocalOf { InspectorOpener {} }

/**
 * [block]'s value or failure, like `runCatching`, but a cancellation still cancels: a
 * cancelled coroutine has to stop, not count as a failed call. Inline, so [block] may suspend
 * and return from its caller.
 */
inline fun <T> attempt(block: () -> T): Result<T> = try {
    Result.success(block())
} catch (e: CancellationException) {
    throw e
} catch (e: Exception) {
    Result.failure(e)
}

inline fun <T> orNull(block: () -> T): T? = attempt(block).getOrNull()

/** Maps [e] to a [Problem] in words for the student. */
fun problemOf(e: Throwable, flow: String): Problem =
    (e as? CoreError)?.let { rustProblemOf(it, flow, false) }
        ?: Problem(ProblemKind.UNEXPECTED, "Something went wrong", UNEXPECTED, flow, retryable = true, userInitiated = true, scope = null)

// No "tap Details": Details is the debug-only Inspector log (blocked in
// release), so that sentence sent release students to a missing button.
// Same next step as Rust's UNEXPECTED (problem.rs).
private const val UNEXPECTED = "Try again in a moment — if it keeps happening, update MITAOE Mate and try again."
