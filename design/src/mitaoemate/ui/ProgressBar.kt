package mitaoemate.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.EaseOutCubic
import androidx.compose.animation.core.tween
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import mitaoemate.ui.system.isReducedMotion

@Composable
fun ProgressBar(value: Float, color: Color, modifier: Modifier = Modifier, height: Dp = 6.dp) {
    val v = remember { Animatable(0f) }
    // coerceIn passes NaN through (a 0/0 fraction upstream), and Animatable then
    // animates to NaN: treat a non-number as no progress.
    val target = if (value.isFinite()) value.coerceIn(0f, 1f) else 0f
    val reduced = isReducedMotion()
    LaunchedEffect(value, reduced) {
        if (reduced) v.snapTo(target) else v.animateTo(target, tween(Motion.SLOW * 2, easing = EaseOutCubic))
    }
    AppTheme.design.controls.ProgressTrack(
        progress = v.value,
        color = color,
        // Spoken progress (target, not the animated value, so TalkBack reads the result).
        modifier = modifier.semantics { progressBarRangeInfo = ProgressBarRangeInfo(target, 0f..1f) },
        // Theme tracks don't all guard it: a NaN/Infinity/negative height crashes layout.
        height = if (height.value.isFinite()) height.coerceAtLeast(0.dp) else 6.dp,
        trackColor = MaterialTheme.colorScheme.surfaceContainerHighest,
        haloColor = AppTheme.colors.card,
    )
}
