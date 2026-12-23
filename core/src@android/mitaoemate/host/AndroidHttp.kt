package mitaoemate.host

import android.content.Context
import android.net.ConnectivityManager
import android.util.Base64
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.io.InterruptedIOException
import java.net.ConnectException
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

/** Cap on in-memory HTTP responses (when not streaming to `downloadTo`) to prevent OOM.
 * Past it the hop still answers — status, every header (`Set-Cookie` above all) and the
 * body's first [MAX_IN_MEMORY_BODY_BYTES] bytes, with `savedSize` set to how many bytes
 * were seen when the cap was passed (a lower bound on the true size) as the typed
 * over-cap signal; see [BoundedBody]. Throwing instead discarded the session cookies
 * with the body, so a login ERP had accepted surfaced as outcome-unknown. */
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

/**
 * The in-memory cap was passed while streaming; [bytesRead] is how far the read got
 * (past [MAX_IN_MEMORY_BODY_BYTES]), so the failure slug can name it. Distinct from a
 * plain [IOException] so neither transport collapses oversize into a generic failure:
 * Rust maps it to its `too_large` kind, never `sent_unknown`. Neither Android
 * transport throws it for the in-memory cap any more — an over-cap hop answers with
 * its status/headers and a truncated body ([BoundedBody]) so the cookies survive;
 * this stays as the classification for any other oversize failure shape.
 */
internal class ResponseTooLargeException(val bytesRead: Long) : IOException("response body over cap")

/** The status line was not three digits (see [isValidHttpStatus]). */
internal class InvalidHttpStatusException : IOException("invalid HTTP status")

/** What one hop had seen when it failed: the status once headers arrived, and the
 * body bytes read so far. Written by the IO thread / engine callbacks, read by
 * whichever thread settles the failure (including the whole-hop timeout).
 * [requestMayHaveBeenSent] flips only once [AndroidHttp]'s explicit connect phase
 * has succeeded and request bytes are about to go out; while it is still false a
 * socket failure provably happened before sending (see [urlConnectionFailure]). */
internal class HopProgress {
    @Volatile var status: Int? = null
    @Volatile var bytesRead: Long = 0
    @Volatile var requestMayHaveBeenSent: Boolean = false
}

/**
 * The one failure-reason shape both Android transports hand Rust:
 * `kind=<timeout|connect|oversize|io|other|invalid_status> stack=<urlconnection|httpengine>
 * exc=<exception class> bytes=<n|-> status=<code|-> [code=<n>]`.
 * Sanitized by construction — the exception *message* never rides along (it can embed
 * the URL, host or a server echo), only its class name, filtered to identifier
 * characters; no URL, header, body or credential material. Rust re-validates every
 * field against an allowlist before logging it, so a malformed reason degrades to
 * "unknown", never to raw text in the log.
 */
internal fun transportReason(
    kind: String,
    stack: String,
    exc: String,
    bytesRead: Long?,
    status: Int?,
    code: Int? = null,
): String {
    // Truncate at the first character that cannot appear in a class name,
    // never filter-and-join across it: "Bad Class/../secret" must degrade
    // to "BadClass", not smuggle "secret" in past the slashes.
    val safeExc = exc.takeWhile { it.isLetterOrDigit() || it == '_' || it == '$' || it == ' ' }
        .filter { it != ' ' }.take(64).ifEmpty { "unknown" }
    val safeStatus = status?.takeIf(::isValidHttpStatus)
    return buildString {
        append("kind=").append(kind)
        append(" stack=").append(stack)
        append(" exc=").append(safeExc)
        append(" bytes=").append(bytesRead?.coerceAtLeast(0)?.toString() ?: "-")
        append(" status=").append(safeStatus?.toString() ?: "-")
        if (code != null) append(" code=").append(code)
    }
}

/** [transportReason] for a thrown [e]: class name only, never its message. */
internal fun transportReason(kind: String, stack: String, e: Throwable, progress: HopProgress, code: Int? = null): String =
    transportReason(kind, stack, e::class.java.simpleName, progress.bytesRead, progress.status, code)

/**
 * [AndroidHttp]'s failure classification, as a [transportReason] slug. Mirrors
 * reqwest's `is_timeout` / `is_connect`; oversize and a garbage status stay distinct
 * instead of collapsing into the generic bucket.
 *
 * [TransportError.Connect] is Rust's never-sent: no request bytes left the device,
 * so a login POST may be retried without consuming an attempt. Only failures
 * provably before sending earn it. DNS ([UnknownHostException]) and TLS
 * ([SSLException]) failures, and the connect-phase refusals [ConnectException] /
 * [NoRouteToHostException], cannot happen once bytes are on the wire. A generic
 * [SocketException] ("connection abort", "reset") proves nothing by itself — the
 * same exception fires while connecting, while writing the POST body, while
 * awaiting the response on a dropped pooled connection, and mid-body — so it is
 * Connect only while [HopProgress.requestMayHaveBeenSent] is still false (the
 * explicit connect phase in `blocking` had not completed). Once sending may have
 * started it is [TransportError.Other] (sent-unknown): the ERP may have counted
 * the attempt, and Rust must not treat it as a free retry.
 */
internal fun urlConnectionFailure(e: IOException, progress: HopProgress): TransportError = when (e) {
    is ResponseTooLargeException ->
        TransportError.Other(transportReason("oversize", "urlconnection", e, progress.copyBytes(e.bytesRead)))
    is InvalidHttpStatusException ->
        TransportError.Other(transportReason("invalid_status", "urlconnection", e, progress.copyStatus(null)))
    is InterruptedIOException -> TransportError.Timeout(transportReason("timeout", "urlconnection", e, progress))
    is ConnectException, is NoRouteToHostException, is UnknownHostException, is SSLException ->
        TransportError.Connect(transportReason("connect", "urlconnection", e, progress))
    is SocketException ->
        if (progress.requestMayHaveBeenSent) {
            TransportError.Other(transportReason("io", "urlconnection", e, progress))
        } else {
            TransportError.Connect(transportReason("connect", "urlconnection", e, progress))
        }
    else -> TransportError.Other(transportReason("io", "urlconnection", e, progress))
}

private fun HopProgress.copyBytes(bytes: Long): HopProgress =
    HopProgress().also { it.status = status; it.bytesRead = bytes; it.requestMayHaveBeenSent = requestMayHaveBeenSent }

private fun HopProgress.copyStatus(newStatus: Int?): HopProgress =
    HopProgress().also { it.status = newStatus; it.bytesRead = bytesRead; it.requestMayHaveBeenSent = requestMayHaveBeenSent }

/**
 * An in-memory body read under the cap: [bytes] is the whole body, or — when the cap
 * was passed — its first `maxBytes` bytes with [overCapBytes] set to how many bytes
 * had been seen when the read stopped (past the cap; a lower bound on the true size,
 * which is never drained just to count it). The transports hand [overCapBytes] to
 * Rust as `HttpResponse.savedSize` on a hop that did not ask for `downloadTo`: that
 * pairing is the typed over-cap signal (a download's `savedSize` is the file's size),
 * and Rust preserves the status/headers/`Set-Cookie` before rejecting the body.
 */
internal class BoundedBody(val bytes: ByteArray, val overCapBytes: Long?)

/** Appends `buf[off, off+len)` to [out] under [maxBytes]: fills [out] to exactly the
 * cap and returns the total bytes seen (past the cap) when this chunk crosses it, or
 * null when the whole chunk fit. Shared by both transports so the truncation point
 * and the signal value cannot drift between stacks. */
internal fun appendBounded(out: ByteArrayOutputStream, buf: ByteArray, off: Int, len: Int, maxBytes: Int): Long? {
    val room = maxBytes - out.size()
    if (len <= room) {
        out.write(buf, off, len)
        return null
    }
    if (room > 0) out.write(buf, off, room)
    return out.size().toLong() + (len - room)
}

/** Reads at most [maxBytes] into memory, tracking [progress]; past the cap the read
 * stops at once and answers the truncated prefix ([BoundedBody]) instead of throwing
 * the hop — status, headers and cookies included — away. */
internal fun readBounded(input: InputStream, maxBytes: Int, progress: HopProgress): BoundedBody {
    val out = ByteArrayOutputStream()
    val buf = ByteArray(8 * 1024)
    while (true) {
        val n = input.read(buf)
        if (n < 0) break
        val overCapBytes = appendBounded(out, buf, 0, n, maxBytes)
        progress.bytesRead = overCapBytes ?: out.size().toLong()
        if (overCapBytes != null) return BoundedBody(out.toByteArray(), overCapBytes)
    }
    return BoundedBody(out.toByteArray(), null)
}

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
 * ([inspectCas]) is a custom trust manager built, alongside [inspectProxy]. Logs nothing itself: failures carry only a sanitized
 * [transportReason] slug (kind/stack/exception class/bytes/status), and Rust logs that.
 */
class AndroidHttp(
    private val inspectProxy: String?,
    private val inspectCas: List<String>,
    // Injectable only so tests can pass the cap without moving 16 MiB over loopback.
    private val maxInMemoryBodyBytes: Int = MAX_IN_MEMORY_BODY_BYTES,
) : HttpClient {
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
        val progress = HopProgress()
        val hop = suspend { exchange(request, progress) }
        if (request.timeoutMs == 0u) return hop()
        return withTimeoutOrNull(request.timeoutMs.toLong()) { hop() }
            ?: throw TransportError.Timeout(
                transportReason("timeout", "urlconnection", "WholeHopTimeout", progress.bytesRead, progress.status),
            )
    }

    /**
     * One blocking exchange on the IO pool; cancelling (the hop's timeout) closes the socket. The
     * platform asks for gzip itself, so the body comes inflated and Content-Encoding / Content-Length
     * are gone from the headers.
     */
    private suspend fun exchange(request: HttpRequest, progress: HopProgress): HttpResponse = suspendCancellableCoroutine { continuation ->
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
            runCatching { blocking(conn, request, progress) { continuation.isActive } }.fold(
                onSuccess = { response ->
                    if (continuation.isActive) continuation.resume(response)
                },
                onFailure = { e ->
                    if (continuation.isActive) {
                        continuation.resumeWithException(
                            if (e is IOException) {
                                urlConnectionFailure(e, progress)
                            } else {
                                TransportError.Other(transportReason("other", "urlconnection", e, progress))
                            },
                        )
                    }
                },
            )
        }
    }

    private fun blocking(conn: HttpURLConnection, request: HttpRequest, progress: HopProgress, isActive: () -> Boolean): HttpResponse {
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
        val body = request.body.takeUnless { request.method == "GET" || request.method == "HEAD" }
        if (body != null) {
            conn.doOutput = true
            conn.setFixedLengthStreamingMode(body.size)
        }
        if (!isActive()) throw InterruptedIOException("cancelled")
        // Explicit connect phase (TCP + TLS handshake, or a pooled connection
        // handed back): no request bytes go out here, so a socket failure up to
        // this line is provably never-sent. Without it the platform merges
        // connect and send into the output-stream / response-code calls below
        // and a reset after the POST was written is indistinguishable from one
        // while connecting. Everything after this line may have sent.
        conn.connect()
        progress.requestMayHaveBeenSent = true
        body?.let { bytes -> conn.outputStream.use { out -> out.write(bytes) } }
        val code = conn.responseCode
        if (!isValidHttpStatus(code)) throw InvalidHttpStatusException()
        progress.status = code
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
                            total += n
                            progress.bytesRead = total
                            out.write(buf, 0, n)
                        }
                        total
                    }
                } catch (e: Throwable) {
                    if (isActive()) target.delete()
                    throw e
                }
            }
            if (saved != null) {
                HttpResponse(code.toUShort(), headers, request.url, ByteArray(0), saved.toULong())
            } else {
                val bounded = readBounded(input, maxInMemoryBodyBytes, progress)
                // Over cap: abort the connection instead of letting the stream
                // close drain an unbounded body for keep-alive reuse. The hop
                // still answers with its status, headers and truncated prefix;
                // savedSize (no downloadTo was asked for) is the over-cap signal.
                if (bounded.overCapBytes != null) conn.disconnect()
                HttpResponse(code.toUShort(), headers, request.url, bounded.bytes, bounded.overCapBytes?.toULong())
            }
        }
    }

    private companion object {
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
