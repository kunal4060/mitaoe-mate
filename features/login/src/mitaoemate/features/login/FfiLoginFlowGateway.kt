package mitaoemate.features.login

import androidx.compose.ui.graphics.ImageBitmap
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import mitaoemate.core.Core
import mitaoemate.core.ErpLoginFlow
import mitaoemate.core.LoginCaptchaOutcome
import mitaoemate.core.LoginChallengeView
import mitaoemate.core.LoginFailureKind as FfiLoginFailureKind
import mitaoemate.core.LoginFetch
import mitaoemate.core.LoginManualReason
import mitaoemate.core.LoginSubmitOutcome
import mitaoemate.data.AppCore
import mitaoemate.observability.Log
import mitaoemate.platform.isMissingPlatformApi

/**
 * [LoginFlowGateway] over the Rust `ErpLoginFlow` FFI exports
 * (`rust/mmate-ffi/src/login.rs`), which drive the MasterSoft
 * `erp-client` login dance over the host NetPort: form discovered as
 * served, manual captcha always, one attempt-gate permit = one POST.
 *
 * Wired but unreachable while [REAL_ERP_LOGIN_ENABLED] is false: the
 * shell constructs and passes this gateway, and [LoginScreen] calls it
 * only behind that gate. Constructing it touches nothing — the FFI
 * handle is resolved lazily on first use, and the Rust client behind
 * it is process-wide, so the attempt gate's budget/cooldown survive
 * handle and gateway recreation.
 *
 * Auto-captcha is not used: the FFI layer hands `erp-client` a solver
 * that always declines (uncalibrated — no labelled ERP captcha sample
 * exists), and this gateway additionally maps any auto-filled outcome
 * to manual entry, so no auto answer can reach the field or a submit
 * even if the Rust side changes first. [submit] passes
 * `userInitiated = true` and may therefore be called only from the
 * student's sign-in tap; there is no retry here or below.
 */
class FfiLoginFlowGateway(
    private val core: suspend () -> Core = { AppCore.await() },
) : LoginFlowGateway {
    private val handleLock = Mutex()
    private var handle: ErpLoginFlow? = null

    private suspend fun handle(): ErpLoginFlow = handleLock.withLock {
        handle ?: core().loginFlow()?.also { handle = it }
            ?: error("login flow unavailable before core start")
    }

    override suspend fun fetchChallenge(): LoginFetchResult =
        mapFetch { it.fetchChallenge() }

    override suspend fun refreshChallenge(): LoginFetchResult =
        mapFetch { it.refreshChallenge() }

    override suspend fun submit(
        username: String,
        password: String,
        captchaAnswer: String,
        rememberMe: Boolean,
    ): LoginSubmitResult = try {
        when (val outcome = handle().submit(username, password, captchaAnswer, rememberMe, userInitiated = true)) {
            LoginSubmitOutcome.Success -> LoginSubmitResult.Success
            is LoginSubmitOutcome.Failed -> LoginSubmitResult.Failed(
                kind = outcome.kind.toUi(),
                retryAfterSecs = outcome.retryAfterSecs?.toLong(),
                untilUnix = outcome.untilUnix?.toLong(),
            )
        }
    } catch (e: CancellationException) {
        throw e
    } catch (e: Throwable) {
        // An FFI/platform LinkageError is a gateway failure like any
        // Exception; other Errors still escape. The exception text is
        // never logged or shown: it could embed typed credentials.
        if (e !is Exception && !e.isMissingPlatformApi()) throw e
        Log.warn("ui.login", "login submit gateway failed: ${e::class.simpleName}")
        LoginSubmitResult.Failed(LoginFailureKind.Other)
    }

    override suspend fun resetForNewLogin() {
        try {
            handle().resetForNewLogin()
        } catch (e: CancellationException) {
            throw e
        } catch (e: Throwable) {
            if (e !is Exception && !e.isMissingPlatformApi()) throw e
            Log.warn("ui.login", "login reset gateway failed: ${e::class.simpleName}")
        }
    }

    private suspend fun mapFetch(call: suspend (ErpLoginFlow) -> LoginFetch): LoginFetchResult = try {
        when (val fetch = call(handle())) {
            is LoginFetch.Challenge -> LoginFetchResult.Challenge(fetch.challenge.toUi())
            LoginFetch.AlreadySignedIn -> LoginFetchResult.AlreadySignedIn
            is LoginFetch.Failed -> LoginFetchResult.Failed(fetch.kind.toUi())
        }
    } catch (e: CancellationException) {
        throw e
    } catch (e: Throwable) {
        if (e !is Exception && !e.isMissingPlatformApi()) throw e
        Log.warn("ui.login", "captcha gateway failed: ${e::class.simpleName}")
        LoginFetchResult.Failed(LoginFailureKind.Other)
    }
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

private fun FfiLoginFailureKind.toUi(): LoginFailureKind = when (this) {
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
