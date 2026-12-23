package mitaoemate.features.exams

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class ImprovementExamGateTest {
    @Test
    fun demoIsAlwaysDisabledEvenWithGateway() {
        assertEquals(
            ImprovementExamDisabledReason.Demo,
            ImprovementExamGate.disabledReason(demo = true, gatewayPresent = true),
        )
        assertFalse(ImprovementExamGate.canOpen(demo = true, gatewayPresent = true))
    }

    @Test
    fun noGatewayIsDisabledAndRealAccountWithGatewayOpens() {
        assertEquals(
            ImprovementExamDisabledReason.NotWired,
            ImprovementExamGate.disabledReason(demo = false, gatewayPresent = false),
        )
        assertNull(ImprovementExamGate.disabledReason(demo = false, gatewayPresent = true))
        assertTrue(ImprovementExamGate.canOpen(demo = false, gatewayPresent = true))
    }

    @Test
    fun submitNeedsShownSummaryAndHappensOnce() {
        assertFalse(
            ImprovementExamGate.canSubmit(summaryShown = false, submitting = false, alreadySubmitted = false),
        )
        assertTrue(
            ImprovementExamGate.canSubmit(summaryShown = true, submitting = false, alreadySubmitted = false),
        )
        // In flight (double-tap) and after the one submit: never again.
        assertFalse(
            ImprovementExamGate.canSubmit(summaryShown = true, submitting = true, alreadySubmitted = false),
        )
        assertFalse(
            ImprovementExamGate.canSubmit(summaryShown = true, submitting = false, alreadySubmitted = true),
        )
    }

    @Test
    fun notWiredNoteBlamesOnlyInAppRegistrationNotErpSync() {
        // The gateway is unwired, ERP read sync is not: the note
        // must not claim ERP sync is missing.
        assertFalse(IMPROVEMENT_EXAM_NOT_WIRED_NOTE.contains("ERP sync"))
        assertTrue(IMPROVEMENT_EXAM_NOT_WIRED_NOTE.contains("can't be submitted from the app"))
        assertTrue(IMPROVEMENT_EXAM_DEMO_NOTE.contains("Not available in demo"))
    }

    @Test
    fun paymentAndUnknownOutcomesSendStudentToErp() {
        assertTrue(
            improvementExamOutcomeText(
                ImprovementExamOutcomeUi.PaymentRequired("complete it on the ERP portal", postSent = true),
            ).contains("ERP portal"),
        )
        assertTrue(
            improvementExamOutcomeText(ImprovementExamOutcomeUi.OutcomeUnknown)
                .contains("Check the ERP"),
        )
    }

    @Test
    fun blankPaymentGuidanceStillSaysWhetherThePostWentOut() {
        val sent = improvementExamOutcomeText(
            ImprovementExamOutcomeUi.PaymentRequired("  ", postSent = true),
        )
        assertTrue(sent.contains("was sent"))
        assertTrue(sent.contains("ERP portal"))
        val notSent = improvementExamOutcomeText(
            ImprovementExamOutcomeUi.PaymentRequired("", postSent = false),
        )
        assertTrue(notSent.contains("before this can be submitted"))
        assertTrue(notSent.contains("ERP portal"))
    }

    @Test
    fun notSentClaimsNoCause() {
        val text = improvementExamOutcomeText(ImprovementExamOutcomeUi.NotSent)
        assertTrue(text.contains("Nothing was sent"))
        assertFalse(text.contains("network"))
    }
}
