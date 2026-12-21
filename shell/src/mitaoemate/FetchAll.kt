package mitaoemate

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import mitaoemate.core.SyncKind
import mitaoemate.core.SyncOutcome
import mitaoemate.data.AppCore
import mitaoemate.data.AppScope
import mitaoemate.data.AppStore
import mitaoemate.data.attempt
import mitaoemate.data.enforceStoreCap
import mitaoemate.observability.flow

/**
 * More → Fetch all: every ERP page fetched now, in the foreground (`Core.sync`). Rust
 * deduplicates concurrent runs and reports progress via [AppStore]; [status] is the row's
 * subtitle. Sign-in is the student's own ERP login on this phone — if ERP wants a fresh
 * captcha, the run stops and says so. Flow `sync.all`.
 */
object FetchAll {
    val running: Boolean get() = AppStore.view.fetchAllRunning

    var status by mutableStateOf<String?>(null)
        private set

    fun start() {
        if (!running) status = "Starting…"
        AppScope.launch {
            val follow = launch {
                AppStore.flow.map { it.fetchAllStatus }.distinctUntilChanged()
                    .collect { text -> text?.let { status = it } }
            }
            val result = attempt { flow("sync.all") { f -> AppCore.await().sync(f, SyncKind.FETCH_ALL, null) } }.getOrNull()
            follow.cancel()
            status = when (result?.outcome) {
                SyncOutcome.DONE -> if (result.failed == 0u) "Updated ${result.fetched} pages" else "Updated ${result.fetched} pages (${result.failed} couldn't load)"
                SyncOutcome.REJECTED -> "Stopped — ERP didn't accept your password"
                SyncOutcome.FAILED, null -> "Couldn't refresh right now. Try again."
                SyncOutcome.CANCELLED -> null
                else -> "Stopped — sign in again to finish refreshing"
            }
            flow("store.after_fetch_all") { enforceStoreCap(it) }
        }
    }
}
