package mitaoemate.features.login

import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class ChooseSemesterTest {
    @Test
    fun namedUsernameDecidesDemoTrimmedAndAnyCase() {
        // Named demo before the standing flips: labelled demo.
        assertTrue(isDemoAccount("DEMO2026", standingDemo = false))
        assertTrue(isDemoAccount("demo2026", standingDemo = false))
        assertTrue(isDemoAccount("  Demo2026\t", standingDemo = false))
        // A real username on a stale Demo standing is never labelled demo.
        assertFalse(isDemoAccount("student1", standingDemo = true))
        assertFalse(isDemoAccount(" student1 ", standingDemo = true))
    }

    @Test
    fun blankOrMissingUsernameFallsBackToStanding() {
        assertTrue(isDemoAccount(null, standingDemo = true))
        assertTrue(isDemoAccount("", standingDemo = true))
        assertTrue(isDemoAccount("   ", standingDemo = true))
        assertFalse(isDemoAccount(null, standingDemo = false))
        assertFalse(isDemoAccount("", standingDemo = false))
        assertFalse(isDemoAccount("   ", standingDemo = false))
    }

    @Test
    fun localUserSliceJudgesTooAndAnyRealIdentityWins() {
        // DEMO2026 named only in the shell slice, padded or not, is the
        // demo even before its standing flips and with nobody named on
        // the account slice.
        assertTrue(isDemoAccount(null, standingDemo = false, localUser = "DEMO2026"))
        assertTrue(isDemoAccount("  ", standingDemo = false, localUser = " demo2026 "))
        assertTrue(isDemoAccount("DEMO2026", standingDemo = false, localUser = "demo2026"))
        // Any real identity wins: a real LocalUser beats a stale Demo
        // standing and a DEMO2026 account username, and a real account
        // username beats a DEMO2026 LocalUser.
        assertFalse(isDemoAccount("DEMO2026", standingDemo = true, localUser = "student1"))
        assertFalse(isDemoAccount(null, standingDemo = true, localUser = " student1 "))
        assertFalse(isDemoAccount("DEMO2026", standingDemo = false, localUser = "student1"))
        assertFalse(isDemoAccount("student1", standingDemo = true, localUser = "DEMO2026"))
        assertFalse(isDemoAccount("DEMO2026", standingDemo = true, localUser = "DEMO2027"))
        // Blank in both slices is transition noise: standing decides.
        assertTrue(isDemoAccount("", standingDemo = true, localUser = "  "))
        assertFalse(isDemoAccount("  ", standingDemo = false, localUser = null))
    }
}
