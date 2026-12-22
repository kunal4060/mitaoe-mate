package mitaoemate.features.docs

import androidx.compose.animation.core.*
import androidx.compose.foundation.gestures.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.*
import androidx.compose.ui.input.pointer.*
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.unit.IntSize
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

@Stable
internal class ZoomState(initial: Float, private val scope: CoroutineScope) {
    var scale by mutableFloatStateOf((initial.takeIf { it.isFinite() } ?: MIN).coerceIn(MIN, MAX))
        private set
    var offset by mutableStateOf(Offset.Zero)
        private set
    var size = IntSize.Zero
        private set
    private var running: Job? = null

    /** A resize (rotation, split-screen) can strand the offset outside the new bounds. */
    fun resize(next: IntSize) {
        size = next
        offset = clamp(offset, scale)
    }

    fun reset() = animateTo(1f, Offset.Zero)

    fun transform(factor: Float, centroid: Offset, pan: Offset) {
        // A degenerate pinch can report NaN/infinite zoom or centroid; feeding that to
        // coerceIn/graphicsLayer poisoned scale/offset for the rest of the viewing.
        if (!factor.isFinite() || !centroid.x.isFinite() || !centroid.y.isFinite() || !pan.x.isFinite() || !pan.y.isFinite()) return
        running?.cancel()
        val next = (scale * factor).coerceIn(MIN, MAX)
        // [centroid] is where the fingers are now and [pan] is how far they
        // moved, so the content point to keep under them sat under
        // centroid - pan before this event: offset' = centroid -
        // (centroid - pan - offset) * ratio. Adding pan outside instead
        // drifted a moving pinch by pan * (1 - ratio) — backwards on zoom-in.
        offset = clamp(centroid - (centroid - pan - offset) * (next / scale), next)
        scale = next
    }

    fun toggle(at: Offset) = if (scale > 1.05f) reset() else animateTo(2.5f, clamp(at - at * 2.5f, 2.5f))

    /** Button zoom (TalkBack/switch users have no pinch or double-tap): about the centre. */
    fun zoomBy(factor: Float) {
        if (!factor.isFinite() || factor <= 0f) return
        val next = (scale * factor).coerceIn(MIN, MAX)
        val centre = Offset(size.width / 2f, size.height / 2f)
        animateTo(next, clamp(centre - (centre - offset) * (next / scale), next))
    }

    private fun animateTo(s: Float, o: Offset) {
        running?.cancel()
        val fromScale = scale
        val fromOffset = offset
        running = scope.launch {
            animate(0f, 1f, animationSpec = spring(Spring.DampingRatioLowBouncy, Spring.StiffnessMediumLow)) { t, _ ->
                // The bouncy spring overshoots t past 1: resetting 5x -> 1x dipped
                // scale to ~0.35, and a resize in that window called clamp with
                // s < 1, where coerceIn(min > 0, 0) throws. Keep scale in range
                // and the offset inside the bounds for that scale throughout.
                scale = (fromScale + (s - fromScale) * t).coerceIn(MIN, MAX)
                offset = clamp(fromOffset + (o - fromOffset) * t, scale)
            }
        }
    }

    private fun clamp(o: Offset, s: Float): Offset =
        if (s <= 1f) Offset.Zero
        // NaN survives coerceIn (every comparison is false): finite inputs can
        // still overflow to Inf-Inf in transform's arithmetic, and a NaN offset
        // poisoned the graphicsLayer for the rest of the viewing.
        else Offset(
            if (o.x.isNaN()) 0f else o.x.coerceIn(size.width * (1 - s), 0f),
            if (o.y.isNaN()) 0f else o.y.coerceIn(size.height * (1 - s), 0f),
        )

    companion object {
        const val MIN = 1f
        const val MAX = 5f
    }
}

@Composable
internal fun rememberZoom(initial: Float = 1f): ZoomState {
    val scope = rememberCoroutineScope()
    return remember { ZoomState(initial, scope) }
}

internal fun Modifier.zoomGestures(
    zoom: ZoomState,
    list: Boolean,
    atTop: () -> Boolean = { false },
    atBottom: () -> Boolean = { false },
): Modifier = this
    .onSizeChanged { zoom.resize(it) }
    .pointerInput(zoom) { detectTapGestures(onDoubleTap = zoom::toggle) }
    .pointerInput(zoom, list) {
        awaitEachGesture {
            awaitFirstDown(requireUnconsumed = false)
            do {
                val event = awaitPointerEvent(PointerEventPass.Initial)
                val fingers = event.changes.count { it.pressed }
                if (fingers > 1) {
                    zoom.transform(event.calculateZoom(), event.calculateCentroid(), event.calculatePan())
                    event.changes.forEach { it.consume() }
                } else if (fingers == 1 && zoom.scale > 1.01f) {
                    val pan = event.calculatePan()
                    // A tap has zero pan: consuming it here, in the Initial pass,
                    // starved the zoom buttons drawn inside this box, so a zoomed
                    // image's zoom-out/re-centre buttons never received the tap.
                    // Only a real drag pans and (off a list) consumes.
                    if (pan != Offset.Zero) {
                        // In a list the vertical drag scrolls — but at the
                        // list's ends scrolling can move no further, and the
                        // zoom offset alone decides whether the first page's
                        // top / last page's bottom is on screen at all: a
                        // centre button-zoom left both cut off with no
                        // single-finger way back. Pan the offset there.
                        val panY = when {
                            !list -> pan.y
                            pan.y > 0f && atTop() -> pan.y
                            pan.y < 0f && atBottom() -> pan.y
                            else -> 0f
                        }
                        zoom.transform(1f, Offset.Zero, Offset(pan.x, panY))
                        if (!list) event.changes.forEach { it.consume() }
                    }
                }
            } while (event.changes.any { it.pressed })
        }
    }

internal fun Modifier.zoomed(zoom: ZoomState): Modifier = graphicsLayer {
    transformOrigin = TransformOrigin(0f, 0f)
    scaleX = zoom.scale
    scaleY = zoom.scale
    translationX = zoom.offset.x
    translationY = zoom.offset.y
}
