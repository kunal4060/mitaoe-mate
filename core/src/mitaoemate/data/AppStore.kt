package mitaoemate.data

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import mitaoemate.core.AccountStatus
import mitaoemate.core.AppPhase
import mitaoemate.core.AutofillState
import mitaoemate.core.ClientConfigView
import mitaoemate.core.Core
import mitaoemate.core.DownloadFolder
import mitaoemate.core.FeatureFlags
import mitaoemate.core.Forwarding
import mitaoemate.core.ForwardingAutofill
import mitaoemate.core.ForwardingReadiness
import mitaoemate.core.ForwardingUses
import mitaoemate.core.GmailAutofill
import mitaoemate.core.InstallChannel
import mitaoemate.core.SemesterState
import mitaoemate.core.Setup
import mitaoemate.core.ShellListener
import mitaoemate.core.ShellView
import mitaoemate.core.ShellWatch
import mitaoemate.core.Standing
import mitaoemate.core.SyncHealth
import mitaoemate.core.ThemeMode
import mitaoemate.core.TimetableViewMode
import mitaoemate.core.VitianBackup
import mitaoemate.core.VitianStatus
import mitaoemate.core.shellBoot
import mitaoemate.core.Settings as RustSettings
import mitaoemate.platform.PlatformLock
import mitaoemate.platform.isMainThread
import mitaoemate.platform.postMain
import mitaoemate.platform.withPlatformLock

/**
 * What the shell shows of Rust ([ShellView], `shell.rs`): the phase, account, settings, semesters,
 * sync health, Fetch all, activity, unseen changes and the open prompts. Rust pushes every change
 * from one task, in order and coalesced; screens read [view]. Kotlin writes only what Rust can't
 * push: the settings before the core starts ([boot], then each setter's result) and a core that
 * failed to start ([bootFailed]).
 */
object AppStore : ShellListener {
    // Pure-Kotlin placeholder so touching AppStore on Main before core-init never loads the .so.
    private val views = MutableStateFlow(initialBootView())

    val flow: StateFlow<ShellView> = views.asStateFlow()

    var view by mutableStateOf(views.value)
        private set

    /** Held so the pushes go on for the life of the process. */
    private var watch: ShellWatch? = null

    /** Completed once Rust's first [ShellView] lands, or boot fails for good ([bootFailed]). */
    private val synced = CompletableDeferred<Unit>()

    private val lock = PlatformLock()

    /**
     * Terminal latch, guarded by [lock]: once [bootFailed] sets it, no publisher but
     * [bootFailed] itself may replace the view again. There is no retry or reset path
     * (boot is one-shot per process), so a push that was in flight when boot failed —
     * or a watch/settings/boot update landing after it — is dropped instead of
     * resurrecting the failed core's account, docs and phase over the cleared view.
     */
    private var bootFailureLatched = false

    /**
     * Newest Rust push version accepted, guarded by [lock]; null until the first
     * lands (its version may be 0, the boot placeholder's own). Kotlin writes keep
     * the published version, so comparing a push against the view's version alone
     * lets an in-flight push of that same version land after a settings write and
     * regress it until Rust's next push; comparing against this drops it instead.
     */
    private var lastRustVersion: ULong? = null

    /**
     * Identity of the newest view accepted for publishing, guarded by [lock].
     * Transition detection must happen here, at publish time, not when the
     * main thread applies a view: applies read the newest view, so an
     * A -> B -> A burst that lands before the main queue drains would look
     * like A -> A there and never clear B's page/history caches (the cache
     * key carries the semester, not the username). Each accepted publish
     * instead carries its own clear flag to its main-thread apply, in queue
     * order, so a B page snapshot posted between the two shell posts is
     * cleared by the second one.
     */
    private var publishedUser: String? = null
    private var publishedSemester: String? = null

    /**
     * Newest settings Kotlin published before Rust's first push, guarded by
     * [lock]. That first push may be the hub's version-0 boot view, read by
     * the watch before a settings write that has since landed in Kotlin:
     * accepting it as-is would regress the write until the next push (the
     * stale-version guard has no baseline yet). A version-0 first push
     * therefore takes these settings; a newer first push already carries
     * the store's latest (the store tells the hub every change once wired),
     * so the pending copy is simply dropped.
     */
    private var pendingKotlinSettings: RustSettings? = null

    private fun applyView(clearHistories: Boolean) {
        try {
            // A cache clear must never wedge the shell on the previous account's
            // view (or crash the main thread applying it): log and still land.
            if (clearHistories) {
                runCatching { Histories.clear() }
                    .onFailure { logWarnSafely("shell", "history clear failed: ${it::class.simpleName}") }
            }
        } finally {
            // Always the newest view, never the one this apply was queued for:
            // applying a queued view itself could resurrect it over a
            // BootFailed view that landed after it was published.
            view = views.value
        }
    }

    /**
     * Publishes [next] unless boot has failed terminally; returns whether it landed.
     * The latch check and the publish are one locked step, so a publisher racing
     * [bootFailed] either lands first (and is cleared by it) or is dropped — never
     * lands after it. Only [bootFailed] passes [terminal]. A Rust push
     * ([fromRust]) no newer than the last one accepted is dropped too: one watch
     * delivers in order, but a push already in flight from a replaced watch
     * ([follow]) can land after its successor's newer one — or, at the same
     * version, after a Kotlin settings write that kept that version, regressing
     * the settings it just published. Kotlin's own writes (boot/settings) keep
     * or reset the version, so they are exempt.
     */
    private fun set(next: ShellView, terminal: Boolean = false, fromRust: Boolean = false): Boolean {
        var clearHistories = false
        val accepted = withPlatformLock(lock) {
            val stalePush = fromRust && lastRustVersion?.let { next.version <= it } == true
            if ((bootFailureLatched && !terminal) || stalePush) {
                false
            } else {
                val toPublish = if (fromRust && lastRustVersion == null) {
                    val pending = pendingKotlinSettings
                    pendingKotlinSettings = null
                    if (pending != null && next.version == 0uL) withSettings(next, pending) else next
                } else {
                    next
                }
                val nextSemester = (toPublish.semesters as? SemesterState.Ready)?.semesters?.selected
                clearHistories = historyClearNeeded(
                    publishedUser, publishedSemester, toPublish.account.username, nextSemester,
                )
                publishedUser = toPublish.account.username
                publishedSemester = nextSemester
                views.value = toPublish
                if (fromRust) lastRustVersion = next.version
                true
            }
        }
        if (!accepted) return false
        // Compose state is written on main only.
        if (isMainThread()) {
            applyView(clearHistories)
        } else {
            postMain { applyView(clearHistories) }
        }
        return true
    }

    override fun onShell(view: ShellView) {
        if (set(view, fromRust = true)) synced.complete(Unit)
    }

    suspend fun awaitSync() = synced.await()

    internal fun follow(core: Core) {
        if (withPlatformLock(lock) { bootFailureLatched }) return
        val started = core.watchShell(this)
        // Boot may have failed while the watch was starting, after bootFailed()
        // already stopped the previous watch: stop this one instead of keeping a
        // watch whose pushes would all be dropped by the latch. A second follow
        // likewise stops the watch it replaces instead of leaking a duplicate
        // pusher for the process life.
        var replaced: ShellWatch? = null
        val stop = withPlatformLock(lock) {
            if (bootFailureLatched) {
                true
            } else {
                replaced = watch
                watch = started
                false
            }
        }
        // Stopping a doomed/replaced watch must not fail boot: the kept watch
        // (or the latch) already decides what may publish.
        if (stop) runCatching { started.stop() }
        replaced?.let { runCatching { it.stop() } }
    }

    internal fun settings(settings: RustSettings) {
        withPlatformLock(lock) {
            if (lastRustVersion == null && !bootFailureLatched) pendingKotlinSettings = settings
            set(withSettings(views.value, settings))
        }
    }

    /**
     * [settings], but only if no Rust push has landed since [version] was
     * captured: the check and the publish are one locked step against [set]'s
     * push path, so a Kotlin snapshot read before that push cannot overwrite
     * the push's newer settings. False means the caller should re-read Rust
     * and retry (or the boot-failure latch refused it, as in [set]).
     */
    internal fun settingsIfVersion(settings: RustSettings, version: ULong): Boolean =
        withPlatformLock(lock) {
            if (views.value.version != version) {
                false
            } else {
                // Same pending/fold-in as settings(): a first push still in
                // flight (its version may equal the placeholder's, so the
                // version check alone cannot see it coming) must not regress
                // these settings when it lands.
                if (lastRustVersion == null && !bootFailureLatched) pendingKotlinSettings = settings
                set(withSettings(views.value, settings))
            }
        }

    internal fun boot(settings: RustSettings) {
        // Only the pre-core placeholder may be replaced wholesale. A late boot
        // (settings finishing after Rust's first push) must not regress the live
        // account/phase back to Booting/SignedOut until some later push; its
        // settings still land.
        withPlatformLock(lock) {
            if (views.value.phase == AppPhase.Booting && !synced.isCompleted) {
                set(shellBoot(settings))
            } else {
                set(withSettings(views.value, settings))
            }
        }
    }

    internal fun bootFailed(reason: String) {
        var toStop: ShellWatch? = null
        try {
            withPlatformLock(lock) {
                // First failure wins: a second call must not rewrite the reason
                // (or re-clear) over the terminal view already shown.
                if (bootFailureLatched) return@withPlatformLock
                // Latch and publish first: an in-flight onShell either already
                // published (cleared by the terminal view) or is dropped when it
                // reaches set(). create() may already have started the watch
                // before boot() failed (e.g. the demo gate), so it is stopped
                // below and everything account-shaped its first push may have
                // carried in is cleared here.
                bootFailureLatched = true
                pendingKotlinSettings = null
                toStop = watch
                watch = null
                set(bootFailedView(views.value, reason), terminal = true)
            }
        } finally {
            // Stop outside the lock: Rust's stop waits out a delivery already in
            // flight, and that delivery's set() waits for this lock — stopping
            // under it deadlocks both threads. Latched above, the in-flight push
            // is dropped as soon as it reaches set(), so the stop then returns.
            // A stop that throws must not keep the cleared view from landing.
            toStop?.let { runCatching { it.stop() } }
            // A dropped late push no longer completes this; boot failure is terminal,
            // so awaitSync() must not hang waiting for a view that will never land —
            // not even if publishing that view itself threw.
            synced.complete(Unit)
        }
    }
}

/**
 * Whether publishing an identity change must clear the page/history caches:
 * any change of user or selected semester away from a real previous
 * identity. The placeholder's (null, null) clears nothing — no cache can
 * hold a student's pages before the first identity lands, and a sign-out
 * transition has already cleared by the time the next sign-in arrives.
 */
internal fun historyClearNeeded(
    previousUser: String?,
    previousSemester: String?,
    nextUser: String?,
    nextSemester: String?,
): Boolean =
    (previousUser != null || previousSemester != null) &&
        (previousUser != nextUser || previousSemester != nextSemester)

/**
 * [view] with Kotlin-published [settings] and the slices Rust derives from
 * them in `ShellView::set_settings`, so the shell never shows a settings
 * snapshot beside stale derived state until Rust's push lands: the top-level
 * sync health follows the settings', a health back to Active clears the
 * paused text (the Paused text itself is Rust's `PauseReason::text`, so a
 * newly-paused health keeps the previous text until the push), and the
 * autofill pick follows `otpSource` while mail forwarding is enabled (with
 * it disabled Rust forces the Gmail pick, which the last push already set).
 */
internal fun withSettings(view: ShellView, settings: RustSettings): ShellView = view.copy(
    settings = settings,
    syncHealth = settings.syncHealth,
    syncPaused = if (settings.syncHealth is SyncHealth.Active) null else view.syncPaused,
    autofill = if (view.features.mailForwarding) {
        view.autofill.copy(picked = settings.otpSource)
    } else {
        view.autofill
    },
)

/**
 * The terminal view for a core that failed to start, built from [initialBootView] —
 * never copied from [current]. `create()` may already have started the watch before
 * `boot()` failed (e.g. the demo gate), so [current] may carry a possibly non-demo
 * first push: activity, unseen changes, autofill, VITian, sync/fetch state, the
 * Discord/invite strings, feature flags, client config, and settings' student/avatar
 * among it. Copying [current] and clearing a named subset would leave the rest
 * readable via [AppStore.flow]/[AppStore.view] for the process life, behind a latch
 * that blocks every later publisher. Only the appearance settings carry over, so the
 * failure screen keeps the user's theme; everything else is the boot placeholder's
 * defaults. The settings on disk are untouched — the next process reloads them.
 */
internal fun bootFailedView(current: ShellView, reason: String): ShellView {
    val initial = initialBootView()
    val settings = current.settings
    return initial.copy(
        phase = AppPhase.BootFailed(reason),
        settings = initial.settings.copy(
            themeMode = settings.themeMode,
            colorChoice = settings.colorChoice,
            pureBlack = settings.pureBlack,
            displaySize = settings.displaySize,
            designConfig = settings.designConfig,
        ),
    )
}

internal fun initialBootView(): ShellView = ShellView(
    version = 0uL,
    phase = AppPhase.Booting,
    account = AccountStatus.SignedOut,
    settings = RustSettings(
        showSkipAdvice = false,
        calculatedInsights = false,
        storageNoteSeen = false,
        otpSource = null,
        haptics = true,
        autoRefresh = false,
        showBackgroundErrors = false,
        timetableView = TimetableViewMode.AGENDA,
        themeMode = ThemeMode.SYSTEM,
        colorChoice = null,
        pureBlack = false,
        displaySize = 100,
        avatarPath = null,
        navTabs = listOf("timetable", "attendance", "more"),
        developerEnabled = false,
        inspectTraffic = false,
        httpEngine = true,
        backgroundSync = false,
        liveUpdates = false,
        classMode = false,
        assistant = false,
        calendarSync = false,
        setup = Setup.NOT_YET,
        student = null,
        wrappedSeen = emptyList(),
        wrappedHideGrades = emptyList(),
        wrappedHideName = false,
        wrappedHideHostel = false,
        syncHours = 3,
        syncHealth = SyncHealth.Active(0u),
        syncCourse = null,
        notifyOff = emptyList(),
        liveUpdatesOff = emptyList(),
        tuned = emptyMap(),
        vtopCompact = true,
        vtopDesktop = false,
        semesterPicker = true,
        outingContact = null,
        downloadFolder = DownloadFolder.Unasked,
        messTimings = null,
        messSheet = null,
        designConfig = null,
    ),
    semesters = SemesterState.None,
    syncHealth = SyncHealth.Active(0u),
    syncPaused = null,
    fetchAllRunning = false,
    fetchAllStatus = null,
    activity = emptyList(),
    unseenChanges = 0u,
    // No prompt field here: the default (local-only) shell snapshot has none.
    otp = null,
    docs = emptyList(),
    gmail = null,
    forwarding = Forwarding.Off("", ForwardingReadiness.OFF, ForwardingUses(usableForAutofill = false, readyForSync = false)),
    autofill = AutofillState(null, ForwardingAutofill.OFF, GmailAutofill.DISCONNECTED),
    vitian = VitianBackup(available = false, enabled = false, status = VitianStatus.Disconnected, lastUsedAt = null),
    discordUrl = null,
    inviteMessage = null,
    features = FeatureFlags(
        serverConfigured = false,
        connectedApps = false,
        accountSync = false,
        mailForwarding = false,
        proxy = false,
        vitianBackup = false,
    ),
    clientConfig = ClientConfigView(
        synced = false,
        updatedAt = 0u,
        appBuild = 0u,
        appVersion = "",
        // Pre-boot placeholder: claim no update destination until Rust
        // reports the real channel (never a Play/APK offer by default).
        installChannel = InstallChannel.UNAVAILABLE,
        update = null,
        notices = emptyList(),
        allMatchingNotices = emptyList(),
        pausedScopes = emptyList(),
        loginPaused = null,
        writesPaused = null,
        pagePauses = emptyList(),
        updateButtonLabel = "Update unavailable",
    ),
)

val AccountStatus.username: String? get() = (this as? AccountStatus.SignedIn)?.username

val AccountStatus.rejected: Boolean get() = (this as? AccountStatus.SignedIn)?.standing is Standing.PasswordRejected

val AccountStatus.demo: Boolean get() = (this as? AccountStatus.SignedIn)?.standing == Standing.Demo
