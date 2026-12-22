package mitaoemate

import mitaoemate.ui.startSafely
import android.Manifest
import android.content.ContentProviderOperation
import android.content.ContentResolver
import android.content.ContentUris
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.provider.CalendarContract.ACCOUNT_TYPE_LOCAL
import android.provider.CalendarContract.AUTHORITY
import android.provider.CalendarContract.CALLER_IS_SYNCADAPTER
import android.provider.CalendarContract.Calendars
import android.provider.CalendarContract.Events
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.*
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.ContextCompat
import com.composables.icons.lucide.CalendarSync as CalendarSyncIcon
import com.composables.icons.lucide.ExternalLink
import com.composables.icons.lucide.Lucide
import java.util.TimeZone
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withTimeoutOrNull
import mitaoemate.core.CalendarRow
import mitaoemate.core.SettingChange
import mitaoemate.core.SyncEvent
import mitaoemate.data.AppCore
import mitaoemate.data.AppScope
import mitaoemate.data.AppStore
import mitaoemate.data.offMain
import mitaoemate.data.Foreground
import mitaoemate.data.Settings
import mitaoemate.data.attempt
import mitaoemate.data.clockMs
import mitaoemate.observability.Log
import mitaoemate.observability.flow
import mitaoemate.observability.logAction
import mitaoemate.ui.AppTheme
import mitaoemate.ui.GroupItem
import mitaoemate.ui.ItemSwitch
import mitaoemate.ui.ListGroup
import mitaoemate.ui.Palette
import mitaoemate.ui.autoMirrored
import mitaoemate.ui.rememberHaptics

/**
 * `attempt` for the settings/core awaits below: both can fail with an Error
 * (the load gate and boot poison with whatever the initializer threw, e.g. a
 * native-load UnsatisfiedLinkError), which attempt's Exception-only catch let
 * escape — out of remove() into MainActivity's STUDENT_FORGOTTEN chain, where
 * it skipped ClassMode.refresh and Widgets.refresh after it and left the
 * departed student's DND rule up. Cancellation still cancels.
 */
private inline fun <T> contained(block: () -> T): Result<T> = try {
    Result.success(block())
} catch (e: CancellationException) {
    throw e
} catch (e: Throwable) {
    Result.failure(e)
}

/**
 * Settings → Calendar (off by default): the next two weeks of classes, the dated exam papers and
 * the academic calendar's holidays, exam and no-class days, written from the cache into a local
 * "MITAOE Mate" calendar on the phone (CalendarContract), so Google Calendar, watches and assistants
 * show them. Each event carries a stable key (SYNC_DATA1) and a sync writes only the difference
 * (Rust's `calendar_plan`); turning it off deletes the calendar. Runs on turning on, on opening the app and
 * when the insights setting changes; a run that finds it off deletes any calendar left behind (permission
 * revoked, then granted again). Flow `calendar.sync`, log src `calendar`.
 */
object CalendarSync {
    private const val NAME = "MITAOE Mate"
    private val PERMISSIONS = arrayOf(Manifest.permission.READ_CALENDAR, Manifest.permission.WRITE_CALENDAR)
    private val IST: TimeZone = TimeZone.getTimeZone("Asia/Kolkata")
    private val PROJECTION = arrayOf(Events._ID, Events.SYNC_DATA1, Events.TITLE, Events.DTSTART, Events.DTEND, Events.ALL_DAY, Events.EVENT_LOCATION, Events.DESCRIPTION)

    /** One sync/remove at a time, so two can't insert the same events or resurrect a deleted calendar. */
    private val lock = Mutex()

    fun granted(context: Context): Boolean = PERMISSIONS.all { ContextCompat.checkSelfPermission(context, it) == PackageManager.PERMISSION_GRANTED }

    suspend fun sync(context: Context, flowName: String = "calendar.sync", unattended: Boolean = false) {
        // Self-load rather than awaitLoaded(): this can run before (or without) core boot
        // having loaded settings, and awaiting a loader that never comes would hang forever.
        contained { Settings.ensureLoaded(context.applicationContext) }
            .onFailure { Log.warn("calendar", "settings load failed: ${it::class.simpleName}"); return }
        val app = context.applicationContext
        if (!AppStore.flow.value.settings.calendarSync) {
            // Off means no calendar (the settings footer promises it): one left behind by a
            // permission revoke — undeletable then — goes now that permission is back, instead
            // of showing a previous student's classes until the next toggle on and off.
            // remove() re-checks under the lock, so a toggle-on landing meanwhile wins.
            if (granted(app) && offMain("calendar", "orphan check") { calendars(app.contentResolver)?.isNotEmpty() } == true) remove(app)
            return
        }
        flow(flowName, unattended) { f ->
            offMain("calendar", "sync", f) {
                lock.withLock {
                    // Re-check under the lock: this sync may have passed the check above, then
                    // queued (or been dispatched) behind the student turning sync off and
                    // remove() deleting the calendar. Without this it would recreate the
                    // calendar while the setting is off.
                    if (!AppStore.flow.value.settings.calendarSync) {
                        return@withLock Log.info("calendar", "sync skipped, turned off", f)
                    }
                    if (!granted(app)) {
                        // Awaited, not Settings.set: a fire-and-forget write could land after
                        // the student re-grants and toggles back on, turning it off under them.
                        // The calendar itself stays (no permission to delete it); the orphan
                        // cleanup in sync() removes it if permission returns while off.
                        val off = Settings.apply(SettingChange.CalendarSync(false))
                        return@withLock Log.warn("calendar", if (off) "permission revoked, turned off" else "permission revoked, could not turn off", f)
                    }
                    val cr = app.contentResolver
                    // A null cursor is a failed query, not "no calendar": treating it as empty
                    // would create a duplicate calendar and re-insert every event.
                    val found = calendars(cr) ?: return@withLock Log.warn("calendar", "calendars query failed", f)
                    // Bounded, as in ClassMode.refresh: AppCore.await() has no timeout of
                    // its own, and a boot that hangs (rather than fails) held this lock
                    // forever — every later sync queued behind it and remove() could
                    // never delete a departed student's calendar. A timeout skips this
                    // sync; the next open/insights sync retries.
                    val c = contained { withTimeoutOrNull(15_000) { AppCore.await() } ?: error("core boot timed out") }
                        .onFailure { Log.warn("calendar", "cache unavailable: ${it::class.simpleName}", f) }.getOrNull() ?: return@withLock
                    // The await above can take seconds (core init): a toggle-off or a
                    // permission revoke landing during it must still win, or this sync
                    // recreates/writes the calendar the checks above had already cleared.
                    // A queued remove() would delete it after, but only after the
                    // departed/off state was briefly written back to the phone.
                    if (!AppStore.flow.value.settings.calendarSync) {
                        return@withLock Log.info("calendar", "sync skipped, turned off while waiting", f)
                    }
                    if (!granted(app)) {
                        val off = Settings.apply(SettingChange.CalendarSync(false))
                        return@withLock Log.warn("calendar", if (off) "permission revoked while waiting, turned off" else "permission revoked while waiting, could not turn off", f)
                    }
                    // A calendar deleted in another app is only marked deleted, awaiting its
                    // sync adapter to purge it — that is us, and there is no other. Treating
                    // the tombstone as the live calendar would sync into an invisible one
                    // (and, if a live duplicate existed, delete that instead). Purge it and
                    // recreate below. Duplicates (an older build, a reinstall) would
                    // otherwise keep stale events forever: only the first was ever synced or
                    // deleted. Drop the rest; the primary is diff-synced to the full plan.
                    val (deletedCals, live) = found.partition { it.second }
                    val stale = deletedCals.map { it.first } + live.drop(1).map { it.first }
                    if (stale.isNotEmpty()) {
                        val n = deleteCalendars(cr, stale)
                        Log.info("calendar", "removed duplicate/deleted calendars", f, mapOf("calendars" to "$n"))
                    }
                    val cal = live.firstOrNull()?.first ?: create(cr)
                    // As the sync adapter, like the writes: SYNC_DATA1 is a sync-adapter column,
                    // and a plain query is not guaranteed to return it — null keys would make
                    // the diff delete and re-insert every event on every sync. A null cursor
                    // aborts for the same reason as above (empty rows = full re-insert).
                    val rows = cr.query(Events.CONTENT_URI.asAdapter(), PROJECTION, "${Events.CALENDAR_ID}=? AND ${Events.DELETED}=0", arrayOf("$cal"), null)?.use { cur ->
                        buildList<CalendarRow> {
                            while (cur.moveToNext()) add(CalendarRow(cur.getLong(0), cur.getString(1)?.let { SyncEvent(it, cur.getString(2).orEmpty(), cur.getLong(3), cur.getLong(4), cur.getInt(5) == 1, cur.getString(6).orEmpty(), cur.getString(7).orEmpty()) }))
                        }
                    } ?: return@withLock Log.warn("calendar", "events query failed", f)
                    val d = c.calendarPlan(f, clockMs(), rows)
                    // One event the provider would reject (end before start, a zero-length
                    // all-day) must not poison its whole applyBatch chunk and block every
                    // other event on every sync: skip it, the rest still sync.
                    val insert = d.insert.filter { it.writable() }
                    val update = d.update.filter { it.event?.writable() == true }
                    val skipped = d.insert.size - insert.size + d.update.size - update.size
                    if (skipped > 0) Log.warn("calendar", "skipped unwritable events", f, mapOf("skipped" to "$skipped"))
                    val uri = Events.CONTENT_URI.asAdapter()
                    val ops = ArrayList<ContentProviderOperation>()
                    insert.mapTo(ops) { ContentProviderOperation.newInsert(uri).withValues(values(cal, it)).build() }
                    update.mapNotNullTo(ops) { r -> r.event?.let { ContentProviderOperation.newUpdate(ContentUris.withAppendedId(uri, r.id)).withValues(values(null, it)).build() } }
                    d.delete.mapTo(ops) { ContentProviderOperation.newDelete(ContentUris.withAppendedId(uri, it)).build() }
                    // The writable() filter cannot foresee every provider rejection (a
                    // misaligned all-day span, an oversized chunk hitting the binder
                    // limit, permission revoked mid-sync): one bad op must not roll back
                    // its 199 chunk-mates and skip every later chunk on every sync.
                    // Retry a failed chunk op by op, skipping only the ops that fail
                    // alone. A provider that applied part of the chunk before throwing
                    // can leave a duplicate insert; the next diff deletes the second row
                    // with that key.
                    // Failed op indexes, so the log counts what landed, not what was
                    // attempted: ops are inserts, then updates, then deletes.
                    val failed = mutableSetOf<Int>()
                    ops.withIndex().chunked(200).forEach { chunk ->
                        attempt { cr.applyBatch(AUTHORITY, ArrayList(chunk.map { it.value })) }.onFailure {
                            chunk.forEach { (i, op) ->
                                if (attempt { cr.applyBatch(AUTHORITY, arrayListOf(op)) }.isFailure) failed += i
                            }
                        }
                    }
                    val inserted = insert.size - failed.count { it < insert.size }
                    val updated = update.size - failed.count { it in insert.size until insert.size + update.size }
                    val deleted = d.delete.size - failed.count { it >= insert.size + update.size }
                    Log.info("calendar", "synced", f, mapOf("inserted" to "$inserted", "updated" to "$updated", "deleted" to "$deleted", "failed" to "${failed.size}"))
                }
            }
        }
    }

    suspend fun remove(context: Context) {
        // Self-load like sync(): the re-check below must read the real setting, not a cold
        // process's default. A load failure still proceeds: the write that would have turned
        // sync on needs the same store, so it cannot have landed either.
        contained { Settings.ensureLoaded(context.applicationContext) }
        flow("calendar.remove") { f ->
            val app = context.applicationContext
            offMain("calendar", "remove", f) {
                lock.withLock {
                    // Mirror of sync's re-check: a remove queued before the student turned sync
                    // back on must not delete the calendar the new sync just wrote.
                    if (AppStore.flow.value.settings.calendarSync) {
                        return@withLock Log.info("calendar", "remove skipped, turned back on", f)
                    }
                    if (!granted(app)) return@withLock Log.warn("calendar", "no permission, calendar left", f)
                    val cr = app.contentResolver
                    val ids = calendars(cr)?.map { it.first } ?: return@withLock Log.warn("calendar", "calendars query failed, calendar left", f)
                    val n = deleteCalendars(cr, ids)
                    Log.info("calendar", "removed", f, mapOf("calendars" to "$n"))
                }
            }
        }
    }

    /** Whether CalendarContract accepts the span: timed may be zero-length, all-day may not. */
    private fun SyncEvent.writable(): Boolean = end > start || (end == start && !allDay)

    /** [cal] only on insert: an update must not carry CALENDAR_ID, which providers may reject. */
    private fun values(cal: Long?, e: SyncEvent) = ContentValues().apply {
        if (cal != null) put(Events.CALENDAR_ID, cal)
        put(Events.SYNC_DATA1, e.key)
        put(Events.TITLE, e.title)
        put(Events.DTSTART, e.start)
        put(Events.DTEND, e.end)
        put(Events.ALL_DAY, if (e.allDay) 1 else 0)
        // All-day events are UTC midnights, as CalendarContract wants them.
        put(Events.EVENT_TIMEZONE, if (e.allDay) "UTC" else IST.id)
        put(Events.EVENT_LOCATION, e.location)
        put(Events.DESCRIPTION, e.description)
        put(Events.AVAILABILITY, if (e.allDay) Events.AVAILABILITY_FREE else Events.AVAILABILITY_BUSY)
    }

    /** As the calendar's own (local) sync adapter: needed to create calendars and write SYNC_DATA1. */
    private fun Uri.asAdapter(): Uri = buildUpon()
        .appendQueryParameter(CALLER_IS_SYNCADAPTER, "true")
        .appendQueryParameter(Calendars.ACCOUNT_NAME, NAME)
        .appendQueryParameter(Calendars.ACCOUNT_TYPE, ACCOUNT_TYPE_LOCAL)
        .build()

    /**
     * Every calendar this app owns, oldest first, as id to deleted; null when the query
     * itself failed. As the sync adapter, like the writes: a plain query is not
     * guaranteed to return a calendar marked deleted, and that tombstone (with the
     * previous student's events in it) is ours to purge, in remove() as much as sync().
     */
    private fun calendars(cr: ContentResolver): List<Pair<Long, Boolean>>? = cr.query(
        Calendars.CONTENT_URI.asAdapter(), arrayOf(Calendars._ID, Calendars.DELETED), "${Calendars.ACCOUNT_TYPE}=? AND ${Calendars.ACCOUNT_NAME}=?", arrayOf(ACCOUNT_TYPE_LOCAL, NAME), Calendars._ID,
    )?.use { cur -> buildList { while (cur.moveToNext()) add(cur.getLong(0) to (cur.getInt(1) == 1)) } }

    /** Deletes each calendar as the sync adapter (a plain delete only marks it); one failure must not leave the rest behind. */
    private fun deleteCalendars(cr: ContentResolver, ids: List<Long>): Int = ids.sumOf { id ->
        attempt { cr.delete(ContentUris.withAppendedId(Calendars.CONTENT_URI.asAdapter(), id), null, null) }
            .onFailure { Log.warn("calendar", "calendar delete failed: ${it::class.simpleName}") }
            .getOrDefault(0)
    }

    /** Read only for the student: the next sync would undo an edit. */
    private fun create(cr: ContentResolver): Long = ContentUris.parseId(
        cr.insert(
            Calendars.CONTENT_URI.asAdapter(),
            ContentValues().apply {
                put(Calendars.ACCOUNT_NAME, NAME)
                put(Calendars.ACCOUNT_TYPE, ACCOUNT_TYPE_LOCAL)
                put(Calendars.NAME, NAME)
                put(Calendars.CALENDAR_DISPLAY_NAME, NAME)
                put(Calendars.CALENDAR_COLOR, Palette.Default.accent.toArgb())
                put(Calendars.CALENDAR_ACCESS_LEVEL, Calendars.CAL_ACCESS_READ)
                put(Calendars.OWNER_ACCOUNT, NAME)
                put(Calendars.CALENDAR_TIME_ZONE, IST.id)
                put(Calendars.VISIBLE, 1)
                put(Calendars.SYNC_EVENTS, 1)
            },
        ) ?: error("calendar not created"),
    )

    @Composable
    fun Setting() {
        val context = LocalContext.current
        val scope = rememberCoroutineScope()
        val haptics = rememberHaptics()
        var refused by remember { mutableStateOf(false) }
        val allowed = remember(Foreground.resumes) { granted(context) }
        // The switch shows the tap at once (TabsScreen's pending pattern): the write below is
        // async, and without this a quick second tap reads the pre-toggle value and repeats
        // the first tap instead of toggling back. Cleared when the saved value catches up,
        // or at once if the write fails.
        var pending by remember { mutableStateOf<Boolean?>(null) }
        val saved = Settings.current.calendarSync
        LaunchedEffect(saved) { if (pending == saved) pending = null }
        val onNow = pending ?: saved
        val turn = { on: Boolean ->
            haptics.toggle(on)
            pending = on
            // Await the write before syncing/removing (ClassMode's pattern): Settings.set is
            // fire-and-forget on a queued writer, so the op could read the pre-toggle value —
            // remove() would see "still on" and skip, sync() would see "still off" and skip.
            // On AppScope, not the screen scope, so leaving Settings can't cancel the queued
            // delete/create that the old fire-and-forget write would have outlived.
            AppScope.launch {
                if (!Settings.apply(SettingChange.CalendarSync(on))) {
                    // The setting still holds the old value: drop the pending tap so the
                    // switch shows it again, and don't create or delete the calendar as if
                    // the toggle landed.
                    if (pending == on) pending = null
                    Log.warn("calendar", "toggle write failed: setting unchanged")
                    return@launch
                }
                // If saved already held the target (flipped elsewhere first),
                // it never changes to clear pending via the effect above, and
                // the stale pending would override the next external flip.
                if (pending == on && Settings.current.calendarSync == on) pending = null
                AppScope.logAction("settings.calendar_sync", "ui.settings", "calendar sync ${if (on) "on" else "off"}")
                if (on) sync(context.applicationContext) else remove(context.applicationContext)
            }
        }
        val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { result ->
            val ok = result.isNotEmpty() && result.values.all { it }
            scope.logAction("settings.calendar_permission", "ui.settings", "calendar permission", mapOf("granted" to "$ok"))
            refused = !ok
            if (ok) turn(true)
        }
        val set = { on: Boolean -> if (on && !granted(context)) ask.launch(PERMISSIONS) else turn(on) }
        ListGroup("Calendar", footer = "Adds a \"MITAOE Mate\" calendar on this phone using your saved schedule. Turning this off deletes that calendar.") {
            GroupItem(
                "Add to my calendar",
                "settings.calendar_sync",
                Lucide.CalendarSyncIcon,
                if (refused && !allowed) "Stays off without calendar access" else "Classes for the next two weeks, exams and holidays, in Google Calendar and on your watch",
                onClick = { set(!onNow) },
                trailing = { ItemSwitch(onNow, { set(it) }) },
                on = onNow,
            )
            if (refused && !allowed) GroupItem(
                "Allow calendar access",
                "settings.calendar_sync.allow",
                Lucide.ExternalLink.autoMirrored(),
                "Open Permissions, allow Calendar, then come back and turn this on",
                onClick = { context.startSafely(Intent(android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null)), "calendar") },
                tone = AppTheme.tones.warning,
            )
        }
    }
}
