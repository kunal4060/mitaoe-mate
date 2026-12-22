package mitaoemate.ui

import androidx.compose.foundation.pager.*
import androidx.compose.runtime.*
import mitaoemate.ui.system.isReducedMotion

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
    // The collector above only sees settledPage *changes*: an external selection
    // change (a semester pick forcing the Semester view, insights turning off
    // and dropping the Planner page) or a pages change that moves/removes the
    // selected page left the pager showing one page while `selected` named
    // another, indefinitely — or, when the page count shrank, the clamp to the
    // new last page was reported through onSwipe as if the user had swiped
    // there, overwriting the caller's corrected selection. Follow the caller
    // instead: scroll to the selected page when it exists (a tap that already
    // animates there just retargets the same animation), and when a pages
    // change removed the selection, report the page actually showing so the
    // caller corrects to it (the shrink-to-one case, without waiting for a
    // clamp that may never change settledPage). First composition is left to
    // the collector's initial emission, so onSwipe is not called twice.
    var previousPages by remember { mutableStateOf<List<T>?>(null) }
    // Reduced motion: an external selection change jumps, it does not glide —
    // every other design animation gates on this, the pager sync did not.
    // Keyed into the effect so turning it on mid-glide cancels the animation
    // and lands instantly instead of finishing the sweep.
    val reduced = isReducedMotion()
    LaunchedEffect(pages, selected, reduced) {
        val pagesChanged = previousPages != null && previousPages != pages
        previousPages = pages
        val index = pages.indexOf(selected)
        when {
            // Settled-page value, not index: duplicate page values are already
            // showing the selection wherever they settled.
            index >= 0 -> if (pages.getOrNull(pager.settledPage) != selected && index < pager.pageCount) {
                if (reduced) pager.scrollToPage(index) else pager.animateScrollToPage(index)
            }
            pagesChanged && pages.isNotEmpty() ->
                swiped(pages[pager.settledPage.coerceIn(pages.indices)])
        }
    }
    return pager
}
