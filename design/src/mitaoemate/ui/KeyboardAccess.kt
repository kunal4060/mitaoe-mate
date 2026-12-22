package mitaoemate.ui

import androidx.compose.foundation.focusable
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type

/**
 * Keyboard/D-pad path for the hand-rolled sliders. Semantics `setProgress`
 * alone is not focusable, so without this a keyboard user tabs straight past
 * the slider (the holiday/notebook packs grew their own copy of this; the
 * other packs never did). Left/Right step by 5% of the range in fraction
 * space — a Float span step overflows to infinity on a wider-than-
 * Float.MAX_VALUE range and jumps to the bound — and are consumed so focus
 * does not escape sideways; Up/Down stay free for focus traversal. Physical
 * direction: in RTL the thumb moves left as the value grows, so Right
 * decreases. The wrapper's focus ring (Button.kt) shows the focus.
 */
@Composable
fun Modifier.sliderKeys(enabled: Boolean, rtl: Boolean, onStep: (Float) -> Unit): Modifier {
    val latestOnStep by rememberUpdatedState(onStep)
    return onPreviewKeyEvent { event ->
        if (!enabled || event.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
        val step = 0.05f
        val delta = when (event.key) {
            Key.DirectionRight -> if (rtl) -step else step
            Key.DirectionLeft -> if (rtl) step else -step
            else -> return@onPreviewKeyEvent false
        }
        latestOnStep(delta)
        true
    }.focusable(enabled = enabled)
}

/**
 * Keyboard/D-pad/switch path for slide-to-confirm: focusable + Enter/Space,
 * without making the whole track tap-to-confirm (that would bypass the slide
 * gesture for touch). Enter fires on press, Space on release, like a button;
 * [keyHeld] stops auto-repeat from confirming repeatedly while the key is
 * held down, and resets when focus leaves or the control confirms/disables
 * mid-hold — otherwise the KeyUp lands on a node that is no longer focusable
 * and the next arming's first Enter is swallowed as a repeat.
 */
@Composable
fun Modifier.confirmKeys(enabled: Boolean, confirmed: Boolean, onConfirm: () -> Unit): Modifier {
    // One flag per key, not one shared: Enter's KeyUp clearing a Space hold
    // let Space's KeyUp confirm a second time (and vice versa).
    var enterHeld by remember { mutableStateOf(false) }
    var spaceHeld by remember { mutableStateOf(false) }
    val latestOnConfirm by rememberUpdatedState(onConfirm)
    LaunchedEffect(enabled, confirmed) { if (!enabled || confirmed) { enterHeld = false; spaceHeld = false } }
    return onPreviewKeyEvent { event ->
        if (!enabled || confirmed) {
            // Still clear the hold on KeyUp: a key pressed (or auto-repeating)
            // while disabled left the flag set, and the next arming's first
            // Enter was swallowed as a repeat.
            if (event.type == KeyEventType.KeyUp) when (event.key) {
                // DirectionCenter is the D-pad/remote confirm key (NavBar
                // activates on it too); without it a remote could focus the
                // track but never confirm.
                Key.Enter, Key.NumPadEnter, Key.DirectionCenter -> enterHeld = false
                Key.Spacebar -> spaceHeld = false
                else -> Unit
            }
            return@onPreviewKeyEvent false
        }
        when (event.key) {
            Key.Enter, Key.NumPadEnter, Key.DirectionCenter -> {
                if (event.type == KeyEventType.KeyDown && !enterHeld) {
                    enterHeld = true
                    latestOnConfirm()
                } else if (event.type == KeyEventType.KeyUp) {
                    enterHeld = false
                }
                true
            }
            Key.Spacebar -> {
                if (event.type == KeyEventType.KeyDown) {
                    spaceHeld = true
                } else if (event.type == KeyEventType.KeyUp && spaceHeld) {
                    spaceHeld = false
                    latestOnConfirm()
                }
                true
            }
            else -> false
        }
    }.onFocusChanged { if (!it.isFocused) { enterHeld = false; spaceHeld = false } }
        .focusable(enabled = enabled && !confirmed)
}
