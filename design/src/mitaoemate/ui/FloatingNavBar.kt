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
 * Bar height at the user's font scale (DESIGN-REVIEW P1 #14): 62dp up to fontScale 1.3,
 * then +20dp per unit of scale (66dp at 1.5, 76dp at 2.0) so the selected tab's label
 * is not clipped by the pill. Renderers that still read [FloatingNavBarHeight] directly
 * keep 62dp; SharedNavItem's icon-only-unselected rule protects their labels meanwhile.
 */
@Composable
@ReadOnlyComposable
fun floatingNavBarHeight(): Dp {
    val fontScale = LocalDensity.current.fontScale
    return FloatingNavBarHeight + ((fontScale - 1.3f).coerceIn(0f, 0.7f) * 20f).dp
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
