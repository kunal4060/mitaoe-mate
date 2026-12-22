package mitaoemate.features.vtop

import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import mitaoemate.core.WebSession

internal const val VTOP_LOG_SRC = "ui.vtop"

internal data class VtopPage(val url: String, val title: String, val section: String = "")

/** Where the web view's main frame actually is, for the toolbar: never assumed to be ERP. */
internal data class VtopAddress(val host: String, val secure: Boolean, val erp: Boolean)

/**
 * The address a toolbar may honestly show for [url], or null before any page (or for a page with
 * no host, such as `about:blank`). Userinfo is stripped, so `https://mitaoe…@evil.example` reads
 * as the host it really is; a non-default port stays visible and is never ERP.
 */
internal fun vtopAddress(url: String?): VtopAddress? {
    if (url.isNullOrEmpty()) return null
    val schemeEnd = url.indexOf("://")
    if (schemeEnd <= 0) return null
    val scheme = url.substring(0, schemeEnd).lowercase()
    if (scheme != "https" && scheme != "http") return null
    // A backslash ends the authority in a browser, so "https://evil.example\@erp…"
    // is evil.example's page, never ERP's, however the "@" tail reads.
    val authority = url.substring(schemeEnd + 3).substringBefore('/').substringBefore('\\')
        .substringBefore('?').substringBefore('#')
    val hostPort = authority.substringAfterLast('@')
    if (hostPort.isEmpty()) return null
    // A port, when written, must be a real one: "[::1]443" and "host:abc" are
    // malformed authorities, not a host with the suffix quietly dropped or kept.
    fun strictPort(text: String): Int? =
        text.takeIf { it.isNotEmpty() && it.all { c -> c in '0'..'9' } }
            ?.toIntOrNull()?.takeIf { it in 1..65535 }
    val host: String
    val port: Int?
    if (hostPort.startsWith('[')) {
        val close = hostPort.indexOf(']')
        if (close < 0) return null
        val inside = hostPort.substring(1, close)
        if (':' !in inside || inside.any { it !in '0'..'9' && it !in 'a'..'f' && it !in 'A'..'F' && it != ':' && it != '.' }) return null
        host = hostPort.substring(0, close + 1)
        val suffix = hostPort.substring(close + 1)
        port = if (suffix.isEmpty()) null else strictPort(suffix.removePrefix(":")) ?: return null
        if (suffix.isNotEmpty() && !suffix.startsWith(':')) return null
    } else {
        val colon = hostPort.lastIndexOf(':')
        if (colon >= 0) {
            port = strictPort(hostPort.substring(colon + 1)) ?: return null
            host = hostPort.substring(0, colon)
        } else {
            host = hostPort
            port = null
        }
        if ('[' in host || ']' in host || ':' in host) return null
    }
    if (host.isEmpty() || host.any { it.code <= 0x20 || it.code == 0x7F }) return null
    val defaultPort = if (scheme == "https") 443 else 80
    val shown = if (port != null && port != defaultPort) "${host.lowercase()}:$port" else host.lowercase()
    val erp = scheme == "https" && host.lowercase() == VtopScripts.ORIGIN.substringAfter("://") && (port == null || port == 443)
    return VtopAddress(shown, secure = scheme == "https", erp = erp)
}

/**
 * Platform-neutral controller for the in-app ERP browser: Android's `VtopBrowser` (`WebView`) and
 * iOS's `VtopIosBrowser` (`WKWebView`).
 */
@Stable
internal interface VtopBrowserController {
    val progress: Int
    val pageLoading: Boolean
    val busy: Boolean
    val hasContent: Boolean
    val error: String?
    val page: VtopPage?
    /** The main frame's current address; a redirect can take it off ERP (a payment gateway, say). */
    val address: VtopAddress?
    val canStepBack: Boolean
    val reloading: Boolean

    var flow: String?
    var dark: Boolean
    var compact: Boolean
    var desktop: Boolean
    var onVisit: (VtopPage) -> Unit
    var onPull: (Float) -> Unit
    var onPullEnd: (Float) -> Unit

    fun open(session: WebSession)
    fun home(reload: Boolean = false)
    fun reload()
    fun back(done: (Boolean) -> Unit)
    fun pages(done: (List<VtopPage>) -> Unit)
    fun openMenu(url: String)
    fun applyPreferences()
    fun destroy()
}

/** Platform-neutral handle to the ERP static asset cache. */
internal interface VtopAssetCache {
    fun bytes(): Long
    fun clear()
}

@Composable
internal expect fun rememberVtopBrowserController(
    onLoginPage: () -> Unit,
    onAuthenticated: () -> Unit,
    onLost: (flow: String) -> Unit,
): VtopBrowserController

@Composable
internal expect fun rememberVtopAssetCache(): VtopAssetCache

/**
 * Steps back through ERP pages while [enabled] is true; otherwise lets the platform close the
 * screen. Returns the callback for the toolbar's back arrow: on Android it always closes the
 * screen, on iOS (no back button) it steps back first.
 */
@Composable
internal expect fun rememberVtopBackHandler(
    enabled: Boolean,
    onStepBack: (onUnhandled: () -> Unit) -> Unit,
): () -> Unit

@Composable
internal expect fun VtopWebSurface(
    state: VtopWebState,
    controller: VtopBrowserController,
    background: Color,
    onViewAttached: (generation: Int) -> Unit,
    modifier: Modifier = Modifier,
)

/** A URL for logs: its path only, never the query (ERP puts tokens there). */
internal fun vtopUrlPath(url: String): String {
    if (url.isEmpty()) return ""
    val withoutQuery = url.substringBefore('#').substringBefore('?')
    val schemeEnd = withoutQuery.indexOf("://")
    if (schemeEnd >= 0) {
        // A backslash ends the authority and separates path segments in a
        // browser, so "https://erp\xrazorpayx" is the path "/xrazorpayx":
        // judging only from the first '/' returned no path at all there and
        // the payment scan missed the gateway token in that segment.
        val pathStart = withoutQuery.substring(schemeEnd + 3)
            .indexOfFirst { it == '/' || it == '\\' }
            .let { if (it >= 0) schemeEnd + 3 + it else -1 }
        return if (pathStart >= 0) withoutQuery.substring(pathStart).replace('\\', '/') else ""
    }
    return withoutQuery
}

/** Pure-Kotlin decimal byte formatter (`0 B`, `1.5 KB`, `3.4 MB`, `1.2 GB`). */
internal fun formatBytes(bytes: Long): String {
    val b = bytes.coerceAtLeast(0L)
    if (b < 1_000L) return "$b B"
    val units = arrayOf("KB", "MB", "GB", "TB")
    var scaled = b
    var unitIdx = -1
    while (scaled >= 1_000_000L && unitIdx < units.lastIndex - 1) {
        scaled /= 1_000L
        unitIdx++
    }
    val tenths = (scaled + 50L) / 100L
    // The band just under a unit boundary rounds up to 1000 of the smaller
    // unit (999,950 B -> "1000 KB"); promote it to 1 of the next unit.
    if (tenths >= 10_000L && unitIdx + 1 < units.lastIndex) return "1 ${units[unitIdx + 2]}"
    val unit = units[unitIdx + 1]
    val whole = tenths / 10L
    val frac = tenths % 10L
    return if (whole >= 100L || frac == 0L) "$whole $unit" else "$whole.$frac $unit"
}

private const val VTOP_UNAVAILABLE_MESSAGE =
    "ERP isn't responding right now. This is on ERP's side, not your connection. Try again in a few minutes."

/** Message for a main-frame WebView load failure: timeouts and errors on an online device point to ERP. */
internal fun vtopLoadErrorMessage(timedOut: Boolean, online: Boolean): String =
    if (timedOut || online) VTOP_UNAVAILABLE_MESSAGE
    else "Couldn't load ERP. Check your internet connection and try again."

/** Message for a main-frame WebView HTTP error status (`502`–`504` are ERP outages). */
internal fun vtopHttpErrorMessage(status: Int): String =
    if (status in 502..504) VTOP_UNAVAILABLE_MESSAGE
    else "ERP had a problem loading this page. Try going back to Home."
