package mitaoemate.features.settings

import androidx.compose.runtime.Composable
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.ShieldCheck
import mitaoemate.core.VitianBackup
import mitaoemate.core.VitianStatus
import mitaoemate.data.AppStore
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Chevron
import mitaoemate.ui.GroupItem

/** Row for the optional VITian backup session, shared by main Settings and Onboarding. */
@Composable
fun VitianBackupSetting(onClick: () -> Unit) {
    val vitian = AppStore.view.vitian
    GroupItem(
        "VITian backup",
        "settings.vitian_backup",
        Lucide.ShieldCheck,
        vitianStatusSummary(vitian),
        onClick = onClick,
        trailing = { Chevron() },
        tone = if (vitian.status is VitianStatus.Expired) AppTheme.tones.warning else null,
        on = vitian.enabled && vitian.status is VitianStatus.Connected,
    )
}

private fun vitianStatusSummary(vitian: VitianBackup): String = when (vitian.status) {
    VitianStatus.Disconnected -> "Off · keeps refreshing without ERP OTP"
    is VitianStatus.AwaitingOtp -> "Waiting for email code"
    is VitianStatus.Connected -> if (vitian.enabled) "Connected · backup active" else "Connected · paused"
    is VitianStatus.Expired -> "Session expired · tap to renew"
}
