package mitaoemate.features.login

import androidx.compose.ui.graphics.ImageBitmap
import kotlinx.coroutines.CancellationException
import mitaoemate.core.Core
import mitaoemate.core.CoreError
import mitaoemate.core.LoginCaptchaOutcome
import mitaoemate.core.LoginChallengeView
import mitaoemate.core.LoginFailureKind as FfiLoginFailureKind
import mitaoemate.core.LoginFetch
import mitaoemate.core.LoginManualReason
import mitaoemate.core.SignIn
import mitaoemate.data.AppCore
import mitaoemate.observability.Log
import mitaoemate.observability.flow
import mitaoemate.platform.isMissingPlatformApi

/**
 * [LoginFlowGateway] over the core session owner's login exports
 * (`rust/mmate-ffi/src/account.rs`): [Core.fetchLoginChallenge] holds
 * the typed credentials in the core's pending session and returns the
 * manual-captcha challenge (or `AlreadySignedIn`, when the core has
 * already installed and saved the session), [Core.refreshLoginCaptcha]
 * re-fetches just the image, and [Core.submitLogin] sends the one
 * gated attempt — on success the core installs and saves the session
 * itself, so the shell moves on through its phase transition, with no
 * separate adoption step here. This replaces the standalone
 * `ErpLoginFlow` exports (`rust/mmate-ffi/src/login.rs`), whose
 * successful submit authenticated only that handle; nothing in the
 * Kotlin login path references them any more.
 *
 * Live behind the open manual-login gate ([REAL_ERP_LOGIN_ENABLED]):
 * the shell constructs and passes this gateway, and [LoginScreen]
 * calls it only from the student's own taps. Constructing it touches
 * nothing — the core is resolved lazily on first use. The attempt
 * gate (budget/cooldown, persisted by the core) lives in the core
 * pending session, so it survives gateway recreation and a fresh
 * challenge fetch alike; there is deliberately no reset here, and no
 * retry: one submit tap is one gated POST.
 *
 * Failures reach the UI at full granularity ([LoginFailureKind]
 * mirrors the FFI kind one for one): the structured
 * `LoginFetch.Failed` arm maps directly, and a thrown [CoreError] is
 * classified by [loginFailureOf] — including the cases the core folds
 * into `CoreError.Other` (captcha wrong, gate cooldown/lockout,
 * attempt-in-flight, outcome-unknown, password-expired, layout
 * changed), whose reason there is the core's own student-facing
 * wording for exactly that case. The wording itself is never
 * surfaced or logged (an `Other` reason can also carry ERP text);
 * only the classified kind and a core-reported wait cross to the UI.
 *
 * Auto-captcha is not used: the core surfaces no auto-solver pre-fill
 * (its solver is uncalibrated and declines, so every challenge is
 * manual), and this gateway additionally maps any auto-filled outcome
 * to manual entry, so no auto answer can reach the field or a submit
 * even if the Rust side changes first. [submit] may be called only
 * from the student's sign-in tap; there is no retry here or below.
 */
class FfiLoginFlowGateway(
    private val core: suspend () -> Core = { AppCore.await() },
) : LoginFlowGateway {
    override suspend fun fetchChallenge(username: String, password: String): LoginFetchResult =
        mapFetch("login.fetch_challenge") { core, flowId ->
            core.fetchLoginChallenge(flowId, username, password)
        }

    override suspend fun refreshChallenge(): LoginFetchResult = try {
        // The core answers a bare challenge view here (no
        // AlreadySignedIn arm: refreshing presupposes a pending
        // challenge); failure is a thrown CoreError.
        val challenge = flow("login.refresh_captcha") { flowId ->
            core().refreshLoginCaptcha(flowId)
        }
        LoginFetchResult.Challenge(challenge.toUi())
    } catch (e: CancellationException) {
        throw e
    } catch (e: Throwable) {
        failureOf(e, "captcha refresh").let { LoginFetchResult.Failed(it.kind, it.retryAfterSeconds) }
    }

    override suspend fun submit(
        captchaAnswer: String,
        rememberMe: Boolean,
    ): LoginSubmitResult = try {
        when (flow("login.submit") { flowId -> core().submitLogin(flowId, captchaAnswer, rememberMe) }) {
            is SignIn.Done -> LoginSubmitResult.Success
            is SignIn.NeedsOtp -> {
                // MasterSoft sign-in has no emailed OTP and the core's
                // submit never answers this; if it ever does, it is a
                // plain failure here, never an OTP prompt invented by
                // the UI. The message/issued-at are not surfaced.
                Log.warn("ui.login", "core submit answered NeedsOtp; treating as failure")
                LoginSubmitResult.Failed(LoginFailureKind.Other)
            }
        }
    } catch (e: CancellationException) {
        throw e
    } catch (e: Throwable) {
        failureOf(e, "login submit").let { LoginSubmitResult.Failed(it.kind, it.retryAfterSeconds) }
    }

    private suspend fun mapFetch(
        flowName: String,
        call: suspend (Core, String) -> LoginFetch,
    ): LoginFetchResult = try {
        when (val fetch = flow(flowName) { flowId -> call(core(), flowId) }) {
            is LoginFetch.Challenge -> LoginFetchResult.Challenge(fetch.challenge.toUi())
            // The core already installed and saved the session; the
            // shell's phase transition is what shows the signed-in
            // screen, the screen only clears its form state.
            LoginFetch.AlreadySignedIn -> LoginFetchResult.AlreadySignedIn
            // The core exports throw CoreError instead of answering
            // this arm (it belongs to the standalone exports); map it
            // anyway so a future core change cannot crash the screen.
            is LoginFetch.Failed -> LoginFetchResult.Failed(fetch.kind.toUi())
        }
    } catch (e: CancellationException) {
        throw e
    } catch (e: Throwable) {
        failureOf(e, "captcha fetch").let { LoginFetchResult.Failed(it.kind, it.retryAfterSeconds) }
    }

    /**
     * A gateway failure at the UI's full granularity. An FFI/platform
     * LinkageError is a gateway failure like any Exception; other
     * Errors still escape. The exception text is never logged or
     * shown: it could embed typed credentials or ERP wording — only
     * the class (and, for a [CoreError], the classified kind) is logged.
     */
    private fun failureOf(e: Throwable, what: String): LoginFailure {
        if (e !is Exception && !e.isMissingPlatformApi()) throw e
        val failure = (e as? CoreError)?.let(::loginFailureOf) ?: LoginFailure(LoginFailureKind.Other)
        Log.warn("ui.login", "$what gateway failed: ${e::class.simpleName}", fields = mapOf("kind" to failure.kind.name))
        return failure
    }
}

/** A classified login failure: its kind, plus the core-reported wait
 * before the next tap may retry (cooldown/lockout) when the core
 * reported one. Never carries ERP wording or anything typed. */
internal data class LoginFailure(
    val kind: LoginFailureKind,
    val retryAfterSeconds: Long? = null,
)

/**
 * The core's thrown [CoreError] at the granularity the login UI
 * branches on. The typed variants map directly. `CoreError.Other` is
 * where the core folds the login-specific failures, with its own
 * student-facing reason for each (`erp_client_error` in
 * `rust/mmate-core/src/session.rs`, plus the `ErpError` display text
 * it forwards for password-expired / layout-changed): those exact
 * core wordings are classified back into their kinds here — captcha
 * wrong, captcha required, cooldown, lockout, attempt-in-flight,
 * outcome-unknown, password-expired, layout-changed — so each gets
 * its own UI message instead of one generic failure. The reason
 * itself is never surfaced or logged: an unrecognised `Other` (which
 * can carry ERP wording, e.g. an authentication-failed note) stays
 * [LoginFailureKind.Other]. A wait is read only from the core's own
 * "try again in N seconds" wording, never guessed. If the core ever
 * rewords a reason, that case degrades to the generic message, not
 * to a wrong one; structured kinds on the submit export would retire
 * this classification.
 */
internal fun loginFailureOf(error: CoreError): LoginFailure = when (error) {
    is CoreError.Offline -> LoginFailure(LoginFailureKind.Network)
    is CoreError.InvalidCredentials -> LoginFailure(LoginFailureKind.InvalidCredentials)
    is CoreError.ErpUnavailable -> LoginFailure(LoginFailureKind.ErpUnavailable)
    // No pending challenge (submit/refresh before a fetch, or after
    // the pending challenge was consumed): back to the credentials
    // step for a fresh fetch.
    is CoreError.NotSignedIn -> LoginFailure(LoginFailureKind.InvalidArgument)
    is CoreError.Other -> classifyCoreOtherReason(error.reason)
    else -> LoginFailure(LoginFailureKind.Other)
}

/** The login cases the core folds into `CoreError.Other`, recognised
 * by the core's exact reason prefixes (see [loginFailureOf]). */
private fun classifyCoreOtherReason(reason: String): LoginFailure = when {
    reason.startsWith("That captcha was incorrect") ->
        LoginFailure(LoginFailureKind.CaptchaWrong)
    reason.startsWith("ERP needs the captcha") ->
        LoginFailure(LoginFailureKind.CaptchaRequired)
    reason.startsWith("Your ERP password has expired") ->
        LoginFailure(LoginFailureKind.PasswordExpired)
    reason.startsWith("Your ERP account is locked") ->
        LoginFailure(LoginFailureKind.LockedOut, retryAfterSecondsIn(reason))
    reason.startsWith("Too many attempts") ->
        LoginFailure(LoginFailureKind.CoolingDown, retryAfterSecondsIn(reason))
    reason.startsWith("A sign-in attempt is already in progress") ->
        LoginFailure(LoginFailureKind.AttemptInFlight)
    reason.startsWith("The sign-in was sent but ERP's answer couldn't be") ->
        LoginFailure(LoginFailureKind.OutcomeUnknown)
    reason.startsWith("Couldn't read the ERP ") ->
        LoginFailure(LoginFailureKind.LayoutChanged)
    // No pending challenge / expired session, in the core's wording:
    // the UI's answer is the credentials step and a fresh captcha.
    reason.startsWith("Your ERP sign-in expired") ->
        LoginFailure(LoginFailureKind.InvalidArgument)
    else -> LoginFailure(LoginFailureKind.Other)
}

/** The wait in the core's "Try again in N seconds" wording, or null
 * when it printed none (an unknown lockout duration must not be
 * guessed). Bounded to a sane range so a reworded reason cannot put
 * an absurd number in front of the student. */
private fun retryAfterSecondsIn(reason: String): Long? {
    val marker = "Try again in "
    val start = reason.indexOf(marker)
    if (start < 0) return null
    val digits = reason.substring(start + marker.length).takeWhile { it.isDigit() }
    return digits.toLongOrNull()?.takeIf { it in 1..MAX_REPORTED_WAIT_SECONDS }
}

private const val MAX_REPORTED_WAIT_SECONDS = 86_400L

private fun LoginChallengeView.toUi(): CaptchaChallengeUi {
    val image = captchaImage?.let { decodeCaptchaImage(it) }
    return CaptchaChallengeUi(
        challengeId = challengeId.toLong(),
        // An undecodable image is no image: the screen treats a captcha
        // challenge without one as a gateway failure, never a manual
        // challenge over a placeholder the student cannot read.
        image = image,
        hasCaptcha = hasCaptcha,
        hasRememberMe = hasRememberMe,
        outcome = when (val outcome = outcome) {
            // Never surface an auto answer while uncalibrated (see class
            // doc): manual entry, empty field, no budget spent.
            is LoginCaptchaOutcome.AutoFilled ->
                CaptchaChallengeOutcome.ManualRequired(CaptchaManualReason.NotCalibrated)
            is LoginCaptchaOutcome.ManualRequired ->
                CaptchaChallengeOutcome.ManualRequired(outcome.reason.toUi())
        },
    )
}

private fun LoginManualReason.toUi(): CaptchaManualReason = when (this) {
    LoginManualReason.AUTO_DISABLED -> CaptchaManualReason.AutoDisabled
    LoginManualReason.NOT_CALIBRATED -> CaptchaManualReason.NotCalibrated
    LoginManualReason.LOW_CONFIDENCE -> CaptchaManualReason.LowConfidence
    LoginManualReason.UNSUPPORTED -> CaptchaManualReason.Unsupported
    LoginManualReason.AUTO_ALREADY_USED -> CaptchaManualReason.AutoAlreadyUsed
    LoginManualReason.AUTO_DISABLED_AFTER_WRONG_ANSWER -> CaptchaManualReason.AutoDisabledAfterWrongAnswer
    LoginManualReason.SOLVER_ALREADY_RAN_FOR_CHALLENGE -> CaptchaManualReason.SolverAlreadyRanForChallenge
    LoginManualReason.GATEWAY_FAILED -> CaptchaManualReason.GatewayFailed
}

/**
 * The FFI failure kind mapped onto the UI kind, one for one — no
 * collapse: captcha-wrong, cooldown, lockout and the rest each keep
 * their own message. Reachable through the `LoginFetch.Failed` arm;
 * the thrown-[CoreError] path classifies to the same kinds in
 * [loginFailureOf].
 */
internal fun FfiLoginFailureKind.toUi(): LoginFailureKind = when (this) {
    FfiLoginFailureKind.NETWORK -> LoginFailureKind.Network
    FfiLoginFailureKind.INVALID_CREDENTIALS -> LoginFailureKind.InvalidCredentials
    FfiLoginFailureKind.CAPTCHA_WRONG -> LoginFailureKind.CaptchaWrong
    FfiLoginFailureKind.CAPTCHA_REQUIRED -> LoginFailureKind.CaptchaRequired
    FfiLoginFailureKind.PASSWORD_EXPIRED -> LoginFailureKind.PasswordExpired
    FfiLoginFailureKind.LOCKED_OUT -> LoginFailureKind.LockedOut
    FfiLoginFailureKind.COOLING_DOWN -> LoginFailureKind.CoolingDown
    FfiLoginFailureKind.ATTEMPT_IN_FLIGHT -> LoginFailureKind.AttemptInFlight
    FfiLoginFailureKind.OUTCOME_UNKNOWN -> LoginFailureKind.OutcomeUnknown
    FfiLoginFailureKind.ERP_UNAVAILABLE -> LoginFailureKind.ErpUnavailable
    FfiLoginFailureKind.LAYOUT_CHANGED -> LoginFailureKind.LayoutChanged
    FfiLoginFailureKind.INVALID_ARGUMENT -> LoginFailureKind.InvalidArgument
    FfiLoginFailureKind.OTHER -> LoginFailureKind.Other
}

/**
 * Decode a captcha image for display, or null when it is not a
 * decodable raster within sane dimensions. The bytes are already
 * capped in Rust (512 KiB); the dimension cap here stops a small
 * compressed image from expanding into a huge bitmap.
 */
internal expect fun decodeCaptchaImage(bytes: ByteArray): ImageBitmap?

internal const val MAX_CAPTCHA_IMAGE_WIDTH = 2048
internal const val MAX_CAPTCHA_IMAGE_HEIGHT = 1024
