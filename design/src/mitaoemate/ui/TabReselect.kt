package mitaoemate.ui

import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.*
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.emptyFlow
import kotlinx.coroutines.isActive
import mitaoemate.data.LocalPageVisible
import mitaoemate.ui.system.isReducedMotion

val LocalTabReselect = staticCompositionLocalOf<Flow<Unit>> { emptyFlow() }

@Composable
fun ScrollToTopOnReselect(state: LazyListState) {
    val reselect = LocalTabReselect.current
    val visible by rememberUpdatedState(LocalPageVisible.current)
    // Reduced motion: jump, don't glide the whole list past the user.
    val reduced by rememberUpdatedState(isReducedMotion())
    LaunchedEffect(reselect, state) {
        reselect.collect {
            if (visible && state.layoutInfo.totalItemsCount > 0) {
                // A finger grabbing the list mid-glide cancels the scroll
                // animation with CancellationException; uncaught, it killed
                // this collector and tab-reselect never worked again for the
                // rest of the composition. Swallow only that interruption —
                // real cancellation of this effect still propagates.
                try {
                    if (reduced) state.scrollToItem(0) else state.animateScrollToItem(0)
                } catch (e: CancellationException) {
                    if (!currentCoroutineContext().isActive) throw e
                }
            }
        }
    }
}

@Composable
fun ScrollToTopOnReselect(state: ScrollState) {
    val reselect = LocalTabReselect.current
    val visible by rememberUpdatedState(LocalPageVisible.current)
    val reduced by rememberUpdatedState(isReducedMotion())
    LaunchedEffect(reselect, state) {
        reselect.collect {
            if (visible) {
                // Same interrupted-glide guard as the LazyList overload above.
                try {
                    if (reduced) state.scrollTo(0) else state.animateScrollTo(0)
                } catch (e: CancellationException) {
                    if (!currentCoroutineContext().isActive) throw e
                }
            }
        }
    }
}
