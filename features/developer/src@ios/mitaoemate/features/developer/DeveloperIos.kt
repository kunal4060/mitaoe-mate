@file:OptIn(kotlin.experimental.ExperimentalNativeApi::class)

package mitaoemate.features.developer

import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import platform.Foundation.NSCachesDirectory
import platform.Foundation.NSSearchPathForDirectoriesInDomains
import platform.Foundation.NSUserDomainMask
import mitaoemate.data.Activity
import mitaoemate.data.attempt
import mitaoemate.host.IosCookiePort
import mitaoemate.observability.Inspector
import mitaoemate.observability.Log
import mitaoemate.observability.StateRegistry
import mitaoemate.platform.AtomicFlag
import mitaoemate.platform.Platform
import mitaoemate.platform.nowMs
import mitaoemate.platform.writeFileBytes
import mitaoemate.ui.ToastTone
import mitaoemate.ui.showToast

internal actual fun clearWebViewCookies() = IosCookiePort.clear()

// Fully qualified: mitaoemate.platform.Platform is already imported above.
@Composable
internal actual fun isDebugBuild(): Boolean = kotlin.native.Platform.isDebugBinary

internal actual suspend fun exportLogsPath(): String? = attempt {
    withContext(Dispatchers.IO) {
        // Only the staged, field-redacted export under cache/share is shareable;
        // the raw logs/ directory never goes on a share sheet.
        Inspector.exportFile().path
    }
}.getOrElse {
    Log.error("ui.inspector", "export failed: ${it::class.simpleName}")
    null
}

/** One dump at a time: every dump stages to the same `cache/share/state.json`. */
private val dumping = AtomicFlag(false)

@Composable
internal actual fun rememberStateDumpAction(): () -> Unit {
    val scope = rememberCoroutineScope()
    // Re-checked here, not only behind DeveloperGate (as shareLogs
    // re-checks): unlike Android, where the dump receiver never registers
    // in release, this path writes and shares state.json itself, so a
    // tile moved out of the gate would put route/activity/page state on
    // a share sheet in a release build.
    val debugBuild = isDebugBuild()
    return remember(scope, debugBuild) {
        {
            // A double tap would otherwise race two writes over the same
            // staged file (torn state.json) and stack two share sheets;
            // Android's receiver serialises this with its write lock, iOS
            // had no guard at all. The second tap is simply dropped.
            if (debugBuild && dumping.compareAndSet(expected = false, next = true)) {
                scope.launch {
                    attempt {
                        // Snapshot, encode and write off the main thread:
                        // only the share sheet needs it. Staged under
                        // cache/share, the generic share path's root
                        // (writeFileBytes creates the folder). Inside the
                        // attempt: iosCacheDir() throwing outside it crashed
                        // the scope.
                        val (path, byteCount) = withContext(Dispatchers.IO) {
                            val staged = "${iosCacheDir()}/share/state.json"
                            val registry = StateRegistry.snapshot()
                            val payload = mapOf(
                                "t" to nowMs(),
                                "route" to registry["route"],
                                "activity" to Activity.snapshot(),
                                "pages" to registry.filterKeys { it.startsWith("page.") }.mapKeys { it.key.removePrefix("page.") },
                                "reported" to registry.filterKeys { it != "route" && !it.startsWith("page.") },
                            )
                            val bytes = encodeJson(payload).encodeToByteArray()
                            writeFileBytes(staged, bytes)
                            staged to bytes.size
                        }
                        // No path field: the full cache path has no business in
                        // the log a later share hands out. Bytes, not chars.
                        Log.info("state", "state dumped", fields = mapOf("bytes" to "$byteCount"))
                        // A throwing share is a share failure, not a write
                        // failure: unwrapped it fell into onFailure below,
                        // which told the user the (successful) write failed.
                        val shared = attempt { Platform.actions.shareFile(path, "application/json", "State dump") }
                            .getOrDefault(false)
                        if (!shared) {
                            showToast("State dump failed", "Couldn't share state.json.", tone = ToastTone.Error)
                        }
                    }.onFailure { err ->
                        // Class only, as everywhere else: exception text can
                        // carry paths, and this log is itself shareable.
                        Log.error("state", "state dump failed: ${err::class.simpleName}")
                        showToast("State dump failed", "Couldn't write state.json.", tone = ToastTone.Error)
                    }
                }.invokeOnCompletion { dumping.set(false) }
            }
        }
    }
}

private fun iosCacheDir(): String =
    NSSearchPathForDirectoriesInDomains(NSCachesDirectory, NSUserDomainMask, true).first() as String

/** Nodes left for one dump; see [encodeJson]. */
private class JsonBudget(var nodes: Int)

private fun encodeJson(value: Any?, indent: Int = 0, budget: JsonBudget = JsonBudget(100_000)): String {
    // Depth cap: registry values are screen-reported, and a cyclic or
    // pathologically nested map/list recursed until the stack went. The
    // node budget is the other half: a branching cycle (a list holding
    // itself twice) stays under the depth cap for 64 levels while the
    // node count doubles each level, so depth alone hung the dump on IO
    // with the one-at-a-time flag wedged. Past either cap the value
    // reads as an ellipsis instead of taking the process with it.
    if (indent > 64 || budget.nodes-- <= 0) return "\"…\""
    val pad = "  ".repeat(indent)
    val childPad = "  ".repeat(indent + 1)
    return when (value) {
        null -> "null"
        is Boolean -> value.toString()
        // NaN/Infinity are not JSON numbers: written raw they made the
        // whole dump unparseable for the agent reading it.
        is Double -> if (value.isFinite()) value.toString() else "null"
        is Float -> if (value.isFinite()) value.toString() else "null"
        is Number -> value.toString()
        // Capped like the node budget: one huge screen-reported string
        // otherwise copied whole into the staged file (and memory).
        is String -> buildString(minOf(value.length, 100_000) + 3) {
            append('"')
            for (ch in value.take(100_000)) {
                when (ch) {
                    '\\' -> append("\\\\")
                    '"' -> append("\\\"")
                    '\n' -> append("\\n")
                    '\r' -> append("\\r")
                    '\t' -> append("\\t")
                    else -> if (ch.code < 0x20) append("\\u${ch.code.toString(16).padStart(4, '0')}") else append(ch)
                }
            }
            if (value.length > 100_000) append('…')
            append('"')
        }
        is Map<*, *> -> if (value.isEmpty()) "{}" else value.entries.joinToString(
            separator = ",\n",
            prefix = "{\n",
            postfix = "\n$pad}",
            limit = 10_000,
            // A whole entry, not a bare ellipsis: the dump stays parseable.
            truncated = "$childPad\"…\": \"…\"",
        ) { (k, v) -> "$childPad${encodeJson(k.toString(), indent + 1, budget)}: ${encodeJson(v, indent + 1, budget)}" }
        is Iterable<*> -> {
            // take, not toList: a huge list copied whole before the
            // join's limit ever applied.
            val items = value.take(10_001)
            if (items.isEmpty()) "[]" else items.joinToString(
                separator = ",\n",
                prefix = "[\n",
                postfix = "\n$pad]",
                limit = 10_000,
                truncated = "$childPad\"…\"",
            ) { item -> "$childPad${encodeJson(item, indent + 1, budget)}" }
        }
        else -> encodeJson(value.toString(), indent, budget)
    }
}
