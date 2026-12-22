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
 * Wired but unreachable while [REAL_ERP_LOGIN_ENABLED] is false: the
 * shell constructs and passes this gateway, and [LoginScreen] calls it
 * only behind that gate. Constructing it touches nothing — the core is
 * resolved lazily on first use. The attempt gate (budget/cooldown,
 * persisted by the core) lives in the core pending session, so it
 * survives gateway recreation and a fresh challenge fetch alike;
 * there is deliberately no reset here.
 *
 * Failures arrive as the core's thrown [CoreError], exactly as
 * `signIn` returns them, and are mapped to the coarse
 * [LoginFailureKind] the UI branches on. That mapping is lossy by
 * design of the core surface: captcha-wrong, gate cooldown/lockout,
 * attempt-in-flight, outcome-unknown, layout-changed and
 * password-expired all collapse into [LoginFailureKind.Other] (the
 * core folds them into `CoreError.Other`), and no ERP wording or
 * typed credential is ever surfaced or logged. Structured login
 * failure kinds from the core are a gate-flip prerequisite if the UI
 * is to tell those apart again (see CaptchaChallenge.kt).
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
        LoginFetchResult.Failed(failureKindOf(e, "captcha refresh"))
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
        LoginSubmitResult.Failed(failureKindOf(e, "login submit"))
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
        LoginFetchResult.Failed(failureKindOf(e, "captcha fetch"))
    }

    /**
     * A gateway failure as the UI's coarse kind. An FFI/platform
     * LinkageError is a gateway failure like any Exception; other
     * Errors still escape. The exception text is never logged or
     * shown: it could embed typed credentials or ERP wording — only
     * the class (and, for a [CoreError], the mapped kind) is logged.
     */
    private fun failureKindOf(e: Throwable, what: String): LoginFailureKind {
        if (e !is Exception && !e.isMissingPlatformApi()) throw e
        val kind = (e as? CoreError)?.toUi() ?: LoginFailureKind.Other
        Log.warn("ui.login", "$what gateway failed: ${e::class.simpleName}", fields = mapOf("kind" to kind.name))
        return kind
    }
}

/**
 * The core's [CoreError] at the granularity the login UI branches on.
 * Everything the core folds into `Other` (captcha wrong, cooldown,
 * lockout, attempt in flight, outcome unknown, layout changed,
 * password expired) stays [LoginFailureKind.Other] here — see the
 * gateway doc. [CoreError.NotSignedIn] is the no-pending-challenge
 * refusal (submit/refresh before a fetch, or after the pending
 * challenge was consumed), which the UI answers by returning to the
 * credentials step for a fresh fetch.
 */
private fun CoreError.toUi(): LoginFailureKind = when (this) {
    is CoreError.Offline -> LoginFailureKind.Network
    is CoreError.InvalidCredentials -> LoginFailureKind.InvalidCredentials
    is CoreError.ErpUnavailable -> LoginFailureKind.ErpUnavailable
    is CoreError.NotSignedIn -> LoginFailureKind.InvalidArgument
    else -> LoginFailureKind.Other
}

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
 * The standalone exports' failure kind, mapped onto the coarse UI
 * kinds. Only reachable through the defensive `LoginFetch.Failed`
 * arm above — the core exports throw [CoreError] instead — so the
 * kinds the core surface cannot express collapse exactly as they do
 * in [CoreError.toUi].
 */
private fun FfiLoginFailureKind.toUi(): LoginFailureKind = when (this) {
    FfiLoginFailureKind.NETWORK -> LoginFailureKind.Network
    FfiLoginFailureKind.INVALID_CREDENTIALS -> LoginFailureKind.InvalidCredentials
    FfiLoginFailureKind.ERP_UNAVAILABLE -> LoginFailureKind.ErpUnavailable
    FfiLoginFailureKind.INVALID_ARGUMENT -> LoginFailureKind.InvalidArgument
    FfiLoginFailureKind.CAPTCHA_WRONG,
    FfiLoginFailureKind.CAPTCHA_REQUIRED,
    FfiLoginFailureKind.PASSWORD_EXPIRED,
    FfiLoginFailureKind.LOCKED_OUT,
    FfiLoginFailureKind.COOLING_DOWN,
    FfiLoginFailureKind.ATTEMPT_IN_FLIGHT,
    FfiLoginFailureKind.OUTCOME_UNKNOWN,
    FfiLoginFailureKind.LAYOUT_CHANGED,
    FfiLoginFailureKind.OTHER,
    -> LoginFailureKind.Other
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
