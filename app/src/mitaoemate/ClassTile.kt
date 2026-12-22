package mitaoemate

import android.app.PendingIntent
import android.content.Intent
import android.os.Build
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import android.text.format.DateFormat
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import mitaoemate.core.ClassUp
import mitaoemate.core.SettingChange
import mitaoemate.data.AppCore
import mitaoemate.data.AppScope
import mitaoemate.data.AppStore
import mitaoemate.data.offMain
import mitaoemate.data.Settings
import mitaoemate.data.clockMs
import mitaoemate.observability.Log
import mitaoemate.observability.flow
import mitaoemate.ui.clock

/**
 * Quick Settings tile for In class ([ClassMode]): active while it is on, with the class on now or
 * the next one today from the cached timetable. A tap switches it as the in-app switch does, and
 * opens Android's Do Not Disturb access when the app doesn't have it yet. On a securely locked
 * device a tap asks for unlock first and the subtitle hides the class and room: Quick Settings
 * shows over the lock screen, so anyone holding the phone could otherwise read where the student
 * is and switch the feature off. Flow `tile.class`.
 */
class ClassTile : TileService() {
    override fun onStartListening() = update(toggle = false)

    override fun onClick() {
        // Nothing to toggle below Android 10: don't ask for unlock for a dead tile.
        if (!ClassMode.supported() || !secure()) {
            update(toggle = true)
            return
        }
        runCatching { unlockAndRun { update(toggle = true) } }
            .onFailure { Log.warn("classmode", "tile: unlock prompt failed: ${it::class.simpleName}") }
    }

    /** Fail closed: a build whose isSecure throws is treated as locked. */
    private fun secure(): Boolean = runCatching { isSecure }.getOrDefault(true)

    private fun update(toggle: Boolean) {
        // Blank a stale subtitle synchronously on a locked device: the async update
        // below can take seconds (settings load, timetable read), and until it lands
        // the previous unlocked subtitle — class and room — sat readable over the
        // lock screen. The final show() re-checks secure() for a lock mid-read.
        if (secure() && Build.VERSION.SDK_INT >= 29) {
            runCatching {
                qsTile?.let {
                    it.subtitle = "Unlock to see today's classes"
                    it.stateDescription = it.subtitle
                    it.updateTile()
                }
            }.onFailure { Log.warn("classmode", "tile: lock-screen blank failed: ${it::class.simpleName}") }
        }
        val app = applicationContext
        AppScope.launch {
            flow("tile.class") { f ->
                AppCore.start(app)
                // ensureLoaded, not Settings.load: this runs on AppScope's main
                // dispatcher, and load() blocks its caller opening Rust's store (and
                // joining a stuck initializer without bound) — a cold tile tap froze
                // the main thread, and a load throw escaped the flow so the tile never
                // updated at all. Throwable, not attempt's Exception: a native-load
                // failure is an Error. On failure the setting is unknown, not off:
                // toggling from the pre-load default could switch the feature on when
                // it was already on, so show unavailable and change nothing.
                val loaded = try {
                    Settings.ensureLoaded(app)
                    true
                } catch (e: CancellationException) {
                    throw e
                } catch (_: Throwable) {
                    false
                }
                if (!loaded) {
                    Log.warn("classmode", "tile: settings unavailable", f)
                    // Under toggleLock, as the final show below: an overlapping
                    // update's show must not land after a toggle's and leave
                    // the tile showing the pre-toggle state.
                    ClassMode.toggleLock.withLock { show(Tile.STATE_UNAVAILABLE, "Couldn't load settings") }
                    return@flow
                }
                if (toggle && ClassMode.supported()) {
                    // Serialized with the settings switch on toggleLock, and the target
                    // read inside it: two overlapping taps both read the pre-toggle
                    // value and wrote the same target, so a double tap flipped once.
                    ClassMode.toggleLock.withLock {
                        // Flow value, not Settings.current: on the main thread that
                        // reads the Compose view, which can lag the write just landed.
                        // Re-check the lock here, not only in onClick: the tap can
                        // queue behind the settings switch (or the settings load)
                        // while the device locks again, and applying it then let
                        // anyone holding the phone switch the feature off over the
                        // lock screen — the unlock the tap asked for no longer
                        // covers a toggle that lands after re-locking.
                        val on = if (secure()) null else !AppStore.flow.value.settings.classMode
                        // Await the write before refreshing: Settings.set is fire-and-forget on a
                        // queued writer, so refresh (and the tile state below) could read the
                        // pre-toggle value and nothing would re-run — toggling off left DND
                        // stuck on, and toggling on never silenced.
                        if (on == null) {
                            Log.warn("classmode", "tile: toggle dropped, device locked", f)
                        } else if (!Settings.apply(SettingChange.ClassMode(on))) {
                            // Setting unchanged: the tile state below still shows the old value.
                            Log.warn("classmode", "tile: toggle write failed: setting unchanged", f)
                        } else {
                            Log.info("classmode", "tile", f, mapOf("on" to "$on"))
                            // A failed grant check (null) counts as no access, as in the
                            // settings switch. If the device locked during the write,
                            // don't open DND access over the lock screen; the refresh
                            // settles what it can and the Allow row waits in Settings.
                            val hasAccess = offMain("classmode", "grant check", f) { ClassMode.granted(app) }
                            if (on && hasAccess != true && !secure()) {
                                allow()
                                // Granting access in the settings screen just opened
                                // triggers no refresh of its own: without these, the
                                // rule was never created and no alarm armed, so In
                                // class stayed inert until the app was next opened
                                // and left. Refresh arms the schedule alarm now;
                                // the retry picks the grant up minutes later and
                                // silences a class already on (one extra wake if
                                // access is never granted, then it settles).
                                ClassMode.refresh(app, "classmode.tile")
                                offMain("classmode", "retry alarm", f) { LiveUpdates.retryAlarm(app) }
                            } else {
                                ClassMode.refresh(app, "classmode.tile")
                            }
                        }
                    }
                }
                // Bounded and Throwable-wide: AppCore.await() has no timeout (a hung
                // boot left the tile stale forever, toggle already applied), and a
                // boot failure is an Error attempt would not catch. Failure is kept
                // distinct from "no class": the tile must not claim no more classes
                // today when it simply could not read the timetable.
                var timetableFailed = false
                val next = try {
                    withTimeoutOrNull(15_000) { withContext(Dispatchers.IO) { next(f) } }
                        ?: error("timetable read timed out")
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Throwable) {
                    Log.warn("classmode", "tile: timetable unavailable: ${e::class.simpleName}", f)
                    timetableFailed = true
                    null
                }
                // Show under toggleLock, with the state read inside it: two
                // overlapping updates (a listening refresh and a tap, or a
                // double tap) each read the state after their own toggle, but
                // the slow timetable read above let the earlier one's show
                // land last, leaving the tile on the pre-toggle state until
                // the panel reopened. Serialized here, a show either lands
                // before the next toggle applies or reads its result.
                ClassMode.toggleLock.withLock {
                    val state = when {
                        !ClassMode.supported() -> Tile.STATE_UNAVAILABLE
                        AppStore.flow.value.settings.classMode -> Tile.STATE_ACTIVE
                        else -> Tile.STATE_INACTIVE
                    }
                    show(
                        state,
                        when {
                            secure() -> "Unlock to see today's classes"
                            timetableFailed -> "Timetable unavailable"
                            else -> next ?: "No more classes today"
                        },
                    )
                }
            }
        }
    }

    private suspend fun show(state: Int, subtitle: String) {
        val tile = qsTile ?: return
        // Re-check the lock here, not only where the subtitle was built:
        // the device can lock between that check and this update landing,
        // and the class/room subtitle then sat readable over the lock
        // screen until the next listening update blanked it.
        val shown = if (secure()) "Unlock to see today's classes" else subtitle
        // Each field contained, subtitle first: a throw setting one field
        // (stale tile, OEM quirk) must not skip the rest or escape the flow
        // leaving the previous subtitle — class and room — readable over
        // the lock screen, and updateTile below still pushes what landed.
        fun field(what: String, set: () -> Unit) =
            runCatching(set).onFailure { Log.warn("classmode", "tile: $what failed: ${it::class.simpleName}") }
        if (Build.VERSION.SDK_INT >= 29) {
            field("subtitle") { tile.subtitle = shown }
            field("state description") { tile.stateDescription = shown }
        }
        // The localized manifest label, not a hardcoded English one: setting label
        // here overrode the Hindi/Marathi tile name on every update.
        field("label") { tile.label = getString(R.string.tile_in_class) }
        field("state") { tile.state = state }
        offMain("classmode", "tile") { tile.updateTile() }
    }

    private suspend fun next(f: String): String? {
        val now = AppCore.await().now(f, clockMs())
        val up = when (val classUp = now.classUp) {
            // Distinct from no classes ahead: with nothing saved, "No more classes
            // today" was a false claim about the student's day.
            ClassUp.NoTimetable -> return "No timetable saved"
            ClassUp.NoneAhead -> return null
            is ClassUp.Up -> classUp
        }
        if (up.day != now.today) return null
        val s = up.slot
        val h24 = DateFormat.is24HourFormat(applicationContext)
        // ERP text is untrusted display data: cleanClassText strips control/bidi
        // characters and caps it, and a time outside the day is dropped instead of
        // rendering "25:70" (1440 is midnight, not 24:00 / 12:00 PM).
        fun clean(text: String): String? = cleanClassText(text, 60)
        fun time(minutes: Int): String? =
            if (minutes in 0..1440) clock(minutes % 1440, h24) else null
        val whenText = if (up.onNow) time(s.end)?.let { "until $it" } else time(s.start)
        val place = listOfNotNull(clean(s.block), clean(s.room)).joinToString(" ").ifEmpty { null }
        return listOfNotNull(clean(s.name), place, whenText).joinToString(" · ").ifEmpty { null }
    }

    private fun allow() {
        val intent = Intent(android.provider.Settings.ACTION_NOTIFICATION_POLICY_ACCESS_SETTINGS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        runCatching {
            if (Build.VERSION.SDK_INT >= 34) {
                val pending = PendingIntent.getActivity(this, 0, intent, PendingIntent.FLAG_IMMUTABLE)
                    ?: error("no pending intent for DND access")
                startActivityAndCollapse(pending)
            } else {
                @Suppress("DEPRECATION") startActivityAndCollapse(intent)
            }
        }.onFailure { Log.warn("classmode", "tile: open failed: ${it::class.simpleName}") }
    }
}
