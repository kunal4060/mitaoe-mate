package mitaoemate.features.login

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.autofill.ContentType
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.platform.*
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.contentType
import androidx.compose.ui.semantics.error
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.CalendarDays
import com.composables.icons.lucide.Check
import com.composables.icons.lucide.Eye
import com.composables.icons.lucide.EyeOff
import com.composables.icons.lucide.GraduationCap
import com.composables.icons.lucide.Info
import com.composables.icons.lucide.Lock
import com.composables.icons.lucide.Lucide
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import mitaoemate.core.ClientNotice
import mitaoemate.core.Core
import mitaoemate.core.SignIn
import mitaoemate.core.StatusFixAction
import mitaoemate.data.AppCore
import mitaoemate.data.AppStore
import mitaoemate.data.Problem
import mitaoemate.data.ProblemKind
import mitaoemate.data.attempt
import mitaoemate.data.problemOf
import mitaoemate.observability.Log
import mitaoemate.observability.flow
import mitaoemate.platform.Platform
import mitaoemate.platform.isMissingPlatformApi
import mitaoemate.platform.isTrustedRemoteConfigUrl
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Button
import mitaoemate.ui.ClientNoticeBanner
import mitaoemate.ui.ClientNoticeSheet
import mitaoemate.ui.LocalOpenNotice
import mitaoemate.ui.LocalOpenUpdateUrl
import mitaoemate.ui.LoginPausedCard
import mitaoemate.ui.ProblemBanner
import mitaoemate.ui.Space
import mitaoemate.ui.ToastTone
import mitaoemate.ui.neutralTone
import mitaoemate.ui.noticeById
import mitaoemate.ui.pausedFor
import mitaoemate.ui.AppStrings
import mitaoemate.ui.appStrings
import mitaoemate.ui.showToast

/**
 * Real ERP login is enabled for the manual-captcha flow
 * ([REAL_ERP_LOGIN_ENABLED] is true). The two-step form below is fully
 * wired — username/password first, then the manual captcha the student
 * types himself — over [FfiLoginFlowGateway] on the core session
 * owner's login exports (`fetchLoginChallenge` holds the typed
 * credentials in the core pending session and answers the challenge or
 * `AlreadySignedIn`; `submitLogin` sends the one gated attempt and the
 * core installs and saves the session, moving the shell on through its
 * phase transition). Manual captcha always, auto-captcha unused while
 * uncalibrated, submission only on the student's tap through the
 * attempt gate (one tap = one POST, no retry at any layer), no silent
 * re-login, no credential replay, no payment (fees stay read-only).
 * The demo account remains available below the form, labelled demo;
 * the two namespaces never cross (see DemoGate.kt). Login failures
 * reach the student at the granularity the core expresses — captcha
 * wrong, cooldown and lockout are distinct messages ([LoginFailureKind],
 * EN/HI/MR copy in LoginStrings.kt). The gate's terms are on
 * [REAL_ERP_LOGIN_ENABLED] in CaptchaChallenge.kt.
 */
internal sealed interface LoginPhase {
    data object Idle : LoginPhase

    data class Failed(val problem: Problem) : LoginPhase

    data object OpeningDemo : LoginPhase
}

/** The field a step change hands focus to (see the focus effect in
 * [LoginScreen]): the captcha answer on the way in, and on the way
 * back the password the student must re-type — or the username, when
 * returning is precisely to change the account. */
private enum class LoginFocusTarget { Username, Password, Captcha }

/**
 * Whether a gateway-success challenge cannot be shown: the form carries
 * a captcha but its image is missing/undecodable (null). Such a
 * challenge has already replaced the core's pending challenge, so any
 * previously shown image and typed answer no longer belong to it and
 * must never be submitted against it. Callers check this before
 * adopting the challenge's `hasCaptcha`/`hasRememberMe`: on an
 * unusable challenge the student stays on (fetch) or returns to
 * (refresh) the credentials step with the old image and answer
 * cleared, exactly as for any other gateway failure.
 */
internal fun isUnusableCaptchaChallenge(challenge: CaptchaChallengeUi): Boolean =
    challenge.hasCaptcha && challenge.image == null

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun LoginScreen(
    core: suspend () -> Core = { AppCore.await() },
    // Gateway over the core login exports; the shell passes
    // FfiLoginFlowGateway. The form below renders only behind
    // REAL_ERP_LOGIN_ENABLED and with a gateway present.
    loginFlow: LoginFlowGateway? = null,
    // Called after a sign-in the core has already installed (demo,
    // real submit, or an AlreadySignedIn fetch): the signed-in screen
    // itself comes from the core phase transition, this only lets the
    // shell reset its navigation stack for the new session.
    onSignedIn: () -> Unit,
) {
    val strings = appStrings
    val loginCopy = loginStrings(strings.appLanguage)
    val scheme = MaterialTheme.colorScheme
    val scope = rememberCoroutineScope()
    var phase by remember { mutableStateOf<LoginPhase>(LoginPhase.Idle) }
    // Real-login form state (manual captcha always; auto-captcha unused
    // while uncalibrated — see LoginFlowSeam.kt). Two steps, mirroring the core
    // pending session: credentials first (the fetch hands them to the
    // core, which holds them for the submit), then the captcha. The
    // password lives only in this state until the challenge lands —
    // then the core holds the only copy and this one is cleared — and
    // is never logged here; the core may save it sealed in the app's
    // protected storage on this phone to keep the student signed in,
    // which the disclaimer states conditionally. The fields carry username/
    // password autofill content types, so the student's own credential
    // manager may offer to fill (or keep) them; that stays between the
    // student and their manager, the app never reads it back.
    val realLoginEnabled = canStartRealLogin(gatewayPresent = loginFlow != null)
    val captchaController = remember { CaptchaLoginController() }
    var captchaState by remember { mutableStateOf(captchaController.snapshot()) }
    var captchaImage by remember { mutableStateOf<ImageBitmap?>(null) }
    var captchaLoading by remember { mutableStateOf(false) }
    var username by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var passwordVisible by remember { mutableStateOf(false) }
    var rememberMe by remember { mutableStateOf(false) }
    // False on the credentials step, true once a challenge is pending
    // in the core and the captcha step shows.
    var awaitingCaptcha by remember { mutableStateOf(false) }
    // Until the first challenge lands, assume the form carries a captcha
    // (the manual field is the base case) and no remember-me checkbox.
    var hasCaptcha by remember { mutableStateOf(true) }
    var hasRememberMe by remember { mutableStateOf(false) }
    var submitting by remember { mutableStateOf(false) }
    // Kind alongside the message: the kind decides which field(s), if
    // any, the failure invalidates (loginErrorFields); the message is
    // always announced by the live region under the form.
    var realLoginError by remember { mutableStateOf<RealLoginError?>(null) }
    // Core-reported gate wait still to run on the captcha step after a
    // cooling/locked refusal (gateWaitSeconds): while it counts down,
    // sign-in is disabled and the error text shows the seconds left,
    // so the wait runs out where the student already is instead of
    // each early tap bouncing them back to re-typing the password.
    // Zero when the core reported no wait — none is guessed, sign-in
    // stays tappable and the core gate refuses an early tap again on
    // this same step. The kind is kept so a captcha refresh during
    // the wait can re-show the wait instead of clearing it silently
    // while sign-in stays disabled.
    var gateWaitRemainingSeconds by remember { mutableStateOf(0L) }
    var gateWaitKind by remember { mutableStateOf<LoginFailureKind?>(null) }
    // Focus follows the step change, and only the step change: the
    // field the new step needs typed first takes focus, instead of
    // focus dying with the field that just left composition (the
    // password field on the way to the captcha, the captcha answer
    // on the way back) and leaving the student to hunt for the next
    // field by touch or screen-reader swipe. Null until a step
    // change sets it, so first composition never pops the keyboard
    // unasked, and cleared again when the form is cleared for a
    // signed-in session, so no field behind that screen grabs focus
    // either. Focus only: the keyboard actions stay Next/Done and
    // submission stays the button tap below, never the keyboard.
    val usernameFocus = remember { FocusRequester() }
    val passwordFocus = remember { FocusRequester() }
    val captchaFocus = remember { FocusRequester() }
    var stepFocusTarget by remember { mutableStateOf<LoginFocusTarget?>(null) }
    LaunchedEffect(awaitingCaptcha, stepFocusTarget) {
        val requester = when (stepFocusTarget) {
            LoginFocusTarget.Username -> usernameFocus
            LoginFocusTarget.Password -> passwordFocus
            LoginFocusTarget.Captcha -> captchaFocus
            null -> null
        }
        // runCatching as in ErpSearch: a pause or a closed gate can
        // leave the target uncomposed when the effect runs, and an
        // unattached requester throws instead of declining.
        requester?.let { runCatching { it.requestFocus() } }
    }
    // The gate-wait countdown. Keyed on "a wait is running", not the
    // seconds themselves, so ticking does not restart the effect; a
    // fresh refusal that extends the wait is picked up by the loop's
    // next read. When the wait runs out the cooling/locked error goes
    // with it — its "try again in N seconds" is spent — and sign-in
    // re-enables on the same captcha step. Drift against the core's
    // own clock is harmless: an early tap is refused again, here.
    LaunchedEffect(gateWaitRemainingSeconds > 0) {
        while (gateWaitRemainingSeconds > 0) {
            delay(1000)
            if (gateWaitRemainingSeconds > 0) gateWaitRemainingSeconds--
        }
        if (gateWaitKind != null && realLoginError?.kind == gateWaitKind) {
            realLoginError = null
        }
        gateWaitKind = null
    }

    fun showRealLoginError(kind: LoginFailureKind, retryAfterSeconds: Long? = null) {
        realLoginError = RealLoginError(kind, loginFailureMessage(loginCopy, strings, kind, retryAfterSeconds))
    }

    // Start (or extend) the captcha-step gate wait from a refusal's
    // core-reported retry-after; a refusal with no reported wait
    // starts no countdown (gateWaitSeconds).
    fun noteGateWait(kind: LoginFailureKind, retryAfterSeconds: Long?) {
        gateWaitSeconds(kind, retryAfterSeconds)?.let { wait ->
            gateWaitKind = kind
            gateWaitRemainingSeconds = wait
        }
    }

    fun clearGateWait() {
        gateWaitRemainingSeconds = 0
        gateWaitKind = null
    }

    fun clearRealLoginSecrets() {
        password = ""
        passwordVisible = false
        // Signed in (or demo): the step reset must not hand focus to
        // a credentials field behind the signed-in screen.
        stepFocusTarget = null
        awaitingCaptcha = false
        clearGateWait()
        captchaController.resetForNewLogin()
        captchaState = captchaController.snapshot()
        captchaImage = null
    }

    // Back to the credentials step (a failed submit consumed the
    // pending challenge, a refreshed challenge arrived unusable, or
    // the student wants to change the username): the shown image and
    // typed answer are dead, the password field is already empty (the
    // core held the only copy), and the username stays so only the
    // password is re-typed for a fresh fetch. The controller's
    // per-login auto state deliberately survives — this is the same
    // login session, not a new one. Focus lands on the password, the
    // one field that must be re-typed (and the field carrying the
    // error semantics when the failure judged it) — except a
    // deliberate change of account, which focuses the username the
    // student came back to change. A gate refusal never comes through
    // here: it sent nothing, the core preserved the pending
    // challenge, and the student waits it out on the captcha step
    // (isGateRefusal) instead of re-entering the password in a loop.
    // Leaving the step deliberately ends any gate-wait countdown on
    // screen; the core gate itself is untouched and refuses an early
    // submit on the next challenge just the same.
    fun backToCredentials(focusTarget: LoginFocusTarget = LoginFocusTarget.Password) {
        stepFocusTarget = focusTarget
        awaitingCaptcha = false
        clearGateWait()
        password = ""
        passwordVisible = false
        captchaImage = null
        captchaState = captchaController.onGatewayFailed()
    }

    fun notifySignedIn() {
        runCatching { onSignedIn() }
            .onFailure { Log.warn("ui.login", "onSignedIn failed: ${it::class.simpleName}") }
    }

    // Step one, the student's Continue tap: hand the typed credentials
    // to the core, which holds them in its pending session and answers
    // the manual-captcha challenge — or AlreadySignedIn, when its jar
    // already authenticates and it has installed and saved the session
    // (no password was sent, no budget consumed either way). Nothing
    // fetches before this tap: there is no challenge to show until the
    // student has typed credentials and asked to continue. Any gateway
    // failure stays on this step with its own message — never a crash,
    // never a retry loop. The password stays typed for the next tap
    // only when nothing judged it (a reachability failure sent no
    // attempt); a judged password or a cooling/locked gate clears it.
    fun fetchRealChallenge() {
        val gateway = loginFlow ?: return
        if (!realLoginEnabled || awaitingCaptcha || captchaLoading || submitting) return
        val user = username.trim()
        val pass = password
        if (user.isEmpty() || pass.isEmpty()) return
        captchaLoading = true
        realLoginError = null
        captchaController.onChecking()
        captchaState = captchaController.snapshot()
        scope.launch {
            try {
                val result = withContext(Dispatchers.IO) { gateway.fetchChallenge(user, pass) }
                when (result) {
                    is LoginFetchResult.Challenge -> {
                        val challenge = result.challenge
                        if (isUnusableCaptchaChallenge(challenge)) {
                            // No image to type from: a gateway failure, not
                            // a manual challenge over a placeholder. Stay
                            // on the credentials step; a fresh Continue
                            // tap fetches a fresh challenge. The unusable
                            // challenge's hasCaptcha/hasRememberMe are not
                            // adopted.
                            captchaImage = null
                            captchaState = captchaController.onGatewayFailed()
                            showRealLoginError(LoginFailureKind.Other)
                        } else {
                            hasCaptcha = challenge.hasCaptcha
                            hasRememberMe = challenge.hasRememberMe
                            // The core pending session holds the
                            // credentials now; this screen's password
                            // copy is cleared before the captcha step.
                            password = ""
                            passwordVisible = false
                            captchaImage = challenge.image
                            captchaState = captchaController.onChallenge(challenge.challengeId, challenge.outcome)
                            // Straight to the answer field: it is the
                            // only thing left to type on this step.
                            // A challenge with no captcha composes no
                            // field, so nothing takes focus and the
                            // sign-in tap is simply next.
                            stepFocusTarget = if (challenge.hasCaptcha) LoginFocusTarget.Captcha else null
                            awaitingCaptcha = true
                        }
                    }
                    LoginFetchResult.AlreadySignedIn -> {
                        // The core already installed and saved the
                        // session; the shell's phase transition shows
                        // the signed-in screen. Clear the form and let
                        // the shell reset its stack.
                        Log.info("ui.login", "already signed in at challenge fetch")
                        username = ""
                        rememberMe = false
                        clearRealLoginSecrets()
                        notifySignedIn()
                    }
                    is LoginFetchResult.Failed -> {
                        captchaImage = null
                        captchaState = captchaController.onGatewayFailed()
                        // A judged password or a cooling/locked gate must not
                        // leave the typed password sitting in the field; a
                        // plain reachability failure sent nothing, so it stays
                        // for the student's next tap.
                        if (result.kind in PASSWORD_CLEARING_FAILURES) {
                            password = ""
                            passwordVisible = false
                        }
                        showRealLoginError(result.kind, result.retryAfterSeconds)
                    }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                // An FFI/platform LinkageError is a gateway failure like
                // any Exception (plain message, never a crash, as
                // offMain already treats it); other Errors still escape.
                if (e !is Exception && !e.isMissingPlatformApi()) throw e
                Log.warn("ui.login", "captcha gateway failed: ${e::class.simpleName}")
                captchaImage = null
                captchaState = captchaController.onGatewayFailed()
                showRealLoginError(LoginFailureKind.Other)
            } finally {
                captchaLoading = false
            }
        }
    }

    // The student's "New image" tap on the captcha step: re-fetch just
    // the image for the core's pending challenge. A refresh failure
    // generally leaves the pending challenge live in the core (its
    // form is restored), so the shown image and typed answer stay
    // usable; a no-pending-challenge refusal means the shown image is
    // dead and the student goes back to the credentials step. So does
    // a refresh that succeeds in the gateway but whose new image is
    // missing/undecodable: the core's pending challenge is the new
    // one, so keeping the old image/answer would submit them against
    // a challenge they do not belong to.
    fun refreshRealChallenge() {
        val gateway = loginFlow ?: return
        if (!realLoginEnabled || !awaitingCaptcha || captchaLoading || submitting) return
        captchaLoading = true
        captchaController.onChecking()
        captchaState = captchaController.snapshot()
        scope.launch {
            try {
                val result = withContext(Dispatchers.IO) { gateway.refreshChallenge() }
                when (result) {
                    is LoginFetchResult.Challenge -> {
                        val challenge = result.challenge
                        if (isUnusableCaptchaChallenge(challenge)) {
                            // Gateway success, unusable image: the new
                            // challenge is pending in the core, so the
                            // shown image and typed answer are dead —
                            // unlike a refresh failure, where the old
                            // pending form is restored and both stay
                            // usable (onCheckAborted below). Back to the
                            // credentials step, which clears the image
                            // and, via onGatewayFailed, the answer and
                            // challenge id, and takes submit away with
                            // the captcha step; the password is re-typed
                            // for a fresh fetch. The unusable
                            // challenge's hasCaptcha/hasRememberMe are
                            // not adopted.
                            backToCredentials()
                            showRealLoginError(LoginFailureKind.Other)
                        } else {
                            hasCaptcha = challenge.hasCaptcha
                            hasRememberMe = challenge.hasRememberMe
                            captchaImage = challenge.image
                            captchaState = captchaController.onChallenge(challenge.challengeId, challenge.outcome)
                            // A new image during a gate wait does not
                            // lift the wait: re-show it (counting down)
                            // instead of clearing the error while
                            // sign-in stays disabled unexplained.
                            val waitKind = gateWaitKind
                            if (waitKind != null && gateWaitRemainingSeconds > 0) {
                                showRealLoginError(waitKind, gateWaitRemainingSeconds)
                            } else {
                                realLoginError = null
                            }
                        }
                    }
                    LoginFetchResult.AlreadySignedIn -> {
                        // Refresh has no AlreadySignedIn arm in the core;
                        // if one ever arrives, the session is installed
                        // there and this screen is done either way.
                        Log.info("ui.login", "already signed in at captcha refresh")
                        username = ""
                        rememberMe = false
                        clearRealLoginSecrets()
                        notifySignedIn()
                    }
                    is LoginFetchResult.Failed -> {
                        if (result.kind == LoginFailureKind.InvalidArgument) {
                            backToCredentials()
                        } else if (captchaImage != null || isGateRefusal(result.kind)) {
                            // The pending challenge is still live — a
                            // gate refusal preserved it even when the
                            // form carries no captcha image to check
                            // for — so stay on this step, answer kept,
                            // and count down any reported wait.
                            captchaState = captchaController.onCheckAborted()
                            noteGateWait(result.kind, result.retryAfterSeconds)
                        } else {
                            backToCredentials()
                        }
                        showRealLoginError(result.kind, result.retryAfterSeconds)
                    }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                if (e !is Exception && !e.isMissingPlatformApi()) throw e
                Log.warn("ui.login", "captcha refresh gateway failed: ${e::class.simpleName}")
                captchaState = captchaController.onCheckAborted()
                showRealLoginError(LoginFailureKind.Other)
            } finally {
                captchaLoading = false
            }
        }
    }

    // Step two, the student's sign-in tap: the only path that submits.
    // Only the captcha answer crosses here — the core pending session
    // holds the credentials from the fetch. Fields disable while the
    // one attempt is in flight, and no outcome retries anything by
    // itself: a failed attempt consumed the pending challenge, so the
    // student returns to the credentials step, re-types the password,
    // and taps through a fresh challenge — except a gate refusal
    // (cooling down, locked out, attempt already in flight), which
    // sent nothing and left the challenge pending in the core: the
    // student stays on this step, waits out any core-reported wait
    // with sign-in disabled, and taps again without re-entering the
    // password. Nothing here replays the password the core holds.
    fun submitRealLogin() {
        val gateway = loginFlow ?: return
        if (!realLoginEnabled || !awaitingCaptcha || submitting || captchaLoading) return
        if (gateWaitRemainingSeconds > 0) return
        val answer = captchaState.answer
        if (hasCaptcha && answer.isBlank()) return
        submitting = true
        realLoginError = null
        val wasAuto = captchaController.recordSubmitTap()
        captchaState = captchaController.snapshot()
        scope.launch {
            try {
                val result = withContext(Dispatchers.IO) {
                    gateway.submit(if (hasCaptcha) answer else "", rememberMe && hasRememberMe)
                }
                when (result) {
                    LoginSubmitResult.Success -> {
                        // The core installed and saved the session; the
                        // shell's phase transition shows the signed-in
                        // screen.
                        Log.info("ui.login", "real sign-in succeeded")
                        username = ""
                        rememberMe = false
                        clearRealLoginSecrets()
                        notifySignedIn()
                    }
                    is LoginSubmitResult.Failed -> {
                        Log.info("ui.login", "real sign-in failed", fields = mapOf("kind" to result.kind.name))
                        // A wrong captcha disables auto-fill for the rest
                        // of this login session; so does an unclassified
                        // failure, which might have been one. A classified
                        // non-captcha failure (cooldown, lockout, network)
                        // does not — the captcha was never judged. Manual
                        // entry — the only path today — is unaffected.
                        if (result.kind == LoginFailureKind.CaptchaWrong ||
                            result.kind == LoginFailureKind.Other
                        ) {
                            captchaController.onWrongCaptcha(wasAuto)
                        }
                        if (isGateRefusal(result.kind)) {
                            // Nothing was sent and the core preserved
                            // the pending challenge: stay on the
                            // captcha step with its image (answer kept
                            // for cooldown/in-flight, cleared for a
                            // lockout — onGateRefusal), count down the
                            // core-reported wait with sign-in disabled,
                            // and let the next tap go from here. Going
                            // back to credentials discarded the live
                            // challenge and looped the student through
                            // password re-entry for a wait that never
                            // got to run out.
                            captchaState = captchaController.onGateRefusal(result.kind, wasAuto)
                            noteGateWait(result.kind, result.retryAfterSeconds)
                            if (hasCaptcha) stepFocusTarget = LoginFocusTarget.Captcha
                        } else {
                            // Includes OutcomeUnknown: the POST was
                            // sent and may have been accepted, so the
                            // challenge is not kept for an immediate
                            // retry — the copy tells the student to
                            // check the ERP before trying again, and
                            // the empty password field means no retry
                            // is one tap away.
                            backToCredentials()
                        }
                        showRealLoginError(result.kind, result.retryAfterSeconds)
                    }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                if (e !is Exception && !e.isMissingPlatformApi()) throw e
                Log.warn("ui.login", "real sign-in gateway failed: ${e::class.simpleName}")
                captchaController.onWrongCaptcha(wasAuto)
                backToCredentials()
                showRealLoginError(LoginFailureKind.Other)
            } finally {
                submitting = false
            }
        }
    }
    val openingDemo = phase == LoginPhase.OpeningDemo
    val problem = (phase as? LoginPhase.Failed)?.problem
    val config = AppStore.view.clientConfig
    val loginPaused = config.pausedFor("erp_login")
    val topNotice = config.notices.firstOrNull()
    var checkingConfig by remember { mutableStateOf(false) }
    // Cleared whenever the pause lifts or moves to another scope, so an old
    // answer never sits under a new pause. Keyed on the scope, not the whole
    // PausedScope: a config push landing mid-check replaces that object
    // (reworded message, fresh ETA), and keying on it swapped the state out
    // from under the in-flight check, whose "still paused" then wrote into
    // the orphaned state and never showed.
    var checkResult by remember(loginPaused?.scope) { mutableStateOf<String?>(null) }
    // Shown here when the shell gives no notice sheet (LocalOpenNotice).
    var sheetNotice by remember { mutableStateOf<ClientNotice?>(null) }
    val openNoticeLocal = LocalOpenNotice.current
    val openNotice: (ClientNotice) -> Unit = { openNoticeLocal?.invoke(it) ?: run { sheetNotice = it } }
    val openUpdateLocal = LocalOpenUpdateUrl.current
    // Remote-config URLs only ever open through the shell's opener, or —
    // standalone, with no shell — through the same allowlist. Never the
    // generic opener unvalidated: on a build with no update destination
    // that would happily open a Play/APK link.
    val openUrl: (String) -> Unit = { url ->
        if (openUpdateLocal != null) {
            openUpdateLocal.invoke(url)
        } else if (isTrustedRemoteConfigUrl(url.trim(), config.installChannel)) {
            // A refused hand-off (no browser/app for it) must say so: ignoring
            // the result left the tap looking dead. Validate the exact string
            // that will be opened, not a padded variant of it.
            if (!Platform.actions.openUrl(url.trim())) {
                showToast(loginCopy.couldntOpenLink, loginCopy.noAppCanOpenLink, tone = ToastTone.Error)
            }
        } else {
            Log.warn("update", "refused untrusted update url")
        }
    }
    val openErp = {
        if (!Platform.actions.openUrl(MITAOE_ERP_URL)) {
            showToast(loginCopy.couldntOpenLink, loginCopy.noAppCanOpenLink, tone = ToastTone.Error)
        }
        Unit
    }

    // One dismissal per notice at a time, shared by the banner and the sheet:
    // the banner stays up until Rust's push lands, so a double-tap (or a sheet
    // dismissal racing the banner's) launched duplicate dismissNotice calls
    // for the same id/revision. A set, not a single id: with one slot, dismissing
    // notice B while A was in flight was silently dropped (and the sheet had
    // already closed), so B came back as if never dismissed. A failed dismissal
    // clears its guard, so the notice that shows again can be dismissed again.
    var dismissingNoticeIds by remember { mutableStateOf<Set<String>>(emptySet()) }
    fun dismissNotice(notice: ClientNotice) {
        if (notice.id in dismissingNoticeIds) return
        dismissingNoticeIds += notice.id
        scope.launch {
            try {
                // Not dismissed (signed out of Core meanwhile): logged by flow(); it shows again.
                attempt { flow("notice.dismiss") { id -> withContext(Dispatchers.IO) { core().dismissNotice(id, notice.id, notice.revision) } } }
            } finally {
                dismissingNoticeIds -= notice.id
            }
        }
    }

    // The demo account never reaches the ERP, so a paused sign-in doesn't stop it.
    // This call only ever passes the demo constants — never anything the student
    // typed in the real form above; a typed real password is cleared first, so
    // opening the demo never leaves it sitting in the field behind the demo.
    fun openDemo() {
        // Read the phase itself, not the composition's `openingDemo` snapshot: a
        // second tap landing before recomposition saw the old `false` and
        // started a second demo sign-in over the first.
        if (phase == LoginPhase.OpeningDemo) return
        password = ""
        passwordVisible = false
        phase = LoginPhase.OpeningDemo
        scope.launch {
            var flowId = ""
            var signedIn = false
            val next = attempt {
                flow("login.demo") { id ->
                    flowId = id
                    withContext(Dispatchers.IO) { core().signIn(id, DEMO_USERNAME, DEMO_PASSWORD) }
                }
            }.fold(
                { result ->
                    when (result) {
                        is SignIn.Done -> LoginPhase.Idle.also { signedIn = true }
                        // The demo account has no extra sign-in step; anything else is a broken demo bundle.
                        is SignIn.NeedsOtp -> LoginPhase.Failed(demoUnavailable(flowId, strings))
                    }
                },
                { e -> LoginPhase.Failed(problemOf(e, flowId)) },
            )
            // The paused screen has no problem banner, so a failed demo says why in a toast.
            // Judged against the pause as it stands now, not as it stood at the
            // tap: a pause landing (or lifting) mid-open otherwise sent the
            // failure to a banner that isn't on screen, or toasted over one that is.
            val pausedNow = AppStore.view.clientConfig.pausedFor("erp_login") != null
            phase = if (pausedNow && next is LoginPhase.Failed) {
                showToast(strings.couldntOpenDemo, next.problem.message)
                LoginPhase.Idle
            } else {
                next
            }
            Log.info("ui.login", "demo sign-in result", flowId, mapOf("problem" to "${(next as? LoginPhase.Failed)?.problem?.kind}"))
            // After the phase settles, and guarded: a throwing onSignedIn used
            // to escape with the phase still OpeningDemo, leaving the button
            // spinning (and un-tappable) for the life of the screen.
            if (signedIn) {
                // This screen (and its remembered controller) can outlive
                // the sign-in in the shell's composition: the next login
                // must not inherit this one's captcha answer, image, or
                // spent auto budget.
                clearRealLoginSecrets()
                notifySignedIn()
            }
        }
    }

    // Field-scoped halves of the current failure: only the field(s)
    // the failure actually judged carry its error semantics/visual
    // state; every other failure is live-region only (see
    // loginErrorFields).
    val errorFields = loginErrorFields(realLoginError?.kind)
    val usernameError = realLoginError?.message?.takeIf {
        it.isNotBlank() && LoginErrorField.Username in errorFields
    }
    val passwordError = realLoginError?.message?.takeIf {
        it.isNotBlank() && LoginErrorField.Password in errorFields
    }
    val captchaError = realLoginError?.message?.takeIf {
        it.isNotBlank() && LoginErrorField.Captcha in errorFields
    }

    val tones = AppTheme.tones

    BoxWithConstraints(Modifier.fillMaxSize().background(scheme.background).imePadding().testTag("screen.login")) {
        Column(
            Modifier.verticalScroll(rememberScrollState()).fillMaxWidth().heightIn(min = maxHeight).systemBarsPadding()
                .padding(horizontal = Space.xl, vertical = Space.xxl),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.Center,
        ) {
            Column(Modifier.widthIn(max = 420.dp).fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
                Box(Modifier.size(width = 148.dp, height = 104.dp)) {
                    Box(Modifier.align(Alignment.Center).size(88.dp).background(scheme.primaryContainer, MaterialShapes.Cookie9Sided.toShape()), Alignment.Center) {
                        Icon(Lucide.GraduationCap, null, Modifier.size(40.dp), tint = scheme.onPrimaryContainer)
                    }
                    Box(Modifier.align(Alignment.BottomStart).size(44.dp).background(tones.accentTone.subtle, MaterialShapes.Cookie6Sided.toShape()), Alignment.Center) {
                        Icon(Lucide.CalendarDays, null, Modifier.size(20.dp), tint = tones.accentTone.base)
                    }
                    Box(Modifier.align(Alignment.TopEnd).size(40.dp).background(tones.success.subtle, MaterialShapes.Cookie4Sided.toShape()), Alignment.Center) {
                        Icon(Lucide.Check, null, Modifier.size(18.dp), tint = tones.success.base)
                    }
                }
                Spacer(Modifier.height(Space.xl))
                Text("MITAOE Mate", Modifier.semantics { heading() }, style = MaterialTheme.typography.headlineLargeEmphasized)
                Spacer(Modifier.height(Space.sm))
                Text(
                    // Real-login subtitle from the design table (its
                    // paused variant is exactly this copy). The
                    // demo-only "ERP login is coming soon" subtitle is
                    // keyed on the build gate, not on gateway presence:
                    // with the gate open, a missing gateway must not
                    // resurrect a coming-soon claim for a login that
                    // exists in this build.
                    if (REAL_ERP_LOGIN_ENABLED) {
                        strings.loginSubtitlePaused
                    } else {
                        strings.loginSubtitleDemo
                    },
                    style = MaterialTheme.typography.bodyLarge,
                    color = scheme.onSurfaceVariant,
                    textAlign = TextAlign.Center,
                )
                Spacer(Modifier.height(Space.xl))
                if (loginPaused != null) {
                    LoginPausedCard(
                        loginPaused,
                        config,
                        onUpdate = { (loginPaused.fixAction as? StatusFixAction.Update)?.url?.let(openUrl) },
                        onReadNote = loginPaused.noticeId?.let(config::noticeById)?.let { n -> { openNotice(n) } },
                        onCheckAgain = {
                            // Set synchronously, before launching: the coroutine body
                            // runs a frame later, so a double-tap launched two refreshes.
                            if (!checkingConfig) {
                                checkingConfig = true
                                checkResult = null
                                scope.launch {
                                    try {
                                        attempt { flow("config.refresh") { id -> withContext(Dispatchers.IO) { core().refreshClientConfig(id) } } }.fold(
                                            { if (AppStore.view.clientConfig.pausedFor("erp_login") != null) checkResult = strings.stillPaused },
                                            // Offline or server down: the card stays as it was.
                                            { checkResult = strings.couldntCheck },
                                        )
                                    } finally {
                                        // Even if the attempt throws past `attempt`:
                                        // a stuck "checking" would disable re-checks
                                        // for the life of this screen.
                                        checkingConfig = false
                                    }
                                }
                            }
                        },
                        checking = checkingConfig,
                        checkResult = checkResult,
                    )
                    Row(
                        Modifier.fillMaxWidth().padding(top = Space.sm),
                        horizontalArrangement = Arrangement.Center,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        TextButton({ openDemo() }, Modifier.testTag("login.paused.demo"), enabled = !openingDemo) {
                            Text(if (openingDemo) strings.openingDemo else strings.tryDemo)
                        }
                        Text("·", color = scheme.onSurfaceVariant)
                        TextButton(openErp, Modifier.testTag("login.paused.erp")) { Text(strings.openErp) }
                    }
                    // The disclaimer must describe this build truthfully in the
                    // paused state too: real-login copy whenever the build
                    // gate is open (paused, not absent — and not keyed on
                    // gateway presence), demo-only copy only in a build
                    // whose gate is closed.
                    Spacer(Modifier.height(Space.lg))
                    Box(Modifier.testTag("login.paused.disclaimer")) {
                        Callout(
                            Lucide.Lock,
                            neutralTone,
                            if (REAL_ERP_LOGIN_ENABLED) loginCopy.realLoginDisclaimer else strings.loginDisclaimerDemo,
                        )
                    }
                } else {
                    topNotice?.let { notice ->
                        ClientNoticeBanner(
                            notice,
                            onDetails = { openNotice(notice) },
                            onDismiss = if (notice.dismissible) ({ dismissNotice(notice) }) else null,
                            modifier = Modifier.padding(bottom = Space.lg),
                            onUpdate = (notice.fixAction as? StatusFixAction.Update)?.url?.let { url -> { openUrl(url) } },
                            queuedCount = (config.notices.size - 1).coerceAtLeast(0),
                        )
                    }
                    AnimatedVisibility(problem != null) {
                        problem?.let {
                            ProblemBanner(it, { phase = LoginPhase.Idle }, Modifier.padding(bottom = Space.lg), onRetry = { openDemo() }, onSignIn = null)
                        }
                    }
                    if (realLoginEnabled) {
                        // Real ERP login form, behind the open manual-login
                        // gate. Two steps mirroring the core pending
                        // session: credentials, then the manual captcha
                        // the student types himself. Nothing is fetched
                        // before the Continue tap, and submission is only
                        // the sign-in tap — one tap, one gated POST.
                        if (!awaitingCaptcha) {
                            OutlinedTextField(
                                value = username,
                                onValueChange = { username = it },
                                modifier = Modifier.fillMaxWidth().focusRequester(usernameFocus).testTag("login.username")
                                    .semantics {
                                        // Autofill identity for the
                                        // student's credential manager.
                                        // ContentType and the semantics
                                        // contentType property are common
                                        // (Android/iOS) stable API since
                                        // Compose UI 1.8 — no
                                        // ExperimentalComposeUiApi opt-in
                                        // applies to either. The error is
                                        // carried on this field only when
                                        // the failure judged it (see
                                        // loginErrorFields), so focusing
                                        // it after such a failure says why
                                        // without blaming it for, say, a
                                        // network or captcha failure.
                                        contentType = ContentType.Username
                                        usernameError?.let { error(it) }
                                    },
                                enabled = !captchaLoading && !submitting,
                                singleLine = true,
                                // Visual half of the error association
                                // above: the field itself shows the error
                                // state the semantics announce, not only
                                // the live-region text below the form.
                                isError = usernameError != null,
                                label = { Text(loginCopy.erpUsername) },
                                keyboardOptions = KeyboardOptions(
                                    capitalization = KeyboardCapitalization.None,
                                    autoCorrectEnabled = false,
                                    keyboardType = KeyboardType.Text,
                                    // Next moves to the password field
                                    // (the default action); nothing is
                                    // fetched from the keyboard.
                                    imeAction = ImeAction.Next,
                                ),
                            )
                            Spacer(Modifier.height(Space.md))
                            OutlinedTextField(
                                value = password,
                                onValueChange = { password = it },
                                modifier = Modifier.fillMaxWidth().focusRequester(passwordFocus).testTag("login.password")
                                    .semantics {
                                        // Common stable autofill API, as
                                        // on the username field above;
                                        // error only when this field was
                                        // judged (invalid credentials or
                                        // an expired password).
                                        contentType = ContentType.Password
                                        passwordError?.let { error(it) }
                                    },
                                enabled = !captchaLoading && !submitting,
                                singleLine = true,
                                isError = passwordError != null,
                                label = { Text(loginCopy.erpPassword) },
                                visualTransformation = if (passwordVisible) {
                                    VisualTransformation.None
                                } else {
                                    PasswordVisualTransformation()
                                },
                                keyboardOptions = KeyboardOptions(
                                    capitalization = KeyboardCapitalization.None,
                                    autoCorrectEnabled = false,
                                    keyboardType = KeyboardType.Password,
                                    // Done only dismisses the keyboard;
                                    // Continue below stays the one tap
                                    // that fetches the challenge.
                                    imeAction = ImeAction.Done,
                                ),
                                trailingIcon = {
                                    IconButton(
                                        onClick = { passwordVisible = !passwordVisible },
                                        modifier = Modifier.testTag("login.password.visibility"),
                                    ) {
                                        Icon(
                                            if (passwordVisible) Lucide.EyeOff else Lucide.Eye,
                                            contentDescription = if (passwordVisible) strings.hidePassword else strings.showPassword,
                                        )
                                    }
                                },
                            )
                        } else {
                            Text(
                                strings.format(loginCopy.signingInAs, username.trim()),
                                style = MaterialTheme.typography.bodyMedium,
                                color = scheme.onSurfaceVariant,
                                modifier = Modifier.fillMaxWidth().testTag("login.account"),
                            )
                            if (hasCaptcha) {
                                Spacer(Modifier.height(Space.md))
                                CaptchaChallengeField(
                                    image = captchaImage,
                                    answer = captchaState.answer,
                                    onAnswerChange = { captchaState = captchaController.onAnswerChange(it) },
                                    autoStatus = captchaState.autoStatus,
                                    // Fresh image = fresh challenge id; the
                                    // manual field stays editable throughout.
                                    // The refresh button stays composed
                                    // while loading/submitting, disabled
                                    // instead of removed, so screen-reader
                                    // focus is not dropped mid-refresh;
                                    // refreshRealChallenge re-guards the
                                    // in-flight state, so no double fetch.
                                    onRefresh = { refreshRealChallenge() },
                                    focusRequester = captchaFocus,
                                    refreshEnabled = !captchaLoading && !submitting,
                                    captchaError = captchaError,
                                )
                            }
                            if (hasRememberMe) {
                                // One merged toggleable stop: the whole
                                // row toggles (a bigger target than the
                                // box alone) and a screen reader hears
                                // the label with its checked state,
                                // instead of an unlabelled checkbox and
                                // a separate text stop. The Checkbox
                                // itself is display-only here — the row
                                // owns the toggle — but keeps its
                                // enabled look while submitting.
                                Row(
                                    Modifier.fillMaxWidth().testTag("login.remember")
                                        .toggleable(
                                            value = rememberMe,
                                            enabled = !submitting,
                                            role = Role.Checkbox,
                                        ) { rememberMe = it }
                                        .semantics(mergeDescendants = true) {},
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    Checkbox(
                                        checked = rememberMe,
                                        onCheckedChange = null,
                                        enabled = !submitting,
                                    )
                                    Text(loginCopy.rememberMe, style = MaterialTheme.typography.bodyMedium)
                                }
                            }
                        }
                        realLoginError?.let { failure ->
                            Spacer(Modifier.height(Space.md))
                            // While a gate wait counts down, the visible
                            // text shows the seconds actually left; the
                            // live-region description below keeps the
                            // original message, so a screen reader hears
                            // the wait once instead of every tick.
                            val visibleMessage = if (
                                gateWaitRemainingSeconds > 0 && failure.kind == gateWaitKind
                            ) {
                                loginFailureMessage(
                                    loginCopy, strings, failure.kind, gateWaitRemainingSeconds,
                                )
                            } else {
                                failure.message
                            }
                            Text(
                                visibleMessage,
                                style = MaterialTheme.typography.bodyMedium,
                                color = scheme.error,
                                modifier = Modifier.fillMaxWidth().testTag("login.error")
                                    // Announced when it appears, without
                                    // the student hunting for it (the
                                    // ErpSearch/ProblemBanner pattern:
                                    // the live-region node itself carries
                                    // the words). This is the one place
                                    // every failure is announced; only a
                                    // failure that judged a field also
                                    // carries the error on that field
                                    // (loginErrorFields), so it is heard
                                    // on focus there too.
                                    .semantics {
                                        contentDescription = failure.message
                                        liveRegion = LiveRegionMode.Polite
                                    },
                            )
                        }
                        Spacer(Modifier.height(Space.lg))
                        // Null onPress is this Button's disabled state:
                        // each tap exists only when its step is complete
                        // and no fetch/attempt is in flight.
                        if (!awaitingCaptcha) {
                            val canContinue = !captchaLoading && !submitting &&
                                username.isNotBlank() && password.isNotEmpty()
                            Button(
                                if (canContinue) ({ fetchRealChallenge() }) else null,
                                Modifier.fillMaxWidth().heightIn(min = ButtonDefaults.MediumContainerHeight)
                                    .testTag("login.continue"),
                            ) {
                                if (captchaLoading) {
                                    LoadingIndicator(Modifier.size(24.dp).testTag("login.continue.loading"))
                                    Text(loginCopy.contactingErp, style = MaterialTheme.typography.titleSmall)
                                } else {
                                    Text(strings.continueLabel, style = MaterialTheme.typography.titleSmall)
                                }
                            }
                        } else {
                            // Disabled while a core-reported gate wait
                            // counts down above: an early tap would only
                            // be refused again.
                            val canSubmit = !submitting && !captchaLoading &&
                                gateWaitRemainingSeconds == 0L &&
                                (!hasCaptcha || captchaState.answer.isNotBlank())
                            Button(
                                if (canSubmit) ({ submitRealLogin() }) else null,
                                Modifier.fillMaxWidth().heightIn(min = ButtonDefaults.MediumContainerHeight)
                                    .testTag("login.signin"),
                            ) {
                                if (submitting) {
                                    LoadingIndicator(Modifier.size(24.dp).testTag("login.signin.loading"))
                                    Text(strings.signingIn, style = MaterialTheme.typography.titleSmall)
                                } else {
                                    Text(strings.signIn, style = MaterialTheme.typography.titleSmall)
                                }
                            }
                            // Wrong username, or a change of mind: back to
                            // the credentials step. The core pending
                            // challenge is simply replaced by the next
                            // fetch; nothing was submitted.
                            TextButton(
                                onClick = {
                                    realLoginError = null
                                    backToCredentials(LoginFocusTarget.Username)
                                },
                                modifier = Modifier.testTag("login.back"),
                                enabled = !submitting && !captchaLoading,
                            ) {
                                Text(loginCopy.useDifferentAccount)
                            }
                        }
                        Spacer(Modifier.height(Space.lg))
                        Box(Modifier.testTag("login.disclaimer.real")) {
                            Callout(Lucide.Lock, neutralTone, loginCopy.realLoginDisclaimer)
                        }
                        Spacer(Modifier.height(Space.xl))
                    } else {
                        // The form cannot render here (gate closed, or no
                        // gateway wired). The disclaimer still describes
                        // the build, not this composition: real-login copy
                        // while the gate is open — the demo-only "coming
                        // soon / never asks for your password" copy would
                        // be false for this build — and demo-only copy
                        // only when the gate itself is closed.
                        Box(Modifier.testTag("login.disclaimer")) {
                            Callout(
                                Lucide.Lock,
                                neutralTone,
                                if (REAL_ERP_LOGIN_ENABLED) {
                                    loginCopy.realLoginDisclaimer
                                } else {
                                    strings.loginDisclaimerDemo
                                },
                            )
                        }
                        Spacer(Modifier.height(Space.xl))
                    }
                    Button(
                        if (openingDemo) null else ({ openDemo() }),
                        Modifier.fillMaxWidth().heightIn(min = ButtonDefaults.MediumContainerHeight).testTag("login.demo"),
                    ) {
                        if (openingDemo) {
                            LoadingIndicator(Modifier.size(24.dp).testTag("login.loading"))
                            Text(strings.openingDemo, style = MaterialTheme.typography.titleSmall)
                        } else {
                            Text(strings.tryDemo, style = MaterialTheme.typography.titleSmall)
                        }
                    }
                    // Only while the form cannot render (gate closed or
                    // no gateway): pointing at the ERP website is then
                    // truthful guidance, with no coming-soon claim.
                    if (!realLoginEnabled) {
                        Spacer(Modifier.height(Space.lg))
                        Callout(
                            Lucide.Info,
                            neutralTone,
                            strings.needRealErpData,
                        )
                    }
                    Row(
                        Modifier.fillMaxWidth().padding(top = Space.sm),
                        horizontalArrangement = Arrangement.Center,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        TextButton(openErp, Modifier.testTag("login.erp")) { Text(strings.openErpWebsite) }
                    }
                }
            }
        }
    }

    // The sheet shows the notice as the config now has it, not the copy from
    // the tap: a config refresh landing while it is open could revise the
    // wording/URL (dismiss then used the stale revision) or revoke the notice
    // outright, and the stale sheet still offered its update link.
    val currentSheetNotice = sheetNotice?.let { opened ->
        config.notices.firstOrNull { it.id == opened.id } ?: config.noticeById(opened.id)
    }
    LaunchedEffect(sheetNotice, currentSheetNotice) {
        if (sheetNotice != null && currentSheetNotice == null) sheetNotice = null
    }
    currentSheetNotice?.let { n ->
        // onOpenErp is the design module's parameter name; it opens the MITAOE ERP.
        ClientNoticeSheet(
            n,
            config,
            onDismiss = { sheetNotice = null },
            onUpdate = openUrl,
            onOpenErp = openErp,
            onDismissNotice = if (n.dismissible) ({
                sheetNotice = null
                dismissNotice(n)
            }) else null,
        )
    }
}

/**
 * A failed real-login operation as the screen holds it: the [kind]
 * (which field(s) it invalidates, via [loginErrorFields]) with its
 * already-localised [message] for the live region and any judged
 * field. No ERP wording and nothing the student typed is in here.
 */
private data class RealLoginError(val kind: LoginFailureKind, val message: String)

/**
 * Student-facing copy for a failed real-login operation, EN/HI/MR from
 * [LoginStrings]. Each [LoginFailureKind] gets its own message —
 * captcha wrong is not "check your password", cooldown and lockout
 * say to wait (with the core-reported wait when there is one, never a
 * guessed one), outcome-unknown says the ERP may already have
 * accepted the sign-in and to check it before any retry. No ERP
 * wording is echoed — the gateway classifies the kind and drops the
 * wording — and no message suggests an automatic retry: every next
 * attempt is the student's own tap.
 */
private fun loginFailureMessage(
    copy: LoginStrings,
    strings: AppStrings,
    kind: LoginFailureKind,
    retryAfterSeconds: Long?,
): String = when (kind) {
    LoginFailureKind.Network -> copy.failureNetwork
    LoginFailureKind.InvalidCredentials -> copy.failureInvalidCredentials
    LoginFailureKind.CaptchaWrong -> copy.failureCaptchaWrong
    LoginFailureKind.CaptchaRequired -> copy.failureCaptchaRequired
    LoginFailureKind.PasswordExpired -> copy.failurePasswordExpired
    LoginFailureKind.LockedOut ->
        retryAfterSeconds?.let { strings.format(copy.failureLockedOutWait, it) } ?: copy.failureLockedOut
    LoginFailureKind.CoolingDown ->
        retryAfterSeconds?.let { strings.format(copy.failureCoolingDownWait, it) } ?: copy.failureCoolingDown
    LoginFailureKind.AttemptInFlight -> copy.failureAttemptInFlight
    LoginFailureKind.OutcomeUnknown -> copy.failureOutcomeUnknown
    LoginFailureKind.ErpUnavailable -> copy.failureErpUnavailable
    LoginFailureKind.LayoutChanged -> copy.failureLayoutChanged
    LoginFailureKind.InvalidArgument -> copy.failureInvalidArgument
    LoginFailureKind.Other -> copy.failureOther
}

/** Fetch failures after which the typed password must not stay in the
 * field: the ERP judged it, or the gate is cooling/locked and the next
 * tap is a wait away. Reachability failures sent nothing and keep it. */
private val PASSWORD_CLEARING_FAILURES = setOf(
    LoginFailureKind.InvalidCredentials,
    LoginFailureKind.PasswordExpired,
    LoginFailureKind.LockedOut,
    LoginFailureKind.CoolingDown,
)

private fun demoUnavailable(flow: String, strings: AppStrings) = Problem(
    ProblemKind.UNEXPECTED,
    strings.couldntOpenDemo,
    strings.demoUnavailableBody,
    flow,
    retryable = true,
    userInitiated = true,
    scope = null,
)

private const val MITAOE_ERP_URL = "https://mitaoe.mastersofterp.in"

// The demo account (mmate-core/src/demo.rs): fictional data from the bundle embedded
// in the core (mmate-core/assets/demo.json), opened offline — never ERP, never a server.
private const val DEMO_USERNAME = "DEMO2026"
private const val DEMO_PASSWORD = "mitaoemate-demo"
