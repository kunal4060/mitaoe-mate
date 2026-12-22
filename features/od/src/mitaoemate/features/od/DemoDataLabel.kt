package mitaoemate.features.od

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
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Space

/**
 * Mock-honesty label (docs/PLAN.md section 3c: demo mode is labelled on every screen).
 * Unconditional: the caller shows this whenever the data itself is demo (isDemo),
 * never gated on the account. Demo data is gated to the demo account before it
 * reaches a screen, so fictional records are never shown unlabelled and real ERP
 * data is never mislabelled once sync lands. Features cannot depend on each
 * other, so each feature carries its own copy of this label.
 */
@Composable
internal fun DemoDataLabel(
    modifier: Modifier = Modifier,
    text: String =
        "Demo data — not your ERP data. ERP sync isn't wired yet, so this OD data is fictional.",
) {
    val tone = AppTheme.tones.warning
    Row(
        modifier.fillMaxWidth().background(tone.subtle, MaterialTheme.shapes.medium)
            .padding(horizontal = Space.md, vertical = Space.sm).testTag("od.demo_label"),
        horizontalArrangement = Arrangement.spacedBy(Space.sm),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Lucide.Info, null, Modifier.size(18.dp), tint = tone.onSubtle)
        Text(
            text,
            style = MaterialTheme.typography.bodySmall,
            color = tone.onSubtle,
        )
    }
}
