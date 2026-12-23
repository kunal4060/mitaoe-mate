package mitaoemate.features.write

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class WriteActionHubTest {
    @Test
    fun everyActionCannotOpenOrSubmit() {
        assertTrue(writeActionCatalog.isNotEmpty())
        for (action in writeActionCatalog) {
            assertFalse(action.canOpen, action.id)
            assertFalse(action.canSubmit, action.id)
            assertTrue(action.stateNote.contains(action.menuPath), action.id)
            assertTrue(action.stateLabel.isNotBlank(), action.id)
        }
    }

    @Test
    fun captureStatesMatch22DecCapture() {
        val byId = writeActionCatalog.associateBy { it.id }
        // OD captured whole; empty OD Event options in the note.
        val od = byId.getValue("od-apply")
        assertTrue(od.availability is WriteActionAvailability.FormCaptured)
        assertFalse(od.availability.isPending)
        assertEquals(WRITE_FORM_CAPTURED_CHIP, od.stateLabel)
        assertTrue(od.stateNote.contains("OD Event"), od.stateNote)
        // Feedback half-captured: pending, with the reason.
        val feedback = byId.getValue("feedback-submission")
        assertTrue(feedback.availability is WriteActionAvailability.HalfCaptured)
        assertTrue(feedback.availability.isPending)
        assertEquals(WRITE_HALF_CAPTURED_CHIP, feedback.stateLabel)
        assertTrue(feedback.stateNote.contains("half-captured"), feedback.stateNote)
        // Blank-body pages: pending, with the reason.
        for (id in listOf("course-registration", "grievance")) {
            val action = byId.getValue(id)
            assertTrue(
                action.availability is WriteActionAvailability.BlankBody,
                id,
            )
            assertTrue(action.availability.isPending, id)
            assertEquals(WRITE_BLANK_BODY_CHIP, action.stateLabel, id)
            assertTrue(action.stateNote.contains("blank body"), action.stateNote)
        }
        // Everything else still capture-pending, including the
        // four absent from the captured account's menu.
        for (id in listOf(
            "hostel-leave-apply",
            "assignment-upload",
            "bonafide",
            "elective-registration",
            "student-course-feedback",
            "document-upload",
            "scholarship-apply",
            "scholarship-registration",
            "branch-change",
            "improvement-exam-registration",
        )) {
            val action = byId.getValue(id)
            assertEquals(
                WriteActionAvailability.FormCapturePending,
                action.availability,
                id,
            )
            assertTrue(action.availability.isPending, id)
            assertEquals(WRITE_CAPTURE_PENDING_CHIP, action.stateLabel, id)
            assertTrue(
                action.stateNote.contains("form capture pending"),
                action.stateNote,
            )
        }
    }

    @Test
    fun menuGatingHidesActionsAbsentFromThisAccount() {
        // The 22 Dec 2026 capture account's menu (write-relevant
        // paths): OD, Feedback, Course Registration, Grievance
        // present; Hostel Leave, Assignment Upload, Bonafide and
        // Elective absent.
        val capturedMenu = listOf(
            "Academic > Attendance Management > OD Apply by Student",
            "Academic > FeedBack > Feedback Submission",
            "Academic > Student Related > Student Course Registration",
            "Administration > Grievance Redressal > Transaction",
            "Academic > Student Related > Document Upload",
        )
        val visible = visibleWriteActions(capturedMenu).map { it.id }
        assertEquals(
            listOf(
                "od-apply",
                "feedback-submission",
                "grievance",
                "document-upload",
                "course-registration",
            ),
            visible,
        )
        for (id in listOf(
            "hostel-leave-apply",
            "assignment-upload",
            "bonafide",
            "elective-registration",
        )) {
            assertFalse(id in visible, id)
        }
        // Another account whose menu carries them: listed.
        val fullerMenu = capturedMenu + listOf(
            "Academic > Student Related > Hostel Leave Apply",
            "Academic > Student Related > Assignment Upload",
            "Academic > Student Related > Apply for Bonafide Certificate",
            "Academic > Student Related > Student Elective Registration",
        )
        val fuller = visibleWriteActions(fullerMenu).map { it.id }
        for (id in listOf(
            "hostel-leave-apply",
            "assignment-upload",
            "bonafide",
            "elective-registration",
        )) {
            assertTrue(id in fuller, id)
        }
        // No discovered menu yet: nothing assumed visible.
        assertTrue(visibleWriteActions(null).isEmpty())
        assertTrue(visibleWriteActions(emptyList()).isEmpty())
        // A bare label or the wrong section never matches: the
        // generic "Transaction" cannot leak grievance in.
        assertTrue(visibleWriteActions(listOf("Transaction")).isEmpty())
        assertTrue(
            visibleWriteActions(
                listOf("Academic > Student Related > Transaction"),
            ).isEmpty(),
        )
        // Case/whitespace drift in the served menu still matches.
        assertEquals(
            listOf("od-apply"),
            visibleWriteActions(
                listOf(" academic  >  attendance management > od apply by student "),
            ).map { it.id },
        )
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
        assertFalse("pay now" in rendered)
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
            "Fees",
            "Pay",
            "Checkout",
            "Billing",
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
    fun hubFeatureSeamIsTheMenuFedEntryPoint() {
        // The shell feeds the discovered menu through writeHubFeature;
        // the bare writeFeature is that seam with no menu yet, so it
        // lists nothing (visibleWriteActions(null) is empty, above).
        assertEquals("write", writeFeature.id)
        assertEquals(WRITE_HUB_TITLE, writeFeature.label)
        assertEquals(writeFeature.id, writeHubFeature(null).id)
        assertEquals(
            writeFeature.id,
            writeHubFeature(
                listOf("Academic > Attendance Management > OD Apply by Student"),
            ).id,
        )
        assertEquals(writeFeature.label, writeHubFeature(emptyList()).label)
    }

    @Test
    fun grievanceRowNamesItsVerbatimMenuLabel() {
        val grievance = writeActionCatalog.single { it.id == "grievance" }
        assertEquals("Transaction", grievance.menuLabel)
        assertTrue(grievance.stateNote.contains("Grievance Redressal > Transaction"))
    }
}
