package mitaoemate.data

import kotlin.concurrent.Volatile
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.IO
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import mitaoemate.core.AppEvents
import mitaoemate.core.AppPhase
import mitaoemate.core.Core
import mitaoemate.core.activitySave
import mitaoemate.core.PlatformCleanup
import mitaoemate.core.SystemPort
import mitaoemate.observability.Inspector
import mitaoemate.observability.Log
import mitaoemate.observability.Unattended
import mitaoemate.observability.flow
import mitaoemate.platform.AtomicFlag
import mitaoemate.platform.AtomicRef
import mitaoemate.platform.PlatformLock
import mitaoemate.platform.postMain
import mitaoemate.platform.withPlatformLock

/**
 * Logging on boot/cleanup paths must never become the failure it reports:
 * [Log] already absorbs a native-load failure, but its platform fallback is
 * not guaranteed total on every platform, and several callers here promise
 * the next step (sign-out, cleanup handler, housekeeping, the terminal
 * view) runs whatever the log does.
 */
internal fun logWarnSafely(src: String, msg: String, flow: String? = null) {
    runCatching { Log.warn(src, msg, flow) }
}

internal fun logInfoSafely(src: String, msg: String, flow: String? = null, fields: Map<String, String> = emptyMap()) {
    runCatching { Log.info(src, msg, flow, fields) }
}

private val signOutJob = AtomicRef<Job?>(null)

/**
 * Rust's sign-out, which also lets go of what was kept for the student; the app follows Rust's
 * status back to the login screen. Runs on [AppScope], so leaving the screen can't half-finish it.
 *
 * Single-flight: a second call while one is running joins that job instead of
 * queueing another sign-out behind it. Per-screen guards cannot promise this
 * (rotation resets them, and the shell/settings buttons have none), and a
 * queued second sign-out is not harmless: when the first is a demo-preview
 * exit it restores the real account, which the second then signs out.
 * A concurrent `everywhere` call coalesces into the running one; no caller
 * passes it today, and re-check before adding one that must not coalesce.
 */
fun signOut(everywhere: Boolean = false): Job {
    while (true) {
        val current = signOutJob.get()
        if (current != null && current.isActive) return current
        val job = AppScope.launch(start = CoroutineStart.LAZY) {
            // Cache clears are best-effort and must never keep the sign-out itself from
            // being attempted; a failed sign-out is logged here, not left to AppScope's
            // generic uncaught handler while the account silently stays signed in.
            runCatching { Histories.clear() }
                .onFailure { logWarnSafely("ui.settings", "history clear failed: ${it::class.simpleName}") }
            runCatching { TimetablePrefetch.clear() }
            try {
                coreFlow("sign_out") { core, f ->
                    logInfoSafely("ui.settings", "sign out", f, mapOf("everywhere" to "$everywhere"))
                    core.signOut(f, everywhere)
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                logWarnSafely("ui.settings", "sign out failed: ${e::class.simpleName}")
            }
        }
        if (signOutJob.compareAndSet(current, job)) {
            job.start()
            return job
        }
        job.cancel() // lost the race; never started, so its body never runs
    }
}

/** Keeps the app's history small; Rust's `enforce_store_cap` holds the policy. Runs at start and after each sync. */
suspend fun enforceStoreCap(flow: String) = withContext(Dispatchers.IO) {
    // Throwable, not attempt's Exception: a boot failure stored in await() can be
    // an Error (native load), and housekeeping must still not escape to callers.
    try {
        AppCore.await().enforceStoreCap(flow)
    } catch (e: CancellationException) {
        throw e
    } catch (e: Throwable) {
        logWarnSafely("store", "trim failed: ${e::class.simpleName}", flow)
    }
}

/** Rust's events that are no state ([AppStore] has that). They arrive on Rust's threads, so each hops to the main thread first. */
private object AppEventsBridge : AppEvents {
    override fun onBackgroundProblem(problem: Problem) {
        postMain {
            // The bridge outlives a terminal boot failure (there is no unset):
            // an orphaned core must not toast over the BootFailed screen, and a
            // throwing toast check must not crash the main thread it lands on.
            if (AppStore.flow.value.phase is AppPhase.BootFailed) return@postMain
            runCatching { if (problem.toasts) BackgroundProblems.shown.tryEmit(problem) }
                .onFailure { logWarnSafely("app", "background problem dropped: ${it::class.simpleName}") }
        }
    }

    // The default (local-only) bindings expose no connected-app status callback,
    // so this bridge implements only the callbacks that build actually declares.
    override fun isFlowUnattended(flow: String): Boolean = flow in Unattended.ids
}

suspend fun <T> coreFlow(name: String, block: suspend (Core, String) -> T): T =
    flow(name) { id -> withContext(Dispatchers.IO) { block(AppCore.await(), id) } }

/**
 * The one process-wide [Core], created off the main thread at app start (Rust gets the 4 platform
 * ports): `AppCore.start(context)` on Android, `AppCore.startIos()` on iOS.
 */
expect object AppCore : CoreHolder

/** What [AppCore] does on both platforms. */
abstract class CoreHolder internal constructor() {
    private val core = CompletableDeferred<Core>()
    private val started = AtomicFlag(false)

    @Volatile internal var systemPort: SystemPort? = null

    /**
     * Guards [pendingCleanups] and the queue-or-dispatch choice in [cleanUp]
     * against the [onPlatformCleanup] setter, so a cleanup is either queued
     * before the handler lands (and replayed by the setter) or dispatched to
     * it — never dropped between the two.
     */
    private val cleanupLock = PlatformLock()

    /**
     * Cleanups that arrived before any handler was set, deduped by kind (each
     * is an idempotent reconciliation, and the set is bounded by the enum).
     * The core can start in a process with no activity — a widget, FCM or
     * WorkManager start — where the demo gate's sign-out forgets the student
     * before MainActivity ever installs the handler; dropping that
     * STUDENT_FORGOTTEN would leave the forgotten student's notifications,
     * calendar entries and class-mode rule up until some later sign-out.
     */
    private val pendingCleanups = linkedSetOf<PlatformCleanup>()

    @Volatile var onPlatformCleanup: ((PlatformCleanup) -> Unit)? = null
        set(value) {
            val pending = withPlatformLock(cleanupLock) {
                field = value
                if (value == null) {
                    emptyList()
                } else {
                    pendingCleanups.toList().also { pendingCleanups.clear() }
                }
            }
            if (value != null) pending.forEach { dispatchCleanup(value, it) }
        }

    private fun dispatchCleanup(handler: (PlatformCleanup) -> Unit, kind: PlatformCleanup) {
        // The handler is app code reached from a Rust callback: its throw
        // must not travel back across that boundary (the ports catch today,
        // but the promise belongs here, where the handler is invoked).
        runCatching { handler(kind) }
            .onFailure { logWarnSafely("core", "platform cleanup $kind failed: ${it::class.simpleName}") }
    }

    /** True for the first caller only: the activity, FCM, WorkManager and widgets each start it, on their own threads. */
    internal fun firstStart(): Boolean = started.compareAndSet(false, true)

    /**
     * Runs a platform start's synchronous prologue (install, ports, [Docs.init], spawning
     * [boot]) for the first caller only. [firstStart] is consumed before the prologue runs
     * and there is no retry, so a throw there must land in the same terminal state as a
     * [boot] failure ([failBoot]): left to propagate, the phase stays Booting, [core] never
     * completes, and every [await] hangs for the life of the process.
     */
    internal fun startOnce(prologue: () -> Unit) {
        if (!firstStart()) return
        try {
            prologue()
        } catch (e: Throwable) {
            failBoot(e)
        }
    }

    /** The one terminal boot-failure path: failure screen latched, then [await] unblocked with [e]. */
    internal fun failBoot(e: Throwable) {
        // Class only, in the log and on the failure screen: exception
        // text can embed a path or a bare secret/PII the log scrubber
        // cannot key on, and the screen is screenshot-shareable.
        val reason = e::class.simpleName ?: "Error"
        // Logging must never block the terminal state (the failure may be the log/native load itself).
        runCatching { Log.error("core", "init failed: $reason") }
        try {
            // Total: startOnce's caller (an activity, a worker) must not crash
            // on top of a boot failure that is already latched and recorded,
            // and boot's housekeeping must still run after it.
            runCatching { AppStore.bootFailed(reason) }
        } finally {
            // A CancellationException from boot/prologue is a boot failure, not
            // any awaiter's cancellation: completing [core] with it as-is would
            // silently cancel every waiting coroutine (attempt() rethrows it,
            // screens and workers vanish) instead of failing them, the same
            // rule LoadGate applies to its initializer. The reason above still
            // names the original class for the failure screen.
            core.completeExceptionally(
                if (e is CancellationException) IllegalStateException("core boot cancelled", e) else e,
            )
        }
    }

    internal fun cleanUp(kind: PlatformCleanup) {
        // The sync job reads the settings Rust just changed, before their push lands.
        // A refresh that throws must not skip the handler that reschedules it.
        if (kind == PlatformCleanup.RESCHEDULE_BACKGROUND_SYNC) {
            runCatching { Settings.refresh() }
                .onFailure { logWarnSafely("core", "settings refresh failed: ${it::class.simpleName}") }
        }
        val handler = withPlatformLock(cleanupLock) {
            onPlatformCleanup.also { if (it == null) pendingCleanups += kind }
        }
        handler?.let { dispatchCleanup(it, kind) }
    }

    /** Publishes the [Core] that [open] makes (or its failure), then does the start's housekeeping. Off the main thread. */
    internal suspend fun boot(cacheDir: String, open: suspend () -> Core) {
        runCatching {
            val created = open()
            // Second line behind the platform open()'s gate (DemoGate.kt): fail closed
            // here too, before the core is published or anything prefetches.
            created.enforceDemoOnlyAtBoot()
            created
        }.fold({ created ->
            // Publish only if failBoot has not already won (a start prologue that
            // threw after spawning this boot): an unpublished core must not
            // prefetch behind the BootFailed latch.
            if (core.complete(created)) {
                // Prefetch is optional: a throw here must not escape boot (the core is
                // already published) or skip the housekeeping below.
                runCatching {
                    if (Settings.current.calculatedInsights) TimetablePrefetch.start(created)
                }.onFailure { logWarnSafely("core", "prefetch start failed: ${it::class.simpleName}") }
            }
        }) { e -> failBoot(e) }
        // Activity history and the 20 MB cap; never in the way of start, and
        // neither may skip the other by throwing first.
        runCatching { activitySave(cacheDir, Inspector.startedAt) }
            .onFailure { logWarnSafely("store", "activity save failed: ${it::class.simpleName}") }
        runCatching { flow("store.start") { enforceStoreCap(it) } }
            .onFailure { logWarnSafely("store", "start housekeeping failed: ${it::class.simpleName}") }
    }

    /** Makes the [Core] in its flow and follows what it pushes. */
    internal suspend fun create(make: (flow: String) -> Core): Core = flow("core_init") { id ->
        make(id).also { created ->
            created.setEvents(AppEventsBridge)
            AppStore.follow(created)
        }
    }

    suspend fun await(): Core = core.await()

    @OptIn(ExperimentalCoroutinesApi::class)
    fun ready(): Core? = if (core.isCompleted && !core.isCancelled) runCatching { core.getCompleted() }.getOrNull() else null

    /** Drops non-essential in-memory page caches when Android signals memory pressure or backgrounding. */
    fun trimMemory(background: Boolean) {
        // Called from the OS under memory pressure: no step may throw out of it
        // or keep the later clears (including Rust's) from running.
        runCatching { PageMemoryCache.clear() }
        runCatching { TimetablePrefetch.clear() }
        if (background) {
            ready()?.let { c ->
                AppScope.launch(Dispatchers.IO) { runCatching { c.trimMemory() } }
            }
        }
    }
}
