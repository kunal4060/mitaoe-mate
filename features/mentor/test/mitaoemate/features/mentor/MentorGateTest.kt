package mitaoemate.features.mentor

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class MentorGateTest {
    @Test
    fun demoBundleOnlyForExplicitDemoAccount() {
        // Demo standing, and the DEMO2026 identity named before its
        // standing flips (trimmed, any case).
        assertEquals(
            MentorDataSource.DemoBundle,
            mentorDataSource(demoStanding = true, username = null),
        )
        assertEquals(
            MentorDataSource.DemoBundle,
            mentorDataSource(demoStanding = false, username = " demo2026 "),
        )
        assertEquals(
            MentorDataSource.DemoBundle,
            mentorDataSource(demoStanding = false, username = null, localUser = "DEMO2026"),
        )
        // A real identity anywhere wins over a stale Demo standing:
        // the fictional mentor is never shown to a real student.
        assertEquals(
            MentorDataSource.Bridge,
            mentorDataSource(demoStanding = true, username = "2026CS101"),
        )
        assertEquals(
            MentorDataSource.Bridge,
            mentorDataSource(demoStanding = true, username = "DEMO2026", localUser = "2026CS101"),
        )
        // Signed out / real account: bridge, never demo data.
        assertEquals(
            MentorDataSource.Bridge,
            mentorDataSource(demoStanding = false, username = null),
        )
        assertEquals(
            MentorDataSource.Bridge,
            mentorDataSource(demoStanding = false, username = "2026CS101"),
        )
    }

    @Test
    fun demoBundleIsInBridgeRecordShapeAndStatedFictional() {
        // Same shape the bridge record carries; fetchedAtUnix 0 (never
        // fetched), and the mentor name is stated fictional in the
        // value itself — no plausible person's name is invented.
        assertEquals(0uL, demoMentor.fetchedAtUnix)
        assertTrue(demoMentor.mentorName!!.contains("fictional"))
        assertTrue(demoMentor.sections.isNotEmpty())
        assertTrue(
            demoMentor.sections.all { section ->
                section.fields.isNotEmpty() &&
                    section.fields.all { it.label.isNotBlank() && it.value.isNotBlank() }
            },
        )
    }

    @Test
    fun signedOutAndBlankIdentitiesAreBridge() {
        assertEquals(
            MentorDataSource.Bridge,
            mentorDataSource(demoStanding = false, username = "  ", localUser = ""),
        )
        assertEquals(
            MentorDataSource.Bridge,
            mentorDataSource(demoStanding = false, username = null, localUser = null),
        )
    }

    @Test
    fun demoIdentityIsTrimmedAndCaseInsensitiveInEitherSlice() {
        assertEquals(
            MentorDataSource.DemoBundle,
            mentorDataSource(demoStanding = false, username = "\tDeMo2026\n"),
        )
        assertEquals(
            MentorDataSource.DemoBundle,
            mentorDataSource(demoStanding = true, username = "DEMO2026", localUser = "demo2026"),
        )
    }
}
