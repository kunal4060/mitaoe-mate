package mitaoemate.features.login

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.platform.*
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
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
 * P0-1 (docs/RED-TEAM-2.md): real ERP login is hard-disabled in this build
 * ([REAL_ERP_LOGIN_ENABLED] is false). The two-step form below is fully
 * wired — username/password first, then the manual captcha — over
 * [FfiLoginFlowGateway] on the core session owner's login exports
 * (`fetchLoginChallenge` holds the typed credentials in the core pending
 * session and answers the challenge or `AlreadySignedIn`;
 * `submitLogin` sends the one gated attempt and the core installs and
 * saves the session, moving the shell on through its phase transition).
 * Manual captcha always, auto-captcha unused while uncalibrated,
 * submission only on the student's tap through the attempt gate, no
 * silent re-login, no credential replay, no payment. But the form
 * renders only behind that gate, so the only sign-in this build can
 * start is the demo account and a real MITAOE ERP password cannot be
 * submitted from here at all. The exact flip conditions are on the
 * gate in CaptchaChallenge.kt.
 */
internal sealed interface LoginPhase {
    data object Idle : LoginPhase

    data class Failed(val problem: Problem) : LoginPhase

    data object OpeningDemo : LoginPhase
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun LoginScreen(
    core: suspend () -> Core = { AppCore.await() },
    // Gateway over the core login exports; the shell passes
    // FfiLoginFlowGateway. Unreachable while REAL_ERP_LOGIN_ENABLED is
    // false either way — the form below renders only behind that gate.
    loginFlow: LoginFlowGateway? = null,
    // Called after a sign-in the core has already installed (demo,
    // real submit, or an AlreadySignedIn fetch): the signed-in screen
    // itself comes from the core phase transition, this only lets the
    // shell reset its navigation stack for the new session.
    onSignedIn: () -> Unit,
) {
    val strings = appStrings
    val scheme = MaterialTheme.colorScheme
    val scope = rememberCoroutineScope()
    var phase by remember { mutableStateOf<LoginPhase>(LoginPhase.Idle) }
    // Real-login form state (manual captcha always; auto-captcha unused
    // while uncalibrated — see LoginFlowSeam.kt). Wired but unreachable
    // while REAL_ERP_LOGIN_ENABLED is false; see CaptchaChallenge.kt for
    // the exact gate-opening conditions. Two steps, mirroring the core
    // pending session: credentials first (the fetch hands them to the
    // core, which holds them for the submit), then the captcha. The
    // password lives only in this state until the challenge lands —
    // then the core holds the only copy and this one is cleared — and
    // is never logged, saved, or offered to a credential manager here.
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
    var realLoginError by remember { mutableStateOf<String?>(null) }

    fun clearRealLoginSecrets() {
        password = ""
        passwordVisible = false
        awaitingCaptcha = false
        captchaController.resetForNewLogin()
        captchaState = captchaController.snapshot()
        captchaImage = null
    }

    // Back to the credentials step (a failed submit consumed the
    // pending challenge, or the student wants to change the username):
    // the shown image and typed answer are dead, the password field is
    // already empty (the core held the only copy), and the username
    // stays so only the password is re-typed for a fresh fetch. The
    // controller's per-login auto state deliberately survives — this
    // is the same login session, not a new one.
    fun backToCredentials() {
        awaitingCaptcha = false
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
    // failure stays on this step with a plain message — never a crash,
    // never a retry loop — and the password stays typed for the next
    // tap, since no attempt was sent.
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
                        hasCaptcha = challenge.hasCaptcha
                        hasRememberMe = challenge.hasRememberMe
                        if (challenge.hasCaptcha && challenge.image == null) {
                            // No image to type from: a gateway failure, not
                            // a manual challenge over a placeholder. Stay
                            // on the credentials step; a fresh Continue
                            // tap fetches a fresh challenge.
                            captchaImage = null
                            captchaState = captchaController.onGatewayFailed()
                            realLoginError = loginFailureMessage(LoginFailureKind.Other)
                        } else {
                            // The core pending session holds the
                            // credentials now; this screen's password
                            // copy is cleared before the captcha step.
                            password = ""
                            passwordVisible = false
                            captchaImage = challenge.image
                            captchaState = captchaController.onChallenge(challenge.challengeId, challenge.outcome)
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
                        realLoginError = loginFailureMessage(result.kind)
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
                realLoginError = loginFailureMessage(LoginFailureKind.Other)
            } finally {
                captchaLoading = false
            }
        }
    }

    // The student's "New image" tap on the captcha step: re-fetch just
    // the image for the core's pending challenge. A refresh failure
    // generally leaves the pending challenge live in the core (its
    // form is restored), so the shown image and typed answer stay
    // usable; only a no-pending-challenge refusal means the shown
    // image is dead and the student goes back to the credentials step.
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
                        hasCaptcha = challenge.hasCaptcha
                        hasRememberMe = challenge.hasRememberMe
                        if (challenge.hasCaptcha && challenge.image == null) {
                            captchaState = captchaController.onCheckAborted()
                            realLoginError = loginFailureMessage(LoginFailureKind.Other)
                        } else {
                            captchaImage = challenge.image
                            captchaState = captchaController.onChallenge(challenge.challengeId, challenge.outcome)
                            realLoginError = null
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
                        } else if (captchaImage != null) {
                            captchaState = captchaController.onCheckAborted()
                        } else {
                            backToCredentials()
                        }
                        realLoginError = loginFailureMessage(result.kind)
                    }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                if (e !is Exception && !e.isMissingPlatformApi()) throw e
                Log.warn("ui.login", "captcha refresh gateway failed: ${e::class.simpleName}")
                captchaState = captchaController.onCheckAborted()
                realLoginError = loginFailureMessage(LoginFailureKind.Other)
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
    // and taps through a fresh challenge. Nothing here replays the
    // password the core was holding.
    fun submitRealLogin() {
        val gateway = loginFlow ?: return
        if (!realLoginEnabled || !awaitingCaptcha || submitting || captchaLoading) return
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
                        // The core does not say whether the captcha was
                        // the problem (see LoginFailureKind), so a failed
                        // auto-filled attempt disables auto-fill for the
                        // rest of this login session either way; manual
                        // entry — the only path today — is unaffected.
                        captchaController.onWrongCaptcha(wasAuto)
                        backToCredentials()
                        realLoginError = loginFailureMessage(result.kind)
                    }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                if (e !is Exception && !e.isMissingPlatformApi()) throw e
                Log.warn("ui.login", "real sign-in gateway failed: ${e::class.simpleName}")
                captchaController.onWrongCaptcha(wasAuto)
                backToCredentials()
                realLoginError = loginFailureMessage(LoginFailureKind.Other)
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
                showToast("Couldn't open the link", "No app on this phone can open it.", tone = ToastTone.Error)
            }
        } else {
            Log.warn("update", "refused untrusted update url")
        }
    }
    val openErp = {
        if (!Platform.actions.openUrl(MITAOE_ERP_URL)) {
            showToast("Couldn't open the link", "No app on this phone can open it.", tone = ToastTone.Error)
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
    // This is the only sign-in call on this screen, and it only ever passes the
    // demo constants — never anything the student typed (there is nowhere to type).
    fun openDemo() {
        // Read the phase itself, not the composition's `openingDemo` snapshot: a
        // second tap landing before recomposition saw the old `false` and
        // started a second demo sign-in over the first.
        if (phase == LoginPhase.OpeningDemo) return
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
                    // Inline English for the real-login copy until the
                    // EN/HI/MR string keys land (a flip condition).
                    if (realLoginEnabled) {
                        "Your timetable, attendance and marks from the MITAOE ERP, on your phone."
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
                    // The paused card alone could read as a real sign-in being paused;
                    // the demo-only disclaimer stays visible in this state too.
                    Spacer(Modifier.height(Space.lg))
                    Box(Modifier.testTag("login.paused.disclaimer")) {
                        Callout(Lucide.Lock, neutralTone, strings.loginDisclaimerDemo)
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
                        // Real ERP login form, behind the hard-disable gate:
                        // renders nothing until REAL_ERP_LOGIN_ENABLED
                        // opens, so this build stays demo-only exactly as
                        // the disclaimer below states. Two steps mirroring
                        // the core pending session: credentials, then the
                        // manual captcha. Nothing is fetched before the
                        // Continue tap, and submission is only the
                        // sign-in tap.
                        if (!awaitingCaptcha) {
                            OutlinedTextField(
                                value = username,
                                onValueChange = { username = it },
                                modifier = Modifier.fillMaxWidth().testTag("login.username"),
                                enabled = !captchaLoading && !submitting,
                                singleLine = true,
                                label = { Text("ERP username") },
                                keyboardOptions = KeyboardOptions(
                                    capitalization = KeyboardCapitalization.None,
                                    autoCorrectEnabled = false,
                                    keyboardType = KeyboardType.Text,
                                ),
                            )
                            Spacer(Modifier.height(Space.md))
                            OutlinedTextField(
                                value = password,
                                onValueChange = { password = it },
                                modifier = Modifier.fillMaxWidth().testTag("login.password"),
                                enabled = !captchaLoading && !submitting,
                                singleLine = true,
                                label = { Text("ERP password") },
                                visualTransformation = if (passwordVisible) {
                                    VisualTransformation.None
                                } else {
                                    PasswordVisualTransformation()
                                },
                                keyboardOptions = KeyboardOptions(
                                    capitalization = KeyboardCapitalization.None,
                                    autoCorrectEnabled = false,
                                    keyboardType = KeyboardType.Password,
                                ),
                                trailingIcon = {
                                    IconButton(
                                        onClick = { passwordVisible = !passwordVisible },
                                        modifier = Modifier.testTag("login.password.visibility"),
                                    ) {
                                        Icon(
                                            if (passwordVisible) Lucide.EyeOff else Lucide.Eye,
                                            contentDescription = if (passwordVisible) "Hide password" else "Show password",
                                        )
                                    }
                                },
                            )
                        } else {
                            Text(
                                "Signing in as ${username.trim()}",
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
                                    onRefresh = if (captchaLoading || submitting) {
                                        null
                                    } else {
                                        ({ refreshRealChallenge() })
                                    },
                                )
                            }
                            if (hasRememberMe) {
                                Row(
                                    Modifier.fillMaxWidth().testTag("login.remember"),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    Checkbox(
                                        checked = rememberMe,
                                        onCheckedChange = { rememberMe = it },
                                        enabled = !submitting,
                                    )
                                    Text("Remember me on this phone", style = MaterialTheme.typography.bodyMedium)
                                }
                            }
                        }
                        realLoginError?.let { error ->
                            Spacer(Modifier.height(Space.md))
                            Text(
                                error,
                                style = MaterialTheme.typography.bodyMedium,
                                color = scheme.error,
                                modifier = Modifier.fillMaxWidth().testTag("login.error"),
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
                                    Text("Contacting the ERP…", style = MaterialTheme.typography.titleSmall)
                                } else {
                                    Text("Continue", style = MaterialTheme.typography.titleSmall)
                                }
                            }
                        } else {
                            val canSubmit = !submitting && !captchaLoading &&
                                (!hasCaptcha || captchaState.answer.isNotBlank())
                            Button(
                                if (canSubmit) ({ submitRealLogin() }) else null,
                                Modifier.fillMaxWidth().heightIn(min = ButtonDefaults.MediumContainerHeight)
                                    .testTag("login.signin"),
                            ) {
                                if (submitting) {
                                    LoadingIndicator(Modifier.size(24.dp).testTag("login.signin.loading"))
                                    Text("Signing in…", style = MaterialTheme.typography.titleSmall)
                                } else {
                                    Text("Sign in", style = MaterialTheme.typography.titleSmall)
                                }
                            }
                            // Wrong username, or a change of mind: back to
                            // the credentials step. The core pending
                            // challenge is simply replaced by the next
                            // fetch; nothing was submitted.
                            TextButton(
                                onClick = {
                                    realLoginError = null
                                    backToCredentials()
                                },
                                modifier = Modifier.testTag("login.back"),
                                enabled = !submitting && !captchaLoading,
                            ) {
                                Text("Use a different account")
                            }
                        }
                        Spacer(Modifier.height(Space.lg))
                        Box(Modifier.testTag("login.disclaimer.real")) {
                            Callout(
                                Lucide.Lock,
                                neutralTone,
                                "Unofficial app: MITAOE Mate is not affiliated with MITAOE or MasterSoft. " +
                                    "Your ERP password is sent only to the MITAOE ERP to sign in; it is never " +
                                    "stored by this app or sent anywhere else.",
                            )
                        }
                        Spacer(Modifier.height(Space.xl))
                    } else {
                        // Demo-only disclaimer: it must describe exactly what
                        // this build does — no ERP credentials are asked for,
                        // collected or sent anywhere by the app.
                        Box(Modifier.testTag("login.disclaimer")) {
                            Callout(
                                Lucide.Lock,
                                neutralTone,
                                strings.loginDisclaimerDemo,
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
 * Student-facing copy for a failed real-login operation. Inline English
 * until the EN/HI/MR string keys land (a gate-flip condition, see
 * CaptchaChallenge.kt). No ERP wording is echoed — the core drops it
 * before the gateway maps the kind — and no message suggests an
 * automatic retry: every next attempt is the student's own tap. The
 * generic [LoginFailureKind.Other] copy deliberately covers the
 * failures the core does not distinguish yet (captcha wrong, cooldown,
 * lockout, outcome unknown): it must not claim which one happened, and
 * "wait a bit" is the safe advice for all of them.
 */
private fun loginFailureMessage(kind: LoginFailureKind): String = when (kind) {
    LoginFailureKind.Network ->
        "Couldn't reach the MITAOE ERP. Check your connection and try again."
    LoginFailureKind.InvalidCredentials ->
        "The ERP didn't accept that username or password. Check both and try again."
    LoginFailureKind.ErpUnavailable ->
        "The MITAOE ERP isn't answering properly right now. Try again later."
    LoginFailureKind.InvalidArgument ->
        "That sign-in couldn't start. Enter your password again to get a fresh captcha."
    LoginFailureKind.Other ->
        "Sign-in couldn't be completed. Wait a bit, check the captcha and " +
            "your password, then try again — don't keep tapping."
}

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
