package mitaoemate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Copy
import com.composables.icons.lucide.Lucide

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun RegnoPill(regno: String, modifier: Modifier = Modifier) {
    val tones = AppTheme.tones
    // Trimmed once: a padded ERP number displayed and copied its padding.
    val number = regno.trim()
    // No number, no pill: a blank one was a tappable empty capsule whose tap
    // only toasted "Nothing to copy".
    if (number.isBlank()) return
    // 48dp touch target around the 34dp visual pill. copyable's own click
    // copies and carries the "Copy" click label; passing an onTap that did
    // the same copy suppressed that label, so TalkBack announced a bare
    // button with the number and no hint it copies.
    Box(modifier.minimumInteractiveComponentSize().copyable(number), Alignment.Center) {
        Row(
            Modifier.clip(CircleShape).background(tones.accent).height(34.dp).padding(horizontal = 13.dp),
            horizontalArrangement = Arrangement.spacedBy(7.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            // One line, capped: a long ERP number wrapped inside the fixed 34dp
            // pill and its second line was clipped away.
            Text(number, Modifier.widthIn(max = 220.dp), style = MaterialTheme.typography.labelLargeEmphasized.nums(), color = tones.onAccent, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Icon(Lucide.Copy, null, Modifier.size(14.dp), tint = tones.onAccent)
        }
    }
}
