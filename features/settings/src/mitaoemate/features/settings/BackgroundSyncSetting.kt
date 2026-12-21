package mitaoemate.features.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.RefreshCw
import mitaoemate.platform.Platform
import mitaoemate.ui.GroupItem
import mitaoemate.ui.ItemSwitch

/**
 * Background checking, honestly unavailable: signing in to the MITAOE ERP needs the captcha
 * only the student can solve, so the app cannot fetch new data while it is closed. The row
 * says that instead of offering a switch that would silently do nothing. Manual refresh
 * (pull, or More → Fetch all) is the way data updates.
 */
@Composable
fun BackgroundSyncSetting() {
    if (!Platform.actions.capabilities.backgroundSync) return
    Column(
        Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp).clip(MaterialTheme.shapes.extraLarge)
            .background(MaterialTheme.colorScheme.surfaceContainerHigh)
            .padding(start = 16.dp, end = 16.dp, top = 6.dp, bottom = 16.dp),
    ) {
        GroupItem(
            "Check for changes",
            "sync.toggle",
            Lucide.RefreshCw,
            "Not available: ERP sign-in needs a captcha only you can solve, so MITAOE Mate can't fetch in the background. Pull to refresh instead.",
            enabled = false,
            trailing = { ItemSwitch(false, {}, enabled = false) },
        )
    }
}
