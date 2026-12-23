package mitaoemate.features.notices

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class NoticesGateTest {
    @Test
    fun demoNoticesAreGatedToDemoAccount() {
        assertTrue(demoNotices.all { it.isDemo })
        assertEquals(demoNotices, demoNotices.visibleNotices(demoAccount = true))
        assertTrue(demoNotices.visibleNotices(demoAccount = false).isEmpty())
        // Demo bundle is bridge-shaped: 9 notices, 3 app-side unread, 2 attachments.
        assertEquals(9, demoNotices.size)
        assertEquals(3, demoNotices.count { it.unread })
        assertEquals(2, demoNotices.count { it.attachment != null })
        val real = demoNotices.first().copy(id = "real", isDemo = false)
        assertEquals(listOf(real), (demoNotices + real).visibleNotices(demoAccount = false))
    }

    @Test
    fun demoAccountPredicateIdentityWinsOverStanding() {
        // Page (source pick) and screens (gate) share this one
        // guarded multi-identity rule (shell/settings AccountIdentity):
        // a real identity in either slice beats a stale Demo standing,
        // so fictional notices never reach a real account; DEMO2026
        // before its standing flips is still the demo account, so its
        // labelled demo notices are not filtered back out; standing
        // decides only when nobody is named (null/blank).
        assertFalse(isDemoAccount(demo = true, username = "student1"))
        assertTrue(isDemoAccount(demo = false, username = "DEMO2026"))
        assertTrue(isDemoAccount(demo = false, username = "demo2026"))
        assertTrue(isDemoAccount(demo = false, username = " DEMO2026 "))
        assertTrue(isDemoAccount(demo = true, username = "DEMO2026"))
        assertTrue(isDemoAccount(demo = true, username = null))
        assertTrue(isDemoAccount(demo = true, username = ""))
        assertTrue(isDemoAccount(demo = true, username = "  "))
        assertFalse(isDemoAccount(demo = false, username = "student1"))
        assertFalse(isDemoAccount(demo = false, username = null))
        assertFalse(isDemoAccount(demo = false, username = ""))
        // LocalUser slice: DEMO2026 named only there (padded) is the
        // demo account before the standing flips, and a blank shell
        // slice judges nothing beside a named demo username.
        assertTrue(isDemoAccount(demo = false, username = null, localUser = " demo2026 "))
        assertTrue(isDemoAccount(demo = false, username = "DEMO2026", localUser = "  "))
        assertTrue(isDemoAccount(demo = true, username = "  ", localUser = null))
        // Any real identity wins: a real LocalUser beats a stale
        // Demo standing and a DEMO2026 account username, and a real
        // account username beats a DEMO2026 LocalUser.
        assertFalse(isDemoAccount(demo = true, username = "DEMO2026", localUser = "student1"))
        assertFalse(isDemoAccount(demo = true, username = null, localUser = " student1 "))
        assertFalse(isDemoAccount(demo = false, username = "DEMO2026", localUser = "student1"))
        assertFalse(isDemoAccount(demo = true, username = "student1", localUser = "DEMO2026"))
        assertFalse(isDemoAccount(demo = false, username = "  ", localUser = null))
    }
}
