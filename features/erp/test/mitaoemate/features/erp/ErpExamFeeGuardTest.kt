package mitaoemate.features.erp

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/**
 * The exam-fee application is a payment/submit route with no pay word in it:
 * "Apply for Exam Fees" must be refused everywhere Online Payment is —
 * menu, search, recents, navigation and form submit — while read-only fees
 * stay listed. Split from [ErpPaymentGuardTest] for detekt's LargeClass.
 */
class ErpExamFeeGuardTest {
    @Test
    fun examFeeApplicationIsExcludedAndBlockedHoweverThePortalPrintsIt() {
        // "Apply for Exam Fees" is a payment/submit route with no pay word in it:
        // it was listed, opened and recorded while Online Payment was refused.
        // The exam-fee needle (as in Rust's pagespec) and the exam/fee word pair
        // catch it however printed, singular/plural and examination included.
        for (title in listOf(
            "Apply for Exam Fees",
            "Apply for Exam Fee",
            "APPLY FOR EXAM FEES",
            "apply-for-exam-fees",
            "Apply Exam Fee",
            "ApplyExamFees",
            "applyforexamfees",
            "examfee",
            "examfees",
            "Exam Fee",
            "Exam Fees",
            "ExamFee",
            "exam-fee",
            "Examination Fee",
            "Apply for Examination Fees",
            "Exam Fees Application",
            "Application for Exam Fees",
            "Fees for Exam",
            "Apply for Fees - Exam",
            "Exam Feedback and Exam Fees",
            "\uFF21\uFF50\uFF50\uFF4C\uFF59 \uFF46\uFF4F\uFF52 " +
                "\uFF25\uFF58\uFF41\uFF4D \uFF26\uFF45\uFF45\uFF53",
        )) {
            assertTrue(isExcludedErpLabel(title), title)
            assertTrue(isBlockedErpTitle(title), title)
        }
        // Read-only fees and ordinary exam pages stay listed: each of these
        // carries only one side of the exam/fee pair, and "Exam Feedback"
        // merely starts with the needle's letters.
        for (title in listOf(
            "Fees Details",
            "Fees Payable",
            "Paying Guest",
            "Payroll",
            "Display",
            "Company",
            "Exam Feedback",
            "Exam Schedule",
            "Examination Timetable",
            "Fees",
            "Exam",
            "",
        )) {
            assertFalse(isExcludedErpLabel(title), title)
            assertFalse(isBlockedErpTitle(title), title)
        }
    }

    @Test
    fun examFeeRouteIsBlockedInSearchRecentsAndNavigation() {
        // An innocent label on the exam-fee endpoint is still that page, flat,
        // segmented, percent-encoded or with the route in the query/fragment
        // tail; search and recents drop it, and navigation refuses it.
        for (url in listOf(
            "student/applyForExamFees",
            "student/exam-fee",
            "student/exam/fees",
            "student/fees/exam",
            "student/%65xamFee",
            "student/content?next=/examfee",
            "student/app#/apply/exam/fee",
            "student/app#/fees/exam",
        )) {
            assertTrue(isPaymentLikeErpMenuUrl(url), url)
            assertTrue(isBlockedErpPage(ErpPage(url, "Fees Details", "Examination")), url)
        }
        for (url in listOf(
            "student/feesDetails",
            "student/examFeedback",
            "student/exam-schedule",
            "student/fees-details?token=examfeedback",
            "student/company/university",
        )) {
            assertFalse(isPaymentLikeErpMenuUrl(url), url)
            assertFalse(isBlockedErpPage(ErpPage(url, "Fees Details", "Academic")), url)
        }
        val pages = listOf(
            ErpPage("a", "Apply for Exam Fees", "Examination"),
            ErpPage("b", "Fees Details", "Academic"),
            ErpPage("student/examFee", "Fees Details", "Examination"),
            ErpPage("d", "Admit Card", "Examination"),
        )
        assertEquals(listOf("b", "d"), pages.withoutBlockedErpPages().map { it.url })
        // A recent recorded under an innocent title for the same URL as the
        // menu's exam-fee item is blocked in the other list too.
        val menu = listOf(ErpPage("same", "Apply for Exam Fees", "Examination"))
        val recent = listOf(ErpPage("same", "Fees Details", "Academic"))
        assertEquals(setOf("same"), blockedErpPageUrls(menu, recent))
        // Navigation and the page-start backstop (a form POST or redirect
        // landing there) refuse it same-origin and as a tapped external link.
        val erpExamFee = "https://mitaoe.mastersofterp.in/erp/applyForExamFees"
        assertTrue(isPaymentLikeErpUrl(erpExamFee))
        assertEquals(
            ErpNavigation.BlockPayment,
            erpNavigation(erpExamFee, isMainFrame = true, hasGesture = true, isRedirect = false, method = "GET"),
        )
        assertTrue(erpPageStartedBlocked(erpExamFee))
        assertEquals(
            ErpNavigation.BlockPayment,
            erpNavigation(
                "https://example.com/examfee",
                isMainFrame = true, hasGesture = true, isRedirect = false, method = "GET",
            ),
        )
        for (url in listOf(
            "https://mitaoe.mastersofterp.in/erp/fees-details",
            "https://mitaoe.mastersofterp.in/erp/exam-feedback",
        )) {
            assertFalse(isPaymentLikeErpUrl(url), url)
            assertFalse(erpPageStartedBlocked(url), url)
            assertEquals(
                ErpNavigation.LoadInWebView,
                erpNavigation(url, isMainFrame = true, hasGesture = true, isRedirect = false, method = "GET"),
                url,
            )
        }
    }

    @Test
    fun scriptsMirrorTheExamFeeGuardInEveryCopy() {
        // Menu/search (PAGES), recents/open-by-URL (waitForMenu) and the
        // click/navigation/form-submit refusal (ACTIVITY) each carry the
        // exam-fee label needle, word pair and route checks, feedback-exempt,
        // so no copy lists, opens or submits what native refuses.
        val wait = ErpScripts.waitForMenu("some/url", "1")
        for (script in listOf(ErpScripts.ACTIVITY, ErpScripts.PAGES, wait)) {
            for (token in listOf(
                "'applyforexamfees'",
                "'applyforexamfee'",
                "'applyexamfee'",
                "'applyexamfees'",
                "'examfee'",
                "'examfees'",
                "'examinationfee'",
                "'examinationfees'",
                "examLabel.includes('examfee')",
                "examLabel.includes('examinationfee')",
                "words.includes('exam')",
                "words.includes('examination')",
                "words.includes('fee')",
                "words.includes('fees')",
                "examSquashed.includes('examfee')",
                "examSquashed.includes('examinationfee')",
                "segments.includes('exam')",
                "tailSegments[at + 1] === 'fee'",
                "replace(/examfeedback/g, '')",
            )) {
                assertTrue(script.contains(token), "$token in ${script.take(40)}")
            }
        }
        // ACTIVITY's form refusal judges the submitter/form name and the
        // action route with those same checks, submit event and
        // form.submit() alike; PAGES/waitForMenu judge the route as well.
        assertTrue(ErpScripts.ACTIVITY.contains("addEventListener('submit'"))
        assertTrue(ErpScripts.ACTIVITY.contains("HTMLFormElement.prototype.submit"))
        assertTrue(ErpScripts.ACTIVITY.contains("payAction = matePayUrl(url)"))
        assertTrue(ErpScripts.ACTIVITY.contains("mateIsPayLabel(form.getAttribute('aria-label'))"))
        assertTrue(ErpScripts.PAGES.contains("payRoute(link.getAttribute('data-url'))"))
        assertTrue(wait.contains("payRoute(target)"))
    }
}
