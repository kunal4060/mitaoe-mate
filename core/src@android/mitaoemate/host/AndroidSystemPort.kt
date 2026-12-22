package mitaoemate.host

import android.content.Context
import android.content.Intent
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.Uri
import java.security.KeyStore
import mitaoemate.core.SystemPort
import mitaoemate.core.PlatformCleanup
import mitaoemate.core.ProofConnectivity
import mitaoemate.data.VtopCookies
import mitaoemate.observability.Log
import mitaoemate.platform.safeExternalHost

/**
 * Android OS integration port ([SystemPort]): opens URLs in the browser, reads active network
 * capabilities, exports system CA trust roots for TLSNotary proofs, and handles platform cleanup
 * hooks requested by Rust. Never throws across FFI.
 */
class AndroidSystemPort(
    private val context: Context,
    private val onCleanup: (PlatformCleanup) -> Unit = {},
) : SystemPort {
    override fun openUrl(url: String) {
        // Rust asks for exactly one destination: the Gmail OAuth consent page
        // (gmail.rs AUTH). This is a programmatic, remote-adjacent opener, so it is
        // allowlisted to that host — https only, never payment-like, no other scheme
        // or host whatever Rust (or anything feeding it) hands over.
        if (safeExternalHost(url) != "accounts.google.com") {
            Log.warn("core", "refused untrusted link")
            return
        }
        runCatching {
            context.startActivity(
                // BROWSABLE, as in the generic opener: only a browser (or a
                // verified app link) may take this https URL, never an
                // arbitrary app claiming the host.
                Intent(Intent.ACTION_VIEW, Uri.parse(url.trim()))
                    .addCategory(Intent.CATEGORY_BROWSABLE)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            )
        }.onFailure { Log.warn("core", "link not opened: ${it::class.simpleName}") }
    }

    override fun connectivity(): ProofConnectivity = runCatching { connectivityOrThrow() }
        .getOrElse { e ->
            Log.warn("core", "connectivity unreadable: ${e::class.simpleName}")
            ProofConnectivity(unmetered = false, validated = false, cellular = false)
        }

    private fun connectivityOrThrow(): ProofConnectivity {
        val manager = context.getSystemService(ConnectivityManager::class.java)
            ?: return ProofConnectivity(unmetered = false, validated = false, cellular = false)
        val caps = manager.getNetworkCapabilities(manager.activeNetwork)
            ?: return ProofConnectivity(unmetered = false, validated = false, cellular = false)
        return ProofConnectivity(
            unmetered = caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED),
            validated = caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED),
            cellular = caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR),
        )
    }

    // System CAs only: a user-added CA (a debugging proxy) must not vouch for ERP in a proof.
    override fun trustRoots(): List<ByteArray> = runCatching {
        val store = KeyStore.getInstance("AndroidCAStore").apply { load(null) }
        store.aliases().toList().filter { it.startsWith("system:") }.mapNotNull { store.getCertificate(it)?.encoded }
    }.getOrElse { e ->
        // No bundled intermediate is shipped for MITAOE's ERP, so an empty
        // list leaves the proof without system roots rather than falling
        // back to a user-installed CA.
        Log.warn("proof", "system roots unreadable: ${e::class.simpleName}")
        emptyList()
    }

    override fun onPlatformCleanup(kind: PlatformCleanup) {
        when (kind) {
            PlatformCleanup.CLEAR_WEB_VIEW_COOKIES -> {
                // Clears VtopCookies and Chromium's CookieManager if WebView may hold cookies
                // (opened this process, seeded in an earlier one, or the jar had a session).
                runCatching { VtopCookies.clear() }
                    .onFailure { Log.warn("host", "platform cleanup $kind failed: ${it::class.simpleName}") }
            }
            else -> runCatching { onCleanup(kind) }
                .onFailure { Log.warn("host", "platform cleanup $kind failed: ${it::class.simpleName}") }
        }
    }
}
