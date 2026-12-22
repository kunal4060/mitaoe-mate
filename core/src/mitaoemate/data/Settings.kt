package mitaoemate.data

import kotlin.coroutines.cancellation.CancellationException
import kotlin.time.TimeSource
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineExceptionHandler
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import mitaoemate.core.AppPhase
import mitaoemate.core.DownloadFolder
import mitaoemate.core.SettingChange
import mitaoemate.core.SettingsStore
import mitaoemate.core.tunables
import mitaoemate.observability.Log
import mitaoemate.platform.AtomicRef
import mitaoemate.platform.PlatformContext
import mitaoemate.platform.PlatformLock
import mitaoemate.platform.filesPath
import mitaoemate.platform.isMainThread
import mitaoemate.platform.withPlatformLock
import mitaoemate.core.Settings as RustSettings

/**
 * App settings, read from the shell ([AppStore]) as Compose state via [current]; every write goes
 * through [set] / [apply] to Rust's [SettingsStore] (`files/settings.json`), serialized off the
 * main thread.
 */
object Settings {
    private val gate = LoadGate<SettingsStore>()
    private val writerDispatcher = Dispatchers.IO.limitedParallelism(1)

    // A fire-and-forget write must never crash the process: writeChange already turns
    // load/write failures into a logged false, so anything reaching this handler is
    // unexpected (e.g. an Error while publishing) and is logged, not propagated.
    private val writerScope = CoroutineScope(
        SupervisorJob() + writerDispatcher + CoroutineExceptionHandler { _, e ->
            warn("background write failed: ${e::class.simpleName}")
        },
    )

    /**
     * Serializes Kotlin-originated publishes ([refresh] vs a write's result). Both
     * publishers re-read Rust under this lock and publish that latest snapshot, so
     * neither can land a snapshot taken before the other's change (a write's result
     * predates a Rust-side reset [refresh] just published, and vice versa). Held
     * only for the re-read and publish, never across the disk write.
     */
    private val publishLock = PlatformLock()

    /** Logging must never turn a handled settings failure into a throw. */
    private fun warn(msg: String) {
        runCatching { Log.warn("settings", msg) }
    }

    const val WALLPAPER = "wallpaper"

    /** Re-reads in [publishLatest] when a Rust shell push lands mid-publish. */
    private const val PUBLISH_ATTEMPTS = 3

    /**
     * The current settings snapshot: Compose state on the main thread, and the latest synchronized
     * flow value off the main thread so background workers never observe a stale post.
     */
    val current: RustSettings
        get() = if (isMainThread()) AppStore.view.settings else AppStore.flow.value.settings

    /**
     * Reads Rust's settings now, for a caller that needs a change Rust made itself before its
     * push lands. Never throws: callers run cleanup after this (e.g. rescheduling background
     * sync, cancelling the forgotten student's surfaces), and a failed re-read must not skip
     * it — the shell push still delivers the change. The snapshot is read under
     * [publishLock], not before it: a snapshot taken outside the lock can predate a
     * write (or Rust-side change) that lands while this waits for the lock, and
     * publishing it would regress that newer settings until the next push.
     */
    fun refresh() {
        val store = gate.getOrNull() ?: return
        try {
            publishLatest(store, fallback = null)
        } catch (e: Throwable) {
            warn("refresh failed: ${e::class.simpleName}")
        }
    }

    /**
     * Publishes Rust's latest settings, re-read under [publishLock] (see there).
     * [publishLock] alone does not order this against Rust's own shell push,
     * which does not take it: a push landing between the re-read and the publish
     * (e.g. the sign-out reset's) would be overwritten by the snapshot just read,
     * resurrecting the pre-reset settings until the next push. So the publish is
     * version-checked atomically in [AppStore.settingsIfVersion] against the
     * version captured before the re-read, and a mismatch re-reads and retries;
     * after [PUBLISH_ATTEMPTS] mismatches the landed push stands and Rust's next
     * push delivers the rest. A failed re-read falls back to [fallback] (a
     * write's own result) only while no push has landed since [fallbackVersion]
     * (captured before that write): a push in between — the sign-out reset's —
     * already published newer settings, and the version check alone cannot
     * tell, since the version is captured after it. With no usable fallback
     * the re-read is retried, then its failure throws to the caller.
     */
    private fun publishLatest(store: SettingsStore, fallback: RustSettings?, fallbackVersion: ULong? = null) {
        var readFailure: Throwable? = null
        repeat(PUBLISH_ATTEMPTS) {
            val published = withPlatformLock(publishLock) {
                val version = AppStore.flow.value.version
                val latest = try {
                    store.get().also { readFailure = null }
                } catch (e: Throwable) {
                    readFailure = e
                    fallback?.takeIf { version == fallbackVersion }
                }
                latest?.let { AppStore.settingsIfVersion(it, version) } ?: false
            }
            if (published) return
            // The boot-failure latch also refuses the publish; retrying the
            // re-read against it would only repeat a native call for nothing.
            if (AppStore.flow.value.phase is AppPhase.BootFailed) return
        }
        readFailure?.let { throw it }
        warn("settings publish superseded by newer shell pushes")
    }

    fun set(change: SettingChange) {
        writerScope.launch { writeChange(change) }
    }

    /**
     * Writes [change] and reports whether it landed: false when the store never loaded, Rust
     * refused the change, or persisting it failed (all logged), so a caller whose next step
     * depends on the new value — e.g. saving into the folder just chosen — can fail instead of
     * acting on the old one. Fire-and-forget callers use [set] and ignore the outcome.
     */
    suspend fun apply(change: SettingChange): Boolean =
        withContext(writerDispatcher) { writeChange(change) }

    private suspend fun writeChange(change: SettingChange): Boolean {
        // Throwable, not attempt's Exception: LoadGate poisons ready with whatever the
        // initializer threw, and a native-load failure is an Error (e.g. UnsatisfiedLinkError),
        // which must still honor apply's "false when the store never loaded" — escaping here
        // would throw out of apply and, via set's fire-and-forget launch, crash a process
        // whose boot already failed. The caller's own cancellation still cancels; a
        // CancellationException arriving while this coroutine is still active came from
        // the load, not the caller, and is a plain failed write.
        val s = try {
            gate.await()
        } catch (e: CancellationException) {
            if (!currentCoroutineContext().isActive) throw e
            warn("write skipped, load failed: ${e::class.simpleName}")
            return false
        } catch (e: Throwable) {
            warn("write skipped, load failed: ${e::class.simpleName}")
            return false
        }
        // Captured before the write, so publishLatest can tell whether a Rust
        // push (e.g. the sign-out reset's) has landed since [written] was taken.
        val versionBeforeWrite = AppStore.flow.value.version
        // Null is Rust's "did not land" (refused, or the persist failed and
        // the in-memory value is still the old one), not a snapshot: it must
        // report false and publish nothing, or apply's callers act on a
        // toggle that never stuck and the published flow hides the old
        // value a retry (BackgroundSync's flag-clear) keys on.
        // Not runCatching: it also swallowed a CancellationException that
        // arrived because this caller was cancelled during the native write,
        // reporting a plain false to a scope that had already gone.
        val written = try {
            s.set(change)
        } catch (e: CancellationException) {
            if (!currentCoroutineContext().isActive) throw e
            warn("write failed: ${e::class.simpleName}")
            return false
        } catch (e: Throwable) {
            warn("write failed: ${e::class.simpleName}")
            return false
        } ?: run {
            warn("write refused or not saved")
            return false
        }
        // The write landed in Rust; a publish failure here must not report false (the
        // caller would undo a change that stuck) or escape into set's launch — Rust's
        // shell push delivers the same snapshot.
        try {
            // Publish the latest, not [written]: a Rust-side change (e.g. the
            // sign-out reset) may have landed after s.set returned and already
            // been published by refresh or its own shell push, and [written]
            // would resurrect the pre-reset snapshot over it.
            publishLatest(s, fallback = written, fallbackVersion = versionBeforeWrite)
        } catch (e: CancellationException) {
            if (!currentCoroutineContext().isActive) throw e
            warn("write landed, publish failed: ${e::class.simpleName}")
        } catch (e: Throwable) {
            warn("write landed, publish failed: ${e::class.simpleName}")
        }
        return true
    }

    suspend fun awaitLoaded() {
        gate.await()
    }

    suspend fun ensureLoaded(filesDirPath: String) {
        requireFilesDir(filesDirPath)
        gate.ensureLoaded { openStore(filesDirPath) }
    }

    suspend fun ensureLoaded(context: PlatformContext) {
        ensureLoaded(context.filesPath)
    }

    /**
     * Opens Rust's [SettingsStore] synchronously. Safe from any thread; later calls do nothing.
     */
    fun load(filesDirPath: String) {
        requireFilesDir(filesDirPath)
        gate.load { openStore(filesDirPath) }
    }

    fun load(context: PlatformContext) {
        load(context.filesPath)
    }

    /**
     * Before the gate: a blank or relative path ("." and "settings" included, not
     * just "") would open a relative settings.json and, the gate being one-shot,
     * block the real files dir for the process life. Both platforms' files dirs
     * are absolute (Android `filesDir.path`, iOS Documents), and "/" alone is the
     * filesystem root, never an app files dir — as are its aliases ("/.", "/..",
     * "/a/..", "//"), which a length-and-prefix check alone let through to open
     * settings.json at the root or wherever the segments resolve. Control
     * characters (a NUL above all, which native path handling may truncate at)
     * are likewise never in a real files dir.
     */
    private fun requireFilesDir(filesDirPath: String) {
        require(
            filesDirPath.length > 1 &&
                filesDirPath.startsWith("/") &&
                !filesDirPath.startsWith("//") &&
                filesDirPath.none { it.isISOControl() } &&
                filesDirPath.split('/').none { it == "." || it == ".." },
        ) {
            "settings files dir must be an absolute path"
        }
    }

    private fun openStore(filesDirPath: String): SettingsStore {
        val s = SettingsStore(filesDirPath)
        val initial = s.get()
        // The store opened; a publish failure here must not poison the one-shot
        // gate and brick every settings write for the process life (the same
        // rule writeChange applies to its publish). The shell push, or the next
        // refresh/write publish, still delivers these settings.
        try {
            AppStore.boot(initial)
        } catch (e: Throwable) {
            warn("settings boot publish failed: ${e::class.simpleName}")
        }
        return s
    }

    fun snapshot(): Map<String, Any?> = AppStore.flow.value.let { view ->
        val s = view.settings
        mapOf(
            "calculatedInsights" to s.calculatedInsights,
            "showSkipAdvice" to s.showSkipAdvice,
            "themeMode" to s.themeMode.name.lowercase().replaceFirstChar { it.uppercase() },
            "timetableView" to s.timetableView.name.lowercase().replaceFirstChar { it.uppercase() },
            "colors" to s.colorChoice,
            "designConfig" to s.designConfig,
            "pureBlack" to s.pureBlack,
            "displaySize" to s.displaySize,
            "navTabs" to s.navTabs,
            "avatar" to (s.avatarPath != null),
            "backgroundSync" to s.backgroundSync,
            "liveUpdates" to s.liveUpdates,
            "classMode" to s.classMode,
            "assistant" to s.assistant,
            "calendarSync" to s.calendarSync,
            "syncHours" to s.syncHours,
            "syncPaused" to (view.syncPaused != null),
            "notifyOff" to s.notifyOff.map { it.name.lowercase() }.sorted(),
            "autoRefresh" to s.autoRefresh,
            "haptics" to s.haptics,
            "showBackgroundErrors" to s.showBackgroundErrors,
            "inspectTraffic" to s.inspectTraffic,
            "httpEngine" to s.httpEngine,
            "storageNoteSeen" to s.storageNoteSeen,
            "developerEnabled" to s.developerEnabled,
            "liveUpdatesOff" to s.liveUpdatesOff.map { it.name.lowercase() }.sorted(),
            "vtopCompact" to s.vtopCompact,
            "vtopDesktop" to s.vtopDesktop,
            "semesterPicker" to s.semesterPicker,
            "wrappedSeen" to s.wrappedSeen,
            "wrappedHideGrades" to s.wrappedHideGrades,
            "wrappedHideName" to s.wrappedHideName,
            "wrappedHideHostel" to s.wrappedHideHostel,
            "setup" to s.setup.name.lowercase(),
            // Presence only, never the value: student/otp/outgoing-contact/folder/mess
            // values are the student's, and this map lands in the state dump.
            "student" to (s.student != null),
            "otpSource" to (s.otpSource != null),
            "outingContact" to (s.outingContact != null),
            "downloadFolder" to when (s.downloadFolder) {
                is DownloadFolder.Chosen -> "chosen"
                DownloadFolder.Default -> "default"
                else -> "unasked"
            },
            "messTimings" to (s.messTimings != null),
            "messSheet" to (s.messSheet != null),
            "syncCourse" to (s.syncCourse != null),
            "syncHealth" to s.syncHealth::class.simpleName?.lowercase(),
            // tunables() is a native call: before the .so loads (or if it failed) it
            // throws an Error, which must not take the whole state dump with it.
        ) + runCatching { tunables().associate { it.prefKey to s.tunable(it.key) } }
            .getOrDefault(emptyMap())
    }
}

/**
 * One-shot synchronized initialization gate: the initializer runs once, publishing either the
 * loaded value or the failure to all [await] and [ensureLoaded] callers. A failure poisons the
 * gate: later callers get that failure, never a retry.
 *
 * [await] and [ensureLoaded] are bounded by [timeoutMs]: a caller that arrives before any load
 * (boot died before settings, or no loader will ever come for this process), or while the
 * initializer is stuck, must fail, not hang forever — a hung settings write would also pile up
 * every later write behind it. A timeout does not poison the gate: it throws
 * [IllegalStateException] to that caller only, starts no second initializer, and the in-flight
 * (or a later) load still publishes to everyone else. The one exception to
 * one-shot: an [ensureLoaded] claim that could not even be dispatched is
 * released, and a caller that had joined that claim re-claims instead of
 * waiting out its timeout for an initializer that will never run. [load]
 * itself is synchronous and unbounded; its callers are boot/background
 * threads that own the initializer, and a [load] that joins an in-flight
 * initializer blocks until that initializer publishes.
 */
internal class LoadGate<T : Any>(private val timeoutMs: Long = LOAD_TIMEOUT_MS) {
    init {
        // withTimeoutOrNull rejects a non-positive timeout at await time, far from
        // the mistake; fail at construction instead.
        require(timeoutMs > 0) { "settings load timeout must be positive, was ${timeoutMs}ms" }
    }

    /** Guards [started] and [failure]; held only briefly, never while the initializer runs. */
    private val lock = PlatformLock()

    /** Held by the thread running the initializer, so a joining [load] blocks on it as before. */
    private val initLock = PlatformLock()
    private val value = AtomicRef<T?>(null)
    private var failure: Throwable? = null

    /**
     * An initializer has been claimed (by [load] or [ensureLoaded]); never reset,
     * except when an [ensureLoaded] claim could not even be dispatched (see there).
     */
    private var started = false
    private val ready = CompletableDeferred<T>()

    /**
     * Runs an [ensureLoaded]-claimed initializer detached from its caller; see [ensureLoaded].
     * The handler is the dispatch-failure path: a dispatcher that refuses the launch may
     * report it here instead of throwing to the launcher, and the claim must still be
     * released (the initializer body itself catches everything [load] throws).
     */
    private val loadScope = CoroutineScope(
        SupervisorJob() + CoroutineExceptionHandler { _, e ->
            unclaimIfUnpublished()
            runCatching { Log.warn("settings", "load dispatch failed: ${e::class.simpleName}") }
        },
    )

    fun getOrNull(): T? = value.get()

    /**
     * Releases an [ensureLoaded] claim whose initializer never ran, unless a racing
     * [load] already published a value or failure in the meanwhile (that claim is
     * then spent, and a second claim joins it under [initLock] without re-running
     * the initializer).
     */
    private fun unclaimIfUnpublished() {
        withPlatformLock(lock) {
            if (value.get() == null && failure == null) started = false
        }
    }

    suspend fun await(): T {
        value.get()?.let { return it }
        withTimeoutOrNull(timeoutMs) { ready.await() }?.let { return it }
        return completedOrTimeout()
    }

    /**
     * The timeout fired; if the initializer published in the same instant, that
     * outcome wins over a spurious timeout (or a failure mislabelled as one).
     */
    private suspend fun completedOrTimeout(): T {
        value.get()?.let { return it }
        if (ready.isCompleted) return ready.await()
        error("settings load timed out after ${timeoutMs}ms")
    }

    fun load(open: () -> T): T {
        value.get()?.let { return it }
        return withPlatformLock(initLock) {
            value.get()?.let { return@withPlatformLock it }
            withPlatformLock(lock) {
                failure?.let { throw it }
                started = true
            }
            try {
                val loaded = open()
                // Publish value before completing ready so any resumed caller sees getOrNull() != null.
                value.set(loaded)
                ready.complete(loaded)
                loaded
            } catch (e: Throwable) {
                // A CancellationException from the synchronous initializer is a load
                // failure, not any awaiter's cancellation: publishing it as-is would
                // silently cancel every waiting coroutine instead of failing it.
                val published = if (e is CancellationException) {
                    IllegalStateException("settings load cancelled", e)
                } else {
                    e
                }
                withPlatformLock(lock) { failure = published }
                ready.completeExceptionally(published)
                throw published
            }
        }
    }

    suspend fun ensureLoaded(dispatcher: CoroutineDispatcher = Dispatchers.IO, open: () -> T): T {
        value.get()?.let { return it }
        val start = TimeSource.Monotonic.markNow()
        while (true) {
            claimAndLaunch(dispatcher, open)
            val remainingMs = timeoutMs - start.elapsedNow().inWholeMilliseconds
            if (remainingMs <= 0) return completedOrTimeout()
            // Wait in slices, not for the whole timeout: a caller that joined
            // another's claim must notice that claim being released (its
            // dispatch refused, so no initializer will ever run for it) and
            // re-claim with its own open, instead of timing out after the
            // full bound while the gate sits unstarted. While a claim is
            // genuinely in flight the loop simply re-waits to the deadline.
            withTimeoutOrNull(minOf(remainingMs, CLAIM_POLL_MS)) { ready.await() }?.let { return it }
            value.get()?.let { return it }
            if (ready.isCompleted) return ready.await()
        }
    }

    /** Claims the one initializer and launches it detached, or joins the claim already taken. */
    private suspend fun claimAndLaunch(dispatcher: CoroutineDispatcher, open: () -> T) {
        // Claim the one initializer, or join the one already claimed. The claim is taken under
        // the brief state lock; the initializer itself never runs under it.
        val claim = withPlatformLock(lock) {
            if (value.get() != null || failure != null || started) {
                false
            } else {
                started = true
                true
            }
        }
        if (claim) {
            // Detached, not a child of this caller: a stuck synchronous initializer cannot be
            // preempted by cancellation, so running it as a child (withContext) would trap the
            // caller past its timeout waiting for that child to finish. Detached, it keeps
            // running on [dispatcher] and still publishes to [ready] when it returns; the
            // caller only ever suspends on [ready], which the timeout can release.
            // A failure is already published to [ready] by [load], so swallow its copy here
            // rather than reporting it twice as an uncaught error.
            try {
                val job = loadScope.launch(dispatcher) {
                    try {
                        load(open)
                    } catch (_: Throwable) {
                        // Published to ready; awaiters below receive it.
                    }
                }
                // A dispatcher that refuses by cancelling the job (a closed
                // executor's CancellationException) never reaches the scope's
                // CoroutineExceptionHandler — cancellation is not an uncaught
                // error — so release the claim here too, or the gate stays
                // bricked into 15s timeouts for every later ensureLoaded.
                job.invokeOnCompletion { cause ->
                    if (cause is CancellationException) unclaimIfUnpublished()
                }
            } catch (e: Throwable) {
                // The dispatcher refused the launch (e.g. a closed executor), so no
                // initializer will ever run for this claim: unclaim instead of
                // bricking the gate into 15s timeouts for the process life. A load()
                // racing in meanwhile still runs under initLock and publishes, and
                // a second claim then joins it there without re-running open.
                unclaimIfUnpublished()
                // That refusal can itself be a CancellationException, which is the
                // dispatcher's, not this caller's: rethrowing it as-is would
                // silently cancel a caller that was never cancelled (the same
                // rule load applies to an initializer's CancellationException).
                if (e is CancellationException && currentCoroutineContext().isActive) {
                    throw IllegalStateException("settings load dispatch cancelled", e)
                }
                throw e
            }
        }
    }

    private companion object {
        /** Local file plus first .so load, with generous headroom for a cold, loaded device. */
        const val LOAD_TIMEOUT_MS = 15_000L

        /** How often a joined [ensureLoaded] re-checks for a released claim. */
        const val CLAIM_POLL_MS = 50L
    }
}
