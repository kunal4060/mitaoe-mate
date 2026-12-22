package mitaoemate

import mitaoemate.ui.startSafely
import android.app.AutomaticZenRule
import android.app.NotificationManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.service.notification.Condition
import androidx.annotation.RequiresApi
import androidx.compose.runtime.*
import androidx.compose.ui.platform.LocalContext
import com.composables.icons.lucide.BellOff
import com.composables.icons.lucide.ExternalLink
import com.composables.icons.lucide.Lucide
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import mitaoemate.core.SettingChange
import mitaoemate.data.AppCore
import mitaoemate.data.AppScope
import mitaoemate.data.AppStore
import mitaoemate.data.offMain
import mitaoemate.data.Foreground
import mitaoemate.data.Settings
import mitaoemate.data.clockMs
import mitaoemate.observability.Log
import mitaoemate.observability.flow
import mitaoemate.observability.logAction
import mitaoemate.ui.AppTheme
import mitaoemate.ui.GroupItem
import mitaoemate.ui.ItemSwitch
import mitaoemate.ui.ListGroup
import mitaoemate.ui.autoMirrored
import mitaoemate.ui.rememberHaptics
import mitaoemate.ui.rememberOnResume

/**
 * Settings → In class (Android 10+, off by default): a Do Not Disturb rule of the app's own
 * ("In class", priority only) that is on while a class from the cached timetable is on, or an
 * exam from the cached schedule (from its reporting time to its end), as Rust's `now` says. An
 * inexact alarm ([LiveUpdateReceiver]) flips it at each start and end, so it can be a few minutes late; the
 * student can change or remove the rule in Android's Modes. A failed timetable read keeps the
 * rule's current state and retries in a few minutes instead of switching DND off. Switching the
 * feature off attempts removal even if DND access was revoked (some builds allow deleting an own
 * rule without it), a class ending attempts the same clearing, and a failed removal retries the
 * same way, so a rule left in STATE_TRUE is
 * not orphaned with no alarm left to clear it. Flows `classmode.*`.
 */
object ClassMode {
    private val CONDITION: Uri = Uri.parse("condition://mitaoemate/class")

    /**
     * One refresh at a time: the tile, the alarm, leaving the app and the settings switch can all
     * launch one together, and two overlapping refreshes could each add their own rule (the extra
     * one then keeps Do Not Disturb on after the kept rule is removed) or apply out of order, an
     * older snapshot switching DND back on after a newer one switched it off.
     */
    private val lock = Mutex()

    /**
     * One toggle at a time across the settings switch and the tile: both read the current
     * setting, await the write, then refresh/open DND access, and two overlapping toggles
     * read the same pre-toggle value and wrote the same target — a double tap (or a tile tap
     * racing the switch) flipped once instead of twice, or opened DND access twice. Separate
     * from [lock], which the refresh inside a toggle takes.
     */
    internal val toggleLock = Mutex()

    fun supported(): Boolean = Build.VERSION.SDK_INT >= 29

    // Null-safe: getSystemService is a platform type and OEM builds can hand back null;
    // dereferencing it crashed the tile and turned every refresh into a retry loop.
    fun granted(context: Context): Boolean =
        context.getSystemService(NotificationManager::class.java)?.isNotificationPolicyAccessGranted ?: false

    fun allow(context: Context) { context.startSafely(Intent(android.provider.Settings.ACTION_NOTIFICATION_POLICY_ACCESS_SETTINGS), "classmode") }

    suspend fun refresh(context: Context, flowName: String) {
        if (!supported()) return
        // NonCancellable: some callers are composition-scoped (the settings resume effect,
        // the insights switch), and leaving the screen cancelled a refresh mid-flight —
        // queued on the lock, reading the timetable, or arming the alarm — releasing the
        // lock with neither the rule applied nor a retry alarm armed, orphaning a rule in
        // STATE_TRUE. A refresh always runs to its apply/retry decision instead; that is
        // safe because it re-reads the setting at apply time, so a refresh whose caller
        // left still acts on the current setting, and the work is bounded local reads.
        // Application context up front: a refresh queued on the lock must not retain the
        // caller's activity for as long as the refresh ahead of it runs.
        val app = context.applicationContext
        withContext(NonCancellable) { refreshNow(app, flowName) }
    }

    private suspend fun refreshNow(app: Context, flowName: String) {
        flow(flowName) { f ->
            lock.withLock {
                // Self-load, wrapped as in LiveUpdates: a settings-load failure (or its
                // timeout) is "unknown", not off — the pre-load default classMode=false
                // must not remove the rule and switch DND off mid-class, and the throw
                // must not escape either: LiveUpdateReceiver runs Widgets.refresh after
                // this in the same chain, so it was skipped, and the alarm that woke us
                // is already consumed, leaving the rule's state frozen with nothing to
                // flip or clear it. Leave the rule untouched and retry instead; a
                // timeout does not poison the load gate, so the retry can still succeed
                // once the in-flight load publishes (and a fresh process re-loads).
                // Throwable, not attempt's Exception: the load gate poisons with whatever
                // the initializer threw, and a native-load failure is an Error
                // (UnsatisfiedLinkError) — escaping here skipped Widgets.refresh in the
                // receiver chain and crashed the settings resume effect, the two things
                // this wrap exists to prevent.
                val loaded = try {
                    Settings.ensureLoaded(app)
                    true
                } catch (e: CancellationException) {
                    throw e
                } catch (_: Throwable) {
                    false
                }
                if (!loaded) {
                    val retry = offMain("classmode", "retry alarm", f) { LiveUpdates.retryAlarm(app) }
                    Log.warn("classmode", if (retry == null) "settings unavailable and retry alarm could not be armed" else "settings unavailable: keeping Do Not Disturb as it is, retrying", f)
                    return@withLock
                }
                val at = clockMs()
                // The Live updates half of Rust's wake, as of this read: the schedule
                // alarm is shared with LiveUpdates.refresh, so a live switch flipped
                // while this refresh reads/arms makes the wake it arms stale for the
                // live update too (checked with `stale` below).
                val liveBefore = AppStore.flow.value.settings.let { it.liveUpdates to it.liveUpdatesOff }
                // Bounded: AppCore.await() itself has no timeout, and a boot that hangs
                // (rather than fails) held this lock forever with every later refresh
                // queued behind it and the rule's state frozen. A timeout reads as the
                // same "unknown" as a failed read below. 15 s matches the settings
                // load gate's bound.
                val now = offMain("classmode", "timetable", f) { withTimeoutOrNull(15_000) { AppCore.await().now(f, at) } }
                // Read in the lock, after the slow timetable read, never at launch: the switch
                // may have been flipped while this refresh queued behind another or read, and
                // the toggle's own refresh may never run (its screen left), so this one must
                // act on the current setting, not a launch-time snapshot.
                val on = AppStore.flow.value.settings.classMode
                // Re-read for the fail-safe return: if the feature was switched off
                // during the read, removal needs no timetable and must not wait for
                // the retry with DND still on.
                if (now == null && AppStore.flow.value.settings.classMode) {
                    // Fail safe: a failed core/cache read is "unknown", not "no class". Leave the
                    // rule's state untouched (DND stays on mid-class instead of switching off) and
                    // re-arm a retry, since the alarm that woke us is already consumed.
                    offMain("classmode", "retry alarm", f) { LiveUpdates.retryAlarm(app) }
                    Log.warn("classmode", "timetable unavailable: keeping Do Not Disturb as it is, retrying", f)
                    return@withLock
                }
                var alarmFailed = false
                now?.let {
                    val armed = offMain("classmode", "alarm", f) { LiveUpdates.alarm(app, it, at) }
                    alarmFailed = armed == null
                    if (alarmFailed && on) offMain("classmode", "retry alarm", f) { LiveUpdates.retryAlarm(app) }
                }
                val quiet = now?.quiet
                // The setting as applied, captured for the retry decision below: `on` is
                // already stale if the switch flipped during the alarm arming.
                var currentAtApply = on
                var accessAtApply = true
                // True when no removal retry is owed. False: a remove returned false. Null:
                // offMain caught a throw. Either way the removal is retried below instead of
                // being silently dropped with no alarm left to re-attempt it — the
                // now == null && !on path above arms no alarm of its own.
                val settled = offMain("classmode", "rule", f) {
                    // Re-read at apply time, still in the lock: a flip during the alarm arming
                    // above wins over `on`, even if that toggle's own refresh is then cancelled.
                    val current = AppStore.flow.value.settings.classMode
                    currentAtApply = current
                    val access = granted(app)
                    accessAtApply = access
                    // Only creating/updating/silencing need DND access. Clearing is
                    // attempted regardless of the grant — removal when off, and the
                    // STATE_FALSE when a class has ended: gating either guaranteed a
                    // STATE_TRUE orphan when access was revoked mid-class or before
                    // toggling off, while builds that allow touching an own rule
                    // without access can still clear it. Silencing stays gated: a
                    // revoked grant is the student saying no.
                    if (current && quiet != null && !access) return@offMain true
                    // No notification service on this build: retrying cannot conjure one,
                    // and dereferencing the platform-type null retried every few minutes.
                    val manager = app.getSystemService(NotificationManager::class.java) ?: run {
                        Log.warn("classmode", "no notification service: rule left as it is", f)
                        return@offMain true
                    }
                    try {
                        val done = apply(manager, app, current, quiet, access, f)
                        Log.info("classmode", "rule", f, mapOf("on" to "${current && quiet != null}", "removed" to "$done"))
                        done
                    } catch (e: SecurityException) {
                        // Refused for lack of access (revoked before or during apply): stock
                        // Android throws on enumerating/removing rules without the grant, so
                        // retrying would wake every few minutes — possibly for a rule that
                        // does not even exist — and still never succeed. The attempt is made;
                        // the next refresh after access returns (resume, tile, boot, alarm)
                        // removes any orphan. Still granted means a transient refusal: retry.
                        if (granted(app)) throw e
                        Log.warn("classmode", "rule clearing refused without Do Not Disturb access", f)
                        true
                    }
                }
                // Retry is also owed when the snapshot this refresh acted on went stale:
                // the setting flipped after `on` was read (Rust's wake then excludes the
                // quiet flip it now owes, or includes one it no longer does), the
                // timetable was unknown but the feature is on as applied (the fail-safe
                // return above only fires for the snapshot), arming the shared schedule
                // alarm failed while either feature it wakes for is on, or a Live
                // updates switch flipped during the read — this refresh then armed
                // (or cancelled) the shared alarm from a wake that excludes/includes
                // the live tick wrongly, possibly overwriting the alarm the live
                // toggle's own refresh had just armed. The toggles' own refreshes
                // usually cover these, but they may never run; without a retry the
                // rule was created STATE_FALSE with no alarm to ever silence, or left
                // STATE_TRUE with no alarm to clear it.
                val liveNow = AppStore.flow.value.settings.let { it.liveUpdates to it.liveUpdatesOff }
                val stale = (currentAtApply && (!on || now == null)) ||
                    (alarmFailed && (currentAtApply || liveNow.first)) ||
                    liveNow != liveBefore
                // A clearing attempt that a build refused without access (a remove
                // returning false rather than throwing) must not retry every few
                // minutes until access returns: nothing here can succeed sooner,
                // and the boundary/resume refresh after re-grant clears it. That
                // covers switching the feature off without access too — the main
                // clearing case — not only a class ending with the feature on:
                // requiring `currentAtApply` here left the off case re-arming the
                // retry (and waking the receiver) every few minutes indefinitely.
                val clearRefused = !accessAtApply && (!currentAtApply || quiet == null)
                if ((settled != true && !clearRefused) || stale) {
                    val retry = offMain("classmode", "retry alarm", f) { LiveUpdates.retryAlarm(app) }
                    Log.warn("classmode", if (retry == null) "rule not settled and retry alarm could not be armed" else "rule not settled: retrying", f)
                }
            }
        }
    }

    /**
     * Applies the setting to the rule(s); returns whether everything it owed settled —
     * every removal, and creation while silencing is owed now (false arms the caller's
     * retry). Throws propagate to offMain, which the caller also treats as unsettled.
     */
    private fun apply(manager: NotificationManager, app: Context, on: Boolean, quiet: String?, access: Boolean, f: String): Boolean {
        // Every rule of ours, not just the first: duplicates left by refreshes that overlapped
        // before they were serialized (or restored onto a new phone) must not survive — an
        // orphan left in STATE_TRUE keeps Do Not Disturb on with no class and no switch off.
        // Blank ids are dropped: the map is a platform type, and removing a null/blank id
        // throws or fails forever, arming the retry on every refresh.
        val ours = manager.automaticZenRules.entries
            .filter { it.value?.conditionId == CONDITION && !it.key.isNullOrBlank() }
        // Map before all: every id is attempted even when an earlier removal returns false.
        if (!on) return ours.map { manager.removeAutomaticZenRule(it.key) }.all { it }
        val settings = ComponentName(app, MainActivity::class.java)
        // Keep an enabled rule when duplicates disagree: map order is arbitrary, and
        // keeping the disabled one while removing the enabled one left the feature on
        // with a rule that can never silence. A lone disabled rule is still kept — the
        // student disabled it in Modes, and recreating an enabled one would override
        // that. Remove the rest before touching the keeper, so even a failed update or
        // state change below leaves at most one rule behind.
        val keeper = ours.firstOrNull { it.value?.isEnabled == true } ?: ours.firstOrNull()
        val duplicatesRemoved = ours.filter { it.key != keeper?.key }
            .map { manager.removeAutomaticZenRule(it.key) }.all { it }
        // A rule made before Android 15's typed rules is updated once, in place. A refused
        // update (e.g. user-managed rules) is not a removal failure: the rule still takes the
        // state below and the upgrade is re-attempted on the next refresh, so it must not
        // arm the removal retry.
        // Without access this is a clearing attempt only: never create a rule
        // the student just revoked access for, and skip the typed upgrade —
        // its update throwing would abort before the STATE_FALSE below.
        val rule = when {
            keeper != null -> keeper.key.also {
                if (access) typedUpgrade(manager, it, settings)?.let { typed ->
                    if (!manager.updateAutomaticZenRule(it, typed)) Log.warn("classmode", "typed rule update refused", f)
                }
            }
            access -> manager.addAutomaticZenRule(inClass(settings))
            else -> null
        }
        if (rule == null) {
            if (access) Log.warn("classmode", "rule creation failed", f)
            // Silencing owed now and no rule to do it: retry, or the whole class goes
            // unsilenced until the boundary alarm. With nothing owed, that alarm (or
            // the next refresh) re-attempts creation, so a permanent refusal (rule
            // limit, user-managed) does not wake the receiver every few minutes.
            return duplicatesRemoved && quiet == null
        }
        // A blank class/exam name still means a class is on: silence, with a readable
        // summary instead of an empty one in Modes.
        val summary = quiet?.let { cleanClassText(it, 80) }
            ?: if (quiet != null) "In class" else "No class now"
        manager.setAutomaticZenRuleState(rule, Condition(CONDITION, summary, if (quiet != null) Condition.STATE_TRUE else Condition.STATE_FALSE))
        // The rule can vanish between enumeration/creation and the state set (deleted
        // in Modes meanwhile): the set is then a silent no-op, and reporting settled
        // left the whole class unsilenced until the boundary alarm. While silencing
        // is owed, verify the rule is still there and let the retry recreate it;
        // with nothing owed, the boundary refresh recreates it, as for a refused
        // creation above.
        if (quiet != null && manager.getAutomaticZenRule(rule) == null) {
            Log.warn("classmode", "rule vanished before its state was set", f)
            return false
        }
        return duplicatesRemoved
    }

    /**
     * The typed replacement for a pre-Android-15 rule, or null when it is already typed,
     * has vanished (deleted in Modes between enumeration and here — the old
     * `getAutomaticZenRule(id)?.type != TYPE_SCHEDULE_TIME` read a vanished rule as
     * needing upgrade and updated a dead id), or this build lacks the builder.
     */
    private fun typedUpgrade(manager: NotificationManager, id: String, settings: ComponentName): AutomaticZenRule? =
        if (Build.VERSION.SDK_INT < 35) {
            null
        } else {
            try {
                Api35.upgrade(manager, id, settings)
            } catch (_: LinkageError) {
                // Some Android 15 OEM builds ship without the flagged Modes API builder methods.
                null
            }
        }

    private fun inClass(settings: ComponentName): AutomaticZenRule =
        typedInClass(settings) ?: AutomaticZenRule("In class", null, settings, CONDITION, null, NotificationManager.INTERRUPTION_FILTER_PRIORITY, true)

    private fun typedInClass(settings: ComponentName): AutomaticZenRule? =
        if (Build.VERSION.SDK_INT < 35) {
            null
        } else {
            try {
                Api35.rule(settings)
            } catch (_: LinkageError) {
                // Some Android 15 OEM builds ship without the flagged Modes API builder methods.
                null
            }
        }

    @RequiresApi(35)
    private object Api35 {
        /**
         * Built from the existing rule, not fresh: a fresh builder defaults to enabled
         * with the priority filter and no zen policy, so upgrading silently re-enabled
         * a rule the student had disabled in Modes and reset their filter/policy/name.
         * Only the type, icon and trigger description — which a pre-35 rule cannot
         * carry — are new; the configuration activity is repointed at this app.
         */
        fun upgrade(manager: NotificationManager, id: String, settings: ComponentName): AutomaticZenRule? {
            val existing = manager.getAutomaticZenRule(id) ?: return null
            if (existing.type == AutomaticZenRule.TYPE_SCHEDULE_TIME) return null
            return AutomaticZenRule.Builder(existing)
                .setConfigurationActivity(settings)
                .setType(AutomaticZenRule.TYPE_SCHEDULE_TIME)
                .setIconResId(R.drawable.tile_class)
                .setTriggerDescription("During your classes, and exams from reporting time")
                .build()
        }

        fun rule(settings: ComponentName): AutomaticZenRule = AutomaticZenRule.Builder("In class", CONDITION)
            .setConfigurationActivity(settings)
            .setInterruptionFilter(NotificationManager.INTERRUPTION_FILTER_PRIORITY)
            .setType(AutomaticZenRule.TYPE_SCHEDULE_TIME)
            .setIconResId(R.drawable.tile_class)
            .setTriggerDescription("During your classes, and exams from reporting time")
            .build()
    }
}

/**
 * ERP class/exam text for system surfaces (the Modes summary, the tile subtitle):
 * whitespace and other control characters become one space, bidi marks (LRM/RLM/
 * ALM), overrides/isolates, BOM and lone surrogates are dropped (a `\s+` collapse
 * alone kept them all, so
 * an ERP name could reorder or garble the text Android shows), and the cap never
 * splits a surrogate pair. Null when nothing readable remains.
 */
internal fun cleanClassText(text: String, max: Int): String? {
    // Bounded appends: the cap used to apply only after the whole string was
    // copied (builder + toString + regex), so a garbled page-sized ERP field
    // allocated several times its length on the way to an 80-char title.
    // Nothing past max + 2 chars can survive the cap/trim below, so stop
    // appending there (the scan itself stays, so leading marks/space before
    // real text still clean the same).
    val limit = max + 2
    val out = StringBuilder(limit)
    var i = 0
    while (i < text.length) {
        val ch = text[i]
        when {
            ch.isHighSurrogate() -> {
                if (i + 1 < text.length && text[i + 1].isLowSurrogate()) {
                    if (out.length < limit) out.append(ch).append(text[i + 1])
                    i += 2
                } else {
                    i++
                }
            }
            ch.isLowSurrogate() || ch in '\u202A'..'\u202E' || ch in '\u2066'..'\u2069' ||
                ch == '\u061C' || ch == '\u200E' || ch == '\u200F' || ch == '\uFEFF' -> i++
            ch.isWhitespace() || ch.isISOControl() -> {
                // Collapsed here, not just by the regex below: a run of leading
                // space must not fill the bounded buffer before the real text.
                if (out.isNotEmpty() && out.last() != ' ' && out.length < limit) out.append(' ')
                i++
            }
            else -> {
                if (out.length < limit) out.append(ch)
                i++
            }
        }
    }
    var cleaned = out.toString().replace(Regex("\\s+"), " ").trim()
    if (cleaned.length > max) cleaned = cleaned.take(max).trimEnd()
    if (cleaned.lastOrNull()?.isHighSurrogate() == true) cleaned = cleaned.dropLast(1).trimEnd()
    return cleaned.ifEmpty { null }
}

@Composable
fun ClassModeSetting() {
    if (!ClassMode.supported()) return
    val context = LocalContext.current
    val haptics = rememberHaptics()
    val granted by rememberOnResume(true) { ClassMode.granted(context) }
    LaunchedEffect(Foreground.resumes) { ClassMode.refresh(context, "classmode.settings") }
    val allow = { ClassMode.allow(context) }
    // Pending tap shown at once (CalendarSync's pattern): without it a quick
    // second tap read the pre-toggle saved value, queued the same target on
    // toggleLock, and flipped once instead of back. Cleared when the saved
    // value catches up, or at once on a failed / already-satisfied write
    // (saved then never changes to clear it).
    var pending by remember { mutableStateOf<Boolean?>(null) }
    val saved = Settings.current.classMode
    LaunchedEffect(saved) { if (pending == saved) pending = null }
    val onNow = pending ?: saved
    val set = { on: Boolean ->
        haptics.toggle(on)
        pending = on
        // Await the write before refreshing (or opening DND access, whose resume refreshes):
        // Settings.set is fire-and-forget on a queued writer, so refresh could read the
        // pre-toggle value and nothing would re-run — toggling off left DND stuck on, and
        // toggling on never silenced. On AppScope, not the screen scope, so leaving Settings
        // can't cancel a queued write the old fire-and-forget set would have landed.
        // Serialized on toggleLock (shared with the tile), so queued taps apply
        // in tap order and DND access is not opened twice for one toggle.
        AppScope.launch {
            ClassMode.toggleLock.withLock {
                // Flow value, not Settings.current: on the main thread that reads the
                // Compose view, which can lag the write that just landed.
                if (AppStore.flow.value.settings.classMode == on) {
                    if (pending == on) pending = null
                    return@withLock
                }
                if (!Settings.apply(SettingChange.ClassMode(on))) {
                    // The setting still holds the old value and the switch shows it: don't
                    // refresh or open DND access as if the toggle landed.
                    if (pending == on) pending = null
                    Log.warn("classmode", "toggle write failed: setting unchanged")
                    return@withLock
                }
                if (pending == on && Settings.current.classMode == on) pending = null
                AppScope.logAction("settings.class_mode", "ui.settings", "class mode ${if (on) "on" else "off"}")
                // Re-check the grant now, off the main thread, instead of the value
                // captured at composition: rememberOnResume starts at true, so a tap
                // before its first check (or after access changed without a resume)
                // refreshed into a no-op and never opened DND access. A failed check
                // (null) opens access, which is where the student can settle it.
                val hasAccess = offMain("classmode", "grant check") { ClassMode.granted(context) }
                if (on && hasAccess != true) allow() else ClassMode.refresh(context, "classmode.settings")
            }
        }
    }
    ListGroup("In class", footer = "Uses your saved timetable and exam schedule. Android may switch it on or off a few minutes late.") {
        GroupItem(
            "Silence during classes and exams",
            "settings.class_mode",
            Lucide.BellOff,
            "Do Not Disturb is on during each class, and for an exam from reporting time until it ends",
            onClick = { set(!onNow) },
            trailing = { ItemSwitch(onNow, { set(it) }) },
            on = onNow,
        )
        if (onNow && !granted) GroupItem(
            "Allow Do Not Disturb access",
            "settings.class_mode.allow",
            Lucide.ExternalLink.autoMirrored(),
            "Allow MITAOE Mate so it can silence your phone during classes",
            onClick = allow,
            tone = AppTheme.tones.warning,
        )
    }
}
