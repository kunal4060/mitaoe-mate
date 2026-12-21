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

@Composable
internal actual fun rememberStateDumpAction(): () -> Unit {
    val scope = rememberCoroutineScope()
    return remember(scope) {
        {
            scope.launch {
                attempt {
                    // Staged under cache/share, the generic share path's root
                    // (writeFileBytes creates the folder). Inside the attempt:
                    // iosCacheDir() throwing outside it crashed the scope.
                    val path = "${iosCacheDir()}/share/state.json"
                    val registry = StateRegistry.snapshot()
                    val payload = mapOf(
                        "t" to nowMs(),
                        "route" to registry["route"],
                        "activity" to Activity.snapshot(),
                        "pages" to registry.filterKeys { it.startsWith("page.") }.mapKeys { it.key.removePrefix("page.") },
                        "reported" to registry.filterKeys { it != "route" && !it.startsWith("page.") },
                    )
                    val text = encodeJson(payload)
                    val bytes = text.encodeToByteArray()
                    withContext(Dispatchers.IO) { writeFileBytes(path, bytes) }
                    // No path field: the full cache path has no business in
                    // the log a later share hands out. Bytes, not chars.
                    Log.info("state", "state dumped", fields = mapOf("bytes" to "${bytes.size}"))
                    if (!Platform.actions.shareFile(path, "application/json", "State dump")) {
                        showToast("State dump failed", "Couldn't share state.json.", tone = ToastTone.Error)
                    }
                }.onFailure { err ->
                    // Class only, as everywhere else: exception text can
                    // carry paths, and this log is itself shareable.
                    Log.error("state", "state dump failed: ${err::class.simpleName}")
                    showToast("State dump failed", "Couldn't write state.json.", tone = ToastTone.Error)
                }
            }
        }
    }
}

private fun iosCacheDir(): String =
    NSSearchPathForDirectoriesInDomains(NSCachesDirectory, NSUserDomainMask, true).first() as String

private fun encodeJson(value: Any?, indent: Int = 0): String {
    // Depth cap: registry values are screen-reported, and a cyclic or
    // pathologically nested map/list recursed until the stack went.
    if (indent > 64) return "\"…\""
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
        is String -> buildString(value.length + 2) {
            append('"')
            for (ch in value) {
                when (ch) {
                    '\\' -> append("\\\\")
                    '"' -> append("\\\"")
                    '\n' -> append("\\n")
                    '\r' -> append("\\r")
                    '\t' -> append("\\t")
                    else -> if (ch.code < 0x20) append("\\u${ch.code.toString(16).padStart(4, '0')}") else append(ch)
                }
            }
            append('"')
        }
        is Map<*, *> -> if (value.isEmpty()) "{}" else value.entries.joinToString(
            separator = ",\n",
            prefix = "{\n",
            postfix = "\n$pad}",
        ) { (k, v) -> "$childPad${encodeJson(k.toString())}: ${encodeJson(v, indent + 1)}" }
        is Iterable<*> -> {
            val items = value.toList()
            if (items.isEmpty()) "[]" else items.joinToString(
                separator = ",\n",
                prefix = "[\n",
                postfix = "\n$pad]",
            ) { item -> "$childPad${encodeJson(item, indent + 1)}" }
        }
        else -> encodeJson(value.toString())
    }
}
