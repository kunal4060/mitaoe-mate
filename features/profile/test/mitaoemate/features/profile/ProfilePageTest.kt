package mitaoemate.features.profile

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import mitaoemate.core.ErpPhotoPattern
import mitaoemate.core.ErpPhotoSrcShape
import mitaoemate.core.ErpProfile

/**
 * Bridge seam (ProfilePage.kt): demo data only on the explicit
 * demo account, the bridge record for everyone else, and absent
 * bridge optionals stay absent in the mirror record. Guarded
 * multi-identity: any real identity (account username or the
 * shell's LocalUser) wins, standing only when nobody is named —
 * a real student on a stale Demo standing must get their own ERP
 * profile, never the fictional bundle. The same judgement gates
 * the demo label through ProfileScreen's `isDemo` flag, so
 * fictional data is never unlabelled and real ERP data never
 * wears the label.
 */
class ProfilePageTest {
    @Test
    fun demoStandingAndDemoIdentityGetTheDemoBundle() {
        assertEquals(ProfileDataSource.DemoBundle, profileDataSource(demoStanding = true, username = "DEMO2026"))
        // Identity named before the standing flips, padded or not,
        // in either slice. DemoDataLabel is unconditional and the
        // caller gates it on this judgement (isDemo), so a padded
        // demo identity gets the fictional bundle and its label
        // together, never one without the other.
        assertEquals(ProfileDataSource.DemoBundle, profileDataSource(demoStanding = false, username = "DEMO2026"))
        assertEquals(ProfileDataSource.DemoBundle, profileDataSource(demoStanding = false, username = " demo2026 "))
        assertEquals(
            ProfileDataSource.DemoBundle,
            profileDataSource(demoStanding = false, username = null, localUser = " demo2026 "),
        )
        assertEquals(
            ProfileDataSource.DemoBundle,
            profileDataSource(demoStanding = false, username = "  ", localUser = "DEMO2026"),
        )
        assertEquals(
            ProfileDataSource.DemoBundle,
            profileDataSource(demoStanding = false, username = "DEMO2026", localUser = "  "),
        )
    }

    @Test
    fun realAndSignedOutAccountsGetTheBridgeNeverDemo() {
        assertEquals(ProfileDataSource.Bridge, profileDataSource(demoStanding = false, username = "student1"))
        assertEquals(ProfileDataSource.Bridge, profileDataSource(demoStanding = false, username = null))
        assertEquals(ProfileDataSource.Bridge, profileDataSource(demoStanding = false, username = ""))
        assertEquals(ProfileDataSource.Bridge, profileDataSource(demoStanding = false, username = "DEMO2027"))
        // Identity first: a real username is never demo on a stale
        // Demo standing — the old `demo || DEMO2026` gate handed
        // the fictional profile to exactly this account.
        assertEquals(ProfileDataSource.Bridge, profileDataSource(demoStanding = true, username = "student1"))
        assertEquals(ProfileDataSource.Bridge, profileDataSource(demoStanding = true, username = " student1 "))
        assertEquals(ProfileDataSource.Bridge, profileDataSource(demoStanding = true, username = "DEMO2027"))
        // Guarded multi-identity: a real identity in either slice
        // wins — a real LocalUser beats a stale Demo standing and
        // a DEMO2026 account username, and a real account username
        // beats a DEMO2026 LocalUser.
        assertEquals(
            ProfileDataSource.Bridge,
            profileDataSource(demoStanding = true, username = "DEMO2026", localUser = "student1"),
        )
        assertEquals(
            ProfileDataSource.Bridge,
            profileDataSource(demoStanding = true, username = null, localUser = " student1 "),
        )
        assertEquals(
            ProfileDataSource.Bridge,
            profileDataSource(demoStanding = false, username = "DEMO2026", localUser = "student1"),
        )
        assertEquals(
            ProfileDataSource.Bridge,
            profileDataSource(demoStanding = true, username = "student1", localUser = "DEMO2026"),
        )
    }

    @Test
    fun standingDecidesOnlyWhenNobodyIsNamed() {
        // Null/blank is transition noise, not a real account: the
        // Demo standing still gets its labelled bundle, and a
        // non-demo standing stays on the bridge.
        assertEquals(ProfileDataSource.DemoBundle, profileDataSource(demoStanding = true, username = null))
        assertEquals(ProfileDataSource.DemoBundle, profileDataSource(demoStanding = true, username = ""))
        assertEquals(ProfileDataSource.DemoBundle, profileDataSource(demoStanding = true, username = "  "))
        assertEquals(
            ProfileDataSource.DemoBundle,
            profileDataSource(demoStanding = true, username = "  ", localUser = null),
        )
        assertEquals(
            ProfileDataSource.DemoBundle,
            profileDataSource(demoStanding = true, username = null, localUser = "   "),
        )
        assertEquals(ProfileDataSource.Bridge, profileDataSource(demoStanding = false, username = "  "))
        assertEquals(
            ProfileDataSource.Bridge,
            profileDataSource(demoStanding = false, username = null, localUser = "  "),
        )
    }

    @Test
    fun erpPhotoOnlyAppliesToTheSameRealAccount() {
        assertTrue(erpPhotoApplies("student1", "student1", demo = false))
        assertTrue(erpPhotoApplies("Student1", " student1 ", demo = false))
        // Another student, signed out, demo standing and the demo
        // identity all refuse: never another account's photo.
        assertFalse(erpPhotoApplies("student1", "student2", demo = false))
        assertFalse(erpPhotoApplies("student1", null, demo = false))
        assertFalse(erpPhotoApplies(null, "student1", demo = false))
        assertFalse(erpPhotoApplies("student1", "student1", demo = true))
        assertFalse(erpPhotoApplies("DEMO2026", "DEMO2026", demo = false))
        assertFalse(erpPhotoApplies("student1", "DEMO2026", demo = false))
        assertFalse(erpPhotoApplies("", "", demo = false))
        assertFalse(erpPhotoApplies("student1", "   ", demo = false))
        assertFalse(erpPhotoApplies("   ", "student1", demo = false))
    }

    @Test
    fun erpPhotoAutoAppliesOnlyIntoAnEmptyAvatarSlot() {
        assertTrue(erpPhotoAutoApplies("student1", "student1", demo = false, hasAvatar = false))
        // A picked photo is never overwritten automatically.
        assertFalse(erpPhotoAutoApplies("student1", "student1", demo = false, hasAvatar = true))
        assertFalse(erpPhotoAutoApplies("student1", "student2", demo = false, hasAvatar = false))
        assertFalse(erpPhotoAutoApplies("student1", "student1", demo = true, hasAvatar = false))
    }

    @Test
    fun bridgeRecordMapsFieldForFieldWithMetadataOnlyPhoto() {
        // Synthetic values only. The mirror carries the redacted
        // subset exactly: identity, enrolment, photo-pattern
        // metadata — no contact field exists on either side.
        val record = ErpProfile(
            name = "A Student",
            prn = "PRN0001",
            programme = "B.Tech",
            branch = "Computer Engineering",
            semester = "Semester 3",
            division = "A",
            batch = "B1",
            displaySubtitle = "B.Tech · Computer Engineering",
            photoPattern = ErpPhotoPattern(
                srcShape = ErpPhotoSrcShape.SAME_ORIGIN_PATH,
                srcHasQuery = true,
                altPresent = true,
                titlePresent = false,
                width = 120u,
                height = 150u,
            ),
            fetchedAtUnix = 42uL,
        ).toProfileRecord()
        assertEquals("A Student", record.name)
        assertEquals("PRN0001", record.prn)
        assertEquals("B.Tech", record.programme)
        assertEquals("Computer Engineering", record.branch)
        assertEquals("Semester 3", record.semester)
        assertEquals("A", record.division)
        assertEquals("B1", record.batch)
        assertEquals("B.Tech · Computer Engineering", record.displaySubtitle)
        assertEquals(42uL, record.fetchedAtUnix)
        val pattern = record.photoPattern
        assertEquals("SAME_ORIGIN_PATH", pattern?.srcShape)
        assertEquals(true, pattern?.srcHasQuery)
        assertEquals(true, pattern?.altPresent)
        assertEquals(false, pattern?.titlePresent)
        assertEquals(120u, pattern?.width)
        assertEquals(150u, pattern?.height)
    }

    @Test
    fun absentPhotoPatternStaysAbsentInTheMirror() {
        val record = ErpProfile(
            name = "A Student",
            prn = null,
            programme = null,
            branch = null,
            semester = null,
            division = null,
            batch = null,
            displaySubtitle = null,
            photoPattern = null,
            fetchedAtUnix = 0uL,
        ).toProfileRecord()
        assertNull(record.photoPattern)
        assertNull(record.prn)
        assertNull(record.displaySubtitle)
    }

    @Test
    fun absentBridgeOptionalsStayAbsentInTheMirror() {
        val record = ProfileRecord("A Student", null, null, null, null, null, null, null, null, 0uL)
        assertNull(record.prn)
        assertNull(record.displaySubtitle)
        assertNull(record.photoPattern)
    }
}
