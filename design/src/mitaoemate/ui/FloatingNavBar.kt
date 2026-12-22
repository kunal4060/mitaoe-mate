package mitaoemate.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

val FloatingNavBarHeight = 62.dp

/**
 * Bar height at the user's font scale (DESIGN-REVIEW P1 #14): 62dp below fontScale 1.3,
 * then the two-line-label height below (64.4dp at 1.3, 69.2dp at 1.5, 71.6dp at 1.6),
 * rising to 76dp at 2.0, so the selected tab's label is not clipped by the pill.
 * Renderers that still read [FloatingNavBarHeight] directly
 * keep 62dp; SharedNavItem's icon-only-unselected rule protects their labels meanwhile.
 */
@Composable
@ReadOnlyComposable
fun floatingNavBarHeight(): Dp {
    // coerceIn passes NaN through: a non-finite fontScale would make the bar NaN dp tall.
    val fontScale = LocalDensity.current.fontScale.takeIf { it.isFinite() } ?: 1f
    val grown = FloatingNavBarHeight + ((fontScale - 1.3f).coerceIn(0f, 0.7f) * 20f).dp
    // The +20/unit slope undershot a two-line selected label ("Course page",
    // "Admit card") between 1.3 and 1.6: SharedNavItem needs icon 21 + gap 2 +
    // two label lines at 10.5sp capped to fontScale 1.6 with 1.15 line height
    // (24.15dp per unit of capped scale), plus the 5dp pad each side —
    // 64.4dp at 1.3, 69.2dp at 1.5, 71.6dp at 1.6, against grown's 62/66/68.
    // The label overflowed the pill by up to ~3.6dp in that band.
    val twoLine = if (fontScale >= 1.3f) (33f + 24.15f * minOf(fontScale, 1.6f)).dp else FloatingNavBarHeight
    return maxOf(grown, twoLine)
}
val FloatingNavBarPad = 5.dp

/** Floating navigation bar rendered by the active [mitaoemate.ui.system.NavBarRenderer]. */
@Composable
fun FloatingNavBar(
    tabs: List<Feature>,
    position: () -> Float,
    modifier: Modifier = Modifier,
    trackModifier: Modifier = Modifier,
    lift: () -> Float = { 0f },
    dragVelocity: () -> Float = { 0f },
    filledIcon: (Feature) -> ImageVector = { it.icon },
    itemModifier: @Composable (index: Int, feature: Feature) -> Modifier,
) = AppTheme.design.navBar.Draw(
    tabs = tabs,
    position = position,
    modifier = modifier,
    trackModifier = trackModifier,
    lift = lift,
    dragVelocity = dragVelocity,
    filledIcon = filledIcon,
    itemModifier = itemModifier,
)
