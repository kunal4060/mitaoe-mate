package mitaoemate

import android.graphics.Color
import android.os.Build
import android.content.Intent
import android.net.Uri
import android.os.BadParcelableException
import android.os.Bundle
import android.os.SystemClock
import android.view.View
import android.view.ViewTreeObserver
import java.lang.ref.WeakReference
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.*
import androidx.compose.ui.platform.*
import androidx.compose.ui.unit.Density
import androidx.core.content.IntentCompat
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import mitaoemate.core.AppPhase
import mitaoemate.data.AppCore
import mitaoemate.data.AppStore
import mitaoemate.data.AppScope
import mitaoemate.data.attempt
import mitaoemate.data.coreFlow
import mitaoemate.core.PlatformCleanup
import mitaoemate.data.offMain
import mitaoemate.data.DocImportTooLargeException
import mitaoemate.data.DocImportUnsupportedException
import mitaoemate.data.Docs
import mitaoemate.data.Foreground
import mitaoemate.data.Settings
import mitaoemate.features.settings.currentAppIcon
import mitaoemate.features.settings.syncAppIconSplash
import mitaoemate.core.ThemeMode
import mitaoemate.observability.Log
import mitaoemate.observability.flow
import mitaoemate.platform.AndroidPlatformServices
import mitaoemate.ui.Palette
import mitaoemate.ui.ToastTone
import mitaoemate.ui.showToast
import mitaoemate.ui.system.DesignConfig
import mitaoemate.ui.AppTheme

class MainActivity : ComponentActivity() {
    // Var, not val: a same-process recreation adopts the previous instance's request holder
    // in onCreate (see there), so a request still waiting for the shell survives it.
    private var openRequest = OpenRequest()

    override fun onCreate(savedInstanceState: Bundle?) {
        val startMs = SystemClock.uptimeMillis()
        // Captured as a local: the cleanup lambda lives in the AppCore singleton for the
        // process, so reading applicationContext through this activity would retain the
        // destroyed activity (and its whole view hierarchy) until the next onCreate.
        val app = applicationContext
        // Snapshot the Docs library's file URIs while they exist: Rust's
        // sign-out teardown deletes the index before STUDENT_FORGOTTEN
        // reaches here, and the SAF files themselves are Kotlin's to clear
        // (DocsTeardown). Once per process, before any sign-out can run.
        DocsTeardown.watch()
        AppCore.onPlatformCleanup = { kind ->
            when (kind) {
                PlatformCleanup.RESCHEDULE_BACKGROUND_SYNC -> BackgroundSync.apply(app)
                PlatformCleanup.STUDENT_FORGOTTEN -> {
                    // Captured synchronously, not inside the launch below:
                    // the snapshot must be taken (and cleared) before the
                    // next student can save a file into the same folder.
                    DocsTeardown.clearForgotten(app)
                    AppScope.launch {
                        // Each step isolated, Throwable-wide: one step throwing (a
                        // native-load Error included) must not skip the rest, or the
                        // departed student's notifications, calendar entries, DND
                        // rule or widgets stay up with no later cleanup to clear
                        // them. Cancellation still cancels.
                        suspend fun step(what: String, block: suspend () -> Unit) {
                            try {
                                block()
                            } catch (e: kotlinx.coroutines.CancellationException) {
                                throw e
                            } catch (e: Throwable) {
                                runCatching { Log.warn("app", "forgotten cleanup $what failed: ${e::class.simpleName}") }
                            }
                        }
                        // Rust already reset live_updates/class_mode/calendar_sync; pull that
                        // into AppStore first, or a stale `true` here would let ClassMode
                        // re-create its DND rule for the student who just left.
                        step("settings") { Settings.refresh() }
                        step("live updates") { LiveUpdates.cancel(app) }
                        step("notifications") { BackgroundSync.cancelNotifications(app) }
                        step("calendar") { CalendarSync.remove(app) }
                        // Setting now off: removes the "In class" DND rule (and retries if
                        // removal fails, via its own alarm).
                        step("class mode") { ClassMode.refresh(app, "classmode.forgotten") }
                        step("widgets") { Widgets.refresh(app) }
                    }
                }
                PlatformCleanup.MAIL_SOURCES_CHANGED,
                PlatformCleanup.CLEAR_WEB_VIEW_COOKIES -> {}
            }
        }
        // Starts core-init off Main: .so load, settings.json and legacy SharedPreferences migration
        // all run there before AppStore flips out of AppPhase.Booting.
        AndroidPlatformServices.attachActivity(this)
        AppCore.start(applicationContext)
        // Another student can only sign in from the app's screens: followed from here on.
        AppScope.launch { attempt { coreFlow("account.follow") { core, f -> core.followAccount(f) } } }
        super.onCreate(savedInstanceState)
        // A same-process recreation (font scale, locale, Don't keep activities) is a new
        // instance of the same activity record: adopt the previous instance's OpenRequest,
        // or a request still waiting for the shell — a notification/shortcut open made during
        // boot or sign-in, an import landing — dies with the old instance, its intent extra
        // already consumed so nothing re-asks. A fresh task (savedInstanceState == null, e.g.
        // a launcher shortcut clearing the task) keeps its own, so the activity on its way
        // out cannot take the new one's request; after process death there is nothing to
        // adopt and the fresh intent below re-asks. The holder names no activity, so keeping
        // the last one process-wide retains nothing but the pending request itself.
        if (savedInstanceState != null) lastOpenRequest?.let { openRequest = it }
        lastOpenRequest = openRequest
        // Not guarded on savedInstanceState == null: a fresh notification, widget or shortcut
        // tap after process death recreates this activity with its saved state, and that open
        // must still land. opened() tells that fresh intent from a recreation replaying the
        // intent it already handled.
        opened(intent)
        // Same distinction for a shared/opened file: a fresh SEND/VIEW after process death
        // recreates this activity with saved state and must still import (guarding on
        // savedInstanceState == null silently dropped that share), while a Recents replay of
        // the original share (FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) must not import it again —
        // resumeStagedImports below finishes whatever that share had staged. A same-process
        // recreation is handed the very intent object received() already consumed, so it
        // finds nothing left to import.
        if (((intent?.flags ?: 0) and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) == 0) received(intent)
        // A previous process may have died with a shared file staged but not yet in Docs (its
        // URI grant died with it; the staged bytes did not). Finish those now, toast only —
        // never navigate: that share is long past, wherever the student is headed now. Safe on
        // every recreation: files a live import in this process owns are skipped.
        // Weakly held: the sweep can wait on the downloads lock or the folder prompt, and
        // the process-wide scope must not retain a destroyed activity (and its view
        // hierarchy) for that whole wait just to post its toast. If this instance is gone
        // by then, the toast goes straight out — a recreated activity's ToastHost collects
        // it; posting to the dead instance's decorView would have dropped it instead.
        val activityRef = WeakReference(this)
        AppScope.launch {
            attempt { Docs.resumeStagedImports(app) }
                .onSuccess { added ->
                    if (added > 0) {
                        val toast = {
                            showToast(
                                if (added == 1) "Added 1 file to Docs" else "Added $added files to Docs",
                                "A file shared earlier finished adding.",
                                tone = ToastTone.Success,
                            )
                        }
                        // Posted while this instance lives, as before: on a cold start the
                        // sweep can finish before ToastHost starts collecting, and a toast
                        // emitted then would be dropped.
                        val decor = activityRef.get()?.window?.decorView
                        if (decor != null) decor.post { toast() } else toast()
                    }
                }
                .onFailure { Log.warn("docs", "staged import resume failed: ${it::class.simpleName}") }
        }
        // Defer non-critical startup work until after the first frame so cold start stays lean.
        // Not gated on savedInstanceState == null: that is activity-fresh, not process-fresh,
        // so a Recents return after process death (saved state present, new process) skipped
        // the update check, the debug trigger and the splash-icon sync for that whole process.
        // Each guards itself once-per-process (PlayUpdate.checked, registerDebugTrigger's
        // claim) or is idempotent (syncAppIconSplash), so a same-process recreation is a no-op.
        window.decorView.post {
            // Keeps the background job in step with the settings (an update can drop it).
            AppScope.launch {
                offMain("app", "background sync schedule") {
                    Settings.ensureLoaded(app)
                    BackgroundSync.apply(app)
                }
            }
            BackgroundSync.registerDebugTrigger(applicationContext)
            PlayUpdate.check(this)
            // An icon picked before the splash followed it. Weakly held, as the resume
            // sweep above: the icon read is off-main, and a destroyed instance needs no
            // splash sync — the next onCreate re-runs it.
            AppScope.launch {
                val icon = currentAppIcon(app)
                activityRef.get()?.let { syncAppIconSplash(it, splashStyleOf(icon)) }
            }
        }
        // Before the first frame (Android 15 is edge-to-edge anyway); the bars' icons follow the theme below.
        SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT).let { enableEdgeToEdge(it, it) }
        setContent {
            val hostActions = remember(this) { AndroidHostAppActions(this) }
            val s = Settings.current
            val dark = when (s.themeMode) {
                ThemeMode.SYSTEM -> isSystemInDarkTheme()
                ThemeMode.LIGHT -> false
                ThemeMode.DARK -> true
            }
            // Transparent bars whose icons follow the theme (the activity handles uiMode itself).
            DisposableEffect(dark) {
                val style = SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT) { dark }
                enableEdgeToEdge(style, style)
                onDispose {}
            }
            val choice = s.colorChoice
            val designConfig = remember(s.designConfig) { DesignConfig.decode(s.designConfig) }
            AppTheme(
                dark = dark,
                palette = if (choice == Settings.WALLPAPER) null else Palette.entries.firstOrNull { it.name == choice } ?: Palette.Default,
                pureBlack = s.pureBlack,
                fontRes = hostActions.appFontRes,
                designConfig = designConfig,
                registry = appThemeRegistry,
            ) {
                // Every phone lays out as a 412 dp wide one, within 15% of its own display size;
                // the font size stays the user's, and tablets keep their own density.
                val config = LocalConfiguration.current
                val own = LocalDensity.current
                // Settings → Appearance → Display size scales that, or (System) leaves the phone's own.
                val density = remember(own, config.smallestScreenWidthDp, s.displaySize) {
                    val fitted = if (config.smallestScreenWidthDp >= 600) own.density else (own.density * config.smallestScreenWidthDp / 412f).coerceIn(own.density * 0.85f, own.density * 1.15f)
                    // Clamped: settings.json can be restored from another build's backup, and a
                    // non-positive or absurd percent would make Density throw / lay out unusably.
                    if (s.displaySize == 0) own else Density(fitted * s.displaySize.coerceIn(50, 200) / 100f, own.fontScale)
                }
                CompositionLocalProvider(
                    LocalHostAppActions provides hostActions,
                    LocalOpenRequest provides openRequest,
                    LocalDensity provides density,
                ) {
                    App()
                }
            }
        }
        if (Build.VERSION.SDK_INT >= 31) {
            // The splash stays until the first screen is ready, so it never gives way to an empty
            // window; past a second, the app's own loading state takes over.
            val content = findViewById<View>(android.R.id.content)
            val holdSplash = object : ViewTreeObserver.OnPreDrawListener {
                override fun onPreDraw(): Boolean {
                    val phase = AppStore.view.phase
                    val loading = phase is AppPhase.Booting || phase is AppPhase.LoadingAccount
                    if (loading && SystemClock.uptimeMillis() - startMs < SPLASH_HOLD_MS) return false
                    content.viewTreeObserver.removeOnPreDrawListener(this)
                    return true
                }
            }
            content.viewTreeObserver.addOnPreDrawListener(holdSplash)
            // onPreDraw only runs when something redraws: a static booting screen would
            // otherwise hold the splash past the cap indefinitely. Force the redraw that
            // lets the listener above release it (a no-op once it already has).
            content.postDelayed({ content.invalidate() }, SPLASH_HOLD_MS)
            splashScreen.setOnExitAnimationListener(::openSplash)
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        // A Recents relaunch re-delivering the original intent (marked
        // FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY, extras intact in the system's copy) is not a
        // fresh delivery: that open/share was already handled when it first arrived, and
        // handling it again would re-open its screen or re-import its files. Fresh
        // notification, widget, shortcut and share intents never carry the flag. The
        // onCreate path makes the same distinction; getIntent() keeps the consumed intent.
        if (intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return
        // The live path for every re-entry now that the manifest declares singleTask and
        // internal senders carry FLAG_ACTIVITY_SINGLE_TOP: the running instance is reused
        // and the requested screen opens on its existing nav stack, instead of the activity
        // being finished/recreated (internal CLEAR_TOP) or duplicated (external senders).
        // Keep getIntent() current, so a later recreation is handed this intent, not the
        // stale one the activity was first created with. opened() consumes its "open" extra,
        // so that recreation does not open the screen a second time.
        setIntent(intent)
        opened(intent)
        received(intent)
    }

    private fun received(intent: Intent?) {
        // This activity is exported, so the extras are whatever another app put there.
        // IntentCompat gives the typed API 34+ overloads (it avoids the API 33 ones) and a
        // type check below that, but reading the extra still unparcels it: a malformed or
        // unknown-class parcelable throws BadParcelableException on every API, and a
        // wrong-type EXTRA_STREAM throws ClassCastException (not an ArrayList at all, or —
        // API 33 and below, where IntentCompat does not check list elements — a list of
        // non-Uri entries, which would otherwise ClassCast in importable() below). A
        // hostile or buggy sender must get a toast, not crash the app on launch/share.
        // Only another app's content URIs may import (see the importable filter below for
        // why); judged here too, so a ClipData fallback can tell a usable extra from one
        // that merely exists.
        val own = packageName.lowercase()
        fun importable(uri: Uri): Boolean {
            val authority = uri.authority?.lowercase()
            val host = uri.host?.lowercase()
            return uri.scheme == "content" &&
                authority != own && authority?.startsWith("$own.") != true &&
                host != own && host?.startsWith("$own.") != true
        }
        var unreadable: Exception? = null
        val fromExtra: List<*> = try {
            when (intent?.action) {
                Intent.ACTION_VIEW -> listOfNotNull(intent.data)
                Intent.ACTION_SEND -> listOfNotNull(IntentCompat.getParcelableExtra(intent, Intent.EXTRA_STREAM, Uri::class.java))
                Intent.ACTION_SEND_MULTIPLE -> IntentCompat.getParcelableArrayListExtra(intent, Intent.EXTRA_STREAM, Uri::class.java).orEmpty()
                else -> return
            }
        } catch (e: BadParcelableException) {
            unreadable = e
            emptyList<Uri>()
        } catch (e: ClassCastException) {
            unreadable = e
            emptyList<Uri>()
        }
        // Some senders carry the files only in ClipData (which is also where the read
        // grant rides); without this fallback that share silently imported nothing. The
        // fallback must also rescue a share whose extra exists but cannot import — an
        // old sender's file:// EXTRA_STREAM beside a granted content:// ClipData, or an
        // extra too malformed to read at all — or the student picks this app and the
        // valid file is silently refused (file://) or toasted as malformed. ClipData is
        // a separate intent field, so it stays readable when the extras bundle is not.
        // A usable extra still wins outright: senders mirror it into ClipData, sometimes
        // under a different URI spelling of the same file, and importing both spellings
        // would land the file in Docs twice. Same importable() filter applies to either
        // source, so this widens no trust.
        val clipUris = intent?.clipData?.let { clip ->
            (0 until clip.itemCount).mapNotNull { clip.getItemAt(it)?.uri }
        }.orEmpty()
        val shared: List<*> = when {
            fromExtra.any { it is Uri && importable(it) } -> fromExtra
            clipUris.isNotEmpty() -> clipUris
            unreadable != null -> {
                // Consume before toasting: a same-process recreation is handed this intent
                // object again, and its extras still cannot be read (or removed) — clearing
                // the action is what stops the malformed-share toast repeating per recreation.
                intent?.action = null
                malformedShare(unreadable)
                return
            }
            else -> fromExtra
        }
        // Consume the share from the intent object: a same-process recreation (config
        // change outside the manifest's configChanges, Don't keep activities) is handed
        // this very object, and must not import the files a second time. The URI read
        // grant is recorded by the system against this delivery, not these fields, so
        // clearing them does not revoke it; nothing else reads this activity's intent.
        val action = intent?.action
        // The VIEW/ClipData paths above never read the extras, so a malformed parcelable
        // extra elsewhere in the bundle (which opened() already refused to honour) is
        // still parcelled here: removeExtra unparcels the bundle and would throw
        // BadParcelableException uncaught, crashing on a valid file. The action/data/clip
        // clearing below is the consumption that stops a replay; the file still imports.
        try {
            intent?.removeExtra(Intent.EXTRA_STREAM)
        } catch (e: BadParcelableException) {
            Log.warn("docs", "shared extras unreadable: ${e::class.simpleName}")
        }
        intent?.data = null
        intent?.clipData = null
        // The action goes too: a same-process recreation re-runs received() on this object,
        // and with the action left in place an empty share below would toast a second time.
        intent?.action = null
        // Safe cast per element, for the unchecked-list case above: wrong-type entries are
        // dropped here and counted as failed below, like ineligible URIs in a mixed batch,
        // so the valid files in the same SEND_MULTIPLE still import. The same URI listed
        // twice (a sender duplicating its extra into ClipData is handled above; a batch
        // repeating one file) imports once, and the duplicate leaves the total entirely
        // rather than counting as a failure.
        val uris = shared.filterIsInstance<Uri>().distinct()
        val malformed = shared.size - shared.filterIsInstance<Uri>().size
        val total = malformed + uris.size
        if (uris.isEmpty()) {
            // A SEND/SEND_MULTIPLE carrying no file at all is a sender bug the student
            // picked this app for: say so instead of silently doing nothing. VIEW stays
            // silent — the launcher shortcuts are VIEW intents with no data.
            if (malformed > 0 || action == Intent.ACTION_SEND || action == Intent.ACTION_SEND_MULTIPLE) {
                malformedShare(null)
            }
            return
        }
        // Only another app's content URIs: a file:// path could point into the app's own files.
        // Never our own providers' URIs either: this activity is exported, so any app can send an
        // explicit SEND/VIEW naming e.g. content://<package>.logs/docs/<file> (the FileProvider
        // roots in log_paths.xml: cache/share/ and files/docs/; raw cache/logs is not a root).
        // Same-UID reads need no URI grant, so importing one would copy a private
        // doc/share file (incl. a staged log export) into the download folder and Docs,
        // outside the sandbox — and a staged PDF or image passes Docs.import's type check.
        // Docs.import rejects these too; refusing here keeps the attempt silent, like file://.
        // Authority and host both, lowercased: userinfo/port tricks hide in one or the other
        // (importable() above, shared with the ClipData fallback).
        val importableUris = uris.filter(::importable)
        // Nothing importable (only file:// or our own providers): refuse silently, as before,
        // rather than toasting a count that confirms the attempt was seen. In a mixed batch the
        // ineligible files just count towards the failed total below, with no reason given.
        if (importableUris.isEmpty()) {
            if (malformed > 0) malformedShare(null)
            return
        }
        // Bounded batch: this activity is exported, so any app can explicit-SEND a huge
        // SEND_MULTIPLE of its own content URIs with no user interaction; uncapped, each
        // file stages up to 50 MB and lands in Docs/Downloads, filling the disk. Files past
        // the cap count as failed with the reason named in the summary toast.
        val eligible = importableUris.take(MAX_SHARED_FILES)
        val overCap = importableUris.size - eligible.size
        // Files shared into MITAOE Mate are kept in Docs, like ones picked there. An explicit
        // intent bypasses the manifest's MIME filter, so Docs.stageImport re-validates each type
        // (spreadsheets, PDF, images only) before copying anything.
        // The screen the student is on as the share arrives (null: no shell up yet, a cold
        // start). The import landing in Docs is conditional on still being there: staging,
        // the folder prompt and saving can take long enough for the student to move on, and a
        // completion must not yank them back from wherever they went meanwhile.
        val expectedTop = openRequest.currentTopKey
        // When the share arrived, on OpenRequest's monotonic clock: with no shell up
        // (expectedTop null) there is no screen to still be on, so freshness is the only
        // guard against a late landing — and it must be judged from the share, not from
        // the request made when the first file lands, which is fresh by construction
        // however long staging, core start or the folder prompt took.
        val sharedAtMs = System.nanoTime() / 1_000_000
        // Locals, not this activity: saving can wait indefinitely on the folder prompt,
        // and the import must not retain a destroyed activity for that whole wait.
        val app = applicationContext
        val requests = openRequest
        AppScope.launch {
            var added = 0
            var tooLarge = 0
            var unsupported = 0
            var failed = uris.size - eligible.size + malformed
            fun countFailure(e: Throwable) {
                failed++
                when (e) {
                    is DocImportTooLargeException -> tooLarge++
                    is DocImportUnsupportedException -> unsupported++
                }
                Log.warn("docs", "shared import failed: ${e::class.simpleName}")
            }
            // Stage every file's bytes first, a few at a time: the share's read grant is
            // temporary and dies with the process, so no file may wait behind the rest of the
            // batch, the folder prompt or core start before its bytes are secured. Saving the
            // staged copies into Docs happens one at a time, in share order, as each staging
            // copy lands — staging the rest carries on meanwhile, including while saving waits
            // on the folder prompt. Each result is counted: one bad file (unsupported, too
            // large, unreadable) must not lose the rest of a SEND_MULTIPLE batch, and one
            // summary toast reports the count — per-file toasts would mostly be dropped.
            val staging = Semaphore(3)
            coroutineScope {
                val staged = eligible.map { uri ->
                    async {
                        staging.withPermit {
                            attempt { Docs.stageImport(app, uri) }
                        }
                    }
                }
                for (deferred in staged) {
                    val result = deferred.await()
                    result.onFailure { countFailure(it) }
                    val file = result.getOrNull() ?: continue
                    attempt { flow("docs.shared") { f -> Docs.importStaged(app, file, f) } }
                        .onSuccess {
                            // Land in Docs as soon as the first file does, if the student is
                            // still where the share found them; the rest appear there as they
                            // import. If they moved on, the request is dropped by the shell — a
                            // single file gets its success toast instead, a batch its summary.
                            // A cold-start share (no shell when it arrived) has no such
                            // screen: it lands only while the share itself is still fresh.
                            // Past that, the shell has long since appeared and the student
                            // may be anywhere in it, so a landing would yank them to Docs
                            // for a share they made minutes ago; toast instead, as a drop
                            // would. A share that found the student on a screen needs no
                            // such bound — still being there is its own guard, however
                            // long the import took.
                            if (added == 0) {
                                if (expectedTop == null &&
                                    System.nanoTime() / 1_000_000 - sharedAtMs > OpenRequest.IMPORT_TTL_MS
                                ) {
                                    if (total == 1) showToast(
                                        "Added to Docs",
                                        "The shared file is in Docs.",
                                        tone = ToastTone.Success,
                                    )
                                } else {
                                    requests.requestIfStillOn(
                                        "docs",
                                        expectedTop,
                                        droppedTitle = if (total == 1) "Added to Docs" else null,
                                        droppedBody = if (total == 1) "The shared file is in Docs." else null,
                                    )
                                }
                            }
                            added++
                        }
                        .onFailure { countFailure(it) }
                }
            }
            if (total == 1) {
                // The single-file toasts, unchanged.
                when {
                    tooLarge == 1 -> showToast("File too large", "Shared files up to 50 MB can be added to Docs.", tone = ToastTone.Error)
                    unsupported == 1 -> showToast("Unsupported file type", "Only spreadsheets, PDFs and images can be added to Docs.", tone = ToastTone.Error)
                    failed == 1 -> showToast("Couldn't add that file", "Please try another file.", tone = ToastTone.Error)
                }
            } else if (failed == 0) {
                showToast("Added $added files to Docs", "All the shared files were added.", tone = ToastTone.Success)
            } else {
                val reasons = buildList {
                    if (tooLarge > 0) add("$tooLarge too large (over 50 MB)")
                    if (unsupported > 0) add(if (unsupported == 1) "1 unsupported type" else "$unsupported unsupported types")
                    if (overCap > 0) add("$overCap over the $MAX_SHARED_FILES-file limit")
                    val other = failed - tooLarge - unsupported - overCap
                    if (other > 0) add(if (other == 1) "1 for another reason" else "$other for other reasons")
                }.joinToString(", ")
                if (added > 0) {
                    showToast("Added $added of $total files to Docs", "$failed couldn't be added: $reasons.", tone = ToastTone.Warning)
                } else {
                    showToast("Couldn't add those files", "None of the $total shared files could be added: $reasons.", tone = ToastTone.Error)
                }
            }
        }
    }

    /** A share whose extras could not even be read: same toast as a single bad file. */
    private fun malformedShare(e: Exception?) {
        Log.warn("docs", "shared import failed: ${e?.let { it::class.simpleName } ?: "wrong-type extra"}")
        // Posted, not shown directly: on a cold start received() runs before setContent,
        // and a toast emitted before ToastHost starts collecting would be dropped.
        window.decorView.post {
            showToast("Couldn't add that file", "Please try another file.", tone = ToastTone.Error)
        }
    }

    /**
     * Opens the screen an outside intent asked for, once per delivery. A recreated activity's
     * intent may be the one the previous instance already handled: re-opening it would yank
     * the student back to that screen (the shell pops the restored nav stack to it) on every
     * recreation. A fresh delivery is never dropped, including one that recreates the
     * activity after process death, so this cannot simply guard on savedInstanceState — the
     * two cases are told apart instead:
     *
     * - Same-process recreation (a config change outside the manifest's configChanges, e.g.
     *   font scale or locale, or Don't keep activities): the recreated activity is handed the
     *   very intent object the previous instance got, so consuming the extra below leaves
     *   nothing to replay.
     * - A Recents relaunch: the system re-delivers its own copy of the original intent, extra
     *   intact, but marks the launch FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY. That flag alone
     *   refuses the replay, saved state or not — a finished activity relaunched from Recents
     *   has no saved state, and gating on it re-opened the original screen there. A fresh
     *   notification, widget or shortcut intent carries no such flag, even when it recreates
     *   the activity with saved state, so it still opens its screen — also when it names the
     *   same screen as the intent handled before the process died.
     */
    private fun opened(intent: Intent?) {
        if (intent == null) return
        // Reading any extra unparcels the whole extras bundle, so a malformed parcelable
        // extra (e.g. a hostile EXTRA_STREAM) throws here, before received() ever runs —
        // opened() is called first in both onCreate and onNewIntent. No open request is
        // honoured from such an intent; received() toasts about the bad share itself.
        val open = try {
            intent.getStringExtra(OPEN)
        } catch (e: BadParcelableException) {
            Log.warn("app", "open extra unreadable: ${e::class.simpleName}")
            return
        } catch (e: ClassCastException) {
            Log.warn("app", "open extra unreadable: ${e::class.simpleName}")
            return
        } ?: return
        // Consume before anything else, allowlisted or not: this intent object is what a
        // same-process recreation is handed again, and it must not open a screen twice.
        intent.removeExtra(OPEN)
        if (intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return
        // This activity is exported, so any app can send this extra, not just our shortcuts,
        // widgets and notifications: only allowlisted non-developer screens (externallyOpenable)
        // may be opened from outside. The Inspector stays internal, debuggable-only navigation.
        if (externallyOpenable(open)) openRequest.request(open)
    }

    companion object {
        const val OPEN = "open"
        const val OPEN_INBOX = "inbox"
        private const val SPLASH_HOLD_MS = 1000L

        /** The last instance's request holder, for a same-process recreation to adopt (onCreate). */
        private var lastOpenRequest: OpenRequest? = null

        /**
         * Most files one share intent may import (see received): bounds a hostile or buggy
         * sender's batch — each file stages up to 50 MB — while staying above a normal
         * photo/document share. Files past it count as failed, with the limit named.
         */
        private const val MAX_SHARED_FILES = 20
    }

    override fun onStart() {
        // Before super: the screens it starts read whether the app is on screen.
        Foreground.started()
        super.onStart()
        // Locals, not this activity: these refreshes can queue on their locks, and the
        // process-wide scope must not retain a destroyed instance while they wait.
        val app = applicationContext
        AppScope.launch { CalendarSync.sync(app) }
        AppScope.launch { LiveUpdates.refresh(app, "live.start") }
    }

    override fun onResume() {
        super.onResume()
        AndroidPlatformServices.attachActivity(this)
        PlayUpdate.resume(this)
    }

    override fun onDestroy() {
        AndroidPlatformServices.detachActivity(this)
        super.onDestroy()
    }

    override fun onStop() {
        super.onStop()
        Foreground.stopped()
        val app = applicationContext
        AppScope.launch { Widgets.refresh(app) }
        AppScope.launch { LiveUpdates.refresh(app, "live.leave") }
        AppScope.launch { ClassMode.refresh(app, "classmode.leave") }
    }
}
