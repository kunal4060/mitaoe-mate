@file:OptIn(ExperimentalForeignApi::class)

package mitaoemate.host

import kotlinx.cinterop.ExperimentalForeignApi
import platform.Foundation.NSApplicationSupportDirectory
import platform.Foundation.NSData
import platform.Foundation.NSDate
import platform.Foundation.NSFileManager
import platform.Foundation.NSFileModificationDate
import platform.Foundation.NSFileSize
import platform.Foundation.NSHTTPCookie
import platform.Foundation.NSHTTPCookieDomain
import platform.Foundation.NSHTTPCookieExpires
import platform.Foundation.NSHTTPCookieMaximumAge
import platform.Foundation.NSHTTPCookieStorage
import platform.Foundation.NSLock
import platform.Foundation.NSNumber
import platform.Foundation.NSPropertyListBinaryFormat_v1_0
import platform.Foundation.NSPropertyListSerialization
import platform.Foundation.NSSearchPathForDirectoriesInDomains
import platform.Foundation.NSURL
import platform.Foundation.NSURLIsExcludedFromBackupKey
import platform.Foundation.NSUserDomainMask
import platform.Foundation.dataWithContentsOfFile
import platform.Foundation.dateWithTimeIntervalSince1970
import platform.Foundation.distantPast
import platform.Foundation.timeIntervalSince1970
import platform.Foundation.writeToFile
import platform.WebKit.WKWebsiteDataStore
import platform.WebKit.WKWebsiteDataTypeCookies
import platform.WebKit.WKWebsiteDataTypeDiskCache
import platform.WebKit.WKWebsiteDataTypeIndexedDB
import platform.WebKit.WKWebsiteDataTypeLocalStorage
import platform.WebKit.WKWebsiteDataTypeMemoryCache
import platform.WebKit.WKWebsiteDataTypeSessionStorage
import platform.darwin.dispatch_async
import platform.darwin.dispatch_get_main_queue
import mitaoemate.core.CookiePort
import mitaoemate.core.SecretOpen
import mitaoemate.data.ERP_HOST
import mitaoemate.observability.Log

private const val FILE_NAME = "vtop_cookies.v1"

/** Sealing alias, as on Android: [IosSecretPort]'s Secure Enclave key for the cookie jar. */
private const val SEAL_ALIAS = "cookies"

/** First bytes of a sealed jar file; a file without them is the legacy plaintext format. */
private const val SEALED_HEADER = "v2\n"

/** How long a session cookie (no expiry from the server) may be kept: 7 days, as on Android. */
private const val SESSION_TTL_SECONDS = 7.0 * 24 * 60 * 60

/** Longest life a persistent cookie may keep: 400 days, as on Android (RFC 6265bis cap). */
private const val MAX_COOKIE_AGE_SECONDS = 400.0 * 24 * 60 * 60

/** Most cookies the jar holds, as on Android: updates and deletions of known cookies
 * always land, new names past the cap do not, so an ERP response (or a compromised
 * one) cannot grow memory, the sealed file, or every later Cookie header without limit. */
private const val MAX_ENTRIES = 256

/** Per-cookie size caps, as on Android: the entry cap alone does not bound
 * memory, the sealed file, or the Cookie header if each value is unbounded. */
private const val MAX_NAME_CHARS = 256
private const val MAX_NAME_VALUE_CHARS = 8192
private const val MAX_PATH_CHARS = 1024

/** Largest jar file [IosCookiePort] reads back (8 MiB, as on Android): a bigger
 * file is not one this jar wrote, and reading it whole would OOM the restore. */
private const val MAX_JAR_FILE_BYTES = 8L * 1024 * 1024

/**
 * ERP's cookies in [NSHTTPCookieStorage.sharedHTTPCookieStorage], which matches, replaces and
 * expires them. It forgets session cookies when the app ends (ERP's are), so [flush] keeps those
 * in a file. Changes are copied to the web view's store, which lives in another process: a web view
 * that shows ERP calls [syncToWebView] before it loads and [syncFromWebView] after. Values are
 * never logged.
 *
 * At rest the file is sealed with a Secure Enclave key ([IosSecretPort], alias `"cookies"`): it
 * holds only a version header and ciphertext, never cookie values, and there is no plaintext
 * fallback — if sealing fails, nothing is written. A pre-sealing plaintext file is migrated into
 * the sealed format on first load, or deleted if that fails. Session cookies are bounded to
 * [SESSION_TTL_SECONDS] from when they were set (a legacy file's from when it was written), so no
 * cookie is persisted or served indefinitely; the deadline travels inside the sealed file, so a
 * flush or a relaunch does not renew it.
 *
 * Cookies are pinned to [ERP_HOST]: the ERP runs on a shared multi-tenant platform
 * (`*.mastersofterp.in`, one subdomain per college), and Foundation alone would honour a
 * `Domain=mastersofterp.in` attribute — not a public suffix — sending the MITAOE session
 * to every other tenant college. Only cookies set by [ERP_HOST] itself whose domain is
 * [ERP_HOST] (host-only, or `Domain=[ERP_HOST]`) are stored, mirrored to the web view, or
 * served back, and only to [ERP_HOST]; parent-domain, sibling-tenant and other-host
 * cookies are rejected, and any already in storage or in the persisted jar from before
 * the pin are dropped. An accepted `Domain=[ERP_HOST]` is stored host-only (the leading
 * dot stripped): as a domain cookie Foundation and the web view would also send it to
 * subdomains of [ERP_HOST], which the pin exists to prevent. A persistent cookie's
 * expiry is likewise clamped to [MAX_COOKIE_AGE_SECONDS], so none is kept indefinitely
 * in shared storage or the web view either.
 *
 * Writes are HTTPS-only on top of the pin: ERP is an HTTPS origin, so a plain-HTTP
 * response for [ERP_HOST] (a downgrade or an on-path attacker) may not set, overwrite,
 * shadow or delete (`Max-Age=0`) any cookie here — above all the `Secure` session
 * cookie, which RFC 6265bis says an insecure origin must leave alone, as Android's
 * jar enforces. Neither [setCookies] nor [syncFromWebView] accepts an `http://`
 * origin; reads still follow the cookies' own `Secure` flag via Foundation.
 */
object IosCookiePort : CookiePort {
    private val storage get() = NSHTTPCookieStorage.sharedHTTPCookieStorage
    private val webStore get() = WKWebsiteDataStore.defaultDataStore()
    private val lock = NSLock()
    internal var restored = false

    /** Epoch seconds; tests move it to age a session cookie past its deadline. */
    internal var nowSeconds: () -> Double = { NSDate().timeIntervalSince1970 }

    /** Deadline per session cookie (domain|path|name), from when it was set. Guarded by [lock]. */
    private val deadlines = mutableMapOf<String, Double>()

    /**
     * Session cookies (key to value) that already reached their deadline in this process.
     * The web view's store holds its own copy with no deadline on it, so without this a
     * [syncFromWebView] after the prune would read the expired copy back as a brand-new
     * cookie and renew its bound — indefinitely, one web view session at a time. A server
     * re-set through [setCookies] clears the entry. Guarded by [lock].
     */
    private val expiredSession = mutableMapOf<String, String>()

    /** Records an expired-session tombstone, evicting the eldest past
     * [MAX_ENTRIES]: unbounded, rotated cookie names would retain expired
     * session values in memory for the life of the process. Lock held. */
    private fun tombstone(key: String, value: String) {
        expiredSession[key] = value
        while (expiredSession.size > MAX_ENTRIES) expiredSession.remove(expiredSession.keys.first())
    }

    /** Bumped by [clear], so a store, mirror, or web view read that was under way
     * can't bring the cookies back. Guarded by [lock]. */
    private var generation = 0

    /** Bumped by every [setCookies] store that lands, so a web view read whose
     * snapshot predates a fresher store is dropped instead of overwriting it
     * with the stale copy. A [syncFromWebView] merge does not bump it: merges
     * are serialised by the web-work queue, and bumping would invalidate a
     * second queued read-back whose snapshot is taken after the first merge.
     * Guarded by [lock]. */
    private var storeVersion = 0

    /** The current generation, for a store to capture at entry (as Android's jar does). */
    internal fun generation(): Int = locked { generation }

    /** Runs [work] alone, with the last launch's session cookies back in [storage]. */
    private inline fun <T> locked(work: () -> T): T = lock.withLock {
        // A restore that could not open the jar yet (key unavailable, e.g. before first
        // unlock) is retried on the next call instead of being forgotten.
        if (!restored) restored = restore()

        // An expired session cookie is neither served nor left in the file.
        if (pruneExpired()) save()
        work()
    }

    /** [domain] without a leading/trailing dot, lowercased: how cookie domains compare. */
    private fun normalizedDomain(domain: String): String =
        domain.lowercase().removePrefix(".").removeSuffix(".")

    /** Whether [cookie] belongs to ERP's host alone, never the parent platform domain
     * (`mastersofterp.in`), a sibling tenant college, or any other host. */
    private fun isPinned(cookie: NSHTTPCookie): Boolean = normalizedDomain(cookie.domain) == ERP_HOST

    /** ERP itself on its default port, no userinfo — the same gate Docs puts on the
     * session cookie. A non-default port is another origin on the same host and gets
     * neither reads nor writes. [schemes] maps each allowed scheme to its default port. */
    private fun isErpUrl(url: String, schemes: Map<String, Int>): Boolean {
        val parsed = NSURL.URLWithString(url) ?: return false
        val defaultPort = parsed.scheme?.lowercase()?.let(schemes::get) ?: return false
        return parsed.user == null && parsed.password == null &&
            parsed.host?.let { normalizedDomain(it) } == ERP_HOST &&
            parsed.port?.intValue in setOf(null, defaultPort)
    }

    private fun isErpUrl(url: String): Boolean = isErpUrl(url, mapOf("http" to 80, "https" to 443))

    /** Whether [url] is ERP over HTTPS — the only origin that may write cookies here.
     * Host alone is not enough: `http://` on [ERP_HOST] must not plant, overwrite,
     * shadow or delete the `Secure` session cookie (session fixation). */
    private fun isHttpsErpUrl(url: String): Boolean = isErpUrl(url, mapOf("https" to 443))

    /**
     * [cookie] as it may be kept: host-only (a `Domain=[ERP_HOST]` cookie's leading dot
     * stripped, so neither Foundation nor the web view sends it to a subdomain) and with
     * a persistent expiry clamped to [MAX_COOKIE_AGE_SECONDS] from now. Unchanged
     * cookies are returned as-is; one that needs rebuilding but whose
     * properties cannot be rebuilt is null — callers drop it rather than
     * keep the domain cookie (sent to subdomains) or the over-cap expiry
     * the rebuild exists to remove.
     */
    private fun normalized(cookie: NSHTTPCookie): NSHTTPCookie? {
        // Shape and prefix guards on every way in (server Set-Cookie, web view
        // read-back, persisted jar), as on Android: a token name, a value with
        // no controls or ';', a bounded path, and RFC 6265bis prefixes —
        // `__Secure-` only with Secure, `__Host-` only with Secure, Path=/ and
        // no Domain attribute (the leading dot). Without the prefix rule a
        // `__Secure-` cookie set without Secure over HTTPS would then be
        // served over plain HTTP, the very thing the prefix exists to prevent.
        // Prefix matching is case-insensitive, as in browsers.
        val lowerName = cookie.name.lowercase()
        val validShape = cookie.name.length in 1..MAX_NAME_CHARS &&
            cookie.name.all { it in 'a'..'z' || it in 'A'..'Z' || it in '0'..'9' || it in "!#$%&'*+-.^_`|~" } &&
            cookie.name.length + cookie.value.length <= MAX_NAME_VALUE_CHARS &&
            cookie.value.none { it.code < 0x20 || it.code == 0x7f || it == ';' } &&
            cookie.path.length in 1..MAX_PATH_CHARS && cookie.path.startsWith("/") &&
            cookie.path.none { it.code <= 0x20 || it.code == 0x7f || it == ';' } &&
            when {
                lowerName.startsWith("__host-") ->
                    cookie.secure && cookie.path == "/" && !cookie.domain.startsWith(".")
                lowerName.startsWith("__secure-") -> cookie.secure
                else -> true
            }
        if (!validShape) return null
        val domain = normalizedDomain(cookie.domain)
        val expires = cookie.expiresDate?.timeIntervalSince1970
        val cap = nowSeconds() + MAX_COOKIE_AGE_SECONDS
        if (cookie.domain == domain && (expires == null || expires <= cap)) return cookie
        val raw = cookie.properties ?: return null
        val properties = mutableMapOf<Any?, Any?>()
        raw.forEach { (name, value) -> properties[name] = value }
        properties[NSHTTPCookieDomain] = domain
        if (expires != null && expires > cap) {
            // A Max-Age that produced the over-cap expiry rides in the properties too,
            // and cookieWithProperties may honour it over the clamped Expires — dropping
            // it is what makes the clamp stick. Only here: a Max-Age=0 deletion rebuilt
            // for its domain alone must keep the attribute that deletes it.
            properties.remove(NSHTTPCookieMaximumAge)
            properties[NSHTTPCookieExpires] = NSDate.dateWithTimeIntervalSince1970(cap)
        }
        return NSHTTPCookie.cookieWithProperties(properties)
    }

    /** Whether [cookie] is the very session cookie that already expired here ([expiredSession]). */
    private fun isExpiredSession(cookie: NSHTTPCookie): Boolean {
        val clean = normalized(cookie) ?: return false
        return clean.sessionOnly && expiredSession[key(clean)] == clean.value
    }

    /**
     * [cookies] split into those the jar may take and new names past [MAX_ENTRIES],
     * judged in order against the cookies already held (a deletion in the batch
     * frees its slot for a later new name, as on Android). Lock held: [all] is
     * read here. Keys compare on the normalized domain, so a `Domain=[ERP_HOST]`
     * spelling counts as the host-only cookie it will be stored as.
     */
    private fun capped(cookies: List<NSHTTPCookie>): Pair<List<NSHTTPCookie>, List<NSHTTPCookie>> {
        fun capKey(cookie: NSHTTPCookie) = "${normalizedDomain(cookie.domain)}|${cookie.path}|${cookie.name}"
        val keys = all().filter(::isPinned).mapTo(mutableSetOf(), ::capKey)
        val now = nowSeconds()
        val accepted = mutableListOf<NSHTTPCookie>()
        val overCap = mutableListOf<NSHTTPCookie>()
        for (cookie in cookies) {
            val key = capKey(cookie)
            val deletion = !cookie.sessionOnly &&
                (cookie.expiresDate?.timeIntervalSince1970 ?: Double.POSITIVE_INFINITY) <= now
            when {
                deletion -> {
                    keys.remove(key)
                    accepted += cookie
                }
                key in keys -> accepted += cookie
                keys.size >= MAX_ENTRIES -> overCap += cookie
                else -> {
                    keys += key
                    accepted += cookie
                }
            }
        }
        return accepted to overCap
    }

    override fun cookie(url: String): String? = locked {
        if (!isErpUrl(url)) return@locked null
        // RFC 6265: longer paths first, so a path-scoped session cookie wins over a
        // same-name cookie at "/" when both are sent (as Android's jar orders them).
        val cookies = NSURL.URLWithString(url)?.let(storage::cookiesForURL).orEmpty()
            .map { it as NSHTTPCookie }.filter(::isPinned)
            .sortedByDescending { it.path.length }
        NSHTTPCookie.requestHeaderFieldsWithCookies(cookies)["Cookie"] as? String
    }?.ifEmpty { null }

    override fun setCookies(url: String, cookies: List<String>) {
        // Pinned and HTTPS-only: only ERP itself over HTTPS may set cookies here,
        // and only for its own host — a Domain=mastersofterp.in (parent),
        // sibling-tenant, other-host or plain-http cookie is dropped before it
        // can reach storage or the web view's store.
        if (!isHttpsErpUrl(url)) return
        // Generation captured at entry, before parsing: if a sign-out/account-switch
        // clear lands while this store is under way, the clear wins — neither the
        // storage write nor the web view mirror below may bring the previous
        // account's cookies back (the same rule as Android's jar).
        setCookies(url, cookies, generation())
    }

    /** [setCookies] for a store that started in [expectedGeneration]; dropped if a
     * [clear] has moved past it by the time the store (or its mirror) would land. */
    internal fun setCookies(url: String, cookies: List<String>, expectedGeneration: Int) {
        if (!isHttpsErpUrl(url)) return
        val origin = NSURL.URLWithString(url) ?: return
        val parsed = cookies.flatMap { NSHTTPCookie.cookiesWithResponseHeaderFields(mapOf<Any?, Any?>("Set-Cookie" to it), origin) }
            .map { it as NSHTTPCookie }.filter(::isPinned).mapNotNull(::normalized)
        locked {
            if (generation != expectedGeneration) return@locked
            // New names past the cap are dropped before storage, the mirror and
            // the deadline/tombstone bookkeeping alike: a dropped cookie must
            // not clear an expired-session tombstone it never replaced.
            val accepted = capped(parsed).first
            if (accepted.isEmpty()) return@locked
            storage.setCookies(accepted, forURL = origin, mainDocumentURL = null)
            storeVersion++
            val deadline = nowSeconds() + SESSION_TTL_SECONDS
            accepted.forEach { cookie ->
                // The server (re)set it now, so its bound runs from now. A cookie with a server
                // expiry (or a Max-Age=0 deletion) needs no bound of ours.
                expiredSession.remove(key(cookie))
                if (cookie.sessionOnly) deadlines[key(cookie)] = deadline else deadlines.remove(key(cookie))
            }
            web { done ->
                // Re-checked when the mirror actually runs: a clear since the store
                // above must not be undone in the web view's store either (where
                // syncFromWebView would later read it back into storage).
                if (generation() != expectedGeneration) done() else setInWebStore(accepted, done)
            }
        }
    }

    override fun clear() = locked {
        generation++
        deadlines.clear()
        expiredSession.clear()
        all().forEach(storage::deleteCookie)
        NSFileManager.defaultManager.removeItemAtPath(supportFile(FILE_NAME), null)
        // Site data too, not cookies alone: a token/profile the ERP page kept
        // in localStorage/IndexedDB, or an authenticated page in the HTTP
        // cache, would otherwise survive sign-out/account switch and be
        // readable by the next account on the same origin.
        web { done -> clearWebStore(done, siteData = true) }
    }

    override fun flush() = locked { save() }

    /** Makes the web view's cookies exactly these, then calls [then] on the main thread. */
    fun syncToWebView(then: () -> Unit) {
        val started = generation()
        web { done -> clearWebStore(done) }
        web { done ->
            // A clear since this sync began wins: seed nothing, and do not run [then]
            // (the load it starts) with the previous account's session.
            if (generation() != started) done() else setInWebStore(locked { all() }, done)
        }
        web { done ->
            done()
            if (generation() == started) then()
        }
    }

    /** Takes back what the web view changed in the cookies for [url]. */
    fun syncFromWebView(url: String) {
        // Pinned and HTTPS-only: a web view showing any other host (another
        // tenant college included), or ERP over plain http, contributes
        // nothing back to the jar.
        if (!isHttpsErpUrl(url)) return
        val (started, startedStore) = locked { generation to storeVersion }
        web { done ->
            webStore.httpCookieStore.getAllCookies { cookies ->
                val incoming = cookies.orEmpty().map { it as NSHTTPCookie }
                // Judged under the lock (the tombstone map lives there), acted on below.
                var scrub = emptyList<NSHTTPCookie>()
                var reseed = emptyList<NSHTTPCookie>()
                locked {
                    if (generation != started) return@locked
                    // The snapshot predates a store that landed while the read was
                    // in flight (a rotated session cookie from an HTTP response,
                    // say): merging it would overwrite the fresher value with the
                    // web view's stale copy, and scrubbing from it could delete
                    // the mirror of that store. The fresher store wins whole;
                    // its own mirror brings the web view up to date.
                    if (storeVersion != startedStore) return@locked
                    val known = all().associate { key(it) to it.value }
                    // The web view's copy of a session cookie that already reached
                    // its deadline here is not a new cookie: merging it would
                    // renew the bound the prune just enforced. The scrub below
                    // deletes it from the web view's store instead. New names
                    // past the cap are not merged either, and are scrubbed below
                    // without reseeding, so they cannot ride in the web view
                    // until a later sync finds room for them.
                    // Shape-invalid cookies are scrubbed below and never
                    // merged, so they must not consume cap slots here: 256
                    // junk names in the web view would otherwise push a
                    // valid new cookie over the cap and get it scrubbed
                    // (deleted) instead of merged.
                    val (accepted, overCap) = capped(
                        incoming.filter(::isPinned).filterNot(::isExpiredSession)
                            .filter { normalized(it) != null },
                    )
                    accepted.mapNotNull(::normalized).forEach { cookie ->
                        storage.setCookie(cookie)
                        when {
                            !cookie.sessionOnly -> deadlines.remove(key(cookie))
                            // New or rotated in the web view: its bound runs from now.
                            // Unchanged: keep the deadline it already had.
                            known[key(cookie)] != cookie.value || key(cookie) !in deadlines ->
                                deadlines[key(cookie)] = nowSeconds() + SESSION_TTL_SECONDS
                        }
                    }
                    save()
                    // Filtering the merge is not enough: a parent-domain cookie set
                    // during browsing would stay in the web view's store and ride
                    // to sibling-tenant colleges until the next syncToWebView
                    // clear (Android scrubs its store after the merge for the
                    // same reason). Delete every non-pinned cookie there, every
                    // pinned domain cookie (leading dot: it would also go to
                    // subdomains), every pinned cookie whose expiry is past the
                    // cap (the clamped copy merged above does not bound the web
                    // view's own), and every expired session cookie, reseeding
                    // the pinned ones in their normalized form.
                    scrub = incoming.filter {
                        !isPinned(it) || it.domain != normalizedDomain(it.domain) ||
                            normalized(it) !== it || isExpiredSession(it)
                    } + overCap
                    reseed = scrub
                        .filter { isPinned(it) && !isExpiredSession(it) && overCap.none { dropped -> dropped === it } }
                        .mapNotNull(::normalized)
                }
                if (scrub.isEmpty()) {
                    done()
                } else {
                    var left = scrub.size
                    scrub.forEach { cookie ->
                        webStore.httpCookieStore.deleteCookie(cookie) {
                            if (--left == 0) {
                                // A clear since the read wins: reseed nothing
                                // (its own queued clear empties the store).
                                if (generation() != started) done()
                                else setInWebStore(reseed, done)
                            }
                        }
                    }
                }
            }
        }
    }

    /** The cookies as the Cookie-Editor browser extension imports them. Secret: only for the student to copy. */
    fun exportCookieEditorJson(): String {
        // By hand: NSJSONSerialization writes a Kotlin Boolean as 1. Control characters
        // are escaped too: a raw one in a value would make the export invalid JSON.
        fun text(value: String): String = buildString {
            append('"')
            value.forEach { c ->
                when (c) {
                    '\\' -> append("\\\\")
                    '"' -> append("\\\"")
                    '\n' -> append("\\n")
                    '\r' -> append("\\r")
                    '\t' -> append("\\t")
                    '\b' -> append("\\b")
                    '\u000C' -> append("\\f")
                    else -> if (c < ' ') append("\\u").append(c.code.toString(16).padStart(4, '0')) else append(c)
                }
            }
            append('"')
        }
        return locked { all() }.mapIndexed { index, cookie ->
            listOfNotNull(
                "domain" to text(cookie.domain),
                "hostOnly" to !cookie.domain.startsWith("."),
                "httpOnly" to cookie.HTTPOnly,
                "name" to text(cookie.name),
                "path" to text(cookie.path),
                "sameSite" to text("unspecified"),
                "secure" to cookie.secure,
                "session" to cookie.sessionOnly,
                cookie.expiresDate?.let { "expirationDate" to it.timeIntervalSince1970.toLong() },
                "storeId" to text("0"),
                "value" to text(cookie.value),
                "id" to index + 1,
            ).joinToString(", ", "{", "}") { (key, value) -> "${text(key)}: $value" }
        }.joinToString(",\n", "[", "]")
    }

    private fun all(): List<NSHTTPCookie> = storage.cookies.orEmpty().map { it as NSHTTPCookie }

    private fun key(cookie: NSHTTPCookie) = "${cookie.domain.lowercase()}|${cookie.path}|${cookie.name}"

    /**
     * Drops cookies that are not pinned to [ERP_HOST] (set before the pin existed, e.g. a
     * parent-domain `mastersofterp.in` cookie that would reach every tenant college) and
     * session cookies past their deadline from [storage]; true if any went. A session cookie
     * with no deadline on record (set outside this port) gets one from now, so it is bounded too.
     */
    private fun pruneExpired(): Boolean {
        val now = nowSeconds()
        var dropped = false
        all().filterNot(::isPinned).forEach { cookie ->
            storage.deleteCookie(cookie)
            deadlines.remove(key(cookie))
            dropped = true
        }
        // A pinned cookie already in storage as a domain cookie (leading dot) or with
        // an expiry past the cap is rewritten host-only / clamped, not just future ones.
        // Not a drop: the sealed session jar needs no rewrite for this (a restore
        // re-normalizes), and rewriting it here could overwrite a jar that has not
        // been opened yet.
        all().filter(::isPinned).forEach { cookie ->
            val clean = normalized(cookie)
            if (clean == null) {
                // Cannot be made host-only / clamped: dropped, not kept as
                // the domain cookie it is. A drop, so the sealed jar is
                // rewritten without it instead of restoring it each launch.
                storage.deleteCookie(cookie)
                deadlines.remove(key(cookie))
                dropped = true
            } else if (clean !== cookie) {
                storage.deleteCookie(cookie)
                storage.setCookie(clean)
                deadlines.remove(key(cookie))?.let { deadlines[key(clean)] = it }
            }
        }
        val live = mutableSetOf<String>()
        all().filter { it.sessionOnly }.forEach { cookie ->
            val deadline = deadlines.getOrPut(key(cookie)) { now + SESSION_TTL_SECONDS }
            if (now >= deadline) {
                storage.deleteCookie(cookie)
                deadlines.remove(key(cookie))
                // The web view's copy must not renew it on the next read-back.
                tombstone(key(cookie), cookie.value)
                dropped = true
            } else {
                live += key(cookie)
            }
        }
        deadlines.keys.retainAll(live)
        return dropped
    }

    /**
     * Writes the session cookies sealed. On failure the previous sealed jar is kept (it is still
     * sealed and deadline-bound), unless [deleteOnFailure] — the legacy migration, where what is
     * on disk is plaintext and must not stay. While the sealed jar could not be opened yet
     * ([restored] false) nothing is written at all, as on Android: the cookies in storage are
     * only those set since launch, so writing them would overwrite the unread jar and lose the
     * persisted session it holds. Only [restore]/[restoreLegacy] pass [fromRestore], having
     * just read (or, for legacy, being about to replace) what is on disk.
     */
    private fun save(deleteOnFailure: Boolean = false, fromRestore: Boolean = false) {
        if (!restored && !fromRestore) return
        val path = supportFile(FILE_NAME)
        val now = nowSeconds()
        val session = all().filter { it.sessionOnly && isPinned(it) }.mapNotNull { cookie ->
            val properties = cookie.properties ?: return@mapNotNull null
            val deadline = deadlines.getOrPut(key(cookie)) { now + SESSION_TTL_SECONDS }
            if (now >= deadline) null else mapOf<Any?, Any?>("deadline" to deadline.toString(), "properties" to properties)
        }
        if (session.isEmpty()) {
            // An empty jar leaves no file: restored, or a restore scrubbing what it
            // dropped (the guard above keeps an unopened jar out of here entirely).
            NSFileManager.defaultManager.removeItemAtPath(path, null)
            return
        }
        val plain = NSPropertyListSerialization.dataWithPropertyList(session, NSPropertyListBinaryFormat_v1_0, 0u, null)
        val sealed = plain?.let {
            runCatching { IosSecretPort.seal(SEAL_ALIAS, it.toByteArray()) }
                .onFailure { e -> Log.warn("cookies", "sealing failed: ${e::class.simpleName}") }
                .getOrNull()
        }
        if (sealed == null) {
            // No plaintext fallback: nothing unsealed is written (the in-memory cookies still
            // serve this process).
            if (deleteOnFailure) NSFileManager.defaultManager.removeItemAtPath(path, null)
            return Log.warn("cookies", "flush failed")
        }
        val data = (SEALED_HEADER.encodeToByteArray() + sealed).toNSData()
        if (!data.writeToFile(path, atomically = true)) return Log.warn("cookies", "flush failed")
        NSURL.fileURLWithPath(path).setResourceValue(true, NSURLIsExcludedFromBackupKey, null)
    }

    /** False only when the sealed jar could not be opened yet and the restore should be retried. */
    private fun restore(): Boolean {
        val path = supportFile(FILE_NAME)
        val fileSize = (NSFileManager.defaultManager.attributesOfItemAtPath(path, null)?.get(NSFileSize) as? NSNumber)?.longLongValue
        if (fileSize != null && fileSize > MAX_JAR_FILE_BYTES) {
            Log.warn("cookies", "jar file too large; dropping it")
            NSFileManager.defaultManager.removeItemAtPath(path, null)
            return true
        }
        val bytes = NSData.dataWithContentsOfFile(path)?.toByteArray()
        if (bytes == null) {
            // Missing is a fresh jar; present but unreadable (file protection
            // before first unlock) is not — treating it as missing marked the
            // restore done, and the next flush overwrote the unread sealed
            // jar with only the cookies set since launch.
            if (!NSFileManager.defaultManager.fileExistsAtPath(path)) return true
            Log.warn("cookies", "sealed jar not readable yet")
            return false
        }
        val now = nowSeconds()
        val header = SEALED_HEADER.encodeToByteArray()
        if (!bytes.startsWith(header)) return restoreLegacy(path, bytes, now)
        val plain = when (val opened = IosSecretPort.open(SEAL_ALIAS, bytes.copyOfRange(header.size, bytes.size))) {
            is SecretOpen.Opened -> opened.plain
            is SecretOpen.Unavailable -> {
                // The key can't be used now (e.g. before first unlock); the sealed jar is
                // kept and the restore retried, as with the sealed password.
                Log.warn("cookies", "sealed jar not opened yet: ${opened.reason}")
                return false
            }
            else -> {
                // Wrong/invalidated key or corruption: unusable, and keeping it would retain
                // session material indefinitely.
                Log.warn("cookies", "sealed jar could not be opened; dropping it")
                NSFileManager.defaultManager.removeItemAtPath(path, null)
                return true
            }
        }
        val saved = NSPropertyListSerialization.propertyListWithData(plain.toNSData(), 0u, null, null) as? List<*>
        if (saved == null) {
            Log.warn("cookies", "load failed")
            NSFileManager.defaultManager.removeItemAtPath(path, null)
            return true
        }
        var dropped = false
        // Cookies already in storage are newer than the file: while the jar could not
        // be opened (key unavailable) a fresh sign-in may have stored its session
        // here, and restoring the sealed copy over it would resurrect the stale
        // (possibly previous account's) value and its deadline, as Android's load
        // likewise lets in-memory cookies win over the file.
        val inStorage = all().map(::key).toSet()
        // The entry cap binds the file too: a jar holding more than the cap
        // (written before it, or tampered) must not restore past it.
        var held = all().count(::isPinned)
        saved.forEach { entry ->
            val fields = entry as? Map<*, *>
            val deadline = (fields?.get("deadline") as? String)?.toDoubleOrNull()
            @Suppress("UNCHECKED_CAST")
            val cookie = (fields?.get("properties") as? Map<Any?, *>)?.let(NSHTTPCookie::cookieWithProperties)?.let(::normalized)
            // isFinite: a NaN deadline compares false against every `now`,
            // so the cookie would never expire.
            if (cookie != null && cookie.sessionOnly && isPinned(cookie) &&
                deadline != null && deadline.isFinite() && now >= deadline
            ) {
                // Expired in the file: the web view's copy must not renew it.
                tombstone(key(cookie), cookie.value)
            }
            if (cookie == null || !cookie.sessionOnly || !isPinned(cookie) || deadline == null || !deadline.isFinite() || now >= deadline ||
                key(cookie) in inStorage || held >= MAX_ENTRIES
            ) {
                dropped = true
                return@forEach
            }
            storage.setCookie(cookie)
            held++
            // A deadline further out than the bound (clock moved, tampered file) is clamped to it.
            // The clamp must reach the file (dropped triggers the rewrite below):
            // left only in memory, every relaunch re-clamped from the file's
            // far deadline and pushed the bound out another TTL.
            if (deadline > now + SESSION_TTL_SECONDS) dropped = true
            deadlines[key(cookie)] = minOf(deadline, now + SESSION_TTL_SECONDS)
        }
        // Scrub what was dropped from the file too, not just from memory: save()
        // rewrites it from storage (the fresher cookies included) or removes it
        // when no session cookie remains.
        if (dropped) save(fromRestore = true)
        return true
    }

    /** A pre-sealing plaintext file: bounded from when it was written, then re-sealed at once. */
    private fun restoreLegacy(path: String, bytes: ByteArray, now: Double): Boolean {
        val writtenAt = (NSFileManager.defaultManager.attributesOfItemAtPath(path, null)?.get(NSFileModificationDate) as? NSDate)
            ?.timeIntervalSince1970?.let { minOf(it, now) } ?: now
        val deadline = writtenAt + SESSION_TTL_SECONDS
        val saved = NSPropertyListSerialization.propertyListWithData(bytes.toNSData(), 0u, null, null) as? List<*>
        val cookies = saved?.mapNotNull { properties ->
            @Suppress("UNCHECKED_CAST")
            (properties as? Map<Any?, *>)?.let(NSHTTPCookie::cookieWithProperties)
        }?.mapNotNull(::normalized)?.filter { it.sessionOnly && isPinned(it) }.orEmpty()
        if (saved == null || now >= deadline) {
            // Unreadable or already past its bound: dropped, not retained. An
            // expired cookie is tombstoned so the web view's copy cannot
            // renew it on the next read-back.
            if (now >= deadline) cookies.forEach { tombstone(key(it), it.value) }
            Log.warn("cookies", "legacy jar dropped")
            NSFileManager.defaultManager.removeItemAtPath(path, null)
            return true
        }
        if (cookies.isEmpty()) {
            NSFileManager.defaultManager.removeItemAtPath(path, null)
            return true
        }
        // As in restore(): a cookie already in storage is newer than the file
        // and wins over it, value and deadline alike.
        val inStorage = all().map(::key).toSet()
        val room = (MAX_ENTRIES - all().count(::isPinned)).coerceAtLeast(0)
        cookies.filter { key(it) !in inStorage }.take(room).forEach { cookie ->
            storage.setCookie(cookie)
            deadlines[key(cookie)] = deadline
        }
        // Replace the plaintext file with the sealed format now, not at the next flush;
        // if sealing fails the plaintext file is deleted rather than left on disk.
        save(deleteOnFailure = true, fromRestore = true)
        return true
    }

    private fun ByteArray.startsWith(prefix: ByteArray): Boolean =
        size >= prefix.size && prefix.indices.all { this[it] == prefix[it] }

    /** Main thread only: web view changes one after another, as WebKit doesn't keep a clear and a set in order. */
    private val webWork = ArrayDeque<(done: () -> Unit) -> Unit>()

    private fun web(work: (done: () -> Unit) -> Unit) = dispatch_async(dispatch_get_main_queue()) {
        webWork.addLast(work)
        if (webWork.size == 1) runWebWork()
    }

    private fun runWebWork() {
        val work = webWork.firstOrNull() ?: return
        // Exactly once, and a throw must not wedge the queue: every later
        // clear/mirror/sync would silently never run, leaving the previous
        // account's cookies in the web view's store.
        var finished = false
        fun done() {
            if (finished) return
            finished = true
            webWork.removeFirst()
            runWebWork()
        }
        try {
            work(::done)
        } catch (e: Throwable) {
            Log.warn("cookies", "web view cookie work failed: ${e::class.simpleName}")
            done()
        }
    }

    /**
     * Empties the web view's cookies; with [siteData] (sign-out/account switch,
     * from [clear]) its storage and caches too. [syncToWebView]'s pre-seed clear
     * stays cookies-only, so the site's storage survives within one account.
     */
    private fun clearWebStore(done: () -> Unit, siteData: Boolean = false) =
        webStore.removeDataOfTypes(
            if (siteData) {
                setOf(
                    WKWebsiteDataTypeCookies,
                    WKWebsiteDataTypeLocalStorage,
                    WKWebsiteDataTypeSessionStorage,
                    WKWebsiteDataTypeIndexedDB,
                    WKWebsiteDataTypeDiskCache,
                    WKWebsiteDataTypeMemoryCache,
                )
            } else {
                setOf(WKWebsiteDataTypeCookies)
            },
            NSDate.distantPast,
            done,
        )

    private fun setInWebStore(cookies: List<NSHTTPCookie>, done: () -> Unit) {
        val clean = cookies.mapNotNull(::normalized)
        var left = clean.size
        if (left == 0) done()
        clean.forEach { cookie -> webStore.httpCookieStore.setCookie(cookie) { if (--left == 0) done() } }
    }
}

/** A file of the iOS ports, in Application Support. */
internal fun supportFile(name: String): String {
    val directory = NSSearchPathForDirectoriesInDomains(NSApplicationSupportDirectory, NSUserDomainMask, true).first() as String
    NSFileManager.defaultManager.createDirectoryAtPath(directory, withIntermediateDirectories = true, attributes = null, error = null)
    return "$directory/$name"
}
