package mitaoemate.features.admitcard

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import mitaoemate.core.ErpAdmitCard
import mitaoemate.core.ErpAdmitCardRow
import mitaoemate.core.ErpLabelValue
import mitaoemate.core.PageId

/**
 * Bridge seam (AdmitCardPage.kt): the screen watches
 * `PageId.ADMIT_CARD` and the FFI record copies field for field
 * into the display record — absent optionals stay absent (the
 * real page prints no Seat No or course code column), the
 * download is a flag only, and a synced-but-empty record stays
 * empty for the screen's no-card-yet state.
 */
class AdmitCardPageTest {
    @Test
    fun admitCardPageIdKeepsItsWireTag() {
        // Tag 12 in PageId/PageContent order (after ExamRegistration);
        // renumbering would break the watch's wire identity.
        assertEquals(12, PageId.ADMIT_CARD.value)
    }

    @Test
    fun ffiRecordCopiesFieldForFieldInVerifiedRealShape() {
        // The verified real-page shape: two rows (an earlier and the
        // current semester), Session/Registration Type/Semester
        // verbatim in extra, Course/Exam Type typed, no seat number
        // and no course code printed.
        val ffi = ErpAdmitCard(
            rows = listOf(
                ErpAdmitCardRow(
                    courseCode = null,
                    courseName = "B.Tech Computer Engineering",
                    examName = "End Semester Examination",
                    seatNo = null,
                    extra = listOf(
                        ErpLabelValue(label = "Session", value = "Dec 2025"),
                        ErpLabelValue(label = "Registration Type", value = "Regular"),
                        ErpLabelValue(label = "Semester", value = "Semester I"),
                    ),
                ),
                ErpAdmitCardRow(
                    courseCode = null,
                    courseName = "B.Tech Computer Engineering",
                    examName = "End Semester Examination",
                    seatNo = null,
                    extra = listOf(
                        ErpLabelValue(label = "Session", value = "Dec 2026"),
                        ErpLabelValue(label = "Registration Type", value = "Regular"),
                        ErpLabelValue(label = "Semester", value = "Semester III"),
                    ),
                ),
            ),
            downloadAvailable = true,
            fetchedAtUnix = 42uL,
        )
        val record = ffi.toAdmitCardRecord()
        assertEquals(2, record.rows.size)
        assertTrue(record.downloadAvailable)
        assertEquals(42uL, record.fetchedAtUnix)
        // ERP order kept, extras verbatim under their printed headers.
        assertEquals(
            listOf(
                "Session" to "Dec 2025",
                "Registration Type" to "Regular",
                "Semester" to "Semester I",
            ),
            record.rows[0].extra.map { it.label to it.value },
        )
        assertEquals(
            listOf(
                "Session" to "Dec 2026",
                "Registration Type" to "Regular",
                "Semester" to "Semester III",
            ),
            record.rows[1].extra.map { it.label to it.value },
        )
        // Nothing invented in the copy: no seat, no code.
        assertTrue(record.rows.all { it.seatNo == null && it.courseCode == null })
        assertTrue(record.rows.all { !it.displaySupporting().contains("Seat") })
    }

    @Test
    fun emptyBridgeRecordStaysEmpty() {
        // Synced, no card issued yet: the screen's empty state, not
        // demo rows and not a fabricated card.
        val record = ErpAdmitCard(
            rows = emptyList(),
            downloadAvailable = false,
            fetchedAtUnix = 7uL,
        ).toAdmitCardRecord()
        assertTrue(record.rows.isEmpty())
        assertFalse(record.downloadAvailable)
        assertEquals(7uL, record.fetchedAtUnix)
    }

    @Test
    fun absentRowOptionalsStayAbsent() {
        val record = ErpAdmitCard(
            rows = listOf(
                ErpAdmitCardRow(
                    courseCode = null,
                    courseName = null,
                    examName = null,
                    seatNo = null,
                    extra = emptyList(),
                ),
            ),
            downloadAvailable = false,
            fetchedAtUnix = 0uL,
        ).toAdmitCardRecord()
        val row = record.rows.single()
        assertNull(row.courseCode)
        assertNull(row.courseName)
        assertNull(row.examName)
        assertNull(row.seatNo)
        assertTrue(row.extra.isEmpty())
    }
}
