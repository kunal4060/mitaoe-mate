package mitaoemate.features.login

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.platform.*
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.CalendarDays
import com.composables.icons.lucide.Check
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
 * P0-1 (docs/RED-TEAM-2.md): real ERP login is hard-disabled in this build. The only
 * sign-in this screen can start is the demo account below; there is deliberately no
 * username/password field, no credential-manager pick or save, and no retry that
 * replays typed credentials, so a real MITAOE ERP password cannot be submitted from
 * here at all. Restore a real form only once the MasterSoft erp-client (with manual
 * captcha and no silent re-login) is wired in place of the legacy VTOP client.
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
    // FFI gateway over the Rust LoginFlow; null until the erp-client lands,
    // and unreachable while REAL_ERP_LOGIN_ENABLED is false either way.
    loginFlow: LoginFlowGateway? = null,
    onSignedIn: () -> Unit,
) {
    val strings = appStrings
    val scheme = MaterialTheme.colorScheme
    val scope = rememberCoroutineScope()
    var phase by remember { mutableStateOf<LoginPhase>(LoginPhase.Idle) }
    // Captcha challenge state for the real login flow (auto-solve first,
    // manual fallback always — rust/erp-proto/src/login_flow.rs, mirrored
    // by CaptchaLoginController in LoginFlowSeam.kt). Wired but unreachable
    // while REAL_ERP_LOGIN_ENABLED is false; see CaptchaChallenge.kt for
    // the exact gate-opening conditions. No ERP credential field exists on
    // this screen until then, and nothing here submits a login.
    val captchaController = remember { CaptchaLoginController() }
    var captchaState by remember { mutableStateOf(captchaController.snapshot()) }
    var captchaImage by remember { mutableStateOf<ImageBitmap?>(null) }
    var captchaLoading by remember { mutableStateOf(false) }

    // Fetch one fresh challenge and run the solver once for it. Any gateway
    // failure lands on manual entry — never a crash, never a retry loop.
    fun loadCaptchaChallenge() {
        val gateway = loginFlow ?: return
        if (!canStartRealLogin(gatewayPresent = true) || captchaLoading) return
        captchaLoading = true
        captchaController.onChecking()
        captchaState = captchaController.snapshot()
        scope.launch {
            var fetched = false
            try {
                val challenge = withContext(Dispatchers.IO) { gateway.fetchChallenge() }
                fetched = true
                if (challenge.image == null) {
                    // No image to review a pre-fill against (or type from):
                    // that is a gateway failure, not a manual challenge
                    // over a placeholder the student cannot read.
                    captchaImage = null
                    captchaState = captchaController.onGatewayFailed()
                    return@launch
                }
                captchaImage = challenge.image
                val outcome = withContext(Dispatchers.IO) { gateway.solve(challenge) }
                captchaState = captchaController.onChallenge(challenge.challengeId, outcome)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                // An FFI/platform LinkageError is a gateway failure like
                // any Exception (manual fallback, never a crash, as
                // offMain already treats it); other Errors still escape.
                if (e !is Exception && !e.isMissingPlatformApi()) throw e
                Log.warn("ui.login", "captcha gateway failed: ${e::class.simpleName}")
                // A failed fetch leaves the previous challenge's image up for
                // an answer that no longer belongs to any live challenge;
                // a failed solve keeps its fresh image for manual entry.
                if (!fetched) captchaImage = null
                captchaState = captchaController.onGatewayFailed()
            } finally {
                captchaLoading = false
            }
        }
    }
    val openingDemo = phase == LoginPhase.OpeningDemo
    val problem = (phase as? LoginPhase.Failed)?.problem
    val config = AppStore.view.clientConfig
    val loginPaused = config.pausedFor("vtop_login")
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
            val pausedNow = AppStore.view.clientConfig.pausedFor("vtop_login") != null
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
                captchaController.resetForNewLogin()
                captchaState = captchaController.snapshot()
                captchaImage = null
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
                    strings.loginSubtitleDemo,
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
                                            { if (AppStore.view.clientConfig.pausedFor("vtop_login") != null) checkResult = strings.stillPaused },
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
                    // Demo-only disclaimer: it must describe exactly what this build does —
                    // no ERP credentials are asked for, collected or sent anywhere by the app.
                    Box(Modifier.testTag("login.disclaimer")) {
                        Callout(
                            Lucide.Lock,
                            neutralTone,
                            strings.loginDisclaimerDemo,
                        )
                    }
                    Spacer(Modifier.height(Space.xl))
                    // Real-login captcha challenge (manual field + auto-fill
                    // status), behind the hard-disable gate: renders nothing
                    // until REAL_ERP_LOGIN_ENABLED opens, so this build stays
                    // demo-only exactly as the disclaimer above states.
                    if (canStartRealLogin(gatewayPresent = loginFlow != null)) {
                        // First challenge for this login session; the solver
                        // runs once for it inside loadCaptchaChallenge. Not
                        // again when this branch recomposes (a pause landing
                        // and lifting): refetching would clear the answer
                        // the student already typed for the shown image.
                        LaunchedEffect(Unit) {
                            if (captchaState.challengeId == null && captchaImage == null) loadCaptchaChallenge()
                        }
                        CaptchaChallengeField(
                            image = captchaImage,
                            answer = captchaState.answer,
                            onAnswerChange = { captchaState = captchaController.onAnswerChange(it) },
                            autoStatus = captchaState.autoStatus,
                            // Fresh image = fresh challenge id; the manual
                            // field stays editable throughout.
                            onRefresh = if (captchaLoading) null else ({ loadCaptchaChallenge() }),
                            modifier = Modifier.padding(bottom = Space.lg),
                        )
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
                    Spacer(Modifier.height(Space.lg))
                    Callout(
                        Lucide.Info,
                        neutralTone,
                        strings.needRealErpData,
                    )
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
        // onOpenVtop is the design module's parameter name; it opens the MITAOE ERP.
        ClientNoticeSheet(
            n,
            config,
            onDismiss = { sheetNotice = null },
            onUpdate = openUrl,
            onOpenVtop = openErp,
            onDismissNotice = if (n.dismissible) ({
                sheetNotice = null
                dismissNotice(n)
            }) else null,
        )
    }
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

// The demo account (vmate-core/src/demo.rs): fictional data from the bundle embedded
// in the core (vmate-core/assets/demo.json), opened offline — never ERP, never a server.
private const val DEMO_USERNAME = "DEMO2026"
private const val DEMO_PASSWORD = "mitaoemate-demo"
