package mitaoemate.ui

import androidx.compose.foundation.layout.*
import androidx.compose.runtime.*
import androidx.compose.ui.graphics.vector.ImageVector

@Immutable
data class Feature(
    /** Stable: settings keys, routes, log src `ui.<id>`. */
    val id: String,
    val label: String,
    val icon: ImageVector,
    val actions: @Composable RowScope.() -> Unit = {},
    /**
     * A full screen for one item of this feature (a course, a day), opened with
     * [LocalOpenDetail]; the app draws it under a back arrow and the item's title. [item] is the
     * feature's own key; the screen survives process death, so it reloads by that key.
     */
    val detail: (@Composable (item: String) -> Unit)? = null,
    /** [content] owns the whole screen: its own bar and insets, no nav bar, never a tab. */
    val fullScreen: Boolean = false,
    /**
     * Makes the page a PDF from what the app has saved (off the main thread; returns its file path,
     * or null when there is nothing yet). A long press on the account button then offers to share
     * or print it ([PdfMenu]).
     */
    val pdf: (suspend (flow: String) -> String?)? = null,
    val content: @Composable () -> Unit,
)

class DetailOpener(
    private val current: String = "",
    private val push: (feature: String, item: String, title: String) -> Unit = { _, _, _ -> },
) {
    fun open(item: String, title: String) {
        // A blank title (an ERP row with no name) left the detail screen's
        // bar empty; the item key at least names what was opened.
        if (current.isNotBlank() && item.isNotBlank()) push(current, item, title.ifBlank { item })
    }

    fun open(feature: String, item: String, title: String) {
        // Same guard as above: a blank feature/item would push a detail route that
        // reloads by an empty key after process death and can never resolve.
        if (feature.isNotBlank() && item.isNotBlank()) push(feature, item, title.ifBlank { item })
    }
}

val LocalOpenDetail = staticCompositionLocalOf { DetailOpener() }

/**
 * Space a feature's scrolling content leaves at the bottom so its last item clears the floating
 * nav bar and the gesture area. Lists use it as their bottom content padding.
 */
val LocalContentPadding = staticCompositionLocalOf { PaddingValues() }
