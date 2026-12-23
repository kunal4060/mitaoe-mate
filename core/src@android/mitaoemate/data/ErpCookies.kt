package mitaoemate.data

import android.webkit.CookieManager
import android.webkit.WebStorage
import java.io.File
import java.io.IOException
import java.net.HttpCookie
import java.net.URI
import java.util.Base64
import mitaoemate.core.CookiePort
import mitaoemate.core.SecretOpen
import mitaoemate.host.AndroidSecretPort
import mitaoemate.observability.Log

/**
 * At-rest sealing for the cookie jar file. Production is Android Keystore AES-GCM via
 * [AndroidSecretPort]; tests inject a fake so the jar stays JVM-testable. [open] keeps
 * [CookieOpen.Unavailable] (the Keystore could not answer right now) apart from
 * [CookieOpen.WrongKey] (wrong/invalidated key or corruption): the first must keep the
 * sealed jar and retry on a later call, never delete the only copy of the session.
 */
internal sealed interface CookieOpen {
    class Opened(val plain: ByteArray) : CookieOpen
    data object WrongKey : CookieOpen
    data object Unavailable : CookieOpen
}

internal interface CookieSealer {
    fun seal(plain: ByteArray): ByteArray
    fun open(sealed: ByteArray): CookieOpen
}

/**
 * Lightweight RFC-6265 cookie jar for ERP (`Host.cookies`), persisted in private app storage
 * without initializing Android's Chromium WebView ([CookieManager]). Loading `CookieManager` pulls
 * 25–45 MB of Chromium native libraries and threads into the process; instead, cookies stay here
 * for all Rust ERP hops and are synchronized to/from [CookieManager] lazily only when the in-app
 * ERP WebView opens ([syncToWebView] / [syncFromWebView]). Values are never logged.
 *
 * At rest the jar is sealed with a Keystore key ([AndroidSecretPort], alias `"cookies"`): the
 * file holds only a version header and Base64 ciphertext, never cookie values, and there is
 * no plaintext fallback — if sealing fails, nothing is written. A pre-sealing plaintext file
 * is migrated into the sealed format on first load, or deleted if that fails. Session cookies
 * (no `Max-Age`/`Expires` from the server) are bounded to [SESSION_TTL_MS] from when they
 * were set, so no cookie is persisted indefinitely.
 *
 * Cookies are pinned to [ERP_HOST]: the ERP runs on a shared multi-tenant platform
 * (`*.mastersofterp.in`, one subdomain per college), so a `Domain=mastersofterp.in`
 * attribute honoured as written — no public-suffix list covers it — would send the
 * MITAOE session to every other tenant college. Only cookies set by [ERP_HOST]
 * itself are stored, and a `Domain` attribute is accepted only when it names
 * [ERP_HOST] or its immediate parent (`mastersofterp.in`, the ASP.NET-style
 * post-login scoping whose silent drop would lose the session; as in the Rust
 * jar) — either way stored host-only and served back only to [ERP_HOST], never
 * to the parent or a sibling tenant. A `Domain` naming a sibling tenant, a
 * child, a grandparent/public suffix, or any other host is rejected, and a
 * `__Host-` cookie still rejects any `Domain` at all. Persisted cookies that
 * predate the pin and name another domain (the parent included: their setter
 * is unknown, unlike an [ERP_HOST] response) are dropped on load. The WebView mirror keeps
 * the same pin in both directions ([syncFromWebView]): [CookieManager.getCookie]
 * reports no domain provenance, so a parent-domain cookie Chromium would send to
 * ERP is identified by probing the parent domain and never absorbed into the jar,
 * and Chromium's store is then emptied and reseeded host-only from the jar, so a
 * parent-domain cookie set during browsing cannot ride to a sibling tenant either.
 */
object ErpCookies : CookiePort {
    private const val FILE_NAME = "erp_cookies.v1"

    /** Created when cookies are first seeded into WebView; its presence means Chromium's
     * on-disk cookie store may hold ERP cookies from an earlier process, so [clear] must
     * load [CookieManager] and empty it even if no WebView opened in this process. */
    private const val WEBVIEW_MARKER = "erp_cookies.webview"

    private const val SEAL_ALIAS = "cookies"

    /** First line of a sealed jar file; a file without it is the legacy plaintext format. */
    private const val SEALED_HEADER = "v2"

    /** How long a session cookie (no expiry from the server) may be kept: 7 days. */
    private const val SESSION_TTL_MS = 7L * 24 * 60 * 60 * 1000

    private object KeystoreSealer : CookieSealer {
        override fun seal(plain: ByteArray): ByteArray = AndroidSecretPort.seal(SEAL_ALIAS, plain)

        override fun open(sealed: ByteArray): CookieOpen = when (val opened = AndroidSecretPort.open(SEAL_ALIAS, sealed)) {
            is SecretOpen.Opened -> CookieOpen.Opened(opened.plain)
            is SecretOpen.Unavailable -> CookieOpen.Unavailable
            else -> CookieOpen.WrongKey
        }
    }

    internal class Jar(
        private var storeFile: File? = null,
        private val nowMs: () -> Long = System::currentTimeMillis,
        private val sealer: CookieSealer,
    ) {
        private data class Key(val domain: String, val path: String, val name: String)
        internal data class Entry(
            val domain: String,
            val path: String,
            val name: String,
            val value: String,
            val hostOnly: Boolean,
            val secure: Boolean,
            val httpOnly: Boolean,
            // Always finite: session cookies are bounded to SESSION_TTL_MS when set
            // or loaded, so nothing in the jar lives indefinitely.
            val expiresAtMs: Long,
        ) {
            // The generated data-class toString would print the live cookie
            // value into any log/exception that interpolates an entry.
            override fun toString(): String =
                "Entry(domain=$domain, path=$path, name=$name, value=<redacted>, " +
                    "hostOnly=$hostOnly, secure=$secure, httpOnly=$httpOnly, expiresAtMs=$expiresAtMs)"

            fun expired(now: Long): Boolean = now >= expiresAtMs

            fun matches(host: String, reqPath: String, isHttps: Boolean): Boolean {
                if (secure && !isHttps) return false
                val hostOk = if (hostOnly) host == domain else (host == domain || host.endsWith(".$domain"))
                if (!hostOk) return false
                return reqPath == path || (reqPath.startsWith(path) && (path.endsWith("/") || reqPath.getOrNull(path.length) == '/'))
            }

            fun toSetCookieHeader(maxAgeSeconds: Long? = null): String = buildString {
                append(name).append('=').append(value)
                append("; Path=").append(path)
                if (!hostOnly) append("; Domain=").append(domain)
                if (secure) append("; Secure")
                if (httpOnly) append("; HttpOnly")
                // Seeding WebView carries the jar's remaining life, so Chromium
                // expires the cookie with the jar instead of holding a session
                // copy a later read-back could renew past the bound.
                if (maxAgeSeconds != null) append("; Max-Age=").append(maxAgeSeconds)
            }
        }

        private val lock = Any()
        private val entries = LinkedHashMap<Key, Entry>()
        private var loaded = false

        /** Keys deleted while the persisted jar could not be opened yet, so the
         * deferred load does not resurrect them over the deletion. */
        private val deferredDeletions = mutableSetOf<Key>()

        /** Names merged from WebView while the persisted jar could not be opened
         * yet: the read-back carries no path, so it landed at "/" without seeing
         * the file's path-scoped entry for the same cookie. The deferred load
         * must not add that stale entry beside it — longer paths sort first in
         * [cookie], so the old value would be sent ahead of the rotated one. */
        private val deferredMergedNames = mutableSetOf<String>()

        /** Bumped by [clear], so a WebView read under way can't bring cleared cookies back. */
        private var generation = 0L

        /** Bumped by every store that lands ([setCookies], a changing
         * [mergeCookieHeader], [clear], [init]), so a WebView read whose
         * snapshot predates a fresher store — a rotated or deleted session
         * cookie from an HTTP response landing while `syncFromWebView` holds
         * the WebView lock, its mirror still queued behind it — is dropped
         * instead of overwriting (or resurrecting) that store with the
         * Chromium copy it read. As on iOS (`storeVersion`). */
        private var storeVersion = 0L

        fun generation(): Long = synchronized(lock) { generation }

        /** The current [storeVersion], with the persisted jar loaded first so
         * the load itself is not mistaken for a store landing mid-read. */
        fun storeVersion(): Long = synchronized(lock) {
            ensureLoadedLocked()
            storeVersion
        }

        fun init(dir: File) = synchronized(lock) {
            storeFile = File(dir, FILE_NAME)
            loaded = false
            entries.clear()
            deferredDeletions.clear()
            deferredMergedNames.clear()
            generation++
            storeVersion++
        }

        private fun ensureLoadedLocked() {
            if (loaded) return
            val file = storeFile ?: run {
                loaded = true
                return
            }
            // A leftover tmp is never read; remove it so no second copy of the jar
            // lingers (a pre-sealing tmp would hold plaintext cookie values).
            runCatching { File(file.parentFile, "${file.name}.tmp").delete() }
            if (!file.isFile) {
                loaded = true
                return
            }
            if (file.length() > MAX_JAR_FILE_BYTES) {
                // Larger than any jar the caps below can write: corrupt, dropped.
                Log.warn("cookies", "jar file oversized; dropping it")
                runCatching { file.delete() }
                loaded = true
                return
            }
            val now = nowMs()
            // A session cookie persisted without an expiry is bounded from when the
            // file was written, not from load, so an old file cannot revive it.
            val writtenAt = minOf(file.lastModified(), now)
            var legacy = false
            var deferred = false
            runCatching {
                val text = file.readText()
                val lines = if (text.startsWith("$SEALED_HEADER\n")) {
                    val sealed = Base64.getDecoder()
                        .decode(text.substring(SEALED_HEADER.length + 1).trim())
                    when (val opened = runCatching { sealer.open(sealed) }.getOrElse { CookieOpen.Unavailable }) {
                        is CookieOpen.Opened -> String(opened.plain, Charsets.UTF_8).lines()
                        CookieOpen.WrongKey -> {
                            // Wrong/invalidated key or corruption: the jar is unusable,
                            // and keeping it would retain session material indefinitely.
                            Log.warn("cookies", "sealed jar could not be opened; dropping it")
                            runCatching { file.delete() }
                            emptyList()
                        }
                        CookieOpen.Unavailable -> {
                            // The Keystore could not answer right now: keep the sealed
                            // jar and retry on the next call instead of deleting the
                            // only copy of the session over a transient failure.
                            deferred = true
                            emptyList()
                        }
                    }
                } else {
                    legacy = true
                    text.lines()
                }
                for (line in lines) {
                    if (line.isEmpty() || entries.size >= MAX_ENTRIES) continue
                    val decoded = decode(line) ?: continue
                    // A huge Max-Age persisted before the cap wrapped to a negative
                    // expiry below the -1 session marker: drop it rather than keep
                    // an immortal cookie. A session cookie (-1, only from a legacy
                    // file now) gets the session bound from the file's write time,
                    // and a far-future expiry past the cap is clamped to it.
                    val entry = when {
                        decoded.expiresAtMs < -1L -> continue
                        decoded.expiresAtMs == -1L ->
                            decoded.copy(expiresAtMs = writtenAt + SESSION_TTL_MS)
                        decoded.expiresAtMs > now + MAX_AGE_SECONDS * 1000L ->
                            decoded.copy(expiresAtMs = now + MAX_AGE_SECONDS * 1000L)
                        else -> decoded
                    }
                    // Drop cookies persisted before the host pin existed that name any
                    // domain but ERP's own — the parent mastersofterp.in included,
                    // even though setCookies now accepts it from an ERP response:
                    // a persisted entry's setter is unknown (a sibling tenant could
                    // have planted it), and cookies this jar accepts are persisted
                    // already narrowed to ERP_HOST host-only, so nothing legitimate
                    // is lost. An ERP domain cookie is kept, narrowed to host-only.
                    // Malformed names/values/paths (header injection if served or
                    // seeded) never enter either.
                    val domain = entry.domain.trimStart('.').trimEnd('.').lowercase()
                    if (!entry.expired(now) && domain == ERP_HOST && validCookie(entry.name, entry.value, entry.path) &&
                        validPrefix(entry.name, entry.secure, entry.path, hasDomain = !entry.hostOnly)
                    ) {
                        val pinned = entry.copy(domain = ERP_HOST, hostOnly = true)
                        val key = Key(pinned.domain, pinned.path, pinned.name)
                        // Cookies set/deleted in memory while the load was deferred
                        // are newer than the file and win over it; a name merged
                        // from WebView then wins at every path (see
                        // [deferredMergedNames]), not just the "/" it landed at.
                        if (key !in entries && key !in deferredDeletions &&
                            pinned.name !in deferredMergedNames
                        ) entries[key] = pinned
                    }
                }
            }.onFailure { e ->
                if (e is IOException) {
                    // A transient read failure is not corruption: keep the jar
                    // and retry, as with an unavailable Keystore.
                    deferred = true
                } else {
                    // Corrupt session material is dropped, not retained.
                    Log.warn("cookies", "load failed: ${e::class.simpleName}")
                    runCatching { file.delete() }
                }
            }
            if (deferred) {
                Log.warn("cookies", "jar load deferred; keeping sealed jar")
                return
            }
            loaded = true
            deferredDeletions.clear()
            deferredMergedNames.clear()
            if (legacy) {
                // Replace the plaintext file with the sealed format now, not at the
                // next flush; if sealing fails, delete it rather than leave cookie
                // values on disk (the in-memory jar still serves this process).
                if (!flushLocked()) runCatching { file.delete() }
            }
        }

        fun cookie(url: String): String? = synchronized(lock) {
            ensureLoadedLocked()
            val uri = erpUri(url) ?: return null
            val host = ERP_HOST
            val path = uri.rawPath.orEmpty().ifEmpty { "/" }
            val isHttps = uri.scheme.equals("https", ignoreCase = true)
            val now = nowMs()
            val matched = mutableListOf<Entry>()
            val iter = entries.values.iterator()
            while (iter.hasNext()) {
                val entry = iter.next()
                if (entry.expired(now)) {
                    iter.remove()
                } else if (entry.matches(host, path, isHttps)) {
                    matched.add(entry)
                }
            }
            if (matched.isEmpty()) return null
            // RFC 6265 §5.4: longer paths first.
            matched.sortByDescending { it.path.length }
            matched.joinToString("; ") { "${it.name}=${it.value}" }
        }

        /**
         * Stores [headers] and returns the accepted ones as normalized host-only
         * `Set-Cookie` headers (empty if none was accepted) — the only form that may
         * be mirrored to WebView, whose Chromium store would otherwise honour a raw
         * `Domain=mastersofterp.in` header as written and leak the session to
         * other tenant colleges. With [expectedGeneration], a store begun before a
         * [clear] is refused instead of resurrecting the cleared (signed-out /
         * previous account's) cookies into the jar.
         */
        fun setCookies(url: String, headers: List<String>, expectedGeneration: Long? = null): List<String> {
            synchronized(lock) {
                if (expectedGeneration != null && expectedGeneration != generation) return emptyList()
                ensureLoadedLocked()
                // Pinned: only ERP itself may set cookies in this jar.
                val uri = erpUri(url) ?: return emptyList()
                val accepted = mutableListOf<String>()
                val isHttps = uri.scheme.equals("https", ignoreCase = true)
                val defaultPath = defaultPathOf(uri.rawPath)
                val now = nowMs()
                entries.values.removeAll { it.expired(now) }
                for (header in headers) {
                    if (header.length > MAX_HEADER_CHARS) continue
                    val clamped = clampMaxAge(header) ?: continue
                    val parsed = runCatching { HttpCookie.parse(clamped) }.getOrNull() ?: continue
                    for (c in parsed) {
                        val name = c.name?.trim().orEmpty()
                        if (name.isEmpty()) continue
                        val rawDomain = c.domain?.trim().orEmpty()
                        // Pinned to ERP's host: a Domain attribute may name only
                        // ERP_HOST itself or its immediate parent platform domain
                        // (mastersofterp.in, with or without the legacy leading
                        // dot) — ASP.NET-style post-login scoping, as in the Rust
                        // jar — and is stored host-only either way below, so the
                        // parent-scoped cookie is never served to the parent or a
                        // sibling tenant (the parent is not a public suffix, so
                        // RFC 6265 domain matching alone would happily send this
                        // session to every tenant). A sibling tenant college, a
                        // subdomain, a grandparent/public suffix, or any other
                        // host is rejected outright. __Host- still rejects any
                        // Domain, parent included, via validPrefix below.
                        if (rawDomain.isNotEmpty() &&
                            !domainAccepted(rawDomain.trimStart('.').trimEnd('.').lowercase())
                        ) continue
                        val domain = ERP_HOST
                        val path = c.path?.takeIf { it.startsWith("/") } ?: defaultPath
                        // A name/path that could break out of the Cookie or
                        // Set-Cookie header it is later served/seeded in is refused.
                        if (!validName(name) || !validPath(path)) continue
                        // A prefix cookie that breaks its own guarantee is
                        // refused whole — including a Max-Age=0 deletion, which
                        // must not let an insecure origin delete a live one.
                        if (!validPrefix(name, c.secure, path, hasDomain = rawDomain.isNotEmpty())) continue
                        // Leave Secure cookies alone (RFC 6265bis §5.7): a plain-HTTP
                        // response must not set a Secure cookie, nor overwrite, delete
                        // (Max-Age=0) or shadow a live one — same name with overlapping
                        // domain/path scope, so both would be sent to some HTTPS URL
                        // and the insecure value could win. Only HTTPS may touch it.
                        if (!isHttps && (c.secure || touchesSecureCookie(name, domain, true, path, now))) continue
                        val key = Key(domain, path, name)
                        val maxAge = c.maxAge
                        // A huge Max-Age must not wrap: now + maxAge * 1000 overflows Long
                        // to a negative expiry, which expired() reads as never expiring
                        // (and HttpCookie.hasExpired() overflows the same way). Cap the
                        // lifetime at 400 days, as RFC 6265bis / browsers do; a maxAge
                        // past the cap (only an Expires date can still produce one, the
                        // attribute is clamped in clampMaxAge) is by definition unexpired.
                        if (maxAge == 0L || (maxAge <= MAX_AGE_SECONDS && c.hasExpired())) {
                            entries.remove(key)
                            if (!loaded) deferredDeletions += key
                            accepted += buildString {
                                append(name).append("=; Path=").append(path).append("; Max-Age=0")
                                if (c.secure) append("; Secure")
                                if (c.isHttpOnly) append("; HttpOnly")
                            }
                        } else {
                            // Bounded jar: an ERP response (or a compromised one)
                            // cannot grow memory, the sealed file, or every later
                            // Cookie header without limit. Updates/deletions of
                            // known cookies always land; new names past the cap don't.
                            if (!validValue(name, c.value.orEmpty())) continue
                            if (key !in entries && entries.size >= MAX_ENTRIES) continue
                            // No Max-Age/Expires: a session cookie. It is kept
                            // across restarts (session restore), but bounded —
                            // never persisted indefinitely.
                            val expiresAt = if (maxAge > 0L) {
                                now + minOf(maxAge, MAX_AGE_SECONDS) * 1000L
                            } else {
                                now + SESSION_TTL_MS
                            }
                            val entry = Entry(
                                domain = domain,
                                path = path,
                                name = name,
                                value = c.value.orEmpty(),
                                hostOnly = true,
                                secure = c.secure,
                                httpOnly = c.isHttpOnly,
                                expiresAtMs = expiresAt,
                            )
                            entries[key] = entry
                            val remainingSeconds = ((expiresAt - now) / 1000L).coerceAtLeast(1L)
                            accepted += entry.toSetCookieHeader() + "; Max-Age=$remainingSeconds"
                        }
                    }
                }
                if (accepted.isNotEmpty()) storeVersion++
                return accepted
            }
        }

        /** Absorbs plain `"k1=v1; k2=v2"` cookies read back from [CookieManager.getCookie].
         * The header carries no domain provenance, so the caller must pass only pairs
         * already proven host-only for ERP ([ErpCookies.hostOnlyCookieHeader]); anything in it is
         * stored as an ERP host-only cookie. With [expectedGeneration], a merge read
         * before a [clear] is refused instead of resurrecting the cleared (signed-out /
         * previous account's) cookies; with [expectedStoreVersion], a merge whose
         * snapshot predates a store that landed while it was read is refused
         * instead of overwriting that fresher store (see [storeVersion]). */
        fun mergeCookieHeader(
            url: String,
            header: String,
            expectedGeneration: Long? = null,
            expectedStoreVersion: Long? = null,
        ): Boolean = synchronized(lock) {
            if (expectedGeneration != null && expectedGeneration != generation) return false
            if (expectedStoreVersion != null && expectedStoreVersion != storeVersion) return false
            ensureLoadedLocked()
            // Pinned: a WebView read-back from any other host (another tenant
            // college included) never enters the jar.
            val uri = erpUri(url) ?: return false
            val host = ERP_HOST
            val isHttps = uri.scheme.equals("https", ignoreCase = true)
            val reqPath = uri.rawPath.orEmpty().ifEmpty { "/" }
            val now = nowMs()
            var changed = false
            for (part in header.split(';')) {
                val eq = part.indexOf('=')
                if (eq <= 0) continue
                val name = part.substring(0, eq).trim()
                val value = part.substring(eq + 1).trim()
                if (!validName(name) || !validValue(name, value)) continue
                // The read-back only carries cookies whose path scope covers this
                // URL, so only such an entry may be updated (longest path wins, as
                // in cookie()): a same-name entry scoped to another path is a
                // different cookie, and rewriting it would both lose this path's
                // rotation and leak the value into that other scope.
                val existing = entries.values
                    .filter {
                        it.name == name &&
                            (if (it.hostOnly) host == it.domain else (host == it.domain || host.endsWith(".${it.domain}"))) &&
                            (reqPath == it.path ||
                                (reqPath.startsWith(it.path) &&
                                    (it.path.endsWith("/") || reqPath.getOrNull(it.path.length) == '/')))
                    }
                    .maxByOrNull { it.path.length }
                // A read-back carries no attributes, so a prefix name is only
                // absorbed in the shape it would be stored in: an existing
                // entry's own flags, or a new HTTPS host-only cookie at "/".
                // An HTTP read-back therefore cannot plant a `__Host-` /
                // `__Secure-` cookie this jar would serve without `Secure`.
                if (!validPrefix(
                        name,
                        secure = existing?.secure ?: isHttps,
                        path = existing?.path ?: "/",
                        hasDomain = existing?.let { !it.hostOnly } ?: false,
                    )
                ) continue
                // Same leave-Secure-alone rule as setCookies: an HTTP read-back must
                // not rewrite a Secure cookie's value (or plant a same-name shadow).
                if (!isHttps && touchesSecureCookie(
                        name,
                        existing?.domain ?: host,
                        existing?.hostOnly ?: true,
                        existing?.path ?: "/",
                        now,
                    )
                ) continue
                // While the load is deferred the file may still hold this name
                // at a longer path; that stale copy must not be added beside
                // the read-back value whether it created or updated the entry
                // here (an entry first stored by setCookies while deferred
                // never recorded the name, so the stale longer-path copy
                // would sort first and shadow the rotated value).
                if (!loaded) deferredMergedNames += name
                if (existing != null) {
                    // A read-back confirms the value, it does not extend the
                    // cookie's life; only an already-expired entry starts a
                    // fresh session bound.
                    val expiresAtMs = if (existing.expired(now)) now + SESSION_TTL_MS else existing.expiresAtMs
                    if (existing.value != value || expiresAtMs != existing.expiresAtMs) {
                        entries[Key(existing.domain, existing.path, existing.name)] =
                            existing.copy(value = value, expiresAtMs = expiresAtMs)
                        changed = true
                    }
                } else {
                    if (entries.size >= MAX_ENTRIES) continue
                    val key = Key(host, "/", name)
                    // The read-back carries no attributes, so a cookie first seen
                    // here may be the server's HttpOnly session cookie (set
                    // inside WebView): keep it HttpOnly, as Secure is kept on
                    // HTTPS, instead of reseeding it readable by page script.
                    entries[key] = Entry(
                        host, "/", name, value,
                        hostOnly = true, secure = isHttps, httpOnly = true,
                        expiresAtMs = now + SESSION_TTL_MS,
                    )
                    changed = true
                }
            }
            if (changed) storeVersion++
            changed
        }

        fun snapshot(): List<Entry> = synchronized(lock) {
            ensureLoadedLocked()
            val now = nowMs()
            entries.values.removeAll { it.expired(now) }
            entries.values.toList()
        }

        fun clear() {
            synchronized(lock) {
                loaded = true
                entries.clear()
                deferredDeletions.clear()
                deferredMergedNames.clear()
                generation++
                storeVersion++
                storeFile?.let { f ->
                    destroy(f)
                    destroy(File(f.parentFile, "${f.name}.tmp"))
                }
            }
        }

        fun flush() {
            synchronized(lock) {
                ensureLoadedLocked()
                flushLocked()
            }
        }

        /**
         * Writes the jar sealed (header + Base64 ciphertext); false if it could not.
         * There is no plaintext fallback: if sealing fails, nothing new is written
         * and any previous sealed file (itself expiry-bounded) is left as is.
         * Caller must hold [lock].
         */
        /** Deletes [f]; if the delete fails, truncates it first so no session
         * material survives a sign-out clear to resurrect on next launch. */
        private fun destroy(f: File) {
            if (runCatching { f.delete() }.getOrDefault(false) || !f.exists()) return
            runCatching { f.writeText("") }
            runCatching { f.delete() }
            if (f.exists()) Log.warn("cookies", "jar file could not be removed")
        }

        private fun flushLocked(): Boolean {
            // The persisted jar could not be opened yet: writing now would
            // overwrite the sealed session we have not read. In-memory cookies
            // still serve; the next flush after a successful load persists them.
            if (!loaded) return false
            val file = storeFile ?: return true
            val now = nowMs()
            entries.values.removeAll { it.expired(now) }
            if (entries.isEmpty()) {
                destroy(file)
                return !file.exists()
            }
            return runCatching {
                file.parentFile?.mkdirs()
                val plain = entries.values.joinToString("\n") { encode(it) }
                val sealed = sealer.seal(plain.toByteArray(Charsets.UTF_8))
                val tmp = File(file.parentFile, "${file.name}.tmp")
                tmp.writeText(SEALED_HEADER + "\n" + Base64.getEncoder().encodeToString(sealed) + "\n")
                // Rename only, never copy over: a copy truncates the previous
                // sealed jar first, so a crash mid-copy would corrupt the only
                // persisted session (dropped as WrongKey on next load) instead
                // of leaving it as is, as promised above. Same-directory rename
                // replaces atomically; if it fails, the old jar stands.
                if (!tmp.renameTo(file)) {
                    tmp.delete()
                    Log.warn("cookies", "flush failed: rename")
                    return@runCatching false
                }
                true
            }.getOrElse { e ->
                Log.warn("cookies", "flush failed: ${e::class.simpleName}")
                false
            }
        }

        /**
         * Whether a cookie with this name/domain/path scope would collide with a live
         * Secure cookie: same name, and domain and path scopes overlap, so some HTTPS
         * URL would be sent both. An expired Secure cookie no longer counts.
         */
        private fun touchesSecureCookie(name: String, domain: String, hostOnly: Boolean, path: String, now: Long): Boolean {
            fun inDomainScope(host: String, scopeDomain: String, scopeHostOnly: Boolean): Boolean =
                if (scopeHostOnly) host == scopeDomain else (host == scopeDomain || host.endsWith(".$scopeDomain"))
            fun domainsOverlap(e: Entry): Boolean = when {
                hostOnly && e.hostOnly -> domain == e.domain
                hostOnly -> inDomainScope(domain, e.domain, scopeHostOnly = false)
                e.hostOnly -> inDomainScope(e.domain, domain, scopeHostOnly = false)
                else -> inDomainScope(domain, e.domain, scopeHostOnly = false) ||
                    inDomainScope(e.domain, domain, scopeHostOnly = false)
            }
            fun pathCovers(cookiePath: String, reqPath: String): Boolean =
                reqPath == cookiePath ||
                    (reqPath.startsWith(cookiePath) && (cookiePath.endsWith("/") || reqPath.getOrNull(cookiePath.length) == '/'))
            return entries.values.any {
                it.secure && !it.expired(now) && it.name == name && domainsOverlap(it) &&
                    (pathCovers(it.path, path) || pathCovers(path, it.path))
            }
        }

        private fun parseUri(url: String): URI? = runCatching { URI(url) }.getOrNull()

        /**
         * [url] parsed only when it is ERP itself: http/https on [ERP_HOST] at the
         * scheme's default port with no userinfo — the same origin gate iOS and
         * Docs put on the session. Host alone is not enough: cookies are not
         * port-bound, so another service on this host at `:8443` (or a
         * userinfo-disguised authority a redirect names) could otherwise be
         * served the session and plant, overwrite or delete its cookies.
         */
        private fun erpUri(url: String): URI? {
            val uri = parseUri(url) ?: return null
            val defaultPort = when (uri.scheme?.lowercase()) {
                "https" -> 443
                "http" -> 80
                else -> return null
            }
            if (uri.userInfo != null || uri.port !in setOf(-1, defaultPort)) return null
            return uri.takeIf { it.host?.lowercase()?.trimEnd('.') == ERP_HOST }
        }

        private fun defaultPathOf(rawPath: String?): String {
            if (rawPath.isNullOrEmpty() || !rawPath.startsWith("/")) return "/"
            val slash = rawPath.lastIndexOf('/')
            return if (slash <= 0) "/" else rawPath.substring(0, slash)
        }

        private fun encode(e: Entry): String {
            val enc = Base64.getEncoder()
            fun b64(s: String) = enc.encodeToString(s.toByteArray(Charsets.UTF_8))
            return listOf(
                b64(e.domain),
                b64(e.path),
                b64(e.name),
                b64(e.value),
                if (e.hostOnly) "1" else "0",
                if (e.secure) "1" else "0",
                if (e.httpOnly) "1" else "0",
                e.expiresAtMs.toString(),
            ).joinToString("\t")
        }

        private fun decode(line: String): Entry? {
            val parts = line.split('\t')
            if (parts.size != 8) return null
            val dec = Base64.getDecoder()
            fun unb64(s: String) = String(dec.decode(s), Charsets.UTF_8)
            // Flags are exactly "0"/"1": anything else is a corrupt line, not
            // a Secure/HttpOnly cookie silently downgraded to false.
            if (parts[4] !in setOf("0", "1") || parts[5] !in setOf("0", "1") || parts[6] !in setOf("0", "1")) return null
            return runCatching {
                Entry(
                    domain = unb64(parts[0]),
                    path = unb64(parts[1]),
                    name = unb64(parts[2]),
                    value = unb64(parts[3]),
                    hostOnly = parts[4] == "1",
                    secure = parts[5] == "1",
                    httpOnly = parts[6] == "1",
                    expiresAtMs = parts[7].toLong(),
                )
            }.getOrNull()
        }

        /**
         * [header] with a Max-Age past [MAX_AGE_SECONDS] clamped to it (any
         * negative one to 0, i.e. expire now), before [HttpCookie.parse] sees it:
         * past Long range its parse throws and the whole cookie is dropped, and
         * within range the stored expiry wraps (see setCookies). The negative
         * rewrite also covers -1, which [HttpCookie] reads as its session-cookie
         * marker (`hasExpired()` is false for it), so a server deleting a cookie
         * with `Max-Age=-1` would otherwise keep it for the 7-day session bound.
         * Only the attribute list after the first ';' is touched, never the
         * cookie pair; an in-range Max-Age is left exactly as sent. A malformed
         * one (not an optional single sign plus digits: "-+5", "5x", bare
         * "Max-Age") returns null and the whole header is refused here, never
         * left to [HttpCookie.parse]: a runtime that ignores a bad attribute
         * instead of throwing would store the pair as a session cookie and
         * overwrite (or, rewritten to Max-Age=0, delete) the live one.
         */
        private fun clampMaxAge(header: String): String? {
            val firstSemi = header.indexOf(';')
            if (firstSemi < 0) return header
            val attributes = mutableListOf<String>()
            for (attribute in header.substring(firstSemi + 1).split(';')) {
                val eq = attribute.indexOf('=')
                val name = (if (eq < 0) attribute else attribute.substring(0, eq)).trim()
                if (!name.equals("max-age", ignoreCase = true)) {
                    attributes += attribute
                    continue
                }
                if (eq < 0) return null
                // HttpCookie strips one pair of surrounding quotes off an
                // attribute value, so a quoted number is still a number.
                val raw = attribute.substring(eq + 1).trim()
                    .removeSurrounding("\"").trim()
                val negative = raw.startsWith('-')
                val unsigned = if (negative || raw.startsWith('+')) raw.substring(1) else raw
                if (unsigned.isEmpty() || !unsigned.all { it in '0'..'9' }) return null
                val digits = unsigned.trimStart('0')
                if (digits.isEmpty()) {
                    // Zero however signed ("0", "-0", "+0"): already a deletion
                    // HttpCookie reads as Max-Age 0; leave it exactly as sent.
                    attributes += attribute
                    continue
                }
                // MAX_AGE_SECONDS has 8 digits; anything longer is past the cap
                // however many leading zeros the sender padded it with.
                val seconds = if (digits.length > 8) Long.MAX_VALUE else digits.toLong()
                attributes += when {
                    negative -> " Max-Age=0"
                    seconds <= MAX_AGE_SECONDS -> attribute
                    else -> " Max-Age=$MAX_AGE_SECONDS"
                }
            }
            return header.substring(0, firstSemi + 1) + attributes.joinToString(";")
        }

        // Header-injection and size guards, applied on every way in (server
        // Set-Cookie, WebView read-back, persisted jar): a name is an RFC 7230
        // token, a value carries no controls or ';' (the pair separator), and a
        // path no controls, ';' or space (the attribute separators).
        private fun validName(name: String): Boolean =
            // ASCII only: Char.isLetterOrDigit() also admits Unicode letters
            // and digits, which are not RFC 7230 token characters and cannot
            // ride in a Cookie/Set-Cookie header.
            name.length in 1..MAX_NAME_CHARS &&
                name.all { it in 'a'..'z' || it in 'A'..'Z' || it in '0'..'9' || it in TOKEN_SPECIALS }

        private fun validValue(name: String, value: String): Boolean =
            name.length + value.length <= MAX_NAME_VALUE_CHARS &&
                value.none { it.code < 0x20 || it.code == 0x7f || it == ';' }

        private fun validPath(path: String): Boolean =
            path.length in 1..MAX_PATH_CHARS && path.startsWith("/") &&
                path.none { it.code <= 0x20 || it.code == 0x7f || it == ';' }

        private fun validCookie(name: String, value: String, path: String): Boolean =
            validName(name) && validValue(name, value) && validPath(path)

        /**
         * Whether a normalized (lowercase, dot-trimmed) `Domain` attribute may
         * name a cookie for [ERP_HOST]: the host itself, or its immediate
         * parent domain. The parent must itself contain a dot, so a pinned
         * `example.com` would never accept `Domain=com` (a public suffix) and
         * [ERP_HOST] never accepts `Domain=in`. Grandparents are rejected
         * too — only the one parent ASP.NET-style scoping actually uses is
         * let through, and the cookie is stored host-only regardless.
         * Mirrors `domain_accepted` in the Rust jar (`cookies.rs`).
         */
        private fun domainAccepted(domain: String): Boolean {
            if (domain == ERP_HOST) return true
            val parent = ERP_HOST.substringAfter('.', "")
            return parent.contains('.') && domain == parent
        }

        /**
         * RFC 6265bis cookie-name prefixes: `__Secure-` may only be set with
         * `Secure`, and `__Host-` only with `Secure`, `Path=/` and no `Domain`
         * attribute. Without this a plain-HTTP response (or a `Domain=` one)
         * could plant the very name the prefix exists to keep HTTPS- and
         * host-bound, and this jar would then serve it over HTTP / seed it to
         * WebView as if the guarantee held. Prefix matching is
         * case-insensitive, as in browsers, so `__host-` cannot slip past.
         */
        private fun validPrefix(name: String, secure: Boolean, path: String, hasDomain: Boolean): Boolean {
            val lower = name.lowercase()
            return when {
                lower.startsWith("__host-") -> secure && path == "/" && !hasDomain
                lower.startsWith("__secure-") -> secure
                else -> true
            }
        }

        private companion object {
            /** Longest cookie lifetime kept: 400 days, the RFC 6265bis / browser cap. */
            const val MAX_AGE_SECONDS = 400L * 24 * 60 * 60

            /** Most cookies kept for ERP (browsers cap a domain near 180; ERP sets a handful). */
            const val MAX_ENTRIES = 256
            const val MAX_NAME_CHARS = 256
            const val MAX_NAME_VALUE_CHARS = 8192
            const val MAX_PATH_CHARS = 1024
            const val MAX_HEADER_CHARS = 16_384
            const val MAX_JAR_FILE_BYTES = 8L * 1024 * 1024
            const val TOKEN_SPECIALS = "!#$%&'*+-.^_`|~"
        }
    }

    private val jar = Jar(sealer = KeystoreSealer)
    @Volatile private var webViewAttached = false
    @Volatile private var filesDir: File? = null

    /** Serializes every Chromium-store access — seeding ([syncToWebView]), mirroring
     * ([setCookies]), reading back ([syncFromWebView]) — against emptying it ([clear]),
     * which holds it across the jar clear too. A sign-out/account-switch clear therefore
     * can't be undone by a mirror or read-back already under way: each either finishes
     * before the clear (and is emptied by it) or starts after it (and sees the emptied
     * store / new jar generation). Lock order is always webViewLock, then the jar lock. */
    private val webViewLock = Any()

    fun init(filesDir: File) {
        this.filesDir = filesDir
        jar.init(filesDir)
    }

    private fun markerFile(): File? = filesDir?.let { File(it, WEBVIEW_MARKER) }

    /** Whether [clear] must empty Chromium's store: WebView is attached now, was seeded in
     * an earlier process ([WEBVIEW_MARKER] survived), or the jar held session cookies that
     * may have been seeded before the marker existed. Otherwise Chromium stays unloaded. */
    internal fun shouldClearWebView(attached: Boolean, markerExists: Boolean, jarHadCookies: Boolean): Boolean =
        attached || markerExists || jarHadCookies

    /**
     * The host-only pairs of a [CookieManager.getCookie] header for ERP, given the
     * header for the same path on the parent platform domain (`mastersofterp.in`).
     * `getCookie` reports no domain provenance: the ERP header mixes host-only ERP
     * cookies with `Domain=mastersofterp.in` ones — which a sibling tenant college
     * can plant, and which Chromium would also send to every other tenant — while
     * the parent header holds exactly those parent-domain pairs (a host-only ERP
     * cookie is never sent to the parent). Subtracting the parent pairs (as a
     * multiset, so a name held in both scopes keeps its host-only value) therefore
     * leaves only cookies ERP itself set for its own host. A name still left with
     * two different values (e.g. two paths) is ambiguous and dropped rather than
     * guessed, and a null [parentHeader] — the probe failed, so provenance is
     * unproven — absorbs nothing. (Unlike an ERP response header, where a
     * parent `Domain` is accepted host-only because the setter is proven to
     * be ERP itself, a parent-domain pair here may be sibling-planted, so it
     * is never absorbed.) Pure, so the mirror's pin is JVM-testable;
     * [CookieManager] itself is not.
     */
    internal fun hostOnlyCookieHeader(header: String?, parentHeader: String?): String {
        if (header.isNullOrEmpty() || parentHeader == null) return ""
        fun pairs(raw: String): List<Pair<String, String>> = raw.split(';').mapNotNull { part ->
            val eq = part.indexOf('=')
            if (eq <= 0) return@mapNotNull null
            val name = part.substring(0, eq).trim()
            if (name.isEmpty()) null else name to part.substring(eq + 1).trim()
        }
        val parentPairs = pairs(parentHeader).toMutableList()
        val hostOnly = pairs(header).filterNot { parentPairs.remove(it) }
        val valuesByName = hostOnly.groupBy({ it.first }, { it.second })
        return hostOnly
            .filter { valuesByName.getValue(it.first).distinct().size == 1 }
            .distinct()
            .joinToString("; ") { "${it.first}=${it.second}" }
    }

    override fun cookie(url: String): String? = guard("read", null) { jar.cookie(url) }

    override fun setCookies(url: String, cookies: List<String>) {
        guard("store", Unit) {
            // Generation captured at entry: if a sign-out/account-switch clear lands while
            // this store is under way, the clear wins — neither the jar write nor the
            // WebView mirror below may bring the previous account's cookies back.
            val generation = jar.generation()
            // Only the jar's accepted, host-only-normalized headers are mirrored: the raw
            // response headers could carry Domain=mastersofterp.in, which Chromium would
            // honour as written and send to every sibling tenant.
            val accepted = jar.setCookies(url, cookies, generation)
            if (accepted.isEmpty()) return@guard
            if (!webViewAttached) return@guard
            synchronized(webViewLock) {
                // Re-checked under the lock clear() holds while emptying Chromium: a mirror
                // delayed past that clear is dropped, not applied to the emptied store
                // (where syncFromWebView would later read it back into the jar).
                if (!webViewAttached || jar.generation() != generation) return@synchronized
                runCatching {
                    val cm = CookieManager.getInstance()
                    accepted.forEach { cm.setCookie(url, it) }
                }
            }
        }
    }

    override fun clear() = guard("clear", Unit) {
        // Held across the jar clear and the Chromium emptying as one step: a mirror or
        // read-back can then never observe the new jar generation while Chromium still
        // holds the previous account's cookies.
        synchronized(webViewLock) {
            // Snapshot before clearing: a non-empty jar is evidence WebView may hold copies.
            val jarHadCookies = jar.snapshot().isNotEmpty()
            jar.clear()
            val marker = markerFile()
            if (shouldClearWebView(webViewAttached, marker?.exists() == true, jarHadCookies)) {
                // Keep the marker while WebView is attached: mirrored setCookies can refill
                // Chromium's store without another syncToWebView. Drop it only once the
                // store is emptied and nothing in this process can refill it, so a failed
                // clear is retried by the next one.
                if (clearWebViewJar() && !webViewAttached) {
                    marker?.let { runCatching { it.delete() } }
                }
            }
        }
    }

    override fun flush() = guard("flush", Unit) {
        jar.flush()
        if (webViewAttached) {
            synchronized(webViewLock) {
                runCatching { CookieManager.getInstance().flush() }
            }
        }
    }

    /** A jar entry as a WebView seed header, carrying its remaining life. */
    private fun seedHeader(entry: Jar.Entry): String {
        val remainingSeconds = ((entry.expiresAtMs - System.currentTimeMillis() + 999L) / 1000L).coerceAtLeast(1L)
        return entry.toSetCookieHeader(remainingSeconds)
    }

    /**
     * Seeds Android's WebView [CookieManager] with the current ERP cookies right before opening
     * the in-app ERP browser, clearing any stale WebView cookies first. Never called until WebView
     * is actually opened.
     */
    fun syncToWebView(originUrl: String) = guard("sync_to_webview", Unit) {
        synchronized(webViewLock) {
            webViewAttached = true
            // Record before seeding: from here Chromium's on-disk store may hold ERP
            // cookies, and a later process must clear them on sign-out/account switch.
            runCatching {
                markerFile()?.let { marker ->
                    marker.parentFile?.mkdirs()
                    if (!marker.exists()) marker.createNewFile()
                }
            }.onFailure { e -> Log.warn("cookies", "webview marker failed: ${e::class.simpleName}") }
            val cm = CookieManager.getInstance()
            @Suppress("DEPRECATION") // Synchronous removal prevents a race with setCookie immediately below.
            cm.removeAllCookie()
            // Seed the session only into a WebView actually showing ERP over
            // HTTPS (default port, no userinfo, as Docs gates the session);
            // for any other origin the store above stays cleared.
            if (!isErpHttpsUrl(originUrl)) {
                cm.flush()
                return@synchronized
            }
            for (entry in jar.snapshot()) {
                cm.setCookie("https://${entry.domain}${entry.path}", seedHeader(entry))
            }
            cm.flush()
        }
    }

    /**
     * Absorbs any cookie updates made inside the ERP WebView back into the lightweight
     * jar, then restores Chromium's store to exactly the jar's host-only cookies.
     *
     * Both directions keep the host pin. Inbound, `getCookie(url)` has no domain
     * provenance: it mixes host-only ERP cookies with `Domain=mastersofterp.in` ones a
     * sibling tenant could plant (session fixation, absorbed host-only for 7 days) or
     * shadow a live session cookie under the same name. Probing the parent domain at
     * the same path identifies those pairs ([hostOnlyCookieHeader]); only the proven
     * host-only remainder is merged, so a legitimately rotated or newly set ERP cookie
     * still lands while a planted parent-domain one never does. Outbound, a
     * parent-domain cookie set during browsing (by ERP, a sibling subresource, or a
     * redirect) would otherwise stay in Chromium and ride to sibling-tenant
     * subresources for the rest of the session, so after the merge the store is
     * emptied and reseeded host-only from the jar, as [syncToWebView] seeds it. That
     * also drops cookies for other hosts and ERP cookies scoped to paths this read
     * could not see — the store is ERP's alone, as [syncToWebView]'s clearing already
     * assumes — and bounds any parent-domain leak to the page load that set it.
     */
    fun syncFromWebView(url: String) = guard("sync_from_webview", Unit) {
        // Read, merge and reseed under the lock clear() holds while emptying Chromium,
        // with the generation captured inside it: a read-back can't pair the post-clear
        // generation with pre-clear Chromium cookies and merge the previous account
        // back in, and a clear can't land between the merge and the reseed to be
        // undone by it. The flush stays outside — after a clear it just rewrites the
        // emptied jar.
        val changed = synchronized(webViewLock) {
            if (!webViewAttached) return@guard
            val generation = jar.generation()
            // Captured before the Chromium read: a store landing while it runs
            // (its mirror queued behind this lock) makes the snapshot stale,
            // and the merge below is refused rather than overwriting it. The
            // reseed still runs from the jar, so Chromium ends with the
            // fresher store either way.
            val storeVersion = jar.storeVersion()
            val uri = runCatching { URI(url) }.getOrNull() ?: return@guard
            // Pinned and HTTPS-only (as on iOS): a read-back for any other
            // host (another tenant college included), a non-default port, or
            // ERP over plain http merges nothing and leaves the store as seeded.
            if (!isErpHttpsUrl(url)) return@guard
            val cm = CookieManager.getInstance()
            val header = cm.getCookie(url)
            // Same path on the parent platform domain: exactly the parent-domain
            // pairs in the ERP header. A failed probe proves nothing, so it absorbs
            // nothing — but the scrub below still runs, failing closed both ways.
            val parentHost = ERP_HOST.substringAfter('.')
            val probeUrl = "https://$parentHost${uri.rawPath.orEmpty().ifEmpty { "/" }}"
            val parentHeader = runCatching { cm.getCookie(probeUrl) ?: "" }.getOrNull()
            val merged = jar.mergeCookieHeader(url, hostOnlyCookieHeader(header, parentHeader), generation, storeVersion)
            @Suppress("DEPRECATION") // Synchronous removal prevents a race with setCookie immediately below.
            cm.removeAllCookie()
            for (entry in jar.snapshot()) {
                cm.setCookie("https://${entry.domain}${entry.path}", seedHeader(entry))
            }
            cm.flush()
            merged
        }
        if (changed) jar.flush()
    }

    /**
     * Empties Chromium's cookie store and its site storage; false if it couldn't, so
     * [clear] keeps the marker. Cookies alone are not the session's whole footprint:
     * the ERP WebView runs with DOM storage on, so a token or profile the page kept
     * in localStorage/IndexedDB would otherwise survive sign-out/account switch and
     * be readable by the next account's page on the same origin. Only [clear] calls
     * this — seeding/read-back within one account keep the site's storage.
     */
    @Suppress("DEPRECATION")
    private fun clearWebViewJar(): Boolean = runCatching {
        CookieManager.getInstance().apply {
            removeAllCookie()
            flush()
        }
        WebStorage.getInstance().deleteAllData()
        true
    }.getOrElse { e ->
        Log.warn("cookies", "webview clear failed: ${e::class.simpleName}")
        false
    }

    private inline fun <T> guard(what: String, fallback: T, work: () -> T): T = runCatching(work).getOrElse { e ->
        Log.warn("cookies", "$what failed: ${e::class.simpleName}")
        fallback
    }
}
