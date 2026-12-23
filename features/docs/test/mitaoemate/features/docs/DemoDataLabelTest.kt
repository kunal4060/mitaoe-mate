package mitaoemate.features.docs

import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class DemoDataLabelTest {
    @Test
    fun namedDemoUsernameIsDemoWhateverTheStanding() {
        // Named before the standing flips to Demo (sign-in transition),
        // padded and in any case: still the demo account, still labelled.
        assertTrue(docsDemoAccount(demoStanding = false, username = "DEMO2026"))
        assertTrue(docsDemoAccount(demoStanding = false, username = " demo2026 "))
        assertTrue(docsDemoAccount(demoStanding = true, username = "Demo2026"))
    }

    @Test
    fun namedRealUsernameIsNeverDemoOnStaleStanding() {
        assertFalse(docsDemoAccount(demoStanding = true, username = "2026CS101"))
        assertFalse(docsDemoAccount(demoStanding = false, username = "2026CS101"))
        assertFalse(docsDemoAccount(demoStanding = true, username = "DEMO2027"))
    }

    @Test
    fun standingDecidesOnlyWhenNobodyIsNamed() {
        assertTrue(docsDemoAccount(demoStanding = true, username = null))
        assertTrue(docsDemoAccount(demoStanding = true, username = "  "))
        assertFalse(docsDemoAccount(demoStanding = false, username = null))
        assertFalse(docsDemoAccount(demoStanding = false, username = ""))
        // Blank in both slices is still nobody named.
        assertTrue(docsDemoAccount(demoStanding = true, username = "  ", localUser = null))
        assertTrue(docsDemoAccount(demoStanding = true, username = null, localUser = "  "))
        assertFalse(docsDemoAccount(demoStanding = false, username = "  ", localUser = null))
    }

    @Test
    fun demoLocalUserIsDemoBeforeStandingFlips() {
        // The shell slice names DEMO2026 (trimmed, any case) while the
        // account slice is still blank or already demo.
        assertTrue(docsDemoAccount(demoStanding = false, username = null, localUser = " demo2026 "))
        assertTrue(docsDemoAccount(demoStanding = false, username = "DEMO2026", localUser = "  "))
        assertTrue(docsDemoAccount(demoStanding = false, username = "  ", localUser = "Demo2026"))
        assertTrue(docsDemoAccount(demoStanding = true, username = " demo2026 ", localUser = "DEMO2026"))
    }

    @Test
    fun anyRealIdentityWinsOverDemoInTheOtherSlice() {
        // Guarded multi-identity: a real LocalUser beats a stale Demo
        // standing and a DEMO2026 account username, and a real account
        // username beats a DEMO2026 LocalUser.
        assertFalse(docsDemoAccount(demoStanding = true, username = "DEMO2026", localUser = "2026CS101"))
        assertFalse(docsDemoAccount(demoStanding = true, username = null, localUser = " 2026CS101 "))
        assertFalse(docsDemoAccount(demoStanding = false, username = "DEMO2026", localUser = "2026CS101"))
        assertFalse(docsDemoAccount(demoStanding = true, username = "2026CS101", localUser = "DEMO2026"))
        assertFalse(docsDemoAccount(demoStanding = false, username = null, localUser = "DEMO2027"))
    }

    @Test
    fun labelWordingIsTruthfulAndClaimsNoUnwiredSync() {
        // Real login/sync exists now, so the label must not claim ERP
        // sync is unwired; and Docs holds no fictional bundle, so it
        // must not call the student's imported files demo data.
        assertTrue(DOCS_DEMO_LABEL_TEXT.startsWith("Demo account"))
        assertFalse("isn't wired" in DOCS_DEMO_LABEL_TEXT)
        assertFalse("not wired" in DOCS_DEMO_LABEL_TEXT)
        assertTrue("not your ERP account" in DOCS_DEMO_LABEL_TEXT)
        assertTrue("your real files, not demo data" in DOCS_DEMO_LABEL_TEXT)
    }
}
