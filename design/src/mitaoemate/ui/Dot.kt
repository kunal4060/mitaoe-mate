package mitaoemate.ui

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.*

@Composable
fun Dot(modifier: Modifier = Modifier, size: Dp = 5.dp, color: Color = Color.Transparent, ring: Color? = null) {
    val side = if (size.value.isFinite()) size.coerceAtLeast(0.dp) else 0.dp
    Box(
        modifier.size(side).background(color, CircleShape)
            // A 0dp dot (negative/NaN size coerced above) still painted its
            // 1.2dp ring stroke as a stray speck.
            .then(if (ring != null && side > 0.dp) Modifier.border(1.2.dp, ring, CircleShape) else Modifier),
    )
}
