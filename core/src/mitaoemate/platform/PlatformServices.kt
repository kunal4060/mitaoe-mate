package mitaoemate.platform

import mitaoemate.data.PdfTable

enum class HapticKind {
    TICK,
    TOGGLE_ON,
    TOGGLE_OFF,
    CONFIRM,
    REJECT,
    THRESHOLD,
    LONG_PRESS,
    OPEN,
}

data class PlatformCapabilities(
    val dynamicWallpaper: Boolean,
    val liveUpdates: Boolean,
    val classMode: Boolean,
    val assistant: Boolean,
    val calendarSync: Boolean,
    val appIconChange: Boolean,
    val downloadFolderPicker: Boolean,
    val backgroundSync: Boolean,
    val httpEngineToggle: Boolean,
)

interface PlatformActions {
    val capabilities: PlatformCapabilities
    fun copyText(label: String, text: String): Boolean

    /**
     * Confined generic opener (see ExternalOpen.kt): https to a public host only,
     * never payment-like; every other scheme is refused. Remote-derived destinations
     * must additionally pass the caller's allowlist ([isTrustedRemoteConfigUrl]).
     */
    fun openUrl(url: String): Boolean

    /**
     * The one non-web hand-off: a strictly parsed tapped `mailto:`/`tel:` link
     * ([isSafeContactUrl]), for profile contact rows and the ERP WebView. Anything
     * else — headers/parameters smuggled into an ERP-printed address included — is
     * refused; the generic [openUrl] keeps refusing these schemes outright.
     */
    fun openContactUrl(url: String): Boolean = false
    fun canNotify(): Boolean
    fun shareText(title: String, text: String): Boolean

    /**
     * Shares only a file the app staged under its share root (or, on iOS, the
     * student's Docs folder), by plain path — never a URI, never a settings/cookie/
     * raw-log store. Android grants read on exactly that file via FileProvider.
     */
    fun shareFile(path: String, mime: String, title: String): Boolean
    fun shareFiles(paths: List<String>, mime: String, title: String): Boolean
    fun openFile(path: String, mime: String): Boolean
    fun haptic(kind: HapticKind)
}

interface PlatformPdf {
    fun write(name: String, title: String, lines: List<String>, tables: List<PdfTable>): String
    fun share(path: String)
    fun print(path: String)
    fun fileSize(path: String): Long
}

private val DefaultCapabilities = PlatformCapabilities(
    dynamicWallpaper = false,
    liveUpdates = false,
    classMode = false,
    assistant = false,
    calendarSync = false,
    appIconChange = false,
    downloadFolderPicker = false,
    backgroundSync = false,
    httpEngineToggle = false,
)

private object NoOpPlatformActions : PlatformActions {
    override val capabilities: PlatformCapabilities = DefaultCapabilities
    override fun copyText(label: String, text: String): Boolean = false
    override fun openUrl(url: String): Boolean = false
    override fun canNotify(): Boolean = false
    override fun shareText(title: String, text: String): Boolean = false
    override fun shareFile(path: String, mime: String, title: String): Boolean = false
    override fun shareFiles(paths: List<String>, mime: String, title: String): Boolean = false
    override fun openFile(path: String, mime: String): Boolean = false
    override fun haptic(kind: HapticKind) = Unit
}

private object NoOpPlatformPdf : PlatformPdf {
    override fun write(name: String, title: String, lines: List<String>, tables: List<PdfTable>): String =
        error("PlatformPdf is not installed")
    override fun share(path: String) = Unit
    override fun print(path: String) = Unit
    override fun fileSize(path: String): Long = 0L
}

/**
 * Process-wide registry of coarse platform services (installed at app start by the host shell).
 * Defaults to safe no-op implementations so unit tests run without platform setup.
 */
object Platform {
    // One ref for the pair: two refs let a reader observe the new actions with
    // the old (or no-op) pdf mid-install, and defaulted parameters let an
    // install(actions = …) call silently reset pdf to the no-op. Both services
    // are required, and they swap together.
    private val servicesRef =
        AtomicRef<Pair<PlatformActions, PlatformPdf>>(NoOpPlatformActions to NoOpPlatformPdf)

    val actions: PlatformActions get() = servicesRef.get().first
    val pdf: PlatformPdf get() = servicesRef.get().second

    fun install(actions: PlatformActions, pdf: PlatformPdf) {
        servicesRef.set(actions to pdf)
    }
}
