package mitaoemate.features.wrapped

import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/**
 * The Wrapped badge/share-image gate (DemoDataLabel.kt): guarded
 * multi-identity, trimmed, any real identity wins, standing only
 * when nobody is named in either slice.
 */
class DemoDataLabelTest {
    @Test
    fun namedDemoUsernameIsDemoWhateverTheStanding() {
        // Named before the standing flips to Demo, padded and in any
        // case, in either slice: still labelled fictional.
        assertTrue(wrappedDemoAccount(demoStanding = false, username = "DEMO2026"))
        assertTrue(wrappedDemoAccount(demoStanding = false, username = " demo2026 "))
        assertTrue(wrappedDemoAccount(demoStanding = true, username = "Demo2026"))
        assertTrue(wrappedDemoAccount(demoStanding = false, username = null, localUser = " demo2026 "))
        assertTrue(wrappedDemoAccount(demoStanding = false, username = "DEMO2026", localUser = "  "))
        assertTrue(wrappedDemoAccount(demoStanding = false, username = "  ", localUser = "Demo2026"))
    }

    @Test
    fun anyRealIdentityWinsOverDemoInTheOtherSlice() {
        // A real LocalUser beats a stale Demo standing and a DEMO2026
        // account username, and a real account username beats a
        // DEMO2026 LocalUser: never an unlabelled fictional share for
        // the demo account, never a demo label for a real student.
        assertFalse(wrappedDemoAccount(demoStanding = true, username = "student1"))
        assertFalse(wrappedDemoAccount(demoStanding = true, username = "DEMO2027"))
        assertFalse(wrappedDemoAccount(demoStanding = true, username = "DEMO2026", localUser = "student1"))
        assertFalse(wrappedDemoAccount(demoStanding = true, username = null, localUser = " student1 "))
        assertFalse(wrappedDemoAccount(demoStanding = false, username = "DEMO2026", localUser = "student1"))
        assertFalse(wrappedDemoAccount(demoStanding = true, username = "student1", localUser = "DEMO2026"))
        assertFalse(wrappedDemoAccount(demoStanding = false, username = null, localUser = "DEMO2027"))
    }

    @Test
    fun standingDecidesOnlyWhenNobodyIsNamed() {
        assertTrue(wrappedDemoAccount(demoStanding = true, username = null))
        assertTrue(wrappedDemoAccount(demoStanding = true, username = "  ", localUser = null))
        assertTrue(wrappedDemoAccount(demoStanding = true, username = null, localUser = "  "))
        assertFalse(wrappedDemoAccount(demoStanding = false, username = null))
        assertFalse(wrappedDemoAccount(demoStanding = false, username = ""))
        assertFalse(wrappedDemoAccount(demoStanding = false, username = "  ", localUser = null))
    }
}
