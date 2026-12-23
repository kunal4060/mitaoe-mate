package mitaoemate.features.fees

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

/**
 * Fees bridge switch (FeesPage.kt): fictional demo figures only on
 * the explicit demo account, the bridge record for everyone else.
 * Identity first: any real identity named in either slice
 * (account username or the shell's LocalUser) wins, standing
 * only when nobody is named — a real identity on a stale Demo
 * standing must get its own ERP fees,
 * never the fictional bundle. Fees stay read-only either way: no
 * pay action exists on either source.
 */
class FeesPageTest {
    @Test
    fun demoStandingAndDemoIdentityGetTheDemoBundle() {
        assertEquals(FeesDataSource.DemoBundle, feesDataSource(demoStanding = true, username = "DEMO2026"))
        // Identity named before the standing flips, padded or not,
        // in either slice. DemoDataLabel is unconditional and the
        // caller gates it on this judgement via FeesData.isDemo,
        // so a padded demo identity gets the fictional figures
        // and their label together, never one without the other.
        assertEquals(FeesDataSource.DemoBundle, feesDataSource(demoStanding = false, username = "DEMO2026"))
        assertEquals(FeesDataSource.DemoBundle, feesDataSource(demoStanding = false, username = " demo2026 "))
        assertEquals(
            FeesDataSource.DemoBundle,
            feesDataSource(demoStanding = false, username = null, localUser = " demo2026 "),
        )
        assertEquals(
            FeesDataSource.DemoBundle,
            feesDataSource(demoStanding = false, username = "DEMO2026", localUser = "  "),
        )
        assertEquals(
            FeesDataSource.DemoBundle,
            feesDataSource(demoStanding = true, username = " demo2026 ", localUser = "Demo2026"),
        )
    }

    @Test
    fun realAndSignedOutAccountsGetTheBridgeNeverDemo() {
        assertEquals(FeesDataSource.Bridge, feesDataSource(demoStanding = false, username = "student1"))
        assertEquals(FeesDataSource.Bridge, feesDataSource(demoStanding = false, username = null))
        assertEquals(FeesDataSource.Bridge, feesDataSource(demoStanding = false, username = ""))
        assertEquals(FeesDataSource.Bridge, feesDataSource(demoStanding = false, username = "DEMO2027"))
        // Identity first: a real username is never demo on a stale
        // Demo standing — the old `demo || DEMO2026` gate handed
        // fictional fees to exactly this account.
        assertEquals(FeesDataSource.Bridge, feesDataSource(demoStanding = true, username = "student1"))
        assertEquals(FeesDataSource.Bridge, feesDataSource(demoStanding = true, username = " student1 "))
        assertEquals(FeesDataSource.Bridge, feesDataSource(demoStanding = true, username = "DEMO2027"))
        // Guarded multi-identity: a real identity in either slice
        // wins — a real LocalUser beats a stale Demo standing and
        // a DEMO2026 account username, and a real account username
        // beats a DEMO2026 LocalUser.
        assertEquals(
            FeesDataSource.Bridge,
            feesDataSource(demoStanding = true, username = "DEMO2026", localUser = "student1"),
        )
        assertEquals(
            FeesDataSource.Bridge,
            feesDataSource(demoStanding = true, username = null, localUser = " student1 "),
        )
        assertEquals(
            FeesDataSource.Bridge,
            feesDataSource(demoStanding = false, username = "DEMO2026", localUser = "student1"),
        )
        assertEquals(
            FeesDataSource.Bridge,
            feesDataSource(demoStanding = true, username = "student1", localUser = "DEMO2026"),
        )
        assertEquals(
            FeesDataSource.Bridge,
            feesDataSource(demoStanding = true, username = null, localUser = "DEMO2027"),
        )
    }

    @Test
    fun standingDecidesOnlyWhenNobodyIsNamed() {
        // Null/blank is transition noise, not a real account: the
        // Demo standing still gets its labelled bundle, and a
        // non-demo standing stays on the bridge.
        assertEquals(FeesDataSource.DemoBundle, feesDataSource(demoStanding = true, username = null))
        assertEquals(FeesDataSource.DemoBundle, feesDataSource(demoStanding = true, username = ""))
        assertEquals(FeesDataSource.DemoBundle, feesDataSource(demoStanding = true, username = "  "))
        assertEquals(FeesDataSource.Bridge, feesDataSource(demoStanding = false, username = "  "))
        // Both slices unnamed: standing alone decides.
        assertEquals(
            FeesDataSource.DemoBundle,
            feesDataSource(demoStanding = true, username = "  ", localUser = null),
        )
        assertEquals(
            FeesDataSource.Bridge,
            feesDataSource(demoStanding = false, username = null, localUser = "  "),
        )
    }

    @Test
    fun demoLabelFollowsTheSameJudgementAsTheDataSource() {
        // The bundle FeesPage renders for DemoBundle carries
        // isDemo = true, which is what FeesScreen gates the demo
        // label (and demo footer) on; the bridge record is built
        // with isDemo = false in the same when. One judgement
        // (account username and LocalUser together), so fictional
        // figures are never unlabelled and real ERP figures never
        // wear the demo label.
        assertTrue(demoFees.isDemo)
    }
}
