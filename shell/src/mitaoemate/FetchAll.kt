package mitaoemate

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import mitaoemate.core.SyncKind
import mitaoemate.core.SyncOutcome
import mitaoemate.data.AppScope
import mitaoemate.data.AppStore
import mitaoemate.data.attempt
import mitaoemate.data.coreFlow
import mitaoemate.data.demo
import mitaoemate.data.username
import mitaoemate.data.enforceStoreCap
import mitaoemate.observability.flow

/**
 * More → Fetch all: every ERP page fetched now, in the foreground (`Core.sync`). Rust
 * deduplicates concurrent runs and reports progress via [AppStore]; [status] is the row's
 * subtitle. Sign-in is the student's own ERP login on this phone — if ERP wants a fresh
 * captcha, the run stops and says so. Flow `sync.all`. Never runs for the demo account:
 * there is no ERP session to fetch with, and the demo is offline sample data only.
 */
object FetchAll {
    val running: Boolean get() = AppStore.view.fetchAllRunning

    // Owner-scoped, not just guarded while a run is in flight: this object is
    // process-wide, so a finished run's subtitle otherwise survived sign-out and
    // showed under the next account that signed in on this phone.
    private var statusOwner by mutableStateOf<String?>(null)
    private var statusText by mutableStateOf<String?>(null)

    val status: String?
        get() = statusText.takeIf {
            statusOwner != null && statusOwner.equals(AppStore.view.account.username, ignoreCase = true)
        }

    private fun setStatus(owner: String?, text: String?) {
        statusOwner = owner
        statusText = text
    }

    /**
     * Only a real, non-demo signed-in account may fetch. Judged by identity as well as
     * standing, like App's demo gate: during sign-in/out transitions the account can name
     * DEMO2026 (or nobody) while `demo` still reads false, and fetching then would try an
     * ERP login with demo/no credentials.
     */
    val canRun: Boolean
        get() {
            val account = AppStore.view.account
            val user = account.username
            return !user.isNullOrBlank() && !user.equals("DEMO2026", ignoreCase = true) && !account.demo
        }

    /** Set synchronously on the first tap: [running] only flips when Rust's push lands,
     *  so a double-tap (or a tap during a background run) launched a second sync whose
     *  deduped outcome overwrote the first run's status and re-ran the store cap. */
    private var inFlight = false

    fun start() {
        if (!canRun || running || inFlight) return
        inFlight = true
        // The status belongs to the account that started the run; a sign-out/in
        // mid-run must not inherit the previous account's result subtitle.
        val startedBy = AppStore.view.account.username
        setStatus(startedBy, "Starting…")
        AppScope.launch {
            try {
                val follow = launch {
                    AppStore.flow.map { it.fetchAllStatus }.distinctUntilChanged()
                        .collect { text ->
                            if (startedBy != null && startedBy.equals(AppStore.view.account.username, ignoreCase = true)) {
                                text?.let { setStatus(startedBy, it) }
                            }
                        }
                }
                // coreFlow, not a bare flow: AppScope is Main.immediate, so a direct
                // sync() ran Rust's async work between its suspension points on the
                // main thread — competing with the progress collector above and the
                // UI for the whole fetch. coreFlow puts the call on IO like every
                // other Core call; status updates still land here on Main.
                val result = attempt { coreFlow("sync.all") { core, f -> core.sync(f, SyncKind.FETCH_ALL, null) } }.getOrNull()
                // Join, not just cancel: a progress emission already in flight could
                // land after the final status below and leave a stale "Fetching…"
                // subtitle on a run that has finished.
                follow.cancelAndJoin()
                setStatus(startedBy, if (startedBy == null || !startedBy.equals(AppStore.view.account.username, ignoreCase = true)) null else when (result?.outcome) {
                    SyncOutcome.DONE -> if (result.failed == 0u) "Updated ${result.fetched} pages" else "Updated ${result.fetched} pages (${result.failed} couldn't load)"
                    SyncOutcome.REJECTED -> "Stopped — ERP didn't accept your password"
                    SyncOutcome.FAILED, null -> "Couldn't refresh right now. Try again."
                    SyncOutcome.CANCELLED -> null
                    else -> "Stopped — sign in again to finish refreshing"
                })
                // Owner-scoped like the status above: a sign-out/in mid-run must
                // not run the store cap (which evicts cached files) against the
                // next account's store for a fetch it never started.
                if (startedBy != null && startedBy.equals(AppStore.view.account.username, ignoreCase = true)) {
                    flow("store.after_fetch_all") { enforceStoreCap(it) }
                }
            } finally {
                inFlight = false
            }
        }
    }
}
