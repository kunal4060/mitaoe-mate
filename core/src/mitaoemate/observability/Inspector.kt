package mitaoemate.observability

import kotlin.concurrent.Volatile
import kotlin.coroutines.cancellation.CancellationException
import kotlin.time.Duration.Companion.milliseconds
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.IO
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.stateIn
import mitaoemate.core.AppPhase
import mitaoemate.core.LogView
import mitaoemate.core.Run
import mitaoemate.data.AppStore
import mitaoemate.platform.PlatformLock
import mitaoemate.platform.deleteFileIfExists
import mitaoemate.platform.nowMs
import mitaoemate.platform.readFileBytes
import mitaoemate.platform.withPlatformLock
import mitaoemate.platform.writeFileBytes

/**
 * The Inspector's and Activity's data: Rust's [LogView] over the app's log files
 * (`cache/logs/app.jsonl` + `.1`, Kotlin and Rust lines), tailed while collected.
 */
object Inspector {
    /** When this process attached (epoch ms): flows older without an end were cut off. */
    @Volatile
    var startedAt = 0L
        private set

    // Written on whichever thread starts the core (main, a worker, a tile), read on IO
    // by the tail and the export and on main by Activity: volatile, and published last
    // in attach so a reader that sees the dir also sees startedAt.
    @Volatile
    private var attachedDir: String? = null

    /** The cache folder the logs and the saved Activity history live in; empty before [attach]. */
    val cacheDir: String get() = attachedDir.orEmpty()

    internal fun attach(cacheDir: String) {
        // A blank dir is no attach: publishing it would point the tail at a
        // cwd-relative `logs/` and the export at `/share`, and stamp
        // startedAt for a process that never really attached.
        if (cacheDir.isBlank()) return
        startedAt = nowMs()
        attachedDir = cacheDir
    }

    // Activity-history isolation (LOW-7): runs carry no account tag — they are
    // rebuilt from the log files and the saved `activity.jsonl`, both of which
    // survive sign-out — so the next account read the previous one's Activity
    // and Sync history. The epoch below is the tag instead: [historyEpoch] is
    // the account the visible history belongs to and the moment its epoch
    // began; only runs starting at or after it show (see [runs] and
    // `Activity.entries`). It is persisted in `activity-owner.txt` next to
    // the saved history, so the same account keeps its older history across
    // restarts while a different one never inherits it. Sign-out (or a direct
    // account switch) starts a fresh epoch at that moment and deletes the
    // saved history; signing in after a sign-out adopts that epoch, so the
    // login runs themselves still show. Identity is read from [AppStore]'s
    // phase — every signed-in phase names its user — because no caller in
    // scope runs on sign-out to tell us; the tail's watch and the app bar's
    // entry read both re-observe it. Booting/BootFailed settle nothing: the
    // placeholder is signed out, and clearing on it would wipe the restored
    // account's history at every start.
    private val historyLock = PlatformLock()
    private var historyEpoch = HistoryEpoch(owner = null, since = 0L)
    private var historyTagDir: String? = null

    /**
     * The start of the current account's activity epoch (epoch ms): runs that
     * started before it are a previous account's and must not show. Observing
     * the identity is part of the read, so a sign-out or switch is applied by
     * whichever surface reads first; the file work happens only on a change.
     * Total: a failed tag read/write or saved-history delete only loses the
     * persistence, never the in-process cutoff, and never throws into the
     * tail or composition.
     */
    internal fun historyCutoff(): Long {
        var cleared = false
        val since = withPlatformLock(historyLock) {
            cleared = observeHistoryLocked()
            historyEpoch.since
        }
        // Outside the lock, and no username: the log is shareable.
        if (cleared) Log.info("inspector", "activity history epoch cleared")
        return since
    }

    /** Applies the current identity to [historyEpoch]; true when saved history was cleared. Lock held. */
    private fun observeHistoryLocked(): Boolean {
        val dir = attachedDir ?: return false
        var cleared = false
        if (historyTagDir != dir) {
            historyTagDir = dir
            val tag = runCatching { readFileBytes("$dir/$HISTORY_TAG")?.decodeToString() }.getOrNull()
                ?.let(::parseHistoryTag)
            if (tag != null) {
                historyEpoch = tag
            } else {
                // No tag: history written before epochs existed (or a torn
                // tag) is unowned — it may be a previous account's, so the
                // saved file goes and none of it shows. With saved history
                // present the epoch starts now (this process may already
                // hold that account's runs); without it this is a fresh
                // install, so the epoch starts at attach and the first
                // login's runs show. The next sign-in adopts the epoch;
                // later restarts read the tag.
                val hadSaved = runCatching { readFileBytes("$dir/activity.jsonl")?.isNotEmpty() }
                    .getOrNull() == true
                historyEpoch = HistoryEpoch(owner = null, since = if (hadSaved) nowMs() else startedAt)
                cleared = true
                deleteSavedHistoryLocked(dir)
                persistHistoryTagLocked(dir)
            }
        }
        val phase = AppStore.flow.value.phase
        if (phase is AppPhase.Booting || phase is AppPhase.BootFailed) return cleared
        val account = phaseUser(phase)?.trim()?.lowercase()?.takeIf { it.isNotEmpty() }
        val step = historyEpochNext(historyEpoch, account, nowMs())
        if (step.epoch != historyEpoch) {
            historyEpoch = step.epoch
            if (step.clearSaved) {
                cleared = true
                deleteSavedHistoryLocked(dir)
            }
            persistHistoryTagLocked(dir)
        }
        return cleared
    }

    private fun deleteSavedHistoryLocked(dir: String) {
        runCatching { deleteFileIfExists("$dir/activity.jsonl") }
    }

    private fun persistHistoryTagLocked(dir: String) {
        runCatching {
            writeFileBytes(
                "$dir/$HISTORY_TAG",
                "${historyEpoch.since}\n${historyEpoch.owner.orEmpty()}".encodeToByteArray(),
            )
        }
    }

    /**
     * [read] of the last [max] lines, again (polling every 500 ms on IO) whenever lines are
     * appended or [watch] changes: a derived state that turns on something outside the log
     * must not wait for the next line.
     *
     * Collected before [attach] (a boot prologue that failed before it, a sheet racing
     * start), it waits instead of throwing: the shared run flows would otherwise freeze
     * on their first value for as long as anyone collects them. A failed poll/read is
     * retried with backoff for the same reason — one FFI or history error must not kill
     * Activity's live list or crash the Inspector's producer — and logged once per
     * streak, by class only: the log line itself is an append the next poll would read.
     */
    fun <T> tail(max: Int = 2000, watch: () -> Any? = { null }, read: (LogView) -> T): Flow<T> = flow {
        var attached = attachedDir
        while (attached == null) {
            delay(500.milliseconds)
            attached = attachedDir
        }
        val dir: String = attached ?: error("attachedDir wait loop exited without a directory")
        // Opening the view is retried like a failed poll: construction sat
        // outside the retry below, so one FFI failure there killed the flow
        // — and with it the shared run StateFlows, whose producer has no
        // handler and would take the process down instead of Activity
        // simply staying on its last value.
        var failures = 0
        var view: LogView? = null
        while (view == null) {
            view = try {
                LogView(dir, max.coerceAtLeast(1).toUInt())
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                if (failures == 0) Log.warn("inspector", "tail open failed: ${e::class.simpleName}")
                delay((500L shl failures.coerceAtMost(6)).coerceAtMost(30_000L))
                failures++
                null
            }
        }
        val opened: LogView = view
        try {
            var watched: Any? = null
            var dirty = true
            while (true) {
                // Computed apart from emit: a downstream throw is the collector's to
                // see, not a read failure to retry into it. A one-item list, because
                // null is a real value here (a flow the lines no longer hold).
                val next: List<T> = try {
                    val appended = opened.poll()
                    val nowWatched = watch()
                    if (appended || dirty || nowWatched != watched) {
                        watched = nowWatched
                        listOf(read(opened))
                    } else {
                        emptyList()
                    }
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Throwable) {
                    if (failures == 0) Log.warn("inspector", "tail read failed: ${e::class.simpleName}")
                    // poll() may already have consumed the append, so force the
                    // re-read; back off so a standing failure is not a 500 ms spin.
                    dirty = true
                    delay((500L shl failures.coerceAtMost(6)).coerceAtMost(30_000L))
                    failures++
                    emptyList()
                }
                if (next.isNotEmpty()) {
                    dirty = false
                    failures = 0
                    emit(next[0])
                }
                delay(500.milliseconds)
            }
        } finally {
            // A close failure must not mask cancellation or the collector's
            // own throw on the way out.
            runCatching { opened.close() }
        }
    }.flowOn(Dispatchers.IO)

    /**
     * Runs in the last [max] lines (and the saved ones when [older]), newest first, cut to
     * the current account's epoch ([historyCutoff]). The cutoff is also the tail's watch:
     * a sign-out or switch appends no log line of its own that the list could wait for,
     * so without it the previous account's runs would sit in the shared state until the
     * next line landed.
     */
    @OptIn(ExperimentalCoroutinesApi::class)
    private fun runs(max: Int, older: Boolean): Flow<List<Run>> =
        tail(max, watch = { historyCutoff() }) { view ->
            val since = historyCutoff()
            view.runs(startedAt, older).filter { it.startT >= since }
        }

    // Kept a minute after the last viewer leaves, so the sheet opens again at once.
    private val shared = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    /** This process's runs in the current account's epoch, from the last 2000 lines; null until first read. */
    val recentRuns: StateFlow<List<Run>?> by lazy { runs(2000, older = false).stateIn(shared, SharingStarted.WhileSubscribed(60_000), null) }

    /** Every run of the current account's epoch both log files and the saved history hold, across restarts; null until first read. */
    val allRuns: StateFlow<List<Run>?> by lazy { runs(Int.MAX_VALUE, older = true).stateIn(shared, SharingStarted.WhileSubscribed(60_000), null) }

    /**
     * Both log files in one, oldest first, at `<cacheDir>/share/mitaoemate-log.jsonl`, for a share
     * sheet (FileProvider path `cache/share`). Blocking: call off the main thread.
     */
    fun exportFile(): Exported {
        // Never stage under a bare "/share": unattached is a caller bug, and the
        // share path already turns a throw into "not shared".
        val dir = attachedDir ?: error("inspector not attached")
        val rolledPath = "$dir/logs/app.jsonl.1"
        val currentPath = "$dir/logs/app.jsonl"
        var rolled = readFileBytes(rolledPath)
        var current = readFileBytes(currentPath)
        // A roll-over (or the store cap dropping the rolled file) between the two
        // reads would pair the old rolled file with the new current one and lose
        // the whole segment that just rolled. Re-read until the rolled file is
        // the same either side of the current read; rolls are 1 MB of writes
        // apart, so two retries are ample.
        var retries = 0
        while (true) {
            val again = readFileBytes(rolledPath)
            if (again.contentEquals(rolled)) break
            // Still rolling after the retries: the pair in hand is the
            // mismatched one the re-reads exist to avoid, so fail the export
            // (the share path turns a throw into "not shared") rather than
            // hand out a copy silently missing the segment that just rolled.
            if (retries >= 2) error("log rolled during export")
            rolled = again
            current = readFileBytes(currentPath)
            retries++
        }
        // Neither file exists: the pipeline never wrote, so there is no log
        // to share — an empty staged file would read as "shared, but blank"
        // instead of the failure it is (the share path toasts on a throw).
        if (rolled == null && current == null) error("no log file to export")
        val logs = listOfNotNull(rolled, current)
        // A torn or unterminated last line in the rolled file must not glue itself to the
        // current file's first line: that would corrupt both lines in the shared copy.
        val joined = logs.fold(ByteArray(0)) { acc, next ->
            when {
                acc.isEmpty() || next.isEmpty() -> acc + next
                acc.last() == '\n'.code.toByte() -> acc + next
                else -> acc + '\n'.code.toByte() + next
            }
        }
        val out = Exported("$dir/share/mitaoemate-log.jsonl")
        writeFileBytes(out.path, joined)
        Log.info("inspector", "log exported", fields = mapOf("bytes" to "${joined.size}"))
        return out
    }

    class Exported(val path: String)
}

/** The persisted activity-history tag, beside the saved `activity.jsonl` it scopes. */
private const val HISTORY_TAG = "activity-owner.txt"

/** Whose activity history may show, and from when (epoch ms); owner null is the signed-out epoch. */
internal data class HistoryEpoch(val owner: String?, val since: Long)

/** [epoch] to move to, and whether the saved history file must go with the move. */
internal data class HistoryStep(val epoch: HistoryEpoch, val clearSaved: Boolean)

/**
 * The epoch after observing [account] (null = settled signed out) at [now]:
 * the same account keeps its epoch; sign-out clears to a fresh signed-out
 * epoch; signing in adopts that epoch, so the login runs show but nothing
 * before the sign-out does; a direct switch to another account clears the
 * same way sign-out does. Pure, so the transitions are testable without the
 * store or the files.
 */
internal fun historyEpochNext(current: HistoryEpoch, account: String?, now: Long): HistoryStep = when {
    account == current.owner -> HistoryStep(current, clearSaved = false)
    account == null -> HistoryStep(HistoryEpoch(owner = null, since = now), clearSaved = true)
    current.owner == null -> HistoryStep(HistoryEpoch(owner = account, since = current.since), clearSaved = false)
    else -> HistoryStep(HistoryEpoch(owner = account, since = now), clearSaved = true)
}

/** A persisted tag (`<since>\n<owner>`), or null when torn — torn reads as unowned, never as an owner. */
internal fun parseHistoryTag(text: String): HistoryEpoch? {
    val since = text.substringBefore('\n').trim().toLongOrNull() ?: return null
    val owner = text.substringAfter('\n', "").trim().lowercase().takeIf { it.isNotEmpty() }
    return HistoryEpoch(owner, since)
}

/** The user a settled phase names; null for SignedOut (and the unsettled phases, filtered by the caller). */
private fun phaseUser(phase: AppPhase): String? = when (phase) {
    is AppPhase.LoadingAccount -> phase.user
    is AppPhase.InviteGate -> phase.user
    is AppPhase.PickingSemester -> phase.user
    is AppPhase.Onboarding -> phase.user
    is AppPhase.Ready -> phase.user
    AppPhase.Booting, is AppPhase.BootFailed, AppPhase.SignedOut -> null
}
