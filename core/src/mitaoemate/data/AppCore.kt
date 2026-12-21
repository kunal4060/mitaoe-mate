package mitaoemate.data

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import kotlin.concurrent.Volatile
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.IO
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import mitaoemate.core.AppEvents
import mitaoemate.core.Core
import mitaoemate.core.HandoverStatus
import mitaoemate.core.activitySave
import mitaoemate.core.PlatformCleanup
import mitaoemate.core.SystemPort
import mitaoemate.observability.Inspector
import mitaoemate.observability.Log
import mitaoemate.observability.Unattended
import mitaoemate.observability.flow
import mitaoemate.platform.AtomicFlag
import mitaoemate.platform.postMain

var accountVersion by mutableIntStateOf(0)

/** The demo account's username (vmate-core/src/demo.rs); the only account allowed in this demo-only build. */
private const val DEMO_USERNAME = "DEMO2026"

/**
 * Rust's sign-out, which also lets go of what was kept for the student; the app follows Rust's
 * status back to the login screen. Runs on [AppScope], so leaving the screen can't half-finish it.
 */
fun signOut(everywhere: Boolean = false): Job = AppScope.launch {
    Histories.clear()
    TimetablePrefetch.clear()
    coreFlow("sign_out") { core, f ->
        Log.info("ui.settings", "sign out", f, mapOf("everywhere" to "$everywhere"))
        core.signOut(f, everywhere)
    }
}

/** Keeps the app's history small; Rust's `enforce_store_cap` holds the policy. Runs at start and after each sync. */
suspend fun enforceStoreCap(flow: String) = withContext(Dispatchers.IO) {
    attempt { AppCore.await().enforceStoreCap(flow) }
        .onFailure { e -> Log.warn("store", "trim failed: ${e::class.simpleName}", flow) }
}

/** Rust's events that are no state ([AppStore] has that). They arrive on Rust's threads, so each hops to the main thread first. */
private object AppEventsBridge : AppEvents {
    override fun onBackgroundProblem(problem: Problem) {
        postMain { if (problem.toasts) BackgroundProblems.shown.tryEmit(problem) }
    }

    // Handover UI removed (phone-only build); the FFI callback stays as a no-op.
    override fun onHandoverStatus(flow: String, requestId: String, status: HandoverStatus) = Unit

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

    @Volatile var onPlatformCleanup: ((PlatformCleanup) -> Unit)? = null

    /** True for the first caller only: the activity, FCM, WorkManager and widgets each start it, on their own threads. */
    internal fun firstStart(): Boolean = started.compareAndSet(false, true)

    internal fun cleanUp(kind: PlatformCleanup) {
        // The sync job reads the settings Rust just changed, before their push lands.
        if (kind == PlatformCleanup.RESCHEDULE_BACKGROUND_SYNC) Settings.refresh()
        onPlatformCleanup?.invoke(kind)
    }

    /** Publishes the [Core] that [open] makes (or its failure), then does the start's housekeeping. Off the main thread. */
    internal suspend fun boot(cacheDir: String, open: suspend () -> Core) {
        runCatching { open() }.fold({ created ->
            // P0-1 (docs/RED-TEAM-2.md): demo-only until the MasterSoft erp-client lands.
            // A real account restored from a previous build would otherwise stay signed in
            // here, and any fetch/sync could silently re-login with its saved password
            // through the legacy VTOP client (captcha auto-solve included). Sign it out —
            // which also wipes the saved password/session — before the core is published
            // or anything prefetches, so no Kotlin path can reach that re-login. The demo
            // account is the only one allowed to survive a restart in this build.
            runCatching {
                flow("login.demo_only") { id ->
                    withContext(Dispatchers.IO) {
                        val saved = created.savedAccount(id)?.username ?: created.signedInUser(id)
                        if (saved != null && !saved.equals(DEMO_USERNAME, ignoreCase = true)) {
                            Log.info("ui.login", "demo-only build: signing out restored non-demo account", id)
                            created.signOut(id, false)
                        }
                    }
                }
            }.onFailure { e -> Log.warn("ui.login", "demo-only sign-out failed: ${e::class.simpleName}") }
            core.complete(created)
            if (Settings.current.calculatedInsights) TimetablePrefetch.start(created)
        }) { e ->
            Log.error("core", "init failed: $e")
            AppStore.bootFailed("$e")
            core.completeExceptionally(e)
        }
        // Activity history and the 20 MB cap; never in the way of start.
        runCatching {
            activitySave(cacheDir, Inspector.startedAt)
            flow("store.start") { enforceStoreCap(it) }
        }.onFailure { Log.warn("store", "start housekeeping failed: ${it::class.simpleName}") }
        leaveOldForwarding()
    }

    /** Makes the [Core] in its flow and follows what it pushes. */
    internal suspend fun create(make: (flow: String) -> Core): Core = flow("core_init") { id ->
        make(id).also { created ->
            created.setEvents(AppEventsBridge)
            AppStore.follow(created)
        }
    }

    /**
     * P0-1 demo-only (docs/RED-TEAM-2.md): hard-disabled. Background identity proof can
     * drive a silent re-login with the saved password through the legacy VTOP client, so
     * it must not run until the MasterSoft erp-client (manual captcha, no silent
     * re-login) replaces it. Kept as a no-op so callers need no demo-only branches.
     */
    fun proveInBackground() {
        Log.info("account", "background proof disabled in demo-only build")
    }

    /**
     * P0-1 demo-only (docs/RED-TEAM-2.md): hard-disabled for the same reason as
     * [proveInBackground] — leaving old forwarding addresses first takes an identity,
     * which can drive a silent re-login. Queued leaves simply stay queued in Rust until
     * real ERP login lands; nothing is sent in this build.
     */
    fun leaveOldForwarding() {
        Log.info("forwarding", "forwarding leave disabled in demo-only build")
    }

    suspend fun await(): Core = core.await()

    @OptIn(ExperimentalCoroutinesApi::class)
    fun ready(): Core? = if (core.isCompleted && !core.isCancelled) runCatching { core.getCompleted() }.getOrNull() else null

    /** Drops non-essential in-memory page caches when Android signals memory pressure or backgrounding. */
    fun trimMemory(background: Boolean) {
        PageMemoryCache.clear()
        TimetablePrefetch.clear()
        if (background) {
            ready()?.let { c ->
                AppScope.launch(Dispatchers.IO) { runCatching { c.trimMemory() } }
            }
        }
    }
}
