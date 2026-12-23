package mitaoemate.features.placement

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class PlacementGateTest {
    @Test
    fun demoBundleOnlyForExplicitDemoAccount() {
        // Demo standing, and the DEMO2026 identity named before its
        // standing flips (trimmed, any case).
        assertEquals(
            PlacementDataSource.DemoBundle,
            placementDataSource(demoStanding = true, username = null),
        )
        assertEquals(
            PlacementDataSource.DemoBundle,
            placementDataSource(demoStanding = false, username = " demo2026 "),
        )
        assertEquals(
            PlacementDataSource.DemoBundle,
            placementDataSource(demoStanding = false, username = null, localUser = "DEMO2026"),
        )
        // A real identity anywhere wins over a stale Demo standing:
        // fictional drives are never shown to a real student.
        assertEquals(
            PlacementDataSource.Bridge,
            placementDataSource(demoStanding = true, username = "2026CS101"),
        )
        assertEquals(
            PlacementDataSource.Bridge,
            placementDataSource(demoStanding = true, username = "DEMO2026", localUser = "2026CS101"),
        )
        // Signed out / real account: bridge, never demo data.
        assertEquals(
            PlacementDataSource.Bridge,
            placementDataSource(demoStanding = false, username = null),
        )
        assertEquals(
            PlacementDataSource.Bridge,
            placementDataSource(demoStanding = false, username = "2026CS101"),
        )
    }

    @Test
    fun demoBundleIsInBridgeRecordShapeWithFictionalCompanies() {
        // Same shape the bridge record carries; fetchedAtUnix 0 (never
        // fetched), every company named fictional, and salary kept as
        // the verbatim printed text, never a coerced number.
        assertEquals(0uL, demoPlacements.fetchedAtUnix)
        assertTrue(demoPlacements.drives.isNotEmpty())
        assertTrue(
            demoPlacements.drives.all { drive ->
                drive.company.contains("fictional", ignoreCase = true)
            },
        )
        assertEquals("₹6–8 LPA", demoPlacements.drives.first().salary)
        assertTrue(
            demoPlacements.drives.all { drive ->
                drive.salary == null || drive.salary.isNotBlank()
            },
        )
    }

    @Test
    fun signedOutAndBlankIdentitiesAreBridge() {
        assertEquals(
            PlacementDataSource.Bridge,
            placementDataSource(demoStanding = false, username = "  ", localUser = ""),
        )
        assertEquals(
            PlacementDataSource.Bridge,
            placementDataSource(demoStanding = false, username = null, localUser = null),
        )
    }

    @Test
    fun demoIdentityIsTrimmedAndCaseInsensitiveInEitherSlice() {
        assertEquals(
            PlacementDataSource.DemoBundle,
            placementDataSource(demoStanding = false, username = "\tDeMo2026\n"),
        )
        assertEquals(
            PlacementDataSource.DemoBundle,
            placementDataSource(demoStanding = true, username = "DEMO2026", localUser = "demo2026"),
        )
    }
}
