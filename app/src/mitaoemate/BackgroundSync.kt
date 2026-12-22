package mitaoemate

import android.Manifest
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import androidx.work.CoroutineWorker
import androidx.work.ExistingWorkPolicy
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import java.io.File
import java.util.concurrent.atomic.AtomicBoolean
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import mitaoemate.data.offMain
import kotlinx.coroutines.launch
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import mitaoemate.core.Change
import mitaoemate.core.ChangeKind
import mitaoemate.core.ChangesAction
import mitaoemate.core.DevAction
import mitaoemate.core.SettingChange
import mitaoemate.data.AppCore
import mitaoemate.data.AppScope
import mitaoemate.data.AppStore
import mitaoemate.data.Settings
import mitaoemate.data.coreFlow
import mitaoemate.observability.Log
import mitaoemate.observability.flow

/**
 * `attempt` for the WorkManager/native paths below: their failures can be an
 * Error (SQLite/native load, a poisoned settings gate), which attempt's
 * Exception-only catch let escape into callers this file promises containment
 * to (the main-thread developer screen, the debug receiver, a Rust cleanup
 * callback, SyncWorker). Cancellation still cancels.
 */
private inline fun <T> contained(block: () -> T): Result<T> = try {
    Result.success(block())
} catch (e: CancellationException) {
    throw e
} catch (e: Throwable) {
    Result.failure(e)
}

/**
 * Settings → Background sync is not offered: ERP sign-in needs a captcha only the student can
 * solve, so nothing here fetches or signs in unattended. [SyncWorker] therefore skips
 * unconditionally — a legacy periodic job waking a fresh WorkManager process (where
 * [apply] has never run) must not sync just because a stored `background_sync=true`
 * survived migration — and [apply] cancels any schedule an older build left and clears
 * that stored flag. Manual refresh (pull, or More → Fetch all) is how data updates.
 * Log src `sync`.
 */
object BackgroundSync {
    private const val WORK = "erp_sync"

    /** The periodic schedule's name in builds copied from Vitap Mate; cancelled, never run. */
    private const val LEGACY_WORK = "vtop_sync"
    /** Before channels were per kind; deleted when notifying. */
    private const val OLD_CHANNEL = "changes"
    private val debugRegistered = AtomicBoolean(false)

    // Both homes WorkManager has used: current builds keep the db in
    // no_backup, older ones in databases/ (WorkDatabasePathHelper migrates it
    // on WorkManager init). Checking only no_backup meant a legacy db was
    // never seen, so apply() never initialized WorkManager to migrate/cancel
    // its schedule and nextRunAt() reported no wake while one was queued.
    private fun hasWorkDb(context: Context): Boolean =
        File(context.noBackupFilesDir, "androidx.work.workdb").exists() ||
            context.getDatabasePath("androidx.work.workdb").exists()

    /**
     * Cancels any periodic schedule an older build left and clears a legacy stored
     * `background_sync=true`, so the persisted state matches the forced-off UI;
     * MITAOE Mate never checks unattended. Safe before settings load (the boot
     * default is off, so nothing is written) and from [SyncWorker] itself.
     */
    fun apply(context: Context) {
        // Contained, each step on its own: callers include a Rust cleanup
        // callback and SyncWorker itself, neither of which may take a throw
        // here as a crash or a worker retry — and a failed flag-clear must not
        // skip cancelling the schedule (or the reverse). The flag-clear sat
        // outside the containment before, so its throw escaped exactly there.
        contained {
            if (AppStore.flow.value.settings.backgroundSync) {
                Settings.set(SettingChange.BackgroundSync(false))
            }
        }.onFailure { Log.warn("sync", "clearing legacy background-sync flag failed: ${it::class.simpleName}") }
        // Avoid waking WorkManager + Room + SQLite on cold starts when it was never enabled.
        contained {
            if (hasWorkDb(context)) WorkManager.getInstance(context).apply {
                cancelUniqueWork(WORK)
                cancelUniqueWork(LEGACY_WORK)
                // A queued one-time run an older build left is still a wake
                // (nextRunAt reports it as one); cancelling only the periodic
                // names left it to fire SyncWorker once more.
                cancelUniqueWork("${WORK}_now")
            }
        }.onFailure { Log.warn("sync", "cancelling legacy schedule failed: ${it::class.simpleName}") }
    }

    suspend fun nextRunAt(context: Context): Long? = withContext(Dispatchers.IO) {
        // A stored legacy flag alone is no job: querying WorkManager here would
        // create its database (the wake apply() avoids) on a device that never
        // had a schedule. A real queued job implies the database exists.
        if (!hasWorkDb(context)) return@withContext null
        // Every name a job can still be queued under, not just WORK: a legacy
        // periodic job (or a queued manual run) is still a wake the student
        // would otherwise be told is not coming. Contained like apply(): a
        // WorkManager failure reads as "no next run", never a throw to the UI.
        // Bounded too: the Flow's first emission is a Room query, and a hung
        // one left the Sync history stat (re-asked every minute) with a
        // coroutine parked on IO for each ask.
        val result = withTimeoutOrNull(5_000) {
            contained {
                val work = WorkManager.getInstance(context)
                // The Flow, not the ListenableFuture: Guava (with AppFunctions) hides that class from the compiler.
                listOf(WORK, LEGACY_WORK, "${WORK}_now")
                    .flatMap { work.getWorkInfosForUniqueWorkFlow(it).first() }
                    .filter { !it.state.isFinished }
                    .map { it.nextScheduleTimeMillis }
                    .filter { it in 1 until Long.MAX_VALUE }
                    .minOrNull()
            }
        }
        if (result == null) Log.warn("sync", "next run timed out")
        result?.onFailure { Log.warn("sync", "next run unavailable: ${it::class.simpleName}") }?.getOrNull()
    }

    fun runNow(context: Context) {
        // Contained: called from the developer screen and the debug receiver on
        // the main thread, where a WorkManager init throw would crash the app.
        // No network constraint: SyncWorker skips without touching the
        // network, so requiring CONNECTED only parked the job offline as a
        // lingering wake (reported by nextRunAt) until connectivity returned.
        contained {
            WorkManager.getInstance(context).enqueueUniqueWork(
                "${WORK}_now",
                ExistingWorkPolicy.REPLACE,
                OneTimeWorkRequestBuilder<SyncWorker>().build(),
            )
        }.onFailure { Log.warn("sync", "run now failed: ${it::class.simpleName}") }
    }

    /**
     * Debuggable builds only: `adb shell am broadcast -a mitaoemate.SYNC_NOW -p com.mitaoe.mate`
     * starts [runNow], for testing without tapping through Developer; with `--ez simulate true`
     * it first rolls the saved pages back (Developer → Simulate ERP changes).
     */
    fun registerDebugTrigger(context: Context) {
        val app = context.applicationContext
        if (app.applicationInfo.flags and android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE == 0) return
        if (!debugRegistered.compareAndSet(false, true)) return
        val receiver = object : android.content.BroadcastReceiver() {
            override fun onReceive(c: Context, intent: Intent) {
                if (!intent.getBooleanExtra("simulate", false)) return runNow(app)
                AppScope.launch {
                    // A failed rollback must not run the sync as if it landed, and
                    // must say so instead of dying as an uncaught AppScope error.
                    contained { coreFlow("dev.simulate_changes") { core, f -> core.devAction(f, DevAction.SimulateChanges) } }
                        .onFailure { Log.warn("sync", "simulate changes failed: ${it::class.simpleName}") }
                        .onSuccess { runNow(app) }
                }
            }
        }
        val filter = android.content.IntentFilter("mitaoemate.SYNC_NOW")
        // On failure the claim is released, so a later launch can register again
        // instead of the trigger being dead for the life of the process.
        contained {
            if (Build.VERSION.SDK_INT >= 33) app.registerReceiver(receiver, filter, Context.RECEIVER_EXPORTED) else app.registerReceiver(receiver, filter)
        }.onFailure {
            debugRegistered.set(false)
            Log.warn("sync", "debug trigger registration failed: ${it::class.simpleName}")
        }
    }

    /** Drops every posted change notification (marks, attendance, …): on sign-out / switch they are the last student's. */
    suspend fun cancelNotifications(context: Context) =
        offMain("notify", "cancel") {
            val app = context.applicationContext
            // By channel as well as by id, each isolated: a notification an older
            // build posted under a different id (or on the pre-per-kind channel)
            // is still the departed student's, and one cancel throw must not
            // skip the rest.
            val manager = app.getSystemService(NotificationManager::class.java)
            contained {
                manager?.activeNotifications?.forEach { posted ->
                    val channel = posted.notification.channelId ?: return@forEach
                    if (channel == OLD_CHANNEL || channel.startsWith("$OLD_CHANNEL.")) {
                        // Per notification, not around the loop: one cancel
                        // throw must not skip the rest. By tag and id: an
                        // older build's tagged post is not reached by id alone.
                        contained { manager.cancel(posted.tag, posted.id) }
                    }
                }
            }
            ChangeKind.entries.forEach { kind ->
                contained { NotificationManagerCompat.from(app).cancel(kind.ordinal + 100) }
            }
        }

    fun notifyTest(context: Context) {
        notify(
            context,
            listOf(Change("test", ChangeKind.ATTENDANCE, System.currentTimeMillis(), "Sample course (Theory)", "Attendance posted · 1 class present, now 92%", null, null, false, null)),
        )
    }

    /**
     * Posts one notification per kind for [changes] (newest first), each on its kind's channel (so
     * the student can mute marks but keep attendance): tapping opens the inbox, "Open …" the page,
     * "Mark as seen" clears the inbox's new count ([SeenReceiver]). Returns true only when every
     * kind posted, so a caller advancing the notification watermark on true cannot skip a kind
     * whose post threw (re-posting the kinds that landed replaces them by id). An empty list
     * posts nothing and returns true: no kind failed, so the watermark may still advance —
     * false there would re-present the same empty batch on every later check.
     */
    internal fun notify(context: Context, changes: List<Change>): Boolean {
        if (changes.isEmpty()) return true
        if (Build.VERSION.SDK_INT >= 33 && ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) return false
        // Permission granted is not enough: notifications switched off for the
        // app (or the manager missing) would silently drop every post while
        // this still reported success.
        if (!NotificationManagerCompat.from(context).areNotificationsEnabled()) return false
        val manager = context.getSystemService(NotificationManager::class.java) ?: return false
        // Channel setup first and contained: posting to a channel that was never
        // created is dropped by the system, so a setup failure is "not posted",
        // not a throw part-way through the kinds below.
        val channels = contained {
            if (Build.VERSION.SDK_INT >= 26) {
                manager.deleteNotificationChannel(OLD_CHANNEL)
                for (kind in ChangeKind.entries) {
                    manager.createNotificationChannel(
                        NotificationChannel(channelOf(kind), channelNameOf(kind), NotificationManager.IMPORTANCE_DEFAULT).apply {
                            description = "${pluralLabelOf(kind).replaceFirstChar { it.uppercase() }} on ERP"
                        },
                    )
                }
            }
        }
        if (channels.isFailure) {
            Log.warn("notify", "channel setup failed: ${channels.exceptionOrNull()?.let { it::class.simpleName }}")
            return false
        }
        // SINGLE_TOP with CLEAR_TOP: deliver to the running MainActivity via onNewIntent,
        // preserving its nav stack. CLEAR_TOP alone finishes and recreates a
        // standard-launchMode activity; the manifest's singleTask covers external senders,
        // and this flag keeps the intent correct on its own.
        fun openPage(id: String, request: Int) = PendingIntent.getActivity(
            context, request,
            Intent(context, MainActivity::class.java).putExtra(MainActivity.OPEN, id).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        // Contained like the posts below: a PendingIntent failure here is
        // "not posted" (false), not a throw into the developer screen that
        // called notifyTest on the main thread.
        val intents = contained {
            openPage(MainActivity.OPEN_INBOX, 0) to
                PendingIntent.getBroadcast(context, 0, Intent(context, SeenReceiver::class.java), PendingIntent.FLAG_IMMUTABLE)
        }
        val (open, seen) = intents.getOrElse {
            Log.warn("notify", "notification intents failed: ${it::class.simpleName}")
            return false
        }
        val now = System.currentTimeMillis()
        var posted = 0
        val byKind = changes.groupBy { it.kind }
        for ((kind, list) in byKind) {
            // Isolated per kind: one kind's build/post throw must not skip the
            // remaining kinds, and the return value counts what actually posted.
            val done = contained {
                // Change title/body carry ERP text: cleaned/capped as LiveUpdates
                // treats it, so control/bidi marks cannot garble the shade text
                // and a huge string cannot fail the post's Binder transaction.
                // Only the first six are ever shown (content text + inbox
                // lines), so only those are cleaned, however large the batch.
                val cleaned = list.take(6).map { (cleanClassText(it.title, 80) ?: "Update") to (cleanClassText(it.body, 500) ?: "") }
                val title = if (list.size == 1) cleaned[0].first else "${list.size} ${pluralLabelOf(kind)}"
                val style = if (list.size == 1) NotificationCompat.BigTextStyle().bigText(cleaned[0].second)
                else NotificationCompat.InboxStyle().also { s -> cleaned.take(6).forEach { s.addLine("${it.first} · ${it.second}") } }
                val page = pageOf(kind)
                // When the newest change was found, not when this ran: a delayed
                // post must not masquerade as fresh. Clamped to now (debug clock
                // shift / a future-stamped change) and to a sane epoch.
                val whenMs = list.maxOf { it.atMs }.takeIf { it > 0 }?.coerceAtMost(now) ?: now
                val n = NotificationCompat.Builder(context, channelOf(kind))
                    .setSmallIcon(R.drawable.ic_notification)
                    .setContentTitle(title)
                    .setContentText(cleaned[0].second)
                    .setStyle(style)
                    .setContentIntent(open)
                    .addAction(0, "Open ${featureById(page)?.label ?: page}", openPage(page, kind.ordinal + 1))
                    .addAction(0, "Mark as seen", seen)
                    .setWhen(whenMs)
                    .setShowWhen(true)
                    .setAutoCancel(true)
                    .build()
                NotificationManagerCompat.from(context).notify(kind.ordinal + 100, n)
            }
            if (done.isSuccess) posted++ else Log.warn("notify", "${kind.name.lowercase()} notification failed: ${done.exceptionOrNull()?.let { it::class.simpleName }}")
        }
        return posted == byKind.size
    }
}

private fun channelOf(kind: ChangeKind) = "changes.${kind.name.lowercase()}"

private fun channelNameOf(kind: ChangeKind) = when (kind) {
    ChangeKind.FILES -> "Course files"
    else -> kind.name.lowercase().replaceFirstChar { it.uppercase() }
}

private fun pluralLabelOf(kind: ChangeKind) = when (kind) {
    ChangeKind.ATTENDANCE -> "attendance updates"
    ChangeKind.MARKS -> "marks updates"
    ChangeKind.TIMETABLE -> "timetable updates"
    ChangeKind.EXAMS -> "exam updates"
    ChangeKind.GRADES -> "grade updates"
    ChangeKind.FILES -> "new course files"
    ChangeKind.CALENDAR -> "calendar updates"
    else -> "${kind.name.lowercase()} updates"
}

class SeenReceiver : android.content.BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val pending = goAsync()
        val app = context.applicationContext
        AppScope.launch {
            try {
                // Dismiss first: the tap was "Mark as seen", and a notification
                // that stays up while the core cold-boots reads as broken; the
                // inbox count is the lesser residual if marking then fails.
                // Bounded, and the remainder below shrunk to match: this sat
                // outside that bound, so a hung notification-manager call held
                // goAsync past the broadcast window and lost the mark and the
                // finish alike. 1 s + 7 s keeps the whole receiver inside it.
                if (withTimeoutOrNull(1_000) { contained { BackgroundSync.cancelNotifications(app) } } == null) {
                    Log.warn("notify", "dismissing notifications timed out")
                }
                // One bound for the whole remainder, inside the broadcast
                // window goAsync is held to: settings load (15s gate) plus a
                // hung core await (another 15s) in sequence could hold the
                // pending result past it and lose both the mark and the
                // finish. A terminal boot Error completes await()
                // exceptionally — contained, not attempt.
                val marked = withTimeoutOrNull(7_000) {
                    // Wrapped, as in LiveUpdateReceiver: a settings-load
                    // failure is "unknown" and must not skip starting the
                    // core or marking seen. Throwable, not attempt's
                    // Exception: the load gate poisons with the initializer's
                    // Error, which escaped and skipped both.
                    try {
                        Settings.ensureLoaded(app)
                    } catch (e: CancellationException) {
                        throw e
                    } catch (_: Throwable) {
                    }
                    contained { AppCore.start(app) }
                        .onFailure { Log.warn("notify", "core start failed: ${it::class.simpleName}") }
                    contained {
                        flow("notify.seen") { f -> withContext(Dispatchers.IO) { AppCore.await().changesAction(f, ChangesAction.MarkAllSeen) } }
                    }
                }
                if (marked?.getOrNull() == null) {
                    Log.warn("notify", "mark seen failed: ${marked?.exceptionOrNull()?.let { it::class.simpleName } ?: "timed out"}")
                }
            } finally {
                pending.finish()
            }
        }
    }
}

/**
 * Absorbs any job an older build scheduled (the class name is persisted in WorkManager's
 * database, so it must stay). Background sync is unavailable — ERP sign-in needs a captcha
 * only the student can solve — so this skips unconditionally: it never reads the stored
 * `background_sync` flag (a legacy `true` preserved by migration must not resurrect
 * unattended sync in a fresh process where MainActivity never ran), never loads settings
 * or the core, and never touches the network. It also cancels the periodic schedules so
 * a legacy job removes itself instead of waking the app again. Success, not failure:
 * there is nothing to retry.
 */
class SyncWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        Log.info("sync", "skipped: background sync is unavailable (ERP sign-in needs a captcha)")
        // Never throw: an escaping failure is a WorkManager retry/backoff (and a
        // periodic legacy job rescheduled), which is exactly the repeated wake
        // this worker exists to remove. Cancellation still cancels.
        try {
            BackgroundSync.apply(applicationContext)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Throwable) {
            Log.warn("sync", "legacy schedule cleanup failed: ${e::class.simpleName}")
        }
        return Result.success()
    }
}
