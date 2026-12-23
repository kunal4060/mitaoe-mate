package mitaoemate.host

import java.io.BufferedReader
import java.io.ByteArrayInputStream
import java.io.IOException
import java.io.InputStreamReader
import java.net.ConnectException
import java.net.NoRouteToHostException
import java.net.SocketException
import java.net.SocketTimeoutException
import java.net.InetAddress
import java.net.ServerSocket
import java.net.UnknownHostException
import javax.net.ssl.SSLException
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicReference
import kotlin.concurrent.thread
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import mitaoemate.core.Header
import mitaoemate.core.HttpRequest
import mitaoemate.core.HttpResponse
import mitaoemate.core.TransportError

class AndroidHttpTest {
    private fun captureUserAgent(headers: List<Header>): String? {
        ServerSocket(0, 1, InetAddress.getLoopbackAddress()).use { server ->
            // Bounded accept/read and a captured failure: an unbounded worker
            // that dies or stalls used to surface only as a null/missing
            // header (or a daemon thread blocked in readLine for the process
            // life), and the plain var had no visibility guarantee when the
            // join below timed out.
            server.soTimeout = 5_000
            val seen = AtomicReference<String?>(null)
            val workerError = AtomicReference<Throwable?>(null)
            val worker = thread(isDaemon = true) {
                try {
                    server.accept().use { socket ->
                        socket.soTimeout = 5_000
                        val reader = BufferedReader(InputStreamReader(socket.getInputStream()))
                        while (true) {
                            val line = reader.readLine() ?: break
                            if (line.isEmpty()) break
                            val colon = line.indexOf(':')
                            if (colon > 0 && line.substring(0, colon).equals("user-agent", ignoreCase = true)) {
                                seen.set(line.substring(colon + 1).trim())
                            }
                        }
                        socket.getOutputStream().write(
                            "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok".toByteArray(),
                        )
                    }
                } catch (e: Throwable) {
                    workerError.set(e)
                }
            }
            val client = AndroidHttp(inspectProxy = null, inspectCas = emptyList())
            val response = runBlocking {
                withTimeout(10_000) { client.send(
                    HttpRequest(
                        method = "GET",
                        url = "http://127.0.0.1:${server.localPort}/test",
                        headers = headers,
                        body = ByteArray(0),
                        timeoutMs = 5_000u,
                        connectTimeoutMs = 5_000u,
                        downloadTo = null,
                    ),
                ) }
            }
            worker.join(5_000)
            assertFalse(worker.isAlive, "capture worker did not finish")
            assertNull(workerError.get(), "capture worker failed: ${workerError.get()}")
            assertEquals(200u.toUShort(), response.status)
            return seen.get()
        }
    }

    @Test
    fun `sets generic default user-agent when request omits one`() {
        assertEquals(DEFAULT_USER_AGENT, captureUserAgent(emptyList()))
    }

    @Test
    fun `preserves explicit user-agent header`() {
        val custom = "Dart/3.10 (dart:io)"
        assertEquals(custom, captureUserAgent(listOf(Header("user-agent", custom))))
    }

    @Test
    fun `caller content-length cannot disagree with the body sent`() {
        ServerSocket(0, 1, InetAddress.getLoopbackAddress()).use { server ->
            server.soTimeout = 5_000
            val seen = AtomicReference<List<String>>(emptyList())
            val workerError = AtomicReference<Throwable?>(null)
            val worker = thread(isDaemon = true) {
                try {
                    server.accept().use { socket ->
                        socket.soTimeout = 5_000
                        val reader = BufferedReader(InputStreamReader(socket.getInputStream()))
                        val lines = mutableListOf<String>()
                        while (true) {
                            val line = reader.readLine() ?: break
                            if (line.isEmpty()) break
                            lines += line
                        }
                        // Read exactly the framed body: a surviving bogus length
                        // (999 for 3 bytes) stalls here and fails the test.
                        val length = lines.firstOrNull { it.startsWith("content-length:", ignoreCase = true) }
                            ?.substringAfter(':')?.trim()?.toIntOrNull() ?: 0
                        // Cap the read buffer: the bogus header under test must
                        // not size an allocation (999999999 would OOM the worker
                        // instead of failing the exact-header assert below).
                        val body = CharArray(length.coerceIn(0, 64))
                        var read = 0
                        while (read < body.size) {
                            val n = reader.read(body, read, body.size - read)
                            if (n < 0) break
                            read += n
                        }
                        seen.set(lines + "body:${String(body, 0, read)}")
                        socket.getOutputStream().write(
                            "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok".toByteArray(),
                        )
                    }
                } catch (e: Throwable) {
                    workerError.set(e)
                }
            }
            val client = AndroidHttp(inspectProxy = null, inspectCas = emptyList())
            val response = runBlocking {
                withTimeout(10_000) { client.send(
                    HttpRequest(
                        method = "POST",
                        url = "http://127.0.0.1:${server.localPort}/test",
                        headers = listOf(Header("Content-Length", "999"), Header("Transfer-Encoding", "chunked")),
                        body = "abc".encodeToByteArray(),
                        timeoutMs = 5_000u,
                        connectTimeoutMs = 5_000u,
                        downloadTo = null,
                    ),
                ) }
            }
            worker.join(5_000)
            assertFalse(worker.isAlive, "capture worker did not finish")
            assertNull(workerError.get(), "capture worker failed: ${workerError.get()}")
            assertEquals(200u.toUShort(), response.status)
            val lengths = seen.get().filter { it.startsWith("content-length:", ignoreCase = true) }
            assertEquals(listOf("content-length: 3"), lengths.map { it.lowercase() })
            // A caller Transfer-Encoding beside the fixed length would desync
            // the pooled connection; it is dropped with Content-Length.
            assertTrue(seen.get().none { it.startsWith("transfer-encoding:", ignoreCase = true) })
            assertEquals("body:abc", seen.get().last())
        }
    }

    @Test
    fun `connect timeout is bounded and never wraps`() {
        fun request(connectMs: UInt) = HttpRequest("GET", "https://example.com/", emptyList(), ByteArray(0), 0u, connectMs, null)
        assertEquals(DEFAULT_READ_TIMEOUT_MS, connectTimeoutMs(request(0u)))
        assertEquals(5_000, connectTimeoutMs(request(5_000u)))
        assertEquals(Int.MAX_VALUE, connectTimeoutMs(request(UInt.MAX_VALUE)))
    }

    @Test
    fun `proxy parsing accepts ipv6 and rejects malformed`() {
        assertEquals(8080, (parseHttpProxy("proxy.local:8080")!!.address() as java.net.InetSocketAddress).port)
        assertEquals("::1", (parseHttpProxy("[::1]:8080")!!.address() as java.net.InetSocketAddress).hostString)
        assertNull(parseHttpProxy("proxy.local:0"))
        assertNull(parseHttpProxy("proxy.local:99999"))
        assertNull(parseHttpProxy("proxy.local"))
        assertNull(parseHttpProxy(":8080"))
        assertNull(parseHttpProxy("[::1]8080"))
        // A second host:port segment is malformed, not a longer host / later port.
        assertNull(parseHttpProxy("proxy.local:8080:9090"))
        assertNull(parseHttpProxy("[::1]:8080:9090"))
        assertNull(parseHttpProxy("proxy/local:8080"))
        assertEquals(8080, (parseHttpProxy("[::1]:08080")!!.address() as java.net.InetSocketAddress).port)
    }

    @Test
    fun `garbage status line is a transport error not status 65535`() {
        ServerSocket(0, 1, InetAddress.getLoopbackAddress()).use { server ->
            server.soTimeout = 5_000
            val workerError = AtomicReference<Throwable?>(null)
            val worker = thread(isDaemon = true) {
                try {
                    server.accept().use { socket ->
                        socket.soTimeout = 5_000
                        val reader = BufferedReader(InputStreamReader(socket.getInputStream()))
                        while (true) {
                            val line = reader.readLine() ?: break
                            if (line.isEmpty()) break
                        }
                        socket.getOutputStream().write("HELLO\r\n\r\n".toByteArray())
                    }
                } catch (e: Throwable) {
                    workerError.set(e)
                }
            }
            val client = AndroidHttp(inspectProxy = null, inspectCas = emptyList())
            assertFailsWith<TransportError> {
                runBlocking {
                    withTimeout(10_000) {
                        client.send(HttpRequest("GET", "http://127.0.0.1:${server.localPort}/test", emptyList(), ByteArray(0), 5_000u, 5_000u, null))
                    }
                }
            }
            worker.join(5_000)
            // The garbage line must actually have been served: without this,
            // a client that never connected (any TransportError) passes.
            assertFalse(worker.isAlive, "garbage-status worker did not finish")
            assertNull(workerError.get(), "garbage-status worker failed: ${workerError.get()}")
        }
    }

    @Test
    fun `non-http and malformed urls are transport errors without the url`() {
        val client = AndroidHttp(inspectProxy = null, inspectCas = emptyList())
        for (url in listOf("file:///etc/passwd", "ftp://example.com/x", "not a url?token=secret")) {
            val error = assertFailsWith<TransportError> {
                // Bounded like every other send here: a regression that tries
                // to dial the ftp URL must fail, not hang the suite.
                runBlocking {
                    withTimeout(10_000) {
                        client.send(HttpRequest("GET", url, emptyList(), ByteArray(0), 5_000u, 5_000u, null))
                    }
                }
            }
            // The generated TransportError carries its text in `reason`, not
            // Throwable.message (null here): pin the exact reason, which also
            // proves no part of the URL (the ?token=secret above) rides along.
            assertEquals("unsupported or malformed URL", (error as TransportError.Other).reason)
        }
    }

    @Test
    fun `framing headers, status range and web urls are shared by both transports`() {
        assertTrue(isFramingHeader("Content-Length"))
        assertTrue(isFramingHeader("transfer-encoding"))
        assertFalse(isFramingHeader("Content-Type"))
        assertTrue(isValidHttpStatus(100))
        assertTrue(isValidHttpStatus(999))
        assertFalse(isValidHttpStatus(99))
        assertFalse(isValidHttpStatus(1000))
        assertFalse(isValidHttpStatus(-1))
        assertTrue(isWebUrl("https://example.com/x"))
        assertTrue(isWebUrl("http://example.com/x"))
        assertFalse(isWebUrl("file:///etc/passwd"))
        assertFalse(isWebUrl("not a url?token=secret"))
    }

    @Test
    fun `erp hops are pinned to urlconnection whatever the engine setting`() {
        // Login must never ride Cronet (no connect timeout, redirect-by-cancel,
        // TLS as Other/sent-unknown): the exact ERP https host goes to the
        // HttpURLConnection client, everything else to the chosen stack.
        val seen = mutableListOf<String>()
        fun fake(name: String) = object : HttpClient {
            override suspend fun send(request: HttpRequest): HttpResponse {
                seen += name
                return HttpResponse(200u.toUShort(), emptyList(), request.url, ByteArray(0), null)
            }
        }
        val client = ErpPinnedHttpClient(erp = fake("urlconnection"), other = fake("cronet"))
        fun route(method: String, url: String): String {
            seen.clear()
            runBlocking {
                withTimeout(10_000) {
                    client.send(HttpRequest(method, url, emptyList(), ByteArray(0), 90_000u, 15_000u, null))
                }
            }
            return seen.single()
        }
        assertEquals("urlconnection", route("POST", "https://mitaoe.mastersofterp.in/erp/login"))
        assertEquals("urlconnection", route("GET", "https://mitaoe.mastersofterp.in/erp/content"))
        assertEquals("urlconnection", route("GET", "https://MITAOE.MASTERSOFTERP.IN:443/erp/content"))
        assertEquals("cronet", route("GET", "https://github.com/kunal4060/mitaoe-mate"))
        // Lookalikes and disguises do not borrow the pin.
        assertEquals("cronet", route("GET", "https://sub.mitaoe.mastersofterp.in/erp/content"))
        assertEquals("cronet", route("GET", "https://mitaoe.mastersofterp.in.evil.example/erp/login"))
        assertEquals("cronet", route("GET", "https://mitaoe.mastersofterp.in@evil.example/erp/login"))
        assertEquals("cronet", route("GET", "https://mitaoe.mastersofterp.in:8443/erp/login"))
        // Plain http is not the ERP origin Rust pins to; it keeps the other
        // stack (which still refuses non-web URLs itself).
        assertEquals("cronet", route("GET", "http://mitaoe.mastersofterp.in/erp/login"))
    }

    @Test
    fun `redirect hop returns 3xx with set-cookie and is not followed`() {
        // The login POST's answer: HttpURLConnection hands the 302 and its
        // Set-Cookie straight back for Rust to follow/store — no cancel race
        // that could drop the cookie or report the hop as failed.
        ServerSocket(0, 1, InetAddress.getLoopbackAddress()).use { server ->
            server.soTimeout = 5_000
            val requests = AtomicInteger(0)
            val workerError = AtomicReference<Throwable?>(null)
            val worker = thread(isDaemon = true) {
                try {
                    server.accept().use { socket ->
                        requests.incrementAndGet()
                        socket.soTimeout = 5_000
                        val reader = BufferedReader(InputStreamReader(socket.getInputStream()))
                        while (true) {
                            val line = reader.readLine() ?: break
                            if (line.isEmpty()) break
                        }
                        socket.getOutputStream().write(
                            (
                                "HTTP/1.1 302 Found\r\n" +
                                    "Location: /erp/content\r\n" +
                                    "Set-Cookie: JSESSIONID=abc123; Path=/erp\r\n" +
                                    "Content-Length: 0\r\nConnection: close\r\n\r\n"
                                ).toByteArray(),
                        )
                    }
                } catch (e: Throwable) {
                    workerError.set(e)
                }
            }
            val client = AndroidHttp(inspectProxy = null, inspectCas = emptyList())
            val response = runBlocking {
                withTimeout(10_000) {
                    client.send(
                        HttpRequest(
                            "POST",
                            "http://127.0.0.1:${server.localPort}/erp/login",
                            emptyList(),
                            "user=x".encodeToByteArray(),
                            5_000u,
                            5_000u,
                            null,
                        ),
                    )
                }
            }
            worker.join(5_000)
            assertFalse(worker.isAlive, "redirect worker did not finish")
            assertNull(workerError.get(), "redirect worker failed: ${workerError.get()}")
            assertEquals(1, requests.get(), "redirect must not be followed by the transport")
            assertEquals(302u.toUShort(), response.status)
            assertEquals(
                listOf("JSESSIONID=abc123; Path=/erp"),
                response.headers.filter { it.name.equals("set-cookie", ignoreCase = true) }.map { it.value },
            )
            assertEquals(
                listOf("/erp/content"),
                response.headers.filter { it.name.equals("location", ignoreCase = true) }.map { it.value },
            )
        }
    }

    @Test
    fun `failure slug is sanitized and kinds stay distinct`() {
        val progress = HopProgress().also { it.status = 200; it.bytesRead = 4096 }
        // The exception message (here quoting a URL with a secret) never
        // rides along: class, bytes and status only.
        val timeout = urlConnectionFailure(
            SocketTimeoutException("https://mitaoe.mastersofterp.in/login?token=secret"),
            progress,
        )
        assertTrue(timeout is TransportError.Timeout)
        assertEquals(
            "kind=timeout stack=urlconnection exc=SocketTimeoutException bytes=4096 status=200",
            (timeout as TransportError.Timeout).reason,
        )
        val connect = urlConnectionFailure(ConnectException("refused secret"), HopProgress())
        assertTrue(connect is TransportError.Connect)
        assertEquals(
            "kind=connect stack=urlconnection exc=ConnectException bytes=0 status=-",
            (connect as TransportError.Connect).reason,
        )
        // A generic SocketException is never-sent only while the connect
        // phase had not completed: the same "reset" after the POST went out
        // (or mid-body, status already seen) is sent-unknown, never a free
        // retry. DNS/TLS and the connect-phase refusals stay never-sent.
        val connectPhaseReset = urlConnectionFailure(SocketException("reset secret"), HopProgress())
        assertTrue(connectPhaseReset is TransportError.Connect)
        assertEquals(
            "kind=connect stack=urlconnection exc=SocketException bytes=0 status=-",
            (connectPhaseReset as TransportError.Connect).reason,
        )
        val sent = HopProgress().also { it.requestMayHaveBeenSent = true }
        val postSendReset = urlConnectionFailure(SocketException("reset secret"), sent)
        assertTrue(postSendReset is TransportError.Other)
        assertEquals(
            "kind=io stack=urlconnection exc=SocketException bytes=0 status=-",
            (postSendReset as TransportError.Other).reason,
        )
        val midBodyReset = urlConnectionFailure(
            SocketException("reset secret"),
            HopProgress().also { it.status = 200; it.bytesRead = 4096; it.requestMayHaveBeenSent = true },
        )
        assertTrue(midBodyReset is TransportError.Other)
        assertTrue(urlConnectionFailure(UnknownHostException("dns secret"), sent) is TransportError.Connect)
        assertTrue(urlConnectionFailure(SSLException("tls secret"), sent) is TransportError.Connect)
        assertTrue(urlConnectionFailure(NoRouteToHostException("route secret"), sent) is TransportError.Connect)
        assertTrue(urlConnectionFailure(ConnectException("refused secret"), sent) is TransportError.Connect)
        val io = urlConnectionFailure(IOException("dropped secret"), progress)
        assertTrue(io is TransportError.Other)
        assertEquals(
            "kind=io stack=urlconnection exc=IOException bytes=4096 status=200",
            (io as TransportError.Other).reason,
        )
        // Oversize is its own kind with the byte count that passed the
        // cap, not a generic io failure.
        val oversize = urlConnectionFailure(ResponseTooLargeException(16_777_217), progress)
        assertTrue(oversize is TransportError.Other)
        assertEquals(
            "kind=oversize stack=urlconnection exc=ResponseTooLargeException bytes=16777217 status=200",
            (oversize as TransportError.Other).reason,
        )
        val invalid = urlConnectionFailure(InvalidHttpStatusException(), progress)
        assertEquals(
            "kind=invalid_status stack=urlconnection exc=InvalidHttpStatusException bytes=4096 status=-",
            (invalid as TransportError.Other).reason,
        )
        // Builder-level sanitization: a hostile class name and an
        // out-of-range status cannot smuggle text into the slug.
        assertEquals(
            "kind=other stack=httpengine exc=BadClass bytes=- status=- code=-105",
            transportReason("other", "httpengine", "Bad Class/../secret", null, 99999, -105),
        )
    }

    @Test
    fun `socket reset after the POST was written is sent-unknown, not never-sent`() {
        // The server reads the whole POST, then resets without answering:
        // the ERP may have counted the attempt, so this must surface as
        // Other (sent-unknown), never Connect (never-sent / free retry).
        ServerSocket(0, 1, InetAddress.getLoopbackAddress()).use { server ->
            server.soTimeout = 5_000
            val workerError = AtomicReference<Throwable?>(null)
            val received = AtomicReference<String?>(null)
            val worker = thread(isDaemon = true) {
                try {
                    server.accept().use { socket ->
                        socket.soTimeout = 5_000
                        val reader = BufferedReader(InputStreamReader(socket.getInputStream()))
                        var contentLength = 0
                        while (true) {
                            val line = reader.readLine() ?: break
                            if (line.isEmpty()) break
                            if (line.startsWith("Content-Length:", ignoreCase = true)) {
                                contentLength = line.substringAfter(':').trim().toInt()
                            }
                        }
                        val body = CharArray(contentLength)
                        var read = 0
                        while (read < contentLength) {
                            val n = reader.read(body, read, contentLength - read)
                            if (n < 0) break
                            read += n
                        }
                        received.set(String(body, 0, read))
                        // RST, not a clean FIN: the client sees a reset while
                        // awaiting the response to a request fully sent.
                        socket.setSoLinger(true, 0)
                    }
                } catch (e: Throwable) {
                    workerError.set(e)
                }
            }
            val client = AndroidHttp(inspectProxy = null, inspectCas = emptyList())
            assertFailsWith<TransportError.Other> {
                runBlocking {
                    withTimeout(10_000) {
                        client.send(
                            HttpRequest(
                                "POST",
                                "http://127.0.0.1:${server.localPort}/erp/login",
                                emptyList(),
                                "user=x".encodeToByteArray(),
                                5_000u,
                                5_000u,
                                null,
                            ),
                        )
                    }
                }
            }
            worker.join(5_000)
            assertFalse(worker.isAlive, "reset worker did not finish")
            assertNull(workerError.get(), "reset worker failed: ${workerError.get()}")
            assertEquals("user=x", received.get(), "server must have received the full POST body")
        }
    }

    @Test
    fun `readBounded truncates past the cap instead of throwing the hop away`() {
        val progress = HopProgress()
        val whole = readBounded(ByteArrayInputStream(ByteArray(100)), 1024, progress)
        assertEquals(100, whole.bytes.size)
        assertNull(whole.overCapBytes)
        assertEquals(100L, progress.bytesRead)
        // Exactly at the cap is whole, not truncated.
        val atCap = readBounded(ByteArrayInputStream(ByteArray(1024) { 7 }), 1024, progress)
        assertEquals(1024, atCap.bytes.size)
        assertNull(atCap.overCapBytes)
        // Past it: the prefix is exactly the cap and the signal names how
        // many bytes had been seen — the hop answers, it does not throw.
        val over = readBounded(ByteArrayInputStream(ByteArray(4096) { 7 }), 1024, progress)
        assertEquals(1024, over.bytes.size)
        assertTrue(over.bytes.all { it == 7.toByte() })
        assertTrue((over.overCapBytes ?: 0) > 1024, "overCapBytes=${over.overCapBytes}")
        assertEquals(over.overCapBytes, progress.bytesRead)
    }

    @Test
    fun `over-cap hop preserves status headers and set-cookie with truncated body`() {
        ServerSocket(0, 1, InetAddress.getLoopbackAddress()).use { server ->
            server.soTimeout = 5_000
            val workerError = AtomicReference<Throwable?>(null)
            val worker = thread(isDaemon = true) {
                try {
                    server.accept().use { socket ->
                        socket.soTimeout = 5_000
                        val reader = BufferedReader(InputStreamReader(socket.getInputStream()))
                        while (true) {
                            val line = reader.readLine() ?: break
                            if (line.isEmpty()) break
                        }
                        val out = socket.getOutputStream()
                        out.write(
                            ("HTTP/1.1 302 Found\r\n" +
                                "Location: /erp/content\r\n" +
                                "Set-Cookie: JSESSIONID=abc123; Path=/erp; Secure; HttpOnly\r\n" +
                                "Set-Cookie: prefs=dark; Path=/\r\n" +
                                "Content-Length: 4096\r\nConnection: close\r\n\r\n").toByteArray(),
                        )
                        out.write(ByteArray(4096) { 'x'.code.toByte() })
                        out.flush()
                    }
                } catch (e: Throwable) {
                    workerError.set(e)
                }
            }
            // A 1 KiB cap stands in for the 16 MiB one (same code path).
            val client = AndroidHttp(inspectProxy = null, inspectCas = emptyList(), maxInMemoryBodyBytes = 1024)
            val response = runBlocking {
                withTimeout(10_000) {
                    client.send(HttpRequest("POST", "http://127.0.0.1:${server.localPort}/login", emptyList(), ByteArray(0), 5_000u, 5_000u, null))
                }
            }
            worker.join(5_000)
            assertFalse(worker.isAlive, "over-cap worker did not finish")
            assertNull(workerError.get(), "over-cap worker failed: ${workerError.get()}")
            // Never a generic Other discarding the hop: status, Location and
            // both Set-Cookie values survive, body is the truncated prefix,
            // and savedSize (no downloadTo was asked for) is the signal.
            assertEquals(302u.toUShort(), response.status)
            assertEquals(
                listOf("JSESSIONID=abc123; Path=/erp; Secure; HttpOnly", "prefs=dark; Path=/"),
                response.headers.filter { it.name.equals("set-cookie", ignoreCase = true) }.map { it.value },
            )
            assertEquals(
                listOf("/erp/content"),
                response.headers.filter { it.name.equals("location", ignoreCase = true) }.map { it.value },
            )
            assertEquals(1024, response.body.size)
            assertTrue(response.body.all { it == 'x'.code.toByte() })
            assertTrue((response.savedSize ?: 0uL) > 1024uL, "savedSize=${response.savedSize}")
        }
    }

    @Test
    fun `whole-hop timeout slug names stack and progress without the url`() {
        ServerSocket(0, 1, InetAddress.getLoopbackAddress()).use { server ->
            server.soTimeout = 5_000
            val worker = thread(isDaemon = true) {
                runCatching {
                    server.accept().use { socket ->
                        socket.soTimeout = 5_000
                        val reader = BufferedReader(InputStreamReader(socket.getInputStream()))
                        while (true) {
                            val line = reader.readLine() ?: break
                            if (line.isEmpty()) break
                        }
                        Thread.sleep(2_000)
                    }
                }
            }
            val client = AndroidHttp(inspectProxy = null, inspectCas = emptyList())
            val error = assertFailsWith<TransportError.Timeout> {
                runBlocking {
                    withTimeout(10_000) {
                        client.send(
                            HttpRequest("GET", "http://127.0.0.1:${server.localPort}/login?token=secret", emptyList(), ByteArray(0), 300u, 5_000u, null),
                        )
                    }
                }
            }
            // Either the whole-hop timer or the socket read timeout may
            // settle first; both are the timeout kind on this stack,
            // with no URL/secret in the reason.
            assertTrue(error.reason.startsWith("kind=timeout stack=urlconnection exc="), error.reason)
            assertTrue("secret" !in error.reason && "127.0.0.1" !in error.reason, error.reason)
            worker.join(5_000)
        }
    }

    @Test
    fun `engine log host strips userinfo and decoded encodings are known`() {
        assertEquals("example.com", logHost("https://user:pass@example.com:8443/path?q=1"))
        assertEquals("unknown", logHost("not a url"))
        assertTrue(isDecodedEncoding("gzip"))
        assertTrue(isDecodedEncoding("br, gzip"))
        assertFalse(isDecodedEncoding("zstd"))
        assertFalse(isDecodedEncoding("gzip, zstd"))
    }
}
