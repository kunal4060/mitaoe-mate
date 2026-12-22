package mitaoemate.data

import androidx.compose.runtime.*
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.IO
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import mitaoemate.observability.Log
import mitaoemate.observability.flow
import mitaoemate.platform.AtomicCounter
import mitaoemate.platform.AtomicFlag
import mitaoemate.platform.PlatformLock
import mitaoemate.platform.postMain
import mitaoemate.platform.withPlatformLock

/**
 * Whether the app is on screen, and how often it came back (open pages then refresh if old).
 * Rust counts the comebacks ([mitaoemate.core.Core.appShown]); [resumes] mirrors its count.
 */
object Foreground {
    var resumes by mutableIntStateOf(0)
        private set
    /**
     * Activities started and not stopped: a new MainActivity can start before the old one stops.
     * Kept for synchronous reads in `PushService` (before `AppCore.start` on background FCM wake),
     * `LiveWake`; Rust owns live-watch pause/resume and
     * the open-app sweep via [mitaoemate.core.Core.appShown].
     */
    private val started = AtomicCounter(0)
    val shown get() = started.get() > 0
    private val shownNow = MutableStateFlow(false)

    val shownFlow: StateFlow<Boolean> = shownNow

    /** Ordered channel drained by one IO coroutine, so Rust hears starts and stops in order without a dedicated thread. */
    private val events = Channel<Boolean>(Channel.UNLIMITED)
    private val draining = AtomicFlag(false)

    // Count, shownFlow and the event enqueue are one step: the CAS loops alone
    // let a concurrent start/stop pair publish shownNow (and tell Rust) in the
    // opposite order to the count they produced, leaving shownFlow stuck on
    // with no activity started (or off with one running).
    private val lock = PlatformLock()

    fun started() = withPlatformLock(lock) {
        // Saturating: an unbalanced started() must not wrap the count negative
        // and read as not shown for the rest of the process.
        while (true) {
            val n = started.get()
            if (started.compareAndSet(n, (n + 1L).coerceAtMost(Int.MAX_VALUE.toLong()).toInt())) break
        }
        shownNow.value = true
        tell(true)
    }

    fun stopped() = withPlatformLock(lock) {
        while (true) {
            val n = started.get()
            if (started.compareAndSet(n, (n - 1).coerceAtLeast(0))) break
        }
        shownNow.value = shown
        tell(false)
    }

    private fun tell(on: Boolean) {
        events.trySend(on)
        kick()
    }

    @OptIn(ExperimentalCoroutinesApi::class)
    private fun kick() {
        if (!draining.compareAndSet(false, true)) return
        try {
            AppScope.launch(Dispatchers.IO) {
                try {
                    for (shown in events) {
                        // attempt, not runCatching: a cancellation must cancel
                        // (runCatching swallowed it and the loop kept draining
                        // in a dead scope). An Error is per-event, though: letting
                        // it kill the drainer lost this start/stop, so Rust's
                        // on-screen count diverged from the activities until the
                        // next lifecycle event happened to re-tell it.
                        try {
                            val n = flow("app.shown") { f -> AppCore.await().run { appShown(f, shown); resumes() } }
                            // Rust counts in u32: a plain toInt() wraps past
                            // Int.MAX_VALUE to a negative resume count.
                            postMain { resumes = n.toLong().coerceIn(0L, Int.MAX_VALUE.toLong()).toInt() }
                        } catch (e: CancellationException) {
                            throw e
                        } catch (e: Throwable) {
                            Log.warn("app", "app_shown not told: ${e::class.simpleName}")
                        }
                    }
                } finally {
                    // The drainer died (Error, cancellation): without resetting
                    // the flag every later start/stop queued into the unlimited
                    // channel forever and Rust never heard another one. Reset
                    // and re-kick if events are still waiting; a tell() racing
                    // this either wins the CAS itself or is seen by isEmpty.
                    draining.set(false)
                    if (!events.isEmpty) kick()
                }
            }
        } catch (e: Throwable) {
            // The launch itself was refused: without resetting the flag, no
            // later start/stop would ever kick a drainer again. The queued
            // events stay for the next tell() to drain.
            draining.set(false)
            Log.warn("app", "app_shown drainer not started: ${e::class.simpleName}")
        }
    }
}
