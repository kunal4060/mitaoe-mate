package mitaoemate.data

import androidx.compose.runtime.*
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
import mitaoemate.platform.postMain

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

    fun started() {
        // CAS loop, not get-then-set: the count is read off-main (PushService)
        // and a lost update leaves `shown` stuck on or off for the process.
        while (true) {
            val n = started.get()
            if (started.compareAndSet(n, n + 1)) break
        }
        shownNow.value = true
        tell(true)
    }

    fun stopped() {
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
        AppScope.launch(Dispatchers.IO) {
            try {
                for (shown in events) {
                    // attempt, not runCatching: a cancellation must cancel
                    // (runCatching swallowed it and the loop kept draining
                    // in a dead scope), and an Error must reach the finally
                    // below instead of being logged as a per-event failure.
                    attempt { flow("app.shown") { f -> AppCore.await().run { appShown(f, shown); resumes() } } }
                        .onSuccess { n -> postMain { resumes = n.toInt() } }
                        .onFailure { Log.warn("app", "app_shown not told: ${it::class.simpleName}") }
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
    }
}
