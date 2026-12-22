package mitaoemate.features.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.RefreshCw
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.username
import mitaoemate.ui.GroupItem
import mitaoemate.ui.ItemSwitch

/**
 * Background checking, honestly unavailable: signing in to the MITAOE ERP needs the captcha
 * only the student can solve, so the app cannot fetch new data while it is closed. The row
 * says that instead of offering a switch that would silently do nothing. Manual refresh
 * (pull, or More → Fetch all) is the way data updates.
 *
 * [content] (Sync history's Last/Next check stats) is always invoked with `on = false`, so
 * the last check still renders and no next check is promised. The card renders even where
 * the platform has no background-sync capability: it is the explicit unavailable row, so
 * neither it nor the stats are swallowed into a blank block.
 */
@Composable
fun BackgroundSyncSetting(content: @Composable ColumnScope.(on: Boolean) -> Unit = {}) {
    Column(
        Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp).clip(MaterialTheme.shapes.extraLarge)
            .background(MaterialTheme.colorScheme.surfaceContainerHigh)
            .padding(start = 16.dp, end = 16.dp, top = 6.dp, bottom = 16.dp),
    ) {
        GroupItem(
            "Check for changes",
            "sync.toggle",
            Lucide.RefreshCw,
            // Demo by identity as well as standing: the account can name
            // DEMO2026 before its standing flips to Demo during sign-in.
            if (AppStore.view.account.demo ||
                AppStore.view.account.username.equals("DEMO2026", ignoreCase = true)
            ) {
                "Not available in the demo: ERP login isn't available yet, so nothing is checked in the background. The demo shows offline sample data only."
            } else {
                "Not available: ERP sign-in needs a captcha only you can solve, so MITAOE Mate can't fetch in the background. Pull to refresh instead."
            },
            enabled = false,
            trailing = { ItemSwitch(false, {}, enabled = false, label = "Check for changes") },
        )
        content(false)
    }
}
