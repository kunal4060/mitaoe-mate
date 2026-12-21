@file:OptIn(ExperimentalForeignApi::class, ExperimentalNativeApi::class)

package mitaoemate.data

import kotlin.concurrent.Volatile
import kotlin.experimental.ExperimentalNativeApi
import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.launch
import platform.Foundation.NSBundle
import platform.Foundation.NSFileManager
import platform.Foundation.NSFileType
import platform.Foundation.NSFileTypeRegular
import platform.UIKit.UIDevice
import mitaoemate.core.Core
import mitaoemate.core.DevConfig
import mitaoemate.core.InstallChannel
import mitaoemate.core.PlatformCleanup
import mitaoemate.core.PlatformConfig
import mitaoemate.core.TunableKey
import mitaoemate.core.obsInit
import mitaoemate.host.IosCookiePort
import mitaoemate.host.IosNetPort
import mitaoemate.host.IosSecretPort
import mitaoemate.host.IosSystemPort
import mitaoemate.observability.Inspector
import mitaoemate.observability.Log
import mitaoemate.observability.flow
import mitaoemate.platform.IosPlatformServices
import mitaoemate.platform.cacheDir
import mitaoemate.platform.deleteFileIfExists
import mitaoemate.platform.filesDir

actual object AppCore : CoreHolder() {
    /** The network port, for [Docs.download]; set before [await] returns. */
    @Volatile internal var net: IosNetPort? = null
        private set

    /** Call once on the main thread, as the app launches. */
    fun startIos() {
        // startOnce funnels a synchronous throw (install, Docs.init, launch) into
        // BootFailed instead of leaving the phase Booting with await() hanging.
        startOnce {
            Log.catchUncaught()
            IosPlatformServices.install()
            val system = IosSystemPort { kind ->
                // The avatar sweep must not skip cleanUp: a throw here would leave
                // the forgotten student's sync/live-updates/class-mode surfaces up.
                if (kind == PlatformCleanup.STUDENT_FORGOTTEN) {
                    runCatching { deleteAvatars() }
                        .onFailure { logWarnSafely("core", "avatar sweep failed: ${it::class.simpleName}") }
                }
                cleanUp(kind)
            }
            systemPort = system
            Inspector.attach(cacheDir)
            Docs.init()
            val device = UIDevice.currentDevice.model
            AppScope.launch(Dispatchers.IO) { boot(cacheDir) { open(device, system) } }
        }
    }

    private suspend fun open(device: String, system: IosSystemPort): Core {
        Settings.load(filesDir)
        obsInit(cacheDir)
        val debug = kotlin.native.Platform.isDebugBinary
        val s = Settings.current
        // Inspect Traffic is debuggable-and-unlocked only: a persisted true (set in a
        // debug build, then upgraded, or left on when Developer options were turned
        // off) must not route traffic via the system proxy while no Developer UI is
        // showing it as on.
        val port = IosNetPort(inspectTraffic = s.inspectTraffic && debug && s.developerEnabled)
        net = port
        val info = NSBundle.mainBundle.infoDictionary
        val appVersionCode = (info?.get("CFBundleVersion") as? String)?.toULongOrNull() ?: 0uL
        val appVersionName = (info?.get("CFBundleShortVersionString") as? String).orEmpty()
        // iOS has no decided distribution channel yet, so it must not claim
        // PLAY (that offered a Google Play update with no working opener) or
        // SIDELOAD/DEBUG (that offered an APK). UNAVAILABLE makes remote
        // config pause/explain honestly with no update destination until
        // distribution (App Store/TestFlight/other) is decided and wired.
        val installChannel = InstallChannel.UNAVAILABLE
        val config = PlatformConfig(
            // Debug builds allow Developer server overrides; never enabled in release.
            dev = DevConfig(s.tunable(TunableKey.SESSION_REUSE).toUInt(), s.tunable(TunableKey.VTOP_TIMEOUT).toUInt(), debug, clockShiftMin),
            deviceLabel = device,
            appVersionCode = appVersionCode,
            appVersionName = appVersionName,
            installChannel = installChannel,
        )
        // Construct and demo-gate the core before create() publishes it (setEvents +
        // AppStore.follow): Rust's first shell push must never carry a restored non-demo
        // account, and a failed sign-out must fail boot with the core unpublished. The net
        // port attaches only after the gate, so no websocket callback can reach it either.
        val created = flow("core_init") { id ->
            Core(id, filesDir, cacheDir, config, port, IosCookiePort, IosSecretPort, system)
        }
        created.enforceDemoOnlyAtBoot()
        port.attach(created)
        return create { _ -> created }
    }

    /**
     * Sweep minted avatar files from Documents on student-forgotten (Rust deletes the
     * saved one by its confined bare name; this also clears orphans). Only names the
     * savers mint — `avatar-<millis>.png|.webp`, mirroring Rust's `is_avatar_name` —
     * never a stored path and never a mere `avatar-` prefix.
     */
    private fun deleteAvatars() {
        NSFileManager.defaultManager.contentsOfDirectoryAtPath(filesDir, error = null).orEmpty()
            .filterIsInstance<String>()
            .filter { name ->
                // Exactly one minted suffix: stripping both let a student's own
                // "avatar-123.webp.png" through, and removeItemAtPath on a
                // directory deletes it recursively — so regular files only.
                val rest = name.removePrefix("avatar-")
                if (rest == name) return@filter false
                val millis = when {
                    rest.endsWith(".png") -> rest.removeSuffix(".png")
                    rest.endsWith(".webp") -> rest.removeSuffix(".webp")
                    else -> return@filter false
                }
                // <= 19 digits, mirroring Rust's is_avatar_name: a longer digit
                // run was never minted, so the file is the student's own.
                millis.isNotEmpty() && millis.length <= 19 && millis.all { it in '0'..'9' } &&
                    NSFileManager.defaultManager
                        .attributesOfItemAtPath("$filesDir/$name", error = null)
                        ?.get(NSFileType) == NSFileTypeRegular
            }
            .forEach { deleteFileIfExists(it) }
    }
}
