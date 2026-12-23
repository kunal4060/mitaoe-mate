package mitaoemate.features.settings

import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class AccountIdentityTest {
    @Test
    fun demoIdentityLabelsDemoBeforeStandingFlips() {
        assertTrue(isDemoAccount(standingDemo = false, identities = listOf("DEMO2026")))
        assertTrue(isDemoAccount(standingDemo = false, identities = listOf(null, "demo2026")))
    }

    @Test
    fun paddedDemoIdentityIsStillDemo() {
        // Padding must not turn DEMO2026 into a "real" identity that wins
        // over Demo standing, nor hide it before the standing flips.
        assertTrue(isDemoAccount(standingDemo = false, identities = listOf(" DEMO2026 ")))
        assertTrue(isDemoAccount(standingDemo = true, identities = listOf(" DEMO2026 ")))
        assertTrue(isDemoAccount(standingDemo = false, identities = listOf("\t demo2026 \n")))
        assertTrue(isDemoAccount(standingDemo = false, identities = listOf("   ", " DEMO2026")))
    }

    @Test
    fun paddedRealIdentityStillWinsAndPaddedBlankJudgesNothing() {
        assertFalse(isDemoAccount(standingDemo = true, identities = listOf(" DEMO2026 ", " 24BCE1234 ")))
        assertFalse(isDemoAccount(standingDemo = true, identities = listOf(" 24BCE1234 ")))
        assertTrue(isDemoAccount(standingDemo = true, identities = listOf(null, "   ")))
        assertFalse(isDemoAccount(standingDemo = false, identities = listOf("   ")))
    }

    @Test
    fun standingAloneKeepsDemoLabelBeforeUsernameLands() {
        assertTrue(isDemoAccount(standingDemo = true, identities = listOf(null, "")))
    }

    @Test
    fun realIdentityWinsOverStaleDemoStandingAndStaleDemoIdentity() {
        assertFalse(isDemoAccount(standingDemo = true, identities = listOf("24BCE1234")))
        assertFalse(isDemoAccount(standingDemo = true, identities = listOf("DEMO2026", "24BCE1234")))
        assertFalse(isDemoAccount(standingDemo = false, identities = listOf("DEMO2026", "24BCE1234")))
    }

    // The composable call sites (Settings host rows, background-sync and
    // semester hints) judge [saved account username, LocalUser.current]:
    // the saved username stays in the judgement, LocalUser is only the
    // extra identity, and any real identity among the pair wins.
    @Test
    fun localUserDemoLabelsDemoBeforeSavedAccountNamesIt() {
        assertTrue(isDemoAccount(standingDemo = false, identities = listOf(null, "DEMO2026")))
        assertTrue(isDemoAccount(standingDemo = false, identities = listOf("  ", " demo2026 ")))
    }

    @Test
    fun savedDemoUsernameStillLabelsDemoWhenLocalUserNamesNobody() {
        assertTrue(isDemoAccount(standingDemo = false, identities = listOf("DEMO2026", null)))
        assertTrue(isDemoAccount(standingDemo = true, identities = listOf("DEMO2026", "  ")))
    }

    @Test
    fun anyRealIdentityInSavedAndLocalPairWins() {
        // Shell still naming the demo over a real saved account, and the
        // shell naming the real student over a stale demo saved account:
        // neither may label the real account demo.
        assertFalse(isDemoAccount(standingDemo = true, identities = listOf("24BCE1234", "DEMO2026")))
        assertFalse(isDemoAccount(standingDemo = true, identities = listOf("DEMO2026", "24BCE1234")))
        assertFalse(isDemoAccount(standingDemo = true, identities = listOf(null, "24BCE1234")))
        assertFalse(isDemoAccount(standingDemo = false, identities = listOf("24BCE1234", "DEMO2026")))
    }

    // ProfileHeader judges [saved account username, displayUser,
    // accountUser, LocalUser.current] (the saved username inside
    // isDemoAccount, the rest as extra identities): the live shell
    // identity must count there too, or the header chip said "Demo
    // account" over a real student while the account row, sign-out and
    // host rows — which already pass LocalUser — judged live.
    @Test
    fun liveRealLocalUserWinsOverStaleDemoHeaderIdentities() {
        assertFalse(isDemoAccount(standingDemo = true, identities = listOf("DEMO2026", "DEMO2026", "DEMO2026", "24BCE1234")))
        assertFalse(isDemoAccount(standingDemo = false, identities = listOf("DEMO2026", "DEMO2026", "DEMO2026", " 24BCE1234 ")))
        assertFalse(isDemoAccount(standingDemo = true, identities = listOf(null, null, null, "24BCE1234")))
    }

    @Test
    fun liveDemoLocalUserLabelsDemoWhenHeaderNamesNobodyElse() {
        assertTrue(isDemoAccount(standingDemo = false, identities = listOf(null, null, null, "DEMO2026")))
        assertTrue(isDemoAccount(standingDemo = false, identities = listOf("  ", null, " ", " demo2026 ")))
    }

    @Test
    fun blankLiveLocalUserDoesNotEraseDemoHeaderIdentities() {
        // Guarded multi-identity: a shell naming nobody mid-transition
        // judges nothing, so the demo display/saved identities keep the
        // chip's label instead of flipping to signed-in.
        assertTrue(isDemoAccount(standingDemo = false, identities = listOf("DEMO2026", "DEMO2026", "DEMO2026", null)))
        assertTrue(isDemoAccount(standingDemo = true, identities = listOf("DEMO2026", "DEMO2026", "DEMO2026", "   ")))
    }

    @Test
    fun realHeaderIdentityStillWinsOverLiveDemoLocalUser() {
        // The guard runs both ways, as on the other surfaces: a real
        // saved/displayed identity is never labelled demo just because
        // the shell still names DEMO2026 during a transition.
        assertFalse(isDemoAccount(standingDemo = true, identities = listOf("24BCE1234", "24BCE1234", "24BCE1234", "DEMO2026")))
        assertFalse(isDemoAccount(standingDemo = false, identities = listOf("DEMO2026", "24BCE1234", "DEMO2026", "DEMO2026")))
    }

    @Test
    fun realAccountIsNotDemo() {
        assertFalse(isDemoAccount(standingDemo = false, identities = listOf("24BCE1234")))
        assertFalse(isDemoAccount(standingDemo = false, identities = listOf(null)))
    }
}
