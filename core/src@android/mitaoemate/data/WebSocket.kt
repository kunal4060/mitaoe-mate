package mitaoemate.data

import java.io.BufferedInputStream
import java.io.BufferedOutputStream
import java.io.ByteArrayOutputStream
import java.io.DataInputStream
import java.io.EOFException
import java.io.InputStream
import java.net.InetSocketAddress
import java.net.ProtocolException
import java.net.Socket
import java.net.SocketException
import java.net.URI
import java.net.UnknownServiceException
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Base64
import java.util.concurrent.atomic.AtomicBoolean
import javax.net.ssl.HttpsURLConnection
import javax.net.ssl.SNIHostName
import javax.net.ssl.SSLPeerUnverifiedException
import javax.net.ssl.SSLSocket
import javax.net.ssl.SSLSocketFactory
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.asExecutor
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

internal const val OP_CONTINUATION = 0x0
internal const val OP_TEXT = 0x1
internal const val OP_BINARY = 0x2
internal const val OP_CLOSE = 0x8
internal const val OP_PING = 0x9
internal const val OP_PONG = 0xA

/** Connect and HTTP upgrade response timeout (ms). */
private const val CONNECT_MS = 10_000
private const val HANDSHAKE_READ_MS = 10_000

/** A backstop only: Rust drops a socket silent for 30 s (the peer pings regularly). */
private const val IDLE_MS = 60_000

/**
 * The account proof's: its verifier may queue the socket for a minute before it starts, pinging
 * but sending nothing; Rust's deadline ends the proof.
 */
internal const val PROOF_IDLE_MS = 90_000

/** How long a close waits for the other side's close before the socket is shut. */
internal const val CLOSE_WAIT_MS = 5_000L

/** The largest message read by default (socket snapshots); a bigger one fails the socket. */
internal const val MAX_MESSAGE = 64 shl 20

/** Proof sockets carry small TLSNotary protocol frames only. */
internal const val PROOF_MAX_MESSAGE = 512 shl 10

/** Bounded outbound queue so a stalled peer cannot buffer unbounded frames in memory. */
private const val OUTBOX_CAPACITY = 256

/** Maximum number of status + header lines accepted in an HTTP upgrade response. */
private const val MAX_HEADER_LINES = 128

internal class Frame(val fin: Boolean, val opcode: Int, val payload: ByteArray, val masked: Boolean = false)

internal class Refused(val code: Int, val body: ByteArray = ByteArray(0)) : ProtocolException("HTTP $code")

internal interface SocketEvents {
    fun opened()
    fun text(text: String)
    fun binary(data: ByteArray) = Unit
    fun closed(reason: String, refused: Refused? = null)
}

/**
 * A small RFC 6455 client over a plain [Socket] (wss: TLS with SNI and the platform's hostname
 * check; ws only to hosts the network security config lets in clear), for the socket
 * socket and the account proof's (`AndroidNetPort`). One coroutine on
 * [scope] connects and then reads; another writes the queued frames in order. So [send] and
 * [disconnect] never block or call [events], and [events] hears [SocketEvents.opened] once the
 * upgrade is accepted, each message, and exactly one [SocketEvents.closed]: "closed <code>" after
 * a close frame, "ProtocolException HTTP <code>" when the upgrade was refused, else the failure's
 * class only (a message can quote the URL). Logs nothing: Rust logs the connection.
 */
internal class WebSocket(
    private val url: String,
    private val events: SocketEvents,
    private val scope: CoroutineScope,
    private val tlsFactory: SSLSocketFactory,
    private val cleartext: (String) -> Boolean,
    private val headers: List<Pair<String, String>> = emptyList(),
    private val idleMs: Int = IDLE_MS,
    private val maxMessage: Int = MAX_MESSAGE,
) {
    private val outbox = Channel<ByteArray>(OUTBOX_CAPACITY)
    private val closing = AtomicBoolean()
    private val upgraded = AtomicBoolean()
    private val started = AtomicBoolean()
    private val socket = Socket()
    private var writer: Job? = null

    fun start() {
        // A second start would run two readers over one socket and report
        // closed twice; only the first counts.
        if (started.compareAndSet(false, true)) scope.launch { run() }
    }

    fun send(text: String): Boolean {
        val bytes = text.encodeToByteArray()
        return bytes.size <= maxMessage && !closing.get() && outbox.trySend(masked(OP_TEXT, bytes)).isSuccess
    }

    fun sendBinary(data: ByteArray): Boolean =
        data.size <= maxMessage && !closing.get() && outbox.trySend(masked(OP_BINARY, data)).isSuccess

    fun disconnect() {
        if (!startClose()) return
        if (!upgraded.get()) {
            // Before upgrade completes there is no writer to send a close frame; shut the socket now.
            Dispatchers.IO.asExecutor().execute { runCatching { socket.close() } }
            return
        }
        scope.launch {
            delay(CLOSE_WAIT_MS)
            runCatching { socket.close() }
        }
    }

    private fun startClose(): Boolean {
        if (!closing.compareAndSet(false, true)) return false
        outbox.trySend(masked(OP_CLOSE, byteArrayOf((1000 shr 8).toByte(), 1000.toByte())))
        outbox.close()
        return true
    }

    /** Delivers one [events] callback; a handler throw never escapes into the socket's coroutines. */
    private fun notify(block: () -> Unit) {
        try {
            block()
        } catch (_: Exception) {
            // Logs nothing, as everywhere here: Rust logs the connection,
            // and the handler's own failure is its owner's to surface.
        }
    }

    private suspend fun run() {
        var top = socket
        var refused: Refused? = null
        val reason = try {
            val uri = URI(url)
            // Only ws/wss, any case: anything else (https:, a typo) must not
            // fall through to a cleartext upgrade carrying the caller's headers.
            val scheme = uri.scheme?.lowercase()
            if (scheme != "ws" && scheme != "wss") throw ProtocolException("scheme")
            val secure = scheme == "wss"
            val host = uri.host ?: throw ProtocolException("no host")
            val port = uri.port.takeIf { it != -1 } ?: if (secure) 443 else 80
            if (port !in 1..65535) throw ProtocolException("port")
            if (!secure && !cleartext(host)) throw UnknownServiceException("cleartext not permitted")
            if (closing.get()) throw SocketException("closed")
            socket.connect(InetSocketAddress(host, port), CONNECT_MS)
            socket.soTimeout = HANDSHAKE_READ_MS
            socket.tcpNoDelay = true
            if (secure) top = tls(host, port)
            val input = BufferedInputStream(top.getInputStream())
            val output = BufferedOutputStream(top.getOutputStream())
            val key = Base64.getEncoder().encodeToString(ByteArray(16).also(random::nextBytes))
            output.write(upgradeRequest(uri, key, headers).encodeToByteArray())
            output.flush()
            checkUpgrade(readHead(input), key, input)
            socket.soTimeout = idleMs
            writer = scope.launch {
                try {
                    for (frame in outbox) {
                        output.write(frame)
                        output.flush()
                    }
                } catch (_: Exception) {
                    // Not IOException alone: any writer failure must shut
                    // the socket so the reader reports the close, instead
                    // of dying uncaught in the socket scope.
                    runCatching { socket.close() }
                }
            }
            upgraded.set(true)
            if (closing.get()) {
                runCatching { socket.close() }
                throw SocketException("closed")
            }
            notify { events.opened() }
            read(input)
        } catch (e: Refused) {
            refused = e
            "ProtocolException HTTP ${e.code}"
        } catch (e: Exception) {
            e::class.java.simpleName
        }
        closing.set(true)
        outbox.close()
        runCatching { top.close() }
        runCatching { socket.close() }
        // Outside the try above, a throwing closed handler escaped the
        // launched coroutine uncaught and crashed the process.
        notify { events.closed(reason, refused) }
    }

    private fun tls(host: String, port: Int): Socket = (tlsFactory.createSocket(socket, host, port, true) as SSLSocket).apply {
        // Not for IP literals, which SNI can't carry. A single-label hostname
        // ending in a digit ("server1") is not an IPv4 literal and still
        // needs SNI or the peer may serve the wrong certificate/vhost.
        val ipv4 = host.split('.').let { it.size == 4 && it.all { part -> part.isNotEmpty() && part.all(Char::isDigit) } }
        if (':' !in host && !ipv4) sslParameters = sslParameters.apply { serverNames = listOf(SNIHostName(host)) }
        startHandshake()
        if (!HttpsURLConnection.getDefaultHostnameVerifier().verify(host, session)) throw SSLPeerUnverifiedException("hostname")
    }

    private suspend fun read(input: InputStream): String {
        val message = ByteArrayOutputStream()
        var type: Int? = null
        while (true) {
            val frame = readFrame(input, maxMessage)
            // RFC 6455 §5.1: a server must not mask; a masked frame is a
            // protocol failure, not something to silently unmask.
            if (frame.masked) throw ProtocolException("masked server frame")
            when (frame.opcode) {
                OP_TEXT, OP_BINARY, OP_CONTINUATION -> {
                    if ((frame.opcode == OP_CONTINUATION) != (type != null)) throw ProtocolException("bad fragment")
                    if (type == null) type = frame.opcode
                    // Checked before the write, so fragments cannot allocate
                    // past the cap on their way to being refused.
                    if (message.size() + frame.payload.size > maxMessage) throw ProtocolException("message too big")
                    message.write(frame.payload)
                    if (frame.fin) {
                        // A throwing handler must not kill the socket (or
                        // be misreported as its failure): the frame is
                        // dropped and reading continues.
                        if (type == OP_TEXT) {
                            val text = decodeUtf8(message.toByteArray())
                            notify { events.text(text) }
                        } else {
                            val data = message.toByteArray()
                            notify { events.binary(data) }
                        }
                        message.reset()
                        type = null
                    }
                }
                OP_PING -> if (!outbox.trySend(masked(OP_PONG, frame.payload)).isSuccess && !closing.get()) {
                    // A dropped pong is not silent recovery: the peer's idle
                    // check will kill this socket anyway, and a full outbox
                    // means the writer is stalled. Fail now instead of
                    // reading on as if the ping had been answered.
                    runCatching { socket.close() }
                    throw ProtocolException("pong queue full")
                }
                OP_PONG -> Unit
                OP_CLOSE -> {
                    val p = frame.payload
                    if (p.size == 1) throw ProtocolException("bad close frame")
                    val code = if (p.size >= 2) ((p[0].toInt() and 0xff) shl 8) or (p[1].toInt() and 0xff) else 1005
                    if (p.size >= 2 && code !in 3000..4999 &&
                        (code !in 1000..1014 || code == 1004 || code == 1005 || code == 1006)
                    ) throw ProtocolException("bad close code")
                    startClose()
                    withTimeoutOrNull(CLOSE_WAIT_MS) { writer?.join() }
                    return "closed $code"
                }
                else -> throw ProtocolException("opcode ${frame.opcode}")
            }
        }
    }

    private companion object {
        val random = SecureRandom()

        fun masked(opcode: Int, payload: ByteArray) = frame(opcode, payload, ByteArray(4).also(random::nextBytes))
    }
}

internal fun frame(opcode: Int, payload: ByteArray, mask: ByteArray? = null, fin: Boolean = true): ByteArray {
    val out = ByteArrayOutputStream(payload.size + 14)
    out.write((if (fin) 0x80 else 0) or opcode)
    val maskBit = if (mask != null) 0x80 else 0
    when {
        payload.size < 126 -> out.write(maskBit or payload.size)
        payload.size <= 0xffff -> {
            out.write(maskBit or 126)
            out.write(payload.size shr 8)
            out.write(payload.size)
        }
        else -> {
            out.write(maskBit or 127)
            for (shift in 56 downTo 0 step 8) out.write((payload.size.toLong() shr shift).toInt())
        }
    }
    if (mask == null) return out.apply { write(payload) }.toByteArray()
    out.write(mask)
    return out.apply { write(payload.xor(mask)) }.toByteArray()
}

internal fun readFrame(input: InputStream, maxMessage: Int = MAX_MESSAGE): Frame {
    val data = DataInputStream(input)
    val b0 = data.readUnsignedByte()
    val b1 = data.readUnsignedByte()
    if (b0 and 0x70 != 0) throw ProtocolException("reserved bits")
    val opcode = b0 and 0x0f
    val fin = b0 and 0x80 != 0
    val length = when (val n = b1 and 0x7f) {
        // RFC 6455 §5.2: the minimal length encoding must be used.
        126 -> data.readUnsignedShort().toLong().also {
            if (it < 126) throw ProtocolException("non-minimal length")
        }
        127 -> data.readLong().also {
            if (it in 0..0xffff) throw ProtocolException("non-minimal length")
        }
        else -> n.toLong()
    }
    if (opcode >= OP_CLOSE && (length > 125 || !fin)) throw ProtocolException("bad control frame")
    if (length !in 0..maxMessage.toLong()) throw ProtocolException("frame too big")
    val mask = if (b1 and 0x80 != 0) ByteArray(4).also(data::readFully) else null
    val payload = ByteArray(length.toInt()).also(data::readFully)
    return Frame(fin, opcode, mask?.let(payload::xor) ?: payload, masked = mask != null)
}

private fun ByteArray.xor(mask: ByteArray) = ByteArray(size) { (this[it].toInt() xor mask[it % 4].toInt()).toByte() }

private val RESERVED_HEADERS = setOf(
    "host", "upgrade", "connection", "sec-websocket-key", "sec-websocket-version",
    "content-length", "transfer-encoding",
)

/** Strict UTF-8 for a text message: malformed input fails the socket (RFC 6455
 * §8.1) instead of reaching the caller with replacement characters. */
internal fun decodeUtf8(bytes: ByteArray): String = try {
    Charsets.UTF_8.newDecoder()
        .onMalformedInput(java.nio.charset.CodingErrorAction.REPORT)
        .onUnmappableCharacter(java.nio.charset.CodingErrorAction.REPORT)
        .decode(java.nio.ByteBuffer.wrap(bytes)).toString()
} catch (e: java.nio.charset.CharacterCodingException) {
    throw ProtocolException("invalid UTF-8").apply { initCause(e) }
}

internal fun upgradeRequest(url: URI, key: String, headers: List<Pair<String, String>> = emptyList()): String {
    for ((name, value) in headers) {
        // ASCII token names only (Char.isLetterOrDigit also admits Unicode
        // letters, which are not RFC 7230 token characters and would go out
        // as raw UTF-8 in the request head), ASCII values with no controls,
        // and none of the headers this request sets itself — a duplicate
        // Host/Key/Upgrade would smuggle a second, conflicting handshake
        // past the peer.
        if (name.isEmpty() ||
            name.any { it !in 'a'..'z' && it !in 'A'..'Z' && it !in '0'..'9' && it !in "!#$%&'*+-.^_`|~" } ||
            value.any { it.code < 0x20 || it.code >= 0x7f } ||
            name.lowercase() in RESERVED_HEADERS
        ) {
            throw ProtocolException("invalid header")
        }
    }
    val path = url.rawPath.ifEmpty { "/" } + (url.rawQuery?.let { "?$it" } ?: "")
    val hostName = url.host?.let { if (':' in it && !it.startsWith("[")) "[$it]" else it }
    val host = if (url.port == -1) hostName else "$hostName:${url.port}"
    val extra = headers.joinToString("") { (name, value) -> "$name: $value\r\n" }
    return "GET $path HTTP/1.1\r\nHost: $host\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n" +
        "Sec-WebSocket-Key: $key\r\nSec-WebSocket-Version: 13\r\n$extra\r\n"
}

internal fun readBody(head: List<String>, input: InputStream): ByteArray {
    // A refused upgrade's body is diagnostic only, bounded to 8 KiB either
    // framing. Duplicate/conflicting Content-Length is ambiguous framing,
    // not first-wins; chunked (what many servers actually send) is decoded
    // instead of silently returning an empty refusal body.
    val lengths = head.filter { it.startsWith("content-length:", ignoreCase = true) }
        .map { it.substringAfter(':').trim().toIntOrNull() }
    if (lengths.size > 1 && lengths.distinct().size > 1) return ByteArray(0)
    val chunked = head.any {
        it.startsWith("transfer-encoding:", ignoreCase = true) &&
            it.substringAfter(':').split(',').any { token -> token.trim().equals("chunked", ignoreCase = true) }
    }
    if (chunked && lengths.isNotEmpty()) return ByteArray(0)
    return runCatching {
        val data = DataInputStream(input)
        if (!chunked) {
            val length = lengths.firstOrNull()?.coerceIn(0, 8192) ?: return ByteArray(0)
            return ByteArray(length).also(data::readFully)
        }
        val out = ByteArrayOutputStream()
        while (true) {
            // One size line only (readHead would consume chunk data too).
            val sizeLine = run {
                val line = StringBuilder()
                while (true) {
                    val b = data.read()
                    if (b == -1) return ByteArray(0)
                    if (b == '\n'.code) break
                    line.append(b.toChar())
                    if (line.length > 8192) return ByteArray(0)
                }
                line.trimEnd('\r').toString()
            }
            val size = sizeLine.substringBefore(';').trim().toIntOrNull(16) ?: return ByteArray(0)
            if (size < 0) return ByteArray(0)
            if (size == 0) break
            if (out.size() + size > 8192) return ByteArray(0)
            val chunk = ByteArray(size).also(data::readFully)
            out.write(chunk)
            // Chunk data is followed by CRLF.
            if (data.readUnsignedByte() != '\r'.code || data.readUnsignedByte() != '\n'.code) return ByteArray(0)
        }
        out.toByteArray()
    }.getOrDefault(ByteArray(0))
}

internal fun readHead(input: InputStream): List<String> {
    val lines = mutableListOf<String>()
    val line = StringBuilder()
    while (true) {
        val b = input.read()
        if (b == -1) throw EOFException()
        if (b != '\n'.code) {
            line.append(b.toChar())
            if (line.length > 8192) throw ProtocolException("header too long")
            continue
        }
        val text = line.trimEnd('\r').toString()
        if (text.isEmpty()) return lines
        if (lines.size >= MAX_HEADER_LINES) throw ProtocolException("too many headers")
        lines += text
        line.clear()
    }
}

internal fun checkUpgrade(head: List<String>, key: String, input: InputStream? = null) {
    val code = head.firstOrNull()?.split(' ')?.getOrNull(1)?.toIntOrNull() ?: throw ProtocolException("bad status line")
    // A status is three digits: anything else is a malformed status line, not a
    // refusal — carrying it on would wrap it in the proof port's UShort code
    // (99999 -> 34463, -1 -> 65535) and report a refusal that never happened.
    if (code !in 100..999) throw ProtocolException("bad status line")
    if (code != 101) throw Refused(code, input?.let { readBody(head, it) } ?: ByteArray(0))
    val headerPairs = head.drop(1).map { it.substringBefore(':').trim().lowercase() to it.substringAfter(':').trim() }
    // A duplicated handshake header is ambiguous (last-wins here, first-wins
    // elsewhere): refuse rather than pick one.
    if (headerPairs.count { it.first in setOf("upgrade", "connection", "sec-websocket-accept") } !=
        headerPairs.map { it.first }.filter { it in setOf("upgrade", "connection", "sec-websocket-accept") }.distinct().size
    ) throw ProtocolException("duplicate upgrade header")
    val headers = headerPairs.toMap()
    val connectionTokens = headers["connection"]?.split(',')?.map { it.trim().lowercase() }.orEmpty()
    if (!headers["upgrade"].equals("websocket", ignoreCase = true) || "upgrade" !in connectionTokens) {
        throw ProtocolException("not an upgrade")
    }
    if (headers["sec-websocket-accept"] != accept(key)) throw ProtocolException("bad Sec-WebSocket-Accept")
}

internal fun accept(key: String): String =
    Base64.getEncoder().encodeToString(MessageDigest.getInstance("SHA-1").digest((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encodeToByteArray()))
