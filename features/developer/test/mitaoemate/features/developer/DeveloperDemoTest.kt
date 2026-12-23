package mitaoemate.features.developer

import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class DeveloperDemoTest {
    @Test
    fun `demo toast wording follows identity first and standing only when nobody is named`() {
        // DEMO2026 in any case, padded or not, is the demo even before its
        // standing flips; a real username is never demo on a stale standing.
        assertTrue(developerDemo("DEMO2026", standingDemo = false))
        assertTrue(developerDemo(" demo2026 ", standingDemo = false))
        assertFalse(developerDemo("student1", standingDemo = true))
        assertFalse(developerDemo("student1", standingDemo = false))
        // Blank/null names nobody, so the standing decides.
        assertTrue(developerDemo("", standingDemo = true))
        assertTrue(developerDemo("   ", standingDemo = true))
        assertTrue(developerDemo(null, standingDemo = true))
        assertFalse(developerDemo(null, standingDemo = false))
    }

    @Test
    fun `demo toast wording judges the LocalUser slice too and any real identity wins`() {
        // DEMO2026 named only in the shell slice, padded or not, is the
        // demo even before its standing flips and with nobody named on
        // the account slice.
        assertTrue(developerDemo(null, standingDemo = false, localUser = "DEMO2026"))
        assertTrue(developerDemo("  ", standingDemo = false, localUser = " demo2026 "))
        assertTrue(developerDemo("DEMO2026", standingDemo = false, localUser = "demo2026"))
        // Any real identity wins: a real LocalUser beats a stale Demo
        // standing and a DEMO2026 account username, and a real account
        // username beats a DEMO2026 LocalUser.
        assertFalse(developerDemo("DEMO2026", standingDemo = true, localUser = "student1"))
        assertFalse(developerDemo(null, standingDemo = true, localUser = " student1 "))
        assertFalse(developerDemo("DEMO2026", standingDemo = false, localUser = "student1"))
        assertFalse(developerDemo("student1", standingDemo = true, localUser = "DEMO2026"))
        assertFalse(developerDemo("DEMO2026", standingDemo = true, localUser = "DEMO2027"))
        // Blank in both slices is transition noise: standing decides.
        assertTrue(developerDemo("", standingDemo = true, localUser = "  "))
        assertFalse(developerDemo("  ", standingDemo = false, localUser = null))
    }
}
