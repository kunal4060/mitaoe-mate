package mitaoemate.features.erp

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/**
 * A stored recent is label + safe route only (Rust strips the enc segment
 * before `erp_recent.json`), so reopening one rebases that safe route onto
 * the current menu item's enc segment by label + safe-route suffix. The enc
 * segment is never persisted or logged from Kotlin, and the payment/exam-fee
 * guard judges the rebased page exactly as it judges the menu item itself,
 * while read-only fees stay openable.
 */
class ErpRecentRouteTest {
    // Session-encrypted segment shapes (mixed case with digits, as MasterSoft
    // prints them); two sessions, two spellings of the same page.
    private val enc = "Ab3dEf7Gh9JkLm2Np5Qr8StUvWx"
    private val encNextSession = "Zx9Qw8Er7Ty6Ui5Op4As3Df2Gh"

    @Test
    fun safeRouteStripsTheEncSegmentAndNothingElse() {
        assertEquals("/my-time-table", erpSafeRoute("/$enc/my-time-table"))
        assertEquals("/fees-details", erpSafeRoute("/$encNextSession/fees-details"))
        assertEquals("student/feesDetails", erpSafeRoute("student/$enc/feesDetails"))
        // Query, fragment, matrix parameter and userinfo go too, as in Rust.
        assertEquals("/fees-details", erpSafeRoute("/$enc/fees-details?token=abc#top"))
        assertEquals("/attendance", erpSafeRoute("/$enc/attendance;jsessionid=ABC123"))
        assertEquals(
            "https://mitaoe.mastersofterp.in/fees-details",
            erpSafeRoute("https://user:secret@mitaoe.mastersofterp.in/$enc/fees-details"),
        )
        // A percent-encoded enc segment is the token it opens.
        assertEquals("/fees-details", erpSafeRoute("/%41b3dEf7Gh9JkLm2Np5Qr8StUvWx/fees-details"))
        // A UUID segment is enc material too.
        assertEquals(
            "/fees-details",
            erpSafeRoute("/123e4567-e89b-12d3-a456-426614174000/fees-details"),
        )
        // Route slugs survive verbatim: hyphen/underscore words and camel-case
        // without digits are not token-shaped, however long.
        assertEquals("/student-complete-detail_2026", erpSafeRoute("/student-complete-detail_2026"))
        assertEquals("student/feesDetails", erpSafeRoute("student/feesDetails"))
        assertEquals("/exam-feedback", erpSafeRoute("/exam-feedback"))
        // Nothing but enc material has no safe route to offer or match.
        assertEquals("", erpSafeRoute("/$enc"))
        assertEquals("", erpSafeRoute("/$enc/"))
        // The enc segment never survives into the safe route.
        assertFalse(erpSafeRoute("/$enc/fees-details").contains(enc))
    }

    @Test
    fun recentRebasesOntoTheCurrentMenuItemByLabelAndSafeRoute() {
        val menu = listOf(
            ErpPage("/$encNextSession/my-time-table", "My Time Table", "Academics"),
            ErpPage("/$encNextSession/fees-details", "Fees Details", "Fees"),
            ErpPage("/$encNextSession/fees-receipt", "Fees Receipt", "Fees"),
        )
        // The stored recent from the earlier session, enc stripped.
        val recent = ErpPage("/fees-details", "Fees Details", "Fees")
        assertEquals(menu[1], resolveErpMenuPage(recent, menu))
        // Label spelling the portal varies still matches; the route must too.
        assertEquals(
            menu[1],
            resolveErpMenuPage(ErpPage("/fees-details", "fees  details", ""), menu),
        )
        assertNull(resolveErpMenuPage(ErpPage("/fees-details", "Fees Receipt", "Fees"), menu))
        assertNull(resolveErpMenuPage(ErpPage("/hostel-details", "Fees Details", "Fees"), menu))
        assertNull(resolveErpMenuPage(ErpPage("/fees-details", "", "Fees"), menu))
        assertNull(resolveErpMenuPage(ErpPage("/$enc", "Fees Details", "Fees"), menu))
        // An exact data-url match wins first, byte for byte, even beside a
        // same-label item whose safe route also matches.
        val exact = ErpPage("/$enc/fees-details", "Fees Details", "Fees")
        assertEquals(exact, resolveErpMenuPage(exact, listOf(menu[1], exact)))
        // Same page across sessions, by safe route; different suffix, not.
        assertTrue(erpMenuUrlsSamePage("/$enc/fees-details", "/fees-details"))
        assertTrue(erpMenuUrlsSamePage("/$enc/fees-details", "/$encNextSession/fees-details"))
        assertFalse(erpMenuUrlsSamePage("/$enc/fees-details", "/$encNextSession/fees-receipt"))
        assertFalse(erpMenuUrlsSamePage("/$enc", "/$encNextSession"))
    }

    @Test
    fun benignFeesRebaseAndStayAllowed() {
        // Read-only fees are not a payment page, stored or rebased.
        val recent = ErpPage("/fees-details", "Fees Details", "Fees")
        val menu = listOf(ErpPage("/$enc/fees-details", "Fees Details", "Fees"))
        val resolved = resolveErpMenuPage(recent, menu)
        assertEquals(menu.single(), resolved)
        assertFalse(isBlockedErpPage(recent))
        assertFalse(isBlockedErpPage(resolved!!))
        assertFalse(isPaymentLikeErpMenuUrl(recent.url))
        assertFalse(isPaymentLikeErpMenuUrl(resolved.url))
        // Beside a payment item on a different route, the fees recent is
        // still offered: only the same safe route is the same page.
        val withPayment = menu + ErpPage("/$enc/online-payment", "Online Payment", "Fees")
        assertEquals(
            setOf("/$enc/online-payment"),
            blockedErpPageUrls(withPayment, listOf(recent)),
        )
        assertEquals(
            listOf("/fees-details"),
            (withPayment + recent).withoutBlockedErpPages()
                .map { erpSafeRoute(it.url) }.distinct(),
        )
    }

    @Test
    fun paymentAndExamFeeRecentsStayBlockedAfterRebase() {
        // The exam-fee application, stored as its safe route, is still the
        // exam-fee route; rebasing it onto the menu item changes nothing.
        val examRecent = ErpPage("/apply-for-exam-fees", "Fees Details", "Examination")
        val examMenu = listOf(
            ErpPage("/$enc/apply-for-exam-fees", "Apply for Exam Fees", "Examination"),
        )
        assertTrue(isBlockedErpPage(examRecent))
        assertTrue(isPaymentLikeErpMenuUrl(examRecent.url))
        assertEquals(
            setOf("/$enc/apply-for-exam-fees", "/apply-for-exam-fees"),
            blockedErpPageUrls(examMenu, listOf(examRecent)),
        )
        // A payment item judged by its label alone (opaque route) blocks the
        // innocent recent stored for the same safe route, and the reverse:
        // the enc spelling must not launder it into an offerable recent.
        val paymentMenu = listOf(ErpPage("/$enc/student/content", "Online Payment", "Fees"))
        val innocentRecent = ErpPage("/student/content", "Fees Details", "Fees")
        assertEquals(
            setOf("/$enc/student/content", "/student/content"),
            blockedErpPageUrls(paymentMenu, listOf(innocentRecent)),
        )
        assertTrue((paymentMenu + innocentRecent).withoutBlockedErpPages().isEmpty())
        // And the payment label itself never resolves to an openable page:
        // it is blocked before any rebase is attempted.
        assertTrue(isBlockedErpPage(ErpPage("/student/content", "Online Payment", "Fees")))
        assertTrue(isBlockedErpTitle("Apply for Exam Fees"))
    }

    @Test
    fun waitForMenuScriptRebasesByLabelAndSafeRouteAndJudgesEverySameRouteLink() {
        val wait = ErpScripts.waitForMenu("/fees-details", "1", "Fees Details")
        // The label rides along and the live menu is matched by label +
        // safe-route suffix when no data-url equals the safe route.
        assertTrue(wait.contains("\"Fees Details\""))
        assertTrue(wait.contains("mateSafeRoute(link.getAttribute('data-url') || '') === targetSafe"))
        assertTrue(wait.contains("mateNormLabel(link.textContent) === targetLabel"))
        // Every same-safe-route link is payment-judged, not only the clicked
        // one, route and href included, as the exact-match path judged its links.
        assertTrue(wait.contains("const judged = allLinks.filter"))
        assertTrue(wait.contains("judged.some(link => payName(link)"))
        assertTrue(wait.contains("payRoute(link.getAttribute('data-url'))"))
        assertTrue(wait.contains("payRoute(link.getAttribute('href'))"))
        // The script never reports the matched data-url (enc segment) back:
        // the only bridge result is the request id and found/refused.
        assertTrue(wait.contains("callHandler('erpMenuResult'"))
        assertFalse(wait.contains(enc))
    }
}
