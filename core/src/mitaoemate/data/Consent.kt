package mitaoemate.data

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import mitaoemate.core.ConsentAnswer

/**
 * Answers to Rust's remaining consent prompt (registration-number sharing, [AppStore.view.consent]).
 * Server cookie/handover consent UI was removed for the phone-only MITAOE build: the shell
 * auto-denies those asks (see App.kt) so nothing is shared and no prompt hangs.
 */
object Consent {
    fun answer(flow: String, id: ULong, answer: ConsentAnswer) {
        AppScope.launch {
            attempt { withContext(Dispatchers.IO) { AppCore.await().consentAnswer(flow, id, answer) } }
        }
    }
}
