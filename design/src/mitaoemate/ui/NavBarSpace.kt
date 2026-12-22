package mitaoemate.ui

import androidx.compose.runtime.*

/**
 * How far the floating nav bar's top edge is above the window's bottom, in px, as it slides with
 * scrolling and in and out with pushes; 0 when no bar is shown. The shell keeps it current, so
 * things floating over every screen can sit above the bar. Read it in a layout or
 * offset lambda so following the bar only relayouts.
 */
object NavBarSpace {
    private val state = mutableIntStateOf(0)

    // Clamped at the source: a negative write (a bar top measured past the
    // window bottom) pushed toasts/pills down over the bar they sit above.
    var px: Int
        get() = state.intValue
        set(value) { state.intValue = value.coerceAtLeast(0) }
}
