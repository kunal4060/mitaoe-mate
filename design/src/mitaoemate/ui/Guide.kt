package mitaoemate.ui

import androidx.compose.runtime.*
import androidx.compose.ui.graphics.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.withContext
import mitaoemate.core.Core
import mitaoemate.core.GuideError
import mitaoemate.data.AppCore
import mitaoemate.data.Problem
import mitaoemate.data.ProblemKind
import mitaoemate.data.attempt
import mitaoemate.data.orNull
import mitaoemate.observability.flow

class LoadedGuide<T>(val value: T?, val problem: Problem?, val retry: () -> Unit)

/**
 * A guide Rust keeps ([cached]) and checks with the server ([fetch]): the kept copy at once, then
 * the server's if it changed. A problem shows only when there is nothing to show. Flow `guide.open`.
 */
@Composable
fun <T> rememberGuide(key: Any, cached: (Core) -> T?, fetch: suspend (Core, String) -> T): LoadedGuide<T> {
    var value by remember(key) { mutableStateOf<T?>(null) }
    var problem by remember(key) { mutableStateOf<Problem?>(null) }
    var round by remember(key) { mutableIntStateOf(0) }
    // The effect is keyed only by key/round: read the latest loaders, not the first
    // composition's captures, if the caller swaps them under the same key.
    val latestCached by rememberUpdatedState(cached)
    val latestFetch by rememberUpdatedState(fetch)
    LaunchedEffect(key, round) {
        problem = null
        flow("guide.open") { f ->
            val core = orNull { AppCore.await() }
            if (core == null) {
                // Same rule as a failed fetch below: a problem only when there is
                // nothing to show (a retry after a cached copy loaded keeps it).
                // AppCore.await only throws on terminal boot failure (the deferred
                // completes exceptionally once, never retries in-process): that is
                // not an offline state, and a Retry button could never succeed.
                if (value == null) problem = Problem(ProblemKind.UNEXPECTED, "Couldn't load page", "Please restart the app and try again.", f, retryable = false, userInitiated = true, scope = null)
                return@flow
            }
            orNull { withContext(Dispatchers.IO) { latestCached(core) } }?.let { value = it }
            attempt { withContext(Dispatchers.IO) { latestFetch(core, f) } }
                .onSuccess { value = it }
                .onFailure { e ->
                    if (value != null) return@onFailure
                    // Only GuideError.Unreachable is a connectivity failure; any
                    // other throw from the fetch lambda (a local parse/state bug)
                    // was misreported as "check your internet".
                    problem = when {
                        e is GuideError.NeedsUpdate -> Problem(ProblemKind.UNEXPECTED, "Update the app", "This page needs a newer version of the app.", f, retryable = false, userInitiated = true, scope = null)
                        e is GuideError -> Problem(ProblemKind.OFFLINE, "Couldn't load page", "Check your internet connection and try again.", f, retryable = true, userInitiated = true, scope = null)
                        else -> Problem(ProblemKind.UNEXPECTED, "Couldn't load page", "Try again in a moment — if it keeps happening, update MITAOE Mate and try again.", f, retryable = true, userInitiated = true, scope = null)
                    }
                }
        }
    }
    return LoadedGuide(value, problem) { round++ }
}

@Composable
fun rememberGuideImage(path: String): ImageBitmap? {
    var image by remember(path) { mutableStateOf<ImageBitmap?>(null) }
    LaunchedEffect(path) {
        val core = orNull { AppCore.await() } ?: return@LaunchedEffect
        image = orNull { withContext(Dispatchers.IO) { core.cachedGuideImage(path)?.let(::decodeImageFile) } }
        flow("guide.image") { f ->
            orNull { withContext(Dispatchers.IO) { decodeImageFile(core.fetchGuideImage(f, path)) } }?.let { image = it }
        }
    }
    return image
}
