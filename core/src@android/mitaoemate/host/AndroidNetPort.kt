package mitaoemate.host

import android.content.Context
import android.os.Build
import android.security.NetworkSecurityPolicy
import java.io.EOFException
import java.net.ConnectException
import java.net.NoRouteToHostException
import java.net.SocketException
import java.net.SocketTimeoutException
import java.net.UnknownHostException
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong
import javax.net.ssl.SSLException
import javax.net.ssl.SSLHandshakeException
import javax.net.ssl.SSLPeerUnverifiedException
import javax.net.ssl.SSLSocketFactory
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.withTimeoutOrNull
import mitaoemate.core.Core
import mitaoemate.core.HttpResponse
import mitaoemate.core.NetPort
import mitaoemate.core.ProofOpened
import mitaoemate.core.TransportError
import mitaoemate.data.isErpHttpsUrl
import mitaoemate.data.PROOF_IDLE_MS
import mitaoemate.data.PROOF_MAX_MESSAGE
import mitaoemate.data.Refused
import mitaoemate.data.SocketEvents
import mitaoemate.data.WebSocket
import mitaoemate.core.Header
import mitaoemate.core.HttpRequest
import mitaoemate.core.ProofFrame

private val sockets = CoroutineScope(SupervisorJob() + Dispatchers.IO)

private val platformTls get() = SSLSocketFactory.getDefault() as SSLSocketFactory
private val platformCleartext: (String) -> Boolean get() = NetworkSecurityPolicy.getInstance()::isCleartextTrafficPermitted

internal interface WsSink {
    fun onOpen(id: ULong)
    fun onText(id: ULong, text: String)
    fun onClosed(id: ULong, reason: String)
}

/**
 * ERP hops — the login POST and its redirect GETs above all — always ride [AndroidHttp]
 * (HttpURLConnection), never Cronet, whatever the HttpEngine setting says (it defaults on,
 * and a persisted on survives any default change). Cronet has no connect timeout to set, so
 * it silently ignores the hop's `connectTimeoutMs` (15 s for ERP) and a black-holed connect
 * burns the whole 90 s login budget; it surfaces a 3xx only by cancelling the request and
 * answering from `onCanceled`, racing the timeout/failure callbacks for the redirect's
 * `Set-Cookie`; and a TLS certificate failure arrives as `ERROR_OTHER`, which maps to
 * [TransportError.Other] — "sent, outcome unknown", consuming a login attempt — where
 * HttpURLConnection's `SSLException` maps to [TransportError.Connect] ("never sent").
 * HttpURLConnection honours the connect timeout, returns the 3xx directly, and classifies
 * TLS as never-sent, so the ERP host is pinned to it; every other host keeps the chosen
 * stack. Exact-host matching is [isErpHttpsUrl]'s (https, default port, no userinfo), so a
 * lookalike or userinfo-disguised URL cannot borrow the pin — it just takes the other stack,
 * which still refuses non-web URLs itself.
 */
internal class ErpPinnedHttpClient(
    private val erp: HttpClient,
    private val other: HttpClient,
) : HttpClient {
    override suspend fun send(request: HttpRequest): HttpResponse =
        if (isErpHttpsUrl(request.url)) erp.send(request) else other.send(request)
}

/**
 * Android [NetPort] combining [AndroidHttp] / [AndroidHttpEngine] and RFC 6455 [WebSocket]s for
 * socket traffic. All sockets cross FFI as opaque [ULong] handle IDs.
 */
class AndroidNetPort internal constructor(
    private val http: HttpClient,
    private val scope: CoroutineScope,
    private val tls: SSLSocketFactory,
    private val cleartext: (String) -> Boolean,
) : NetPort {
    private val wsSockets = ConcurrentHashMap<ULong, WebSocket>()
    private val wsLock = Any()
    private val pendingWsEvents = ArrayDeque<WsEvent>()
    private var wsSink: WsSink? = null
    private var drainingWs = false

    /** Identifies the current drainer, so a finishing drain's cleanup cannot clear
     * [drainingWs] out from under a successor that already took over (see drainPendingWs). */
    private var wsDrainToken = 0L

    private val nextProofId = AtomicLong(0L)
    private val proofSockets = ConcurrentHashMap<ULong, ProofSocketState>()

    constructor(context: Context, useHttpEngine: Boolean, inspectTraffic: Boolean) : this(
        http = if (useHttpEngine && !inspectTraffic && Build.VERSION.SDK_INT >= 34) {
            // Inspect Traffic already forces AndroidHttp for every host (proxy + user
            // CAs); here only the ERP host is pinned to it (see ErpPinnedHttpClient).
            ErpPinnedHttpClient(
                erp = AndroidHttp(inspectProxy = null, inspectCas = emptyList()),
                other = AndroidHttpEngine(context),
            )
        } else {
            androidHttpFor(context, inspectTraffic)
        },
        scope = sockets,
        tls = platformTls,
        cleartext = platformCleartext,
    )

    internal constructor(
        scope: CoroutineScope,
        tls: SSLSocketFactory,
        cleartext: (String) -> Boolean,
    ) : this(AndroidHttp(null, emptyList()), scope, tls, cleartext)

    /**
     * Attaches [core] to receive incoming WebSocket events, flushing any events buffered
     * before [Core] construction returned.
     */
    fun attach(core: Core) = attach(
        object : WsSink {
            override fun onOpen(id: ULong) = core.wsOnOpen(id)
            override fun onText(id: ULong, text: String) = core.wsOnText(id, text)
            override fun onClosed(id: ULong, reason: String) = core.wsOnClosed(id, reason)
        },
    )

    internal fun attach(sink: WsSink) {
        val token = synchronized(wsLock) {
            wsSink = sink
            if (drainingWs || pendingWsEvents.isEmpty()) return
            drainingWs = true
            ++wsDrainToken
        }
        // attach is a synchronous caller: a sink failure flushing the
        // buffered events must reach it, not vanish. The finally in
        // drainPendingWs still disarms drainingWs, so the events left
        // queued drain on the next emit instead of wedging.
        drainPendingWs(sink, token, propagateFailure = true)
    }

    private fun emitWs(event: WsEvent) {
        // Every event goes through the queue and a single drainer: delivering
        // directly when the queue happened to be empty let two sockets' reader
        // threads call the sink concurrently and out of order.
        var overflow: List<WebSocket> = emptyList()
        var drainToken = 0L
        val sink = synchronized(wsLock) {
            overflow = enqueuePendingWs(event)
            val current = wsSink
            if (current == null || drainingWs) {
                null
            } else {
                drainingWs = true
                drainToken = ++wsDrainToken
                current
            }
        }
        overflow.forEach { it.disconnect() }
        if (sink != null) drainPendingWs(sink, drainToken)
    }

    private fun enqueuePendingWs(event: WsEvent): List<WebSocket> {
        if (pendingWsEvents.size < MAX_PENDING_WS_EVENTS) {
            pendingWsEvents.addLast(event)
            return emptyList()
        }
        // Drop the oldest non-Closed event first: a dropped Closed leaves Rust
        // believing a dead socket is live forever, a dropped Text only loses
        // one message. Both the dropped event's socket (its stream now has
        // a gap Rust cannot see) and the new event's socket (the flood
        // source) are disconnected; previously only the latter was, so a
        // different socket silently lost a message and stayed live.
        val dropAt = pendingWsEvents.indexOfFirst { it !is WsEvent.Closed }
        val dropped = if (dropAt >= 0) pendingWsEvents.removeAt(dropAt) else pendingWsEvents.removeFirst()
        pendingWsEvents.addLast(event)
        return listOfNotNull(
            if (dropped !is WsEvent.Closed) wsSockets[dropped.id] else null,
            if (event !is WsEvent.Closed && event.id != dropped.id) wsSockets[event.id] else null,
        ).distinct()
    }

    private fun drainPendingWs(sink: WsSink, token: Long, propagateFailure: Boolean = false) {
        try {
            while (true) {
                val next = synchronized(wsLock) {
                    val item = pendingWsEvents.removeFirstOrNull()
                    if (item == null) {
                        drainingWs = false
                        return
                    }
                    item
                }
                // Deliver to the currently attached sink, not the one that
                // started this drain: a re-attach (new Core) mid-drain must
                // not keep feeding events to the superseded sink. On the
                // emit path (a socket reader thread) a sink throw drops
                // that one event and the drain continues, instead of
                // wedging the queue or killing the reader (a queued Closed
                // would otherwise sit until a later event happened to
                // restart the drain). On the attach path the throw
                // propagates to the synchronous caller; the finally below
                // disarms drainingWs either way, so the queue never wedges.
                val current = synchronized(wsLock) { wsSink } ?: sink
                if (propagateFailure) {
                    deliverWs(current, next)
                } else {
                    runCatching { deliverWs(current, next) }
                }
            }
        } finally {
            // Only the current drainer disarms the flag. The empty-queue exit above
            // already cleared it, so a successor may have started (new token) before
            // this finally runs; clearing unconditionally would let a third event
            // deliver directly, out of order with the successor's queue. On a
            // deliverWs throw the token still matches, so draining never wedges.
            synchronized(wsLock) { if (wsDrainToken == token) drainingWs = false }
        }
    }

    private fun deliverWs(sink: WsSink, event: WsEvent) = when (event) {
        is WsEvent.Open -> sink.onOpen(event.id)
        is WsEvent.Text -> sink.onText(event.id, event.text)
        is WsEvent.Closed -> sink.onClosed(event.id, event.reason)
    }

    override suspend fun httpSend(request: HttpRequest): HttpResponse = http.send(request)

    override fun wsOpen(id: ULong, url: String) {
        lateinit var socket: WebSocket
        val events = object : SocketEvents {
            // Events carry only the id, so a socket superseded by a reused id
            // must not report at all: its async close (disconnect below) or a
            // late text would otherwise land after the successor's open and
            // read as the successor closing / speaking.
            override fun opened() {
                if (wsSockets[id] === socket) emitWs(WsEvent.Open(id))
            }
            override fun text(text: String) {
                if (wsSockets[id] === socket) emitWs(WsEvent.Text(id, text))
            }
            override fun closed(reason: String, refused: Refused?) {
                val current = wsSockets[id]
                wsSockets.remove(id, socket)
                // current == null means a successor already opened and closed
                // under this id; this stale close must not report again.
                if (current === socket) emitWs(WsEvent.Closed(id, reason))
            }
        }
        socket = WebSocket(url, events, scope, tls, cleartext)
        // A reused live id must not leak the previous socket (its events carry
        // the same id, so it is disconnected before the new one starts).
        wsSockets.put(id, socket)?.disconnect()
        socket.start()
    }

    override fun wsSend(id: ULong, text: String): Boolean = wsSockets[id]?.send(text) ?: false

    override fun wsDisconnect(id: ULong) {
        wsSockets[id]?.disconnect()
    }

    @OptIn(ExperimentalCoroutinesApi::class)
    override suspend fun proofWsOpen(url: String, headers: List<Header>, timeoutMs: UInt): ProofOpened {
        val id = nextProofId.incrementAndGet().toULong()
        val inbox = Channel<ProofFrame>(PROOF_INBOX_CAPACITY)
        // The upgrade's status: 101 opened, 0 never answered (see failure), else refused.
        val upgrade = CompletableDeferred<Refused>()
        var failure = ""
        val closed = AtomicBoolean(false)
        var socketRef: WebSocket? = null
        val events = object : SocketEvents {
            override fun opened() {
                upgrade.complete(Refused(SWITCHING))
            }
            override fun text(text: String) {
                if (!inbox.trySend(ProofFrame.Text(text)).isSuccess) socketRef?.disconnect()
            }
            override fun binary(data: ByteArray) {
                if (!inbox.trySend(ProofFrame.Binary(data)).isSuccess) socketRef?.disconnect()
            }
            override fun closed(reason: String, refused: Refused?) {
                closed.set(true)
                failure = reason
                upgrade.complete(refused ?: Refused(0))
                inbox.close()
                // Keep the entry until unread frames finish draining in proofWsReceive.
                if (inbox.isEmpty) proofSockets.remove(id)
            }
        }
        val socket = WebSocket(url, events, scope, tls, cleartext, headers.map { it.name to it.value }, PROOF_IDLE_MS, PROOF_MAX_MESSAGE)
        socketRef = socket
        socket.start()
        val answer = try {
            withTimeoutOrNull(timeoutMs.toLong()) { upgrade.await() }
        } catch (e: CancellationException) {
            socket.disconnect()
            throw e
        } ?: run {
            socket.disconnect()
            throw TransportError.Timeout("upgrade")
        }
        return when {
            answer.code == SWITCHING -> {
                val state = ProofSocketState(socket, inbox)
                proofSockets[id] = state
                if (closed.get() && inbox.isEmpty) proofSockets.remove(id, state)
                ProofOpened.Open(id)
            }
            answer.code != 0 -> ProofOpened.Refused(answer.code.toUShort(), answer.body)
            failure in UNREACHABLE -> throw TransportError.Connect(failure)
            else -> throw TransportError.Other(failure)
        }
    }

    override suspend fun proofWsSend(id: ULong, frame: ProofFrame) {
        val state = proofSockets[id] ?: throw TransportError.Other("closed")
        val sent = when (frame) {
            is ProofFrame.Binary -> state.socket.sendBinary(frame.data)
            is ProofFrame.Text -> state.socket.send(frame.text)
        }
        if (!sent) throw TransportError.Other("closed")
    }

    override suspend fun proofWsReceive(id: ULong): ProofFrame? {
        val state = proofSockets[id] ?: return null
        val frame = state.inbox.receiveCatching().getOrNull()
        if (frame == null) proofSockets.remove(id, state)
        return frame
    }

    override fun proofWsShutdown(id: ULong) {
        val state = proofSockets.remove(id) ?: return
        state.socket.disconnect()
        state.inbox.close()
    }

    private class ProofSocketState(val socket: WebSocket, val inbox: Channel<ProofFrame>)

    private sealed interface WsEvent {
        val id: ULong
        class Open(override val id: ULong) : WsEvent
        class Text(override val id: ULong, val text: String) : WsEvent
        class Closed(override val id: ULong, val reason: String) : WsEvent
    }

    private companion object {
        const val SWITCHING = 101
        const val MAX_PENDING_WS_EVENTS = 1024
        const val PROOF_INBOX_CAPACITY = 256
        /** Failures that mean the network (a dropped link, a captive portal's TLS), shown as offline. */
        val UNREACHABLE = setOf(
            ConnectException::class, UnknownHostException::class, NoRouteToHostException::class, SocketException::class,
            SocketTimeoutException::class, EOFException::class, SSLException::class, SSLHandshakeException::class,
            SSLPeerUnverifiedException::class,
        ).map { it.java.simpleName }.toSet()
    }
}
