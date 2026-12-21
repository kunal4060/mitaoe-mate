package mitaoemate.features.developer

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import mitaoemate.data.attempt
import mitaoemate.observability.Inspector
import mitaoemate.observability.Log

internal actual suspend fun exportLogsPath(): String? = attempt {
    withContext(Dispatchers.IO) { Inspector.exportFile().path }
}.getOrElse {
    Log.error("ui.inspector", "export failed: ${it::class.simpleName}")
    null
}
