package mitaoemate.features.exams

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
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Info
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Space

/**
 * Mock-honesty label (docs/PLAN.md section 3c: demo mode is labelled on every screen).
 * Unconditional: the caller gates it on `isDemo` (ExamsScreen, from
 * `examsDataSource`), so a real ERP account never renders it, and
 * the fictional bundle is labelled even when DEMO2026 is named
 * before its standing flips to Demo — re-judging the account here
 * (standing or username alone, without the shell's LocalUser
 * slice) left exactly that transition unlabelled or mislabelled,
 * and a real identity in either slice must win. Data source,
 * label and the demo-disabled improvement entry share that one
 * judgement. Features cannot depend on each other, so each
 * feature carries its own copy of this label.
 */
/**
 * Fictional-demo honesty only: ERP sync is wired for real accounts,
 * so the label must not claim otherwise — the demo account simply
 * never shows ERP data.
 */
internal const val DEMO_DATA_LABEL_TEXT =
    "Demo data — fictional, not your ERP data. This exam schedule is made up for the demo account."

@Composable
internal fun DemoDataLabel(modifier: Modifier = Modifier) {
    val tone = AppTheme.tones.warning
    // Measurements mirror design Callout (Vitap): shapes.large, Space.md padding, 18dp icon.
    Row(
        modifier.fillMaxWidth().background(tone.subtle, MaterialTheme.shapes.large)
            .padding(Space.md).testTag("exams.demo_label"),
        horizontalArrangement = Arrangement.spacedBy(Space.sm),
    ) {
        Icon(Lucide.Info, null, Modifier.padding(top = 1.dp).size(18.dp), tint = tone.base)
        Text(
            DEMO_DATA_LABEL_TEXT,
            // Weighted so the label uniformly fills the width left
            // by the icon, matching the other DemoDataLabel copies.
            modifier = Modifier.weight(1f),
            style = MaterialTheme.typography.bodySmall,
            color = tone.onSubtle,
        )
    }
}
