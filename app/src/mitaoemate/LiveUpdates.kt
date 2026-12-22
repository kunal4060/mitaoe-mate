package mitaoemate

import android.Manifest
import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.text.SpannableString
import android.text.Spanned
import android.text.format.DateFormat
import androidx.annotation.RequiresApi
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import mitaoemate.core.ClassAdvice
import mitaoemate.core.ClassKind
import mitaoemate.core.ClassSlot
import mitaoemate.core.Core
import mitaoemate.core.ExamNow
import mitaoemate.core.LiveClass
import mitaoemate.core.LiveUpdateKind
import mitaoemate.core.Now
import mitaoemate.core.NowPaper
import mitaoemate.core.ScheduledPaper
import mitaoemate.data.AppCore
import mitaoemate.data.AppStore
import mitaoemate.data.offMain
import mitaoemate.data.AppScope
import mitaoemate.data.Settings
import mitaoemate.data.clockMs
import mitaoemate.observability.Log
import mitaoemate.observability.flow
import mitaoemate.ui.clock

/**
 * Settings → Live updates (Android 16+, off by default): promoted ongoing notifications in
 * `ProgressStyle` on their own channel. The class on now (or next) from the cached timetable, with
 * its room and a bar until it ends, then the next one, gone after the day's last class. The
 * class one carries the course's attendance advice, in Android 17's caution or danger colour
 * when it is close to 75%. On an exam day, an exam paper from an hour before its start until
 * its end, in place of the class one. Classes and exams each have their own switch
 * (`Settings.liveUpdatesOff`); Rust leaves a kind that is off out of `Now`, so a redraw
 * cancels it. What shows and when to redraw are Rust's (`now.rs`); an
 * inexact alarm ([LiveUpdateReceiver]) redraws them. A failed timetable read keeps the
 * current notification and retries in a few minutes instead of leaving it stale with no
 * alarm left to redraw it. Flows `live.*`.
 */
object LiveUpdates {
    private const val CHANNEL = "live"
    private const val CLASS_ID = 300
    private const val EXAM_ID = 301
    private const val EXTRA_REQUEST_PROMOTED_ONGOING = "android.requestPromotedOngoing"
    private const val RETRY_MS = 5 * 60_000L
    // The retry alarm's own PendingIntent identity, distinct from the schedule alarm's
    // (request 0, no action) in both request code and action: PendingIntent identity is
    // request code + Intent.filterEquals, so either alone would separate them.
    private const val RETRY_REQUEST = 1
    private const val RETRY_ACTION = "mitaoemate.action.LIVE_UPDATE_RETRY"

    /**
     * One refresh at a time: opening or leaving the app, the alarm and the settings switch
     * can all launch one together, and two overlapping refreshes could apply out of order —
     * an older snapshot re-posting a notification a newer one cancelled (feature just
     * switched off), or re-arming the schedule alarm to a wake the newer one superseded.
     */
    private val lock = Mutex()

    fun supported(): Boolean = Build.VERSION.SDK_INT >= 36

    fun promotable(context: Context): Boolean =
        Build.VERSION.SDK_INT >= 36 && context.getSystemService(NotificationManager::class.java)?.canPostPromotedNotifications() == true

    private fun allowed(context: Context) = supported() && AppStore.flow.value.settings.liveUpdates &&
        context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED

    suspend fun refresh(context: Context, flowName: String) {
        if (!supported()) return
        // NonCancellable, as in ClassMode.refresh: a caller whose scope leaves
        // mid-refresh (queued on the lock, reading the timetable, posting) must not
        // release the lock with neither the notification applied nor a retry alarm
        // armed. Safe because the setting is re-read at apply time and the work is
        // bounded local reads.
        withContext(NonCancellable) { refreshNow(context, flowName) }
    }

    private suspend fun refreshNow(context: Context, flowName: String) {
        val app = context.applicationContext
        flow(flowName) { f ->
            lock.withLock {
                // Inside the lock, as in ClassMode.refresh: arming the retry below
                // outside it raced sign-out's cancel() — a load failure landing after
                // cancel cleared both alarms re-armed the retry for the departed
                // student, so cancel was not the final state it promises.
                // Self-load rather than read AppStore directly, as CalendarSync does: a cold start
                // (onStart/onStop) can race boot's settings load, and the pre-load default
                // liveUpdates=false would cancel a live notification with nothing left to re-post
                // it. A load failure is "unknown", not off: leave the notification as it is
                // rather than cancelling on a guess, and arm the retry — the alarm that woke
                // us is already consumed, so returning bare left the update stale with no
                // wake left to redraw it (ClassMode's settings-failure path retries the same
                // way). Throwable, not attempt's Exception: the load gate poisons with
                // whatever the initializer threw, and a native-load failure is an Error.
                val loaded = try {
                    Settings.ensureLoaded(app)
                    true
                } catch (e: CancellationException) {
                    throw e
                } catch (_: Throwable) {
                    false
                }
                if (!loaded) {
                    val retry = offMain("live", "retry alarm", f) { retryAlarm(app) }
                    Log.warn("live", if (retry == null) "settings unavailable and retry alarm could not be armed" else "settings unavailable: keeping live update as it is, retrying", f)
                    return@withLock
                }
                val at = clockMs()
                // The In class half of Rust's wake, as of this read: the schedule
                // alarm is shared with ClassMode.refresh, so that switch flipping
                // while this refresh reads/arms makes the wake it arms stale for
                // Do Not Disturb too (checked after the posting below).
                val classModeBefore = AppStore.flow.value.settings.classMode
                val now = cached(f, "now") { c -> c.now(f, at) }
                // Read in the lock, after the slow timetable read, never at launch: the
                // switch may have been flipped while this refresh queued behind another or
                // read, and the toggle's own refresh may never run (its screen left), so
                // this one must act on the current setting, not a launch-time snapshot.
                if (!allowed(app)) {
                    offMain("live", "class", f) {
                        val manager = app.getSystemService(NotificationManager::class.java)
                        if (manager != null) {
                            // Isolated, and the ids as well as the channel scan: a scan
                            // failure (or a notification an older build posted on another
                            // channel) must not leave the class/exam update up after the
                            // feature was switched off or permission was revoked.
                            isolated(f, "cancel scan") {
                                manager.activeNotifications.forEach { if (it.notification.channelId == CHANNEL) manager.cancel(it.id) }
                            }
                            isolated(f, "cancel class") { manager.cancel(CLASS_ID) }
                            isolated(f, "cancel exam") { manager.cancel(EXAM_ID) }
                        }
                    }
                    return@withLock
                }
                if (now == null) {
                    // Fail safe: a failed core/cache read is "unknown", not "no class".
                    // Leave the notification as it is and re-arm a retry, since the alarm
                    // that woke us is already consumed and no schedule alarm is armed —
                    // without it the live update stays stale or gone for the rest of the day.
                    val retry = offMain("live", "retry alarm", f) { retryAlarm(app) }
                    Log.warn("live", if (retry == null) "timetable unavailable and retry alarm could not be armed" else "timetable unavailable: keeping live update as it is, retrying", f)
                    return@withLock
                }
                // Progress/timeout are drawn as of posting, not as of the timetable
                // read: a slow core/cache read would otherwise post a bar already
                // minutes stale. The alarm keeps `at`, the read the wake was
                // computed from.
                val postAt = clockMs()
                val done = offMain("live", "class", f) {
                    val manager = app.getSystemService(NotificationManager::class.java) ?: return@offMain false
                    val exam = now.examNow
                    val live = now.liveClass
                    // Each step isolated: a posting throw (OEM ProgressStyle /
                    // semantic-style quirks) must not skip arming the schedule
                    // alarm, and an alarm throw must not skip posting. Any failure
                    // still reports false so the retry below is armed.
                    var ok = isolated(f, "channel") { channel(manager) }
                    if (!isolated(f, "alarm") { alarm(app, now, at) }) ok = false
                    if (!isolated(f, "exam") { if (exam != null) postExam(app, manager, exam, postAt) else manager.cancel(EXAM_ID) }) ok = false
                    if (!isolated(f, "class") { if (exam == null && live != null) post(app, manager, live, postAt) else manager.cancel(CLASS_ID) }) ok = false
                    Log.info("live", "class", f, mapOf("showing" to if (exam != null) "exam" else live?.let { if (it.onNow) "now" else "next" } ?: "none"))
                    ok
                }
                // In class flipped during the read/posting: the shared schedule
                // alarm above was armed (or cancelled, on a null wake) from a
                // snapshot that excludes/includes the quiet flip wrongly, possibly
                // overwriting the boundary alarm ClassMode's own refresh had just
                // armed — Do Not Disturb then stayed on past the class end (or
                // never silenced) with nothing left to flip it. The retry's
                // receiver refreshes both features from current settings.
                val classModeFlipped = AppStore.flow.value.settings.classMode != classModeBefore
                if (done != true || classModeFlipped) {
                    // Posting or arming the schedule alarm threw (offMain logged it), or
                    // the shared alarm went stale as above: retry rather than leave the
                    // notification stale with no alarm to redraw it.
                    val retry = offMain("live", "retry alarm", f) { retryAlarm(app) }
                    Log.warn("live", if (retry == null) "live update failed and retry alarm could not be armed" else "live update failed or In class flipped: retrying", f)
                }
            }
        }
    }

    /**
     * Sign-out / account switch: the last student's notification and both alarms go,
     * unconditionally. Not [refresh]: that re-reads the settings and cache, which at
     * cleanup time may still hold the student who just left and would repost them.
     * The retry alarm goes too — if [ClassMode] still owes a DND-rule removal it
     * re-arms its own retry after this, and that receiver refresh then reads the
     * reset (off) settings and posts nothing. Under the same [lock] as [refresh]:
     * an in-flight refresh that re-read `allowed()` as true just before the reset
     * would otherwise post and re-arm both alarms after this cleared them,
     * resurrecting the departed student's update with no later cleanup. Holding
     * the lock makes that refresh finish first and this the final state; a
     * refresh queued behind this re-reads the reset settings and posts nothing.
     */
    suspend fun cancel(context: Context) {
        // NonCancellable for the same reason as [refresh]: sign-out cleanup must
        // reach its final state, not stop half-way because a caller left.
        withContext(NonCancellable) {
            flow("live.cancel") { f ->
                lock.withLock {
                    offMain("live", "cancel", f) {
                        val app = context.applicationContext
                        // Each step isolated: one throw must not skip the rest —
                        // in particular a notification-scan failure must not leave
                        // both alarms armed for the departed student.
                        var ok = true
                        val manager = app.getSystemService(NotificationManager::class.java)
                        if (manager == null) {
                            ok = false
                        } else {
                            // No supported() guard on the scan: activeNotifications is
                            // API 23, and a notification an older build posted on this
                            // channel under another id is still the departed student's
                            // on a phone below Android 16.
                            if (!isolated(f, "cancel scan") {
                                    manager.activeNotifications.forEach { if (it.notification.channelId == CHANNEL) manager.cancel(it.id) }
                                }
                            ) ok = false
                            if (!isolated(f, "cancel class") { manager.cancel(CLASS_ID) }) ok = false
                            if (!isolated(f, "cancel exam") { manager.cancel(EXAM_ID) }) ok = false
                        }
                        val alarms = app.getSystemService(AlarmManager::class.java)
                        if (alarms == null) {
                            ok = false
                        } else {
                            if (!isolated(f, "cancel alarm") { alarms.cancel(pending(app)) }) ok = false
                            if (!isolated(f, "cancel retry alarm") { alarms.cancel(retryPending(app)) }) ok = false
                        }
                        if (ok) Log.info("live", "cancelled", f) else Log.warn("live", "cancel incomplete", f)
                    }
                }
            }
        }
    }

    // Bounded, as ClassMode's identical read is: AppCore.await() has no timeout of
    // its own, and a boot that hangs (rather than fails) held [lock] forever —
    // every later refresh queued behind it and sign-out's [cancel] never reached
    // the departed student's notification or alarms. Throwable, not attempt's
    // Exception: a terminal boot failure completes await() with whatever boot
    // threw, and a native-load failure is an Error that escaped refresh with no
    // retry armed. A timeout/failure reads as the caller's "unknown" (null).
    private suspend fun <T> cached(f: String, what: String, read: (Core) -> T): T? = try {
        withContext(Dispatchers.IO) { withTimeoutOrNull(15_000) { read(AppCore.await()) } }
            .also { if (it == null) Log.warn("live", "$what unavailable: timed out", f) }
    } catch (e: CancellationException) {
        throw e
    } catch (e: Throwable) {
        Log.warn("live", "$what unavailable: ${e::class.simpleName}", f)
        null
    }

    fun preview(context: Context) {
        val app = context.applicationContext
        // Under the same [lock] as refresh/cancel, with allowed() re-read inside
        // it: posting outside the lock let a preview that started before a
        // toggle-off/sign-out land after that cleanup cancelled the ids,
        // resurrecting a fake ongoing update (up to its 2 h exam timeout) with
        // the feature off and no alarm left to clear it.
        AppScope.launch {
            lock.withLock {
                if (!allowed(app)) return@withLock
                val manager = app.getSystemService(NotificationManager::class.java) ?: return@withLock
                // isolated, not attempt: an OEM LinkageError from a flagged
                // platform method must not skip the other kind's preview (or
                // escape into AppScope's handler) — attempt catches Exception only.
                isolated("live.preview", "channel") { channel(manager) }
                val at = System.currentTimeMillis()
                val min = 60_000L
                // The kinds that are on; all of them when every one is off, so the preview still shows something.
                // Outings excluded as in the settings cards: it has no preview drawing, so a
                // legacy store with only outings on previewed nothing at all.
                val settings = AppStore.flow.value.settings
                val drawable = LiveUpdateKind.entries.filter { it != LiveUpdateKind.OUTINGS }
                val kinds = drawable.filter { settings.liveUpdateEnabled(it) }.ifEmpty { drawable }
                fun slot(start: Int, name: String, block: String, room: String, code: String) = ClassSlot(0, start, start + 50, "", name, ClassKind.THEORY, room, block, code, "", null)
                // Isolated: one kind's posting throw must not hide the other's preview.
                // A kind not previewed is cancelled, not left: previewing both, then
                // switching one off and previewing again left that kind's fake update
                // up (the exam one for up to its 2 h timeout) with the feature off.
                if (LiveUpdateKind.TIMETABLE in kinds) isolated("live.preview", "class") { post(app, manager, LiveClass(slot(600, "Data Structures", "AB1", "204", "A1"), true, slot(660, "Operating Systems", "CB", "312", "B1"), at - 25 * min, at + 25 * min, ClassAdvice("Attend 3", true)), at) }
                else isolated("live.preview", "class cancel") { manager.cancel(CLASS_ID) }
                val paper = ScheduledPaper("B1.theory", "B1", "Operating Systems", ClassKind.THEORY, "ETH", "B1", null, 600, 690, 585, "FN", "AB1-204", "R6 · C6", "36")
                if (LiveUpdateKind.EXAMS in kinds) isolated("live.preview", "exam") { postExam(app, manager, ExamNow(NowPaper("CAT-II", paper, 0, 690, at + 20 * min, at + 110 * min), at - 40 * min), at) }
                else isolated("live.preview", "exam cancel") { manager.cancel(EXAM_ID) }
            }
        }
    }

    private fun channel(manager: NotificationManager) {
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL, "Live updates", NotificationManager.IMPORTANCE_DEFAULT).apply {
                description = "Current and upcoming classes and exams"
                setSound(null, null)
                enableVibration(false)
            },
        )
    }

    private fun post(context: Context, manager: NotificationManager, c: LiveClass, at: Long) {
        if (Build.VERSION.SDK_INT < 36) return
        val h24 = DateFormat.is24HourFormat(context)
        val slot = c.slot
        // ERP text is untrusted display data (as ClassTile/Modes treat it):
        // cleanClassText strips control/bidi marks and caps length, so a garbled
        // or huge course/room string cannot reorder the promoted text or blow
        // the notification Binder transaction into a 5-minute retry loop.
        val advice = c.advice?.text?.let { cleanClassText(it, 80) }
        val name = cleanClassText(slot.name, 80) ?: "Class"
        val semantic = if (advice == null || Build.VERSION.SDK_INT < 37) null else if (c.advice!!.danger) Notification.SEMANTIC_STYLE_DANGER else Notification.SEMANTIC_STYLE_CAUTION
        val text = SpannableString(listOfNotNull(
            advice,
            place(slot),
            cleanClassText(slot.slot, 40),
            timeRange(slot.start, slot.end, h24),
            c.then?.let { next ->
                time(next.start, h24)?.let { startText ->
                    "then ${cleanClassText(next.name, 80) ?: "Class"} at $startText" + (place(next)?.let { p -> " in $p" } ?: "")
                }
            },
        ).joinToString(" · "))
        val length = spanMinutes(c.fromMs, c.toMs)
        val bar = Notification.ProgressStyle.Segment(length)
        if (semantic != null && Build.VERSION.SDK_INT >= 37) {
            try {
                text.setSpan(Notification.createSemanticStyleAnnotation(semantic), 0, advice!!.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                bar.setSemanticStyle(semantic)
            } catch (_: LinkageError) {
                // Keep posting on OEM builds that omit Android 17 semantic notification styling.
            }
        }
        val style = Notification.ProgressStyle()
            .setProgressSegments(listOf(bar))
            .setProgress(progressMinutes(c.fromMs, at, length))
            .setStyledByProgress(true)
        val n = Notification.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(if (c.onNow) name else "Next: $name")
            .setContentText(text)
            .setSubText(if (c.onNow) "In class now" else "Next class")
            .setStyle(style)
            .setShortCriticalText(place(slot) ?: time(slot.start, h24) ?: name)
            .setWhen(whenMs(c.toMs, at))
            .setShowWhen(true)
            .setUsesChronometer(true)
            .setChronometerCountDown(true)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .requestPromoted()
            .setCategory(Notification.CATEGORY_EVENT)
            // Gone on its own if the next alarm is late. Floored: a stale read
            // (slow cache, late alarm) must not post with a non-positive timeout.
            .setTimeoutAfter(timeoutMs(c.toMs, at))
            .setContentIntent(open(context, "timetable", CLASS_ID))
            .build()
        manager.notify(CLASS_ID, n)
    }

    private fun postExam(context: Context, manager: NotificationManager, e: ExamNow, at: Long) {
        if (Build.VERSION.SDK_INT < 36) return
        val p = e.paper
        // A paper without its times cannot be drawn; cancel rather than return
        // bare, which left the previous exam update up (reported as posted, so
        // no retry) until its timeout.
        val startMs = p.startMs
        val endMs = p.endMs
        val start = p.paper.start
        if (startMs == null || endMs == null || start == null) {
            manager.cancel(EXAM_ID)
            return
        }
        val h24 = DateFormat.is24HourFormat(context)
        val started = at >= startMs
        // ERP text cleaned/capped as in post().
        val exam = cleanClassText(p.exam, 40) ?: "Exam"
        val venue = p.paper.venue?.let { cleanClassText(it, 40) }
        val title = SpannableString("$exam: ${cleanClassText(p.paper.name, 80) ?: "Paper"}")
        val lead = spanMinutes(e.fromMs, startMs)
        val length = spanMinutes(startMs, endMs)
        val wait = Notification.ProgressStyle.Segment(lead)
        val sitting = Notification.ProgressStyle.Segment(length)
        val points = listOf(Notification.ProgressStyle.Point(lead), Notification.ProgressStyle.Point(lead + length))
        if (Build.VERSION.SDK_INT >= 37) {
            try {
                title.setSpan(Notification.createSemanticStyleAnnotation(Notification.SEMANTIC_STYLE_INFO), 0, exam.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                sitting.setSemanticStyle(Notification.SEMANTIC_STYLE_INFO)
                points.forEach { it.setSemanticStyle(Notification.SEMANTIC_STYLE_INFO) }
            } catch (_: LinkageError) {
                // Keep posting on OEM builds that omit Android 17 semantic notification styling.
            }
        }
        val style = Notification.ProgressStyle()
            .setProgressSegments(listOf(wait, sitting))
            .setProgressPoints(points)
            .setProgress(progressMinutes(e.fromMs, at, lead + length))
            .setStyledByProgress(true)
        val endMinute = p.end
        val text = listOfNotNull(
            venue,
            p.paper.seat?.let { seat -> cleanClassText(seat, 40)?.let { "Seat $it" } },
            // No end minute from ERP: the start alone, never a fabricated
            // "10:00 – 10:00" range claiming the paper ends when it starts.
            if (endMinute != null) timeRange(start, endMinute, h24) else time(start, h24),
            p.paper.reporting?.takeIf { !started }?.let { reporting -> time(reporting, h24)?.let { "report by $it" } },
        ).joinToString(" · ")
        val n = Notification.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(title)
            .setContentText(text)
            .setSubText(if (started) "Exam in progress" else "Exam soon")
            .setStyle(style)
            .setShortCriticalText(venue ?: time(start, h24) ?: exam)
            .setWhen(whenMs(if (started) endMs else startMs, at))
            .setShowWhen(true)
            .setUsesChronometer(true)
            .setChronometerCountDown(true)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .requestPromoted()
            .setCategory(Notification.CATEGORY_EVENT)
            .setTimeoutAfter(timeoutMs(endMs, at))
            .setContentIntent(open(context, "exams", EXAM_ID))
            .build()
        manager.notify(EXAM_ID, n)
    }

    private fun place(slot: ClassSlot): String? =
        listOfNotNull(cleanClassText(slot.block, 40), cleanClassText(slot.room, 40)).joinToString(" ").ifEmpty { null }

    // ERP minutes are untrusted display data, as in ClassTile: clock() wraps
    // out-of-day values modulo 24 h, so a corrupt 25:70 would render as a
    // plausible but false 01:10. Drop the time instead (1440 is midnight).
    private fun time(minutes: Int, h24: Boolean): String? =
        if (minutes in 0..1440) clock(minutes % 1440, h24) else null

    private fun timeRange(start: Int, end: Int, h24: Boolean): String? {
        val from = time(start, h24) ?: return null
        val to = time(end, h24) ?: return null
        return "$from – $to"
    }

    // SINGLE_TOP with CLEAR_TOP: deliver to the running MainActivity via onNewIntent,
    // preserving its nav stack. CLEAR_TOP alone finishes and recreates a
    // standard-launchMode activity; the manifest's singleTask covers external senders,
    // and this flag keeps the intent correct on its own.
    private fun open(context: Context, feature: String, request: Int) = PendingIntent.getActivity(
        context, request,
        Intent(context, MainActivity::class.java).putExtra(MainActivity.OPEN, feature).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

    fun alarm(context: Context, now: Now, at: Long) {
        val wake = now.wakeAtMs
        if (wake == null) {
            // Schedule alarm only: a pending [retryAlarm] must survive this cancel.
            context.getSystemService(AlarmManager::class.java).cancel(pending(context))
        } else {
            arm(context, wall(wake, at), pending(context))
        }
    }

    /**
     * Re-arm [LiveUpdateReceiver] a few minutes out after a failed timetable read, so a transient
     * core/cache failure retries instead of leaving the last state (e.g. class-mode DND) frozen
     * with no alarm left to flip it. Its own [PendingIntent], separate from [alarm]'s: the retry
     * is armed under [ClassMode]'s lock, but [refresh] arms/cancels the schedule alarm outside
     * that lock, so a shared PendingIntent let a concurrent live refresh replace the retry with
     * a far-off schedule flip — or cancel it outright when there is no next wake — orphaning a
     * DND rule whose removal was owed a retry. Now the two alarms coexist and both fire the same
     * receiver (which refreshes live updates and class mode alike); re-arming the retry replaces
     * only the previous retry. The retry is one-shot and never cancelled: if the state settles
     * before it fires, that one extra refresh just re-reads and re-arms the schedule.
     */
    fun retryAlarm(context: Context) = arm(context, System.currentTimeMillis() + RETRY_MS, retryPending(context))

    private fun pending(context: Context): PendingIntent =
        PendingIntent.getBroadcast(context, 0, Intent(context, LiveUpdateReceiver::class.java), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)

    private fun retryPending(context: Context): PendingIntent =
        PendingIntent.getBroadcast(context, RETRY_REQUEST, Intent(context, LiveUpdateReceiver::class.java).setAction(RETRY_ACTION), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)

    private fun arm(context: Context, triggerAt: Long, pending: PendingIntent) {
        // Floored a minute out: a wake already in the past (Rust's later-class wake
        // crosses midnight — tomorrow's first class before 00:30 wakes 30 minutes
        // before it, i.e. yesterday evening — or a slow read overran the boundary)
        // fires at once, and that refresh recomputes the same past wake and re-arms
        // it, an immediate-alarm loop until the boundary finally passes. A minute
        // late is within the inexact alarm's normal lateness and bounds the loop
        // to one wake a minute.
        val trigger = triggerAt.coerceAtLeast(System.currentTimeMillis() + 60_000L)
        val alarms = context.getSystemService(AlarmManager::class.java)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && alarms.canScheduleExactAlarms()) {
            try {
                alarms.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, trigger, pending)
                return
            } catch (_: SecurityException) {
                // Exact-alarm access revoked between the check and the set (or an
                // OEM refusing it): fall through to the inexact alarm instead of
                // leaving no alarm armed at all.
            }
        }
        alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, trigger, pending)
    }

    /** The wall clock at [ms] of the timetable's clock read at [at] (they differ by the debug clock shift). */
    private fun wall(ms: Long, at: Long): Long = System.currentTimeMillis() + (ms - at)

    // Span/timeout maths clamped in Long before narrowing: a corrupt cache's
    // slot/paper minutes are i32s, so from/to can be billions of minutes
    // apart — the old ((to - from) / 60_000).toInt() wrapped that to a
    // negative or absurd segment, and the timeout/chronometer target ran
    // millennia out (where the system's own addition can wrap and expire
    // the update at once or never). A class, a next-class gap and an exam
    // sitting all fit inside a day, so a day (plus the 10-minute grace for
    // the timeout) bounds every honest span without changing its drawing.
    private const val MAX_SPAN_MIN = 24 * 60
    private const val MAX_TIMEOUT_MS = 25 * 60 * 60_000L

    private fun spanMinutes(fromMs: Long, toMs: Long): Int =
        ((toMs - fromMs) / 60_000).coerceIn(1L, MAX_SPAN_MIN.toLong()).toInt()

    private fun progressMinutes(fromMs: Long, at: Long, span: Int): Int =
        ((at - fromMs) / 60_000).coerceIn(0L, span.toLong()).toInt()

    private fun timeoutMs(toMs: Long, at: Long): Long =
        (toMs - at + 10 * 60_000L).coerceIn(60_000L, MAX_TIMEOUT_MS)

    /** [wall] with the countdown target clamped to the same bound as [timeoutMs]. */
    private fun whenMs(toMs: Long, at: Long): Long =
        System.currentTimeMillis() + (toMs - at).coerceIn(0L, MAX_TIMEOUT_MS)

    /**
     * Requests promoted ongoing display: `setRequestPromotedOngoing` was added in Android 16.1
     * (`BAKLAVA_1`), while Android 16.0 reads `android.requestPromotedOngoing` from extras.
     */
    private fun Notification.Builder.requestPromoted(): Notification.Builder {
        if (Build.VERSION.SDK_INT >= 36 && Build.VERSION.SDK_INT_FULL >= Build.VERSION_CODES_FULL.BAKLAVA_1) {
            try {
                return Api361.requestPromoted(this)
            } catch (_: LinkageError) {
                // Fall back to the extra on OEM builds missing the 36.1 method.
            }
        }
        return addExtras(Bundle(1).apply { putBoolean(EXTRA_REQUEST_PROMOTED_ONGOING, true) })
    }

    @RequiresApi(36)
    private object Api361 {
        fun requestPromoted(builder: Notification.Builder): Notification.Builder =
            builder.setRequestPromotedOngoing(true)
    }
}

/**
 * Runs one apply step, reporting whether it landed instead of throwing: an
 * [Exception] or a [LinkageError] (OEM builds omitting flagged platform methods,
 * as [offMain] treats them) is logged and contained so the steps after it still
 * run. Cancellation still cancels.
 */
private inline fun isolated(f: String, what: String, block: () -> Unit): Boolean = try {
    block()
    true
} catch (e: CancellationException) {
    throw e
} catch (e: Exception) {
    Log.warn("live", "$what failed: ${e::class.simpleName}", f)
    false
} catch (e: LinkageError) {
    Log.warn("live", "$what unavailable: ${e::class.simpleName}", f)
    false
}

/**
 * [isolated] for a suspending step, without a flow to log under. Throwable, not
 * [isolated]'s Exception + LinkageError: this is the receiver's last line, and an
 * Error escaping an async step (offMain rethrows non-platform Errors) made its
 * await() throw, skipping the widgets await and the retry decision below — the
 * waking alarm already consumed, nothing left to redraw. Reporting false arms
 * that retry instead. Cancellation still cancels.
 */
private suspend fun isolatedStep(what: String, block: suspend () -> Unit): Boolean = try {
    block()
    true
} catch (e: CancellationException) {
    throw e
} catch (e: Throwable) {
    Log.warn("live", "$what failed: ${e::class.simpleName}")
    false
}

/** The class update's alarm and [ClassMode]'s, and after a reboot or an update (alarms don't survive them). */
class LiveUpdateReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val pending = goAsync()
        val app = context.applicationContext
        AppScope.launch {
            try {
                // Wrapped, as in refresh: a settings-load failure is "unknown", and
                // must not skip starting the core or the refresh below, which
                // self-loads and fails safe on its own. Throwable, not attempt's
                // Exception: the load gate poisons with the initializer's Error,
                // which escaped here and skipped every refresh below with the
                // waking alarm already consumed and no retry armed.
                try {
                    Settings.ensureLoaded(app)
                } catch (e: CancellationException) {
                    throw e
                } catch (_: Throwable) {
                }
                // Each step isolated: a throw in one refresh must not skip the
                // others — the alarm that woke us is already consumed, so a
                // skipped ClassMode/widgets refresh would leave DND and the
                // widgets frozen with nothing left to flip them. In parallel,
                // as MainActivity.onStop already runs them: each refresh's
                // bounded waits (settings gate, core await, widget updates)
                // are 15–30 s, and in sequence a hung boot stacked them past
                // the window goAsync is held to, so the process could be
                // killed before the retry decision below was ever reached.
                // Their locks are separate and the schedule/retry alarms are
                // separate PendingIntents for exactly this overlap.
                isolatedStep("core start") { AppCore.start(app) }
                val liveRefresh = async { isolatedStep("live refresh") { LiveUpdates.refresh(app, "live.alarm") } }
                val classModeRefresh = async { isolatedStep("class mode refresh") { ClassMode.refresh(app, "classmode.alarm") } }
                val widgetsRefresh = async { isolatedStep("widgets refresh") { Widgets.refresh(app) } }
                val live = liveRefresh.await()
                val classMode = classModeRefresh.await()
                widgetsRefresh.await()
                if (!live || !classMode) {
                    // Neither refresh reached its apply/retry decision: re-arm so
                    // the state is redrawn instead of staying stale indefinitely.
                    isolatedStep("retry alarm") { LiveUpdates.retryAlarm(app) }
                }
            } finally {
                pending.finish()
            }
        }
    }
}
