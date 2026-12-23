package mitaoemate

import android.app.AlarmManager
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProviderInfo
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.net.Uri
import android.os.Build
import androidx.collection.intSetOf
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.*
import androidx.glance.ColorFilter
import androidx.glance.GlanceId
import androidx.glance.GlanceModifier
import androidx.glance.GlanceTheme
import androidx.glance.Image
import androidx.glance.ImageProvider
import androidx.glance.LocalContext
import androidx.glance.LocalSize
import androidx.glance.action.Action
import androidx.glance.action.clickable
import androidx.glance.appwidget.GlanceAppWidget
import androidx.glance.appwidget.GlanceAppWidgetManager
import androidx.glance.appwidget.GlanceAppWidgetReceiver
import androidx.glance.appwidget.action.actionStartActivity
import androidx.glance.appwidget.appWidgetBackground
import androidx.glance.appwidget.cornerRadius
import androidx.glance.appwidget.lazy.LazyColumn
import androidx.glance.appwidget.lazy.LazyListScope
import androidx.glance.appwidget.updateAll
import androidx.glance.background
import androidx.glance.color.ColorProvider as dayNightColorProvider
import androidx.glance.color.ColorProviders
import androidx.glance.color.DynamicThemeColorProviders
import androidx.glance.color.colorProviders
import androidx.glance.layout.Alignment
import androidx.glance.layout.Box
import androidx.glance.layout.Column
import androidx.glance.layout.Row
import androidx.glance.layout.RowScope
import androidx.glance.layout.Spacer
import androidx.glance.layout.fillMaxSize
import androidx.glance.layout.fillMaxWidth
import androidx.glance.layout.height
import androidx.glance.layout.padding
import androidx.glance.layout.size
import androidx.glance.layout.width
import androidx.glance.text.FontWeight
import androidx.glance.text.Text
import androidx.glance.text.TextStyle
import androidx.glance.unit.ColorProvider
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicLong
import java.util.concurrent.locks.ReentrantLock
import kotlin.concurrent.withLock
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.reflect.KClass
import mitaoemate.core.Core
import mitaoemate.core.ThemeMode
import mitaoemate.data.AppCore
import mitaoemate.data.AppStore
import mitaoemate.data.Settings
import mitaoemate.data.demo
import mitaoemate.data.offMain
import mitaoemate.data.username
import mitaoemate.data.coreFlow
import mitaoemate.observability.Log
import mitaoemate.ui.relativeTime

object Widgets {
    const val OPEN_EXTRA = "open"

    const val TALL_DP = 120

    const val BADGE_DP = 170

    /** Set once the pickers' previews are published; renamed when a widget's look changes, so they publish again. */
    private const val PREVIEW_SET = "preview_set_widgets_redacted_v3"

    /** Serializes refreshes so an older load cannot land after a newer theme/data snapshot. */
    private val refreshLock = Mutex()

    private val receivers: List<Pair<GlanceAppWidget, KClass<out GlanceAppWidgetReceiver>>> = listOf(
        TimetableWidget to TimetableWidgetReceiver::class,
        AttendanceWidget to AttendanceWidgetReceiver::class,
        ExamsWidget to ExamsWidgetReceiver::class,
    )

    suspend fun refresh(context: Context) {
        // Mutex first, then IO: concurrent callers (app stop, settings, alarms) queue
        // instead of racing snapshots, and a queued refresh still draws the latest state.
        refreshLock.withLock { offMain("widget", "refresh") { draw(context) } }
    }

    private suspend fun draw(context: Context) {
        // One broken or hung widget leaves the others drawn: each update is bounded.
        receivers.forEach {
            offMain("widget", "update ${it.first::class.simpleName}") {
                withTimeoutOrNull(UPDATE_TIMEOUT_MS) { it.first.updateAll(context) }
                    ?: Log.warn("widget", "update ${it.first::class.simpleName} timed out")
            }
        }
        val prefs = context.getSharedPreferences("widget", Context.MODE_PRIVATE)
        if (Build.VERSION.SDK_INT < 35 || prefs.getBoolean(PREVIEW_SET, false)) return
        val now = System.currentTimeMillis()
        if (!previewRetryDue(prefs.getLong("${PREVIEW_SET}_at", 0L), now)) return
        prefs.edit().putLong("${PREVIEW_SET}_at", now).apply()
        val manager = GlanceAppWidgetManager(context)
        val categories = intSetOf(AppWidgetProviderInfo.WIDGET_CATEGORY_HOME_SCREEN, AppWidgetProviderInfo.WIDGET_CATEGORY_KEYGUARD)
        // Bounded and guarded like the updates above: this runs under
        // refreshLock, so a hung or throwing preview publish must not block
        // every later refresh (theme, sign-out, boundary) behind it.
        var published = true
        for (receiver in receivers) {
            val result = widgetAttempt {
                withTimeoutOrNull(UPDATE_TIMEOUT_MS) { manager.setWidgetPreviews(receiver.second, categories) }
            }.onFailure { Log.warn("widget", "preview publish unavailable: ${it::class.simpleName}") }
            if (result.getOrNull() != GlanceAppWidgetManager.SET_WIDGET_PREVIEWS_RESULT_SUCCESS) {
                published = false
                if (result.isSuccess && result.getOrNull() == null) Log.warn("widget", "preview publish timed out")
            }
        }
        if (published) prefs.edit().putBoolean(PREVIEW_SET, true).apply()
    }

    /** One widget's redraw budget: settings (15 s gate) plus the cache read below. */
    private const val UPDATE_TIMEOUT_MS = 30_000L

    /** Loads persisted settings before reading them during cold widget updates or previews. */
    suspend fun loadSettings(context: Context) {
        widgetAttempt { Settings.ensureLoaded(context.applicationContext) }
            .onFailure { Log.warn("widget", "settings unavailable: ${it::class.simpleName}") }
    }

    /**
     * Whether this instance must hide personal data (see [redactWidget]). The host
     * category comes from the instance's own options, so a lock-screen instance is
     * redacted in every snapshot it ever renders, not just ones drawn while locked.
     * A failed or empty host lookup redacts too: an unidentified host may be the
     * keyguard, and a snapshot rendered while unlocked is what the lock screen
     * later shows. Callers check this before loading any cached data.
     */
    fun redacted(context: Context, id: GlanceId): Boolean {
        val host = runCatching {
            val appWidgetId = GlanceAppWidgetManager(context).getAppWidgetId(id)
            AppWidgetManager.getInstance(context).getAppWidgetOptions(appWidgetId)
                ?.getInt(AppWidgetManager.OPTION_APPWIDGET_HOST_CATEGORY, 0)
        }.getOrNull() ?: return true
        return redactWidget(host)
    }

    /**
     * One widget load, owner-bracketed: [block] receives the signed-in
     * username read before its cache reads, and the same read repeats
     * after them. The core envelope read is already identity-gated and
     * owner-stamped, but that gate answers at read time only — an
     * account switch landing between the demo-label check and the
     * cache read showed the demo bundle unlabelled (or one student's
     * snapshot under the next student's label), and a sign-out landing
     * mid-load could still render the previous owner's rows. Any owner
     * change across the bracket, or an owner read that fails on either
     * side (unverifiable is not verified), drops the snapshot to the
     * caller's empty state; the sign-out/switch refresh redraws it.
     */
    suspend fun <T> cached(context: Context, name: String, block: suspend (Core, String, String?) -> T): T? {
        // Core startup is guarded and bounded too: a throw or a hung boot must
        // degrade to the caller's empty state, not abort or stall provideGlance
        // before anything renders. Callers run loadSettings first (bounded by its
        // own gate); re-awaiting settings here would stack a second 15 s wait on a
        // stuck initializer, and the synchronous Settings.load this used to call
        // joined one unbounded. If settings failed, defaults apply for this
        // snapshot and the core read still gets its chance. The list wrapper tells
        // a timeout apart from a block that legitimately returns null (no cache).
        val attempt = widgetAttempt {
            AppCore.start(context)
            withTimeoutOrNull(CACHE_TIMEOUT_MS) {
                listOf(
                    coreFlow("widget.$name") { core, flow ->
                        val before = widgetAttempt { core.signedInUser(flow) }
                        val value = block(core, flow, before.getOrNull())
                        val after = widgetAttempt { core.signedInUser(flow) }
                        if (widgetOwnerStable(before, after)) {
                            value
                        } else {
                            Log.warn("widget", "$name owner changed during load; snapshot dropped")
                            null
                        }
                    },
                )
            }
        }.onFailure { Log.warn("widget", "$name unavailable: ${it::class.simpleName}") }
        val result = attempt.getOrNull()
        if (attempt.isSuccess && result == null) Log.warn("widget", "$name timed out after ${CACHE_TIMEOUT_MS}ms")
        return result?.firstOrNull()
    }

    /**
     * Whether [owner] (the username a load was bracketed under) is still
     * the signed-in owner at render time. The bracket in [cached] ends
     * when the load does; a sign-out or switch between load and
     * `provideContent` — with its empty redraw already drawn — must not
     * be overwritten by this snapshot landing after it. Bounded and
     * fail-closed like [cached]: a timeout, a failed read, or a changed
     * owner renders the empty face instead.
     */
    suspend fun ownerStillCurrent(context: Context, name: String, owner: String?): Boolean {
        val attempt = widgetAttempt {
            AppCore.start(context)
            withTimeoutOrNull(CACHE_TIMEOUT_MS) {
                listOf(coreFlow("widget.$name.owner") { core, flow -> widgetAttempt { core.signedInUser(flow) } })
            }
        }.onFailure { Log.warn("widget", "$name owner check unavailable: ${it::class.simpleName}") }
        val current = attempt.getOrNull()?.firstOrNull() ?: return false
        return widgetOwnerStable(Result.success(owner), current)
    }

    /** Cache-read budget once settings are in: a cold core boot plus one cached read. */
    private const val CACHE_TIMEOUT_MS = 10_000L

    /**
     * Whether the cached data behind this snapshot is the demo bundle's, so
     * the face can label it (docs/WIDGETS-REAL-DATA.md): screens carry a
     * DemoDataLabel, widgets showed the same fictional figures bare.
     * [owner] is the username [cached] bracketed the load under, read
     * inside the load because a cold widget process renders before the
     * shell's first push lands in [AppStore] (its placeholder account is
     * SignedOut), so a named owner decides: it names whose cache was
     * loaded, and a stale shell standing or username must neither label
     * a real owner's rows demo nor strip the label from the demo
     * owner's. Only with no named owner does the shell account's
     * username decide, and standing only when nobody is named at all
     * (the canonical identity-first rule). Demo preview reads as the
     * demo username too, but the core cache gate refuses preview reads,
     * so a preview snapshot is the empty face, never unlabelled bundle
     * data.
     */
    fun demoData(owner: String?): Boolean {
        val account = AppStore.view.account
        return widgetDemoAccount(owner, account.username, account.demo)
    }

    /**
     * Redraws [widget] just after its "Now"/"Next" flips ([inMs] from now; null cancels).
     * Widget content is a static snapshot and the 30-minute update period can leave a
     * finished class labelled "Now"; this boundary alarm is what retires it.
     * Exact only when exact alarms are available, inexact otherwise: always
     * before Android 12, and on 12+ only with the grant. SCHEDULE_EXACT_ALARM is
     * not declared in the manifest, so on Android 12+ (targetSdk 31+) there is no Settings
     * toggle to grant and this is inexact in practice there; declaring it (Play declaration +
     * policy) is undecided.
     */
    suspend fun scheduleBoundary(
        context: Context,
        widget: GlanceAppWidget,
        receiver: KClass<out GlanceAppWidgetReceiver>,
        inMs: Long?,
    ) {
        // Claimed before the timeout below: a call whose IO block outlives it
        // (a hung OEM binder call is not cancellable) must not land its
        // set/cancel after a newer call's, resurrecting a stale boundary or
        // cancelling the live one.
        val gate = boundaryGate(receiver)
        val generation = gate.next()
        // Bounded and off the caller's thread: this runs inside provideGlance, before
        // the snapshot renders, so a hung OEM alarm/widget-manager call must not
        // stall the redraw it exists to schedule.
        val done = withTimeoutOrNull(BOUNDARY_TIMEOUT_MS) {
            withContext(Dispatchers.IO) {
                widgetAttempt {
                    val app = context.applicationContext
                    val alarms = app.getSystemService(AlarmManager::class.java) ?: return@widgetAttempt
                    val manager = GlanceAppWidgetManager(app)
                    val ids = if (inMs == null) {
                        intArrayOf()
                    } else {
                        manager.getGlanceIds(widget::class.java).map { manager.getAppWidgetId(it) }.toIntArray()
                    }
                    val pending = boundaryPending(app, receiver, ids)
                    val delayMs = inMs ?: 0L
                    val shouldCancel = inMs == null || ids.isEmpty() || delayMs <= 0 || delayMs > MAX_BOUNDARY_MS
                    // Resolved before the gate lock below, so the lock is held
                    // only for the generation check and the set/cancel itself.
                    val exact = if (shouldCancel) {
                        false
                    } else {
                        boundaryExact(Build.VERSION.SDK_INT) { alarms.canScheduleExactAlarms() }
                    }
                    // Check and set/cancel under the gate lock: checked
                    // unlocked, a newer call could claim and set between
                    // this check and this set, and this stale boundary then
                    // overwrote the live one (or re-armed after a removal's
                    // cancel). A newer claim that lands first makes this
                    // generation stale by the time the lock is taken.
                    gate.lock.withLock {
                        if (gate.isCurrent(generation)) {
                            if (shouldCancel) {
                                alarms.cancel(pending)
                            } else {
                                val at = System.currentTimeMillis() + delayMs
                                try {
                                    if (exact) {
                                        alarms.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, pending)
                                    } else {
                                        alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, pending)
                                    }
                                } catch (e: SecurityException) {
                                    // Exact-alarm access revoked between the check and the set:
                                    // an inexact redraw still beats none.
                                    if (!exact) throw e
                                    alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, pending)
                                }
                            }
                        }
                    }
                }.onFailure { Log.warn("widget", "boundary alarm unavailable: ${it::class.simpleName}") }
            }
        }
        if (done == null) Log.warn("widget", "boundary alarm timed out")
    }

    /** Cancels [receiver]'s boundary alarm (its last widget was removed). */
    fun cancelBoundary(context: Context, receiver: KClass<out GlanceAppWidgetReceiver>) {
        val gate = boundaryGate(receiver)
        // Invalidate and cancel under the gate lock when it is free, so an
        // in-flight scheduleBoundary either sets before this cancel (and is
        // cancelled by it) or checks after it (and sees a stale generation).
        // tryLock, not lock: this runs on the receiver's thread, and a hung
        // platform set holding the lock must not block it into an ANR; in
        // that rare case invalidating alone is the old behaviour.
        if (!gate.lock.tryLock()) {
            gate.invalidate()
            return
        }
        try {
            gate.invalidate()
            widgetAttempt {
                val app = context.applicationContext
                app.getSystemService(AlarmManager::class.java)
                    ?.cancel(boundaryPending(app, receiver, intArrayOf()))
            }.onFailure { Log.warn("widget", "boundary cancel unavailable: ${it::class.simpleName}") }
        } finally {
            gate.lock.unlock()
        }
    }

    private fun boundaryPending(
        app: Context,
        receiver: KClass<out GlanceAppWidgetReceiver>,
        ids: IntArray,
    ): PendingIntent {
        val intent = Intent(app, receiver.java)
            .setAction(AppWidgetManager.ACTION_APPWIDGET_UPDATE)
            .putExtra(AppWidgetManager.EXTRA_APPWIDGET_IDS, ids)
        return PendingIntent.getBroadcast(
            app, receiver.java.name.hashCode(), intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
    }

    private const val BOUNDARY_TIMEOUT_MS = 2_000L

    /** Boundaries further out than this are left to the periodic redraw. */
    private const val MAX_BOUNDARY_MS = 18L * 60 * 60 * 1000
}

/**
 * One receiver's boundary-alarm generation: each schedule claims the next
 * generation and only the latest may set/cancel the alarm, so a schedule
 * orphaned by its timeout cannot overwrite a newer call's boundary (or a
 * removal's cancel) when its hung platform call finally returns.
 */
internal class BoundaryGate {
    private val generation = AtomicLong(0)

    /** Serializes a generation check with the alarm set/cancel it guards. */
    val lock = ReentrantLock()

    fun next(): Long = generation.incrementAndGet()

    fun invalidate() {
        generation.incrementAndGet()
    }

    fun isCurrent(claimed: Long): Boolean = generation.get() == claimed
}

private val boundaryGates = ConcurrentHashMap<KClass<out GlanceAppWidgetReceiver>, BoundaryGate>()

private fun boundaryGate(receiver: KClass<out GlanceAppWidgetReceiver>): BoundaryGate {
    val gate = BoundaryGate()
    return boundaryGates.putIfAbsent(receiver, gate) ?: gate
}

/**
 * [block]'s value or failure, like `attempt` but also degrading [LinkageError]: a
 * failed Rust `.so` load (`UnsatisfiedLinkError`, `NoClassDefFoundError`) reaches
 * [Widgets.cached] as an `Error` — rethrown by `AppCore.await()` from the boot
 * failure, or by the settings gate — and must still render the empty/redacted
 * face, not abort `provideGlance` into Glance's error layout. The same goes for
 * OEM platform calls in [Widgets.scheduleBoundary] (cf. `offMain`). Cancellation
 * still cancels. Other `Error`s deliberately propagate, [OutOfMemoryError]
 * included: VM distress is not a degradable data failure, and the logging and
 * rendering a degraded face needs cannot be trusted once the VM is out of
 * memory. Inline, so [block] may suspend and return from its caller.
 */
internal inline fun <T> widgetAttempt(block: () -> T): Result<T> = try {
    Result.success(block())
} catch (e: CancellationException) {
    throw e
} catch (e: Exception) {
    Result.failure(e)
} catch (e: LinkageError) {
    Result.failure(e)
}

/**
 * Lock-screen redaction, fail-closed: a snapshot outlives the lock state it was
 * rendered in — one drawn while unlocked is what the lock screen later shows —
 * so render-time lock state cannot bound who reads it. Only a positively
 * identified home-screen instance (visible only after unlock) carries personal
 * data; keyguard, searchbox, unlabelled (0) and unknown hosts all redact, even
 * while unlocked, in case that host surfaces on the lock screen.
 */
internal fun redactWidget(hostCategory: Int): Boolean =
    hostCategory != AppWidgetProviderInfo.WIDGET_CATEGORY_HOME_SCREEN

/** Only a positively identified home-screen preview shows demo data; keyguard and unknown previews redact. */
internal fun previewRedacted(widgetCategory: Int): Boolean =
    widgetCategory != AppWidgetProviderInfo.WIDGET_CATEGORY_HOME_SCREEN

/** The demo account's username (mmate-core/src/demo.rs); core's copy is module-internal, so widgets carry their own like the login/account features do. */
internal const val WIDGET_DEMO_USERNAME = "DEMO2026"

internal fun isDemoUsername(username: String?): Boolean =
    username?.trim()?.equals(WIDGET_DEMO_USERNAME, ignoreCase = true) == true

/**
 * Identity-first demo judgement for a widget snapshot's label (see
 * [Widgets.demoData]): the bracketed [owner] decides when named —
 * DEMO2026 (trimmed, any case) is demo, any real owner is not,
 * whatever the shell says — then the shell [accountUsername], and
 * [demoStanding] only when both are null/blank.
 */
internal fun widgetDemoAccount(owner: String?, accountUsername: String?, demoStanding: Boolean): Boolean {
    val namedOwner = owner?.trim()?.takeIf { it.isNotEmpty() }
    if (namedOwner != null) return isDemoUsername(namedOwner)
    val namedAccount = accountUsername?.trim()?.takeIf { it.isNotEmpty() }
    return namedAccount?.let { isDemoUsername(it) } ?: demoStanding
}

/**
 * Whether two owner reads bracket one identity: both must have
 * succeeded (a failed read verifies nothing) and name the same
 * student, compared as everywhere else identity is judged (trimmed,
 * case-insensitive; blank reads as nobody). Signed out on both sides
 * is stable — the core gate already answered that load with no data —
 * but any move into, out of, or between accounts is not.
 */
internal fun widgetOwnerStable(before: Result<String?>, after: Result<String?>): Boolean {
    if (before.isFailure || after.isFailure) return false
    fun owner(result: Result<String?>): String? =
        result.getOrNull()?.trim()?.lowercase()?.ifEmpty { null }
    return owner(before) == owner(after)
}

/**
 * [text] with the demo-honesty prefix when [demo]: the label leads, so the
 * ellipsising label/heading lines drop their tail before the warning. An
 * empty heading still says "Demo data" instead of showing nothing.
 */
internal fun widgetDemoLabel(demo: Boolean, text: String): String = when {
    !demo -> text
    text.isEmpty() -> "Demo data"
    else -> "Demo · $text"
}

/**
 * Whether a failed preview publish may retry: at most hourly, but a stamp in
 * the future (the clock was set back after the attempt) is due now, not
 * whenever the wall clock catches up with it.
 */
internal fun previewRetryDue(lastAtMs: Long, nowMs: Long): Boolean =
    lastAtMs <= 0 || lastAtMs > nowMs || nowMs - lastAtMs >= 60L * 60_000

/**
 * Whether a boundary alarm may be exact. Before Android 12 exact alarms need
 * no permission, so they are always available; from 12 they need the grant
 * [canScheduleExact] reports. The lambda is only invoked on 12+, where the
 * platform method exists.
 */
internal inline fun boundaryExact(sdkInt: Int, canScheduleExact: () -> Boolean): Boolean =
    sdkInt < Build.VERSION_CODES.S || canScheduleExact()

/**
 * Milliseconds from IST [secondOfDay] (as `istSecond` returns, 0..86_399) on [today]
 * until [boundaryMinute] (minute of day) on [day], plus a 2 s buffer past the flip.
 */
internal fun boundaryInMs(today: Int, secondOfDay: Int, day: Int, boundaryMinute: Int): Long =
    ((day - today).toLong() * 86_400 + boundaryMinute * 60L - secondOfDay) * 1_000 + 2_000

/**
 * How old the cached data behind a widget is, for its freshness label.
 * [atMs] is when the data was fetched/added (epoch ms); an unknown time says so
 * instead of looking fresh. Past [STALE_AFTER_MS] the label leads with "Stale" so
 * a days-old cache never reads like a current one (DESIGN-REVIEW P1 #12).
 * Full form ("Updated 2 h ago") for tall widgets, compact ("2h ago") for the short row.
 */
class DataAge(val full: String, val compact: String, val stale: Boolean)

internal const val STALE_AFTER_MS = 24L * 3_600_000

internal fun dataAge(atMs: Long, nowMs: Long, verb: String = "Updated"): DataAge {
    // A stamp far in the future is corrupt (or a seconds/ms mix-up), not fresh:
    // small clock skew still reads "just now" below.
    if (atMs <= 0 || atMs - nowMs > STALE_AFTER_MS) return DataAge("Update time unknown", "age unknown", stale = true)
    // Small clock skew (or the debug clock shift) stamps the cache ahead of
    // the render clock: both forms say "just now", not a future wall time.
    if (atMs > nowMs) return DataAge("$verb just now", "just now", stale = false)
    val ageMs = nowMs - atMs
    val stale = ageMs >= STALE_AFTER_MS
    val compact = when {
        ageMs < 60_000 -> "just now"
        ageMs < 3_600_000 -> "${ageMs / 60_000}m ago"
        ageMs < 86_400_000 -> "${ageMs / 3_600_000}h ago"
        ageMs < 7 * 86_400_000L -> "${ageMs / 86_400_000}d ago"
        else -> relativeTime(atMs, nowMs)
    }
    val full = "$verb ${relativeTime(atMs, nowMs)}"
    return if (stale) DataAge("Stale · $full", "stale · $compact", stale = true) else DataAge(full, compact, stale = false)
}

/** Subtle elevated surface for rows/cards on a pure-black OLED widget background. */
internal val PureBlackSurfaceVariant = Color(0xFF141414)

@Composable
fun WidgetTheme(
    // Read AppStore.flow directly so updates right after Settings.ensureLoaded/apply never see a stale Main post.
    themeMode: ThemeMode = AppStore.flow.value.settings.themeMode,
    pureBlack: Boolean = AppStore.flow.value.settings.pureBlack,
    content: @Composable () -> Unit,
) {
    val context = LocalContext.current
    val colors = remember(context, themeMode, pureBlack) { widgetColors(context, themeMode, pureBlack) }
    GlanceTheme(colors = colors, content = content)
}

internal fun widgetColors(context: Context, themeMode: ThemeMode, pureBlack: Boolean): ColorProviders {
    if (themeMode == ThemeMode.SYSTEM && !pureBlack) return DynamicThemeColorProviders
    // A platform colour lookup that throws (OEM dynamic-colour/config quirks)
    // must not fail composition into Glance's error layout on every widget:
    // the system dynamic scheme is readable, if not the chosen mode.
    return widgetAttempt {
        val lightCtx by lazy { context.withNightMode(night = false) }
        val darkCtx by lazy { context.withNightMode(night = true) }
        resolveWidgetColors(
            base = DynamicThemeColorProviders,
            themeMode = themeMode,
            pureBlack = pureBlack,
            dayOf = { it.getColor(lightCtx) },
            nightOf = { it.getColor(darkCtx) },
        )
    }.onFailure { Log.warn("widget", "theme colours unavailable: ${it::class.simpleName}") }
        .getOrDefault(DynamicThemeColorProviders)
}

internal fun resolveWidgetColors(
    base: ColorProviders,
    themeMode: ThemeMode,
    pureBlack: Boolean,
    dayOf: (ColorProvider) -> Color,
    nightOf: (ColorProvider) -> Color,
): ColorProviders {
    if (themeMode == ThemeMode.SYSTEM && !pureBlack) return base

    fun pick(provider: ColorProvider): ColorProvider = when (themeMode) {
        ThemeMode.SYSTEM -> provider
        ThemeMode.LIGHT -> ColorProvider(dayOf(provider))
        ThemeMode.DARK -> ColorProvider(nightOf(provider))
    }

    fun surface(provider: ColorProvider, blackColor: Color): ColorProvider = when (themeMode) {
        // Override night only so system light mode keeps its dynamic light surface.
        ThemeMode.SYSTEM -> dayNightColorProvider(day = dayOf(provider), night = blackColor)
        ThemeMode.LIGHT -> ColorProvider(dayOf(provider))
        ThemeMode.DARK -> ColorProvider(if (pureBlack) blackColor else nightOf(provider))
    }

    return colorProviders(
        primary = pick(base.primary),
        onPrimary = pick(base.onPrimary),
        primaryContainer = pick(base.primaryContainer),
        onPrimaryContainer = pick(base.onPrimaryContainer),
        secondary = pick(base.secondary),
        onSecondary = pick(base.onSecondary),
        secondaryContainer = pick(base.secondaryContainer),
        onSecondaryContainer = pick(base.onSecondaryContainer),
        tertiary = pick(base.tertiary),
        onTertiary = pick(base.onTertiary),
        tertiaryContainer = pick(base.tertiaryContainer),
        onTertiaryContainer = pick(base.onTertiaryContainer),
        error = pick(base.error),
        errorContainer = pick(base.errorContainer),
        onError = pick(base.onError),
        onErrorContainer = pick(base.onErrorContainer),
        background = surface(base.background, Color.Black),
        onBackground = surface(base.onBackground, Color.White),
        surface = surface(base.surface, Color.Black),
        onSurface = surface(base.onSurface, Color.White),
        surfaceVariant = surface(base.surfaceVariant, PureBlackSurfaceVariant),
        onSurfaceVariant = pick(base.onSurfaceVariant),
        outline = pick(base.outline),
        inverseOnSurface = pick(base.inverseOnSurface),
        inverseSurface = pick(base.inverseSurface),
        inversePrimary = pick(base.inversePrimary),
        widgetBackground = surface(base.widgetBackground, Color.Black),
    )
}

private fun Context.withNightMode(night: Boolean): Context {
    val flag = if (night) Configuration.UI_MODE_NIGHT_YES else Configuration.UI_MODE_NIGHT_NO
    val config = Configuration(resources.configuration).apply {
        uiMode = (uiMode and Configuration.UI_MODE_NIGHT_MASK.inv()) or flag
    }
    return createConfigurationContext(config)
}

/**
 * The data URI that makes one widget's tap PendingIntent distinct from the
 * others'. PendingIntent identity follows `Intent.filterEquals`, which
 * ignores extras, and Glance's intent form of `actionStartActivity` adds no
 * trampoline of its own: with only the "open" extra differing, the three
 * widgets shared one PendingIntent and whichever rendered last decided
 * where every widget's tap landed.
 */
internal fun widgetOpenUri(open: String): String = "mitaoemate://widget/$open"

@Composable
fun widgetOpenAction(open: String): Action {
    val context = LocalContext.current
    // SINGLE_TOP with CLEAR_TOP: deliver to the running MainActivity via onNewIntent,
    // preserving its nav stack. CLEAR_TOP alone finishes and recreates a
    // standard-launchMode activity; the manifest's singleTask covers external senders,
    // and this flag keeps the intent correct on its own. The data URI (see
    // widgetOpenUri) is identity only; the action stays null, so MainActivity
    // never treats the tap as a shared/viewed file.
    val intent = Intent().setClassName(context, "mitaoemate.MainActivity").putExtra(Widgets.OPEN_EXTRA, open)
        .setData(Uri.parse(widgetOpenUri(open)))
        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
    return actionStartActivity(intent)
}

@Composable
fun widgetRoot(open: String, openAction: Action = widgetOpenAction(open)): GlanceModifier =
    GlanceModifier.fillMaxSize().appWidgetBackground().cornerRadius(android.R.dimen.system_app_widget_background_radius)
        .clickable(openAction)

@Composable
fun widgetBadge(): Boolean {
    val size = LocalSize.current
    // The 54 dp cookie also needs the height: a wide-but-short widget (the xml
    // allows 40 dp) would clip it top and bottom.
    return size.width >= Widgets.BADGE_DP.dp && size.height >= 64.dp
}

@Composable
fun widgetTall() = LocalSize.current.height >= Widgets.TALL_DP.dp

/** Room for the short face's label + name + chips without clipping at the 40 dp minimum height. */
@Composable
fun widgetRoomForChips() = LocalSize.current.height >= 76.dp

/** Resolves a `widget_*` drawable in the host app's resources by name (kept in `app/res/raw/keep.xml`). */
private val drawableCache = ConcurrentHashMap<String, Int>()

@Composable
internal fun widgetDrawable(name: String): Int {
    val context = LocalContext.current
    val key = "${context.packageName}/$name"
    drawableCache[key]?.let { return it }
    // A throwing resource lookup degrades to the same miss as an absent
    // drawable, not a failed composition on every widget that draws it.
    @Suppress("DiscouragedApi")
    val id = widgetAttempt { context.resources.getIdentifier(name, "drawable", context.packageName) }.getOrDefault(0)
    // Never cache a miss (0): a later redraw in a fixed package must resolve again.
    if (id != 0) drawableCache[key] = id
    return id
}

@Composable
fun WidgetMessage(open: String, icon: String, text: String, age: DataAge? = null) {
    val c = GlanceTheme.colors
    val badge = widgetBadge()
    Row(widgetRoot(open).background(c.widgetBackground).padding(start = if (badge) 8.dp else 14.dp, end = 14.dp), verticalAlignment = Alignment.CenterVertically) {
        if (badge) Cookie(c.primaryContainer) {
            Image(ImageProvider(widgetDrawable(icon)), null, GlanceModifier.size(22.dp), colorFilter = ColorFilter.tint(c.onPrimaryContainer))
        }
        Column(GlanceModifier.defaultWeight()) {
            Text(text, style = TextStyle(c.onSurface, 14.5.sp, FontWeight.Medium), maxLines = 2)
            // Even an empty state says how old the cache behind it is — unless the
            // widget is too short for a second line, where the message wins.
            if (age != null && LocalSize.current.height >= 56.dp) {
                Text(age.full, style = TextStyle(c.onSurfaceVariant, 11.sp, FontWeight.Medium), maxLines = 1)
            }
        }
    }
}

/** The lock-screen face of a widget: names the widget, reveals nothing personal. */
@Composable
fun WidgetRedacted(open: String, icon: String, what: String) {
    WidgetMessage(open, icon, "Unlock to view your $what")
}

@Composable
fun blockColors(danger: Boolean) = GlanceTheme.colors.let { if (danger) it.error to it.onError else it.primary to it.onPrimary }

@Composable
fun WidgetShort(open: String, label: String, name: String, badge: @Composable () -> Unit, danger: Boolean = false, age: DataAge? = null, chips: @Composable () -> Unit = {}) {
    val (fill, ink) = blockColors(danger)
    val wide = widgetBadge()
    Row(widgetRoot(open).background(fill).padding(start = if (wide) 8.dp else 14.dp, end = 14.dp), verticalAlignment = Alignment.CenterVertically) {
        if (wide) Cookie(ink) { badge() }
        Column(GlanceModifier.defaultWeight()) {
            // Freshness rides on the label line, right-aligned, so the label ellipsises before the age does.
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(label, GlanceModifier.defaultWeight(), TextStyle(ink, 12.sp, FontWeight.Medium), maxLines = 1)
                if (age != null) Text(age.compact, GlanceModifier.padding(start = 8.dp), TextStyle(ink, 11.sp, FontWeight.Medium), maxLines = 1)
            }
            Text(name, style = TextStyle(ink, 16.5.sp, FontWeight.Bold), maxLines = 1)
            if (widgetRoomForChips()) chips()
        }
    }
}

@Composable
fun BadgeText(big: String, small: String?, danger: Boolean = false) {
    val ink = blockColors(danger).first
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
        Text(big, style = TextStyle(ink, 14.sp, FontWeight.Bold), maxLines = 1)
        if (small != null) Text(small, style = TextStyle(ink, 9.5.sp, FontWeight.Medium), maxLines = 1)
    }
}

@Composable
fun WidgetTall(
    open: String,
    pill: String,
    range: String,
    name: String,
    chips: @Composable () -> Unit,
    heading: String,
    danger: Boolean = false,
    age: DataAge? = null,
    rows: LazyListScope.(openAction: Action) -> Unit,
) {
    val c = GlanceTheme.colors
    val (fill, ink) = blockColors(danger)
    val openAction = widgetOpenAction(open)
    // LazyColumn backs an Android ListView so tall widgets scroll when content exceeds the widget bounds.
    Box(widgetRoot(open, openAction).background(c.widgetBackground).padding(8.dp)) {
        LazyColumn(GlanceModifier.fillMaxSize()) {
            item {
                Column(GlanceModifier.fillMaxWidth().cornerRadius(22.dp).background(fill).clickable(openAction).padding(horizontal = 14.dp, vertical = 12.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(pill, GlanceModifier.cornerRadius(12.dp).background(ink).padding(horizontal = 9.dp, vertical = 3.dp), TextStyle(fill, 11.5.sp, FontWeight.Bold), maxLines = 1)
                        Text(range, GlanceModifier.defaultWeight().padding(start = 8.dp), TextStyle(ink, 12.5.sp, FontWeight.Medium), maxLines = 1)
                    }
                    Text(name, GlanceModifier.padding(top = 3.dp), TextStyle(ink, 20.sp, FontWeight.Bold), maxLines = 1)
                    chips()
                }
            }
            // Freshness sits in the heading, above the scrollable rows, so it is always visible.
            val headingWithAge = listOf(heading, age?.full.orEmpty()).filter { it.isNotEmpty() }.joinToString(" · ")
            if (headingWithAge.isNotEmpty()) {
                item {
                    Text(
                        headingWithAge,
                        GlanceModifier.fillMaxWidth().clickable(openAction).padding(start = 10.dp, end = 10.dp, top = 9.dp, bottom = 5.dp),
                        TextStyle(c.onSurfaceVariant, 12.5.sp, FontWeight.Medium),
                    )
                }
            }
            rows(openAction)
        }
    }
}

@Composable
fun WidgetRow(i: Int, count: Int, edge: Boolean, onClick: Action, content: @Composable RowScope.() -> Unit) {
    val c = GlanceTheme.colors
    val shape = widgetDrawable(
        when {
            count == 1 -> "widget_row_single"
            i == 0 -> "widget_row_first"
            i == count - 1 -> "widget_row_last"
            else -> "widget_row_mid"
        },
    )
    fun tinted(color: ColorProvider) = GlanceModifier.background(ImageProvider(shape), colorFilter = ColorFilter.tint(color))
    Box(GlanceModifier.fillMaxWidth().height(if (i == 0) 31.dp else 33.dp).padding(top = if (i == 0) 0.dp else 2.dp)) {
        Row((if (edge) tinted(c.primary).padding(start = 3.dp) else GlanceModifier).fillMaxSize().clickable(onClick)) {
            Row(tinted(c.surfaceVariant).fillMaxSize().padding(start = if (edge) 9.dp else 12.dp, end = 12.dp), verticalAlignment = Alignment.CenterVertically, content = content)
        }
    }
}

@Composable
fun Cookie(fill: ColorProvider, content: @Composable () -> Unit) {
    Box(
        GlanceModifier.size(54.dp).background(ImageProvider(widgetDrawable("widget_cookie")), colorFilter = ColorFilter.tint(fill)),
        contentAlignment = Alignment.Center,
    ) { content() }
    Spacer(GlanceModifier.width(10.dp))
}

/** A usable font scale: a non-finite or non-positive config value reads as 1, never NaN dp maths. */
internal fun validFontScale(fontScale: Float): Float =
    fontScale.takeIf { it.isFinite() && it > 0f } ?: 1f

/** The system font scale the host will render this snapshot's sp text at. */
@Composable
fun widgetFontScale(): Float = validFontScale(LocalContext.current.resources.configuration.fontScale)

/**
 * Character caps for the venue chip and each of [others] in a [widthDp]
 * widget (0 hides that chip). [chromeDp] is the horizontal space the
 * surrounding face already spends (paddings, and the short face's cookie);
 * the venue chip's own pin, gap and padding (30 dp) and each other chip's
 * padding and spacer are reserved too. The other chips (seat, time, code)
 * are served first, at the 24 chars they display at most — reserving their
 * full length over-truncated the venue beside a long seat/session string —
 * and the venue takes what is left, up to 40. At the 110 dp minimum width
 * the old venue floor of 4 still overflowed the row and clipped the seat
 * chip; now a venue that cannot fit beside the others is dropped instead,
 * and others that still cannot fit are capped in order rather than clipped.
 * [fontScale] widens every character: sp text renders that much larger at
 * the system's large-font setting, and caps computed at scale 1 overflowed
 * and clipped exactly as the minimum-width case did.
 */
internal fun chipCaps(widthDp: Float, chromeDp: Float, venue: String, others: List<String>, sizeSp: Float, fontScale: Float = 1f): Pair<Int, List<Int>> {
    val charDp = sizeSp * 0.58f * validFontScale(fontScale)
    if (charDp <= 0f || !widthDp.isFinite()) return 0 to others.map { 0 }
    val desired = others.map { it.length.coerceAtMost(24) }
    fun textBudget(withVenue: Boolean): Int {
        val spacers = if (withVenue) others.size else (others.size - 1).coerceAtLeast(0)
        val overheadDp = (if (withVenue) 30f else 0f) + others.size * 14f + spacers * 5f
        return ((widthDp - chromeDp - overheadDp) / charDp).toInt()
    }
    if (venue.isNotEmpty()) {
        val venueChars = (textBudget(withVenue = true) - desired.sum()).coerceAtMost(40)
        if (venueChars >= 4) return venueChars to desired
        // No room for a readable venue beside the others: drop it and give
        // its overhead back to them below.
    }
    var budget = textBudget(withVenue = false)
    val caps = desired.map { want ->
        val cap = want.coerceAtMost(budget.coerceAtLeast(0))
        budget -= cap
        // A chip capped under 4 chars says nothing; hide it (and any after
        // it, which the budget has already starved) instead of clipping.
        if (cap < 4 && cap < want) 0 else cap
    }
    return 0 to caps
}

/**
 * Character cap for a tall row's trailing text (room, advice, time) in a
 * [widthDp] widget whose leading column is [fixedDp] wide, reserving
 * 48 dp for the course/paper name between them; 0 hides the trailing text.
 * The fixed 16/18-char caps this replaces overflowed a 110 dp-wide tall
 * widget (the xml minimum) and squeezed the name out entirely.
 */
internal fun rowTrailingChars(widthDp: Float, fixedDp: Float, maxChars: Int, sizeSp: Float = 12f, fontScale: Float = 1f): Int {
    val charDp = sizeSp * 0.58f * validFontScale(fontScale)
    if (charDp <= 0f || !widthDp.isFinite()) return 0
    // Tall box padding (8 dp a side), row padding (12 dp a side), the
    // trailing text's 10 dp start gap, and the name's reserved 48 dp.
    val availableDp = widthDp - 16f - 24f - 10f - fixedDp - 48f
    val cap = (availableDp / charDp).toInt().coerceAtMost(maxChars)
    return if (cap < 4) 0 else cap
}

@Composable
fun Chips(place: String, rest: List<String>, size: TextUnit, chromeDp: Float = 44f) {
    val venue = place.trim()
    val others = rest.map { it.trim() }.filter { it.isNotEmpty() }
    if (venue.isEmpty() && others.isEmpty()) return
    val c = GlanceTheme.colors
    val chip = GlanceModifier.cornerRadius(10.dp).background(c.primaryContainer).padding(horizontal = 7.dp, vertical = 2.dp)
    val style = TextStyle(c.onPrimaryContainer, size, FontWeight.Medium)
    // Glance has no max-width modifier and a weighted chip would stretch a short
    // venue across the widget, so cap every chip by the widget's own width: a
    // long venue ellipsises instead of pushing the seat/time chips off the edge.
    // The default chrome is the tall header's (8 dp box + 14 dp card padding,
    // both sides); short-face callers pass their own.
    val (venueChars, otherCaps) = chipCaps(LocalSize.current.width.value, chromeDp, venue, others, size.value, widgetFontScale())
    if (venueChars == 0 && otherCaps.all { it == 0 }) return
    Row(GlanceModifier.padding(top = 5.dp), verticalAlignment = Alignment.CenterVertically) {
        var shown = false
        if (venueChars > 0) {
            Row(chip, verticalAlignment = Alignment.CenterVertically) {
                Image(ImageProvider(widgetDrawable("widget_pin")), null, GlanceModifier.size(12.dp), colorFilter = ColorFilter.tint(c.onPrimaryContainer))
                Text(ellipsize(venue, venueChars), GlanceModifier.padding(start = 4.dp), style, maxLines = 1)
            }
            shown = true
        }
        others.forEachIndexed { i, text ->
            if (otherCaps[i] == 0) return@forEachIndexed
            if (shown) Spacer(GlanceModifier.width(5.dp))
            Text(ellipsize(text, otherCaps[i]), chip, style, maxLines = 1)
            shown = true
        }
    }
}

/**
 * ERP text as a widget may carry it: trimmed and capped at [maxChars].
 * `maxLines = 1` only ellipsises on screen — the full string is still
 * parcelled in the RemoteViews, so a corrupt or drifted cache row with a
 * huge name/advice/venue could push the update past the binder limit and
 * fail every redraw, not just look long.
 */
internal fun widgetText(text: String, maxChars: Int): String = ellipsize(text.trim(), maxChars)

/**
 * The tall face's rows, capped: every row is composed into the snapshot
 * (and, on API 31+, parcelled with it), so a corrupt or drifted cache with
 * thousands of classes/courses/papers could push the update past the
 * binder limit and fail every redraw — the count form of [widgetText]'s
 * per-string cap. Real days/semesters sit far under the cap, and callers
 * pass rows already in display order, so the header and first rows survive.
 */
internal const val WIDGET_MAX_ROWS = 50

internal fun <T> widgetRows(rows: List<T>): List<T> = rows.take(WIDGET_MAX_ROWS)

/** [text] capped at [maxChars] with an ellipsis, for chip/row text Glance cannot bound. */
internal fun ellipsize(text: String, maxChars: Int): String {
    if (text.length <= maxChars) return text
    if (maxChars <= 1) return "…".take(maxChars.coerceAtLeast(0))
    var end = maxChars - 1
    // Never split a surrogate pair: a lone high surrogate renders as tofu.
    if (end > 0 && text[end - 1].isHighSurrogate()) end--
    return text.take(end).trimEnd() + "…"
}
