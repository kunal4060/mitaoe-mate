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
import mitaoemate.data.username
import mitaoemate.data.enforceStoreCap
import mitaoemate.observability.flow
import mitaoemate.platform.nowMs
import mitaoemate.ui.agoMs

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
    // When the final status landed, so the row can age it ("· 2 h ago") instead
    // of a finished run's "Updated …" reading as current for the whole process
    // lifetime. Null while a run is in flight: progress is happening now.
    private var statusFinishedAtMs by mutableStateOf<Long?>(null)

    val status: String?
        get() = statusText.takeIf { sameFetchAllOwner(statusOwner, AppStore.view.account.username) }

    /** [status] aged against [now]: a final result carries how long ago it landed. */
    fun statusLabel(now: Long): String? =
        fetchAllStatusLabel(status, statusFinishedAtMs.takeIf { status != null }, now)

    private fun setStatus(owner: String?, text: String?, finishedAtMs: Long? = null) {
        statusOwner = owner
        statusText = text
        statusFinishedAtMs = finishedAtMs
    }

    /**
     * Only a real, named signed-in account may fetch, judged by identity alone
     * (see [fetchAllCanRun]): the demo standing is not consulted in either
     * direction, so a padded DEMO2026 cannot fetch while its standing still
     * reads false, and a real username is not blocked by a stale Demo
     * standing. Nobody named (blank/null) cannot fetch either. [localUser]
     * is the shell's LocalUser slice where the caller has one (More's row):
     * a real identity named there may fetch while the account slice still
     * names DEMO2026 or nobody, and the row and [start] judge the same pair.
     */
    fun canRun(localUser: String? = null): Boolean =
        fetchAllCanRun(AppStore.view.account.username, localUser)

    /** Set synchronously on the first tap: [running] only flips when Rust's push lands,
     *  so a double-tap (or a tap during a background run) launched a second sync whose
     *  deduped outcome overwrote the first run's status and re-ran the store cap. */
    private var inFlight = false

    fun start(localUser: String? = null) {
        if (!canRun(localUser) || running || inFlight) return
        inFlight = true
        // The status belongs to the account that started the run; a sign-out/in
        // mid-run must not inherit the previous account's result subtitle.
        // The owner is the real identity that authorised the run — the
        // account username when it names one, else the LocalUser slice —
        // trimmed, so the owner-bound rechecks below compare one identity
        // however either slice pads it. They still recheck against the live
        // account username: a run authorised by LocalUser alone keeps its
        // status (and the store cap) back until the account slice names
        // that same student, and never lands them on another account.
        val startedBy = fetchAllOwner(AppStore.view.account.username, localUser)
        setStatus(startedBy, "Starting…")
        AppScope.launch {
            try {
                val follow = launch {
                    AppStore.flow.map { it.fetchAllStatus }.distinctUntilChanged()
                        .collect { text ->
                            if (sameFetchAllOwner(startedBy, AppStore.view.account.username)) {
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
                val sameAccount = sameFetchAllOwner(startedBy, AppStore.view.account.username)
                setStatus(
                    startedBy,
                    if (!sameAccount) null else fetchAllFinalStatus(
                        result?.outcome,
                        result?.fetched ?: 0u,
                        result?.failed ?: 0u,
                    ),
                    finishedAtMs = if (sameAccount) nowMs() else null,
                )
                // Owner-scoped like the status above: a sign-out/in mid-run must
                // not run the store cap (which evicts cached files) against the
                // next account's store for a fetch it never started.
                if (sameFetchAllOwner(startedBy, AppStore.view.account.username)) {
                    flow("store.after_fetch_all") { enforceStoreCap(it) }
                }
            } finally {
                inFlight = false
            }
        }
    }
}

/**
 * [FetchAll.canRun]'s judgement: trimmed identity alone decides, guarded
 * multi-identity. A real identity named in either slice — [username] from
 * the account, [localUser] from the shell — may fetch whatever a stale
 * standing says, and wins over a DEMO2026 in the other slice; DEMO2026 in
 * any case, padded or not, is the demo and never fetches on its own (there
 * is no ERP session behind it, even before its standing flips to Demo);
 * blank/null in both slices names nobody, so there are no credentials to
 * fetch with.
 */
internal fun fetchAllCanRun(username: String?, localUser: String? = null): Boolean =
    fetchAllOwner(username, localUser) != null

/**
 * The real identity a FetchAll run belongs to: the account [username] when
 * it names one (trimmed, not DEMO2026), else the shell's [localUser] when
 * it does, else null — nobody real is named, so no run may start. The
 * account slice wins when both name a student, so the owner-bound status
 * rechecks keep comparing against the account they already compared.
 */
internal fun fetchAllOwner(username: String?, localUser: String? = null): String? =
    listOf(username, localUser)
        .mapNotNull { it?.trim()?.takeIf { name -> name.isNotEmpty() } }
        .firstOrNull { !it.equals("DEMO2026", ignoreCase = true) }

/**
 * Owner-bound recheck: [owner] (a run's trimmed real identity) is still the
 * live account [username], padding and case aside — the same identity
 * however either slice spells it, and never a blank owner matching a blank
 * account. A sign-out/in mid-run fails this, so the previous account's
 * status and store cap never land on the next account.
 */
internal fun sameFetchAllOwner(owner: String?, username: String?): Boolean {
    val namedOwner = owner?.trim()?.takeIf { it.isNotEmpty() } ?: return false
    val namedUser = username?.trim()?.takeIf { it.isNotEmpty() } ?: return false
    return namedOwner.equals(namedUser, ignoreCase = true)
}

private fun pages(count: UInt): String = if (count == 1u) "1 page" else "$count pages"

/**
 * The row subtitle for a finished FetchAll run. Honest about partial work in
 * both directions: a run that fetched nothing never reads "Updated 0 pages"
 * (DONE with every page failed is a failure, not a success), and a run that
 * stopped after fetching some pages says what landed before it stopped
 * instead of a bare failure — or, for a cancellation, silently reverting to
 * the idle subtitle as if nothing had happened.
 */
internal fun fetchAllFinalStatus(outcome: SyncOutcome?, fetched: UInt, failed: UInt): String =
    when (outcome) {
        SyncOutcome.DONE -> when {
            fetched > 0u && failed == 0u -> "Updated ${pages(fetched)}"
            fetched > 0u -> "Updated ${pages(fetched)} (${pages(failed)} couldn't load)"
            failed > 0u -> "Couldn't update — ${pages(failed)} couldn't load"
            else -> "Nothing updated — no pages were fetched"
        }
        SyncOutcome.REJECTED ->
            if (fetched > 0u) "Updated ${pages(fetched)}, then stopped — ERP didn't accept your password"
            else "Stopped — ERP didn't accept your password"
        SyncOutcome.STOPPED_AT_OTP ->
            if (fetched > 0u) "Updated ${pages(fetched)}, then stopped — sign in again to finish refreshing"
            else "Stopped — sign in again to finish refreshing"
        SyncOutcome.CANCELLED ->
            if (fetched > 0u) "Stopped — updated ${pages(fetched)} before cancelling"
            else "Refresh stopped — nothing was updated"
        // FAILED, or no result at all (the call itself threw): counts are not
        // claimed either way beyond pages Rust confirmed fetched.
        SyncOutcome.FAILED, null ->
            if (fetched > 0u) "Updated ${pages(fetched)}, then couldn't finish. Try again."
            else "Couldn't refresh right now. Try again."
    }

/**
 * A final status aged against [nowMs]: without the age, "Updated 1 page" from
 * hours ago sat on the row reading as the current state. In-flight progress
 * ([finishedAtMs] null) is happening now and carries no age. A stamp in the
 * future (clock moved back) ages to "just now" via [agoMs]'s clamp, never a
 * negative or future claim.
 */
internal fun fetchAllStatusLabel(status: String?, finishedAtMs: Long?, nowMs: Long): String? =
    when {
        status == null -> null
        finishedAtMs == null -> status
        else -> "$status · ${agoMs(finishedAtMs, nowMs)}"
    }
