package mitaoemate.ui

import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class SemesterSheetDemoTest {
    @Test
    fun namedDemoUsernameIsDemoWhateverTheStanding() {
        // Named before the standing flips to Demo (sign-in transition),
        // padded and in any case: the sample list stays labelled.
        assertTrue(semesterDemoAccount(demoStanding = false, username = "DEMO2026"))
        assertTrue(semesterDemoAccount(demoStanding = false, username = " demo2026 "))
        assertTrue(semesterDemoAccount(demoStanding = true, username = "Demo2026"))
    }

    @Test
    fun namedRealUsernameIsNeverDemoOnStaleStanding() {
        assertFalse(semesterDemoAccount(demoStanding = true, username = "2026CS101"))
        assertFalse(semesterDemoAccount(demoStanding = false, username = "2026CS101"))
        assertFalse(semesterDemoAccount(demoStanding = true, username = "DEMO2027"))
    }

    @Test
    fun standingDecidesOnlyWhenNobodyIsNamed() {
        assertTrue(semesterDemoAccount(demoStanding = true, username = null))
        assertTrue(semesterDemoAccount(demoStanding = true, username = "  "))
        assertFalse(semesterDemoAccount(demoStanding = false, username = null))
        assertFalse(semesterDemoAccount(demoStanding = false, username = ""))
    }

    @Test
    fun localUserSliceJudgesTooAndAnyRealIdentityWins() {
        // DEMO2026 named only in the shell slice, padded or not, is the
        // demo even before its standing flips and with nobody named on
        // the account slice.
        assertTrue(semesterDemoAccount(demoStanding = false, username = null, localUser = "DEMO2026"))
        assertTrue(semesterDemoAccount(demoStanding = false, username = "  ", localUser = " demo2026 "))
        assertTrue(semesterDemoAccount(demoStanding = false, username = "DEMO2026", localUser = "demo2026"))
        // Any real identity wins: a real LocalUser beats a stale Demo
        // standing and a DEMO2026 account username, and a real account
        // username beats a DEMO2026 LocalUser.
        assertFalse(semesterDemoAccount(demoStanding = true, username = "DEMO2026", localUser = "2026CS101"))
        assertFalse(semesterDemoAccount(demoStanding = true, username = null, localUser = " 2026CS101 "))
        assertFalse(semesterDemoAccount(demoStanding = false, username = "DEMO2026", localUser = "2026CS101"))
        assertFalse(semesterDemoAccount(demoStanding = true, username = "2026CS101", localUser = "DEMO2026"))
        assertFalse(semesterDemoAccount(demoStanding = true, username = "DEMO2026", localUser = "DEMO2027"))
        // Blank in both slices is transition noise: standing decides.
        assertTrue(semesterDemoAccount(demoStanding = true, username = "", localUser = "  "))
        assertFalse(semesterDemoAccount(demoStanding = false, username = "  ", localUser = null))
    }
}
