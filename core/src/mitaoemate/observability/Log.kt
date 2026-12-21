package mitaoemate.observability

import mitaoemate.core.logEvent
import mitaoemate.platform.installUncaughtHandler
import mitaoemate.platform.platformLogFallback

/**
 * App logs. Lines go through Rust (`logEvent`), so Kotlin and Rust share one file
 * (`cache/logs/app.jsonl`), one logcat tag (`mitaoemate`) and one order. Never pass cookies,
 * passwords, OTPs, CSRF tokens or keys.
 */
object Log {
    fun debug(src: String, msg: String, flow: String? = null, fields: Map<String, String> = emptyMap()) = emit("debug", src, msg, flow, fields)
    fun info(src: String, msg: String, flow: String? = null, fields: Map<String, String> = emptyMap()) = emit("info", src, msg, flow, fields)
    fun warn(src: String, msg: String, flow: String? = null, fields: Map<String, String> = emptyMap()) = emit("warn", src, msg, flow, fields)
    fun error(src: String, msg: String, flow: String? = null, fields: Map<String, String> = emptyMap()) = emit("error", src, msg, flow, fields)

    private fun emit(level: String, src: String, msg: String, flow: String?, fields: Map<String, String>) {
        try {
            logEvent(level, src, flow, msg, fields)
        } catch (e: Throwable) {
            // The native library isn't loaded (or failed to): platform fallback
            // only. It bypasses Rust's name/value redaction, so it must not
            // carry msg/fields/exception text (any may embed a secret or PII)
            // into logcat/NSLog — level, src, flow and the failure class only.
            platformLogFallback(level, src, "${flow.orEmpty()} log pipeline unavailable: ${e::class.simpleName}")
        }
    }

    fun catchUncaught() {
        installUncaughtHandler { threadName, e ->
            // Class and frames only, never the exception text: a message
            // can embed a bare secret/PII the Rust scrubber cannot see
            // (no `name=` for it to key on), and this log is shareable.
            // stackTraceToString's first/`Caused by:` lines carry that
            // text; the frame lines (`\tat …`) are the diagnostic part.
            val frames = e.stackTraceToString().lineSequence()
                .filter { it.startsWith("\tat ") || it.startsWith("\t...") }
                .joinToString("\n")
            error(
                "crash",
                "uncaught on $threadName: ${e::class.simpleName}",
                fields = mapOf("stack" to frames),
            )
        }
    }
}
