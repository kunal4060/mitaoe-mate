package mitaoemate.features.login

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.platform.*
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.CalendarDays
import com.composables.icons.lucide.Check
import com.composables.icons.lucide.GraduationCap
import com.composables.icons.lucide.Info
import com.composables.icons.lucide.Lock
import com.composables.icons.lucide.Lucide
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
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Button
import mitaoemate.ui.ClientNoticeBanner
import mitaoemate.ui.ClientNoticeSheet
import mitaoemate.ui.LocalOpenNotice
import mitaoemate.ui.LocalOpenUpdateUrl
import mitaoemate.ui.LoginPausedCard
import mitaoemate.ui.ProblemBanner
import mitaoemate.ui.Space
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
fun LoginScreen(core: suspend () -> Core = { AppCore.await() }, onSignedIn: () -> Unit) {
    val strings = appStrings
    val scheme = MaterialTheme.colorScheme
    val scope = rememberCoroutineScope()
    var phase by remember { mutableStateOf<LoginPhase>(LoginPhase.Idle) }
    val openingDemo = phase == LoginPhase.OpeningDemo
    val problem = (phase as? LoginPhase.Failed)?.problem
    val config = AppStore.view.clientConfig
    val loginPaused = config.pausedFor("vtop_login")
    val topNotice = config.notices.firstOrNull()
    var checkingConfig by remember { mutableStateOf(false) }
    // Cleared whenever the pause changes or lifts, so an old answer never sits under a new pause.
    var checkResult by remember(loginPaused) { mutableStateOf<String?>(null) }
    // Shown here when the shell gives no notice sheet (LocalOpenNotice).
    var sheetNotice by remember { mutableStateOf<ClientNotice?>(null) }
    val openNoticeLocal = LocalOpenNotice.current
    val openNotice: (ClientNotice) -> Unit = { openNoticeLocal?.invoke(it) ?: run { sheetNotice = it } }
    val openUpdateLocal = LocalOpenUpdateUrl.current
    val openUrl: (String) -> Unit = { url -> openUpdateLocal?.invoke(url) ?: Platform.actions.openUrl(url) }
    val openErp = { Platform.actions.openUrl(MITAOE_ERP_URL); Unit }

    // The demo account never reaches the ERP, so a paused sign-in doesn't stop it.
    // This is the only sign-in call on this screen, and it only ever passes the
    // demo constants — never anything the student typed (there is nowhere to type).
    fun openDemo() {
        if (openingDemo) return
        phase = LoginPhase.OpeningDemo
        scope.launch {
            var flowId = ""
            val next = attempt {
                flow("login.demo") { id ->
                    flowId = id
                    withContext(Dispatchers.IO) { core().signIn(id, DEMO_USERNAME, DEMO_PASSWORD) }
                }
            }.fold(
                { result ->
                    when (result) {
                        is SignIn.Done -> LoginPhase.Idle.also { onSignedIn() }
                        // The demo account has no extra sign-in step; anything else is a broken demo bundle.
                        is SignIn.NeedsOtp -> LoginPhase.Failed(demoUnavailable(flowId, strings))
                    }
                },
                { e -> LoginPhase.Failed(problemOf(e, flowId)) },
            )
            // The paused screen has no problem banner, so a failed demo says why in a toast.
            phase = if (loginPaused != null && next is LoginPhase.Failed) {
                showToast(strings.couldntOpenDemo, next.problem.message)
                LoginPhase.Idle
            } else {
                next
            }
            Log.info("ui.login", "demo sign-in result", flowId, mapOf("problem" to "${(next as? LoginPhase.Failed)?.problem?.kind}"))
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
                Text("MITAOE Mate", style = MaterialTheme.typography.headlineLargeEmphasized)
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
                            if (!checkingConfig) scope.launch {
                                checkingConfig = true
                                checkResult = null
                                attempt { flow("config.refresh") { id -> withContext(Dispatchers.IO) { core().refreshClientConfig(id) } } }.fold(
                                    { if (AppStore.view.clientConfig.pausedFor("vtop_login") != null) checkResult = strings.stillPaused },
                                    // Offline or server down: the card stays as it was.
                                    { checkResult = strings.couldntCheck },
                                )
                                checkingConfig = false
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
                } else {
                    topNotice?.let { notice ->
                        ClientNoticeBanner(
                            notice,
                            onDetails = { openNotice(notice) },
                            onDismiss = if (notice.dismissible) ({
                                scope.launch {
                                    // Not dismissed (signed out of Core meanwhile): logged by flow(); it shows again.
                                    attempt { flow("notice.dismiss") { id -> withContext(Dispatchers.IO) { core().dismissNotice(id, notice.id, notice.revision) } } }
                                }
                            }) else null,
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

    sheetNotice?.let { n ->
        // onOpenVtop is the design module's parameter name; it opens the MITAOE ERP.
        ClientNoticeSheet(n, config, onDismiss = { sheetNotice = null }, onUpdate = openUrl, onOpenVtop = openErp)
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
