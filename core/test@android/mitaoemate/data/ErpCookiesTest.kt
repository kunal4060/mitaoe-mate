package mitaoemate.data

import java.io.File
import java.nio.file.Files
import java.util.Base64
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class ErpCookiesTest {
    @Test
    fun storesMatchesAndPersistsCookiesAcrossReload() {
        val dir = Files.createTempDirectory("erp-cookies-test").toFile()
        try {
            var now = 1_000_000L
            val jar = ErpCookies.Jar(nowMs = { now }, sealer = FakeSealer())
            jar.init(dir)

            jar.setCookies(
                "https://mitaoe.mastersofterp.in/erp/login",
                listOf(
                    "JSESSIONID=abc123; Path=/erp; HttpOnly; Secure",
                    "SERVERID=node1; Path=/; Domain=.mitaoe.mastersofterp.in; Max-Age=60",
                ),
            )
            assertEquals("JSESSIONID=abc123; SERVERID=node1", jar.cookie("https://mitaoe.mastersofterp.in/erp/content"))
            // Secure cookie is excluded over plain HTTP; path-scoped JSESSIONID is excluded at root and /erp2.
            assertEquals("SERVERID=node1", jar.cookie("http://mitaoe.mastersofterp.in/erp/content"))
            assertEquals("SERVERID=node1", jar.cookie("https://mitaoe.mastersofterp.in/other"))
            assertEquals("SERVERID=node1", jar.cookie("https://mitaoe.mastersofterp.in/erp2/content"))
            assertNull(jar.cookie("https://example.com/erp/content"))

            // WebView sync formats Set-Cookie headers with attributes intact.
            val headers = jar.snapshot().map { it.toSetCookieHeader() }
            assertEquals(2, headers.size)
            assertEquals("JSESSIONID=abc123; Path=/erp; Secure; HttpOnly", headers.first { it.startsWith("JSESSIONID=") })

            jar.flush()

            // At rest the jar is sealed: a version header and ciphertext, with
            // neither the cookie value nor its plain Base64 anywhere in the file.
            val onDisk = File(dir, "erp_cookies.v1").readText()
            assertTrue(onDisk.startsWith("v2\n"))
            assertFalse(onDisk.contains("abc123"))
            assertFalse(onDisk.contains(Base64.getEncoder().encodeToString("abc123".toByteArray())))

            // Fresh Jar instance reloads persisted cookies from disk.
            val reloaded = ErpCookies.Jar(nowMs = { now }, sealer = FakeSealer())
            reloaded.init(dir)
            assertEquals("JSESSIONID=abc123; SERVERID=node1", reloaded.cookie("https://mitaoe.mastersofterp.in/erp/content"))

            // Expired Max-Age cookie drops while session cookie remains.
            now += 61_000L
            assertEquals("JSESSIONID=abc123", reloaded.cookie("https://mitaoe.mastersofterp.in/erp/content"))

            // Max-Age=0 deletes an existing cookie.
            reloaded.setCookies("https://mitaoe.mastersofterp.in/erp/logout", listOf("JSESSIONID=; Path=/erp; Max-Age=0"))
            assertNull(reloaded.cookie("https://mitaoe.mastersofterp.in/erp/content"))

            // Merge from WebView header updates and persists.
            reloaded.mergeCookieHeader("https://mitaoe.mastersofterp.in/erp/content", "JSESSIONID=web999; THEME=dark")
            assertEquals("JSESSIONID=web999; THEME=dark", reloaded.cookie("https://mitaoe.mastersofterp.in/erp/content"))

            reloaded.clear()
            assertNull(reloaded.cookie("https://mitaoe.mastersofterp.in/erp/content"))
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test
    fun parentDomainCookiesAreStoredHostOnlyAndOtherDomainsRejected() {
        val jar = ErpCookies.Jar(nowMs = { 1_000_000L }, sealer = FakeSealer())
        val erp = "https://mitaoe.mastersofterp.in/"

        // The ERP is one tenant of a shared platform: a Domain attribute naming
        // a sibling tenant college, a subdomain, a grandparent/public suffix, a
        // lookalike, or any other host is refused, in any case/dot form, and
        // nothing is accepted for mirroring to WebView either. (The immediate
        // parent is the one exception, accepted host-only below, as in the
        // Rust jar: ASP.NET-style post-login scoping must not lose the session.)
        val rejected = jar.setCookies(
            erp,
            listOf(
                "d=1; Path=/; Domain=other.mastersofterp.in",
                "e=1; Path=/; Domain=.other.mastersofterp.in",
                "f=1; Path=/; Domain=sub.mitaoe.mastersofterp.in",
                "g=1; Path=/; Domain=in",
                "h=1; Path=/; Domain=example.com",
                "i=1; Path=/; Domain=notmastersofterp.in",
                "j=1; Path=/; Domain=mastersofterp.in.evil.example",
            ),
        )
        assertTrue(rejected.isEmpty())
        assertEquals(0, jar.snapshot().size)
        assertNull(jar.cookie(erp))
        assertNull(jar.cookie("https://other.mastersofterp.in/"))
        assertNull(jar.cookie("https://mastersofterp.in/"))

        // Only ERP itself may set cookies: a sibling tenant (or any other host)
        // cannot plant one, host-only or claiming ERP's or the parent domain.
        assertTrue(jar.setCookies("https://other.mastersofterp.in/", listOf("k=1; Path=/")).isEmpty())
        assertTrue(
            jar.setCookies(
                "https://other.mastersofterp.in/",
                listOf("l=1; Path=/; Domain=mitaoe.mastersofterp.in"),
            ).isEmpty(),
        )
        assertTrue(
            jar.setCookies(
                "https://other.mastersofterp.in/",
                listOf("m=1; Path=/; Domain=mastersofterp.in"),
            ).isEmpty(),
        )
        assertTrue(jar.setCookies("https://example.com/", listOf("n=1; Path=/")).isEmpty())
        assertEquals(0, jar.snapshot().size)

        // Host-only cookies for ERP, Domain naming ERP's exact host, and Domain
        // naming its immediate parent (plain, legacy leading dot, any case) are
        // all accepted — stored host-only, so served to ERP alone, never to a
        // sibling tenant, the parent, or a subdomain, even when the server
        // scoped them to the parent. The accepted headers handed to WebView
        // (and the seed headers from the snapshot) carry no Domain at all, so
        // Chromium cannot honour the parent scope either.
        val accepted = jar.setCookies(
            erp,
            listOf(
                "host=1; Path=/; Secure; HttpOnly",
                "exact=1; Path=/; Domain=.MITAOE.MASTERSOFTERP.IN.",
                "parent=1; Path=/; Domain=mastersofterp.in",
                "dotparent=1; Path=/; Domain=.mastersofterp.in",
                "caseparent=1; Path=/; Domain=.MASTERSOFTERP.IN.",
            ),
        )
        assertEquals(5, accepted.size)
        assertTrue(accepted.none { it.contains("Domain=", ignoreCase = true) })
        assertEquals("host=1; exact=1; parent=1; dotparent=1; caseparent=1", jar.cookie(erp))
        assertTrue(jar.snapshot().all { it.domain == "mitaoe.mastersofterp.in" && it.hostOnly })
        assertTrue(
            jar.snapshot().map { it.toSetCookieHeader() }
                .none { it.contains("Domain=", ignoreCase = true) },
        )
        assertNull(jar.cookie("https://other.mastersofterp.in/"))
        assertNull(jar.cookie("https://mastersofterp.in/"))
        assertNull(jar.cookie("https://sub.mitaoe.mastersofterp.in/"))

        // A WebView read-back from a sibling tenant never enters the jar.
        assertFalse(jar.mergeCookieHeader("https://other.mastersofterp.in/", "host=evil; planted=1"))
        assertEquals("host=1; exact=1; parent=1; dotparent=1; caseparent=1", jar.cookie(erp))
    }

    @Test
    fun parentScopedCookiePersistsHostOnlyAndParentScopedDeletionDeletes() {
        val dir = Files.createTempDirectory("erp-cookies-test").toFile()
        try {
            val erp = "https://mitaoe.mastersofterp.in/"
            val jar = ErpCookies.Jar(nowMs = { 1_000_000L }, sealer = FakeSealer())
            jar.init(dir)
            jar.setCookies(erp, listOf("sid=abc; Path=/; Domain=.mastersofterp.in; Secure; HttpOnly"))
            jar.flush()

            // Persisted already narrowed to ERP host-only, so a reload serves it
            // to ERP alone — never widened back to the parent or a sibling.
            val reloaded = ErpCookies.Jar(nowMs = { 1_000_000L }, sealer = FakeSealer())
            reloaded.init(dir)
            assertEquals("sid=abc", reloaded.cookie(erp))
            assertNull(reloaded.cookie("https://other.mastersofterp.in/"))
            assertNull(reloaded.cookie("https://mastersofterp.in/"))
            assertTrue(
                reloaded.snapshot().single()
                    .let { it.domain == "mitaoe.mastersofterp.in" && it.hostOnly },
            )

            // A parent-scoped deletion still deletes the host-only cookie
            // (logout must work), and the accepted deletion header mirrored to
            // WebView carries no Domain attribute.
            val deleted = reloaded.setCookies(
                erp,
                listOf("sid=; Path=/; Domain=mastersofterp.in; Max-Age=0"),
            )
            assertEquals(1, deleted.size)
            assertTrue(deleted.none { it.contains("Domain=", ignoreCase = true) })
            assertNull(reloaded.cookie(erp))
            assertEquals(0, reloaded.snapshot().size)
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test
    fun nonDefaultPortUserinfoAndNonWebSchemeGetNoCookies() {
        val jar = ErpCookies.Jar(nowMs = { 1_000_000L }, sealer = FakeSealer())
        jar.setCookies("https://mitaoe.mastersofterp.in/", listOf("JSESSIONID=real; Path=/"))

        // Cookies are not port-bound, so host alone must not be the gate (as on
        // iOS and in Docs): another service on this host, a userinfo-disguised
        // authority, or a non-web scheme is neither served the session nor
        // allowed to plant, overwrite, delete or merge one.
        for (url in listOf(
            "https://mitaoe.mastersofterp.in:8443/",
            "http://mitaoe.mastersofterp.in:8080/",
            "https://user@mitaoe.mastersofterp.in/",
            "https://user:pass@mitaoe.mastersofterp.in/",
            "ftp://mitaoe.mastersofterp.in/",
        )) {
            assertNull(jar.cookie(url), url)
            assertTrue(jar.setCookies(url, listOf("JSESSIONID=evil; Path=/", "planted=1; Path=/")).isEmpty(), url)
            assertTrue(jar.setCookies(url, listOf("JSESSIONID=; Path=/; Max-Age=0")).isEmpty(), url)
            assertFalse(jar.mergeCookieHeader(url, "JSESSIONID=evil"), url)
        }
        assertEquals("JSESSIONID=real", jar.cookie("https://mitaoe.mastersofterp.in/"))
        assertEquals(1, jar.snapshot().size)

        // The schemes' own default ports are ERP itself and still work.
        assertEquals("JSESSIONID=real", jar.cookie("https://mitaoe.mastersofterp.in:443/"))
        assertEquals("JSESSIONID=real", jar.cookie("http://mitaoe.mastersofterp.in:80/"))
    }

    @Test
    fun rejectsLookalikeDomainClaims() {
        val jar = ErpCookies.Jar(nowMs = { 1_000_000L }, sealer = FakeSealer())

        // A legitimate cookie for ERP's exact host.
        jar.setCookies("https://mitaoe.mastersofterp.in/", listOf("ok=1; Path=/; Domain=mitaoe.mastersofterp.in"))
        assertEquals("ok=1", jar.cookie("https://mitaoe.mastersofterp.in/"))

        // Lookalike and neighbouring hosts neither receive it (exact-host
        // pinning, not substring/suffix matching) ...
        assertNull(jar.cookie("https://sub.mitaoe.mastersofterp.in/"))
        assertNull(jar.cookie("https://other.mastersofterp.in/"))
        assertNull(jar.cookie("https://evilmitaoe.mastersofterp.in/"))
        assertNull(jar.cookie("https://mitaoe.mastersofterp.in.evil.com/"))
        assertNull(jar.cookie("https://notmitaoe.mastersofterp.in/"))

        // ... nor set/overwrite a cookie for the real host, in any case
        // or with a leading dot.
        jar.setCookies("https://evilmitaoe.mastersofterp.in/", listOf("bad1=1; Path=/; Domain=mitaoe.mastersofterp.in"))
        jar.setCookies("https://mitaoe.mastersofterp.in.evil.com/", listOf("bad2=1; Path=/; Domain=mitaoe.mastersofterp.in"))
        jar.setCookies("https://other.mastersofterp.in/", listOf("ok=evil; Path=/; Domain=.MITAOE.MASTERSOFTERP.IN"))
        jar.setCookies("https://notexample.co.in/", listOf("bad3=1; Path=/; Domain=example.co.in"))
        jar.setCookies("https://example.co.in.evil.com/", listOf("bad4=1; Path=/; Domain=example.co.in"))
        assertEquals("ok=1", jar.cookie("https://mitaoe.mastersofterp.in/"))
        assertNull(jar.cookie("https://www.example.co.in/"))
        assertEquals(1, jar.snapshot().size)
    }

    @Test
    fun webViewMirrorAbsorbsOnlyProvenHostOnlyCookies() {
        // CookieManager.getCookie reports no domain provenance, so syncFromWebView
        // probes the parent platform domain at the same path: pairs returned there
        // are exactly the Domain=mastersofterp.in ones in the ERP header (a sibling
        // tenant can plant those; a host-only ERP cookie is never sent to the
        // parent). Only the remainder may enter the jar. CookieManager itself
        // needs a device, so the mirror's filter is tested pure, with the jar
        // merge it feeds.
        val jar = ErpCookies.Jar(nowMs = { 1_000_000L }, sealer = FakeSealer())
        val erp = "https://mitaoe.mastersofterp.in/erp/content"
        jar.setCookies(erp, listOf("JSESSIONID=real; Path=/erp; Secure; HttpOnly"))

        // A planted parent-domain shadow of the live session cookie, plus a
        // planted new name: neither is absorbed, in either header order, and the
        // planted name does not gain a 7-day host-only life in the jar.
        for (header in listOf(
            "JSESSIONID=real; JSESSIONID=fixated; planted=1",
            "planted=1; JSESSIONID=fixated; JSESSIONID=real",
        )) {
            val filtered = ErpCookies.hostOnlyCookieHeader(header, "JSESSIONID=fixated; planted=1")
            assertEquals("JSESSIONID=real", filtered)
            assertFalse(jar.mergeCookieHeader(erp, filtered))
            assertEquals("JSESSIONID=real", jar.cookie(erp))
            assertEquals(1, jar.snapshot().size)
        }

        // The host-only session cookie gone from WebView, only the planted
        // parent-domain one left under its known name: still not absorbed, so
        // known-name merging alone would have fixated the session here.
        assertEquals("", ErpCookies.hostOnlyCookieHeader("JSESSIONID=fixated", "JSESSIONID=fixated"))
        assertFalse(jar.mergeCookieHeader(erp, ErpCookies.hostOnlyCookieHeader("JSESSIONID=fixated", "JSESSIONID=fixated")))
        assertEquals("JSESSIONID=real", jar.cookie(erp))

        // A legitimately rotated session cookie and a newly set host-only ERP
        // cookie are proven ERP's own (absent from the parent probe) and land.
        val rotated = ErpCookies.hostOnlyCookieHeader("JSESSIONID=rotated; THEME=dark", "")
        assertEquals("JSESSIONID=rotated; THEME=dark", rotated)
        assertTrue(jar.mergeCookieHeader(erp, rotated))
        assertEquals("JSESSIONID=rotated; THEME=dark", jar.cookie(erp))

        // The same name and value held in both scopes keeps one host-only pair;
        // a name left with two different host-only values (e.g. two paths) is
        // ambiguous and dropped rather than guessed.
        assertEquals("a=1", ErpCookies.hostOnlyCookieHeader("a=1; a=1", "a=1"))
        assertEquals("b=2", ErpCookies.hostOnlyCookieHeader("a=1; a=2; b=2", ""))

        // No ERP header absorbs nothing, and a failed parent probe (null)
        // proves no provenance, so it absorbs nothing either.
        assertEquals("", ErpCookies.hostOnlyCookieHeader(null, ""))
        assertEquals("", ErpCookies.hostOnlyCookieHeader("JSESSIONID=rotated", null))
    }

    @Test
    fun dropsPersistedCrossTenantCookiesOnLoad() {
        val dir = Files.createTempDirectory("erp-cookies-test").toFile()
        try {
            // A jar file as written before the host pin existed: a parent-domain
            // cookie for the whole platform (still dropped on load — its setter
            // is unknown, unlike a parent Domain on an ERP response, which is
            // accepted host-only), a sibling tenant's cookie, a host-only
            // cookie for another host, and one legitimate ERP cookie (a domain
            // cookie, narrowed to host-only on load).
            fun line(domain: String, name: String, hostOnly: String): String {
                val enc = Base64.getEncoder()
                fun b64(s: String) = enc.encodeToString(s.toByteArray(Charsets.UTF_8))
                return listOf(b64(domain), b64("/"), b64(name), b64("1"), hostOnly, "0", "0", "-1")
                    .joinToString("\t")
            }
            File(dir, "erp_cookies.v1").writeText(
                line("mastersofterp.in", "super", "0") + "\n" +
                    line("other.mastersofterp.in", "sibling", "0") + "\n" +
                    line("example.com", "elsewhere", "1") + "\n" +
                    line("mitaoe.mastersofterp.in", "erp", "0") + "\n",
            )

            val jar = ErpCookies.Jar(nowMs = { 1_000_000L }, sealer = FakeSealer())
            jar.init(dir)
            assertEquals("erp=1", jar.cookie("https://mitaoe.mastersofterp.in/"))
            assertNull(jar.cookie("https://other.mastersofterp.in/"))
            assertNull(jar.cookie("https://sub.mitaoe.mastersofterp.in/"))
            assertEquals(1, jar.snapshot().size)
            assertTrue(jar.snapshot().single().hostOnly)

            // The legacy plaintext file was migrated to the sealed format on
            // load, and a fresh jar still reads the surviving cookie from it.
            assertTrue(File(dir, "erp_cookies.v1").readText().startsWith("v2\n"))
            val reloaded = ErpCookies.Jar(nowMs = { 1_000_000L }, sealer = FakeSealer())
            reloaded.init(dir)
            assertEquals("erp=1", reloaded.cookie("https://mitaoe.mastersofterp.in/"))
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test
    fun insecureOriginCannotOverwriteDeleteOrShadowSecureCookies() {
        val jar = ErpCookies.Jar(nowMs = { 1_000_000L }, sealer = FakeSealer())
        jar.setCookies(
            "https://mitaoe.mastersofterp.in/erp/login",
            listOf(
                "JSESSIONID=real; Path=/erp; Secure; HttpOnly",
                "erp=real2; Path=/; Domain=mitaoe.mastersofterp.in; Secure",
            ),
        )

        // Plain HTTP tries, in order: same-key overwrite, same-key overwrite
        // claiming Secure, same-key delete, a longer-path host-only shadow of
        // the domain cookie, its delete, and planting a fresh Secure cookie.
        jar.setCookies(
            "http://mitaoe.mastersofterp.in/erp/login",
            listOf(
                "JSESSIONID=evil; Path=/erp",
                "JSESSIONID=evil2; Path=/erp; Secure",
                "JSESSIONID=; Path=/erp; Max-Age=0",
                "erp=evil; Path=/erp",
                "erp=; Path=/; Domain=mitaoe.mastersofterp.in; Max-Age=0",
                "planted=evil; Path=/; Secure",
            ),
        )
        // An HTTP WebView read-back likewise cannot rewrite the Secure values.
        assertFalse(jar.mergeCookieHeader("http://mitaoe.mastersofterp.in/erp/content", "JSESSIONID=evil3; erp=evil3"))

        // Unrelated insecure cookies, and a same-name one whose path never
        // overlaps the Secure cookie's, are still accepted.
        jar.setCookies("http://mitaoe.mastersofterp.in/", listOf("theme=dark; Path=/", "JSESSIONID=other; Path=/other"))

        assertEquals(
            "JSESSIONID=real; erp=real2; theme=dark",
            jar.cookie("https://mitaoe.mastersofterp.in/erp/content"),
        )
        assertEquals("erp=real2; theme=dark", jar.cookie("https://mitaoe.mastersofterp.in/"))
        assertEquals(4, jar.snapshot().size)
        assertEquals(2, jar.snapshot().count { it.secure })

        // HTTPS itself may still rotate the Secure cookie.
        jar.setCookies("https://mitaoe.mastersofterp.in/erp/login", listOf("JSESSIONID=rotated; Path=/erp; Secure; HttpOnly"))
        assertEquals(
            "JSESSIONID=rotated; erp=real2; theme=dark",
            jar.cookie("https://mitaoe.mastersofterp.in/erp/content"),
        )
    }

    @Test
    fun clearRefusesStaleWebViewMergeAndDecidesWebViewClear() {
        val jar = ErpCookies.Jar(nowMs = { 1_000_000L }, sealer = FakeSealer())
        jar.setCookies("https://mitaoe.mastersofterp.in/erp/login", listOf("JSESSIONID=abc123; Path=/erp; Secure"))

        // A WebView read started before sign-out/account-switch clear must not
        // resurrect the previous account's cookies into the jar.
        val beforeClear = jar.generation()
        jar.clear()
        assertFalse(jar.mergeCookieHeader("https://mitaoe.mastersofterp.in/erp/content", "JSESSIONID=abc123", beforeClear))
        assertNull(jar.cookie("https://mitaoe.mastersofterp.in/erp/content"))

        // A read in the new generation still merges.
        assertTrue(jar.mergeCookieHeader("https://mitaoe.mastersofterp.in/erp/content", "JSESSIONID=fresh", jar.generation()))
        assertEquals("JSESSIONID=fresh", jar.cookie("https://mitaoe.mastersofterp.in/erp/content"))

        // Likewise a store begun before the clear (its WebView mirror is gated on
        // the same generation) is refused; a store in the new generation applies.
        jar.clear()
        assertTrue(
            jar.setCookies(
                "https://mitaoe.mastersofterp.in/erp/login",
                listOf("JSESSIONID=abc123; Path=/erp; Secure"),
                beforeClear,
            ).isEmpty(),
        )
        assertNull(jar.cookie("https://mitaoe.mastersofterp.in/erp/content"))
        assertTrue(
            jar.setCookies(
                "https://mitaoe.mastersofterp.in/erp/login",
                listOf("JSESSIONID=fresh; Path=/erp; Secure"),
                jar.generation(),
            ).isNotEmpty(),
        )
        assertEquals("JSESSIONID=fresh", jar.cookie("https://mitaoe.mastersofterp.in/erp/content"))

        // Chromium's store is emptied if WebView is attached, was seeded in an
        // earlier process (marker), or the jar held a session; not otherwise,
        // so Chromium stays unloaded when WebView was never opened.
        assertFalse(ErpCookies.shouldClearWebView(attached = false, markerExists = false, jarHadCookies = false))
        assertTrue(ErpCookies.shouldClearWebView(attached = true, markerExists = false, jarHadCookies = false))
        assertTrue(ErpCookies.shouldClearWebView(attached = false, markerExists = true, jarHadCookies = false))
        assertTrue(ErpCookies.shouldClearWebView(attached = false, markerExists = false, jarHadCookies = true))
    }

    @Test
    fun staleWebViewMergeDoesNotOverwriteOrResurrectAFresherStore() {
        val jar = ErpCookies.Jar(nowMs = { 1_000_000L }, sealer = FakeSealer())
        val login = "https://mitaoe.mastersofterp.in/erp/login"
        val content = "https://mitaoe.mastersofterp.in/erp/content"
        jar.setCookies(login, listOf("JSESSIONID=old; Path=/erp; Secure"))

        // A WebView read snapshots the old value; an HTTP response then
        // rotates the session (its mirror still queued behind the read).
        // Merging the snapshot must not roll the jar back to the old value.
        val readAt = jar.storeVersion()
        jar.setCookies(login, listOf("JSESSIONID=rotated; Path=/erp; Secure"))
        assertFalse(jar.mergeCookieHeader(content, "JSESSIONID=old", jar.generation(), readAt))
        assertEquals("JSESSIONID=rotated", jar.cookie(content))

        // Likewise a deletion landing mid-read must not be resurrected by it.
        val readBeforeDelete = jar.storeVersion()
        jar.setCookies(login, listOf("JSESSIONID=; Path=/erp; Secure; Max-Age=0"))
        assertFalse(jar.mergeCookieHeader(content, "JSESSIONID=rotated", jar.generation(), readBeforeDelete))
        assertNull(jar.cookie(content))

        // A read taken after the store still merges.
        assertTrue(jar.mergeCookieHeader(content, "JSESSIONID=fresh", jar.generation(), jar.storeVersion()))
        assertEquals("JSESSIONID=fresh", jar.cookie(content))
    }

    @Test
    fun hugeMaxAgeIsCappedInsteadOfWrappingToNeverExpiring() {
        var now = 1_000_000L
        val jar = ErpCookies.Jar(nowMs = { now }, sealer = FakeSealer())
        val capMs = 400L * 24 * 60 * 60 * 1000L
        jar.setCookies(
            "https://mitaoe.mastersofterp.in/erp/login",
            listOf(
                // Within Long range: now + maxAge * 1000 used to wrap negative.
                "a=1; Path=/; Max-Age=9223372036854775807",
                // Past Long range: HttpCookie.parse used to throw, dropping it.
                "b=2; Path=/; Max-Age=99999999999999999999999999",
                "c=3; Path=/; Max-Age=60",
            ),
        )
        assertEquals("a=1; b=2; c=3", jar.cookie("https://mitaoe.mastersofterp.in/"))
        val expiries = jar.snapshot().associate { it.name to it.expiresAtMs }
        assertEquals(now + capMs, expiries["a"])
        assertEquals(now + capMs, expiries["b"])
        assertEquals(now + 60_000L, expiries["c"])

        // A huge negative Max-Age expires the cookie instead of wrapping.
        jar.setCookies("https://mitaoe.mastersofterp.in/", listOf("a=; Path=/; Max-Age=-99999999999999999999999999"))
        assertEquals("b=2; c=3", jar.cookie("https://mitaoe.mastersofterp.in/"))

        // And the capped cookie really does expire at the cap.
        now += capMs
        assertNull(jar.cookie("https://mitaoe.mastersofterp.in/"))
    }

    @Test
    fun dropsPersistedWrappedExpiryAndClampsFarFutureOnLoad() {
        val dir = Files.createTempDirectory("erp-cookies-test").toFile()
        try {
            fun line(name: String, expiresAtMs: String): String {
                val enc = Base64.getEncoder()
                fun b64(s: String) = enc.encodeToString(s.toByteArray(Charsets.UTF_8))
                return listOf(b64("mitaoe.mastersofterp.in"), b64("/"), b64(name), b64("1"), "1", "0", "0", expiresAtMs)
                    .joinToString("\t")
            }
            File(dir, "erp_cookies.v1").writeText(
                // As a huge Max-Age wrapped before the cap: negative, never expiring.
                line("wrapped", "-9223372036854775808") + "\n" +
                    line("far", "9223372036854775807") + "\n" +
                    line("session", "-1") + "\n",
            )

            val now = 1_000_000L
            val jar = ErpCookies.Jar(nowMs = { now }, sealer = FakeSealer())
            jar.init(dir)
            assertEquals("far=1; session=1", jar.cookie("https://mitaoe.mastersofterp.in/"))
            val expiries = jar.snapshot().associate { it.name to it.expiresAtMs }
            assertEquals(now + 400L * 24 * 60 * 60 * 1000L, expiries["far"])
            // A persisted session cookie is bounded to 7 days from the file's
            // write time (here clamped to the jar's clock), not kept forever.
            assertEquals(now + 7L * 24 * 60 * 60 * 1000L, expiries["session"])
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test
    fun sessionCookiesExpireAfterSevenDays() {
        val dir = Files.createTempDirectory("erp-cookies-test").toFile()
        try {
            var now = 1_000_000L
            val dayMs = 24L * 60 * 60 * 1000
            val jar = ErpCookies.Jar(nowMs = { now }, sealer = FakeSealer())
            jar.init(dir)
            // Session cookie from the server, plus one absorbed from WebView.
            jar.setCookies("https://mitaoe.mastersofterp.in/erp/login", listOf("JSESSIONID=abc123; Path=/erp; Secure; HttpOnly"))
            jar.mergeCookieHeader("https://mitaoe.mastersofterp.in/erp/content", "THEME=dark")
            jar.flush()

            // A merge read-back does not extend a live cookie's life.
            now += 6 * dayMs
            jar.mergeCookieHeader("https://mitaoe.mastersofterp.in/erp/content", "JSESSIONID=abc123")
            assertEquals("JSESSIONID=abc123; THEME=dark", jar.cookie("https://mitaoe.mastersofterp.in/erp/content"))

            // Still there just before the bound, gone at it — also after reload.
            now += dayMs - 1
            val reloaded = ErpCookies.Jar(nowMs = { now }, sealer = FakeSealer())
            reloaded.init(dir)
            assertEquals("JSESSIONID=abc123; THEME=dark", reloaded.cookie("https://mitaoe.mastersofterp.in/erp/content"))
            now += 1
            assertNull(reloaded.cookie("https://mitaoe.mastersofterp.in/erp/content"))
            assertEquals(0, reloaded.snapshot().size)
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test
    fun legacyPlaintextJarIsBoundedMigratedOrDropped() {
        val dir = Files.createTempDirectory("erp-cookies-test").toFile()
        try {
            val dayMs = 24L * 60 * 60 * 1000
            val now = 1_000_000_000_000L
            fun legacyLine(): String {
                val enc = Base64.getEncoder()
                fun b64(s: String) = enc.encodeToString(s.toByteArray(Charsets.UTF_8))
                return listOf(b64("mitaoe.mastersofterp.in"), b64("/"), b64("JSESSIONID"), b64("abc123"), "1", "1", "1", "-1")
                    .joinToString("\t") + "\n"
            }
            val file = File(dir, "erp_cookies.v1")

            // Written 8 days ago: past the 7-day session bound, so the cookie is
            // not revived and the plaintext file is gone.
            file.writeText(legacyLine())
            assertTrue(file.setLastModified(now - 8 * dayMs))
            val stale = ErpCookies.Jar(nowMs = { now }, sealer = FakeSealer())
            stale.init(dir)
            assertNull(stale.cookie("https://mitaoe.mastersofterp.in/"))
            assertFalse(file.exists())

            // Fresh legacy file but sealing unavailable: the cookie serves this
            // process, yet the plaintext is deleted rather than left on disk.
            file.writeText(legacyLine())
            assertTrue(file.setLastModified(now))
            val unsealable = ErpCookies.Jar(nowMs = { now }, sealer = FailingSealer())
            unsealable.init(dir)
            assertEquals("JSESSIONID=abc123", unsealable.cookie("https://mitaoe.mastersofterp.in/"))
            assertFalse(file.exists())

            // And a flush that cannot seal writes nothing at all.
            unsealable.flush()
            assertFalse(file.exists())
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test
    fun unavailableKeystoreKeepsSealedJarAndRetries() {
        val dir = Files.createTempDirectory("erp-cookies-test").toFile()
        try {
            val sealer = FlakySealer()
            val jar = ErpCookies.Jar(nowMs = { 1_000_000L }, sealer = sealer)
            jar.init(dir)
            jar.setCookies("https://mitaoe.mastersofterp.in/erp/login", listOf("JSESSIONID=abc123; Path=/erp; Secure"))
            jar.flush()
            val sealedOnDisk = File(dir, "erp_cookies.v1").readText()

            // Keystore cannot answer: the sealed jar is kept (not deleted as if
            // corrupt), a flush does not overwrite it, and the next call after
            // recovery loads the session.
            sealer.available = false
            val deferred = ErpCookies.Jar(nowMs = { 1_000_000L }, sealer = sealer)
            deferred.init(dir)
            assertNull(deferred.cookie("https://mitaoe.mastersofterp.in/erp/content"))
            deferred.flush()
            assertEquals(sealedOnDisk, File(dir, "erp_cookies.v1").readText())

            // A WebView read-back while the load is still deferred lands at "/"
            // without seeing the file's Path=/erp entry. Recovery must not add
            // that stale entry beside it: longer paths sort first, so abc123
            // would be sent ahead of the rotated value. The merged cookie also
            // stays HttpOnly — the read-back carries no attributes, and it may
            // be the server's HttpOnly session cookie set inside WebView.
            assertTrue(deferred.mergeCookieHeader("https://mitaoe.mastersofterp.in/erp/content", "JSESSIONID=rotated"))
            assertTrue(deferred.snapshot().single().httpOnly)
            sealer.available = true
            assertEquals("JSESSIONID=rotated", deferred.cookie("https://mitaoe.mastersofterp.in/erp/content"))
            assertEquals(1, deferred.snapshot().size)
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test
    fun flushRenameFailureKeepsPreviousJarAndDropsTmp() {
        val dir = Files.createTempDirectory("erp-cookies-test").toFile()
        try {
            // The jar path is a non-empty directory, so the tmp file cannot be
            // renamed over it. Flush must fail without copying over (a copy
            // truncates the previous sealed jar first, so a crash mid-copy
            // would corrupt the only persisted session) and without leaving
            // the tmp copy behind; the in-memory cookie still serves.
            val blocked = File(dir, "erp_cookies.v1")
            assertTrue(blocked.mkdir())
            File(blocked, "keep").writeText("x")
            val jar = ErpCookies.Jar(nowMs = { 1_000_000L }, sealer = FakeSealer())
            jar.init(dir)
            jar.setCookies("https://mitaoe.mastersofterp.in/", listOf("JSESSIONID=abc123; Path=/"))
            jar.flush()
            assertTrue(File(blocked, "keep").isFile)
            assertFalse(File(dir, "erp_cookies.v1.tmp").exists())
            assertEquals("JSESSIONID=abc123", jar.cookie("https://mitaoe.mastersofterp.in/"))
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test
    fun jarIsBoundedAndRejectsHeaderInjection() {
        val jar = ErpCookies.Jar(nowMs = { 1_000_000L }, sealer = FakeSealer())
        val erp = "https://mitaoe.mastersofterp.in/"
        // Oversized value, control characters, and a name that is not a token.
        jar.setCookies(
            erp,
            listOf(
                "big=${"x".repeat(9000)}; Path=/",
                "bad name=1; Path=/",
                "ok=1; Path=/",
            ),
        )
        assertEquals("ok=1", jar.cookie(erp))
        // A read-back value/name cannot smuggle a second pair or a header break.
        assertFalse(jar.mergeCookieHeader(erp, "evil=1\r\nInjected: yes"))
        assertEquals("ok=1", jar.cookie(erp))
        // New names stop at the cap; known cookies still update.
        jar.setCookies(erp, (0 until 300).map { "c$it=1; Path=/" })
        assertEquals(256, jar.snapshot().size)
        jar.setCookies(erp, listOf("ok=2; Path=/"))
        assertTrue(jar.cookie(erp)!!.contains("ok=2"))
    }

    @Test
    fun negativeMaxAgeDeletesInsteadOfBecomingASessionCookie() {
        val jar = ErpCookies.Jar(nowMs = { 1_000_000L }, sealer = FakeSealer())
        val erp = "https://mitaoe.mastersofterp.in/"
        jar.setCookies(erp, listOf("a=1; Path=/", "b=2; Path=/"))
        assertEquals("a=1; b=2", jar.cookie(erp))
        // HttpCookie reads Max-Age=-1 as its session marker, so without the
        // clamp's negative rewrite this deletion kept the cookie for 7 days
        // (and mirrored it to WebView with a fresh Max-Age).
        val accepted = jar.setCookies(erp, listOf("a=; Path=/; Max-Age=-1", "b=; Path=/; Max-Age=-5"))
        assertEquals("a=; Path=/; Max-Age=0", accepted.first())
        assertNull(jar.cookie(erp))
        assertEquals(0, jar.snapshot().size)
    }

    @Test
    fun malformedMaxAgeSignAndUnicodeNameDoNotTouchLiveCookies() {
        val jar = ErpCookies.Jar(nowMs = { 1_000_000L }, sealer = FakeSealer())
        val erp = "https://mitaoe.mastersofterp.in/"
        jar.setCookies(erp, listOf("a=1; Path=/"))
        // "-+5" is not a negative Max-Age: rewriting it to Max-Age=0 deleted
        // the live cookie, and leaving it to HttpCookie.parse is no guard
        // either — a runtime that ignores the bad attribute stores "a=" as a
        // session cookie over the live one. The jar refuses it itself.
        assertTrue(jar.setCookies(erp, listOf("a=; Path=/; Max-Age=-+5")).isEmpty())
        assertEquals("a=1", jar.cookie(erp))
        // A Unicode letter is not an RFC 7230 token character, so a read-back
        // name carrying one never enters the jar (Char.isLetterOrDigit
        // admitted it before).
        assertFalse(jar.mergeCookieHeader(erp, "café=1"))
        assertEquals("a=1", jar.cookie(erp))
        assertEquals(1, jar.snapshot().size)
    }

    @Test
    fun mergeUpdatesOnlyThePathScopedEntry() {
        val jar = ErpCookies.Jar(nowMs = { 1_000_000L }, sealer = FakeSealer())
        // Same name in two path scopes, the other scope inserted first.
        jar.setCookies(
            "https://mitaoe.mastersofterp.in/other/login",
            listOf("JSESSIONID=other; Path=/other", "JSESSIONID=real; Path=/erp"),
        )
        // A WebView read-back at /erp/content carries only the /erp cookie:
        // its rotation must land there, not rewrite the /other entry (which
        // would also leak the rotated value into that scope).
        assertTrue(jar.mergeCookieHeader("https://mitaoe.mastersofterp.in/erp/content", "JSESSIONID=rotated"))
        assertEquals("JSESSIONID=rotated", jar.cookie("https://mitaoe.mastersofterp.in/erp/content"))
        assertEquals("JSESSIONID=other", jar.cookie("https://mitaoe.mastersofterp.in/other/content"))
    }

    @Test
    fun cookieNamePrefixesKeepTheirGuarantees() {
        val jar = ErpCookies.Jar(nowMs = { 1_000_000L }, sealer = FakeSealer())
        val https = "https://mitaoe.mastersofterp.in/"
        val http = "http://mitaoe.mastersofterp.in/"
        // __Host- needs Secure + Path=/ + no Domain; __Secure- needs Secure.
        // Case variants cannot slip past, and an insecure deletion is refused.
        jar.setCookies(
            https,
            listOf(
                "__Host-session=ok; Path=/; Secure",
                "__Host-badpath=1; Path=/erp; Secure",
                "__Host-baddomain=1; Path=/; Secure; Domain=mitaoe.mastersofterp.in",
                // The parent Domain other cookies may now name is still a
                // Domain: __Host- rejects it too.
                "__Host-parentdomain=1; Path=/; Secure; Domain=mastersofterp.in",
                "__Host-dotparent=1; Path=/; Secure; Domain=.mastersofterp.in",
                "__host-insecure=1; Path=/",
                "__Secure-token=ok; Path=/; Secure",
                "__Secure-plain=1; Path=/",
            ),
        )
        assertEquals("__Host-session=ok; __Secure-token=ok", jar.cookie(https))
        jar.setCookies(http, listOf("__Host-session=; Path=/; Max-Age=0", "__Host-planted=1; Path=/"))
        assertEquals("__Host-session=ok; __Secure-token=ok", jar.cookie(https))
        // A parent-scoped deletion is likewise refused for a __Host- cookie:
        // accepting the parent Domain for other cookies must not let it
        // delete one whose guarantee is no Domain at all.
        jar.setCookies(
            https,
            listOf("__Host-session=; Path=/; Secure; Domain=mastersofterp.in; Max-Age=0"),
        )
        assertEquals("__Host-session=ok; __Secure-token=ok", jar.cookie(https))
        assertNull(jar.cookie(http))
        // A WebView read-back over HTTP cannot plant a prefix cookie either;
        // over HTTPS it lands host-only at "/" with Secure, as stored.
        assertFalse(jar.mergeCookieHeader(http, "__Host-readback=1"))
        assertTrue(jar.mergeCookieHeader(https, "__Host-readback=1"))
        assertTrue(jar.cookie(https)!!.contains("__Host-readback=1"))
        assertNull(jar.cookie(http))
    }

    /** Reversible stand-in for Keystore sealing: ciphertext, never the plaintext. */
    private class FakeSealer : CookieSealer {
        override fun seal(plain: ByteArray): ByteArray =
            ByteArray(plain.size) { (plain[it].toInt() xor 0x5A).toByte() }

        override fun open(sealed: ByteArray): CookieOpen = CookieOpen.Opened(seal(sealed))
    }

    private class FailingSealer : CookieSealer {
        override fun seal(plain: ByteArray): ByteArray = error("no keystore")
        override fun open(sealed: ByteArray): CookieOpen = CookieOpen.WrongKey
    }

    private class FlakySealer : CookieSealer {
        var available = true
        private val fake = FakeSealer()
        override fun seal(plain: ByteArray): ByteArray = fake.seal(plain)
        override fun open(sealed: ByteArray): CookieOpen =
            if (available) fake.open(sealed) else CookieOpen.Unavailable
    }
}
