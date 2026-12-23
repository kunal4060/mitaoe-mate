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
    fun shippedGatesManualOpenAutoUncalibrated() {
        // Real login open for the manual-captcha flow (the student types
        // the captcha himself); auto-captcha still uncalibrated, so no
        // auto-filled answer may ever be used. A missing gateway still
        // keeps the form unreachable rather than rendering a dead one.
        assertTrue(REAL_ERP_LOGIN_ENABLED)
        assertFalse(AUTO_CAPTCHA_CALIBRATED)
        assertTrue(canStartRealLogin(gatewayPresent = true))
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
        controller.onChallenge(1L, manual())
        controller.onAnswerChange("stale")
        controller.onChecking()
        assertEquals(CaptchaAutoStatus.Checking, controller.snapshot().autoStatus)
        val failed = controller.onGatewayFailed()
        assertEquals("", failed.answer)
        assertEquals(CaptchaAutoStatus.ManualRequired, failed.autoStatus)
        assertEquals(null, failed.challengeId)
        // Retry fetches a fresh challenge; pre-fill policy applies normally.
        assertEquals("Ab3d", controller.onChallenge(9L, auto()).answer)
    }

    @Test
    fun blankOrOverlongAutoOutcomeFallsBackToManualWhole() {
        val controller = CaptchaLoginController(enabled = true, calibrated = true)
        assertEquals(CaptchaAutoStatus.ManualRequired, controller.onChallenge(1L, auto("   ")).autoStatus)
        // Never truncated into a wrong pre-fill that spends the one auto try.
        val state = controller.onChallenge(2L, auto("x".repeat(MAX_CAPTCHA_ANSWER_LENGTH + 1)))
        assertEquals("", state.answer)
        assertEquals(CaptchaAutoStatus.ManualRequired, state.autoStatus)
        assertFalse(controller.recordSubmitTap())
    }

    @Test
    fun editingBackToPrefillRestoresAutoStatus() {
        val controller = CaptchaLoginController(enabled = true, calibrated = true)
        controller.onChallenge(1L, auto())
        assertEquals(CaptchaAutoStatus.Edited, controller.onAnswerChange("Ab3e").autoStatus)
        assertEquals(CaptchaAutoStatus.AutoFilled, controller.onAnswerChange("Ab3d").autoStatus)
        assertTrue(controller.recordSubmitTap())
    }

    @Test
    fun sameChallengeAfterCheckingRestoresPriorStatus() {
        val controller = CaptchaLoginController(enabled = true, calibrated = true)
        controller.onChallenge(1L, manual())
        controller.onAnswerChange("typed")
        controller.onChecking()
        val state = controller.onChallenge(1L, auto())
        assertEquals("typed", state.answer)
        assertEquals(CaptchaAutoStatus.ManualRequired, state.autoStatus)
    }

    @Test
    fun lowOrOutOfRangeConfidenceNeverPrefills() {
        val controller = CaptchaLoginController(enabled = true, calibrated = true)
        // Below Rust's MIN_CONFIDENCE_MILLI gate, whatever the gateway
        // labelled it: manual, and no auto budget spent.
        val low = CaptchaChallengeOutcome.AutoFilled("Ab3d", confidenceMilli = MIN_CAPTCHA_CONFIDENCE_MILLI - 1)
        assertEquals(CaptchaAutoStatus.ManualRequired, controller.onChallenge(1L, low).autoStatus)
        assertEquals("", controller.snapshot().answer)
        val bogus = CaptchaChallengeOutcome.AutoFilled("Ab3d", confidenceMilli = 1001)
        assertEquals(CaptchaAutoStatus.ManualRequired, controller.onChallenge(2L, bogus).autoStatus)
        assertFalse(controller.recordSubmitTap())
        assertEquals(0, controller.snapshot().autoAttemptsUsed)
        // At the gate it pre-fills as before.
        val atGate = CaptchaChallengeOutcome.AutoFilled("Ab3d", confidenceMilli = MIN_CAPTCHA_CONFIDENCE_MILLI)
        assertEquals("Ab3d", controller.onChallenge(3L, atGate).answer)
    }

    @Test
    fun whitespaceInAutoAnswerFallsBackToManualWhole() {
        val controller = CaptchaLoginController(enabled = true, calibrated = true)
        val state = controller.onChallenge(1L, auto("Ab 3d"))
        assertEquals("", state.answer)
        assertEquals(CaptchaAutoStatus.ManualRequired, state.autoStatus)
        assertFalse(controller.recordSubmitTap())
    }

    @Test
    fun wrongCaptchaClearsAutoFilledStatus() {
        val controller = CaptchaLoginController(enabled = true, calibrated = true)
        controller.onChallenge(1L, auto())
        controller.onWrongCaptcha(controller.recordSubmitTap())
        // Known-wrong answer must not keep the "auto-filled" status
        // while the fresh challenge is still on its way.
        assertEquals(CaptchaAutoStatus.ManualRequired, controller.snapshot().autoStatus)
    }

    @Test
    fun answerCapDoesNotSplitSurrogatePair() {
        val controller = CaptchaLoginController(enabled = true, calibrated = true)
        controller.onChallenge(1L, manual())
        // 15 ASCII + one astral character: the cap lands mid-pair.
        val typed = "x".repeat(MAX_CAPTCHA_ANSWER_LENGTH - 1) + "\uD83D\uDE00"
        assertEquals("x".repeat(MAX_CAPTCHA_ANSWER_LENGTH - 1), controller.onAnswerChange(typed).answer)
    }

    @Test
    fun abortedRefreshKeepsTypedAnswerAndRestoresStatus() {
        // Refresh failed in Rust but the pending challenge was restored:
        // the shown image's typed answer and manual status survive.
        val controller = CaptchaLoginController()
        controller.onChallenge(1L, manual(CaptchaManualReason.NotCalibrated))
        controller.onAnswerChange("xY9")
        controller.onChecking()
        val state = controller.onCheckAborted()
        assertEquals("xY9", state.answer)
        assertEquals(CaptchaAutoStatus.ManualRequired, state.autoStatus)
        assertEquals(1L, state.challengeId)
    }

    @Test
    fun refreshSuccessWithUndecodableImageIsUnusableAndClearsOldAnswer() {
        // Refresh succeeded in the gateway, so the core's pending
        // challenge is the new one; a captcha form whose image did not
        // decode is unusable, and the previous image's typed answer
        // must not survive to be submitted against it. LoginScreen
        // routes this case back to the credentials step, whose
        // clearing path is onGatewayFailed (answer and id forgotten) —
        // never onCheckAborted, which keeps the answer for a refresh
        // failure where the old pending form was restored.
        val refreshed = CaptchaChallengeUi(
            challengeId = 2L,
            image = null,
            hasCaptcha = true,
            hasRememberMe = true,
            outcome = manual(CaptchaManualReason.NotCalibrated),
        )
        assertTrue(isUnusableCaptchaChallenge(refreshed))
        // A form with no captcha legitimately carries no image.
        assertFalse(isUnusableCaptchaChallenge(refreshed.copy(hasCaptcha = false)))

        val controller = CaptchaLoginController()
        controller.onChallenge(1L, manual(CaptchaManualReason.NotCalibrated))
        controller.onAnswerChange("xY9")
        controller.onChecking()
        val cleared = controller.onGatewayFailed()
        assertEquals("", cleared.answer)
        assertEquals(null, cleared.challengeId)
        assertEquals(CaptchaAutoStatus.ManualRequired, cleared.autoStatus)
    }

    @Test
    fun gateRefusalKeepsChallengeAndAnswerForCooldownAndInFlight() {
        // The gate refused before anything was sent and the core
        // preserved the pending challenge: the student stays on the
        // captcha step with the same image and typed answer, instead
        // of re-entering the password in a loop.
        listOf(LoginFailureKind.CoolingDown, LoginFailureKind.AttemptInFlight).forEach { kind ->
            val controller = CaptchaLoginController()
            controller.onChallenge(1L, manual(CaptchaManualReason.NotCalibrated))
            controller.onAnswerChange("xY9")
            val state = controller.onGateRefusal(kind, wasAuto = controller.recordSubmitTap())
            assertEquals("xY9", state.answer, kind.name)
            assertEquals(1L, state.challengeId, kind.name)
            assertEquals(CaptchaAutoStatus.ManualRequired, state.autoStatus, kind.name)
        }
    }

    @Test
    fun lockoutRefusalKeepsChallengeButClearsAnswer() {
        // A lockout wait can be long or unknown: the challenge (and
        // the password held by the core) survive, but the typed answer
        // is cleared so the student re-checks the image — or takes a
        // new one — instead of submitting a stale answer blind when
        // the lock lifts.
        val controller = CaptchaLoginController()
        controller.onChallenge(1L, manual(CaptchaManualReason.NotCalibrated))
        controller.onAnswerChange("xY9")
        val state = controller.onGateRefusal(LoginFailureKind.LockedOut, wasAuto = false)
        assertEquals("", state.answer)
        assertEquals(1L, state.challengeId)
        assertEquals(CaptchaAutoStatus.ManualRequired, state.autoStatus)
    }

    @Test
    fun gateRefusalRefundsTheCountedAutoAttempt() {
        // Nothing was sent, so the one auto attempt was not spent: a
        // kept answer is the pending pre-fill again and counts only
        // when a later tap actually submits it.
        val controller = CaptchaLoginController(enabled = true, calibrated = true)
        controller.onChallenge(1L, auto())
        val wasAuto = controller.recordSubmitTap()
        assertTrue(wasAuto)
        assertEquals(1, controller.snapshot().autoAttemptsUsed)
        val kept = controller.onGateRefusal(LoginFailureKind.CoolingDown, wasAuto)
        assertEquals("Ab3d", kept.answer)
        assertEquals(0, kept.autoAttemptsUsed)
        assertEquals(CaptchaAutoStatus.AutoFilled, kept.autoStatus)
        assertTrue(controller.recordSubmitTap())
        assertEquals(1, controller.snapshot().autoAttemptsUsed)
        // A lockout clears the answer and its auto status, but still
        // refunds the attempt nothing was sent for.
        val locked = CaptchaLoginController(enabled = true, calibrated = true)
        locked.onChallenge(1L, auto())
        val cleared = locked.onGateRefusal(
            LoginFailureKind.LockedOut,
            wasAuto = locked.recordSubmitTap(),
        )
        assertEquals("", cleared.answer)
        assertEquals(0, cleared.autoAttemptsUsed)
        assertEquals(CaptchaAutoStatus.ManualRequired, cleared.autoStatus)
        assertEquals(1L, cleared.challengeId)
    }

    @Test
    fun answerIsCappedAndAutoAnswerRedactedFromToString() {
        val controller = CaptchaLoginController(enabled = true, calibrated = true)
        controller.onChallenge(1L, manual())
        assertEquals(MAX_CAPTCHA_ANSWER_LENGTH, controller.onAnswerChange("x".repeat(64)).answer.length)
        assertFalse(auto("secret1").toString().contains("secret1"))
    }
}
