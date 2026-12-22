package mitaoemate.data

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.runBlocking

class DocsCookieTest {
    private val cookie = "JSESSIONID=x"

    @Test
    fun `cookie is kept only for https on the ERP host`() {
        assertEquals(cookie, erpCookieFor("https://mitaoe.mastersofterp.in/vtop/downloadPdf/1", cookie))
        assertEquals(cookie, erpCookieFor("HTTPS://MITAOE.MASTERSOFTERP.IN:443/vtop/content", cookie))
        assertEquals(cookie, erpCookieFor("https://mitaoe.mastersofterp.in./vtop/content", cookie))
    }

    @Test
    fun `cookie is stripped for every other destination`() {
        val stripped = listOf(
            "https://evil.example/vtop/downloadPdf/1",
            // The legacy VIT-AP host must never receive the MITAOE session.
            "https://vtop.vitap.ac.in/vtop/content",
            "https://sub.mitaoe.mastersofterp.in/vtop/content",
            "https://mitaoe.mastersofterp.in.evil.example/vtop/content",
            "https://mitaoe.mastersofterp.in@evil.example/vtop/content",
            "https://user@mitaoe.mastersofterp.in/vtop/content",
            "https://mitaoe.mastersofterp.in:8443/vtop/content",
            "http://mitaoe.mastersofterp.in/vtop/content",
            "//mitaoe.mastersofterp.in/vtop/content",
            "https:mitaoe.mastersofterp.in/vtop/content",
            // Spaces/controls are stripped or trimmed by some URL parsers, not others:
            // the gate fails closed on a spelling it cannot judge exactly.
            "https://mitaoe.mastersofterp.in/vtop/con tent",
            "https://mitaoe.mastersofterp.in\t@evil.example/vtop/content",
            " https://mitaoe.mastersofterp.in/vtop/content",
            // A percent-encoded authority is judged by some parsers as the
            // decoded host; the gate fails closed instead of guessing.
            "https://%6ditaoe.mastersofterp.in/vtop/content",
            "not a url",
            "",
        )
        stripped.forEach { assertNull(erpCookieFor(it, cookie), it) }
        assertNull(erpCookieFor("https://mitaoe.mastersofterp.in/vtop/content", ""))
        // A cookie value carrying a control character could split the header.
        assertNull(erpCookieFor("https://mitaoe.mastersofterp.in/vtop/content", "JSESSIONID=x\r\nInjected: y"))
        assertNull(erpCookieFor("https://mitaoe.mastersofterp.in/vtop/content", "JSESSIONID=x\u007f"))
        // C1 controls are header controls too, in the cookie and in the URL.
        assertNull(erpCookieFor("https://mitaoe.mastersofterp.in/vtop/content", "JSESSIONID=x\u0085"))
        assertNull(erpCookieFor("https://mitaoe.mastersofterp.in/vtop/con\u0085tent", cookie))
    }

    @Test
    fun `referer is latched to an ERP start and re-gated at every hop`() {
        val erp = "https://mitaoe.mastersofterp.in"
        val referer = "$erp/vtop/content"
        assertEquals(referer, erpRefererFor("$erp/download", "$erp/file.pdf", referer))
        // A hop off ERP — another host, a sibling, plain http — carries no referer.
        assertNull(erpRefererFor("$erp/download", "https://storage.example/file.pdf", referer))
        assertNull(erpRefererFor("$erp/download", "https://sub.mitaoe.mastersofterp.in/file.pdf", referer))
        assertNull(erpRefererFor("$erp/download", "http://mitaoe.mastersofterp.in/file.pdf", referer))
        // A download starting off ERP never presents the referer by redirecting onto it.
        assertNull(erpRefererFor("https://evil.example/start", "$erp/file.pdf", referer))
        assertNull(erpRefererFor("$erp/download", "$erp/file.pdf", null))
        // The referer itself must be ERP's: a foreign or header-splitting one never rides.
        assertNull(erpRefererFor("$erp/download", "$erp/file.pdf", "https://evil.example/page?token=1"))
        assertNull(erpRefererFor("$erp/download", "$erp/file.pdf", "http://mitaoe.mastersofterp.in/vtop/content"))
        assertNull(erpRefererFor("$erp/download", "$erp/file.pdf", "$erp/vtop/content\r\nInjected: y"))
        // The gate strips the query/fragment itself: ERP tokens live there, and
        // a caller that forgot to strip must not send them as a header.
        assertEquals(referer, erpRefererFor("$erp/download", "$erp/file.pdf", "$referer?token=1#frag"))
        // Userinfo in the referer is not ERP's spelling either.
        assertNull(erpRefererFor("$erp/download", "$erp/file.pdf", "https://user@mitaoe.mastersofterp.in/vtop/content"))
    }

    @Test
    fun `redirect resolution keeps relative targets on the answering host`() {
        val erp = "https://mitaoe.mastersofterp.in"
        val base = "$erp/a/b/download?token=1"
        // A :// inside a relative path/query is data, not a new authority.
        assertEquals("$erp/download?next=https://storage.example/f", resolveRedirect(base, "/download?next=https://storage.example/f"))
        assertEquals("$erp/a/b/file?next=https://storage.example/f", resolveRedirect(base, "file?next=https://storage.example/f"))
        // Absolute and scheme-relative targets still leave the host.
        assertEquals("https://storage.example/f", resolveRedirect(base, "https://storage.example/f"))
        assertEquals("https://storage.example/f", resolveRedirect(base, "//storage.example/f"))
        assertEquals("https:evil.example/f", resolveRedirect(base, "https:evil.example/f"))
        // Dot segments resolve here, so gates judge the path actually fetched.
        assertEquals("$erp/a/other.pdf", resolveRedirect(base, "../other.pdf"))
        assertEquals("$erp/a/b/other.pdf", resolveRedirect(base, "./other.pdf"))
        assertEquals("$erp/a/", resolveRedirect(base, ".."))
        assertEquals("$erp/x.pdf", resolveRedirect(base, "/a/../x.pdf"))
        // Backslash spellings resolve as the slashes a WHATWG-style parser or a
        // normalizing server reads: /\evil and \\evil leave the host (so the
        // cookie gate strips the session), ..\ climbs, and a backslash in the
        // query is data and rides untouched.
        assertEquals("https://evil.example/file.pdf", resolveRedirect(base, "/\\evil.example/file.pdf"))
        assertEquals("https://evil.example/file.pdf", resolveRedirect(base, "\\\\evil.example\\file.pdf"))
        assertEquals("https://evil.example/file.pdf", resolveRedirect(base, "\\/evil.example/file.pdf"))
        assertEquals("$erp/a/other.pdf", resolveRedirect(base, "..\\other.pdf"))
        assertEquals("$erp/a/b/file?next=a\\b", resolveRedirect(base, "file?next=a\\b"))
        // Query-only and fragment-only targets keep the answering path (and query).
        assertEquals("$erp/a/b/download?token=2", resolveRedirect(base, "?token=2"))
        assertEquals(base, resolveRedirect(base, "#frag"))
        assertEquals("$erp/a/b/file.pdf", resolveRedirect(base, "file.pdf#frag"))
    }

    /** [fetchDoc] over a scripted transport: each hop's URL to the cookie it was sent with. */
    private fun fetch(start: String, hops: Map<String, DocHop>): Pair<Int, List<Pair<String, String?>>> {
        val sent = mutableListOf<Pair<String, String?>>()
        val status = runBlocking {
            fetchDoc(start, cookie) { url, sentCookie ->
                sent += url to sentCookie
                hops[url] ?: DocHop(200, null)
            }
        }
        return status to sent
    }

    @Test
    fun `cookie does not survive a cross-host redirect`() {
        val (status, sent) = fetch(
            "https://mitaoe.mastersofterp.in/vtop/downloadPdf/1",
            mapOf("https://mitaoe.mastersofterp.in/vtop/downloadPdf/1" to DocHop(302, "https://storage.example/file.pdf")),
        )
        assertEquals(200, status)
        assertEquals(
            listOf("https://mitaoe.mastersofterp.in/vtop/downloadPdf/1" to cookie, "https://storage.example/file.pdf" to null),
            sent,
        )
    }

    @Test
    fun `cookie is re-gated at every hop`() {
        val erp = "https://mitaoe.mastersofterp.in"
        val (_, sent) = fetch(
            "$erp/a",
            mapOf(
                "$erp/a" to DocHop(302, "/b"),
                "$erp/b" to DocHop(302, "http://mitaoe.mastersofterp.in/c"),
                "http://mitaoe.mastersofterp.in/c" to DocHop(302, "$erp/d"),
            ),
        )
        assertEquals(
            listOf("$erp/a" to cookie, "$erp/b" to cookie, "http://mitaoe.mastersofterp.in/c" to null, "$erp/d" to cookie),
            sent,
        )
    }

    @Test
    fun `a relative redirect naming another host in its query stays on ERP with the cookie`() {
        val erp = "https://mitaoe.mastersofterp.in"
        val (_, sent) = fetch(
            "$erp/download",
            mapOf("$erp/download" to DocHop(302, "/file?next=https://storage.example/f")),
        )
        assertEquals(
            listOf("$erp/download" to cookie, "$erp/file?next=https://storage.example/f" to cookie),
            sent,
        )
    }

    @Test
    fun `a download starting off ERP never gains the cookie by redirecting onto it`() {
        val (_, sent) = fetch(
            "https://evil.example/start",
            mapOf("https://evil.example/start" to DocHop(302, "https://mitaoe.mastersofterp.in/vtop/content")),
        )
        assertEquals(listOf("https://evil.example/start" to null, "https://mitaoe.mastersofterp.in/vtop/content" to null), sent)
    }

    @Test
    fun `a payment-like hop is refused unfetched, starting link or redirect`() {
        // Payment is permanently out, downloads included: neither the starting
        // link nor a redirect onto a gateway/pay path is ever sent.
        for (start in listOf(
            "https://mitaoe.mastersofterp.in/onlinepayment",
            "http://example.com/checkout/session",
            "https://example.com/%2570ayment",
        )) {
            var sent = 0
            // The blocked type here too, not just on a redirect: the caller
            // distinguishes "payment blocked" from "download failed" on it.
            assertFailsWith<DocDownloadBlockedException> {
                runBlocking { fetchDoc(start, cookie) { _, _ -> sent++; DocHop(200, null) } }
            }
            assertEquals(0, sent, start)
        }
        val erp = "https://mitaoe.mastersofterp.in"
        var sent = 0
        // The blocked type, not a plain failure: the ERP WebView caller tells
        // the student payment is blocked on exactly this exception, and a
        // generic IllegalStateException read as "download failed, try again".
        assertFailsWith<DocDownloadBlockedException> {
            runBlocking {
                fetchDoc("$erp/download", cookie) { url, _ ->
                    sent++
                    if (url == "$erp/download") DocHop(302, "https://securepg.hdfcbank.com/payment")
                    else DocHop(200, null)
                }
            }
        }
        assertEquals(1, sent)
        assertTrue(isPaymentLikeDocHop("https://example.com/feepay"))
        // A pay route named only in the query tail is refused unfetched too;
        // an opaque token segment merely containing a gateway name is not.
        assertTrue(isPaymentLikeDocHop("https://mitaoe.mastersofterp.in/download?next=/payonline"))
        assertTrue(isPaymentLikeDocHop("https://example.com/download?next=/paynow"))
        assertFalse(isPaymentLikeDocHop("https://mitaoe.mastersofterp.in/download?token=xrazorpayx"))
        // A backslash must not hide the payment word in what a slash-splitting
        // parse reads as userinfo: a parser treating \ as / fetches the
        // /payment@… route on ERP itself.
        assertTrue(isPaymentLikeDocHop("https://mitaoe.mastersofterp.in\\payment@evil.example/file.pdf"))
        assertTrue(isPaymentLikeDocHop("https:\\\\evil.example\\payment"))
        // The other WHATWG normalizations a transport applies before fetching
        // must not hide the word either: tab/CR/LF are stripped anywhere in the
        // URL (path and query tail alike), and the host is percent-decoded and
        // IDNA-mapped, so each of these fetches the payment route/host its raw
        // spelling splits or encodes away.
        assertTrue(isPaymentLikeDocHop("https://example.com/gate\tway"))
        assertTrue(isPaymentLikeDocHop("https://example.com/download?next=/gate\tway"))
        assertTrue(isPaymentLikeDocHop("https://%70ayment.example/file.pdf"))
        assertTrue(isPaymentLikeDocHop("https://securepg%2ehdfcbank.com/file.pdf"))
        assertTrue(isPaymentLikeDocHop("https://ｐayment.example/file.pdf"))
    }

    @Test
    fun `cookie does not ride a backslash scheme-relative redirect`() {
        // /\evil.example is scheme-relative to a parser that treats \ as /;
        // resolving it as an ERP path would send the session cross-host.
        val erp = "https://mitaoe.mastersofterp.in"
        val (_, sent) = fetch(
            "$erp/download",
            mapOf("$erp/download" to DocHop(302, "/\\evil.example/file.pdf")),
        )
        assertEquals(listOf("$erp/download" to cookie, "https://evil.example/file.pdf" to null), sent)
    }

    @Test
    fun `a non-web hop is refused unfetched, starting link or redirect`() {
        // Only http/https hops are ever sent: a redirect onto file:/intent:
        // (or such a starting link) must not reach the transport at all.
        val erp = "https://mitaoe.mastersofterp.in"
        for (target in listOf("file:///etc/passwd", "intent://scan/#Intent;scheme=zxing;end", "content://docs/1")) {
            var sent = 0
            assertFailsWith<DocDownloadBlockedException>(target) {
                runBlocking {
                    fetchDoc("$erp/download", cookie) { url, _ ->
                        sent++
                        if (url == "$erp/download") DocHop(302, target) else DocHop(200, null)
                    }
                }
            }
            assertEquals(1, sent, target)
        }
        var sent = 0
        assertFailsWith<DocDownloadBlockedException> {
            runBlocking { fetchDoc("file:///etc/passwd", cookie) { _, _ -> sent++; DocHop(200, null) } }
        }
        assertEquals(0, sent)
    }

    @Test
    fun `only redirect statuses are followed`() {
        val erp = "https://mitaoe.mastersofterp.in"
        val (followed, followedSent) = fetch(
            "$erp/a",
            mapOf("$erp/a" to DocHop(303, "/b"), "$erp/b" to DocHop(307, "/c")),
        )
        assertEquals(200, followed)
        assertEquals(listOf("$erp/a", "$erp/b", "$erp/c"), followedSent.map { it.first })
        // 308 is a redirect too (the permanent 307).
        val (permanent, permanentSent) = fetch("$erp/a", mapOf("$erp/a" to DocHop(308, "/b")))
        assertEquals(200, permanent)
        assertEquals(listOf("$erp/a", "$erp/b"), permanentSent.map { it.first })
        // A blank Location is no location: the 302 stands as the final answer.
        val (blank, blankSent) = fetch("$erp/a", mapOf("$erp/a" to DocHop(302, "  ")))
        assertEquals(302, blank)
        assertEquals(1, blankSent.size)
        // A 304 carrying a Location is a final answer, not a hop to chase.
        val (final, finalSent) = fetch("$erp/a", mapOf("$erp/a" to DocHop(304, "/b")))
        assertEquals(304, final)
        assertEquals(1, finalSent.size)
    }

    @Test
    fun `redirects stop at the cap and without a location`() {
        val loop = "https://mitaoe.mastersofterp.in/loop"
        val (status, sent) = fetch(loop, mapOf(loop to DocHop(302, loop)))
        assertEquals(302, status)
        assertEquals(11, sent.size)
        val (bare, bareSent) = fetch(loop, mapOf(loop to DocHop(302, null)))
        assertEquals(302, bare)
        assertEquals(1, bareSent.size)
    }
}
