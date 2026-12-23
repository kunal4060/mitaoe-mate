package mitaoemate.features.od

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import mitaoemate.core.ErpLabelValue
import mitaoemate.core.ErpOdRecord
import mitaoemate.core.ErpOdRecords

/**
 * OD bridge switch (OdPage.kt): the real account renders the
 * `ErpOdRecords` bridge record over `PageId.OD_RECORDS`, adapted
 * 1:1; the fictional demo bundle stays on the explicit demo
 * account only (identity first — see OdMathsTest for the gate).
 * Read display only: the adapter carries no apply/submit field and
 * status is copied verbatim, unclassified.
 */
class OdPageTest {
    @Test
    fun adapterCopiesEveryFieldVerbatim() {
        val bridge = ErpOdRecords(
            records = listOf(
                ErpOdRecord(
                    id = "od-1",
                    fromDate = "2026-12-01",
                    toDate = "2026-12-02",
                    reason = "Hackathon",
                    // Unverified vocabulary: copied exactly, never
                    // renamed or bucketed as approved/pending.
                    status = "Forwarded to HOD",
                    extra = listOf(
                        ErpLabelValue(label = "Type", value = "Competition"),
                        ErpLabelValue(label = "Semester", value = "Semester 3"),
                    ),
                ),
                ErpOdRecord(
                    id = null,
                    fromDate = null,
                    toDate = null,
                    reason = null,
                    status = null,
                    extra = emptyList(),
                ),
            ),
            fetchedAtUnix = 1_767_225_600uL,
        )
        val record = bridge.toOdRecordsRecord()
        assertEquals(1_767_225_600uL, record.fetchedAtUnix)
        assertEquals(2, record.records.size)
        assertEquals(
            OdRecord(
                id = "od-1",
                fromDate = "2026-12-01",
                toDate = "2026-12-02",
                reason = "Hackathon",
                status = "Forwarded to HOD",
                extra = listOf(
                    OdExtraField("Type", "Competition"),
                    OdExtraField("Semester", "Semester 3"),
                ),
            ),
            record.records[0],
        )
        // Absent stays absent: nothing is invented for unprinted columns.
        assertEquals(
            OdRecord(
                id = null,
                fromDate = null,
                toDate = null,
                reason = null,
                status = null,
                extra = emptyList(),
            ),
            record.records[1],
        )
    }

    @Test
    fun emptyBridgeRecordStaysEmpty() {
        // A synced page with no records is data ("No OD records in
        // ERP"), never backfilled with the demo bundle.
        val record = ErpOdRecords(records = emptyList(), fetchedAtUnix = 42uL)
            .toOdRecordsRecord()
        assertTrue(record.records.isEmpty())
        assertEquals(42uL, record.fetchedAtUnix)
    }
}
