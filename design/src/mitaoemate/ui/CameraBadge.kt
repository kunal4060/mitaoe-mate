package mitaoemate.ui

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.unit.*
import com.composables.icons.lucide.Camera
import com.composables.icons.lucide.Lucide

@Composable
fun CameraBadge(size: Dp, modifier: Modifier = Modifier) {
    val tones = AppTheme.tones
    val safeSize = if (size.value.isFinite()) size.coerceAtLeast(0.dp) else 0.dp
    // The fixed 3dp ring swallowed a badge under ~6dp whole (and drew on a
    // 0dp one); clamp it to the badge. Callers' 28/32dp keep the full ring.
    Box(modifier.size(safeSize).background(tones.accent, CircleShape).border(minOf(3.dp, safeSize / 2), tones.accentTone.subtle, CircleShape), Alignment.Center) {
        Icon(Lucide.Camera, null, Modifier.size(safeSize * 0.47f), tint = tones.onAccent)
    }
}
