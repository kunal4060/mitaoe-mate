package mitaoemate.features.erp

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/**
 * Submit is disabled app-wide until Kunal's order, so the ERP browser must
 * not be a bypass around the hub's disabled actions: write labels/routes,
 * form POSTs and the file chooser are refused, read pages and read XHR
 * pass, and the payment guard is judged first, unchanged.
 */
class ErpWriteGuardTest {
    @Test
    fun submitIsDisabled() {
        assertFalse(ERP_WRITE_SUBMIT_ENABLED)
    }

    @Test
    fun everyCatalogWriteLabelIsBlockedHoweverPrinted() {
        for (title in ERP_WRITE_MENU_LABELS + listOf(
            "od apply by student",
            "OD  Apply",
            "Feedback  Submission",
            "document-upload",
            "Apply for Bonafide",
            "ScholarshipRegistration",
            "StudentCourseRegistration",
        )) {
            assertTrue(isWriteErpTitle(title), title)
            assertTrue(isBlockedErpPage(ErpPage("student/content", title, "Academic")), title)
        }
    }

    @Test
    fun writeShapesBeyondTheCatalogAreBlockedToo() {
        for (title in listOf(
            "Apply Now",
            "Leave Apply",
            "Upload Assignment",
            "Submit Feedback",
            "Assignment Submission",
            "New Grievance",
            "Register for Elective",
            "Submit",
            "Save & Submit",
            "Update Profile",
            "Delete",
        )) {
            assertTrue(isWriteErpTitle(title), title)
        }
    }

    @Test
    fun readPagesAboutTheSameTopicsStayListed() {
        for (title in listOf(
            "OD Status",
            "Leave History",
            "Applied Leaves",
            "Course Registered",
            "Registration Status",
            "Registration Details",
            "Uploaded Documents",
            "Feedback Status",
            "Submission Status",
            "Scholarship Details",
            "Bonafide Status",
            "Grievance Status",
            "Fees Details",
            "Attendance",
            "Student Time Table",
            "Exam Feedback",
            "",
        )) {
            assertFalse(isWriteErpTitle(title), title)
        }
    }

    @Test
    fun writeRoutesAreBlockedAndReadRoutesPass() {
        for (url in listOf(
            "https://mitaoe.mastersofterp.in/erp/student/odApply",
            "https://mitaoe.mastersofterp.in/erp/student/feedback/submit",
            "https://mitaoe.mastersofterp.in/erp/student/documentUpload",
            "https://mitaoe.mastersofterp.in/erp/student/courseRegistration",
            "https://mitaoe.mastersofterp.in/erp/student/saveLeave",
            "https://mitaoe.mastersofterp.in/erp/student/%6fdApply",
            "https://mitaoe.mastersofterp.in/erp/content?next=/odApply",
            "https://mitaoe.mastersofterp.in/erp/app#/feedbackSubmission",
        )) {
            assertTrue(isWriteLikeErpUrl(url), url)
            assertTrue(erpPageStartedBlocked(url), url)
            assertEquals(
                ErpNavigation.BlockWrite,
                erpNavigation(url, isMainFrame = true, hasGesture = true, isRedirect = false, method = "GET"),
                url,
            )
        }
        for (url in listOf(
            "https://mitaoe.mastersofterp.in/erp/content",
            "https://mitaoe.mastersofterp.in/erp/student/feesDetails",
            "https://mitaoe.mastersofterp.in/erp/student/registrationDetails",
            "https://mitaoe.mastersofterp.in/erp/student/uploadedDocuments",
            "https://mitaoe.mastersofterp.in/erp/student/appliedLeaveList",
            "https://mitaoe.mastersofterp.in/erp/login",
            // An opaque token in the tail is segment-scanned only.
            "https://mitaoe.mastersofterp.in/erp/fees-details?token=abc123",
        )) {
            assertFalse(isWriteLikeErpUrl(url), url)
            assertFalse(erpPageStartedBlocked(url), url)
        }
        // Menu data-urls are judged relative to ERP, as payment routes are.
        assertTrue(isWriteLikeErpMenuUrl("student/odApply"))
        assertFalse(isWriteLikeErpMenuUrl("student/content"))
    }

    @Test
    fun formPostIsStoppedButLoginAndReadNavigationPass() {
        val content = "https://mitaoe.mastersofterp.in/erp/content"
        // A document-level POST is a form being submitted, not a page read.
        assertTrue(isBlockedErpFormPost(content, "POST"))
        assertEquals(
            ErpNavigation.BlockWrite,
            erpNavigation(content, isMainFrame = true, hasGesture = true, isRedirect = false, method = "POST"),
        )
        // In a subframe it is refused silently, as payment is.
        assertEquals(
            ErpNavigation.BlockOffErp,
            erpNavigation(content, isMainFrame = false, hasGesture = false, isRedirect = false, method = "POST"),
        )
        // The login form is the one POST that stays; GET pages load as before.
        val login = "https://mitaoe.mastersofterp.in/erp/login"
        assertFalse(isBlockedErpFormPost(login, "POST"))
        assertEquals(
            ErpNavigation.LoadInWebView,
            erpNavigation(login, isMainFrame = true, hasGesture = true, isRedirect = false, method = "POST"),
        )
        assertFalse(isBlockedErpFormPost(content, "GET"))
        assertEquals(
            ErpNavigation.LoadInWebView,
            erpNavigation(content, isMainFrame = true, hasGesture = true, isRedirect = false, method = "GET"),
        )
    }

    @Test
    fun paymentIsStillJudgedFirst() {
        // An exam-fee application is both payment and write-shaped; payment wins.
        val url = "https://mitaoe.mastersofterp.in/erp/student/applyForExamFees"
        assertTrue(isPaymentLikeErpUrl(url))
        assertEquals(
            ErpNavigation.BlockPayment,
            erpNavigation(url, isMainFrame = true, hasGesture = true, isRedirect = false, method = "GET"),
        )
        assertTrue(isBlockedErpTitle("Online Payment"))
        assertFalse(isWriteErpTitle("Online Payment"))
    }

    @Test
    fun searchAndRecentListsDropWritePages() {
        val pages = listOf(
            ErpPage("a", "OD Apply by Student", "Academic"),
            ErpPage("b", "Fees Details", "Academic"),
            ErpPage("c", "Feedback Submission", "Academic"),
            ErpPage("d", "Admit Card", "Examination"),
            ErpPage("e", "Document Upload", "Academic"),
        )
        assertEquals(listOf("b", "d"), pages.withoutBlockedErpPages().map { it.url })
        // A write page under an innocent duplicate label drops the URL too.
        val dupes = listOf(
            ErpPage("same", "Attendance", "Academic"),
            ErpPage("same", "OD Apply by Student", "Academic"),
            ErpPage("other", "Admit Card", "Examination"),
        )
        assertEquals(listOf("other"), dupes.withoutBlockedErpPages().map { it.url })
    }

    @Test
    fun scriptsRefuseWriteClicksSubmitsRequestsAndFileChooser() {
        // The shared write copy rides in every script that lists or opens.
        val wait = ErpScripts.waitForMenu("some/url", "1")
        for (script in listOf(ErpScripts.ACTIVITY, ErpScripts.PAGES, wait)) {
            assertTrue(script.contains("'odapplybystudent'"), script.take(40))
            assertTrue(script.contains("'feedbacksubmission'"), script.take(40))
            assertTrue(script.contains("mateIsWriteLabel"), script.take(40))
            assertTrue(script.contains("mateWriteRoute"), script.take(40))
        }
        // ACTIVITY refuses the click, the file chooser, the form submit
        // (event and form.submit() alike) and write/file requests, and
        // reports each so the write notice shows.
        assertTrue(ErpScripts.ACTIVITY.contains("erpWriteBlocked"))
        assertTrue(ErpScripts.ACTIVITY.contains("input[type=\"file\"]"))
        assertTrue(ErpScripts.ACTIVITY.contains("mateBlockWrite"))
        assertTrue(ErpScripts.ACTIVITY.contains("mateWriteRequest"))
        assertTrue(ErpScripts.ACTIVITY.contains("mateBodyHasFile"))
        // The login form stays submittable in the page, as natively.
        assertTrue(ErpScripts.ACTIVITY.contains("input[type=\"password\"]"))
        // waitForMenu refuses a write target instead of clicking it.
        assertTrue(wait.contains("erpWriteBlocked"))
        // Payment refusal is untouched beside it.
        assertTrue(ErpScripts.ACTIVITY.contains("erpPaymentBlocked"))
        assertTrue(ErpScripts.PAGES.contains("'onlinepayment'"))
    }
}
