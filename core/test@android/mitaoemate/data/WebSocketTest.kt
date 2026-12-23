package mitaoemate.data

import java.io.BufferedInputStream
import java.io.ByteArrayInputStream
import java.io.OutputStream
import java.net.InetAddress
import java.net.ProtocolException
import java.net.ServerSocket
import java.net.Socket
import java.net.URI
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong
import javax.net.ssl.SSLSocketFactory
import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertContentEquals
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertIs
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.CoroutineExceptionHandler
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.cancel
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import mitaoemate.core.ProofOpened
import mitaoemate.core.Header
import mitaoemate.core.ProofFrame
import mitaoemate.host.AndroidNetPort
import mitaoemate.host.WsSink

class WebSocketTest {
    private val mask = byteArrayOf(0x37, 0xfa.toByte(), 0x21, 0x3d)

    @Test
    fun `a short masked frame matches RFC 6455's example`() {
        // RFC 6455 §5.7: a masked "Hello".
        val expected = byteArrayOf(0x81.toByte(), 0x85.toByte(), 0x37, 0xfa.toByte(), 0x21, 0x3d, 0x7f, 0x9f.toByte(), 0x4d, 0x51, 0x58)
        assertContentEquals(expected, frame(OP_TEXT, "Hello".encodeToByteArray(), mask))
        val read = readFrame(ByteArrayInputStream(expected))
        assertTrue(read.fin)
        assertEquals(OP_TEXT, read.opcode)
        assertEquals("Hello", read.payload.decodeToString())
    }

    @Test
    fun `lengths over 125 take 16 bits and over 65535 take 64`() {
        for ((size, marker, header) in listOf(Triple(300, 126, 4), Triple(70_000, 127, 10))) {
            val payload = ByteArray(size) { it.toByte() }
            val bytes = frame(OP_BINARY, payload, mask)
            assertEquals(0x80 or marker, bytes[1].toInt() and 0xff)
            assertEquals(header + 4 + size, bytes.size)
            val length = (2 until header).fold(0L) { n, i -> (n shl 8) or (bytes[i].toLong() and 0xff) }
            assertEquals(size.toLong(), length)
            assertFalse(bytes.copyOfRange(header + 4, bytes.size).contentEquals(payload), "masked on the wire")
            assertContentEquals(payload, readFrame(ByteArrayInputStream(bytes)).payload)
            // A server's frame: unmasked.
            assertContentEquals(payload, readFrame(ByteArrayInputStream(frame(OP_BINARY, payload))).payload)
        }
    }

    @Test
    fun `bad frames are refused`() {
        val rsv = byteArrayOf(0xc1.toByte(), 0)
        assertFailsWith<ProtocolException> { readFrame(ByteArrayInputStream(rsv)) }
        val longPing = frame(OP_PING, ByteArray(126))
        assertFailsWith<ProtocolException> { readFrame(ByteArrayInputStream(longPing)) }
        val fragmentedClose = frame(OP_CLOSE, ByteArray(2), fin = false)
        assertFailsWith<ProtocolException> { readFrame(ByteArrayInputStream(fragmentedClose)) }
        // Non-minimal length: 5 carried in 16 bits.
        val nonMinimal = byteArrayOf(0x81.toByte(), 126, 0, 5, 1, 2, 3, 4, 5)
        assertFailsWith<ProtocolException> { readFrame(ByteArrayInputStream(nonMinimal)) }
        // A masked frame is flagged so the reader can refuse a masking server.
        assertTrue(readFrame(ByteArrayInputStream(frame(OP_TEXT, "hi".encodeToByteArray(), mask))).masked)
        assertFalse(readFrame(ByteArrayInputStream(frame(OP_TEXT, "hi".encodeToByteArray()))).masked)
        // Malformed UTF-8 in a text message fails instead of being replaced.
        assertFailsWith<ProtocolException> { decodeUtf8(byteArrayOf(0xc3.toByte(), 0x28)) }
        assertEquals("héllo", decodeUtf8("héllo".encodeToByteArray()))
    }

    @Test
    fun `the handshake checks Sec-WebSocket-Accept`() {
        // RFC 6455 §1.3's example key and answer.
        val key = "dGhlIHNhbXBsZSBub25jZQ=="
        assertEquals("s3pPLMBiTxaQ9kYGzzhZRbK+xOo=", accept(key))
        val ok = listOf("HTTP/1.1 101 Switching Protocols", "Upgrade: websocket", "Connection: Upgrade", "Sec-WebSocket-Accept: ${accept(key)}")
        checkUpgrade(ok, key)
        assertFailsWith<ProtocolException> { checkUpgrade(ok.dropLast(1) + "Sec-WebSocket-Accept: AAAA", key) }
        assertFailsWith<ProtocolException> { checkUpgrade(ok - "Upgrade: websocket", key) }
        assertEquals(401, assertFailsWith<Refused> { checkUpgrade(listOf("HTTP/1.1 401 Unauthorized"), key) }.code)
        // A non-three-digit status is malformed, not a refusal: carrying it on
        // would wrap it in the proof port's UShort code (99999 -> 34463).
        for (status in listOf("HTTP/1.1 99999 Nope", "HTTP/1.1 -1 Nope", "HTTP/1.1 99 Nope")) {
            val error = assertFailsWith<ProtocolException> { checkUpgrade(listOf(status), key) }
            assertFalse(error is Refused, "malformed status reported as refusal: $status")
        }
        val request = upgradeRequest(URI("ws://127.0.0.1:3210/api/sync?x=1"), key)
        assertTrue(request.startsWith("GET /api/sync?x=1 HTTP/1.1\r\nHost: 127.0.0.1:3210\r\n"))
        assertTrue(request.endsWith("Sec-WebSocket-Version: 13\r\n\r\n"))
    }

    @Test
    fun `readHead rejects excessive header lines and upgradeRequest rejects CRLF injection`() {
        val key = "dGhlIHNhbXBsZSBub25jZQ=="
        val uri = URI("ws://127.0.0.1:3210/proof")
        assertFailsWith<ProtocolException> { upgradeRequest(uri, key, listOf("X-Bad\r\nEvil" to "1")) }
        assertFailsWith<ProtocolException> { upgradeRequest(uri, key, listOf("X-Bad" to "1\r\nInjected: yes")) }
        assertFailsWith<ProtocolException> { upgradeRequest(uri, key, listOf("X-Bad" to "1\nInjected: yes")) }
        assertFailsWith<ProtocolException> { upgradeRequest(uri, key, listOf("X:Bad" to "1")) }
        assertFailsWith<ProtocolException> { upgradeRequest(uri, key, listOf("" to "1")) }
        // Headers the handshake sets itself cannot be duplicated by the caller.
        assertFailsWith<ProtocolException> { upgradeRequest(uri, key, listOf("Host" to "evil.example")) }
        assertFailsWith<ProtocolException> { upgradeRequest(uri, key, listOf("Sec-WebSocket-Key" to "AAAA")) }
        assertFailsWith<ProtocolException> { upgradeRequest(uri, key, listOf("X Bad" to "1")) }
        // A Unicode letter is not an RFC 7230 token character, and a non-ASCII
        // value would go out as raw UTF-8 in the request head.
        assertFailsWith<ProtocolException> { upgradeRequest(uri, key, listOf("X-Café" to "1")) }
        assertFailsWith<ProtocolException> { upgradeRequest(uri, key, listOf("X-Ok" to "café")) }
        // An IPv6 host is bracketed in the Host header.
        val v6 = upgradeRequest(URI("ws://[::1]:3210/proof"), key)
        assertTrue(v6.contains("\r\nHost: [::1]:3210\r\n"))

        val tooManyHeaders = buildString {
            append("HTTP/1.1 101 Switching Protocols\r\n")
            repeat(128) { append("X-H-$it: v\r\n") }
            append("\r\n")
        }
        assertFailsWith<ProtocolException> { readHead(ByteArrayInputStream(tooManyHeaders.encodeToByteArray())) }

        val oversizedForProof = frame(OP_BINARY, ByteArray(PROOF_MAX_MESSAGE + 1))
        assertFailsWith<ProtocolException> { readFrame(ByteArrayInputStream(oversizedForProof), PROOF_MAX_MESSAGE) }
    }

    // Loopback: a tiny server on this machine and the real client.

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    // Bounded accept: if the client never connects, handshake() must fail
    // the test, not hang the suite in accept() forever.
    private val server = ServerSocket(0, 1, InetAddress.getLoopbackAddress()).apply { soTimeout = 5_000 }
    private val nextWsId = AtomicLong(0L)
    private val events = LinkedBlockingQueue<String>()
    private val sink = object : WsSink {
        override fun onOpen(id: ULong) {
            events += "open"
        }

        override fun onText(id: ULong, text: String) {
            events += "text $text"
        }

        override fun onClosed(id: ULong, reason: String) {
            events += "closed: $reason"
        }
    }
    private lateinit var peer: Socket
    private lateinit var input: BufferedInputStream
    private lateinit var output: OutputStream

    @AfterTest
    fun stop() {
        if (::peer.isInitialized) peer.close()
        scope.cancel()
        server.close()
    }

    private fun next(): String = events.poll(5, TimeUnit.SECONDS) ?: error("no event")

    private class OpenWs(val port: AndroidNetPort, val id: ULong) {
        fun send(text: String): Boolean = port.wsSend(id, text)
        fun disconnect() = port.wsDisconnect(id)
    }

    private fun open(cleartext: Boolean = true, attached: Boolean = true): OpenWs {
        val port = AndroidNetPort(scope, SSLSocketFactory.getDefault() as SSLSocketFactory) { cleartext }
        if (attached) port.attach(sink)
        val id = nextWsId.incrementAndGet().toULong()
        port.wsOpen(id, "ws://127.0.0.1:${server.localPort}/api/sync")
        return OpenWs(port, id)
    }

    /** Takes the client's upgrade and answers it with [answer] (by default, the right 101). */
    private fun handshake(answer: (key: String) -> String = { "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept(it)}\r\n\r\n" }): List<String> {
        peer = server.accept().apply { soTimeout = 5_000 }
        input = BufferedInputStream(peer.getInputStream())
        output = peer.getOutputStream()
        val head = readHead(input)
        val key = head.first { it.startsWith("Sec-WebSocket-Key:") }.substringAfter(':').trim()
        write(answer(key).encodeToByteArray())
        return head
    }

    private fun write(bytes: ByteArray) {
        output.write(bytes)
        output.flush()
    }

    @Test
    fun `texts go masked and come back whole from fragments, pings get pongs`() {
        val socket = open()
        val head = handshake()
        assertEquals("GET /api/sync HTTP/1.1", head.first())
        assertEquals("open", next())

        assertTrue(socket.send("hi"))
        val sent = readFrame(input)
        // RFC 6455: a client must mask every frame it sends.
        assertTrue(sent.masked, "client text frame was not masked")
        assertEquals(OP_TEXT, sent.opcode)
        assertEquals("hi", sent.payload.decodeToString())

        write(frame(OP_TEXT, "hel".encodeToByteArray(), fin = false))
        write(frame(OP_PING, "p".encodeToByteArray()))
        write(frame(OP_CONTINUATION, "lo".encodeToByteArray(), fin = false))
        write(frame(OP_CONTINUATION, " there".encodeToByteArray()))
        val pong = readFrame(input)
        assertTrue(pong.masked, "client pong was not masked")
        assertEquals(OP_PONG, pong.opcode)
        assertEquals("p", pong.payload.decodeToString())
        assertEquals("text hello there", next())
        // Binary messages are dropped.
        write(frame(OP_BINARY, byteArrayOf(1)))
        write(frame(OP_TEXT, "after".encodeToByteArray()))
        assertEquals("text after", next())
        socket.disconnect()
        val closeFrame = readFrame(input)
        assertTrue(closeFrame.masked, "client close was not masked")
        assertEquals(OP_CLOSE, closeFrame.opcode)
    }

    @Test
    fun `ws events arriving before attach are buffered and flushed in order`() {
        val socket = open(attached = false)
        handshake()
        write(frame(OP_TEXT, "early".encodeToByteArray()))
        // Ping/pong syncs with the reader: the pong proves "early" was
        // already processed (buffered, or wrongly delivered) before the
        // isEmpty check, instead of racing a late wrongful delivery.
        write(frame(OP_PING, "sync".encodeToByteArray()))
        assertEquals(OP_PONG, readFrame(input).opcode)
        write(frame(OP_CLOSE, byteArrayOf(0x03, 0xe8.toByte())))
        assertEquals(OP_CLOSE, readFrame(input).opcode)
        assertTrue(events.isEmpty())
        socket.port.attach(sink)
        assertEquals("open", next())
        assertEquals("text early", next())
        assertEquals("closed: closed 1000", next())
    }

    @Test
    fun `the server's close is answered and reported with its code`() {
        open()
        handshake()
        assertEquals("open", next())
        write(frame(OP_CLOSE, byteArrayOf(0x03, 0xe9.toByte()))) // 1001
        val answer = readFrame(input)
        assertEquals(OP_CLOSE, answer.opcode)
        assertContentEquals(byteArrayOf(0x03, 0xe8.toByte()), answer.payload) // 1000
        assertEquals("closed: closed 1001", next())
    }

    @Test
    fun `disconnect sends close, refuses sends and reports the server's answer`() {
        val socket = open()
        handshake()
        assertEquals("open", next())
        socket.disconnect()
        assertFalse(socket.send("late"))
        val close = readFrame(input)
        assertEquals(OP_CLOSE, close.opcode)
        assertContentEquals(byteArrayOf(0x03, 0xe8.toByte()), close.payload)
        write(frame(OP_CLOSE, close.payload))
        assertEquals("closed: closed 1000", next())
        assertTrue(events.isEmpty())
    }

    @Test
    fun `a wrong accept, a refusal, a dropped connection and cleartext are failures`() {
        open()
        handshake { "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: AAAA\r\n\r\n" }
        assertEquals("closed: ProtocolException", next())
        peer.close()

        open()
        handshake { "HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\n\r\n" }
        assertEquals("closed: ProtocolException HTTP 401", next())
        peer.close()

        open()
        handshake()
        assertEquals("open", next())
        peer.close()
        assertEquals("closed: EOFException", next())

        open(cleartext = false)
        assertEquals("closed: UnknownServiceException", next())
    }

    private fun proof(port: AndroidNetPort, timeoutMs: UInt = 5_000u) = scope.async {
        port.proofWsOpen("ws://127.0.0.1:${server.localPort}/proof?ticket=t", listOf(Header("X-Test", "1")), timeoutMs)
    }

    @Test
    fun `the proof socket carries binary both ways and texts in order`() = runBlocking {
        val port = AndroidNetPort(scope, SSLSocketFactory.getDefault() as SSLSocketFactory) { true }
        val opened = proof(port)
        val head = handshake()
        assertTrue("X-Test: 1" in head)
        val id = assertIs<ProofOpened.Open>(withTimeout(5_000) { opened.await() }).id
        port.proofWsSend(id, ProofFrame.Binary(byteArrayOf(1, 2)))
        val sent = readFrame(input)
        assertTrue(sent.masked, "proof binary frame was not masked")
        assertEquals(OP_BINARY, sent.opcode)
        assertContentEquals(byteArrayOf(1, 2), sent.payload)
        port.proofWsSend(id, ProofFrame.Text("""{"reveal":"00"}"""))
        val sentText = readFrame(input)
        assertTrue(sentText.masked, "proof text frame was not masked")
        assertEquals(OP_TEXT, sentText.opcode)
        assertEquals("""{"reveal":"00"}""", sentText.payload.decodeToString())
        write(frame(OP_BINARY, byteArrayOf(3)))
        write(frame(OP_TEXT, "done".encodeToByteArray()))
        write(frame(OP_CLOSE, byteArrayOf(0x03, 0xe8.toByte())))
        assertContentEquals(byteArrayOf(3), (withTimeout(5_000) { port.proofWsReceive(id) } as ProofFrame.Binary).data)
        assertEquals("done", (withTimeout(5_000) { port.proofWsReceive(id) } as ProofFrame.Text).text)
        assertNull(withTimeout(5_000) { port.proofWsReceive(id) })
        port.proofWsShutdown(id)
    }

    @Test
    fun `a refused proof upgrade comes back with its status and body`() = runBlocking {
        val port = AndroidNetPort(scope, SSLSocketFactory.getDefault() as SSLSocketFactory) { true }
        val opened = proof(port)
        handshake { "HTTP/1.1 403 Forbidden\r\nContent-Length: 5\r\n\r\nnope!" }
        val answer = withTimeout(5_000) { opened.await() }
        val refused = assertIs<ProofOpened.Refused>(answer)
        assertEquals(403.toUShort(), refused.status)
        assertEquals("nope!", refused.body.decodeToString())
    }

    @Test
    fun `drainPendingWs exception does not wedge drainingWs`() {
        val socket = open(attached = false)
        handshake()
        write(frame(OP_TEXT, "first".encodeToByteArray()))
        write(frame(OP_TEXT, "second".encodeToByteArray()))
        // Wait briefly for the reader to buffer the open + two text frames while unattached.
        val threw = AtomicBoolean(false)
        val flakySink = object : WsSink {
            override fun onOpen(id: ULong) {
                if (threw.compareAndSet(false, true)) error("simulated JNI failure")
                events += "open"
            }

            override fun onText(id: ULong, text: String) {
                events += "text $text"
            }

            override fun onClosed(id: ULong, reason: String) {
                events += "closed: $reason"
            }
        }
        // Send a ping and wait for pong so we know open + first + second are already buffered.
        write(frame(OP_PING, "sync".encodeToByteArray()))
        assertEquals(OP_PONG, readFrame(input).opcode)

        assertFailsWith<IllegalStateException> { socket.port.attach(flakySink) }

        // A new frame must drain remaining buffered events and deliver itself in order (not wedged).
        write(frame(OP_TEXT, "third".encodeToByteArray()))
        assertEquals("text first", next())
        assertEquals("text second", next())
        assertEquals("text third", next())
        socket.disconnect()
        assertEquals(OP_CLOSE, readFrame(input).opcode)
    }

    @Test
    fun `a throwing closed handler does not escape the socket coroutine`() {
        // events.closed sat outside run()'s try: a handler throw escaped
        // the launched coroutine uncaught and crashed the process. A bad
        // scheme reaches closed with no network involved.
        val uncaught = LinkedBlockingQueue<Throwable>()
        val scope = CoroutineScope(
            SupervisorJob() + Dispatchers.IO +
                CoroutineExceptionHandler { _, e -> uncaught += e },
        )
        val closed = LinkedBlockingQueue<String>()
        val socket = WebSocket(
            "https://example.invalid/socket",
            object : SocketEvents {
                override fun opened() = Unit
                override fun text(text: String) = Unit
                override fun closed(reason: String, refused: Refused?) {
                    closed += reason
                    error("handler failure")
                }
            },
            scope,
            SSLSocketFactory.getDefault() as SSLSocketFactory,
            cleartext = { true },
        )
        socket.start()
        assertEquals("ProtocolException", closed.poll(5, TimeUnit.SECONDS))
        // Give a would-be uncaught throw its chance to land, then prove none did.
        Thread.sleep(250)
        assertTrue(uncaught.isEmpty(), "uncaught: $uncaught")
        scope.cancel()
    }

    @Test
    fun `cancelling proofWsOpen disconnects the underlying socket promptly`() = runBlocking {
        val port = AndroidNetPort(scope, SSLSocketFactory.getDefault() as SSLSocketFactory) { true }
        val pending = proof(port, timeoutMs = 30_000u)
        // Accept TCP and consume upgrade request, then intentionally withhold the 101 response.
        peer = server.accept().apply { soTimeout = 2_000 }
        input = BufferedInputStream(peer.getInputStream())
        readHead(input)

        withTimeout(5_000) { pending.cancelAndJoin() }

        // Socket must be closed immediately on cancellation rather than leaking or waiting 30 s.
        // No withTimeout around the read: it cannot interrupt a blocking
        // socket read, and its 2 s bound raced the peer's identical
        // soTimeout, so a leak surfaced as either exception at random.
        // The soTimeout alone bounds this read to 2 s (SocketTimeoutException
        // if the socket stayed open), and EOF proves the close.
        assertEquals(-1, input.read())
    }
}
