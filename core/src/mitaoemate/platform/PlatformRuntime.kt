@file:OptIn(ExperimentalAtomicApi::class)

package mitaoemate.platform

import kotlin.concurrent.atomics.AtomicBoolean
import kotlin.concurrent.atomics.AtomicInt
import kotlin.concurrent.atomics.AtomicReference
import kotlin.concurrent.atomics.ExperimentalAtomicApi

/** Android's `Context`, so common members can keep taking one; iOS has none. */
expect abstract class PlatformContext

internal expect val PlatformContext.filesPath: String

expect fun isMainThread(): Boolean

expect fun postMain(block: () -> Unit)

expect fun nowMs(): Long

expect fun nanoTime(): Long

expect fun localOffsetMs(ms: Long): Long

expect fun localZoneShortName(ms: Long): String

expect fun is24HourClock(): Boolean

expect fun platformClockShiftMin(): Long

expect fun <T> traceSync(label: String, block: () -> T): T

expect suspend fun <T> traceAsyncSection(label: String, cookie: Int, block: suspend () -> T): T

expect fun platformLogFallback(level: String, src: String, msg: String)

expect fun installUncaughtHandler(onCrash: (threadName: String, error: Throwable) -> Unit)

/** A `LinkageError`: an OEM Android build left out a platform method that AOSP has. */
expect fun Throwable.isMissingPlatformApi(): Boolean

expect fun <T> newThreadSafeSet(): MutableSet<T>

expect fun <K, V> newThreadSafeMap(): MutableMap<K, V>

/** A reentrant lock for [withPlatformLock]. */
expect class PlatformLock()

expect fun <T> withPlatformLock(lock: PlatformLock, block: () -> T): T

class AtomicFlag(initial: Boolean) {
    private val raw = AtomicBoolean(initial)

    fun compareAndSet(expected: Boolean, next: Boolean): Boolean = raw.compareAndSet(expected, next)
    fun get(): Boolean = raw.load()
    fun set(value: Boolean) = raw.store(value)
}

/**
 * An atomic counter. [AtomicRef] of `Int` is not one: its compareAndSet is
 * referential, so it only appears to work while the boxed values are cached.
 */
class AtomicCounter(initial: Int) {
    private val raw = AtomicInt(initial)

    fun get(): Int = raw.load()
    fun compareAndSet(expected: Int, next: Int): Boolean = raw.compareAndSet(expected, next)
}

class AtomicRef<T>(initial: T) {
    private val raw = AtomicReference(initial)

    fun get(): T = raw.load()
    fun set(value: T) = raw.store(value)
    fun getAndSet(value: T): T = raw.exchange(value)
    fun compareAndSet(expected: T, next: T): Boolean = raw.compareAndSet(expected, next)
}

// On iOS a relative path is inside the app's Documents: the folder's own path changes with app updates.

/**
 * The app's files folder (Android filesDir, iOS Documents), or null before the app
 * starts on Android. Settings live there as `settings.json`; a stored bare file name
 * (the avatar's) resolves against this and nowhere else.
 */
expect fun filesDirPath(): String?

expect fun deleteFileIfExists(path: String): Boolean

expect fun fileExists(path: String): Boolean

expect fun readFileBytes(path: String): ByteArray?

expect fun writeFileBytes(path: String, bytes: ByteArray)
