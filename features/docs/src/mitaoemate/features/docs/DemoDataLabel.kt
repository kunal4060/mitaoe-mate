package mitaoemate.features.docs

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Info
import com.composables.icons.lucide.Lucide
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Space

/**
 * Mock-honesty label (docs/PLAN.md section 3c: demo mode is labelled on every screen).
 * Docs holds no sample-bundle pages: in the demo account its files are only ones the
 * student imported, so the label says that instead of calling them fictional. Shown
 * only for the demo account, so a real ERP account is never mislabelled once sync
 * lands. Features cannot depend on each other, so each carries its own copy.
 */
@Composable
internal fun DemoDataLabel(modifier: Modifier = Modifier) {
    if (!AppStore.view.account.demo) return
    val tone = AppTheme.tones.warning
    Row(
        modifier.fillMaxWidth().background(tone.subtle, MaterialTheme.shapes.medium)
            .padding(horizontal = Space.md, vertical = Space.sm).testTag("docs.demo_label"),
        horizontalArrangement = Arrangement.spacedBy(Space.sm),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Lucide.Info, null, Modifier.size(18.dp), tint = tone.onSubtle)
        Text(
            "Demo account — ERP sync isn't wired yet, so nothing here was downloaded from ERP in this build. Files you import are your real files.",
            style = MaterialTheme.typography.bodySmall,
            color = tone.onSubtle,
        )
    }
}
