package mitaoemate.platform

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.text.format.DateFormat
import androidx.tracing.trace
import androidx.tracing.traceAsync
import java.io.File
import java.nio.file.Files
import java.nio.file.LinkOption
import java.util.Date
import java.util.TimeZone
import java.util.concurrent.ConcurrentHashMap

@Volatile
private var runtimeAppContext: Context? = null

internal fun attachRuntimeContext(context: Context) {
    runtimeAppContext = context.applicationContext
}

actual typealias PlatformContext = Context

internal actual val PlatformContext.filesPath: String get() = applicationContext.filesDir.path

/** The application context, once [mitaoemate.data.AppCore] starts. */
internal val appContext: Context get() = checkNotNull(runtimeAppContext) { "AppCore.start not called" }

private val mainLooper: Looper? by lazy { runCatching { Looper.getMainLooper() }.getOrNull() }
private val mainHandler: Handler? by lazy { mainLooper?.let(::Handler) }

actual fun isMainThread(): Boolean {
    val looper = mainLooper ?: return true
    return Looper.myLooper() == looper
}

actual fun postMain(block: () -> Unit) {
    val handler = mainHandler
    if (handler == null) block() else handler.post(block)
}

actual fun nowMs(): Long = System.currentTimeMillis()

actual fun nanoTime(): Long = System.nanoTime()

actual fun localOffsetMs(ms: Long): Long = TimeZone.getDefault().getOffset(ms).toLong()

actual fun localZoneShortName(ms: Long): String {
    val local = TimeZone.getDefault()
    return local.getDisplayName(local.inDaylightTime(Date(ms)), TimeZone.SHORT)
}

actual fun is24HourClock(): Boolean {
    val ctx = runtimeAppContext ?: return false
    return runCatching { DateFormat.is24HourFormat(ctx) }.getOrDefault(false)
}

actual fun platformClockShiftMin(): Long = runCatching {
    Class.forName("android.os.SystemProperties").getMethod("get", String::class.java, String::class.java)
        .invoke(null, "debug.mitaoemate.clock_shift_min", "0") as String
}.getOrNull()?.trim()?.toLongOrNull()
    // Bounded to a year either way (the hook simulates a class/exam time, never
    // an era): an unbounded value overflows the shifted-clock multiplication
    // in IndiaTime and wraps "now" to a nonsense date instead of failing safe.
    ?.coerceIn(-527_040L, 527_040L) ?: 0L

// Tracing is observability only, like Log's fallback: if beginning the section
// itself fails (the android.os.Trace stub in JVM unit tests, an OEM build
// missing the platform method), the block still runs, untraced — it must never
// be skipped or failed by its own instrumentation. (Unguarded, flow() threw
// before its block ran and PageHandle.refresh()'s attempt() swallowed that as
// a completed refresh that never waited on the watch.) A failure from the
// block itself, once started, propagates untouched.
actual fun <T> traceSync(label: String, block: () -> T): T {
    var started = false
    var completed = false
    var result: T? = null
    return try {
        trace(label) {
            started = true
            result = block()
            completed = true
            @Suppress("UNCHECKED_CAST")
            result as T
        }
    } catch (e: Throwable) {
        when {
            // The block already ran: a throw from ending the section must not
            // report failure (a retry would run the block a second time).
            completed -> {
                @Suppress("UNCHECKED_CAST")
                result as T
            }
            started -> throw e
            else -> block()
        }
    }
}

actual suspend fun <T> traceAsyncSection(label: String, cookie: Int, block: suspend () -> T): T {
    var started = false
    var completed = false
    var result: T? = null
    return try {
        traceAsync(label, cookie) {
            started = true
            result = block()
            completed = true
            @Suppress("UNCHECKED_CAST")
            result as T
        }
    } catch (e: Throwable) {
        when {
            completed -> {
                @Suppress("UNCHECKED_CAST")
                result as T
            }
            started -> throw e
            else -> block()
        }
    }
}

actual fun platformLogFallback(level: String, src: String, msg: String) {
    runCatching { android.util.Log.println(android.util.Log.WARN, "mitaoemate", "$level $src $msg") }
}

actual fun installUncaughtHandler(onCrash: (threadName: String, error: Throwable) -> Unit) {
    val default = Thread.getDefaultUncaughtExceptionHandler()
    Thread.setDefaultUncaughtExceptionHandler { thread, error ->
        // Finally: a crash logger that itself throws must not swallow the
        // crash — the default handler is what kills/reports the process.
        try {
            onCrash(thread.name, error)
        } finally {
            default?.uncaughtException(thread, error)
        }
    }
}

actual fun Throwable.isMissingPlatformApi(): Boolean = this is LinkageError

actual fun <T> newThreadSafeSet(): MutableSet<T> = ConcurrentHashMap.newKeySet()

actual fun <K, V> newThreadSafeMap(): MutableMap<K, V> = ConcurrentHashMap()

actual class PlatformLock

actual fun <T> withPlatformLock(lock: PlatformLock, block: () -> T): T = synchronized(lock, block)

actual fun filesDirPath(): String? = runtimeAppContext?.filesDir?.path

// A file, never a directory (as on iOS): File.delete removes an empty one.
actual fun deleteFileIfExists(path: String): Boolean =
    File(path).let { !Files.isDirectory(it.toPath(), LinkOption.NOFOLLOW_LINKS) && it.delete() }

actual fun fileExists(path: String): Boolean = File(path).exists()

// isFile, not exists: a directory (or FIFO/device) reads as null here, as
// NSData.dataWithContentsOfFile does on iOS, instead of throwing/blocking.
actual fun readFileBytes(path: String): ByteArray? = File(path).takeIf(File::isFile)?.readBytes()

actual fun writeFileBytes(path: String, bytes: ByteArray) {
    val file = File(path).absoluteFile
    val parent = file.parentFile ?: error("can't write the file")
    parent.mkdirs()
    // Atomic, as iOS's writeToFile(atomically = true): writeBytes truncates the
    // target first, so a process death mid-write left a torn file where the old
    // whole one was. The temp name is dot-prefixed, so a crash-orphaned temp in
    // a staged share root is refused by the share gate, never shared as a doc.
    // UUID, not nanoTime: two threads writing the same file in the same
    // nanoTime tick shared one temp and truncated each other's bytes.
    val temp = File(parent, ".${file.name}.tmp-${java.util.UUID.randomUUID()}")
    try {
        temp.writeBytes(bytes)
        check(temp.renameTo(file)) { "can't write the file" }
    } catch (e: Exception) {
        temp.delete()
        throw e
    }
}
