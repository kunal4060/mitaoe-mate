package mitaoemate.host

import android.content.Context
import android.net.ConnectivityManager
import android.util.Base64
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.io.InterruptedIOException
import java.net.HttpURLConnection
import java.net.InetSocketAddress
import java.net.NoRouteToHostException
import java.net.Proxy
import java.net.SocketException
import java.net.URL
import java.net.UnknownHostException
import java.security.KeyStore
import java.security.cert.CertificateFactory
import javax.net.ssl.HttpsURLConnection
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLException
import javax.net.ssl.TrustManagerFactory
import javax.net.ssl.X509TrustManager
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.asExecutor
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull
import mitaoemate.core.HttpResponse
import mitaoemate.core.TransportError
import mitaoemate.core.Header
import mitaoemate.core.HttpRequest
import mitaoemate.observability.Log

/** Cap on in-memory HTTP responses (when not streaming to `downloadTo`) to prevent OOM. */
internal const val MAX_IN_MEMORY_BODY_BYTES = 16 * 1024 * 1024

/** Default per-read socket timeout when Rust leaves `timeoutMs == 0u`. */
internal const val DEFAULT_READ_TIMEOUT_MS = 30_000

/**
 * Generic fallback User-Agent so neither [AndroidHttpEngine] nor [AndroidHttp] leaks
 * `packageName/versionName` or device details when a request omits `User-Agent`.
 */
internal const val DEFAULT_USER_AGENT =
    "Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/135.0.0.0 Mobile Safari/537.36"

internal interface HttpClient {
    suspend fun send(request: HttpRequest): HttpResponse
}

/** Framing is the transport's, never the caller's: a caller `Content-Length` or
 * `Transfer-Encoding` disagreeing with the body actually framed (fixed-length
 * streaming, an upload provider, a dropped GET/HEAD body) would desync the
 * pooled connection, so both Android transports drop both (as iOS does). */
internal fun isFramingHeader(name: String): Boolean =
    name.equals("content-length", ignoreCase = true) ||
        name.equals("transfer-encoding", ignoreCase = true)

/** A status is three digits: anything else (a garbage status line's -1, an
 * HTTP/2 `:status` of 99999) must not wrap through `toUShort()` into a
 * plausible-looking code for Rust. */
internal fun isValidHttpStatus(code: Int): Boolean = code in 100..999

/** Only web hops: a malformed or non-http URL is refused before either
 * transport sees it, with no URL in the reason (it can carry a query secret). */
internal fun isWebUrl(url: String): Boolean =
    runCatching { URL(url).protocol }.getOrNull().let { it == "http" || it == "https" }

/** Connect timeout for [request]: 0 means unset (bounded like the idle read timeout,
 * never infinite — a black-holed connect must not hang a no-deadline download), and
 * a value past [Int.MAX_VALUE] clamps instead of wrapping negative. */
internal fun connectTimeoutMs(request: HttpRequest): Int = when {
    request.connectTimeoutMs == 0u -> DEFAULT_READ_TIMEOUT_MS
    request.connectTimeoutMs > Int.MAX_VALUE.toUInt() -> Int.MAX_VALUE
    else -> request.connectTimeoutMs.toInt()
}

/** `host:port` (or `[ipv6]:port`) as an HTTP proxy; null when malformed, so a bad
 * system proxy setting degrades to no proxy instead of failing every request. */
internal fun parseHttpProxy(hostPort: String): Proxy? {
    val bracketed = hostPort.startsWith("[")
    val host = if (bracketed) {
        hostPort.substringAfter('[').substringBefore(']', "")
    } else {
        hostPort.substringBeforeLast(':', "")
    }
    val port = hostPort.substringAfterLast(':', "").toIntOrNull() ?: return null
    if (host.isEmpty() || host.any { it.isWhitespace() } || port !in 1..65535) return null
    // Exactly one host:port split: "host:8080:9090" / "[::1]:8080:9090" used to
    // parse as host "host:8080" / port 9090 instead of degrading to no proxy.
    if (bracketed) {
        val rest = hostPort.removePrefix("[$host]:")
        if (rest == hostPort || rest.toIntOrNull() != port) return null
    } else if (host.any { !(it.isLetterOrDigit() || it in ".-_") }) {
        return null
    }
    return Proxy(Proxy.Type.HTTP, InetSocketAddress.createUnresolved(host, port))
}

/**
 * [AndroidHttp] configured for [context]; when [inspectTraffic] is on (Developer → Inspect
 * Traffic), routes through the system Wi-Fi proxy and trusts user-installed CAs.
 */
internal fun androidHttpFor(context: Context, inspectTraffic: Boolean): AndroidHttp {
    if (!inspectTraffic) return AndroidHttp(null, emptyList())
    val proxy = context.getSystemService(ConnectivityManager::class.java)?.defaultProxy
        ?.takeIf { !it.host.isNullOrEmpty() }?.let {
            // An IPv6 literal needs brackets or parseHttpProxy rejects it and
            // Inspect Traffic silently goes direct while still trusting user CAs.
            if (':' in it.host!!) "[${it.host}]:${it.port}" else "${it.host}:${it.port}"
        }
    val cas = runCatching {
        val store = KeyStore.getInstance("AndroidCAStore").apply { load(null) }
        store.aliases().toList().filter { it.startsWith("user:") }.mapNotNull { alias ->
            store.getCertificate(alias)?.encoded?.let {
                "-----BEGIN CERTIFICATE-----\n" + Base64.encodeToString(it, Base64.DEFAULT) + "-----END CERTIFICATE-----\n"
            }
        }
    }.getOrElse { e ->
        Log.warn("core", "user CAs not read: ${e::class.simpleName}")
        emptyList()
    }
    Log.warn("core", "traffic inspection on", fields = mapOf("proxy" to (proxy ?: "none"), "cas" to "${cas.size}"))
    return AndroidHttp(proxy, cas)
}

/**
 * Single-hop HTTP over Android's [HttpURLConnection], backing [AndroidNetPort]. Rust adds and
 * stores cookies (via `CookiePort`), follows redirects, and decides retries, so this client has
 * no cookie jar and follows nothing; request bodies stream with fixed length so the platform
 * never resends them. Downloads stream directly to `downloadTo`, never whole in memory or across
 * FFI. TLS is the platform's (system CAs only, per `network_security_config.xml`; no bundled
 * intermediate is shipped for MITAOE's ERP); only with Developer → Inspect Traffic's user CAs
 * ([inspectCas]) is a custom trust manager built, alongside [inspectProxy]. Logs nothing:
 * Rust logs each request without secrets.
 */
class AndroidHttp(private val inspectProxy: String?, private val inspectCas: List<String>) : HttpClient {
    init {
        // ERP drops a connection idle for 60 s; the platform's pool keeps them 5 min by default.
        System.setProperty("http.keepAliveDuration", "50000")
    }

    // Null outside Inspect Traffic: the connection keeps the platform socket factory, so the
    // network security config's system-only trust anchors actually apply. Copying the default
    // manager's accepted issuers into a custom store (the old shape) would also carry any
    // user-installed CA in that list past the config, and the legacy VITAP Sectigo intermediate
    // it added was trusted as an anchor for every host, not just ERP.
    private val tls by lazy {
        inspectCas.takeIf { it.isNotEmpty() }?.let { cas ->
            val trust = trustManager(cas)
            SSLContext.getInstance("TLS").apply { init(null, arrayOf(trust), null) }.socketFactory
        }
    }
    private val proxy by lazy { inspectProxy?.let(::parseHttpProxy) ?: Proxy.NO_PROXY }

    override suspend fun send(request: HttpRequest): HttpResponse {
        // Never a raw MalformedURLException/ClassCastException across the FFI boundary.
        if (!isWebUrl(request.url)) {
            throw TransportError.Other("unsupported or malformed URL")
        }
        val hop = suspend { exchange(request) }
        if (request.timeoutMs == 0u) return hop()
        return withTimeoutOrNull(request.timeoutMs.toLong()) { hop() }
            ?: throw TransportError.Timeout("timed out after ${request.timeoutMs} ms")
    }

    /**
     * One blocking exchange on the IO pool; cancelling (the hop's timeout) closes the socket. The
     * platform asks for gzip itself, so the body comes inflated and Content-Encoding / Content-Length
     * are gone from the headers.
     */
    private suspend fun exchange(request: HttpRequest): HttpResponse = suspendCancellableCoroutine { continuation ->
        val conn = URL(request.url).openConnection(proxy) as HttpURLConnection
        continuation.invokeOnCancellation {
            Dispatchers.IO.asExecutor().execute { runCatching { conn.disconnect() } }
        }
        Dispatchers.IO.asExecutor().execute {
            // Cancelled (timed out) before the IO pool picked this up: the hop
            // must not go out at all — a POST sent after its timeout was already
            // reported invites a duplicate on the caller's retry. A late success
            // likewise leaves downloadTo alone: the caller may already have
            // reused the path, and its own cleanup owns the file.
            if (!continuation.isActive) return@execute
            runCatching { blocking(conn, request) { continuation.isActive } }.fold(
                onSuccess = { response ->
                    if (continuation.isActive) continuation.resume(response)
                },
                onFailure = { e ->
                    if (continuation.isActive) {
                        continuation.resumeWithException(
                            if (e is IOException) failure(e) else TransportError.Other(e::class.java.simpleName),
                        )
                    }
                },
            )
        }
    }

    private fun blocking(conn: HttpURLConnection, request: HttpRequest, isActive: () -> Boolean): HttpResponse {
        tls?.let { factory -> (conn as? HttpsURLConnection)?.sslSocketFactory = factory }
        conn.instanceFollowRedirects = false
        conn.useCaches = false
        conn.connectTimeout = connectTimeoutMs(request)
        conn.readTimeout = if (request.timeoutMs == 0u) DEFAULT_READ_TIMEOUT_MS else request.timeoutMs.coerceAtMost(Int.MAX_VALUE.toUInt()).toInt()
        conn.requestMethod = request.method
        // Fixed-length streaming below is authoritative, so caller framing
        // headers must not ride along to disagree with the bytes actually sent.
        request.headers
            .filterNot { isFramingHeader(it.name) }
            .forEach { conn.addRequestProperty(it.name, it.value) }
        if (request.headers.none { it.name.equals("user-agent", ignoreCase = true) }) {
            conn.setRequestProperty("User-Agent", DEFAULT_USER_AGENT)
        }
        request.body.takeUnless { request.method == "GET" || request.method == "HEAD" }?.let { body ->
            if (!isActive()) throw InterruptedIOException("cancelled")
            conn.doOutput = true
            conn.setFixedLengthStreamingMode(body.size)
            conn.outputStream.use { it.write(body) }
        }
        val code = conn.responseCode
        if (!isValidHttpStatus(code)) throw IOException("invalid HTTP status")
        val headers = conn.headerFields.flatMap { (name, values) -> if (name == null) emptyList() else values.map { Header(name, it) } }
        val stream = (if (code >= 400) conn.errorStream else conn.inputStream) ?: ByteArray(0).inputStream()
        return stream.use { input ->
            val saved = request.downloadTo?.let { path ->
                val target = File(path)
                try {
                    target.outputStream().use { out ->
                        val buf = ByteArray(64 * 1024)
                        var total = 0L
                        while (true) {
                            // Timed out / cancelled: stop writing at once. The
                            // caller may already have reused this path for its
                            // retry, so a late chunk (or the delete below)
                            // would corrupt or remove the retry's file; the
                            // caller's own cleanup owns the path from here.
                            if (!isActive()) throw InterruptedIOException("cancelled")
                            val n = input.read(buf)
                            if (n < 0) break
                            out.write(buf, 0, n)
                            total += n
                        }
                        total
                    }
                } catch (e: Throwable) {
                    if (isActive()) target.delete()
                    throw e
                }
            }
            HttpResponse(code.toUShort(), headers, request.url, if (saved == null) readBounded(input, MAX_IN_MEMORY_BODY_BYTES) else ByteArray(0), saved?.toULong())
        }
    }

    private companion object {
        fun readBounded(input: InputStream, maxBytes: Int): ByteArray {
            val out = ByteArrayOutputStream()
            val buf = ByteArray(8 * 1024)
            var total = 0
            while (true) {
                val n = input.read(buf)
                if (n < 0) break
                total += n
                if (total > maxBytes) throw IOException("response body exceeds $maxBytes bytes")
                out.write(buf, 0, n)
            }
            return out.toByteArray()
        }
        /**
         * Mirrors reqwest's `is_timeout` / `is_connect`; the platform's messages carry no URL query.
         * A SocketException (a pooled connection dropped while backgrounded: "connection abort",
         * "reset") is a connect failure so Rust retries it once unless the request is non-idempotent.
         */
        fun failure(e: IOException): TransportError {
            val reason = "${e::class.java.simpleName}: ${e.message}"
            return when (e) {
                is InterruptedIOException -> TransportError.Timeout(reason)
                is SocketException, is UnknownHostException, is NoRouteToHostException, is SSLException -> TransportError.Connect(reason)
                else -> TransportError.Other(reason)
            }
        }

        fun trustManager(pems: List<String>): X509TrustManager {
            fun manager(store: KeyStore?) = TrustManagerFactory.getInstance(TrustManagerFactory.getDefaultAlgorithm())
                .apply { init(store) }.trustManagers.filterIsInstance<X509TrustManager>().first()
            val store = KeyStore.getInstance(KeyStore.getDefaultType()).apply { load(null) }
            manager(null).acceptedIssuers.forEachIndexed { i, ca -> store.setCertificateEntry("system$i", ca) }
            val x509 = CertificateFactory.getInstance("X.509")
            pems.flatMap { x509.generateCertificates(it.byteInputStream()) }.forEachIndexed { i, ca -> store.setCertificateEntry("extra$i", ca) }
            return manager(store)
        }
    }
}
