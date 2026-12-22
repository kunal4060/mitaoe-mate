package mitaoemate.features.write

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class WriteActionHubTest {
    @Test
    fun everyActionIsCapturePendingAndCannotOpenOrSubmit() {
        assertTrue(writeActionCatalog.isNotEmpty())
        for (action in writeActionCatalog) {
            assertEquals(
                WriteActionAvailability.FormCapturePending,
                action.availability,
                action.id,
            )
            assertFalse(action.canOpen, action.id)
            assertFalse(action.canSubmit, action.id)
            assertEquals(WRITE_CAPTURE_PENDING_CHIP, action.stateLabel, action.id)
            assertTrue(action.stateNote.contains("form capture pending"), action.id)
            assertTrue(action.stateNote.contains(action.menuPath), action.id)
        }
    }

    @Test
    fun catalogCoversTheKnownWriteActions() {
        // Verbatim menu labels from the real-structure recon; a
        // dropped action is a hub that silently hides a submit path.
        val labels = writeActionCatalog.map { it.menuLabel }.toSet()
        for (expected in listOf(
            "OD Apply by Student",
            "Hostel Leave Apply",
            "Feedback Submission",
            "Student Course Feedback",
            "Transaction",
            "Apply for Bonafide Certificate",
            "Document Upload",
            "Assignment Upload",
            "Apply for Scholarship",
            "Scholarship Registration",
            "Apply for Branch Change",
            "Student Elective Registration",
            "Student Course Registration",
            "Improvement Exam Registration",
        )) {
            assertTrue(expected in labels, expected)
        }
        assertEquals(14, writeActionCatalog.size)
        assertEquals(
            writeActionCatalog.size,
            writeActionCatalog.map { it.id }.toSet().size,
        )
    }

    @Test
    fun paymentActionsAreAbsentEntirely() {
        // Not disabled rows — no entry exists a payment label could
        // bind to, in title, menu label or id.
        for (action in writeActionCatalog) {
            assertFalse(isExcludedPaymentLabel(action.title), action.id)
            assertFalse(isExcludedPaymentLabel(action.menuLabel), action.id)
            assertFalse(isExcludedPaymentLabel(action.id.replace('-', ' ')), action.id)
        }
        val rendered = writeActionCatalog.flatMap {
            listOf(it.title, it.menuLabel, it.stateNote)
        }.joinToString(" ").lowercase()
        assertFalse("exam fees" in rendered)
        assertFalse("online payment" in rendered)
        assertFalse("payment history" in rendered)
    }

    @Test
    fun paymentLabelMatcherFailsClosed() {
        for (label in listOf(
            "Apply for Exam Fees",
            "apply  for   exam fees",
            "APPLY FOR EXAM FEES!",
            "Online Payment",
            "Payment History",
            "Pay Now",
            "Fee Payment",
            "Hostel Fees",
            "",
            "   ",
        )) {
            assertTrue(isExcludedPaymentLabel(label), label)
        }
        for (label in listOf(
            "Hostel Leave Apply",
            "Apply for Bonafide Certificate",
            "Improvement Exam Registration",
            "Transaction",
        )) {
            assertFalse(isExcludedPaymentLabel(label), label)
        }
    }

    @Test
    fun groupsCoverCatalogInDisplayOrder() {
        val grouped = writeActionsByGroup()
        assertEquals(WriteActionGroup.entries, grouped.map { it.first })
        assertEquals(
            writeActionCatalog.map { it.id },
            grouped.flatMap { (_, actions) -> actions.map { it.id } },
        )
    }

    @Test
    fun grievanceRowNamesItsVerbatimMenuLabel() {
        val grievance = writeActionCatalog.single { it.id == "grievance" }
        assertEquals("Transaction", grievance.menuLabel)
        assertTrue(grievance.stateNote.contains("Grievance Redressal > Transaction"))
    }
}
