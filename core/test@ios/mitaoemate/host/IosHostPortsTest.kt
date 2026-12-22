@file:OptIn(ExperimentalForeignApi::class, ExperimentalUnsignedTypes::class)

package mitaoemate.host

import kotlin.io.encoding.Base64
import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertContains
import kotlin.test.assertContentEquals
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertIs
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.cinterop.IntVar
import kotlinx.cinterop.addressOf
import kotlinx.cinterop.alloc
import kotlinx.cinterop.convert
import kotlinx.cinterop.memScoped
import kotlinx.cinterop.ptr
import kotlinx.cinterop.reinterpret
import kotlinx.cinterop.sizeOf
import kotlinx.cinterop.usePinned
import kotlinx.cinterop.value
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import platform.CoreCrypto.CC_SHA1
import platform.Foundation.NSData
import platform.Foundation.NSFileManager
import platform.Foundation.NSHTTPCookie
import platform.Foundation.NSHTTPCookieStorage
import platform.Foundation.NSLock
import platform.Foundation.NSPropertyListBinaryFormat_v1_0
import platform.Foundation.NSPropertyListSerialization
import platform.Foundation.NSTemporaryDirectory
import platform.Foundation.NSURL
import platform.Foundation.NSUUID
import platform.Foundation.dataWithContentsOfFile
import platform.Foundation.writeToFile
import platform.UIKit.UIPasteboard
import platform.posix.AF_INET
import platform.posix.INADDR_LOOPBACK
import platform.posix.EINTR
import platform.posix.SHUT_RDWR
import platform.posix.SOCK_STREAM
import platform.posix.SOL_SOCKET
import platform.posix.SO_NOSIGPIPE
import platform.posix.accept
import platform.posix.bind
import platform.posix.close
import platform.posix.errno
import platform.posix.getsockname
import platform.posix.listen
import platform.posix.recv
import platform.posix.send
import platform.posix.setsockopt
import platform.posix.shutdown
import platform.posix.sockaddr_in
import platform.posix.socket
import platform.posix.socklen_tVar
import mitaoemate.core.Core
import mitaoemate.core.DevAction
import mitaoemate.core.DevConfig
import mitaoemate.core.FileLink
import mitaoemate.core.Header
import mitaoemate.core.HttpRequest
import mitaoemate.core.PlatformCleanup
import mitaoemate.core.InstallChannel
import mitaoemate.core.PlatformConfig
import mitaoemate.core.ProofFrame
import mitaoemate.core.ProofOpened
import mitaoemate.core.SecretOpen
import mitaoemate.core.TransportError
import mitaoemate.data.Docs
import mitaoemate.platform.IosPlatformServices
import mitaoemate.platform.Platform
import mitaoemate.platform.deleteFileIfExists
import mitaoemate.platform.fileExists
import mitaoemate.platform.readFileBytes

private const val ERP = "https://mitaoe.mastersofterp.in/vtop/content"

class IosHostPortsTest {
    private val server = TestServer()

    @AfterTest fun stop() {
        // Guarded: a stop() failure must not skip clearing the shared
        // cookie storage into the next test.
        runCatching { server.stop() }
        IosCookiePort.clear()
    }

    private fun request(path: String, method: String = "GET", body: String = "", headers: List<Header> = emptyList(), timeoutMs: UInt = 5_000u, downloadTo: String? = null) =
        HttpRequest(method, "http://127.0.0.1:${server.port}$path", headers, body.encodeToByteArray(), timeoutMs, 5_000u, downloadTo)

    private fun test(block: suspend CoroutineScope.() -> Unit) = runBlocking { withTimeout(30_000, block) }

    // --- secrets ---

    @Test fun secretsRoundTripPerAlias() {
        val plain = "pässword🦀".encodeToByteArray()
        for (alias in listOf("test.a", "test.b")) {
            val sealed = IosSecretPort.seal(alias, plain)
            assertFalse(sealed.decodeToString().contains("ssword"))
            assertFalse(sealed.contentEquals(IosSecretPort.seal(alias, plain)))
            assertContentEquals(plain, assertIs<SecretOpen.Opened>(IosSecretPort.open(alias, sealed)).plain)
        }
        val empty = IosSecretPort.seal("test.a", ByteArray(0))
        assertEquals(0, assertIs<SecretOpen.Opened>(IosSecretPort.open("test.a", empty)).plain.size)
    }

    @Test fun secretsThatCannotOpenAreWrongKey() {
        val sealed = IosSecretPort.seal("test.a", byteArrayOf(1, 2, 3))
        IosSecretPort.seal("test.b", byteArrayOf(1))
        assertTrue(sealed.size > 70, "sealed form shrank to ${sealed.size} bytes; retune the tamper offsets")
        for (at in listOf(0, 5, 70, sealed.lastIndex)) {
            val tampered = sealed.copyOf().also { it[at] = (it[at].toInt() xor 1).toByte() }
            assertEquals(SecretOpen.WrongKey, IosSecretPort.open("test.a", tampered), "byte $at")
        }
        assertEquals(SecretOpen.WrongKey, IosSecretPort.open("test.b", sealed))
        assertEquals(SecretOpen.WrongKey, IosSecretPort.open("test.never-${NSUUID().UUIDString}", sealed))
        assertEquals(SecretOpen.WrongKey, IosSecretPort.open("test.a", byteArrayOf(1)))
        assertEquals(SecretOpen.WrongKey, IosSecretPort.open("test.a", ByteArray(0)))
    }

    // --- cookies ---

    @Test fun cookiesMatchReplaceExpireAndClear() {
        assertNull(IosCookiePort.cookie(ERP))
        IosCookiePort.setCookies(ERP, listOf("JSESSIONID=A1; Path=/vtop; Secure; HttpOnly", "wide=1; Path=/; Expires=Wed, 09 Jun 2100 10:18:14 GMT"))
        assertEquals("JSESSIONID=A1; wide=1", IosCookiePort.cookie(ERP))
        assertEquals("wide=1", IosCookiePort.cookie("https://mitaoe.mastersofterp.in/other"))
        assertEquals("wide=1", IosCookiePort.cookie(ERP.replace("https", "http")))
        assertNull(IosCookiePort.cookie("https://sub.mitaoe.mastersofterp.in/vtop/"))
        repeat(200) {
            IosCookiePort.setCookies(ERP, listOf("JSESSIONID=R$it; Path=/vtop; Secure; HttpOnly"))
            assertEquals("JSESSIONID=R$it; wide=1", IosCookiePort.cookie(ERP))
        }
        IosCookiePort.setCookies(ERP, listOf("wide=; Path=/; Max-Age=0"))
        assertEquals("JSESSIONID=R199", IosCookiePort.cookie(ERP))
        assertContains(IosCookiePort.exportCookieEditorJson(), "\"R199\"")
        IosCookiePort.clear()
        assertNull(IosCookiePort.cookie(ERP))
        assertEquals("[]", IosCookiePort.exportCookieEditorJson().filterNot(Char::isWhitespace))
    }

    @Test fun aStoreFromBeforeAClearDoesNotResurrectCookies() {
        IosCookiePort.setCookies(ERP, listOf("JSESSIONID=OLD; Path=/vtop; Secure; HttpOnly"))
        assertEquals("JSESSIONID=OLD", IosCookiePort.cookie(ERP))
        // A store that started before the sign-out clear but lands after it is
        // dropped, in storage and (by the same generation check) the web mirror.
        val beforeClear = IosCookiePort.generation()
        IosCookiePort.clear()
        IosCookiePort.setCookies(ERP, listOf("JSESSIONID=STALE; Path=/vtop; Secure; HttpOnly"), beforeClear)
        assertNull(IosCookiePort.cookie(ERP))
        // A store in the new generation still lands.
        IosCookiePort.setCookies(ERP, listOf("JSESSIONID=FRESH; Path=/vtop; Secure; HttpOnly"))
        assertEquals("JSESSIONID=FRESH", IosCookiePort.cookie(ERP))
    }

    @Test fun cookiesArePinnedToTheErpHost() {
        val sibling = "https://other.mastersofterp.in/vtop/content"
        // Parent-domain (the shared platform), sibling-tenant, subdomain and
        // other-host Domain attributes are all refused; only host-only and
        // Domain naming ERP's exact host are stored.
        IosCookiePort.setCookies(
            ERP,
            listOf(
                "a=1; Path=/; Domain=mastersofterp.in",
                "b=1; Path=/; Domain=.mastersofterp.in",
                "c=1; Path=/; Domain=other.mastersofterp.in",
                "d=1; Path=/; Domain=sub.mitaoe.mastersofterp.in",
                "e=1; Path=/; Domain=example.com",
                "host=1; Path=/; Secure; HttpOnly",
                "exact=1; Path=/; Domain=.mitaoe.mastersofterp.in",
            ),
        )
        assertEquals(setOf("host=1", "exact=1"), IosCookiePort.cookie(ERP)?.split("; ")?.toSet())
        // Never served to a sibling tenant college, the parent, or a subdomain.
        assertNull(IosCookiePort.cookie(sibling))
        assertNull(IosCookiePort.cookie("https://mastersofterp.in/vtop/content"))
        assertNull(IosCookiePort.cookie("https://sub.mitaoe.mastersofterp.in/vtop/content"))
        val exported = IosCookiePort.exportCookieEditorJson()
        for (name in listOf("a", "b", "c", "d", "e")) {
            assertFalse(exported.contains("\"name\": \"$name\""), exported)
        }
        assertFalse(exported.contains("\"domain\": \"mastersofterp.in\""))
        assertFalse(exported.contains("\"domain\": \".mastersofterp.in\""))
        assertFalse(exported.contains("\"other.mastersofterp.in\""))

        // Only ERP itself may set cookies: a sibling tenant cannot plant one,
        // host-only or claiming ERP's domain.
        IosCookiePort.setCookies(sibling, listOf("planted=1; Path=/", "host=evil; Path=/; Domain=mitaoe.mastersofterp.in"))
        assertEquals(setOf("host=1", "exact=1"), IosCookiePort.cookie(ERP)?.split("; ")?.toSet())
        assertNull(IosCookiePort.cookie(sibling))

        // A parent-domain cookie already in shared storage from before the pin
        // is dropped, not served to other tenants or exported.
        val legacy = NSHTTPCookie.cookiesWithResponseHeaderFields(
            mapOf<Any?, Any?>("Set-Cookie" to "legacy=1; Path=/; Domain=.mastersofterp.in"),
            NSURL.URLWithString(ERP)!!,
        ).map { it as NSHTTPCookie }
        legacy.forEach { NSHTTPCookieStorage.sharedHTTPCookieStorage.setCookie(it) }
        assertNull(IosCookiePort.cookie(sibling))
        assertFalse(IosCookiePort.exportCookieEditorJson().contains("legacy"))
        assertEquals(setOf("host=1", "exact=1"), IosCookiePort.cookie(ERP)?.split("; ")?.toSet())
    }

    @Test fun insecureOriginCannotSetOverwriteOrDeleteCookies() {
        val http = ERP.replace("https", "http")
        IosCookiePort.setCookies(ERP, listOf("JSESSIONID=real; Path=/vtop; Secure; HttpOnly"))
        // Plain HTTP for ERP's host (a downgrade / on-path response) must not
        // plant a Secure cookie, overwrite or shadow the live session cookie,
        // or delete it — the RFC 6265bis leave-Secure-alone rule Android's jar
        // enforces. ERP is HTTPS-only, so no http write lands at all.
        IosCookiePort.setCookies(
            http,
            listOf(
                "JSESSIONID=evil; Path=/vtop",
                "JSESSIONID=evil2; Path=/vtop; Secure",
                "JSESSIONID=; Path=/vtop; Max-Age=0",
                "planted=evil; Path=/; Secure",
                "theme=dark; Path=/",
            ),
        )
        assertEquals("JSESSIONID=real", IosCookiePort.cookie(ERP))
        val exported = IosCookiePort.exportCookieEditorJson()
        assertFalse(exported.contains("planted"), exported)
        assertFalse(exported.contains("theme"), exported)
        // An http web view read-back contributes nothing either.
        IosCookiePort.syncFromWebView(http)
        assertEquals("JSESSIONID=real", IosCookiePort.cookie(ERP))
        // HTTPS itself may still rotate the Secure cookie.
        IosCookiePort.setCookies(ERP, listOf("JSESSIONID=rotated; Path=/vtop; Secure; HttpOnly"))
        assertEquals("JSESSIONID=rotated", IosCookiePort.cookie(ERP))
    }

    /** What ending the app does: the storage drops session cookies, the file stays. */
    private fun relaunch() {
        val storage = NSHTTPCookieStorage.sharedHTTPCookieStorage
        storage.cookies.orEmpty().forEach { storage.deleteCookie(it as NSHTTPCookie) }
        IosCookiePort.restored = false
    }

    @Test fun flushedSessionCookiesComeBackAndClearedOnesDoNot() {
        IosCookiePort.setCookies(ERP, listOf("JSESSIONID=KEEP; Path=/vtop; Secure; HttpOnly"))
        IosCookiePort.flush()
        relaunch()
        assertEquals("JSESSIONID=KEEP", IosCookiePort.cookie(ERP))
        assertNull(IosCookiePort.cookie(ERP.replace("https", "http")))
        assertContains(IosCookiePort.exportCookieEditorJson().filterNot(Char::isWhitespace), "\"httpOnly\":true")
        IosCookiePort.clear()
        relaunch()
        assertNull(IosCookiePort.cookie(ERP))
    }

    @Test fun restoreDoesNotOverwriteFresherCookieInStorage() {
        IosCookiePort.setCookies(ERP, listOf("JSESSIONID=OLD; Path=/vtop; Secure; HttpOnly"))
        IosCookiePort.flush()
        // As while the sealed jar could not be opened yet (key unavailable): a fresh
        // sign-in has already stored its session, and the restore is still pending.
        // Opening the jar then must not resurrect OLD over NEW, in storage or file.
        val fresh = NSHTTPCookie.cookiesWithResponseHeaderFields(
            mapOf<Any?, Any?>("Set-Cookie" to "JSESSIONID=NEW; Path=/vtop; Secure; HttpOnly"),
            assertNotNull(NSURL.URLWithString(ERP)),
        ).single() as NSHTTPCookie
        NSHTTPCookieStorage.sharedHTTPCookieStorage.setCookie(fresh)
        IosCookiePort.restored = false
        assertEquals("JSESSIONID=NEW", IosCookiePort.cookie(ERP))
        relaunch()
        assertEquals("JSESSIONID=NEW", IosCookiePort.cookie(ERP))
    }

    private fun jarFileBytes(): ByteArray =
        assertNotNull(NSData.dataWithContentsOfFile(supportFile("vtop_cookies.v1"))).toByteArray()

    private fun ByteArray.containsText(text: String): Boolean {
        val needle = text.encodeToByteArray()
        return indices.any { start -> start + needle.size <= size && needle.indices.all { this[start + it] == needle[it] } }
    }

    @Test fun flushedSessionCookiesAreSealedAtRest() {
        IosCookiePort.setCookies(ERP, listOf("JSESSIONID=SEALED-VALUE; Path=/vtop; Secure; HttpOnly"))
        IosCookiePort.flush()
        val bytes = jarFileBytes()
        assertTrue(bytes.size >= 3, "jar shrank to ${bytes.size} bytes")
        assertEquals("v2\n", bytes.copyOfRange(0, 3).decodeToString())
        assertFalse(bytes.containsText("SEALED-VALUE"))
        assertFalse(bytes.containsText("JSESSIONID"))
        relaunch()
        assertEquals("JSESSIONID=SEALED-VALUE", IosCookiePort.cookie(ERP))
    }

    @Test fun legacyPlaintextJarIsMigratedToSealed() {
        IosCookiePort.setCookies(ERP, listOf("JSESSIONID=LEGACY-VALUE; Path=/vtop; Secure; HttpOnly"))
        val properties = NSHTTPCookieStorage.sharedHTTPCookieStorage.cookies.orEmpty()
            .map { it as NSHTTPCookie }.mapNotNull { it.properties }
        IosCookiePort.clear()
        // The pre-sealing format: the cookie properties as a bare binary plist.
        val legacy = assertNotNull(
            NSPropertyListSerialization.dataWithPropertyList(properties, NSPropertyListBinaryFormat_v1_0, 0u, null),
        )
        assertTrue(legacy.writeToFile(supportFile("vtop_cookies.v1"), atomically = true))
        relaunch()
        assertEquals("JSESSIONID=LEGACY-VALUE", IosCookiePort.cookie(ERP))
        val bytes = jarFileBytes()
        assertTrue(bytes.size >= 3, "jar shrank to ${bytes.size} bytes")
        assertEquals("v2\n", bytes.copyOfRange(0, 3).decodeToString())
        assertFalse(bytes.containsText("LEGACY-VALUE"))
    }

    @Test fun sessionCookiesExpireAtTheirDeadline() {
        val realClock = IosCookiePort.nowSeconds
        try {
            var now = realClock()
            IosCookiePort.nowSeconds = { now }
            IosCookiePort.setCookies(ERP, listOf("JSESSIONID=SHORT-LIVED; Path=/vtop; Secure; HttpOnly"))
            IosCookiePort.flush()
            // A relaunch and a flush inside the bound must not renew it.
            now += 6.0 * 24 * 60 * 60
            relaunch()
            assertEquals("JSESSIONID=SHORT-LIVED", IosCookiePort.cookie(ERP))
            IosCookiePort.flush()
            now += 2.0 * 24 * 60 * 60
            relaunch()
            assertNull(IosCookiePort.cookie(ERP))
            assertFalse(NSFileManager.defaultManager.fileExistsAtPath(supportFile("vtop_cookies.v1")))
        } finally {
            IosCookiePort.nowSeconds = realClock
        }
    }

    @Test fun persistentCookieMaxAgeIsClampedToTheCap() {
        // A Max-Age far past the 400-day cap must not ride through the
        // properties rebuild and re-extend the clamped Expires.
        val cap = IosCookiePort.nowSeconds() + 400.0 * 24 * 60 * 60
        IosCookiePort.setCookies(ERP, listOf("wide=1; Path=/; Max-Age=999999999"))
        val expiry = Regex("\"expirationDate\": (\\d+)").find(IosCookiePort.exportCookieEditorJson())
            ?.groupValues?.get(1)?.toDouble()
        assertNotNull(expiry)
        assertTrue(expiry <= cap + 120, "expiry $expiry past cap $cap")
        assertTrue(expiry > cap - 24 * 60 * 60, "expiry $expiry far before cap $cap")
    }

    @Test fun cookieJarIsBoundedLikeAndroids() {
        IosCookiePort.clear()
        // New names past the cap do not land; updates and deletions of known
        // cookies still do, and a deletion frees its slot.
        IosCookiePort.setCookies(ERP, (0 until 300).map { "c$it=1; Path=/" })
        assertEquals(256, IosCookiePort.cookie(ERP)?.split("; ")?.size)
        IosCookiePort.setCookies(ERP, listOf("c0=updated; Path=/", "extra=1; Path=/"))
        assertContains(IosCookiePort.cookie(ERP).orEmpty(), "c0=updated")
        assertFalse(IosCookiePort.cookie(ERP).orEmpty().contains("extra="))
        IosCookiePort.setCookies(ERP, listOf("c0=; Path=/; Max-Age=0", "extra=1; Path=/"))
        assertContains(IosCookiePort.cookie(ERP).orEmpty(), "extra=1")
        assertEquals(256, IosCookiePort.cookie(ERP)?.split("; ")?.size)
    }

    @Test fun unreadableJarIsRetriedNotTreatedAsMissing() {
        IosCookiePort.clear()
        val path = supportFile("vtop_cookies.v1")
        // A directory where the jar file belongs: present, but its contents
        // cannot be read — as under file protection before first unlock.
        assertTrue(NSFileManager.defaultManager.createDirectoryAtPath(path, true, null, null))
        try {
            IosCookiePort.restored = false
            assertNull(IosCookiePort.cookie(ERP))
            assertFalse(IosCookiePort.restored, "unreadable jar must stay pending, not count as restored")
        } finally {
            NSFileManager.defaultManager.removeItemAtPath(path, null)
        }
        assertNull(IosCookiePort.cookie(ERP))
        assertTrue(IosCookiePort.restored)
    }

    @Test fun erpCookieCopyReachesThePasteboard() {
        // Local-only and the expiry are pasteboard options iOS does not read back; this pins
        // that the sensitive copy still lands as ordinary pasteable text.
        IosPlatformServices.install()
        val json = """[{"name":"JSESSIONID","value":"x"}]"""
        // The general pasteboard is the user's: put back whatever was on it
        // (instead of emptying it), even when an assert below fails.
        val pasteboard = UIPasteboard.generalPasteboard
        val previousItems = pasteboard.items
        try {
            assertTrue(Platform.actions.copyText("ERP cookies", json))
            assertEquals(json, pasteboard.string)
        } finally {
            pasteboard.items = previousItems
        }
    }

    // --- system ---

    @Test fun systemPort() {
        val kinds = mutableListOf<PlatformCleanup>()
        val system = IosSystemPort(kinds::add)
        // Not validated==true: that asserts the simulator has internet.
        // The invariant the port guarantees is unmetered implies validated.
        val connectivity = system.connectivity()
        assertTrue(!connectivity.unmetered || connectivity.validated)
        // DER of "Sectigo Public Server Authentication Root R46", from Apple's store.
        assertContains(system.trustRoots().single().decodeToString(), "Root R46")
        IosCookiePort.setCookies(ERP, listOf("a=1"))
        PlatformCleanup.entries.forEach(system::onPlatformCleanup)
        assertEquals(PlatformCleanup.entries.toList(), kinds)
        assertNull(IosCookiePort.cookie(ERP))
        IosSystemPort { error("cleanup") }.onPlatformCleanup(PlatformCleanup.STUDENT_FORGOTTEN)
        system.openUrl("tel:100")
    }

    // --- HTTP ---

    @Test fun httpSendsOneHopAndKeepsNoCookies() = test {
        val net = IosNetPort()
        val first = net.httpSend(request("/cookies"))
        assertEquals(
            listOf("a=1; Path=/; Expires=Wed, 09 Jun 2100 10:18:14 GMT", "b=2; HttpOnly", "c=3"),
            first.headers.filter { it.name.equals("set-cookie", ignoreCase = true) }.map { it.value },
        )
        assertEquals("hi", first.body.decodeToString())
        assertNull(first.savedSize)

        val hop = net.httpSend(request("/redirect", "POST", "q=é", listOf(Header("Cookie", "mine=1; two=2"))))
        assertEquals(302, hop.status.toInt())
        assertEquals("/cookies", hop.headers.single { it.name.equals("location", ignoreCase = true) }.value)
        val (seenFirst, seen) = server.requests
        assertFalse(seenFirst.contains("CFNetwork"))
        assertContains(seen, "\r\nCookie: mine=1; two=2\r\n")
        assertTrue(seen.endsWith("\r\n\r\nq=é"))

        net.httpSend(request("/cookies", "POST"))
        assertContains(server.requests.last(), "Content-Length: 0")
        assertFalse(server.requests.last().contains("Cookie:"))
        assertEquals(3, server.requests.size)

        // Framing is the transport's: a caller Content-Length/Transfer-Encoding
        // disagreeing with the body, and a control character in a value, never
        // reach the wire (the server reads exactly the framed body).
        net.httpSend(
            request(
                "/cookies", "POST", "hi",
                listOf(Header("Content-Length", "999"), Header("Transfer-Encoding", "chunked"), Header("X-Test", "a\u000bb")),
            ),
        )
        val framed = server.requests.last()
        assertContains(framed, "Content-Length: 2")
        assertFalse(framed.contains("999"), framed)
        assertFalse(framed.contains("chunked", ignoreCase = true), framed)
        assertFalse(framed.contains("X-Test"), framed)
        assertTrue(framed.endsWith("\r\n\r\nhi"))
    }

    @Test fun httpBodies() = test {
        val net = IosNetPort()
        val zipped = net.httpSend(request("/gzip"))
        assertEquals("hello hello hello", zipped.body.decodeToString())
        assertTrue(zipped.headers.none { it.name.lowercase() in setOf("content-encoding", "content-length") })

        val file = NSTemporaryDirectory() + NSUUID().UUIDString
        try {
            val saved = net.httpSend(request("/big", downloadTo = file))
            assertEquals(TestServer.BIG.toULong(), saved.savedSize)
            assertEquals(0, saved.body.size)
            assertEquals(TestServer.BIG.toULong(), NSData.dataWithContentsOfFile(file)?.length)
            assertFailsWith<TransportError.Other> { net.httpSend(request("/big")) }

            // A download cut short leaves no file.
            assertFailsWith<TransportError.Timeout> { net.httpSend(request("/stall", timeoutMs = 500u, downloadTo = file)) }
            assertFalse(NSFileManager.defaultManager.fileExistsAtPath(file))
            assertFailsWith<TransportError.Other> { net.httpSend(request("/cookies", downloadTo = "/no/such/dir")) }
        } finally {
            // 17 MiB must not leak into the temp dir on a failed assert.
            deleteFileIfExists(file)
        }
    }

    @Test fun httpFailures() = test {
        val net = IosNetPort()
        // A kept-alive connection that dies under a POST must not send it twice.
        net.httpSend(request("/cookies"))
        assertFailsWith<TransportError.Connect> { net.httpSend(request("/die", "POST", "once")) }
        assertEquals(1, server.requests.count { it.endsWith("once") })
        val gone = request("/")
        server.stop()
        assertFailsWith<TransportError.Connect> { net.httpSend(gone) }
        assertFailsWith<TransportError.Other> { net.httpSend(gone.copy(url = "file:///etc/hosts")) }
        // A bad URL never opens a task, but a stale file at downloadTo must
        // still not survive it as if it were this hop's body.
        val stale = NSTemporaryDirectory() + NSUUID().UUIDString
        try {
            assertTrue("old".encodeToByteArray().toNSData().writeToFile(stale, atomically = true))
            assertFailsWith<TransportError.Other> { net.httpSend(gone.copy(url = "file:///etc/hosts", downloadTo = stale)) }
            assertFalse(NSFileManager.defaultManager.fileExistsAtPath(stale))
        } finally {
            deleteFileIfExists(stale)
        }
    }

    // --- sockets ---

    private class Events : WsSink {
        val seen = Channel<String>(Channel.UNLIMITED)
        override fun onOpen(id: ULong) { seen.trySend("$id open") }
        override fun onText(id: ULong, text: String) { seen.trySend("$id $text") }
        override fun onClosed(id: ULong, reason: String) { seen.trySend("$id $reason") }
    }

    private fun ws(path: String) = "ws://127.0.0.1:${server.port}$path"

    @Test fun convexSocketEventsWaitForAttachAndStayInOrder() = test {
        val net = IosNetPort()
        val events = Events()
        net.wsOpen(1u, ws("/burst"))
        // Wait until the client has processed the whole burst: the server
        // only sees its close echo (or the teardown) after the last frame.
        // Attaching at once would race the reader and pass even if
        // pre-attach events were dropped instead of buffered.
        withTimeout(5_000) { while (!server.burstEchoed) delay(5) }
        assertNull(events.seen.tryReceive().getOrNull())
        net.attach(events)
        val expected = listOf("1 open") + (0 until TestServer.BURST).map { "1 m$it" } + "1 closed 4001"
        assertEquals(expected, expected.map { events.seen.receive() })

        net.wsOpen(2u, ws("/echo"))
        assertEquals("2 open", events.seen.receive())
        assertTrue(net.wsSend(2u, "é🦀"))
        assertEquals("2 é🦀", events.seen.receive())
        net.wsDisconnect(2u)
        assertFalse(net.wsSend(2u, "late"))
        assertEquals("2 closed 1000", events.seen.receive())

        net.wsOpen(3u, ws("/refuse"))
        assertEquals("3 HTTP 503", events.seen.receive())
        net.wsOpen(4u, "http://127.0.0.1/")
        assertEquals("4 bad URL", events.seen.receive())
        assertFalse(net.wsSend(9u, "unknown"))
    }

    @Test fun reopeningASocketIdReplacesIt() = test {
        val net = IosNetPort()
        val events = Events()
        net.attach(events)
        net.wsOpen(1u, ws("/echo"))
        assertEquals("1 open", events.seen.receive())
        // Reopening the live id replaces it: the replacement opens, echoes and
        // closes under the same id, and the replaced socket stays silent.
        net.wsOpen(1u, ws("/echo"))
        assertEquals("1 open", events.seen.receive())
        assertTrue(net.wsSend(1u, "again"))
        assertEquals("1 again", events.seen.receive())
        net.wsDisconnect(1u)
        assertEquals("1 closed 1000", events.seen.receive())
        delay(300)
        assertNull(events.seen.tryReceive().getOrNull())
    }

    @Test fun proofSocket() = test {
        val net = IosNetPort()
        val id = assertIs<ProofOpened.Open>(net.proofWsOpen(ws("/echo"), listOf(Header("x-test", "1")), 5_000u)).id
        assertContains(server.requests.single(), "x-test: 1")
        val binary = ByteArray(100_000) { it.toByte() }
        net.proofWsSend(id, ProofFrame.Binary(binary))
        net.proofWsSend(id, ProofFrame.Text("reveal"))
        assertContentEquals(binary, assertIs<ProofFrame.Binary>(net.proofWsReceive(id)).data)
        assertEquals(ProofFrame.Text("reveal"), net.proofWsReceive(id))
        net.proofWsShutdown(id)
        assertNull(net.proofWsReceive(id))
        assertFailsWith<TransportError.Other> { net.proofWsSend(id, ProofFrame.Text("late")) }

        // The verifier's verdict comes right before its close.
        val burst = assertIs<ProofOpened.Open>(net.proofWsOpen(ws("/burst"), emptyList(), 5_000u)).id
        repeat(TestServer.BURST) { assertEquals(ProofFrame.Text("m$it"), net.proofWsReceive(burst)) }
        assertNull(net.proofWsReceive(burst))

        assertEquals(503, assertIs<ProofOpened.Refused>(net.proofWsOpen(ws("/refuse"), emptyList(), 5_000u)).status.toInt())
        assertEquals(302, assertIs<ProofOpened.Refused>(net.proofWsOpen(ws("/redirect"), emptyList(), 5_000u)).status.toInt())
        assertFailsWith<TransportError.Timeout> { net.proofWsOpen(ws("/stall"), emptyList(), 500u) }
        server.stop()
        assertFailsWith<TransportError.Connect> { net.proofWsOpen(ws("/echo"), emptyList(), 5_000u) }
    }

    @Test fun docsDownloadStripsTheLinksCookieForANonErpHost() = test {
        val net = IosNetPort()
        fun link(path: String) = FileLink("http://127.0.0.1:${server.port}$path", "JSESSIONID=x", "${NSUUID().UUIDString}.pdf", null)
        val good = link("/file")
        val (uri, size) = Docs.fetch(net, good)
        try {
            assertEquals("mitaoemate/${good.name}" to 2L, uri to size)
            assertEquals("hi", readFileBytes(uri)?.decodeToString())
        } finally {
            deleteFileIfExists(uri)
        }
        assertFalse(fileExists(uri))
        // 127.0.0.1 is not ERP, so the session cookie must not be sent.
        assertFalse(server.requests.single().contains("Cookie:"))
        val bad = link("/refuse")
        assertFailsWith<IllegalStateException> { Docs.fetch(net, bad) }
        assertFalse(fileExists("mitaoemate/${bad.name}"))
    }

    /** Rust's HTTP through the real ports, against [server] only. */
    @Test fun coreRunsOnTheRealPorts() = test {
        val dir = NSTemporaryDirectory() + NSUUID().UUIDString
        // The outer delete finally covers setup too: a Core constructor or
        // mkdir failure before the inner try must not leak the temp dir.
        try {
            for (d in listOf("data", "cache")) {
                assertTrue(
                    NSFileManager.defaultManager.createDirectoryAtPath("$dir/$d", true, null, null),
                    "mkdir $dir/$d",
                )
            }
            val net = IosNetPort()
            val config = PlatformConfig(DevConfig(0u, 5u, true, 0L), "test", 0uL, "", InstallChannel.DEBUG)
            val core = Core("t-1", "$dir/data", "$dir/cache", config, net, IosCookiePort, IosSecretPort, IosSystemPort())
            try {
                net.attach(core)
                core.devAction("t-2", DevAction.SetForwardingServer("http://127.0.0.1:${server.port}"))
                val image = core.fetchGuideImage("t-3", "x/pic.png")
                assertEquals("hi", assertNotNull(NSData.dataWithContentsOfFile(image)).toByteArray().decodeToString())
                assertTrue(server.requests.any { it.startsWith("GET /guides/") })
            } finally {
                // Nested: a close() that throws must not skip deleting the dir.
                try {
                    core.close()
                } finally {
                    NSFileManager.defaultManager.removeItemAtPath(dir, null) // deleteFileIfExists refuses directory trees
                }
            }
        } finally {
            NSFileManager.defaultManager.removeItemAtPath(dir, null) // deleteFileIfExists refuses directory trees
        }
    }
}

/** A loopback HTTP/1.1 and WebSocket server; the path picks what it does. */
private class TestServer {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val lock = NSLock()
    private val heard = mutableListOf<String>()
    private val open = mutableSetOf<Int>()
    private var burstEchoedFlag = false
    private var stopping = false
    private val listener = socket(AF_INET, SOCK_STREAM, 0)
    val port: Int

    /** Each request whole: head, blank line, body. */
    val requests: List<String> get() = lock.withLock { heard.toList() }

    /** The burst client answered the close: it has processed every burst frame. */
    val burstEchoed: Boolean get() = lock.withLock { burstEchoedFlag }

    init {
        port = memScoped {
            val address = alloc<sockaddr_in>()
            address.sin_family = AF_INET.convert()
            // Explicit ephemeral port: do not rely on alloc zeroing sin_port.
            address.sin_port = 0.toUShort()
            address.sin_addr.s_addr = swap32(INADDR_LOOPBACK)
            check(bind(listener, address.ptr.reinterpret(), sizeOf<sockaddr_in>().convert()) == 0)
            check(listen(listener, 16) == 0)
            val size = alloc<socklen_tVar>().apply { value = sizeOf<sockaddr_in>().convert() }
            check(getsockname(listener, address.ptr.reinterpret(), size.ptr) == 0)
            val raw = address.sin_port.toInt()
            ((raw and 0xff) shl 8) or (raw shr 8)
        }
        scope.launch {
            while (true) {
                val fd = accept(listener, null, null)
                if (fd < 0) break
                memScoped {
                    val on = alloc<IntVar>().apply { value = 1 }
                    setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, on.ptr, sizeOf<IntVar>().convert())
                }
                // stop() may have run while accept() was returning: its
                // shutdown sweep cannot see this fd yet, and a launch into
                // the cancelled scope would never run its close. Claim or
                // close under the same lock stop() sweeps with.
                val claimed = lock.withLock {
                    if (stopping) false else { open += fd; true }
                }
                if (!claimed) {
                    close(fd)
                    break
                }
                launch {
                    // Finally, not after: a serve() throw (malformed request
                    // line, oversized length) must not leak the fd or leave
                    // it in `open` for stop() to shutdown after reuse.
                    try {
                        serve(fd)
                    } finally {
                        lock.withLock {
                            open -= fd
                            close(fd)
                        }
                    }
                }
            }
        }
    }

    fun stop() {
        val first = lock.withLock {
            if (stopping) false else { stopping = true; true }
        }
        if (!first) return
        scope.cancel()
        // Shutdown before close: closing a listening fd another thread is
        // blocked in accept() on does not reliably wake it on Darwin, so
        // every test leaked its accept thread (on a since-reused fd).
        shutdown(listener, SHUT_RDWR)
        close(listener)
        lock.withLock { open.forEach { shutdown(it, SHUT_RDWR) } }
    }

    private fun serve(fd: Int) {
        while (true) {
            var got = ByteArray(0)
            // Bounded head/body: an endless header or a huge Content-Length
            // (toInt() on >2^31 digits threw) must end the connection, not
            // grow `got` until the test process OOMs.
            while ("\r\n\r\n" !in got.decodeToString()) {
                if (got.size > 1024 * 1024) return
                got += read(fd) ?: return
            }
            val head = got.decodeToString().substringBefore("\r\n\r\n")
            val lengthHeader = Regex("content-length: (\\d+)", RegexOption.IGNORE_CASE).find(head)?.groupValues?.get(1)
            val length = if (lengthHeader == null) 0 else lengthHeader.toIntOrNull() ?: return
            if (length > 16 * 1024 * 1024) return
            while (got.size < head.encodeToByteArray().size + 4 + length) got += read(fd) ?: return
            lock.withLock { heard += got.decodeToString() }
            val path = head.split(' ').getOrNull(1) ?: return
            val key = Regex("sec-websocket-key: (\\S+)", RegexOption.IGNORE_CASE).find(head)?.groupValues?.get(1)
            when {
                path == "/die" -> return
                path == "/stall" -> {
                    if (key == null) write(fd, "HTTP/1.1 200 OK\r\ncontent-length: 9999\r\n\r\n" + "x".repeat(4096))
                    read(fd)
                    return
                }
                path == "/refuse" -> answer(fd, "503 Busy", "", "{\"code\":\"proof_busy\"}".encodeToByteArray())
                path == "/redirect" -> answer(fd, "302 Found", "location: /cookies\r\n", ByteArray(0))
                path == "/gzip" -> answer(fd, "200 OK", "content-encoding: gzip\r\n", Base64.decode(GZIP))
                path == "/big" -> answer(fd, "200 OK", "", ByteArray(BIG))
                key != null -> return socket(fd, path, key)
                else -> answer(fd, "200 OK", "Set-Cookie: a=1; Path=/; Expires=Wed, 09 Jun 2100 10:18:14 GMT\r\nSet-Cookie: b=2; HttpOnly\r\nset-cookie: c=3\r\n", "hi".encodeToByteArray())
            }
        }
    }

    private fun socket(fd: Int, path: String, key: String) {
        val digest = UByteArray(20)
        val text = (key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encodeToByteArray()
        text.usePinned { from -> digest.usePinned { CC_SHA1(from.addressOf(0), text.size.convert(), it.addressOf(0)) } }
        val upgrade = "HTTP/1.1 101 X\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${Base64.encode(digest.asByteArray())}\r\n\r\n"
        if (path == "/burst") {
            val messages = (0 until BURST).map { "m$it".encodeToByteArray() }.fold(ByteArray(0)) { all, m -> all + byteArrayOf(0x81.toByte(), m.size.toByte()) + m }
            write(fd, upgrade.encodeToByteArray() + messages + byteArrayOf(0x88.toByte(), 2, 0x0f, 0xa1.toByte()))
            read(fd)
            lock.withLock { burstEchoedFlag = true }
            return
        }
        write(fd, upgrade)
        // Echo: unmasks each client frame and sends it back.
        var got = ByteArray(0)
        fun take(n: Int): ByteArray? {
            while (got.size < n) got += read(fd) ?: return null
            return got.copyOf(n).also { got = got.copyOfRange(n, got.size) }
        }
        while (true) {
            val (first, second) = take(2) ?: return
            val short = second.toInt() and 0x7f
            val extended = when (short) { 126 -> take(2); 127 -> take(8); else -> ByteArray(0) } ?: return
            // Long fold: a 127-length past 2^31 wrapped Int negative and
            // take(negative) threw. Oversized frames end the connection.
            val length = if (short < 126) short.toLong()
                else extended.fold(0L) { n, b -> (n shl 8) or (b.toInt() and 0xff).toLong() }
            // A 127-length with the top bit set folds negative, not merely
            // oversized: both end the connection, neither reaches take().
            if (length < 0 || length > 16 * 1024 * 1024) return
            val mask = take(4) ?: return
            val payload = take(length.toInt()) ?: return
            val plain = ByteArray(length.toInt()) { (payload[it].toInt() xor mask[it % 4].toInt()).toByte() }
            write(fd, byteArrayOf(first, short.toByte()) + extended + plain)
            if (first.toInt() and 0x0f == 8) return
        }
    }

    private fun answer(fd: Int, status: String, headers: String, body: ByteArray) =
        write(fd, "HTTP/1.1 $status\r\n${headers}content-length: ${body.size}\r\n\r\n".encodeToByteArray() + body)

    private fun read(fd: Int): ByteArray? {
        val buffer = ByteArray(64 * 1024)
        while (true) {
            val n = buffer.usePinned { recv(fd, it.addressOf(0), buffer.size.convert(), 0) }
            if (n > 0) return buffer.copyOf(n.toInt())
            // EINTR is not EOF: treating it as one drops the connection.
            if (n.toInt() != -1 || errno != EINTR) return null
        }
    }

    private fun write(fd: Int, text: String) = write(fd, text.encodeToByteArray())

    private fun write(fd: Int, data: ByteArray) {
        var sent = 0
        data.usePinned {
            while (sent < data.size) {
                val n = send(fd, it.addressOf(sent), (data.size - sent).convert(), 0).toInt()
                if (n > 0) {
                    sent += n
                } else if (n != -1 || errno != EINTR) {
                    return
                }
                // EINTR: retry, or a signal truncates the body mid-answer.
            }
        }
    }

    private fun swap32(n: UInt): UInt = (n shl 24) or ((n and 0xff00u) shl 8) or ((n shr 8) and 0xff00u) or (n shr 24)

    companion object {
        const val BURST = 50
        const val BIG = 17 shl 20
        const val GZIP = "H4sIAAAAAAAA/8tIzcnJV8hAkACAiPnlEQAAAA=="
    }
}
