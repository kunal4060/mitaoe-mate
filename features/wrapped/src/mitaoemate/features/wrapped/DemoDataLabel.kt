package mitaoemate.features.wrapped

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Info
import com.composables.icons.lucide.Lucide
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.username
import mitaoemate.ui.AppTheme

/**
 * Mock-honesty label (docs/PLAN.md section 3c: demo mode is labelled on every screen).
 * Wrapped is a full-screen story, so instead of the banner other features carry, this
 * badge is overlaid on the slide canvas itself: it shows on screen, in the share-sheet
 * preview, and burned into every shared or saved image, wallpaper included, so fictional
 * demo figures never leave the app looking like a real student's semester. Shown only
 * for the demo account, so a real ERP account is never mislabelled once sync lands.
 * Features cannot depend on each other, so each feature carries its own copy.
 */
internal fun demoDataActive(): Boolean {
    // Identity first, standing only when nobody is named — the same gate
    // as the shell's Wrapped card: DEMO2026 named before its standing
    // flips must still be labelled fictional (on the share image too),
    // and a real username must never be labelled demo on a stale standing.
    // A blank username is nobody named, not a real account: it must not
    // suppress the demo standing (an unlabelled share image otherwise).
    val user = AppStore.view.account.username?.trim()?.takeIf { it.isNotEmpty() }
    return user?.equals("DEMO2026", ignoreCase = true) ?: AppStore.view.account.demo
}

@Composable
internal fun DemoDataBadge(modifier: Modifier = Modifier) {
    if (!demoDataActive()) return
    val tone = AppTheme.tones.warning
    Row(
        modifier.background(tone.subtle, MaterialTheme.shapes.large)
            .padding(horizontal = 10.dp, vertical = 5.dp)
            .testTag("wrapped.demo_label")
            // Merged: TalkBack read the badge text and this description as two stops.
            .semantics(mergeDescendants = true) { contentDescription = "Demo data, fictional, not your ERP data" },
        horizontalArrangement = Arrangement.spacedBy(5.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Lucide.Info, null, Modifier.size(13.dp), tint = tone.onSubtle)
        Text("Demo data · fictional", color = tone.onSubtle, style = type(11f, 700, 0f, 1.1f), maxLines = 1)
    }
}
