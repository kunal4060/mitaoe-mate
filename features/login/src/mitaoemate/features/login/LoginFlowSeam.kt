package mitaoemate.features.login

import androidx.compose.ui.graphics.ImageBitmap

/**
 * Kotlin side of the Rust login-flow seam (`rust/erp-proto/src/login_flow.rs`
 * `LoginFlow`, solver policy in `captcha_solver.rs`).
 *
 * This is wiring only. Real ERP login stays hard-disabled
 * ([REAL_ERP_LOGIN_ENABLED] is false, no credential field exists, nothing
 * here submits or even sees a username/password), and auto-captcha stays
 * uncalibrated ([AUTO_CAPTCHA_CALIBRATED] is false: no labelled ERP captcha
 * sample has been captured, so no auto-filled answer may be used). The FFI
 * layer will implement [LoginFlowGateway] over the Rust `LoginFlow` when the
 * MasterSoft erp-client lands; until then the gateway is null and the whole
 * challenge UI is unreachable.
 *
 * The controller below mirrors the Rust policy on the UI side as defence in
 * depth, so the guarantees hold even if a future gateway misbehaves:
 * auto pre-fill at most once per login, never while uncalibrated, never
 * re-run for the same challenge image, manual entry always available and
 * always editable, and a wrong auto-filled answer disables auto-fill for
 * the rest of the login session. Submission itself is not here: it stays
 * the student's tap through the Rust attempt gate.
 */

/** Mirrors Rust `AUTO_CAPTCHA_ENABLED` (activated 22 Dec 2026). Solver may
 * run first; on its own this never submits or pre-fills anything usable. */
internal const val AUTO_CAPTCHA_ENABLED = true

/** Mirrors Rust `AUTO_CAPTCHA_CALIBRATED` — still false. No real ERP captcha
 * sample has been captured (format/length/charset unknown, accuracy
 * unmeasured), so every challenge falls back to manual entry. Flipping this
 * needs consented labelled samples meeting the calibration bar
 * (docs/CAPTCHA-AUTO-SOLVE-PREP.md §5), in Rust and here together. */
internal const val AUTO_CAPTCHA_CALIBRATED = false

/** Mirrors Rust `MAX_AUTO_ATTEMPTS_PER_LOGIN`: one auto-filled answer may be
 * submitted per user-initiated login, never more. */
internal const val MAX_AUTO_CAPTCHA_ATTEMPTS_PER_LOGIN = 1

/** Mirrors Rust `ManualReason`: why a challenge went to manual entry. None of
 * these is an error the student caused. */
enum class CaptchaManualReason {
    AutoDisabled,
    NotCalibrated,
    LowConfidence,
    Unsupported,
    AutoAlreadyUsed,
    AutoDisabledAfterWrongAnswer,
    SolverAlreadyRanForChallenge,
    /** Gateway/FFI failure before any outcome; manual entry still works. */
    GatewayFailed,
}

/** Mirrors Rust `ChallengeOutcome`. [AutoFilled] is only a pre-fill the
 * student reviews/edits; it is never submitted by the solver or this UI.
 * The answer is redacted from [toString], as in Rust's `Debug`. */
sealed interface CaptchaChallengeOutcome {
    class AutoFilled(val answer: String, val confidenceMilli: Int) : CaptchaChallengeOutcome {
        override fun equals(other: Any?): Boolean =
            other is AutoFilled && answer == other.answer && confidenceMilli == other.confidenceMilli

        override fun hashCode(): Int = 31 * answer.hashCode() + confidenceMilli

        override fun toString(): String =
            "AutoFilled(answerLen=${answer.length}, confidenceMilli=$confidenceMilli)"
    }

    data class ManualRequired(val reason: CaptchaManualReason) : CaptchaChallengeOutcome
}

/** One fetched captcha challenge: its id (fresh per image; a refresh or a
 * wrong-captcha re-challenge carries a new id) and the image to show. Image
 * bytes stay with the gateway/Rust solver; the UI only renders. */
data class CaptchaChallengeUi(
    val challengeId: Long,
    val image: ImageBitmap?,
)

/**
 * The gateway the FFI layer will implement over the Rust `LoginFlow`.
 * [fetchChallenge] gets a fresh challenge image (no credential submitted, no
 * budget consumed); [solve] runs the solver once for that challenge and
 * returns the pre-fill/manual decision. Neither call submits a login, and
 * neither ever receives the username or password.
 *
 * Public (with [CaptchaChallengeUi], [CaptchaChallengeOutcome] and
 * [CaptchaManualReason], which its signatures expose): [LoginScreen] is the
 * module's public entry point for the shell, so its gateway parameter type
 * cannot be internal, and the FFI implementation will live outside this
 * module. Everything else in this seam — gates, controller, state — stays
 * internal.
 */
interface LoginFlowGateway {
    suspend fun fetchChallenge(): CaptchaChallengeUi

    suspend fun solve(challenge: CaptchaChallengeUi): CaptchaChallengeOutcome
}

/** Immutable view of the challenge UI state, for Compose to render. */
internal data class CaptchaLoginState(
    val answer: String = "",
    val autoStatus: CaptchaAutoStatus = CaptchaAutoStatus.NotTried,
    val challengeId: Long? = null,
    val autoAttemptsUsed: Int = 0,
)

/**
 * Pure UI-side state machine for one login session's captcha leg (unit
 * tested; no Compose, no I/O, no credentials). [enabled]/[calibrated]
 * default to the shipped constants — tests pass explicit values to exercise
 * the full policy table, exactly like Rust `LoginFlow::with_policy`;
 * production must never pass `calibrated = true` before calibration exists.
 */
internal class CaptchaLoginController(
    private val enabled: Boolean = AUTO_CAPTCHA_ENABLED,
    private val calibrated: Boolean = AUTO_CAPTCHA_CALIBRATED,
) {
    private var answer = ""
    private var autoStatus: CaptchaAutoStatus = CaptchaAutoStatus.NotTried
    private var challengeId: Long? = null
    private var pendingAutoAnswer: String? = null
    private var autoAttemptsUsed = 0
    private var autoDisabledAfterWrong = false

    fun snapshot(): CaptchaLoginState = CaptchaLoginState(
        answer = answer,
        autoStatus = autoStatus,
        challengeId = challengeId,
        autoAttemptsUsed = autoAttemptsUsed,
    )

    /** Solver is about to run for a fresh challenge; manual field stays live. */
    fun onChecking() {
        autoStatus = CaptchaAutoStatus.Checking
    }

    /**
     * A challenge outcome arrived. Same [challengeId] as the current one
     * (UI re-entry) changes nothing — the solver never re-runs for one image
     * and a student's edit is never overwritten. A fresh challenge clears
     * the old answer, then pre-fills only if policy allows; every other
     * path lands on manual entry with an empty, editable field.
     */
    fun onChallenge(challengeId: Long, outcome: CaptchaChallengeOutcome): CaptchaLoginState {
        if (challengeId == this.challengeId) return snapshot()
        this.challengeId = challengeId
        answer = ""
        pendingAutoAnswer = null
        val manual = CaptchaAutoStatus.ManualRequired
        autoStatus = when {
            outcome !is CaptchaChallengeOutcome.AutoFilled -> manual
            !enabled -> manual
            // Uncalibrated accuracy spends no credential budget, even if a
            // gateway wrongly returns a confident answer.
            !calibrated -> manual
            autoDisabledAfterWrong -> manual
            autoAttemptsUsed >= MAX_AUTO_CAPTCHA_ATTEMPTS_PER_LOGIN -> manual
            outcome.answer.isEmpty() -> manual
            else -> {
                answer = outcome.answer.take(MAX_CAPTCHA_ANSWER_LENGTH)
                pendingAutoAnswer = answer
                CaptchaAutoStatus.AutoFilled
            }
        }
        return snapshot()
    }

    /** Fetch/solve failed before an outcome: manual fallback, no crash, and
     * the challenge id is forgotten so a retry is a genuinely fresh image. */
    fun onGatewayFailed(): CaptchaLoginState {
        challengeId = null
        pendingAutoAnswer = null
        autoStatus = CaptchaAutoStatus.ManualRequired
        return snapshot()
    }

    /** Student typing/editing. Never transformed (charset/case uncaptured);
     * editing a pre-fill makes it a manual answer, as in Rust `submit`. */
    fun onAnswerChange(value: String): CaptchaLoginState {
        answer = value.take(MAX_CAPTCHA_ANSWER_LENGTH)
        if (autoStatus == CaptchaAutoStatus.AutoFilled && answer != pendingAutoAnswer) {
            autoStatus = CaptchaAutoStatus.Edited
        }
        return snapshot()
    }

    /**
     * The student tapped sign-in (the actual submit is the Rust attempt
     * gate's one permit, elsewhere). Counts the one auto attempt only when
     * the unedited pre-fill is what gets submitted; an edited or typed
     * answer is manual and spends no auto budget. Returns whether this
     * attempt was auto, so a wrong-captcha outcome can be reported back
     * through [onWrongCaptcha]. A second tap counts nothing: the pending
     * pre-fill is consumed here.
     */
    fun recordSubmitTap(): Boolean {
        val wasAuto = pendingAutoAnswer != null &&
            answer == pendingAutoAnswer &&
            autoAttemptsUsed < MAX_AUTO_CAPTCHA_ATTEMPTS_PER_LOGIN
        if (wasAuto) autoAttemptsUsed++
        pendingAutoAnswer = null
        return wasAuto
    }

    /** ERP said the captcha was wrong. A wrong auto-filled answer disables
     * auto-fill for the rest of this login session; the next challenge is
     * typed manually. No retry loop exists at any layer. */
    fun onWrongCaptcha(wasAuto: Boolean) {
        if (wasAuto) autoDisabledAfterWrong = true
        pendingAutoAnswer = null
    }

    /** Genuinely new login session: per-login auto budget and self-disable
     * reset. The Rust attempt gate's budget/cooldown deliberately do not. */
    fun resetForNewLogin() {
        answer = ""
        autoStatus = CaptchaAutoStatus.NotTried
        challengeId = null
        pendingAutoAnswer = null
        autoAttemptsUsed = 0
        autoDisabledAfterWrong = false
    }
}

/** Real login may start only behind its hard gate AND with a wired gateway.
 * Both are absent today, so this is false and the UI stays demo-only. */
internal fun canStartRealLogin(gatewayPresent: Boolean): Boolean =
    REAL_ERP_LOGIN_ENABLED && gatewayPresent

internal const val MAX_CAPTCHA_ANSWER_LENGTH = 16
