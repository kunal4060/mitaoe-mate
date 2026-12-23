package mitaoemate.features.attendance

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
 * The caller decides: [AttendanceScreen]'s `demo` flag is the identity-first judgement
 * from `attendanceDataSource` (guarded multi-identity — DEMO2026 in either the account
 * or the shell's LocalUser slice is demo whatever the standing, any real identity in
 * either slice wins over a stale Demo standing, and standing decides only when nobody
 * is named), so this label carries no second gate
 * of its own — a standing-only check here left the identity-only demo account (named
 * before its standing flips) showing fictional figures unlabelled, and would have
 * labelled a real account on stale standing. Features cannot depend on each other, so
 * each feature carries its own copy of this label.
 */
@Composable
internal fun DemoDataLabel(modifier: Modifier = Modifier) {
    val tone = AppTheme.tones.warning
    // Measurements mirror design Callout (Vitap): shapes.large, Space.md padding, 18dp icon.
    Row(
        modifier.fillMaxWidth().background(tone.subtle, MaterialTheme.shapes.large)
            .padding(Space.md).testTag("attendance.demo_label"),
        horizontalArrangement = Arrangement.spacedBy(Space.sm),
    ) {
        Icon(Lucide.Info, null, Modifier.padding(top = 1.dp).size(18.dp), tint = tone.base)
        Text(
            "Demo data — not your ERP data. These attendance figures are fictional sample data.",
            // Weighted so the label uniformly fills the width left
            // by the icon, matching the other DemoDataLabel copies.
            modifier = Modifier.weight(1f),
            style = MaterialTheme.typography.bodySmall,
            color = tone.onSubtle,
        )
    }
}
