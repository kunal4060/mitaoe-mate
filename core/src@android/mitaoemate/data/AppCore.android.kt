package mitaoemate.data

import android.content.Context
import android.content.pm.ApplicationInfo
import android.os.Build
import java.io.File
import kotlin.concurrent.thread
import kotlinx.coroutines.runBlocking
import mitaoemate.core.Core
import mitaoemate.core.DevConfig
import mitaoemate.core.InstallChannel
import mitaoemate.core.PlatformCleanup
import mitaoemate.core.PlatformConfig
import mitaoemate.core.TunableKey
import mitaoemate.core.obsInit
import mitaoemate.host.AndroidNetPort
import mitaoemate.host.AndroidSecretPort
import mitaoemate.host.AndroidSystemPort
import mitaoemate.observability.Inspector
import mitaoemate.observability.Log
import mitaoemate.observability.StateDump
import mitaoemate.observability.flow
import mitaoemate.platform.AndroidPlatformServices

actual object AppCore : CoreHolder() {
    /** The network port, for [Docs.download]; set before [await] returns. */
    @Volatile internal var net: AndroidNetPort? = null
        private set

    fun start(context: Context) {
        // startOnce funnels a synchronous throw (install, Docs.init, thread spawn) into
        // BootFailed instead of leaving the phase Booting with await() hanging.
        startOnce {
            Log.catchUncaught()
            val app = context.applicationContext
            AndroidPlatformServices.install(app)
            val system = AndroidSystemPort(app) { kind ->
                // The avatar sweep must not skip cleanUp: a throw here would leave
                // the forgotten student's sync/live-updates/class-mode surfaces up.
                if (kind == PlatformCleanup.STUDENT_FORGOTTEN) {
                    runCatching { deleteAvatars(app.filesDir) }
                        .onFailure { logWarnSafely("core", "avatar sweep failed: ${it::class.simpleName}") }
                }
                cleanUp(kind)
            }
            systemPort = system
            Inspector.attach(app.cacheDir.path)
            StateDump.register(app, Settings::snapshot)
            Docs.init(app)
            // Cold-start .so load and settings.json stay off Main.
            thread(name = "core-init") { runBlocking { boot(app.cacheDir.path) { open(app, system) } } }
        }
    }

    /**
     * Sweep minted avatar files from filesDir on student-forgotten, as iOS does
     * (Rust deletes the saved one by its confined bare name; this also clears
     * orphans a crash between save and commit left behind). Only regular files
     * with exactly a minted name — `avatar-<millis>.webp|.png` — never a stored
     * path and never a mere `avatar-` prefix.
     */
    private fun deleteAvatars(filesDir: File) {
        filesDir.listFiles().orEmpty()
            .filter { file ->
                val rest = file.name.removePrefix("avatar-")
                if (rest == file.name) return@filter false
                val millis = when {
                    rest.endsWith(".webp") -> rest.removeSuffix(".webp")
                    rest.endsWith(".png") -> rest.removeSuffix(".png")
                    else -> return@filter false
                }
                // <= 19 digits, mirroring Rust's is_avatar_name: a longer digit
                // run was never minted, so the file is the student's own.
                file.isFile && millis.isNotEmpty() && millis.length <= 19 && millis.all { it in '0'..'9' }
            }
            .forEach { it.delete() }
    }

    private suspend fun open(app: Context, system: AndroidSystemPort): Core {
        Settings.load(app)
        ErpCookies.init(app.filesDir)
        obsInit(app.cacheDir.path)
        // Debuggable builds allow Developer server overrides; never enabled in release.
        val debuggable = app.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0
        val s = Settings.current
        // Inspect Traffic is debuggable-and-unlocked only: a persisted true (set in a
        // debug build, then upgraded, or left on when Developer options were turned
        // off) must not route traffic via the system proxy / user CAs while no
        // Developer UI is showing it as on.
        val inspectTraffic = s.inspectTraffic && debuggable && s.developerEnabled
        val engine = s.httpEngine && !inspectTraffic && Build.VERSION.SDK_INT >= 34
        // ERP hops are pinned to HttpURLConnection even on the HttpEngine stack
        // (ErpPinnedHttpClient); the log must not claim login rode Cronet.
        logInfoSafely("core", "http transport", fields = mapOf("stack" to if (engine) "httpengine+erp-urlencoded" else "urlconnection"))
        val net = AndroidNetPort(app, useHttpEngine = engine, inspectTraffic = inspectTraffic)
        this.net = net
        val packageInfo = runCatching { app.packageManager.getPackageInfo(app.packageName, 0) }.getOrNull()
        val appVersionCode = packageInfo?.let { info ->
            if (Build.VERSION.SDK_INT >= 28) info.longVersionCode else @Suppress("DEPRECATION") info.versionCode.toLong()
        }?.coerceAtLeast(0L)?.toULong() ?: 0uL
        val appVersionName = packageInfo?.versionName?.takeIf { it != "unspecified" }.orEmpty()
        val installChannel = if (debuggable) {
            InstallChannel.DEBUG
        } else {
            val installer = runCatching {
                if (Build.VERSION.SDK_INT >= 30) {
                    app.packageManager.getInstallSourceInfo(app.packageName).installingPackageName
                } else {
                    @Suppress("DEPRECATION")
                    app.packageManager.getInstallerPackageName(app.packageName)
                }
            }.getOrNull()
            if (installer == "com.android.vending") InstallChannel.PLAY else InstallChannel.SIDELOAD
        }
        val config = PlatformConfig(
            dev = DevConfig(s.tunable(TunableKey.SESSION_REUSE).toUInt(), s.tunable(TunableKey.ERP_TIMEOUT).toUInt(), debuggable, clockShiftMin),
            deviceLabel = if (Build.MODEL.startsWith(Build.MANUFACTURER, ignoreCase = true)) Build.MODEL else "${Build.MANUFACTURER} ${Build.MODEL}",
            appVersionCode = appVersionCode,
            appVersionName = appVersionName,
            installChannel = installChannel,
        )
        // Construct and demo-gate the core before create() publishes it (setEvents +
        // AppStore.follow): Rust's first shell push must never carry a restored non-demo
        // account, and a failed sign-out must fail boot with the core unpublished. The net
        // port attaches only after the gate, so no websocket callback can reach it either.
        val created = flow("core_init") { id ->
            Core(id, app.filesDir.path, app.cacheDir.path, config, net, ErpCookies, AndroidSecretPort, system)
        }
        created.enforceDemoOnlyAtBoot()
        net.attach(created)
        return create { _ -> created }
    }
}
