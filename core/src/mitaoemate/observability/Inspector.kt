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
import mitaoemate.core.LogView
import mitaoemate.core.Run
import mitaoemate.data.AppStore
import mitaoemate.platform.nowMs
import mitaoemate.platform.readFileBytes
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

    /**
     * [read] of the last [max] lines, again (polling every 500 ms on IO) whenever lines are
     * appended or [watch] changes: a derived state that turns on something outside the log
     * (Activity's OTP wait, on the prompt opening or closing) must not wait for the next line.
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
        LogView(dir, max.coerceAtLeast(1).toUInt()).use { view ->
            var watched: Any? = null
            var dirty = true
            var failures = 0
            while (true) {
                // Computed apart from emit: a downstream throw is the collector's to
                // see, not a read failure to retry into it. A one-item list, because
                // null is a real value here (a flow the lines no longer hold).
                val next: List<T> = try {
                    val appended = view.poll()
                    val nowWatched = watch()
                    if (appended || dirty || nowWatched != watched) {
                        watched = nowWatched
                        listOf(read(view))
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
        }
    }.flowOn(Dispatchers.IO)

    /** The OTP prompt is up: a run waiting on it is waiting, not "not entered". */
    private fun otpPending(): Boolean = AppStore.view.otp != null

    /** Runs in the last [max] lines (and the saved ones when [older]), newest first. */
    @OptIn(ExperimentalCoroutinesApi::class)
    private fun runs(max: Int, older: Boolean): Flow<List<Run>> =
        tail(max, ::otpPending) { it.runs(startedAt, otpPending(), older) }

    // Kept a minute after the last viewer leaves, so the sheet opens again at once.
    private val shared = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    /** This process's runs, from the last 2000 lines; null until first read. */
    val recentRuns: StateFlow<List<Run>?> by lazy { runs(2000, older = false).stateIn(shared, SharingStarted.WhileSubscribed(60_000), null) }

    /** Every run both log files and the saved history hold, across app restarts; null until first read. */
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
