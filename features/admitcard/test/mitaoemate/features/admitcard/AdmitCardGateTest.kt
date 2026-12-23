package mitaoemate.features.admitcard

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class AdmitCardGateTest {
    @Test
    fun demoBundleOnlyForExplicitDemoAccount() {
        // Demo standing, and the DEMO2026 identity named before its
        // standing flips (trimmed, any case).
        assertEquals(
            AdmitCardDataSource.DemoBundle,
            admitCardDataSource(demoStanding = true, username = null),
        )
        assertEquals(
            AdmitCardDataSource.DemoBundle,
            admitCardDataSource(demoStanding = false, username = " demo2026 "),
        )
        assertEquals(
            AdmitCardDataSource.DemoBundle,
            admitCardDataSource(demoStanding = false, username = null, localUser = "DEMO2026"),
        )
        // A real identity anywhere wins over a stale Demo standing:
        // the fictional card is never shown to a real student.
        assertEquals(
            AdmitCardDataSource.Bridge,
            admitCardDataSource(demoStanding = true, username = "2026CS101"),
        )
        assertEquals(
            AdmitCardDataSource.Bridge,
            admitCardDataSource(demoStanding = true, username = "DEMO2026", localUser = "2026CS101"),
        )
        // Signed out / real account: bridge, never demo data.
        assertEquals(
            AdmitCardDataSource.Bridge,
            admitCardDataSource(demoStanding = false, username = null),
        )
        assertEquals(
            AdmitCardDataSource.Bridge,
            admitCardDataSource(demoStanding = false, username = "2026CS101"),
        )
    }

    @Test
    fun demoBundleIsInBridgeRecordShapeWithNoInventedSeat() {
        // Same shape the bridge record carries; fetchedAtUnix 0 (never
        // fetched), and no seat number — the real page prints none.
        assertEquals(0uL, demoAdmitCard.fetchedAtUnix)
        assertTrue(demoAdmitCard.rows.isNotEmpty())
        assertTrue(demoAdmitCard.rows.all { it.seatNo == null && it.courseCode == null })
        assertTrue(
            demoAdmitCard.rows.all { row ->
                row.extra.map { it.label } ==
                    listOf("Session", "Registration Type", "Semester")
            },
        )
    }

    @Test
    fun signedOutAndBlankIdentitiesAreBridge() {
        assertEquals(
            AdmitCardDataSource.Bridge,
            admitCardDataSource(demoStanding = false, username = "  ", localUser = ""),
        )
        assertEquals(
            AdmitCardDataSource.Bridge,
            admitCardDataSource(demoStanding = false, username = null, localUser = null),
        )
    }

    @Test
    fun demoIdentityIsTrimmedAndCaseInsensitiveInEitherSlice() {
        assertEquals(
            AdmitCardDataSource.DemoBundle,
            admitCardDataSource(demoStanding = false, username = "\tDeMo2026\n"),
        )
        assertEquals(
            AdmitCardDataSource.DemoBundle,
            admitCardDataSource(demoStanding = true, username = "DEMO2026", localUser = "demo2026"),
        )
    }
}
