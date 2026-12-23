package mitaoemate.features.erp

import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import java.io.File
import java.io.FileInputStream
import java.io.InputStream
import java.io.OutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.asExecutor
import org.json.JSONObject
import mitaoemate.core.ErpAssetPlan
import mitaoemate.core.erpAssetPlan
import mitaoemate.observability.Log

/**
 * ERP's public static files for the web view, kept in `cache/erp-assets`; Rust's
 * [erpAssetPlan] says which are kept and when a copy is checked again. Fetched without cookies:
 * nothing here is a page or needs the login. A check is `If-Modified-Since`, a 304 when nothing
 * changed. Anything that fails returns null, so the web view loads the file itself.
 */
internal class ErpAssets(cacheDir: File) {
    private val dir = File(cacheDir, "erp-assets")
    private val background = Dispatchers.IO.asExecutor()
    private val checking = ConcurrentHashMap.newKeySet<String>()
    private val served = AtomicInteger()
    private val fetched = AtomicInteger()
    private val updated = AtomicInteger()
    private val failed = AtomicInteger()

    private class Saved(val body: File, val meta: File, val lastModified: String?, val type: String, val checked: Long)

    fun serve(request: WebResourceRequest, userAgent: String): WebResourceResponse? {
        val uri = request.url
        if (request.method != "GET" || request.isForMainFrame || !ErpBrowser.isErp(uri) || uri.query != null) return null
        // A Range request gets the network's partial answer, not a full 200.
        if (request.requestHeaders.keys.any { it.equals("Range", ignoreCase = true) }) return null
        val path = uri.path ?: return null
        // Decoded paths with controls, fragment/query markers or non-ASCII
        // would fetch a different URL than the one asked for; let the WebView
        // load those itself. Any percent-encoding at all is refused for the
        // same reason: uri.path is decoded, so /a%2Fb.js and /a/b.js would
        // share one cache key and one fetched URL for two different
        // resources, and a literal space would go out in the request line.
        if (path.length > 2048 || uri.encodedPath != path ||
            path.any { it.code <= 0x20 || it.code > 0x7e || it == '#' || it == '?' || it == '\\' }
        ) {
            return null
        }
        // Captured before any fetch is queued or lock-waited: a clear()
        // after this point must not be undone by this request's fetch
        // repopulating the cache the student just emptied.
        val gen = generation.get()
        return try {
            val saved = read(path)
            when (val plan = erpAssetPlan(path, saved?.checked, System.currentTimeMillis())) {
                ErpAssetPlan.Pass -> null
                ErpAssetPlan.Fetch -> fetch(path, null, userAgent, gen)?.let(::response)
                // Offline or ERP failing: the saved copy beats none.
                ErpAssetPlan.CheckFirst -> saved?.let { response(runCatching { fetch(path, it, userAgent, gen) }.getOrNull() ?: it) }
                is ErpAssetPlan.Serve -> saved?.let {
                    if (plan.recheck) checkLater(path, it, userAgent, gen)
                    response(it)
                }
            }
        } catch (e: Exception) {
            failed.incrementAndGet()
            Log.warn(ErpBrowser.SRC, "asset failed: ${e::class.simpleName}", null, mapOf("route" to erpLogRoute(path)))
            null
        }
    }

    fun summary(): Map<String, String> = mapOf(
        "served" to served.getAndSet(0), "fetched" to fetched.getAndSet(0),
        "updated" to updated.getAndSet(0), "failed" to failed.getAndSet(0),
    ).mapValues { it.value.toString() }

    fun bytes(): Long = dir.listFiles().orEmpty().filter { it.isFile }.sumOf { it.length() }

    fun clear() {
        generation.incrementAndGet()
        dir.deleteRecursively()
    }

    private fun checkLater(path: String, saved: Saved, userAgent: String, gen: Long) {
        if (!checking.add(path)) return
        try {
            background.execute {
                try {
                    // gen was captured when the recheck was queued, not when it
                    // runs: a clear() in between empties the cache for good.
                    fetch(path, saved, userAgent, gen)
                } catch (e: Exception) {
                    Log.warn(ErpBrowser.SRC, "asset check failed: ${e::class.simpleName}", null, mapOf("route" to erpLogRoute(path)))
                } finally {
                    checking.remove(path)
                }
            }
        } catch (e: Exception) {
            // The executor refused the task, so its finally will never run:
            // release the slot here or this asset is never rechecked again.
            checking.remove(path)
            Log.warn(ErpBrowser.SRC, "asset check failed: ${e::class.simpleName}", null, mapOf("route" to erpLogRoute(path)))
        }
    }

    private fun read(path: String): Saved? {
        val key = key(path)
        val body = File(dir, key)
        val meta = File(dir, "$key.json")
        if (!body.exists() || !meta.exists()) return null
        // Never delete an invalid pair here: read() runs without the fetch
        // lock, so a length mismatch may just be a fetch that has renamed
        // the new body and not yet written its meta — deleting would pull
        // the body out from under that fetch and orphan its meta. An
        // invalid pair is simply not served; the next fetch overwrites it
        // (a full fetch, since no saved copy means no If-Modified-Since).
        if (meta.length() > MAX_META_BYTES) return null
        val m = runCatching { JSONObject(meta.readText()) }.getOrNull()
        val type = m?.optString("type").orEmpty()
        val lastModified = m?.optString("lastModified").orEmpty().ifEmpty { null }
        if (m == null || m.optLong("length", -1) != body.length() ||
            !validAssetType(type) || !validLastModified(lastModified)
        ) {
            return null
        }
        // A checked time in the future (clock moved) would suppress rechecks
        // until the clock catches up; treat it as never checked.
        val checked = m.optLong("checked")
            .takeIf { it <= System.currentTimeMillis() + FUTURE_SKEW_MS } ?: 0L
        return Saved(body, meta, lastModified, type, checked)
    }

    private fun fetch(path: String, saved: Saved?, userAgent: String, gen: Long): Saved? {
        // One fetch per asset at a time: parallel subresource requests for the
        // same file must not rename/meta-write over each other. Striped
        // locks, not a lock per path: the map of every path ever fetched
        // would grow without bound over the process's life, and a page
        // asking for thousands of distinct asset paths could grow it at
        // will. A stripe collision only serializes two unrelated assets.
        val lock = locks[Math.floorMod(key(path).hashCode(), locks.size)]
        return synchronized(lock) { fetchLocked(path, saved, userAgent, gen) }
    }

    private fun fetchLocked(path: String, saved: Saved?, userAgent: String, gen: Long): Saved? {
        // Cleared while this fetch was queued or waiting on the lock.
        if (gen != generation.get()) return null
        // Another thread may have just fetched this while we waited.
        val existing = read(path)
        if (existing != null && existing.checked > 0 &&
            System.currentTimeMillis() - existing.checked < FRESH_MS &&
            (saved == null || existing.checked > saved.checked)
        ) {
            return existing
        }
        val effective = saved ?: existing
        val connection = URL(ErpScripts.ORIGIN + path).openConnection() as HttpURLConnection
        try {
            connection.instanceFollowRedirects = false
            connection.useCaches = false
            connection.connectTimeout = TIMEOUT_MS
            connection.readTimeout = TIMEOUT_MS
            connection.setRequestProperty("User-Agent", userAgent)
            effective?.lastModified?.let { connection.setRequestProperty("If-Modified-Since", it) }
            when (connection.responseCode) {
                HttpURLConnection.HTTP_NOT_MODIFIED -> if (effective != null) {
                    if (gen != generation.get()) return null
                    if (!writeMeta(effective.meta, effective.lastModified, effective.type, effective.body.length())) {
                        return null
                    }
                    // clear() landed while the meta was writing: it deleted
                    // the body, and the meta just written would resurrect
                    // half an entry in the emptied cache.
                    if (gen != generation.get()) {
                        effective.meta.delete()
                        effective.body.delete()
                        return null
                    }
                    return effective
                }
                HttpURLConnection.HTTP_OK -> {
                    val type = connection.contentType ?: "application/octet-stream"
                    // A malformed type ("/", "text/", a wildcard) cached
                    // as-is would make every later serve throw building the
                    // response and fall back to the network forever; refuse
                    // to cache it instead. Same for a Last-Modified that
                    // could not go back out as a request header.
                    if (!validAssetType(type)) return null
                    if (!validLastModified(connection.getHeaderField("Last-Modified"))) return null
                    // A login/error HTML page is never a static asset: caching it
                    // as a script or stylesheet would poison every later open.
                    val html = type.substringBefore(';').trim().equals("text/html", ignoreCase = true)
                    val htmlPath = path.endsWith(".html", ignoreCase = true) ||
                        path.endsWith(".htm", ignoreCase = true)
                    if (html && !htmlPath) return null
                    if (connection.contentLengthLong > MAX_FILE_BYTES) return null
                    dir.mkdirs()
                    val key = key(path)
                    val temp = File.createTempFile(key, ".part", dir)
                    try {
                        val written = connection.inputStream.use { input ->
                            temp.outputStream().use { out -> copyCapped(input, out) }
                        } ?: return null
                        // Cut off on the way: keep the old copy (or none) rather than half a file.
                        if (connection.contentLengthLong >= 0 && written != connection.contentLengthLong) return null
                        if (gen != generation.get()) return null
                        val body = File(dir, key)
                        val meta = File(dir, "$key.json")
                        val lastModified = connection.getHeaderField("Last-Modified")
                        if (!temp.renameTo(body)) return null
                        if (!writeMeta(meta, lastModified, type, written)) {
                            body.delete()
                            meta.delete()
                            return null
                        }
                        // clear() landed between the generation check above
                        // and the rename: its deleteRecursively already ran,
                        // so this entry would repopulate the cache the
                        // student just emptied. Drop it instead.
                        if (gen != generation.get()) {
                            body.delete()
                            meta.delete()
                            return null
                        }
                        (if (effective == null) fetched else updated).incrementAndGet()
                        trim()
                        return Saved(body, meta, lastModified, type, System.currentTimeMillis())
                    } finally {
                        temp.delete()
                    }
                }
            }
            return null
        } finally {
            connection.disconnect()
        }
    }

    /**
     * Copies at most [MAX_FILE_BYTES]; null when the asset is larger than the cache can hold.
     * Also null past [BODY_DEADLINE_MS]: the socket read timeout is per-read, so a body
     * dripping a byte at a time would otherwise hold this request thread (and the asset's
     * stripe lock) indefinitely. Returning null keeps the saved copy / network fallback.
     */
    private fun copyCapped(input: InputStream, out: OutputStream): Long? {
        val buffer = ByteArray(64 * 1024)
        val deadline = System.nanoTime() + BODY_DEADLINE_MS * 1_000_000L
        var total = 0L
        while (true) {
            val read = input.read(buffer)
            if (read < 0) return total
            if (System.nanoTime() > deadline) return null
            total += read
            if (total > MAX_FILE_BYTES) return null
            out.write(buffer, 0, read)
        }
    }

    private fun writeMeta(meta: File, lastModified: String?, type: String, length: Long): Boolean {
        val json = JSONObject().put("lastModified", lastModified.orEmpty()).put("type", type)
            .put("length", length).put("checked", System.currentTimeMillis())
        val temp = File(meta.path + ".part")
        return try {
            temp.writeText(json.toString())
            temp.renameTo(meta).also { if (!it) temp.delete() }
        } catch (_: Exception) {
            temp.delete()
            false
        }
    }

    private fun response(saved: Saved): WebResourceResponse {
        served.incrementAndGet()
        // For the cap: the files served last are kept longest.
        saved.body.setLastModified(System.currentTimeMillis())
        val parts = saved.type.split(';').map { it.trim() }
        // Only a plain charset token goes back out; anything else is
        // dropped rather than handed to WebResourceResponse as-is.
        val charset = parts.drop(1)
            .firstOrNull { it.startsWith("charset=", ignoreCase = true) }
            ?.substringAfter('=')?.trim()?.trim('"')
            ?.takeIf { it.isNotEmpty() && it.length <= 64 && it.all { c -> c.isLetterOrDigit() || c in "._-" } }
        val stream = FileInputStream(saved.body)
        return try {
            WebResourceResponse(parts.first(), charset, 200, "OK", mapOf("Cache-Control" to "no-store"), stream)
        } catch (e: Exception) {
            stream.close()
            throw e
        }
    }

    private fun trim() {
        val now = System.currentTimeMillis()
        // Orphans from a crash mid-write: stale .part files and body/meta pairs
        // whose other half is gone. The age guard keeps a live fetch's files.
        dir.listFiles().orEmpty().forEach { file ->
            if (now - file.lastModified() <= STALE_MS) return@forEach
            when {
                file.name.endsWith(".part") -> file.delete()
                file.name.endsWith(".json") ->
                    if (!File(dir, file.name.removeSuffix(".json")).exists()) file.delete()
                else -> if (!File(dir, "${file.name}.json").exists()) file.delete()
            }
        }
        val bodies = dir.listFiles { f -> !f.name.endsWith(".json") && !f.name.endsWith(".part") }.orEmpty()
        var total = dir.listFiles().orEmpty().sumOf { it.length() }
        if (total <= MAX_BYTES) return
        for (body in bodies.sortedBy { it.lastModified() }) {
            if (total <= MAX_BYTES) break
            val meta = File(dir, "${body.name}.json")
            total -= body.length() + meta.length()
            body.delete()
            meta.delete()
        }
    }

    private fun key(path: String): String =
        MessageDigest.getInstance("SHA-256").digest(path.toByteArray()).joinToString("") { "%02x".format(it) }.take(32)

    /** A plain `type/subtype` MIME (parameters allowed), never a wildcard or a fragment. */
    private fun validAssetType(type: String): Boolean {
        if (type.length > 256 || type.any { it == '\r' || it == '\n' }) return false
        val mime = type.substringBefore(';').trim().lowercase()
        val parts = mime.split('/')
        return parts.size == 2 && parts.all { part ->
            part.isNotEmpty() && part.all { it in 'a'..'z' || it in '0'..'9' || it in "!#$&^_.+-" }
        }
    }

    /** A Last-Modified value that can go back out as If-Modified-Since verbatim. */
    private fun validLastModified(value: String?): Boolean =
        value == null || (value.length <= 128 && value.none { it.code < 0x20 || it.code > 0x7e })

    private companion object {
        // Shared across instances: the browser's cache and the settings
        // screen's handle are different objects over the same directory, so
        // per-asset locks and the clear generation must be process-wide.
        // Bumped by clear(): a fetch already in flight must not repopulate
        // the cache the student just emptied.
        val locks = Array(64) { Any() }
        val generation = AtomicLong()
        const val MAX_BYTES = 20L * 1024 * 1024
        const val MAX_META_BYTES = 8192L

        // One asset plus its meta must fit the whole cache, or trim()
        // would delete the file it just fetched to get under the cap.
        const val MAX_FILE_BYTES = MAX_BYTES - MAX_META_BYTES
        const val TIMEOUT_MS = 10_000
        const val BODY_DEADLINE_MS = 30_000L
        const val FRESH_MS = 60_000L
        const val FUTURE_SKEW_MS = 5 * 60_000L
        const val STALE_MS = 10 * 60_000L
    }
}
