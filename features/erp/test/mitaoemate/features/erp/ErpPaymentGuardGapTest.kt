package mitaoemate.features.erp

import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/**
 * Audit-gap pins for the payment guard: fee-office route names, the reversed
 * flat exam-fee spellings, benign payable headings, `<base href>` resolution
 * and present-but-empty formmethod/formaction. Payment stays permanently
 * out; read-only fees stay allowed, and OD-type routes are not payment —
 * they are refused by the write guard instead, while submit is disabled.
 */
class ErpPaymentGuardGapTest {
    @Test
    fun feeOfficeRoutesAreBlockedSameOriginToo() {
        // The labels blocked ("Generate Challan", "NEFT") while the routes
        // loaded: a same-origin fee-office endpoint is the payment page.
        for (url in listOf(
            "student/generateChallan",
            "student/challan",
            "student/challanDetails",
            "student/eChallan",
            "student/remit",
            "student/remitFees",
            "student/feeRemittance",
            "student/remittance",
            "student/neft",
            "student/neftTransfer",
            "student/transferNeft",
            "student/rtgs",
            "student/rtgsTransfer",
            "student/imps",
            "student/impsTransfer",
            "student/transferImps",
            "student/netBanking",
            "student/net/banking",
            "student/internetBanking",
            "student/content?next=/generateChallan",
            "student/app#/neft",
            "student/content?next=/netbanking",
            "https://mitaoe.mastersofterp.in/erp/generateChallan",
        )) {
            assertTrue(isPaymentLikeErpMenuUrl(url), url)
            assertTrue(isBlockedErpPage(ErpPage(url, "Fees Details", "Academic")), url)
        }
        assertTrue(erpPageStartedBlocked("https://mitaoe.mastersofterp.in/erp/generateChallan"))
        // Read-only fees, exam feedback, ordinary company pages and the
        // on-duty-leave read page stay listed and loadable.
        for (url in listOf(
            "student/feesDetails",
            "student/fees-details",
            "student/examFeedback",
            "student/company/university",
            "student/company",
            "student/glimpses",
            "student/onDutyLeave",
        )) {
            assertFalse(isPaymentLikeErpMenuUrl(url), url)
            assertFalse(isBlockedErpPage(ErpPage(url, "Fees Details", "Academic")), url)
        }
        // OD application routes are not payment and must not be
        // payment-blocked; they are write actions, so the write guard
        // (folded into isBlockedErpPage) refuses them while submit is
        // disabled — BlockWrite, never BlockPayment.
        for (url in listOf(
            "student/odApply",
            "student/applyOd",
        )) {
            assertFalse(isPaymentLikeErpMenuUrl(url), url)
            assertTrue(isWriteLikeErpMenuUrl(url), url)
            assertTrue(isBlockedErpPage(ErpPage(url, "Fees Details", "Academic")), url)
        }
        assertFalse(erpPageStartedBlocked("https://mitaoe.mastersofterp.in/erp/feesDetails"))
    }

    @Test
    fun reversedFlatExamFeeSpellingsBlockLabelsAndRoutes() {
        for (title in listOf(
            "feeexam",
            "feesexam",
            "feeexamination",
            "feesexamination",
            "FeeExam",
            "FeesExamination",
            "Apply FeeExam",
        )) {
            assertTrue(isExcludedErpLabel(title), title)
            assertTrue(isBlockedErpTitle(title), title)
        }
        for (url in listOf(
            "student/feeexam",
            "student/feesexam",
            "student/feeexamination",
            "student/feesexamination",
            "student/applyFeesExam",
            "student/fees/exam",
            "student/content?next=/feesexam",
            "student/app#/feesexamination",
            "https://mitaoe.mastersofterp.in/erp/feesexam",
        )) {
            assertTrue(isPaymentLikeErpMenuUrl(url), url)
            assertTrue(isBlockedErpPage(ErpPage(url, "Fees Details", "Examination")), url)
        }
        // Exam feedback and read-only fees are not the reversed spelling.
        for (title in listOf("Exam Feedback", "Fees Details", "Exam Schedule")) {
            assertFalse(isExcludedErpLabel(title), title)
            assertFalse(isBlockedErpTitle(title), title)
        }
        for (url in listOf("student/examFeedback", "student/feesDetails", "student/fee/examfeedback")) {
            assertFalse(isPaymentLikeErpMenuUrl(url), url)
        }
    }

    @Test
    fun payableHeadingsWithBenignSuffixesStayListed() {
        // The exemption was exact-ending only, so these amount-due headings
        // were refused as pay actions.
        for (title in listOf(
            "Fees Payable Details",
            "Bill Payable Amount",
            "Online Payable Amount",
            "Fee Payable Balance",
            "Hostel Payable Status",
            "FeesPayableDetails",
            "BillPayableAmount",
            "Fees Payable Amount Details",
            "Fees Payable",
            "Payable Amount",
        )) {
            assertFalse(isBlockedErpTitle(title), title)
        }
        // A pay action or payment word beside payable still blocks.
        for (title in listOf(
            "Fees Payable Now",
            "FeesPayableNow",
            "Bill Payable Pay Now",
            "Fees Payable Payment",
            "Pay Now",
            "Online Payment",
            "Proceed to Pay",
        )) {
            assertTrue(isBlockedErpTitle(title), title)
        }
        // The same heading as a route stays open; the pay-now route does not.
        for (url in listOf("student/billPayableAmount", "student/feePayableDetails")) {
            assertFalse(isPaymentLikeErpMenuUrl(url), url)
        }
        for (url in listOf("student/billPayableNow", "student/feePayableNow")) {
            assertTrue(isPaymentLikeErpMenuUrl(url), url)
        }
    }

    @Test
    fun scriptsResolveRelativeUrlsAgainstBaseUri() {
        // <base href> moves where a relative form action/fetch/XHR/beacon
        // actually goes; resolving against location.href judged a different
        // URL from the one the browser sends.
        val wait = ErpScripts.waitForMenu("some/url", "1")
        assertTrue(ErpScripts.ACTIVITY.contains("new URL(menu, document.baseURI)"))
        assertTrue(ErpScripts.ACTIVITY.contains("new URL(action, document.baseURI)"))
        assertTrue(
            ErpScripts.ACTIVITY.contains(
                "new URL(input instanceof Request ? input.url : input,\n        document.baseURI)",
            ),
        )
        for (script in listOf(ErpScripts.PAGES, wait)) {
            assertTrue(script.contains("new URL(value, document.baseURI)"), script.take(40))
        }
        for (script in listOf(ErpScripts.ACTIVITY, ErpScripts.PAGES, wait)) {
            assertFalse(script.contains(", location.href)"), script.take(40))
        }
    }

    @Test
    fun scriptsJudgePresentButEmptyFormMethodAndAction() {
        // Present-but-empty formmethod is GET (its invalid-value default),
        // never the form's dialog; present-but-empty formaction submits to
        // the document URL, never to the form's action.
        assertTrue(ErpScripts.ACTIVITY.contains("submitterMethod ?? form.getAttribute('method')"))
        assertTrue(ErpScripts.ACTIVITY.contains("['get', 'post', 'dialog'].includes(rawMethod)"))
        assertTrue(ErpScripts.ACTIVITY.contains("submitterAction !== null"))
        assertTrue(ErpScripts.ACTIVITY.contains("action ? new URL(action, document.baseURI)"))
        assertFalse(ErpScripts.ACTIVITY.contains("getAttribute('formmethod') ||"))
        assertFalse(ErpScripts.ACTIVITY.contains("getAttribute('formaction') ||"))
    }

    @Test
    fun scriptsMirrorFeeOfficeReversedAndPayableRules() {
        val wait = ErpScripts.waitForMenu("some/url", "1")
        for (script in listOf(ErpScripts.ACTIVITY, ErpScripts.PAGES, wait)) {
            for (token in listOf(
                "'challan'",
                "'remit'",
                "'netbanking'",
                "'neft'",
                "'rtgs'",
                "'imps'",
                "'feeexam'",
                "'feesexam'",
                "'feesexamination'",
                "includes('feeexam')",
                "able(information|details?|amounts?",
                "challan|remit|netbanking",
            )) {
                assertTrue(script.contains(token), "$token in ${script.take(40)}")
            }
        }
    }
}
