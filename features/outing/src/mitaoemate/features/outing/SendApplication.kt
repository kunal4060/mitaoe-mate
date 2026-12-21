package mitaoemate.features.outing

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import mitaoemate.core.Core
import mitaoemate.core.OutingResult
import mitaoemate.data.AppCore
import mitaoemate.data.AppScope
import mitaoemate.data.askedOtp
import mitaoemate.observability.Log
import mitaoemate.observability.flow
import mitaoemate.data.attempt

/**
 * Sends an application once in flow `outing.apply` (on [AppScope], so closing the screen doesn't cut
 * it off). [onResult] gets ERP's answer; [onError] a failure's words (it may have reached ERP);
 * an OTP wanted on the way opens the OTP prompt instead. [onDone] runs last either way.
 */
internal fun sendApplication(
    kind: String,
    call: suspend (flow: String, core: Core) -> OutingResult,
    onResult: (OutingResult) -> Unit,
    onError: (String) -> Unit,
    onDone: () -> Unit,
) {
    AppScope.launch {
        try {
            attempt {
                val result = flow("outing.apply") { id ->
                    Log.info("ui.outing", "apply", id, mapOf("kind" to kind))
                    withContext(Dispatchers.IO) { call(id, AppCore.await()) }
                        .also { Log.info("ui.outing", if (it.done) "applied" else "not applied", id, mapOf("kind" to kind, "done" to "${it.done}")) }
                }
                onResult(result)
            }.onFailure { e -> if (!askedOtp(e)) onError(failureOf(e, "")) }
        } finally {
            onDone()
        }
    }
}
