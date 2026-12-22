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
import mitaoemate.platform.nowMs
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
 * ([REAL_ERP_LOGIN_ENABLED] is false). The username/password/manual-captcha
 * form below is fully wired — [FfiLoginFlowGateway] over the Rust
 * `ErpLoginFlow` exports driving the MasterSoft erp-client (manual captcha
 * always, auto-captcha unused while uncalibrated, submission only on the
 * student's tap through the attempt gate, no silent re-login, no credential
 * replay, no payment) — but it renders only behind that gate, so the only
 * sign-in this build can start is the demo account and a real MITAOE ERP
 * password cannot be submitted from here at all. The exact flip conditions
 * are on the gate in CaptchaChallenge.kt; the legacy-path replacement in
 * mmate-core must adopt this flow's session before it opens.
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
    // FFI gateway over the Rust ErpLoginFlow exports; the shell passes
    // FfiLoginFlowGateway. Unreachable while REAL_ERP_LOGIN_ENABLED is
    // false either way — the form below renders only behind that gate.
    loginFlow: LoginFlowGateway? = null,
    onSignedIn: () -> Unit,
) {
    val strings = appStrings
    val scheme = MaterialTheme.colorScheme
    val scope = rememberCoroutineScope()
    var phase by remember { mutableStateOf<LoginPhase>(LoginPhase.Idle) }
    // Real-login form state (manual captcha always; auto-captcha unused
    // while uncalibrated — see LoginFlowSeam.kt). Wired but unreachable
    // while REAL_ERP_LOGIN_ENABLED is false; see CaptchaChallenge.kt for
    // the exact gate-opening conditions. The password lives only in this
    // state, is cleared after every sent attempt, and is never logged,
    // saved, or offered to a credential manager from here.
    val realLoginEnabled = canStartRealLogin(gatewayPresent = loginFlow != null)
    val captchaController = remember { CaptchaLoginController() }
    var captchaState by remember { mutableStateOf(captchaController.snapshot()) }
    var captchaImage by remember { mutableStateOf<ImageBitmap?>(null) }
    var captchaLoading by remember { mutableStateOf(false) }
    var username by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var passwordVisible by remember { mutableStateOf(false) }
    var rememberMe by remember { mutableStateOf(false) }
    // Until the first challenge lands, assume the form carries a captcha
    // (the manual field is the base case) and no remember-me checkbox.
    var hasCaptcha by remember { mutableStateOf(true) }
    var hasRememberMe by remember { mutableStateOf(false) }
    var submitting by remember { mutableStateOf(false) }
    var realLoginError by remember { mutableStateOf<String?>(null) }

    fun clearRealLoginSecrets() {
        password = ""
        passwordVisible = false
        captchaController.resetForNewLogin()
        captchaState = captchaController.snapshot()
        captchaImage = null
    }

    // Fetch one fresh challenge (or refresh just its image). Any gateway
    // failure lands on manual entry with a plain message — never a crash,
    // never a retry loop, and never a stale image under a dead challenge.
    fun loadCaptchaChallenge(refresh: Boolean = false, afterSubmit: Boolean = false) {
        val gateway = loginFlow ?: return
        if (!realLoginEnabled || captchaLoading || (submitting && !afterSubmit)) return
        captchaLoading = true
        captchaController.onChecking()
        captchaState = captchaController.snapshot()
        scope.launch {
            try {
                val result = withContext(Dispatchers.IO) {
                    if (refresh) gateway.refreshChallenge() else gateway.fetchChallenge()
                }
                when (result) {
                    is LoginFetchResult.Challenge -> {
                        val challenge = result.challenge
                        hasCaptcha = challenge.hasCaptcha
                        hasRememberMe = challenge.hasRememberMe
                        if (challenge.hasCaptcha && challenge.image == null) {
                            // No image to type from: a gateway failure, not
                            // a manual challenge over a placeholder.
                            captchaImage = null
                            captchaState = captchaController.onGatewayFailed()
                            realLoginError = loginFailureMessage(LoginFailureKind.Other)
                        } else {
                            captchaImage = challenge.image
                            captchaState = captchaController.onChallenge(challenge.challengeId, challenge.outcome)
                        }
                    }
                    LoginFetchResult.AlreadySignedIn -> {
                        clearRealLoginSecrets()
                        runCatching { onSignedIn() }
                            .onFailure { Log.warn("ui.login", "onSignedIn failed: ${it::class.simpleName}") }
                    }
                    is LoginFetchResult.Failed -> {
                        if (refresh && captchaImage != null) {
                            // Rust restored the pending challenge: the
                            // shown image and typed answer stay usable.
                            captchaState = captchaController.onCheckAborted()
                        } else {
                            captchaImage = null
                            captchaState = captchaController.onGatewayFailed()
                        }
                        realLoginError = loginFailureMessage(result.kind)
                    }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                // An FFI/platform LinkageError is a gateway failure like
                // any Exception (manual fallback, never a crash, as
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

    // The student's sign-in tap: the only path that submits. Values are
    // captured at the tap; fields disable while the one attempt is in
    // flight, and no outcome retries anything by itself — a failed
    // attempt needs a fresh challenge (fetched below where the pending
    // one was consumed) and a fresh tap.
    fun submitRealLogin() {
        val gateway = loginFlow ?: return
        if (!realLoginEnabled || submitting || captchaLoading) return
        val user = username.trim()
        val pass = password
        val answer = captchaState.answer
        if (user.isEmpty() || pass.isEmpty()) return
        if (hasCaptcha && answer.isBlank()) return
        submitting = true
        realLoginError = null
        val wasAuto = captchaController.recordSubmitTap()
        captchaState = captchaController.snapshot()
        scope.launch {
            try {
                val result = withContext(Dispatchers.IO) {
                    gateway.submit(user, pass, if (hasCaptcha) answer else "", rememberMe && hasRememberMe)
                }
                when (result) {
                    LoginSubmitResult.Success -> {
                        Log.info("ui.login", "real sign-in succeeded")
                        username = ""
                        rememberMe = false
                        clearRealLoginSecrets()
                        runCatching { onSignedIn() }
                            .onFailure { Log.warn("ui.login", "onSignedIn failed: ${it::class.simpleName}") }
                    }
                    is LoginSubmitResult.Failed -> {
                        Log.info("ui.login", "real sign-in failed", fields = mapOf("kind" to result.kind.name))
                        realLoginError = loginFailureMessage(result)
                        when (result.kind) {
                            // Nothing was sent: the challenge and the typed
                            // password stay, so the student can tap again
                            // after the cooldown / with the captcha filled.
                            LoginFailureKind.CoolingDown,
                            LoginFailureKind.AttemptInFlight,
                            LoginFailureKind.CaptchaRequired,
                            -> Unit
                            // No pending challenge to submit against:
                            // fetch a fresh one; password stays typed.
                            LoginFailureKind.InvalidArgument -> loadCaptchaChallenge(afterSubmit = true)
                            // The attempt was sent (or may have been): the
                            // password is cleared and the consumed
                            // challenge replaced. A wrong captcha is
                            // reported to the controller first, so a wrong
                            // auto answer would disable auto-fill (manual
                            // today, so this is defence in depth).
                            else -> {
                                if (result.kind == LoginFailureKind.CaptchaWrong) {
                                    captchaController.onWrongCaptcha(wasAuto)
                                    captchaState = captchaController.snapshot()
                                }
                                password = ""
                                passwordVisible = false
                                loadCaptchaChallenge(afterSubmit = true)
                            }
                        }
                    }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                if (e !is Exception && !e.isMissingPlatformApi()) throw e
                Log.warn("ui.login", "real sign-in gateway failed: ${e::class.simpleName}")
                password = ""
                passwordVisible = false
                realLoginError = loginFailureMessage(LoginFailureKind.Other)
                loadCaptchaChallenge(afterSubmit = true)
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
                runCatching { onSignedIn() }
                    .onFailure { Log.warn("ui.login", "onSignedIn failed: ${it::class.simpleName}", flowId) }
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
                        // the disclaimer below states. Manual captcha
                        // always; submission only on the sign-in tap.
                        // First challenge for this login session. Not again
                        // when this branch recomposes (a pause landing and
                        // lifting): refetching would clear the answer the
                        // student already typed for the shown image.
                        LaunchedEffect(Unit) {
                            if (captchaState.challengeId == null && captchaImage == null) loadCaptchaChallenge()
                        }
                        OutlinedTextField(
                            value = username,
                            onValueChange = { username = it },
                            modifier = Modifier.fillMaxWidth().testTag("login.username"),
                            enabled = !submitting,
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
                            enabled = !submitting,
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
                                    ({ loadCaptchaChallenge(refresh = true) })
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
                        // the tap exists only when the form is complete
                        // and no attempt/challenge fetch is in flight.
                        val canSubmit = !submitting && !captchaLoading &&
                            username.isNotBlank() && password.isNotEmpty() &&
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
 * CaptchaChallenge.kt). No ERP wording is echoed — the FFI layer drops
 * it — and no message suggests an automatic retry: every next attempt
 * is the student's own tap.
 */
private fun loginFailureMessage(kind: LoginFailureKind): String =
    loginFailureMessage(LoginSubmitResult.Failed(kind))

private fun loginFailureMessage(failed: LoginSubmitResult.Failed): String = when (failed.kind) {
    LoginFailureKind.Network ->
        "Couldn't reach the MITAOE ERP. Check your connection and try again."
    LoginFailureKind.InvalidCredentials ->
        "The ERP didn't accept that username or password. Check both and try again."
    LoginFailureKind.CaptchaWrong ->
        "That captcha wasn't right. Type the new image and try again."
    LoginFailureKind.CaptchaRequired ->
        "Type the captcha shown above, then sign in."
    LoginFailureKind.PasswordExpired ->
        "Your ERP password has expired. Change it on the ERP portal, then sign in here."
    LoginFailureKind.LockedOut -> {
        val wait = failed.retryAfterSecs?.let { " Try again in about ${waitText(it)}." } ?: ""
        "Your ERP account is locked after too many failed attempts.$wait " +
            "If it stays locked, contact the college office."
    }
    LoginFailureKind.CoolingDown -> {
        val wait = failed.untilUnix?.let { until ->
            val secs = until - nowMs() / 1000
            if (secs > 0) " Wait about ${waitText(secs)} before trying again." else ""
        } ?: ""
        "Too many failed attempts just now.$wait"
    }
    LoginFailureKind.AttemptInFlight ->
        "A sign-in attempt is already in progress."
    LoginFailureKind.OutcomeUnknown ->
        "The sign-in was sent but the ERP's answer couldn't be confirmed. " +
            "Wait a bit, then try again — don't keep tapping."
    LoginFailureKind.ErpUnavailable ->
        "The MITAOE ERP isn't answering properly right now. Try again later."
    LoginFailureKind.LayoutChanged ->
        "The ERP login page changed and this app couldn't read it. " +
            "Sign in on the ERP website for now."
    LoginFailureKind.InvalidArgument ->
        "That sign-in couldn't start. A fresh captcha is on its way — try again."
    LoginFailureKind.Other ->
        "Sign-in couldn't be completed. Try again."
}

private fun waitText(secs: Long): String = when {
    secs < 90 -> "$secs seconds"
    secs < 5400 -> "${(secs + 59) / 60} minutes"
    else -> "${(secs + 3599) / 3600} hours"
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
