package mitaoemate.observability

import kotlin.coroutines.cancellation.CancellationException
import kotlin.random.Random
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import mitaoemate.platform.nanoTime
import mitaoemate.platform.newThreadSafeSet
import mitaoemate.platform.traceAsyncSection
import mitaoemate.platform.traceSync

fun <T> trace(label: String, block: () -> T): T = traceSync(label, block)

/**
 * Runs [block] as one user action or background run named [name]: makes a short flow id (pass it
 * as the first argument of every `Core` call, so Rust's lines carry it too), logs start and end
 * with ms and outcome (`ok`, `cancelled` or the exception's class), and shows as an async
 * section in Perfetto next to Rust's spans. An [unattended] flow (a background run) sends the ERP
 * session to our servers only over the chosen route, and only with its "Don't ask again" ticked.
 */
suspend fun <T> flow(name: String, unattended: Boolean = false, block: suspend (id: String) -> T): T {
    val id = claimFlowId()
    try {
        val start = nanoTime()
        fun ms() = ((nanoTime() - start) / 1_000_000).toString()
        // Mark before the first log line: the marker must cover the whole
        // flow, and a throw from that log must not leave the flow's own
        // start outside the unattended treatment (finally unmarks either way).
        if (unattended) Unattended.ids += id
        Log.info("flow", "$name start", id, mapOf("step" to name, "ev" to "start"))
        return traceAsyncSection("flow.$name", flowCookie(id)) {
            try {
                block(id).also { Log.info("flow", "$name done", id, mapOf("step" to name, "ev" to "done", "ms" to ms(), "outcome" to "ok")) }
            } catch (e: CancellationException) {
                Log.info("flow", "$name cancelled", id, mapOf("step" to name, "ev" to "cancelled", "ms" to ms(), "outcome" to "cancelled"))
                throw e
            } catch (e: Throwable) {
                Log.warn("flow", "$name failed: ${e::class.simpleName}", id, mapOf("step" to name, "ev" to "failed", "ms" to ms(), "outcome" to (e::class.simpleName ?: "error")))
                throw e
            }
        }
    } finally {
        // Only the flow that marked itself unattended unmarks: an attended
        // flow must never clear another flow's marker. Unmark here, not in
        // the traced block: cancellation can land before traceAsyncSection
        // ever enters that block, and a leaked marker would outlive the id's
        // release below — a later attended flow reusing the id would inherit
        // this flow's unattended treatment.
        if (unattended) Unattended.ids -= id
        liveFlowIds -= id
    }
}

/**
 * Ids of flows running now. A 32-bit random id can repeat while its first flow
 * still runs (birthday bound over a process's many flows): the repeat would
 * share the first flow's log lines and, worse, its [Unattended] marker — the
 * attended repeat finishing would unmark the unattended original, so Rust
 * would treat its remaining work as attended. Claiming the id in this set
 * (atomic add on both platforms' thread-safe sets) makes live ids unique;
 * reuse after a flow ends is harmless.
 */
private val liveFlowIds: MutableSet<String> = newThreadSafeSet()

private fun claimFlowId(): String {
    while (true) {
        val id = Random.nextInt().toUInt().toString(16).padStart(8, '0')
        if (liveFlowIds.add(id)) return id
    }
}

/**
 * The Perfetto async-section cookie for [id]: the id's own 32 bits, which is
 * injective, so two live flows sharing a name never merge into one section.
 * `id.hashCode()` made no such promise — distinct live ids may hash alike.
 */
internal fun flowCookie(id: String): Int = id.toUInt(16).toInt()

object Unattended {
    val ids: MutableSet<String> = newThreadSafeSet()
}

/** A tap that only changes the screen (a filter, a tab, a sheet): its own flow [name] and one log line. */
fun CoroutineScope.logAction(name: String, src: String, msg: String, fields: Map<String, String> = emptyMap()) {
    launch { flow(name) { id -> Log.info(src, msg, id, fields) } }
}
