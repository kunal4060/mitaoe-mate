package mitaoemate.features.developer

import mitaoemate.observability.Log
import mitaoemate.platform.Platform

suspend fun shareLogs() {
    val path = exportLogsPath() ?: return
    if (!Platform.actions.shareFile(path, "text/plain", "Share logs")) {
        Log.error("ui.inspector", "share failed")
    }
}

internal expect suspend fun exportLogsPath(): String?
