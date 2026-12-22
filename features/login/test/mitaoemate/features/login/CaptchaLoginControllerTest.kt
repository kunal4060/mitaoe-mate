package mitaoemate.features.login

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class CaptchaLoginControllerTest {
    private fun auto(answer: String = "Ab3d") =
        CaptchaChallengeOutcome.AutoFilled(answer, confidenceMilli = 990)

    private fun manual(reason: CaptchaManualReason = CaptchaManualReason.LowConfidence) =
        CaptchaChallengeOutcome.ManualRequired(reason)

    @Test
    fun shippedGatesStayClosed() {
        // Real login hard-disabled, auto-captcha uncalibrated: no gateway
        // presence can start a real login in this build.
        assertFalse(REAL_ERP_LOGIN_ENABLED)
        assertFalse(AUTO_CAPTCHA_CALIBRATED)
        assertFalse(canStartRealLogin(gatewayPresent = true))
        assertFalse(canStartRealLogin(gatewayPresent = false))
        assertEquals(1, MAX_AUTO_CAPTCHA_ATTEMPTS_PER_LOGIN)
    }

    @Test
    fun uncalibratedNeverPrefillsEvenOnConfidentOutcome() {
        // Shipped defaults: enabled but not calibrated.
        val controller = CaptchaLoginController()
        val state = controller.onChallenge(1L, auto())
        assertEquals("", state.answer)
        assertEquals(CaptchaAutoStatus.ManualRequired, state.autoStatus)
        // Manual fallback is live: typing works and is never transformed.
        assertEquals("xY9", controller.onAnswerChange("xY9").answer)
        assertFalse(controller.recordSubmitTap())
        assertEquals(0, controller.snapshot().autoAttemptsUsed)
    }

    @Test
    fun manualOutcomeLeavesEditableEmptyField() {
        val controller = CaptchaLoginController(enabled = true, calibrated = true)
        val state = controller.onChallenge(1L, manual(CaptchaManualReason.Unsupported))
        assertEquals("", state.answer)
        assertEquals(CaptchaAutoStatus.ManualRequired, state.autoStatus)
        assertEquals("typed", controller.onAnswerChange("typed").answer)
    }

    @Test
    fun calibratedPrefillIsReviewableAndCountedOnceOnSubmitTap() {
        val controller = CaptchaLoginController(enabled = true, calibrated = true)
        val state = controller.onChallenge(1L, auto())
        assertEquals("Ab3d", state.answer)
        assertEquals(CaptchaAutoStatus.AutoFilled, state.autoStatus)
        // Pre-fill alone spends nothing; the student's tap counts the one
        // auto attempt, and a second tap counts nothing more.
        assertEquals(0, state.autoAttemptsUsed)
        assertTrue(controller.recordSubmitTap())
        assertEquals(1, controller.snapshot().autoAttemptsUsed)
        assertFalse(controller.recordSubmitTap())
        assertEquals(1, controller.snapshot().autoAttemptsUsed)
    }

    @Test
    fun secondChallengeNeverPrefillsAfterAutoAttemptUsed() {
        val controller = CaptchaLoginController(enabled = true, calibrated = true)
        controller.onChallenge(1L, auto())
        assertTrue(controller.recordSubmitTap())
        // Fresh image, confident outcome: still manual — max one per login.
        val state = controller.onChallenge(2L, auto("Zz9q"))
        assertEquals("", state.answer)
        assertEquals(CaptchaAutoStatus.ManualRequired, state.autoStatus)
        assertEquals("mine", controller.onAnswerChange("mine").answer)
        assertFalse(controller.recordSubmitTap())
    }

    @Test
    fun editedPrefillIsManualAndSpendsNoAutoBudget() {
        val controller = CaptchaLoginController(enabled = true, calibrated = true)
        controller.onChallenge(1L, auto())
        val edited = controller.onAnswerChange("Ab3e")
        assertEquals(CaptchaAutoStatus.Edited, edited.autoStatus)
        assertFalse(controller.recordSubmitTap())
        assertEquals(0, controller.snapshot().autoAttemptsUsed)
    }

    @Test
    fun sameChallengeNeverRerunsOrOverwritesEdit() {
        val controller = CaptchaLoginController(enabled = true, calibrated = true)
        controller.onChallenge(7L, auto())
        controller.onAnswerChange("mine")
        // UI re-entry with the same id: state untouched.
        val state = controller.onChallenge(7L, auto("Other1"))
        assertEquals("mine", state.answer)
        assertEquals(CaptchaAutoStatus.Edited, state.autoStatus)
    }

    @Test
    fun freshChallengeClearsPreviousAnswer() {
        val controller = CaptchaLoginController(enabled = true, calibrated = true)
        controller.onChallenge(1L, manual())
        controller.onAnswerChange("stale")
        val state = controller.onChallenge(2L, manual())
        assertEquals("", state.answer)
        assertEquals(2L, state.challengeId)
    }

    @Test
    fun wrongAutoAnswerDisablesAutoForRestOfSession() {
        val controller = CaptchaLoginController(enabled = true, calibrated = true)
        controller.onChallenge(1L, auto())
        val wasAuto = controller.recordSubmitTap()
        controller.onWrongCaptcha(wasAuto)
        val state = controller.onChallenge(2L, auto("Zz9q"))
        assertEquals("", state.answer)
        assertEquals(CaptchaAutoStatus.ManualRequired, state.autoStatus)
        // A genuinely new login resets the per-login auto state.
        controller.resetForNewLogin()
        assertEquals("Zz9q", controller.onChallenge(3L, auto("Zz9q")).answer)
    }

    @Test
    fun wrongManualAnswerDoesNotDisableAuto() {
        val controller = CaptchaLoginController(enabled = true, calibrated = true)
        controller.onChallenge(1L, manual())
        controller.onAnswerChange("typed")
        controller.onWrongCaptcha(controller.recordSubmitTap())
        assertEquals("Ab3d", controller.onChallenge(2L, auto()).answer)
    }

    @Test
    fun disabledOrEmptyAutoOutcomeFallsBackToManual() {
        val disabled = CaptchaLoginController(enabled = false, calibrated = true)
        assertEquals(CaptchaAutoStatus.ManualRequired, disabled.onChallenge(1L, auto()).autoStatus)
        val controller = CaptchaLoginController(enabled = true, calibrated = true)
        val state = controller.onChallenge(1L, auto(""))
        assertEquals("", state.answer)
        assertEquals(CaptchaAutoStatus.ManualRequired, state.autoStatus)
    }

    @Test
    fun gatewayFailureFallsBackToManualAndAllowsFreshRetry() {
        val controller = CaptchaLoginController(enabled = true, calibrated = true)
        controller.onChecking()
        assertEquals(CaptchaAutoStatus.Checking, controller.snapshot().autoStatus)
        val failed = controller.onGatewayFailed()
        assertEquals(CaptchaAutoStatus.ManualRequired, failed.autoStatus)
        assertEquals(null, failed.challengeId)
        // Retry fetches a fresh challenge; pre-fill policy applies normally.
        assertEquals("Ab3d", controller.onChallenge(9L, auto()).answer)
    }

    @Test
    fun answerIsCappedAndAutoAnswerRedactedFromToString() {
        val controller = CaptchaLoginController(enabled = true, calibrated = true)
        controller.onChallenge(1L, manual())
        assertEquals(MAX_CAPTCHA_ANSWER_LENGTH, controller.onAnswerChange("x".repeat(64)).answer.length)
        assertFalse(auto("secret1").toString().contains("secret1"))
    }
}
