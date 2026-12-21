package mitaoemate.ui

import androidx.compose.runtime.staticCompositionLocalOf
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import mitaoemate.core.AutofillState
import mitaoemate.core.GmailGrant
import mitaoemate.core.OtpSource
import mitaoemate.data.AppCore
import mitaoemate.data.AppStore
import mitaoemate.data.Gmail
import mitaoemate.observability.Log
import mitaoemate.observability.flow

/** Opens the OTP auto-fill setup sheet from anywhere in the shell (e.g. PageScaffold or OtpSheet). */
val LocalOpenOtpAutofill = staticCompositionLocalOf<(() -> Unit)?> { null }

/**
 * One OTP auto-fill at a time: the student picks mail forwarding or Gmail ([Settings.current.otpSource])
 * in the OTP auto-fill sheet, and only that one fills in the code. Rust's rules
 * ([AutofillState]) and solver (`rust/vmate-core/src/otp_autofill.rs`) decide; this mirrors their
 * input for the settings screens and tells the server the method for its saved password.
 */
object OtpAutofill {
    val state: AutofillState get() = AppStore.view.autofill

    fun serverGrant(): GmailGrant? = Gmail.account?.takeIf { state.inUse() == OtpSource.GMAIL }
        ?.let { GmailGrant(it.refreshToken, it.client.id, it.client.secret, it.deleteAfterReading) }

    /** What the server would need to hear about: the auto-fill in use and Gmail's grant. Holds the token; never log it. */
    fun serverKey(): Any? = when (state.inUse()) {
        null -> null
        OtpSource.FORWARDING -> OtpSource.FORWARDING
        OtpSource.GMAIL -> Gmail.account?.let { it.refreshToken to it.deleteAfterReading }
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    /**
     * Tells the server the active auto-fill method (Gmail with its grant, or forwarding), so its saved
     * password signs in the same way. Only when the server keeps a password and the pick is set up.
     */
    fun tellServer() {
        if (state.inUse() == null) return
        val grant = serverGrant()
        scope.launch {
            try {
                flow("otp_autofill.server") { f ->
                    val sent = AppCore.await().resendServerPassword(f, grant)
                    Log.info("ui.otp_autofill", if (sent) "server told the otp method" else "server keeps no password", f)
                }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Throwable) {
                // Logged by flow(); the server keeps the old method until the next change.
            }
        }
    }
}
