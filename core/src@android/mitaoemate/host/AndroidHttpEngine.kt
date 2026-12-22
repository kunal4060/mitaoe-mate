package mitaoemate.host

import android.content.Context
import android.net.http.HttpEngine
import android.net.http.HttpException
import android.net.http.NetworkException
import android.net.http.UploadDataProvider
import android.net.http.UploadDataSink
import android.net.http.UrlRequest
import android.net.http.UrlResponseInfo
import androidx.annotation.RequiresApi
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.nio.ByteBuffer
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicReference
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.asExecutor
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull
import mitaoemate.core.HttpResponse
import mitaoemate.core.TransportError
import mitaoemate.core.Header
import mitaoemate.core.HttpRequest
import mitaoemate.observability.Log

/** Host for the protocol log line: never userinfo, port, path or query from the URL. */
internal fun logHost(url: String): String =
    runCatching { java.net.URI(url).host }.getOrNull() ?: "unknown"

/** Whether Cronet will have decoded this `Content-Encoding` itself (gzip/br/deflate).
 * Anything else (e.g. zstd from a server that ignored Accept-Encoding) arrives still
 * encoded, so its header must stay for the caller to see. */
internal fun isDecodedEncoding(value: String): Boolean =
    value.split(',').all { it.trim().lowercase() in setOf("gzip", "br", "deflate", "identity") }

/**
 * [AndroidHttp]'s job on Android 14+'s [HttpEngine] (the platform's Cronet: HTTP/3 where the
 * server offers it, else HTTP/2 or 1.1), behind Developer → HttpEngine. Same contract: one hop,
 * a 3xx comes back as it is (the request is cancelled at the redirect, so its body is dropped),
 * no cookies of its own, no cache, a download goes straight to its file. TLS is the platform's
 * (system CAs only, per `res/xml/network_security_config.xml`; no bundled intermediate); no
 * proxy or user CAs, so Inspect Traffic keeps [AndroidHttp]. No connect timeout (HttpEngine has none to
 * set): the whole-hop timeout (or idle watchdog when `timeoutMs == 0u`) covers it. Logs each host's protocol once.
 */
@RequiresApi(34)
class AndroidHttpEngine(context: Context) : HttpClient {
    private val engine by lazy {
        HttpEngine.Builder(context)
            .setUserAgent(DEFAULT_USER_AGENT)
            .setEnableQuic(true)
            .setEnableHttp2(true)
            .setEnableBrotli(true)
            .setEnableHttpCache(HttpEngine.Builder.HTTP_CACHE_DISABLED, 0)
            .build()
    }
    private val executor = Dispatchers.IO.asExecutor()
    private val protocols = ConcurrentHashMap<String, String>()

    override suspend fun send(request: HttpRequest): HttpResponse {
        // Same contract as AndroidHttp: only web hops, no URL in the reason.
        if (!isWebUrl(request.url)) throw TransportError.Other("unsupported or malformed URL")
        if (request.timeoutMs == 0u) return exchange(request, idleTimeoutMs = DEFAULT_READ_TIMEOUT_MS.toLong())
        val timeoutMs = request.timeoutMs.toLong()
        return withTimeoutOrNull(timeoutMs) { exchange(request, idleTimeoutMs = null) }
            ?: throw TransportError.Timeout("timed out after $timeoutMs ms")
    }

    private suspend fun exchange(request: HttpRequest, idleTimeoutMs: Long?): HttpResponse = coroutineScope {
        val watchdogRef = AtomicReference<IdleWatchdog?>(null)
        try {
            suspendCancellableCoroutine { continuation ->
                val body = ByteArrayOutputStream()
                var scratch: ByteArray? = null
                val target = request.downloadTo?.let(::File)
                var file: FileOutputStream? = null
                var saved = 0L
                var redirect: UrlResponseInfo? = null
                val settled = AtomicBoolean(false)

                fun closeFile() {
                    val stream = file ?: return
                    file = null
                    runCatching { stream.close() }
                }

                fun cleanup() {
                    closeFile()
                    target?.delete()
                }

                fun failWrite(e: IOException, r: UrlRequest? = null) {
                    watchdogRef.get()?.stop()
                    // Only the settler deletes the download target: after a
                    // timeout/cancel the caller may already have reused the
                    // path for its retry, and its own cleanup owns the file.
                    if (!settled.compareAndSet(false, true)) {
                        closeFile()
                        r?.cancel()
                        return
                    }
                    cleanup()
                    r?.cancel()
                    if (continuation.isActive) {
                        continuation.resumeWithException(TransportError.Other("${e::class.java.simpleName}: ${e.message}"))
                    }
                }

                fun answer(info: UrlResponseInfo, whole: Boolean) {
                    watchdogRef.get()?.stop()
                    if (whole) {
                        val stream = file
                        file = null
                        try {
                            stream?.close()
                        } catch (e: IOException) {
                            failWrite(e)
                            return
                        }
                    } else {
                        closeFile()
                    }
                    if (!settled.compareAndSet(false, true) || !continuation.isActive) {
                        // Late success after a timeout/cancel: leave downloadTo
                        // alone, as AndroidHttp does — the caller may have
                        // reused the path and its own cleanup owns the file.
                        return
                    }
                    if (!isValidHttpStatus(info.httpStatusCode)) {
                        // As AndroidHttp: never wrap a non-three-digit status
                        // through toUShort() into a plausible code for Rust. A
                        // redirect never opened the target, so only a whole
                        // body's partial download is removed.
                        if (whole) cleanup()
                        continuation.resumeWithException(TransportError.Other("invalid HTTP status"))
                        return
                    }
                    val host = logHost(request.url)
                    // Bounded: redirect hops can name arbitrary hosts, and this
                    // map is only a once-per-host log dedupe.
                    if ((protocols.size < 64 || protocols.containsKey(host)) &&
                        protocols.put(host, info.negotiatedProtocol) != info.negotiatedProtocol
                    ) {
                        Log.info("http", "engine protocol", fields = mapOf("host" to host, "protocol" to info.negotiatedProtocol))
                    }
                    // As AndroidHttp: a body Cronet decoded loses its encoding and
                    // length; an encoding it does not decode keeps both headers.
                    val encodings = info.headers.asList.filter { it.key.equals("content-encoding", true) }
                    val decoded = whole && encodings.isNotEmpty() && encodings.all { isDecodedEncoding(it.value) }
                    val headers = info.headers.asList
                        .filterNot { decoded && (it.key.equals("content-encoding", true) || it.key.equals("content-length", true)) }
                        .map { Header(it.key, it.value) }
                    val saving = target != null && whole
                    continuation.resume(HttpResponse(info.httpStatusCode.toUShort(), headers, request.url, if (saving) ByteArray(0) else body.toByteArray(), if (saving) saved.toULong() else null))
                }

                val callback = object : UrlRequest.Callback {
                    override fun onRedirectReceived(r: UrlRequest, info: UrlResponseInfo, location: String) {
                        watchdogRef.get()?.stop()
                        redirect = info
                        r.cancel()
                    }

                    override fun onResponseStarted(r: UrlRequest, info: UrlResponseInfo) {
                        // Settled by timeout/cancel: opening (truncating) the
                        // download target now could clobber the caller's retry.
                        if (settled.get()) {
                            r.cancel()
                            return
                        }
                        watchdogRef.get()?.reset()
                        if (target != null) {
                            try {
                                file = FileOutputStream(target)
                            } catch (e: IOException) {
                                failWrite(e, r)
                                return
                            }
                        }
                        // Downloads benefit from 64 KB bursts; normal HTML/JSON responses use 16 KB to curb direct-buffer RAM.
                        r.read(ByteBuffer.allocateDirect(if (target != null) 64 * 1024 else 16 * 1024))
                    }

                    override fun onReadCompleted(r: UrlRequest, info: UrlResponseInfo, buffer: ByteBuffer) {
                        if (settled.get()) {
                            closeFile()
                            r.cancel()
                            return
                        }
                        watchdogRef.get()?.reset()
                        buffer.flip()
                        val stream = file
                        if (stream != null) {
                            try {
                                val channel = stream.channel
                                while (buffer.hasRemaining()) {
                                    val written = channel.write(buffer)
                                    if (written <= 0) throw IOException("short write to download file")
                                    saved += written
                                }
                            } catch (e: IOException) {
                                failWrite(e, r)
                                return
                            }
                        } else {
                            val remaining = buffer.remaining()
                            if (body.size() + remaining > MAX_IN_MEMORY_BODY_BYTES) {
                                failWrite(IOException("response body exceeds $MAX_IN_MEMORY_BODY_BYTES bytes"), r)
                                return
                            }
                            val buf = scratch?.takeIf { it.size >= remaining } ?: ByteArray(remaining).also { scratch = it }
                            buffer.get(buf, 0, remaining)
                            body.write(buf, 0, remaining)
                        }
                        buffer.clear()
                        watchdogRef.get()?.reset()
                        r.read(buffer)
                    }

                    override fun onSucceeded(r: UrlRequest, info: UrlResponseInfo) = answer(info, whole = true)

                    override fun onFailed(r: UrlRequest, info: UrlResponseInfo?, error: HttpException) {
                        watchdogRef.get()?.stop()
                        if (settled.compareAndSet(false, true)) {
                            cleanup()
                            if (continuation.isActive) {
                                continuation.resumeWithException(failure(error))
                            }
                        } else {
                            closeFile()
                        }
                    }

                    override fun onCanceled(r: UrlRequest, info: UrlResponseInfo?) {
                        watchdogRef.get()?.stop()
                        val at = redirect
                        when {
                            at != null -> answer(at, whole = false)
                            // Every cancel we issue settles first (timeout,
                            // watchdog, failWrite), so an unsettled cancel is
                            // Cronet's own: settle it instead of hanging, and
                            // only then delete the partial download.
                            settled.compareAndSet(false, true) -> {
                                cleanup()
                                if (continuation.isActive) {
                                    continuation.resumeWithException(TransportError.Other("cancelled"))
                                }
                            }
                            else -> closeFile()
                        }
                    }
                }
                // A malformed URL/method/header is a transport error (class
                // only, no URL), never a raw exception across the FFI boundary.
                var call: UrlRequest? = null
                try {
                    val builder = engine.newUrlRequestBuilder(request.url, executor, callback)
                        .setHttpMethod(request.method)
                        .setCacheDisabled(true)
                    // Caller framing headers are always dropped rather than
                    // left to disagree with the upload provider's length, a
                    // dropped GET/HEAD body, or the bodyless length added below.
                    request.headers
                        .filterNot { isFramingHeader(it.name) }
                        .forEach { builder.addHeader(it.name, it.value) }
                    if (request.method != "GET" && request.method != "HEAD") {
                        if (request.body.isNotEmpty()) {
                            builder.setUploadDataProvider(Upload(request.body) { watchdogRef.get()?.reset() }, executor)
                        } else {
                            // Any bodyless write method, not just POST: without a
                            // length some servers wait for a body that never comes.
                            builder.addHeader("Content-Length", "0")
                        }
                    }
                    val built = builder.build()
                    call = built
                    val watchdog = idleTimeoutMs?.let { timeoutMs ->
                        IdleWatchdog(this@coroutineScope, timeoutMs) {
                            if (settled.compareAndSet(false, true)) {
                                built.cancel()
                                if (continuation.isActive) {
                                    continuation.resumeWithException(TransportError.Timeout("timed out after $timeoutMs ms idle"))
                                }
                            }
                        }
                    }
                    watchdogRef.set(watchdog)
                    continuation.invokeOnCancellation {
                        settled.set(true)
                        watchdog?.stop()
                        built.cancel()
                    }
                    // Already cancelled (a tiny whole-hop timeout can fire
                    // while the builder runs; invokeOnCancellation above then
                    // ran immediately): starting now would send the hop after
                    // its timeout was reported, inviting a duplicate POST on
                    // the caller's retry. As AndroidHttp's isActive check.
                    if (!continuation.isActive) {
                        settled.set(true)
                        watchdog?.stop()
                        return@suspendCancellableCoroutine
                    }
                    built.start()
                    watchdog?.start()
                } catch (e: Exception) {
                    watchdogRef.get()?.stop()
                    runCatching { call?.cancel() }
                    if (settled.compareAndSet(false, true) && continuation.isActive) {
                        continuation.resumeWithException(TransportError.Other(e::class.java.simpleName))
                    }
                }
            }
        } finally {
            watchdogRef.get()?.stop()
        }
    }

    private class Upload(
        private val bytes: ByteArray,
        private val onProgress: () -> Unit = {},
    ) : UploadDataProvider() {
        private var at = 0

        override fun getLength() = bytes.size.toLong()

        override fun read(sink: UploadDataSink, buffer: ByteBuffer) {
            onProgress()
            val n = minOf(buffer.remaining(), bytes.size - at)
            buffer.put(bytes, at, n)
            at += n
            // True once every byte is handed over, so Cronet need not call
            // read again for a zero-byte non-final chunk.
            sink.onReadSucceeded(at >= bytes.size)
        }

        override fun rewind(sink: UploadDataSink) {
            onProgress()
            at = 0
            sink.onRewindSucceeded()
        }
    }

    private companion object {
        /**
         * As [AndroidHttp]'s: timeouts, then no connection (Rust retries those once), then the rest.
         * A TLS failure (net::ERR_CERT_*) comes as ERROR_OTHER, so it is not retried.
         */
        fun failure(e: HttpException): TransportError {
            val reason = "${e::class.java.simpleName}: ${e.message}"
            if (e !is NetworkException) return TransportError.Other(reason)
            return when (e.errorCode) {
                NetworkException.ERROR_TIMED_OUT, NetworkException.ERROR_CONNECTION_TIMED_OUT -> TransportError.Timeout(reason)
                NetworkException.ERROR_HOSTNAME_NOT_RESOLVED, NetworkException.ERROR_INTERNET_DISCONNECTED, NetworkException.ERROR_NETWORK_CHANGED,
                NetworkException.ERROR_CONNECTION_CLOSED, NetworkException.ERROR_CONNECTION_REFUSED, NetworkException.ERROR_CONNECTION_RESET,
                NetworkException.ERROR_ADDRESS_UNREACHABLE, NetworkException.ERROR_QUIC_PROTOCOL_FAILED -> TransportError.Connect(reason)
                else -> TransportError.Other(reason)
            }
        }
    }
}

/**
 * Fires [onTimeout] once if [reset] is not called within [timeoutMs]. Calling [reset] extends the
 * deadline without allocating new coroutines; calling [stop] disarms it permanently.
 */
internal class IdleWatchdog(
    private val scope: CoroutineScope,
    private val timeoutMs: Long,
    private val clockMs: () -> Long = { System.nanoTime() / 1_000_000L },
    private val sleepMs: suspend (Long) -> Unit = ::delay,
    private val onTimeout: () -> Unit,
) {
    private val lock = Any()
    private var deadlineMs = clockMs() + timeoutMs
    private var stopped = false
    private var fired = false
    private var job: Job? = null

    val timedOut: Boolean get() = synchronized(lock) { fired }

    fun start() {
        synchronized(lock) {
            if (stopped || job != null) return
            deadlineMs = clockMs() + timeoutMs
            job = scope.launch {
                while (true) {
                    val waitMs = synchronized(lock) {
                        if (stopped) return@launch
                        val remaining = deadlineMs - clockMs()
                        if (remaining <= 0L) {
                            stopped = true
                            fired = true
                            0L
                        } else {
                            remaining
                        }
                    }
                    if (waitMs == 0L) {
                        onTimeout()
                        return@launch
                    }
                    sleepMs(waitMs)
                }
            }
        }
    }

    fun reset() {
        synchronized(lock) {
            if (stopped) return
            deadlineMs = clockMs() + timeoutMs
        }
    }

    fun stop() {
        val toCancel = synchronized(lock) {
            stopped = true
            job.also { job = null }
        }
        toCancel?.cancel()
    }
}
