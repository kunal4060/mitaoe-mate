package mitaoemate.ui

import androidx.compose.foundation.layout.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.unit.*

@Composable
fun SkeletonList(modifier: Modifier = Modifier, count: Int = 5, height: Dp = 96.dp) {
    // SectionCard pads by the density-scaled Space.lg, so subtract that, not
    // the raw value: at density 1.15/0.85 the card came out taller/shorter
    // than the height the caller asked for.
    val pad = AppTheme.design.dp(Space.lg)
    Column(modifier) {
        // Bounded: count/height are caller numbers, and an unbounded repeat
        // (a data size passed by mistake) composed until OOM instead of
        // showing a loading list. 24 cards already overflow any screen.
        repeat(count.coerceIn(0, 24)) {
            SectionCard(Modifier.fillMaxWidth().padding(bottom = Space.md)) {
                Row(Modifier.heightIn(min = if (height.value.isFinite()) (height.coerceIn(0.dp, 480.dp) - pad * 2).coerceAtLeast(0.dp) else 0.dp), verticalAlignment = Alignment.CenterVertically) {
                    Skeleton(width = 44.dp, height = 44.dp, radius = Radii.md)
                    Spacer(Modifier.width(Space.md))
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.Center) {
                        Skeleton(width = 180.dp, height = 14.dp)
                        Spacer(Modifier.height(Space.sm))
                        Skeleton(width = 110.dp, height = 11.dp)
                    }
                }
            }
        }
    }
}
