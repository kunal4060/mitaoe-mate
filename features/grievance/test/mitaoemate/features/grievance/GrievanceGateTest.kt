package mitaoemate.features.grievance

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import mitaoemate.core.ErpGrievanceHistory
import mitaoemate.core.ErpLabelValue
import mitaoemate.core.ErpRecordRow

class GrievanceGateTest {
    @Test
    fun demoBundleOnlyForExplicitDemoAccount() {
        // Demo standing, and the DEMO2026 identity named before its
        // standing flips (trimmed, any case).
        assertEquals(
            GrievanceDataSource.DemoBundle,
            grievanceDataSource(demoStanding = true, username = null),
        )
        assertEquals(
            GrievanceDataSource.DemoBundle,
            grievanceDataSource(demoStanding = false, username = " demo2026 "),
        )
        assertEquals(
            GrievanceDataSource.DemoBundle,
            grievanceDataSource(demoStanding = false, username = null, localUser = "DEMO2026"),
        )
        // A real identity anywhere wins over a stale Demo standing:
        // the fictional history is never shown to a real student.
        assertEquals(
            GrievanceDataSource.Bridge,
            grievanceDataSource(demoStanding = true, username = "2026CS101"),
        )
        assertEquals(
            GrievanceDataSource.Bridge,
            grievanceDataSource(demoStanding = true, username = "DEMO2026", localUser = "2026CS101"),
        )
        // Signed out / real account: bridge, never demo data.
        assertEquals(
            GrievanceDataSource.Bridge,
            grievanceDataSource(demoStanding = false, username = null),
        )
        assertEquals(
            GrievanceDataSource.Bridge,
            grievanceDataSource(demoStanding = false, username = "2026CS101"),
        )
    }

    @Test
    fun signedOutAndBlankIdentitiesAreBridge() {
        assertEquals(
            GrievanceDataSource.Bridge,
            grievanceDataSource(demoStanding = false, username = "  ", localUser = ""),
        )
        assertEquals(
            GrievanceDataSource.Bridge,
            grievanceDataSource(demoStanding = false, username = null, localUser = null),
        )
    }

    @Test
    fun demoIdentityIsTrimmedAndCaseInsensitiveInEitherSlice() {
        assertEquals(
            GrievanceDataSource.DemoBundle,
            grievanceDataSource(demoStanding = false, username = "\tDeMo2026\n"),
        )
        assertEquals(
            GrievanceDataSource.DemoBundle,
            grievanceDataSource(demoStanding = true, username = "DEMO2026", localUser = "demo2026"),
        )
    }

    @Test
    fun demoBundleIsInBridgeRecordShapeAndNeverFetched() {
        // Same shape the bridge record carries; fetchedAtUnix 0
        // (demo data was never fetched).
        assertEquals(0uL, demoGrievanceHistory.fetchedAtUnix)
        assertTrue(demoGrievanceHistory.history.isNotEmpty())
        assertTrue(demoGrievanceHistory.history.all { it.fields.isNotEmpty() })
    }

    @Test
    fun adapterCopiesFieldsAndStatusVerbatim() {
        // Status is carried exactly as printed, never classified
        // or mapped; absent status stays absent.
        val record = ErpGrievanceHistory(
            history = listOf(
                ErpRecordRow(
                    fields = listOf(
                        ErpLabelValue(label = "Subject", value = "Mess food quality"),
                        ErpLabelValue(label = "Date", value = "2026-12-01"),
                    ),
                    status = "Pending with HOD",
                ),
                ErpRecordRow(fields = emptyList(), status = null),
            ),
            fetchedAtUnix = 42uL,
        ).toGrievanceRecord()
        assertEquals(
            GrievanceRecord(
                history = listOf(
                    GrievanceRowRecord(
                        fields = listOf(
                            GrievanceField("Subject", "Mess food quality"),
                            GrievanceField("Date", "2026-12-01"),
                        ),
                        status = "Pending with HOD",
                    ),
                    GrievanceRowRecord(fields = emptyList(), status = null),
                ),
                fetchedAtUnix = 42uL,
            ),
            record,
        )
    }

    @Test
    fun emptyHistoryIsLegitimate() {
        // Nothing filed is a real state, not an error: the adapter
        // passes it through for the screen's empty state.
        val record = ErpGrievanceHistory(history = emptyList(), fetchedAtUnix = 7uL)
            .toGrievanceRecord()
        assertTrue(record.history.isEmpty())
        assertEquals(7uL, record.fetchedAtUnix)
    }
}
