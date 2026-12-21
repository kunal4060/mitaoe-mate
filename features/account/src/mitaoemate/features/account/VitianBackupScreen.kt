package mitaoemate.features.account

import androidx.compose.animation.AnimatedContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.autofill.ContentType
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentType
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.composables.icons.lucide.Check
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.ShieldCheck
import com.composables.icons.lucide.Unlink
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.launch
import mitaoemate.core.CoreError
import mitaoemate.core.VitianAction
import mitaoemate.core.VitianBackup
import mitaoemate.core.VitianStatus
import mitaoemate.data.AppStore
import mitaoemate.data.coreFlow
import mitaoemate.data.problemOf
import mitaoemate.observability.Log
import mitaoemate.observability.logAction
import mitaoemate.ui.AppDialog
import mitaoemate.ui.AppSheet
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Button
import mitaoemate.ui.ButtonVariant
import mitaoemate.ui.Dot
import mitaoemate.ui.GroupItem
import mitaoemate.ui.GroupSegment
import mitaoemate.ui.ItemSwitch
import mitaoemate.ui.ListGroup
import mitaoemate.ui.Page
import mitaoemate.ui.StatusChip
import mitaoemate.ui.VITIAN_BACKUP
import mitaoemate.ui.ago
import mitaoemate.ui.heroCookie
import mitaoemate.ui.neutralTone
import mitaoemate.ui.rememberHaptics
import mitaoemate.ui.rememberNow
import mitaoemate.ui.rememberSyncedTextFieldState
import mitaoemate.ui.showToast

private const val OTP_LENGTH = 6

private val COVERED_AREAS = listOf(
    "Semesters",
    "Attendance & class history",
    "Timetable",
    "Marks",
    "Exams",
    "Mentor",
)

private enum class BusyAction { CONNECT, SUBMIT_OTP, RESEND_OTP, CANCEL_OTP, TOGGLE, DISCONNECT }

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
/** Local-only build (RED-TEAM-2 P0-2): no backup server session can be started. */
fun VitianBackupScreen() {
    Page("Backup", VITIAN_BACKUP) { padding ->
        Text(
            "Backup isn't available in this build. Your ERP login stays on this phone.",
            Modifier.padding(padding).padding(20.dp),
            style = MaterialTheme.typography.bodyMedium,
        )
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
@Suppress("unused")
private fun VitianBackupScreenRemoteDisabled() {
    Page("VITian backup", VITIAN_BACKUP) { padding ->
        VitianBackupBody(padding)
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun VitianBackupSheet(autoConnect: Boolean = false, onDismiss: () -> Unit) {
    // Local-only build: never auto-connect, never show the sheet.
    LaunchedEffect(Unit) { onDismiss() }
}
@OptIn(ExperimentalMaterial3Api::class)
@Suppress("unused")
@Composable
private fun VitianBackupSheetRemoteDisabled(autoConnect: Boolean = false, onDismiss: () -> Unit) {
    AppSheet(onDismiss, "vitian.sheet") {
        Row(
            Modifier.fillMaxWidth().padding(start = 20.dp, end = 8.dp, bottom = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text("VITian backup", Modifier.weight(1f), style = MaterialTheme.typography.titleLarge)
            Button(onDismiss, Modifier.testTag("vitian.sheet.done"), variant = ButtonVariant.Ghost) {
                Text("Done")
            }
        }
        VitianBackupBody(
            PaddingValues(bottom = 24.dp),
            Modifier.heightIn(max = 620.dp),
            autoConnect = autoConnect,
            onConnected = if (autoConnect) onDismiss else null,
        )
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun VitianBackupBody(
    padding: PaddingValues,
    modifier: Modifier = Modifier,
    autoConnect: Boolean = false,
    onConnected: (() -> Unit)? = null,
) {
    val scope = rememberCoroutineScope()
    val focus = LocalFocusManager.current
    val haptics = rememberHaptics()
    val vitian = AppStore.view.vitian
    val status = vitian.status

    var busy by remember { mutableStateOf<BusyAction?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var code by remember { mutableStateOf("") }
    var confirmingDisconnect by remember { mutableStateOf(false) }
    var renewing by remember { mutableStateOf(status is VitianStatus.Expired) }

    // Clear stale code/error when moving between status stages (e.g. AwaitingOtp -> Connected),
    // while keeping them intact on OtpRejected where status stays AwaitingOtp.
    LaunchedEffect(status::class) {
        if (status !is VitianStatus.AwaitingOtp) code = ""
        if (status is VitianStatus.Expired) renewing = true
        if (status is VitianStatus.Disconnected) renewing = false
        error = null
    }

    fun runAction(
        kind: BusyAction,
        flowName: String,
        action: VitianAction,
        onSuccess: (() -> Unit)? = null,
    ) {
        if (busy != null) return
        scope.launch {
            busy = kind
            error = null
            var flowId = ""
            try {
                coreFlow(flowName) { c, f ->
                    flowId = f
                    c.vitianAction(f, action)
                }
                haptics.confirm()
                onSuccess?.invoke()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                haptics.reject()
                Log.warn("ui.vitian", "$flowName failed", flowId, mapOf("error" to "${e::class.simpleName}"))
                error = vitianErrorMessage(e, flowId)
            } finally {
                busy = null
            }
        }
    }

    fun connect() {
        scope.logAction("vitian.connect", "ui.vitian", "connect")
        runAction(BusyAction.CONNECT, "vitian.connect", VitianAction.Connect)
    }

    LaunchedEffect(autoConnect) {
        if (autoConnect && status is VitianStatus.Expired && busy == null) connect()
    }

    fun submitOtp() {
        if (code.length != OTP_LENGTH || busy != null) return
        focus.clearFocus()
        scope.logAction("vitian.submit_otp", "ui.vitian", "submit otp")
        runAction(BusyAction.SUBMIT_OTP, "vitian.submit_otp", VitianAction.SubmitOtp(code)) {
            showToast(
                if (renewing) "Backup session renewed" else "Backup session connected",
                "VITian will step in when ERP expires.",
            )
            renewing = false
            onConnected?.invoke()
        }
    }

    fun resendOtp() {
        scope.logAction("vitian.resend_otp", "ui.vitian", "resend otp")
        runAction(BusyAction.RESEND_OTP, "vitian.resend_otp", VitianAction.ResendOtp) {
            showToast("New code sent", "Check your MITAOE email.")
        }
    }

    fun cancelOtp() {
        focus.clearFocus()
        scope.logAction("vitian.cancel_otp", "ui.vitian", "cancel otp")
        runAction(BusyAction.CANCEL_OTP, "vitian.cancel_otp", VitianAction.CancelOtp)
    }

    fun setEnabled(enabled: Boolean) {
        haptics.toggle(enabled)
        scope.logAction("vitian.toggle", "ui.vitian", "enabled $enabled")
        runAction(BusyAction.TOGGLE, "vitian.toggle", VitianAction.SetEnabled(enabled))
    }

    fun disconnect() {
        scope.logAction("vitian.disconnect", "ui.vitian", "disconnect")
        runAction(BusyAction.DISCONNECT, "vitian.disconnect", VitianAction.Disconnect) {
            showToast("Disconnected", "VITian backup session removed.")
        }
    }

    LazyColumn(modifier, contentPadding = padding) {
        item(key = "hero") { VitianHero(vitian, Modifier.animateItem()) }
        item(key = "controls") {
            when (status) {
                VitianStatus.Disconnected, is VitianStatus.Expired -> SetupGroup(
                    expired = status is VitianStatus.Expired,
                    busy = busy != null,
                    connecting = busy == BusyAction.CONNECT,
                    error = error,
                    onConnect = ::connect,
                    onDisconnectClick = { confirmingDisconnect = true },
                    modifier = Modifier.animateItem(),
                )
                is VitianStatus.AwaitingOtp -> OtpGroup(
                    message = status.message,
                    code = code,
                    onCodeChange = { next ->
                        code = next
                        error = null
                    },
                    busy = busy,
                    error = error,
                    onSubmit = ::submitOtp,
                    onResend = ::resendOtp,
                    onCancel = ::cancelOtp,
                    modifier = Modifier.animateItem(),
                )
                is VitianStatus.Connected -> ConnectedGroup(
                    enabled = vitian.enabled,
                    busy = busy != null,
                    error = error,
                    onToggle = ::setEnabled,
                    onDisconnectClick = { confirmingDisconnect = true },
                    modifier = Modifier.animateItem(),
                )
            }
        }
        item(key = "coverage") { CoverageGroup(Modifier.animateItem()) }
    }

    if (confirmingDisconnect) {
        AppDialog(
            { confirmingDisconnect = false },
            "Disconnect VITian backup?",
            "Disconnect",
            {
                confirmingDisconnect = false
                disconnect()
            },
            icon = Lucide.Unlink,
            danger = true,
            confirmTag = "vitian.disconnect.confirm",
        ) {
            Text("This signs out of your backup VITian session and removes it from this phone. You can set it up again anytime.")
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun VitianHero(vitian: VitianBackup, modifier: Modifier = Modifier) {
    val scheme = MaterialTheme.colorScheme
    val tones = AppTheme.tones
    val status = vitian.status
    val title = when (status) {
        VitianStatus.Disconnected -> "Off"
        is VitianStatus.AwaitingOtp -> "Verification needed"
        is VitianStatus.Connected -> if (vitian.enabled) "Active" else "Paused"
        is VitianStatus.Expired -> "Session expired"
    }
    val chipTone = when (status) {
        VitianStatus.Disconnected -> neutralTone
        is VitianStatus.AwaitingOtp -> tones.accentTone
        is VitianStatus.Connected -> if (vitian.enabled) tones.success else neutralTone
        is VitianStatus.Expired -> tones.warning
    }
    val dotColor = when (status) {
        VitianStatus.Disconnected -> scheme.outlineVariant
        is VitianStatus.AwaitingOtp -> tones.accent
        is VitianStatus.Connected -> if (vitian.enabled) tones.success.base else scheme.outlineVariant
        is VitianStatus.Expired -> tones.warning.base
    }
    val linkedAt = when (status) {
        is VitianStatus.Connected -> status.linkedAt
        is VitianStatus.Expired -> status.linkedAt
        VitianStatus.Disconnected, is VitianStatus.AwaitingOtp -> null
    }
    val now by rememberNow()
    val linkedAgo = remember(now, linkedAt) { linkedAt?.let { ago(it, now) } }
    val usedAgo = remember(now, vitian.lastUsedAt) { vitian.lastUsedAt?.let { ago(it, now) } }
    val statusLine = when (status) {
        VitianStatus.Disconnected -> "Not connected yet"
        is VitianStatus.AwaitingOtp -> "Check your MITAOE email for the 6-digit code"
        is VitianStatus.Connected -> when {
            linkedAgo != null && usedAgo != null -> "Linked $linkedAgo · Last used $usedAgo"
            linkedAgo != null -> "Linked $linkedAgo · Not used yet"
            else -> "Connected"
        }
        is VitianStatus.Expired -> when {
            linkedAgo != null && usedAgo != null -> "Linked $linkedAgo · Last used $usedAgo"
            linkedAgo != null -> "Linked $linkedAgo · Renew to resume"
            else -> "Renew to resume backup refreshes"
        }
    }

    Column(
        modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp).clip(MaterialTheme.shapes.extraLarge)
            .background(tones.accentTone.subtle).heroCookie().padding(18.dp).testTag("vitian.hero"),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Row(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text("Backup session", style = MaterialTheme.typography.labelLarge, color = tones.accentTone.onSubtle)
                StatusChip(title, chipTone)
            }
            Text(title, style = MaterialTheme.typography.headlineSmallEmphasized, color = scheme.onSurface)
            Text(
                "Uses a long-lived VITian session when ERP expires, so daily refreshes don't keep asking for OTP.",
                style = MaterialTheme.typography.bodyMedium,
                color = tones.accentTone.onSubtle,
            )
        }
        Row(
            Modifier.fillMaxWidth().background(AppTheme.colors.card, MaterialTheme.shapes.large)
                .padding(horizontal = 12.dp, vertical = 10.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Dot(size = 8.dp, color = dotColor)
            Text(statusLine, style = MaterialTheme.typography.bodyMedium, color = scheme.onSurface)
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun SetupGroup(
    expired: Boolean,
    busy: Boolean,
    connecting: Boolean,
    error: String?,
    onConnect: () -> Unit,
    onDisconnectClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    ListGroup(
        if (expired) "Renew" else "Set up",
        modifier,
        footer = "Uses your saved ERP credentials and sends a one-time email code. Signing in here may sign out the official VITian-AP app on your phone.",
    ) {
        GroupSegment {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Button(
                    if (busy) null else onConnect,
                    Modifier.fillMaxWidth().heightIn(min = 52.dp).testTag("vitian.connect"),
                ) {
                    AnimatedContent(connecting, contentAlignment = Alignment.Center, label = "vitian.connect") { loading ->
                        if (loading) {
                            LoadingIndicator(Modifier.size(24.dp))
                        } else {
                            Text(
                                if (expired) "Renew backup session" else "Set up backup session",
                                style = MaterialTheme.typography.titleMedium,
                            )
                        }
                    }
                }
                if (expired) {
                    Button(
                        if (busy) null else onDisconnectClick,
                        Modifier.fillMaxWidth().testTag("vitian.disconnect"),
                        variant = ButtonVariant.Ghost,
                    ) {
                        Text("Disconnect", color = AppTheme.tones.danger.base)
                    }
                }
                error?.let {
                    Text(
                        it,
                        Modifier.testTag("vitian.error"),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.error,
                    )
                }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun OtpGroup(
    message: String,
    code: String,
    onCodeChange: (String) -> Unit,
    busy: BusyAction?,
    error: String?,
    onSubmit: () -> Unit,
    onResend: () -> Unit,
    onCancel: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val scheme = MaterialTheme.colorScheme
    val digitsOnly = remember {
        InputTransformation {
            val clean = asCharSequence().filter(Char::isDigit).take(OTP_LENGTH)
            if (clean.length != length || clean.toString() != asCharSequence().toString()) {
                replace(0, length, clean)
            }
        }
    }
    ListGroup(
        "Verify your email",
        modifier,
        footer = "Enter the 6-digit code VITian sent to your MITAOE email.",
    ) {
        GroupSegment {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(
                    message.ifBlank { "Enter the 6-digit code sent to your MITAOE email." },
                    style = MaterialTheme.typography.bodyMedium,
                    color = scheme.onSurfaceVariant,
                )
                OutlinedTextField(
                    rememberSyncedTextFieldState(code, onCodeChange),
                    Modifier.fillMaxWidth().testTag("vitian.otp_input").semantics { contentType = ContentType.SmsOtpCode },
                    enabled = busy == null,
                    isError = error != null,
                    label = { Text("6-digit code") },
                    placeholder = { Text("000000") },
                    textStyle = MaterialTheme.typography.headlineSmallEmphasized.copy(
                        fontFamily = FontFamily.Monospace,
                        fontWeight = FontWeight.SemiBold,
                        letterSpacing = 4.sp,
                        textAlign = TextAlign.Center,
                    ),
                    inputTransformation = digitsOnly,
                    keyboardOptions = KeyboardOptions(
                        keyboardType = KeyboardType.Number,
                        autoCorrectEnabled = false,
                        imeAction = ImeAction.Done,
                    ),
                    onKeyboardAction = { onSubmit() },
                    lineLimits = TextFieldLineLimits.SingleLine,
                    shape = MaterialTheme.shapes.large,
                )
                error?.let {
                    Text(
                        it,
                        Modifier.testTag("vitian.error"),
                        style = MaterialTheme.typography.bodySmall,
                        color = scheme.error,
                    )
                }
                Button(
                    if (code.length == OTP_LENGTH && busy == null) onSubmit else null,
                    Modifier.fillMaxWidth().heightIn(min = 52.dp).testTag("vitian.otp_submit"),
                ) {
                    AnimatedContent(busy == BusyAction.SUBMIT_OTP, contentAlignment = Alignment.Center, label = "vitian.otp_submit") { loading ->
                        if (loading) {
                            LoadingIndicator(Modifier.size(24.dp))
                        } else {
                            Text("Submit", style = MaterialTheme.typography.titleMedium)
                        }
                    }
                }
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(
                        if (busy == null) onResend else null,
                        Modifier.weight(1f).testTag("vitian.otp_resend"),
                        variant = ButtonVariant.Tonal,
                    ) {
                        Text(if (busy == BusyAction.RESEND_OTP) "Sending…" else "Resend code")
                    }
                    Button(
                        if (busy == null) onCancel else null,
                        Modifier.weight(1f).testTag("vitian.otp_cancel"),
                        variant = ButtonVariant.Ghost,
                    ) {
                        Text("Cancel")
                    }
                }
            }
        }
    }
}

@Composable
private fun ConnectedGroup(
    enabled: Boolean,
    busy: Boolean,
    error: String?,
    onToggle: (Boolean) -> Unit,
    onDisconnectClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    ListGroup("Controls", modifier) {
        GroupItem(
            "Use when ERP session expires",
            "vitian.toggle",
            Lucide.ShieldCheck,
            if (enabled) "Steps in automatically when Web ERP asks for OTP" else "Paused — Web ERP only until turned back on",
            enabled = !busy,
            on = enabled,
            onClick = { onToggle(!enabled) },
            trailing = { ItemSwitch(enabled, onToggle, enabled = !busy) },
        )
        GroupItem(
            "Disconnect",
            "vitian.disconnect",
            Lucide.Unlink,
            "Sign out of VITian and remove this backup session",
            enabled = !busy,
            tone = AppTheme.tones.danger,
            onClick = onDisconnectClick,
        )
        error?.let {
            GroupSegment {
                Text(
                    it,
                    Modifier.testTag("vitian.error"),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.error,
                )
            }
        }
    }
}

@Composable
private fun CoverageGroup(modifier: Modifier = Modifier) {
    val scheme = MaterialTheme.colorScheme
    val success = AppTheme.tones.success
    ListGroup(
        "What it covers",
        modifier,
        footer = "Past semesters, Biometric, Outings, Calendar, Grades, Course page, Profile, and Wrapped always use Web ERP.",
    ) {
        GroupSegment {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                COVERED_AREAS.forEach { area ->
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Icon(Lucide.Check, null, Modifier.size(16.dp), tint = success.base)
                        Text(area, style = MaterialTheme.typography.bodyMedium, color = scheme.onSurface)
                    }
                }
            }
        }
    }
}

private fun vitianErrorMessage(e: Throwable, flowId: String): String = when (e) {
    is CoreError.OtpRejected -> e.reason.ifBlank { "That code didn't work. Check the newest email and try again." }
    is CoreError.InvalidCredentials -> "ERP rejected your saved password. Update it in Account first."
    is CoreError.Other -> e.reason.ifBlank { problemOf(e, flowId).message }
    else -> problemOf(e, flowId).message
}
