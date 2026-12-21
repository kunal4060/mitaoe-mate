package mitaoemate.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.rememberUpdatedState
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.withContext
import mitaoemate.data.Foreground
import mitaoemate.platform.isMissingPlatformApi

@Composable
fun <T> rememberOnResume(initial: T, check: () -> T): State<T> {
    // produceState only relaunches on a resume: run the latest check, not the
    // first composition's capture (callers close over env/caps that can change).
    val latestCheck by rememberUpdatedState(check)
    return produceState(initial, Foreground.resumes) {
        value = try {
            withContext(Dispatchers.IO) { latestCheck() }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Throwable) {
            if (e is Exception || e.isMissingPlatformApi()) value else throw e
        }
    }
}
