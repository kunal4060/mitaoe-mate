package mitaoemate.features.grades

import androidx.compose.animation.core.Animatable
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import mitaoemate.ui.system.isReducedMotion

/**
 * The float the count-up animates to. A finite Double past Float.MAX_VALUE
 * (drifted GPA-scale data, e.g. 1e308) converts to Float Infinity, which
 * must no more reach the Animatable than NaN may: it would stick there for
 * every later value and print "Infinity" while counting. Such a value
 * animates to 0 and the final frame prints the Double as given.
 */
internal fun countUpTarget(value: Double): Float = value.toFloat().takeIf { it.isFinite() } ?: 0f

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun CountUp(value: Double, style: TextStyle, modifier: Modifier = Modifier, color: Color = Color.Unspecified) {
    val reduced = isReducedMotion()
    val shown = remember { Animatable(0f) }
    val spec = MaterialTheme.motionScheme.slowEffectsSpec<Float>()
    // True from the first frame for each new value (remember keyed on
    // it), not only once the effect starts: isRunning is still false
    // on that frame, which flashed the final value before counting.
    // A value with no finite float form has nothing to count through:
    // showing the 0.00 it animates to, then the full figure, would read
    // as a real zero GPA for the length of the animation.
    val countable = value.toFloat().isFinite()
    var counting by remember(value) { mutableStateOf(!reduced && countable) }
    // A non-finite value must never reach the Animatable: animating to NaN
    // would leave it NaN for every later, finite value too.
    LaunchedEffect(value, reduced) {
        if (reduced) {
            shown.snapTo(countUpTarget(value))
            counting = false
        } else {
            counting = true
            shown.animateTo(countUpTarget(value), spec)
            counting = false
        }
    }
    // The last frame lands exactly on the value, not the float's rounding of it.
    val text = when {
        !value.isFinite() -> "—"
        counting && countable -> shown.value.toDouble().fixed2()
        else -> value.fixed2()
    }
    Text(text, modifier, style = style, color = color, maxLines = 1)
}
