package mitaoemate.host

import java.io.BufferedReader
import java.io.InputStreamReader
import java.net.InetAddress
import java.net.ServerSocket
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
    fun `engine log host strips userinfo and decoded encodings are known`() {
        assertEquals("example.com", logHost("https://user:pass@example.com:8443/path?q=1"))
        assertEquals("unknown", logHost("not a url"))
        assertTrue(isDecodedEncoding("gzip"))
        assertTrue(isDecodedEncoding("br, gzip"))
        assertFalse(isDecodedEncoding("zstd"))
        assertFalse(isDecodedEncoding("gzip, zstd"))
    }
}
