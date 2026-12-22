package mitaoemate.observability

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ApplicationInfo
import android.os.Build
import java.io.File
import kotlin.concurrent.thread
import org.json.JSONArray
import org.json.JSONObject
import mitaoemate.core.FlowFilter
import mitaoemate.core.LogLevel
import mitaoemate.core.LogView

/**
 * The agent state dump (debuggable builds only): `adb shell am broadcast -a mitaoemate.DUMP -p
 * com.mitaoe.mate` writes `files/state.json` (route, settings, every page's state, the last 20
 * flows) and logs `state dumped`. `mise run state` does both and prints it.
 */
object StateDump {
    const val ACTION = "mitaoemate.DUMP"

    /** One dump at a time: two broadcasts raced two threads over the same state.json and tore it. */
    private val writeLock = Any()
    private val registered = java.util.concurrent.atomic.AtomicBoolean()

    internal fun register(context: Context, settings: () -> Map<String, Any?>) {
        // Application context only: registering on (and capturing) an
        // activity would leak it for the process lifetime, and a second
        // register would stack another receiver dumping the same file.
        val context = context.applicationContext
        if (context.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE == 0) return
        if (!registered.compareAndSet(false, true)) return
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(c: Context, intent: Intent) {
                val pending = goAsync()
                thread(name = "state-dump") {
                    try {
                        synchronized(writeLock) { write(File(context.filesDir, "state.json"), settings()) }
                    } catch (e: Throwable) {
                        // Class only: exception text can carry paths, and
                        // this log is itself shareable from the Inspector.
                        Log.error("state", "state dump failed: ${e::class.simpleName}")
                    } finally {
                        pending.finish()
                    }
                }
            }
        }
        val filter = IntentFilter(ACTION)
        if (Build.VERSION.SDK_INT >= 33) context.registerReceiver(receiver, filter, Context.RECEIVER_EXPORTED)
        else context.registerReceiver(receiver, filter)
    }

    private fun write(file: File, settings: Map<String, Any?>) {
        val registry = StateRegistry.snapshot()
        val flows = LogView(Inspector.cacheDir, 2000u).use { it.poll(); it.flows(LogLevel.TRACE, "", FlowFilter.ANY, Inspector.startedAt).flows }.take(20)
        val json = JSONObject()
            .put("t", System.currentTimeMillis())
            .put("route", registry["route"]?.let { JSONObject(it) } ?: JSONObject.NULL)
            .put("settings", JSONObject(settings))
            .put("activity", JSONObject(mitaoemate.data.Activity.snapshot()))
            .put("pages", JSONObject(registry.filterKeys { it.startsWith("page.") }.mapKeys { it.key.removePrefix("page.") }))
            .put("reported", JSONObject(registry.filterKeys { it != "route" && !it.startsWith("page.") }))
            .put(
                "flows",
                JSONArray(
                    flows.map { f ->
                        JSONObject()
                            .put("id", f.id)
                            .put("name", f.name)
                            .put("startT", f.startT)
                            .put("ms", f.ms ?: JSONObject.NULL)
                            .put("outcome", f.outcome ?: "running")
                            .put("lines", f.lines.toInt())
                            .put("lastWarning", f.lastWarning ?: JSONObject.NULL)
                    },
                ),
            )
        val text = json.toString(2)
        // Write-then-rename: a reader (mise run state) must never see a torn
        // half-written dump; the lock only serializes writers.
        val tmp = File(file.parentFile, "${file.name}.tmp")
        tmp.writeText(text)
        if (!tmp.renameTo(file)) {
            tmp.delete()
            error("state dump rename failed")
        }
        Log.info("state", "state dumped", fields = mapOf("path" to file.path, "bytes" to "${text.toByteArray(Charsets.UTF_8).size}", "pages" to "${json.getJSONObject("pages").length()}"))
    }
}
