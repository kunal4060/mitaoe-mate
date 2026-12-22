package mitaoemate

import mitaoemate.data.offMain
import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import androidx.compose.runtime.*
import java.lang.ref.WeakReference
import com.google.android.gms.tasks.Task
import com.google.android.play.core.appupdate.AppUpdateInfo
import com.google.android.play.core.appupdate.AppUpdateManager
import com.google.android.play.core.appupdate.AppUpdateManagerFactory
import com.google.android.play.core.appupdate.AppUpdateOptions
import com.google.android.play.core.install.InstallState
import com.google.android.play.core.install.InstallStateUpdatedListener
import com.google.android.play.core.install.model.AppUpdateType
import com.google.android.play.core.install.model.InstallStatus
import com.google.android.play.core.install.model.UpdateAvailability
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull
import mitaoemate.data.AppScope
import mitaoemate.observability.Log
import mitaoemate.observability.flow
import mitaoemate.data.attempt

/**
 * Play's in-app updates, once per process: asks Play (5 s at most) whether a newer version is out
 * and acts on the release's update priority (set when it's uploaded, see `fastlane/Fastfile`):
 * 0–1 nothing; 2 the [pill] ("Update" starts the flexible flow); 3 Play's flexible dialog at once;
 * 4 Play's immediate flow at once, which can be closed; 5 [blocked], the app's own "update to keep
 * using" screen. A flexible download shows in the pill and ends in "Update ready". Installs not
 * from Play (debug, sideloaded) get an error or "not available" and stop quietly. Flow
 * `app.update_check`; log src `update`.
 */
object PlayUpdate {
    private var checked = false
    private var manager: AppUpdateManager? = null
    /** An immediate flow was started: on resume, one Play left half done is resumed. */
    private var immediate = false
    /** Developer's preview: Play isn't asked; "Update" walks the pill through a fake download. */
    private var preview = false

    var pill by mutableStateOf<UpdatePill?>(null)
        private set
    var blocked by mutableStateOf(false)
        private set

    private enum class Level { None, Ready, Resume, Pill, Flexible, Immediate, Block }

    fun check(activity: Activity) {
        if (checked) return
        checked = true
        val appContext = activity.applicationContext
        val activityRef = WeakReference(activity)
        AppScope.launch {
            // A manager that could not be created is not a check performed:
            // un-latch so the next activity's check asks again instead of
            // losing update prompts for the whole process.
            val created = offMain("app", "update manager") { AppUpdateManagerFactory.create(appContext) }
                ?: run { checked = false; return@launch }
            manager = created
            flow("app.update_check") { f ->
                val info = fresh(created, f)
                val available = info?.updateAvailability() == UpdateAvailability.UPDATE_AVAILABLE
                val priority = info?.updatePriority() ?: 0
                val flexible = info?.isUpdateTypeAllowed(AppUpdateType.FLEXIBLE) == true
                val immediateOk = info?.isUpdateTypeAllowed(AppUpdateType.IMMEDIATE) == true
                val level = when {
                    info == null -> Level.None
                    info.installStatus() == InstallStatus.DOWNLOADED -> Level.Ready
                    info.updateAvailability() == UpdateAvailability.DEVELOPER_TRIGGERED_UPDATE_IN_PROGRESS -> Level.Resume
                    !available || priority <= 1 -> Level.None
                    priority >= 5 -> Level.Block
                    priority == 4 && immediateOk -> Level.Immediate
                    // A 4 that Play won't run immediately asks as a 3 does.
                    priority >= 3 && flexible -> Level.Flexible
                    priority == 2 && flexible -> Level.Pill
                    else -> Level.None
                }
                Log.info(
                    "update", "checked", f,
                    mapOf(
                        "answered" to "${info != null}", "available" to "$available", "priority" to "$priority", "flexible" to "$flexible",
                        "immediate" to "$immediateOk", "status" to "${info?.installStatus()}", "level" to level.name.lowercase(),
                    ),
                )
                val host = activityRef.get()
                if (info == null || level == Level.None) {
                    manager = null
                    return@flow
                }
                // Only the dialog levels need the activity that asked. The
                // pill/blocked levels are process state: dropping them because
                // that activity rotated away during the Play call lost the
                // update prompt for the whole process (checked stays latched).
                // A dialog level with no live host un-latches instead, so the
                // next activity's check asks Play again and can show it.
                when (level) {
                    Level.None -> {}
                    Level.Ready -> pill = UpdatePill.Ready
                    Level.Pill -> pill = UpdatePill.Available
                    Level.Block -> blocked = true
                    Level.Flexible ->
                        if (host == null || host.isFinishing || host.isDestroyed) checked = false else startFlexible(host, created, info, f)
                    Level.Resume, Level.Immediate ->
                        if (host == null || host.isFinishing || host.isDestroyed) checked = false else startImmediate(host, created, info, f)
                }
            }
        }
    }

    /** From onResume: Play's guidance is to resume an immediate update it reports as left in progress. */
    /** One resume query at a time: onResume can repeat before Play answers. */
    private var resumeQuerying = false

    fun resume(activity: Activity) {
        val manager = manager?.takeIf { immediate } ?: return
        if (resumeQuerying) return
        resumeQuerying = true
        // Contained: appUpdateInfo (or listener registration) throwing
        // synchronously left resumeQuerying latched true, so no later
        // onResume ever asked Play again and a half-done immediate update
        // was never resumed for the process life.
        try {
            manager.appUpdateInfo
                .addOnSuccessListener { info ->
                    resumeQuerying = false
                    if (info.updateAvailability() == UpdateAvailability.DEVELOPER_TRIGGERED_UPDATE_IN_PROGRESS &&
                        !activity.isFinishing && !activity.isDestroyed
                    ) {
                        AppScope.launch { flow("app.update_resume") { f -> startImmediate(activity, manager, info, f) } }
                    }
                }
                .addOnFailureListener { resumeQuerying = false }
                .addOnCanceledListener { resumeQuerying = false }
        } catch (e: Throwable) {
            resumeQuerying = false
            Log.info("update", "resume query failed", fields = mapOf("error" to "${e::class.simpleName}"))
        }
    }

    fun update(activity: Activity) = AppScope.launch {
        flow("app.update") { f ->
            // Already downloading (or downloaded): a second tap registered a
            // second install listener and re-started the flow over the one
            // in flight (in preview, a second fake-download loop fighting
            // the first over the pill).
            if (pill is UpdatePill.Downloading || pill == UpdatePill.Ready) return@flow
            if (preview) {
                for (i in 0..20) { pill = UpdatePill.Downloading(i / 20f); delay(150) }
                pill = UpdatePill.Ready
                return@flow
            }
            val manager = manager ?: return@flow
            // Only a flexible flow Play still allows: starting one on stale
            // info (update withdrawn, type disallowed since the pill
            // showed) just failed in Play with the pill left promising an
            // update that cannot start.
            val info = fresh(manager, f)
            if (info != null && info.isUpdateTypeAllowed(AppUpdateType.FLEXIBLE)) {
                startFlexible(activity, manager, info, f)
            } else if (info != null && info.updateAvailability() != UpdateAvailability.UPDATE_AVAILABLE &&
                info.installStatus() != InstallStatus.DOWNLOADED
            ) {
                pill = null
            }
        }
    }

    fun restart() = AppScope.launch {
        flow("app.update_restart") { f ->
            Log.info("update", "restart", f, mapOf("preview" to "$preview"))
            if (preview) { pill = null; preview = false } else manager?.completeUpdate()
        }
    }

    fun dismiss() {
        pill = null
    }

    fun updateNow(activity: Activity) = AppScope.launch {
        flow("app.update_required") { f ->
            val manager = manager?.takeIf { !preview }
            val info = manager?.let { fresh(it, f) }
            if (manager != null && info?.isUpdateTypeAllowed(AppUpdateType.IMMEDIATE) == true) return@flow startImmediate(activity, manager, info, f)
            // The fresh() wait can outlive the activity (rotation): launching
            // the store from a destroyed host is at best a no-op and at
            // worst a crash; the blocked screen on the new instance asks
            // again. Preview state is left for that same reason.
            if (activity.isFinishing || activity.isDestroyed) {
                Log.info("update", "open store skipped: host gone", f)
                return@flow
            }
            Log.info("update", "open store", f, mapOf("preview" to "$preview"))
            val id = activity.packageName
            try {
                activity.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("market://details?id=$id")))
            } catch (_: ActivityNotFoundException) {
                runCatching {
                    // BROWSABLE, as in the generic opener: only a browser (or
                    // Play's verified app link) may take the https fallback.
                    activity.startActivity(
                        Intent(Intent.ACTION_VIEW, Uri.parse("https://play.google.com/store/apps/details?id=$id"))
                            .addCategory(Intent.CATEGORY_BROWSABLE),
                    )
                }.onFailure { e ->
                    Log.warn("update", "open store fallback failed: ${e::class.simpleName}", f)
                }
            }
            if (preview) { blocked = false; preview = false }
        }
    }

    fun preview(pill: UpdatePill?, blocked: Boolean = false) {
        preview = pill != null || blocked
        this.pill = pill
        this.blocked = blocked
        Log.info("update", "preview", fields = mapOf("pill" to "${pill?.let { it::class.simpleName }}", "blocked" to "$blocked"))
    }

    private suspend fun fresh(manager: AppUpdateManager, f: String): AppUpdateInfo? = attempt {
        withTimeoutOrNull(5_000) { manager.appUpdateInfo.await() }
    }.getOrElse { e ->
        Log.info("update", "play unavailable", f, mapOf("error" to "${e::class.simpleName}"))
        null
    }

    private fun startImmediate(activity: Activity, manager: AppUpdateManager, info: AppUpdateInfo, f: String) {
        // The fresh() wait can outlive the activity that asked (rotation
        // destroys without finishing): Play's flow needs a live host.
        if (activity.isFinishing || activity.isDestroyed) {
            Log.info("update", "flow skipped: host gone", f, mapOf("type" to "immediate"))
            return
        }
        immediate = true
        // Contained: a synchronous throw from Play escaped into the
        // caller's flow/AppScope handler with `immediate` already latched,
        // so every later resume queried for a flow that never started.
        try {
            manager.startUpdateFlow(info, activity, AppUpdateOptions.defaultOptions(AppUpdateType.IMMEDIATE))
                .addOnSuccessListener { Log.info("update", "flow answered", f, mapOf("type" to "immediate", "accepted" to "${it == Activity.RESULT_OK}")) }
                .addOnFailureListener { Log.info("update", "flow failed", f, mapOf("type" to "immediate", "error" to "${it::class.simpleName}")) }
        } catch (e: Throwable) {
            immediate = false
            Log.info("update", "flow failed", f, mapOf("type" to "immediate", "error" to "${e::class.simpleName}"))
        }
    }

    private fun startFlexible(activity: Activity, manager: AppUpdateManager, info: AppUpdateInfo, f: String) {
        if (activity.isFinishing || activity.isDestroyed) {
            Log.info("update", "flow skipped: host gone", f, mapOf("type" to "flexible"))
            return
        }
        val listener = object : InstallStateUpdatedListener {
            override fun onStateUpdate(state: InstallState) {
                when (val status = state.installStatus()) {
                    InstallStatus.PENDING, InstallStatus.DOWNLOADING ->
                        // Clamped: Play can report bytes past the total (or a
                        // negative count), and the pill draws this as a fraction.
                        pill = UpdatePill.Downloading(
                            (state.bytesDownloaded().toFloat() / state.totalBytesToDownload().coerceAtLeast(1)).coerceIn(0f, 1f),
                        )
                    InstallStatus.DOWNLOADED, InstallStatus.FAILED, InstallStatus.CANCELED -> {
                        manager.unregisterListener(this)
                        Log.info("update", "download ended", f, mapOf("status" to "$status"))
                        pill = if (status == InstallStatus.DOWNLOADED) UpdatePill.Ready else null
                    }
                    else -> {}
                }
            }
        }
        // Contained, as in startImmediate: a synchronous throw after
        // registerListener leaked the listener for the process life (every
        // later install state rewriting the pill) and escaped the caller.
        try {
            manager.registerListener(listener)
            manager.startUpdateFlow(info, activity, AppUpdateOptions.defaultOptions(AppUpdateType.FLEXIBLE))
                .addOnSuccessListener { result ->
                    Log.info("update", "flow answered", f, mapOf("type" to "flexible", "accepted" to "${result == Activity.RESULT_OK}"))
                    if (result != Activity.RESULT_OK) manager.unregisterListener(listener)
                }
                .addOnFailureListener {
                    Log.info("update", "flow failed", f, mapOf("type" to "flexible", "error" to "${it::class.simpleName}"))
                    manager.unregisterListener(listener)
                }
        } catch (e: Throwable) {
            runCatching { manager.unregisterListener(listener) }
            Log.info("update", "flow failed", f, mapOf("type" to "flexible", "error" to "${e::class.simpleName}"))
        }
    }
}

private suspend fun <T> Task<T>.await(): T = suspendCancellableCoroutine { c ->
    // Guarded resumes, as at the other suspendCancellableCoroutine sites: the
    // caller's 5 s timeout can settle this continuation before Play answers.
    // A cancelled Task fires neither success nor failure, so without
    // the canceled listener it hung until that timeout instead of failing at
    // once; IllegalStateException, not CancellationException, because the
    // Task's cancellation is not the caller's — fresh() must log it as Play
    // being unavailable, not silently cancel its own coroutine.
    addOnSuccessListener { if (c.isActive) c.resume(it) }
    addOnFailureListener { if (c.isActive) c.resumeWithException(it) }
    addOnCanceledListener { if (c.isActive) c.resumeWithException(IllegalStateException("play task cancelled")) }
}
