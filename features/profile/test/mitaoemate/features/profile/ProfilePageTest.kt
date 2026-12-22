package mitaoemate.features.profile

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull

/**
 * Bridge-switch seam (ProfilePage.kt): demo data only on the
 * explicit demo account, bridge states for everyone else, and
 * absent bridge optionals stay absent in the mirror record.
 */
class ProfilePageTest {
    @Test
    fun demoStandingAndDemoIdentityGetTheDemoBundle() {
        assertEquals(ProfileDataSource.DemoBundle, profileDataSource(demoStanding = true, username = "DEMO2026"))
        // Identity named before the standing flips, padded or not.
        assertEquals(ProfileDataSource.DemoBundle, profileDataSource(demoStanding = false, username = "DEMO2026"))
        assertEquals(ProfileDataSource.DemoBundle, profileDataSource(demoStanding = false, username = " demo2026 "))
    }

    @Test
    fun realAndSignedOutAccountsGetTheBridgeNeverDemo() {
        assertEquals(ProfileDataSource.Bridge, profileDataSource(demoStanding = false, username = "student1"))
        assertEquals(ProfileDataSource.Bridge, profileDataSource(demoStanding = false, username = null))
        assertEquals(ProfileDataSource.Bridge, profileDataSource(demoStanding = false, username = ""))
        assertEquals(ProfileDataSource.Bridge, profileDataSource(demoStanding = false, username = "DEMO2027"))
    }

    @Test
    fun bridgeProblemIsHonestAndNotRetryable() {
        val problem = profileBridgeProblem()
        assertEquals("Profile isn't wired yet", problem.title)
        assertFalse(problem.retryable)
    }

    @Test
    fun absentBridgeOptionalsStayAbsentInTheMirror() {
        val record = ProfileRecord("A Student", null, null, null, null, null, null, null, null, 0uL)
        assertNull(record.prn)
        assertNull(record.displaySubtitle)
        assertNull(record.photoPattern)
    }
}
