package mitaoemate.data

import mitaoemate.platform.appContext

internal actual suspend fun <T> duringSignIn(block: suspend () -> T): T {
    SignInService.start(appContext)
    return try {
        block()
    } finally {
        SignInService.stop(appContext)
    }
}
