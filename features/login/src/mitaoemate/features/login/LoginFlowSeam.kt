package mitaoemate.features.login

import androidx.compose.ui.graphics.ImageBitmap

/**
 * Kotlin side of the Rust login-flow seam (`rust/erp-proto/src/login_flow.rs`
 * `LoginFlow`, solver policy in `captcha_solver.rs`).
 *
 * Real ERP login is enabled for the manual-captcha flow
 * ([REAL_ERP_LOGIN_ENABLED] is true: the credential fields render and
 * the student types the captcha himself), and auto-captcha stays
 * uncalibrated ([AUTO_CAPTCHA_CALIBRATED] is false: no labelled ERP
 * captcha sample has been captured, so no auto-filled answer may be
 * used — the core's solver declines, and [FfiLoginFlowGateway] maps
 * any auto outcome to manual regardless; the manual field is always
 * present and always editable). [FfiLoginFlowGateway] implements
 * [LoginFlowGateway] over the core session owner's login exports
 * (`rust/mmate-ffi/src/account.rs` — `fetchLoginChallenge` /
 * `refreshLoginCaptcha` / `submitLogin`), which hold the pending
 * session, install and save it on success, and persist the attempt
 * gate; the standalone `ErpLoginFlow` exports are no longer used by
 * Kotlin. The shell passes the gateway in. One student tap is one
 * gated POST; there is no retry at any layer.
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

/** Mirrors Rust `MIN_CONFIDENCE_MILLI`: below this per-mille confidence an
 * answer is low-confidence manual entry, never a pre-fill. The controller
 * re-checks it (and the 0..1000 range) so a misbehaving gateway cannot
 * spend the one auto attempt on an answer Rust would have declined. */
internal const val MIN_CAPTCHA_CONFIDENCE_MILLI = 900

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
 * wrong-captcha re-challenge carries a new id), the image to show, which
 * fields the served form actually carries, and the pre-fill/manual
 * decision (manual while uncalibrated — see [FfiLoginFlowGateway]).
 * A null [image] with [hasCaptcha] true is a gateway failure, not a
 * challenge the student can answer. */
data class CaptchaChallengeUi(
    val challengeId: Long,
    val image: ImageBitmap?,
    val hasCaptcha: Boolean,
    val hasRememberMe: Boolean,
    val outcome: CaptchaChallengeOutcome,
)

/**
 * Why a login operation failed, at the granularity the UI's next step
 * needs — mirroring the core FFI `LoginFailureKind` one for one, so
 * captcha-wrong, gate cooldown, ERP lockout, attempt-in-flight and
 * outcome-unknown each reach the student as their own message instead
 * of one generic failure. [FfiLoginFlowGateway] maps the structured
 * `LoginFetch.Failed` kind directly, and classifies the core's thrown
 * `CoreError` (whose `Other` reason is the core's own student-facing
 * wording for exactly these cases) into the same kinds without ever
 * surfacing that wording. No variant carries ERP wording or anything
 * the student typed; the only payload is a core-reported wait
 * ([LoginFetchResult.Failed.retryAfterSeconds] /
 * [LoginSubmitResult.Failed.retryAfterSeconds]), never a guessed one.
 */
enum class LoginFailureKind {
    Network,
    InvalidCredentials,
    /** The captcha answer was wrong; the password may still be right.
     * Distinct from [InvalidCredentials] so the student is not told to
     * re-check a password the ERP never judged. */
    CaptchaWrong,
    /** The ERP wants the captcha from its login page before proceeding. */
    CaptchaRequired,
    /** The password itself expired; only changing it on the ERP helps. */
    PasswordExpired,
    /** ERP-side lockout after too many failed attempts. */
    LockedOut,
    /** Attempt-gate cooldown: nothing was sent, wait before the next tap. */
    CoolingDown,
    /** A submit is already in flight; this tap sent nothing. */
    AttemptInFlight,
    /** The POST was sent but its outcome is unconfirmed; never auto-retried. */
    OutcomeUnknown,
    ErpUnavailable,
    /** The login page/response no longer matches a known layout. */
    LayoutChanged,
    /** Refused before anything was sent: no pending challenge to
     * submit/refresh against, or the session expired. The UI returns
     * to the credentials step for a fresh fetch. */
    InvalidArgument,
    Other,
}

/**
 * Whether a submit (or refresh) failure of [kind] is an attempt-gate
 * refusal: the gate refused the tap before anything was sent to the
 * ERP, so the core keeps the pending challenge (credentials and
 * captcha image) alive and the UI must stay on the captcha step.
 * Bouncing to the credentials step for these kinds discarded a live
 * challenge and forced a password re-entry loop — re-type password,
 * fetch a fresh challenge, tap, be refused again — while the wait the
 * gate asked for never got a chance to run out on the step where the
 * student already was. Every other kind either sent the attempt
 * (judged, or outcome unknown) or lost the pending challenge, so the
 * next attempt genuinely starts from a fresh fetch.
 */
internal fun isGateRefusal(kind: LoginFailureKind): Boolean = when (kind) {
    LoginFailureKind.CoolingDown,
    LoginFailureKind.LockedOut,
    LoginFailureKind.AttemptInFlight -> true
    LoginFailureKind.Network,
    LoginFailureKind.InvalidCredentials,
    LoginFailureKind.CaptchaWrong,
    LoginFailureKind.CaptchaRequired,
    LoginFailureKind.PasswordExpired,
    LoginFailureKind.OutcomeUnknown,
    LoginFailureKind.ErpUnavailable,
    LoginFailureKind.LayoutChanged,
    LoginFailureKind.InvalidArgument,
    LoginFailureKind.Other -> false
}

/**
 * The wait the UI counts down (sign-in disabled) after a gate refusal:
 * the core-reported [retryAfterSeconds] for a cooling/locked gate, or
 * null when the core reported no wait — the UI never guesses one, and
 * an unknown wait must not disable sign-in indefinitely; the core gate
 * stays authoritative and simply refuses an early tap again, on the
 * same captcha step. Attempt-in-flight carries no wait to count: the
 * attempt already running decides when it finishes.
 */
internal fun gateWaitSeconds(kind: LoginFailureKind, retryAfterSeconds: Long?): Long? =
    retryAfterSeconds?.takeIf {
        it > 0 && (kind == LoginFailureKind.CoolingDown || kind == LoginFailureKind.LockedOut)
    }

/** A form field a login failure may be attached to (semantics `error`
 * plus the visual error state), as opposed to the live-region message
 * under the form, which always carries the failure. */
internal enum class LoginErrorField { Username, Password, Captcha }

/**
 * Which field(s) a failure of [kind] invalidates. Only a failure that
 * actually judged a field marks it: invalid credentials judged the
 * pair (the ERP does not say which half was wrong, so neither field
 * alone is blamed), an expired password judged the password, and a
 * captcha failure judged the captcha answer. Everything else —
 * network/reachability, cooldown, lockout, attempt-in-flight,
 * outcome-unknown, ERP/layout/session problems and the unclassified
 * kind — judged no field, so it is announced by the live region only
 * and no field is marked invalid for it.
 */
internal fun loginErrorFields(kind: LoginFailureKind?): Set<LoginErrorField> = when (kind) {
    LoginFailureKind.InvalidCredentials -> setOf(LoginErrorField.Username, LoginErrorField.Password)
    LoginFailureKind.PasswordExpired -> setOf(LoginErrorField.Password)
    LoginFailureKind.CaptchaWrong, LoginFailureKind.CaptchaRequired -> setOf(LoginErrorField.Captcha)
    LoginFailureKind.Network,
    LoginFailureKind.LockedOut,
    LoginFailureKind.CoolingDown,
    LoginFailureKind.AttemptInFlight,
    LoginFailureKind.OutcomeUnknown,
    LoginFailureKind.ErpUnavailable,
    LoginFailureKind.LayoutChanged,
    LoginFailureKind.InvalidArgument,
    LoginFailureKind.Other,
    null -> emptySet()
}

/** Result of fetching/refreshing a challenge. */
sealed interface LoginFetchResult {
    data class Challenge(val challenge: CaptchaChallengeUi) : LoginFetchResult

    /** The session already authenticates; no captcha needed. */
    data object AlreadySignedIn : LoginFetchResult

    data class Failed(
        val kind: LoginFailureKind,
        /** Core-reported wait before the next tap may retry
         * (cooldown/lockout), or null when the core reported none —
         * the UI must not guess a duration. */
        val retryAfterSeconds: Long? = null,
    ) : LoginFetchResult
}

/** Result of the one gated submit. */
sealed interface LoginSubmitResult {
    data object Success : LoginSubmitResult

    data class Failed(
        val kind: LoginFailureKind,
        /** Core-reported wait before the next tap may retry
         * (cooldown/lockout), or null when the core reported none —
         * the UI must not guess a duration. */
        val retryAfterSeconds: Long? = null,
    ) : LoginSubmitResult
}

/**
 * The gateway over the core login exports ([FfiLoginFlowGateway]).
 * The flow is two student taps, mirroring the core pending session:
 * [fetchChallenge] takes the typed username/password (held by the
 * core for the submit; no password is sent to the ERP and no attempt
 * budget is consumed by the fetch) and answers the manual-captcha
 * challenge — or [LoginFetchResult.AlreadySignedIn], when the core
 * already installed and saved the session and no captcha is needed.
 * [refreshChallenge] re-fetches just the image for the pending
 * challenge. [submit] is the one gated login attempt, with only the
 * captcha answer the student typed, and may be called only from the
 * student's sign-in tap; on success the core installs and saves the
 * session itself. No retry exists at any layer; a failed submit
 * consumed the pending challenge — except a gate refusal
 * ([isGateRefusal]), which sent nothing and leaves the challenge
 * pending — so the next attempt after any other failure is a fresh
 * [fetchChallenge] and a fresh tap. There is no reset: the core
 * attempt gate's budget/cooldown deliberately survive every fetch.
 *
 * Public (with the result types its signatures expose): [LoginScreen]
 * is the module's public entry point for the shell, so its gateway
 * parameter type cannot be internal. Everything else in this seam —
 * gates, controller, state — stays internal.
 */
interface LoginFlowGateway {
    suspend fun fetchChallenge(username: String, password: String): LoginFetchResult

    suspend fun refreshChallenge(): LoginFetchResult

    suspend fun submit(
        captchaAnswer: String,
        rememberMe: Boolean,
    ): LoginSubmitResult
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
    private var statusBeforeChecking: CaptchaAutoStatus? = null

    fun snapshot(): CaptchaLoginState = CaptchaLoginState(
        answer = answer,
        autoStatus = autoStatus,
        challengeId = challengeId,
        autoAttemptsUsed = autoAttemptsUsed,
    )

    /** Solver is about to run for a fresh challenge; manual field stays live. */
    fun onChecking() {
        if (autoStatus != CaptchaAutoStatus.Checking) statusBeforeChecking = autoStatus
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
        if (challengeId == this.challengeId) {
            // A refresh that came back with the same image must not strand
            // the status at Checking: restore what the check interrupted
            // (an edit made while checking still counts as edited).
            if (autoStatus == CaptchaAutoStatus.Checking) {
                val prior = statusBeforeChecking ?: CaptchaAutoStatus.ManualRequired
                autoStatus = if (prior == CaptchaAutoStatus.AutoFilled && answer != pendingAutoAnswer) {
                    CaptchaAutoStatus.Edited
                } else {
                    prior
                }
            }
            statusBeforeChecking = null
            return snapshot()
        }
        statusBeforeChecking = null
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
            // Low (or out-of-range) confidence is manual, whatever the
            // gateway labelled it: pre-filling it would spend the one
            // auto attempt on an answer below Rust's confidence gate.
            outcome.confidenceMilli !in MIN_CAPTCHA_CONFIDENCE_MILLI..1000 -> manual
            // Blank is no answer, whitespace/control characters cannot be
            // part of one, and an over-long one must go manual whole:
            // truncating it would pre-fill a wrong answer as the one auto try.
            outcome.answer.isBlank() || outcome.answer.length > MAX_CAPTCHA_ANSWER_LENGTH ||
                outcome.answer.any { it.isWhitespace() || it.isISOControl() } -> manual
            else -> {
                answer = outcome.answer
                pendingAutoAnswer = answer
                CaptchaAutoStatus.AutoFilled
            }
        }
        return snapshot()
    }

    /** A refresh failed but the previous challenge is still live in Rust
     * (its pending form is restored on refresh failure): keep the shown
     * image and typed answer, restore the status the check interrupted. */
    fun onCheckAborted(): CaptchaLoginState {
        if (autoStatus == CaptchaAutoStatus.Checking) {
            val prior = statusBeforeChecking ?: CaptchaAutoStatus.ManualRequired
            autoStatus = if (prior == CaptchaAutoStatus.AutoFilled && answer != pendingAutoAnswer) {
                CaptchaAutoStatus.Edited
            } else {
                prior
            }
        }
        statusBeforeChecking = null
        return snapshot()
    }

    /** Fetch/solve failed before an outcome: manual fallback, no crash, and
     * the challenge id is forgotten so a retry is a genuinely fresh image.
     * The answer is cleared too: whatever was typed belonged to the previous
     * image (or none), never provably to the one now shown. */
    fun onGatewayFailed(): CaptchaLoginState {
        statusBeforeChecking = null
        answer = ""
        challengeId = null
        pendingAutoAnswer = null
        autoStatus = CaptchaAutoStatus.ManualRequired
        return snapshot()
    }

    /** Student typing/editing. Never transformed (charset/case uncaptured);
     * editing a pre-fill makes it a manual answer, as in Rust `submit`. */
    fun onAnswerChange(value: String): CaptchaLoginState {
        // Cap without splitting a surrogate pair: a lone high surrogate
        // at the cap is not a character the student typed or can submit.
        answer = value.take(MAX_CAPTCHA_ANSWER_LENGTH)
            .let { if (it.isNotEmpty() && it.last().isHighSurrogate()) it.dropLast(1) else it }
        if (autoStatus == CaptchaAutoStatus.AutoFilled && answer != pendingAutoAnswer) {
            autoStatus = CaptchaAutoStatus.Edited
        } else if (autoStatus == CaptchaAutoStatus.Edited && pendingAutoAnswer != null && answer == pendingAutoAnswer) {
            // Edited back to the exact pre-fill: it is the auto answer again,
            // and recordSubmitTap will count it as one — the status must agree.
            autoStatus = CaptchaAutoStatus.AutoFilled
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
        // The shown answer is known wrong now: it must not keep the
        // "auto-filled — check it" status (or Edited, which implies the
        // student's own correction) until the fresh challenge lands.
        // The challenge id stays, so this image is never re-solved.
        if (autoStatus == CaptchaAutoStatus.AutoFilled || autoStatus == CaptchaAutoStatus.Edited) {
            autoStatus = CaptchaAutoStatus.ManualRequired
        }
        statusBeforeChecking = null
    }

    /**
     * The attempt gate refused the submit tap before anything was sent
     * ([isGateRefusal]): the core preserved the pending challenge, so
     * the challenge id — and the image the screen is showing for it —
     * stay, and the student waits on the captcha step instead of
     * re-typing the password. The typed answer stays too for a
     * cooldown or an attempt already in flight: nothing judged it, it
     * still belongs to the shown image, and the next tap after the
     * wait submits exactly it. A lockout clears it instead: that wait
     * can be long or unknown, so the student re-checks the image (or
     * takes a new one) and re-types, rather than submitting a stale
     * answer blind when the lock lifts — still without re-entering
     * the password. An auto-filled answer the refused tap counted is
     * refunded either way: nothing was sent, so the one auto attempt
     * was not spent; a kept answer becomes the pending pre-fill again,
     * a cleared one leaves manual entry.
     */
    fun onGateRefusal(kind: LoginFailureKind, wasAuto: Boolean): CaptchaLoginState {
        statusBeforeChecking = null
        if (wasAuto && autoAttemptsUsed > 0) autoAttemptsUsed--
        if (kind == LoginFailureKind.LockedOut) {
            answer = ""
            pendingAutoAnswer = null
            if (autoStatus == CaptchaAutoStatus.AutoFilled || autoStatus == CaptchaAutoStatus.Edited) {
                autoStatus = CaptchaAutoStatus.ManualRequired
            }
        } else if (wasAuto) {
            pendingAutoAnswer = answer
        }
        return snapshot()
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
        statusBeforeChecking = null
    }
}

/** Real login may start only behind its gate AND with a wired gateway.
 * Both hold in the shipped build (the gate is open for the manual
 * flow and the shell passes [FfiLoginFlowGateway]); a missing gateway
 * still keeps the form unreachable rather than rendering a dead one. */
internal fun canStartRealLogin(gatewayPresent: Boolean): Boolean =
    REAL_ERP_LOGIN_ENABLED && gatewayPresent

internal const val MAX_CAPTCHA_ANSWER_LENGTH = 16
