package mitaoemate.features.examregistration

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class ExamRegistrationGateTest {
    @Test
    fun demoBundleOnlyForExplicitDemoAccount() {
        // Demo standing with nobody named, and the DEMO2026 identity
        // named before its standing flips (trimmed, any case) in
        // either slice.
        assertEquals(
            ExamRegistrationDataSource.DemoBundle,
            examRegistrationDataSource(demoStanding = true, username = null),
        )
        assertEquals(
            ExamRegistrationDataSource.DemoBundle,
            examRegistrationDataSource(demoStanding = false, username = " demo2026 "),
        )
        assertEquals(
            ExamRegistrationDataSource.DemoBundle,
            examRegistrationDataSource(
                demoStanding = false,
                username = null,
                localUser = "DEMO2026",
            ),
        )
        // A real identity anywhere wins over a stale Demo standing:
        // the fictional registration is never shown to a real student.
        // In particular a real shell identity (LocalUser) with an
        // unnamed account is Bridge, not the demo bundle.
        assertEquals(
            ExamRegistrationDataSource.Bridge,
            examRegistrationDataSource(demoStanding = true, username = "2026CS101"),
        )
        assertEquals(
            ExamRegistrationDataSource.Bridge,
            examRegistrationDataSource(
                demoStanding = true,
                username = null,
                localUser = "2026CS101",
            ),
        )
        assertEquals(
            ExamRegistrationDataSource.Bridge,
            examRegistrationDataSource(
                demoStanding = true,
                username = "DEMO2026",
                localUser = "2026CS101",
            ),
        )
        // Signed out / real account: bridge, never demo data.
        assertEquals(
            ExamRegistrationDataSource.Bridge,
            examRegistrationDataSource(demoStanding = false, username = null),
        )
        assertEquals(
            ExamRegistrationDataSource.Bridge,
            examRegistrationDataSource(demoStanding = false, username = "2026CS101"),
        )
    }

    @Test
    fun demoBundleIsInBridgeRecordShapeWithVerbatimStatus() {
        // Same shape the bridge record carries; fetchedAtUnix 0
        // (never fetched), statuses verbatim, and the registered
        // count the bridge would derive from them.
        assertEquals(0uL, demoExamRegistration.fetchedAtUnix)
        assertTrue(demoExamRegistration.rows.isNotEmpty())
        assertEquals(
            demoExamRegistration.rows.count {
                it.status?.trim().equals("REGISTERED", ignoreCase = true)
            }.toUInt(),
            demoExamRegistration.registeredCount,
        )
        assertTrue(
            demoExamRegistration.rows.all { row ->
                row.extra.map { it.label } == listOf("Registration Type")
            },
        )
    }

    @Test
    fun signedOutAndBlankIdentitiesFollowStandingOnly() {
        // Blank is transition noise, not a real account: standing
        // decides only when nobody is named in either slice.
        assertEquals(
            ExamRegistrationDataSource.Bridge,
            examRegistrationDataSource(demoStanding = false, username = "  ", localUser = ""),
        )
        assertEquals(
            ExamRegistrationDataSource.DemoBundle,
            examRegistrationDataSource(demoStanding = true, username = "", localUser = "  "),
        )
    }

    @Test
    fun demoIdentityIsTrimmedAndCaseInsensitiveInEitherSlice() {
        assertEquals(
            ExamRegistrationDataSource.DemoBundle,
            examRegistrationDataSource(demoStanding = false, username = "\tDeMo2026\n"),
        )
        // Padded DEMO2026 in the shell slice alone is still demo.
        assertEquals(
            ExamRegistrationDataSource.DemoBundle,
            examRegistrationDataSource(
                demoStanding = false,
                username = null,
                localUser = " demo2026 ",
            ),
        )
        assertEquals(
            ExamRegistrationDataSource.DemoBundle,
            examRegistrationDataSource(
                demoStanding = true,
                username = "DEMO2026",
                localUser = "demo2026",
            ),
        )
    }
}
