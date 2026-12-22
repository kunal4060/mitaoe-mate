package mitaoemate.ui

import androidx.compose.foundation.text.input.*
import androidx.compose.runtime.*

/**
 * A [TextFieldState] for a caller that keeps the text as a String: the user's edits go to
 * [onValueChange], and a new [value] from the caller (a reset, an autofilled code) replaces the
 * text without coming back through [onValueChange]. A [value] that is only an edit the caller
 * hasn't recomposed with yet is left alone, so fast typing never loses a character. Not saved
 * across recreation (it may hold a password); the caller's [value] fills it again.
 */
@Composable
fun rememberSyncedTextFieldState(value: String, onValueChange: (String) -> Unit): TextFieldState {
    val state = remember { TextFieldState(value) }
    val sync = remember { Sync(value) }
    val change by rememberUpdatedState(onValueChange)
    LaunchedEffect(state) {
        snapshotFlow { state.text.toString() }.collect {
            if (it != sync.held) {
                sync.held = it
                sync.sent += it
                trimSent(sync.sent)
                change(it)
            }
        }
    }
    LaunchedEffect(value) {
        when (value) {
            state.text.toString() -> sync.settle(value)
            in sync.sent -> {
                // Acknowledged echo: drop it and everything before it, so a later
                // genuine reset to one of those values is not mistaken for an echo.
                repeat(sync.sent.indexOf(value) + 1) { sync.sent.removeAt(0) }
            }
            else -> {
                sync.settle(value)
                state.setTextAndPlaceCursorAtEnd(value)
            }
        }
    }
    return state
}

/**
 * Bound the unacknowledged-edit history by count AND total characters: count
 * alone kept 64 full copies of a pasted megabyte (one per keystroke after the
 * paste) alive for the field's lifetime. The newest edit always stays — it is
 * the one an echo is most likely to name — even if it alone exceeds the budget.
 */
internal fun trimSent(sent: MutableList<String>) {
    // Long, not Int: enough huge entries overflowed the Int sum negative and
    // the character bound silently stopped trimming.
    var chars = sent.sumOf { it.length.toLong() }
    while (sent.size > 1 && (sent.size > 64 || chars > 8_192)) {
        chars -= sent.removeAt(0).length
    }
}

private class Sync(var held: String) {
    val sent = mutableListOf<String>()

    fun settle(value: String) {
        held = value
        sent.clear()
    }
}
