package mitaoemate.ui.system

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.unit.IntSize

/**
 * Shared backdrop layer recorded by [BackdropHost]. Any [ThemePack] renderer that needs live
 * pixels behind floating chrome sets `needsBackdrop = true` and reads [LocalBackdrop].
 */
@Stable
class BackdropState(val layer: GraphicsLayer) {
    var rootPosition by mutableStateOf(Offset.Zero)
        internal set
    var size by mutableStateOf(IntSize.Zero)
        internal set
    var frame by mutableLongStateOf(0L)
        private set
    var ready by mutableStateOf(false)
        internal set

    // Plain counter behind [frame]: the recording draw must not READ the snapshot
    // state it writes (`frame = frame + 1` in drawWithContent subscribed that very
    // draw scope to frame, so every write invalidated it again — a self-sustaining
    // redraw loop re-recording the whole screen forever while a backdrop pack was
    // on). Writing a fresh value still invalidates overlay readers each record.
    private var frameCount = 0L

    internal fun nextFrame() {
        frame = ++frameCount
    }
}

val LocalBackdrop = staticCompositionLocalOf<BackdropState?> { null }

/**
 * Records [content] into a [GraphicsLayer] when [enabled] is true and exposes it via
 * [LocalBackdrop] to sibling [overlay] chrome (nav bar, toasts, floating controls).
 * When [enabled] is false, no recording pass runs and [LocalBackdrop] is null.
 *
 * The composition structure is identical either way: branching the whole subtree
 * on [enabled] (the old shape) disposed and recreated everything under it when a
 * theme switch crossed the needsBackdrop line — switching to/from a glass pack
 * in Theme Studio threw away the shell's plain-`remember` state (dialogs, text
 * fields, expanded rows, in-flight animations) even though only the recording
 * modifier needed to appear. Only the modifier and the provided state toggle.
 */
@Composable
fun BackdropHost(
    enabled: Boolean,
    modifier: Modifier = Modifier,
    content: @Composable BoxScope.() -> Unit,
    overlay: @Composable BoxScope.() -> Unit,
) {
    val layer = rememberGraphicsLayer()
    val state = remember(layer) { BackdropState(layer) }
    Box(modifier) {
        Box(
            if (enabled) {
                Modifier
                    .fillMaxSize()
                    .onGloballyPositioned { coords ->
                        state.rootPosition = coords.positionInRoot()
                        state.size = coords.size
                    }
                    .drawWithContent {
                        if (size.width > 0f && size.height > 0f) {
                            layer.record { this@drawWithContent.drawContent() }
                            state.ready = true
                            state.nextFrame()
                            drawLayer(layer)
                        } else {
                            // No pixels recorded at this size: overlay must not keep
                            // sampling the stale layer from before the shrink to zero.
                            state.ready = false
                            drawContent()
                        }
                    }
            } else {
                // No stale sampling on the next enable: the first enabled draw
                // re-records before the overlay draws, but layout-phase readers
                // of `ready` must not see the pre-disable frame as current.
                state.ready = false
                // Match the host box without influencing its measurement, so
                // align() inside content resolves as it did in the plain Box.
                Modifier.matchParentSize()
            },
            content = content,
        )
        CompositionLocalProvider(LocalBackdrop provides if (enabled) state else null) {
            overlay()
        }
    }
}
