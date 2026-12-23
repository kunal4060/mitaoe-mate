package mitaoemate.features.calendar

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
 * Unconditional: the caller gates it on `isDemo` (CalendarScreen, from
 * `calendarDataSource`), so a real ERP account never renders it, and the
 * fictional bundle is labelled even when DEMO2026 is named before its
 * standing flips to Demo — re-judging the account here (standing or
 * username alone, without the shell's LocalUser slice) left exactly
 * that transition unlabelled or mislabelled. Features cannot depend on
 * each other, so each feature carries its own copy of this label.
 */
@Composable
internal fun DemoDataLabel(modifier: Modifier = Modifier) {
    val tone = AppTheme.tones.warning
    Row(
        modifier.fillMaxWidth().background(tone.subtle, MaterialTheme.shapes.medium)
            .padding(horizontal = Space.md, vertical = Space.sm).testTag("calendar.demo_label"),
        horizontalArrangement = Arrangement.spacedBy(Space.sm),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Lucide.Info, null, Modifier.size(18.dp), tint = tone.onSubtle)
        Text(
            "Demo data — not your ERP data. These holidays and exams are fictional.",
            style = MaterialTheme.typography.bodySmall,
            color = tone.onSubtle,
        )
    }
}
