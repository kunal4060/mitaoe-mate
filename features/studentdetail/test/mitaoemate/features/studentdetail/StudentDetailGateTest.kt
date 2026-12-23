package mitaoemate.features.studentdetail

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import mitaoemate.core.ErpDetailSection
import mitaoemate.core.ErpLabelValue
import mitaoemate.core.ErpStudentDetail

class StudentDetailGateTest {
    @Test
    fun demoBundleOnlyForExplicitDemoAccount() {
        // Demo standing, and the DEMO2026 identity named before its
        // standing flips (trimmed, any case).
        assertEquals(
            StudentDetailDataSource.DemoBundle,
            studentDetailDataSource(demoStanding = true, username = null),
        )
        assertEquals(
            StudentDetailDataSource.DemoBundle,
            studentDetailDataSource(demoStanding = false, username = " demo2026 "),
        )
        assertEquals(
            StudentDetailDataSource.DemoBundle,
            studentDetailDataSource(demoStanding = false, username = null, localUser = "DEMO2026"),
        )
        // A real identity anywhere wins over a stale Demo standing:
        // the fictional detail is never shown to a real student.
        assertEquals(
            StudentDetailDataSource.Bridge,
            studentDetailDataSource(demoStanding = true, username = "2026CS101"),
        )
        assertEquals(
            StudentDetailDataSource.Bridge,
            studentDetailDataSource(demoStanding = true, username = "DEMO2026", localUser = "2026CS101"),
        )
        // Signed out / real account: bridge, never demo data.
        assertEquals(
            StudentDetailDataSource.Bridge,
            studentDetailDataSource(demoStanding = false, username = null),
        )
        assertEquals(
            StudentDetailDataSource.Bridge,
            studentDetailDataSource(demoStanding = false, username = "2026CS101"),
        )
    }

    @Test
    fun demoBundleIsInBridgeRecordShapeWithFictionalIdentity() {
        // Same shape the bridge record carries; fetchedAtUnix 0 (never
        // fetched), and the identity is stated fictional in the values
        // themselves — no plausible personal detail to mistake for a
        // real student's record.
        assertEquals(0uL, demoStudentDetail.fetchedAtUnix)
        assertTrue(demoStudentDetail.sections.isNotEmpty())
        assertTrue(
            demoStudentDetail.sections.all { section ->
                section.title.isNotBlank() && section.fields.isNotEmpty()
            },
        )
        val values = demoStudentDetail.sections.flatMap { section ->
            section.fields.map { it.value }
        }
        assertTrue(values.any { it.contains("Demo Student") && it.contains("fictional") })
    }

    @Test
    fun bridgeRecordMapsFieldForField() {
        // Synthetic values only. The mirror is a 1:1 copy: sections,
        // titles, labels and values verbatim in printed order, and
        // nothing beyond what the bridge record carries.
        val record = ErpStudentDetail(
            sections = listOf(
                ErpDetailSection(
                    title = "Student Info",
                    fields = listOf(
                        ErpLabelValue(label = "Name", value = "A Student"),
                        ErpLabelValue(label = "PRN", value = "PRN0001"),
                    ),
                ),
                ErpDetailSection(title = "Address", fields = emptyList()),
            ),
            fetchedAtUnix = 42uL,
        ).toStudentDetailRecord()
        assertEquals(
            StudentDetailRecord(
                sections = listOf(
                    StudentDetailSectionRecord(
                        title = "Student Info",
                        fields = listOf(
                            StudentDetailFieldRecord("Name", "A Student"),
                            StudentDetailFieldRecord("PRN", "PRN0001"),
                        ),
                    ),
                    StudentDetailSectionRecord(title = "Address", fields = emptyList()),
                ),
                fetchedAtUnix = 42uL,
            ),
            record,
        )
    }

    @Test
    fun signedOutAndBlankIdentitiesAreBridge() {
        assertEquals(
            StudentDetailDataSource.Bridge,
            studentDetailDataSource(demoStanding = false, username = "  ", localUser = ""),
        )
        assertEquals(
            StudentDetailDataSource.Bridge,
            studentDetailDataSource(demoStanding = false, username = null, localUser = null),
        )
    }

    @Test
    fun demoIdentityIsTrimmedAndCaseInsensitiveInEitherSlice() {
        assertEquals(
            StudentDetailDataSource.DemoBundle,
            studentDetailDataSource(demoStanding = false, username = "\tDeMo2026\n"),
        )
        assertEquals(
            StudentDetailDataSource.DemoBundle,
            studentDetailDataSource(demoStanding = true, username = "DEMO2026", localUser = "demo2026"),
        )
    }
}
