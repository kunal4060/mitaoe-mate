package mitaoemate.ui

import androidx.compose.foundation.pager.*
import androidx.compose.runtime.*

@Composable
fun <T> rememberSyncedPager(pages: List<T>, selected: T, onSwipe: suspend (T) -> Unit): PagerState {
    val pager = rememberPagerState(pages.indexOf(selected).coerceAtLeast(0)) { pages.size }
    val current by rememberUpdatedState(selected)
    val shown by rememberUpdatedState(pages)
    val swiped by rememberUpdatedState(onSwipe)
    LaunchedEffect(pager) {
        snapshotFlow { pager.settledPage }.collect { settled ->
            val page = shown.getOrNull(settled) ?: return@collect
            // No size>1 guard: shrinking to one page must still correct a stale selection
            // (e.g. Lab filter when the last lab course disappears) to that sole page.
            if (page != current) swiped(page)
        }
    }
    return pager
}
