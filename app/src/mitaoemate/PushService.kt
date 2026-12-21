package mitaoemate

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import com.google.firebase.FirebaseApp
import com.google.firebase.messaging.FirebaseMessaging
import com.google.firebase.messaging.FirebaseMessagingService
import com.google.firebase.messaging.RemoteMessage
import java.util.concurrent.atomic.AtomicBoolean
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import mitaoemate.data.AppCore
import mitaoemate.data.AppScope
import mitaoemate.data.offMain
import mitaoemate.data.orNull
import mitaoemate.observability.Log
import mitaoemate.observability.flow
import mitaoemate.ui.SETTINGS
import mitaoemate.ui.canNotify

/**
 * FCM: a new token goes to the server with this phone's device; a `credentials_rejected`
 * flags the account and notifies ([Push.rejected]); other messages are only logged.
 * Session handover was removed from this phone-only build and is never answered.
 * Tokens and message contents are never logged. Log src `push`.
 */
class PushService : FirebaseMessagingService() {
    override fun onCreate() {
        Push.ensureFirebase(applicationContext)
        super.onCreate()
    }

    // Deprecated in firebase-messaging 26 for register()/onRegistered, but that doesn't hand
    // back the token on later starts; these still work.
    @Deprecated("FCM 26")
    @Suppress("DEPRECATION")
    override fun onNewToken(token: String) = Push.send(token)

    override fun onMessageReceived(message: RemoteMessage) {
        val kind = message.data["kind"] ?: "-"
        if (kind == "credentials_rejected") {
            // FCM keeps the process for this call only, and Push.rejected waits for the core.
            AppCore.start(applicationContext)
            runBlocking { flow("push.credentials_rejected") { f -> Push.rejected(applicationContext, f) } }
            return
        }
        // Session-handover pushes are not handled: that feature was removed from this
        // phone-only build, so such requests are only logged, never answered.
        AppScope.launch { flow("push.message") { f -> Log.info("push", "message", f, mapOf("kind" to kind)) } }
    }
}

object Push {
    private const val REJECTED = "account"
    private val firebaseReady = AtomicBoolean(false)
    private val tokenStarted = AtomicBoolean(false)

    internal fun ensureFirebase(context: Context): Boolean {
        if (firebaseReady.get()) return true
        return runCatching {
            val app = context.applicationContext
            val ready = FirebaseApp.getApps(app).isNotEmpty() || FirebaseApp.initializeApp(app) != null
            if (ready) firebaseReady.set(true)
            ready
        }.getOrElse {
            Log.warn("push", "no firebase: ${it::class.simpleName}")
            false
        }
    }

    /** Sends the current token once a server identity exists (FCM may not call [PushService.onNewToken] again). */
    @Suppress("DEPRECATION")
    fun start(context: Context) {
        if (!tokenStarted.compareAndSet(false, true)) return
        if (!ensureFirebase(context)) {
            tokenStarted.set(false)
            return
        }
        runCatching { FirebaseMessaging.getInstance().token.addOnSuccessListener { send(it) } }
            .onFailure {
                tokenStarted.set(false)
                Log.warn("push", "no firebase: ${it::class.simpleName}")
            }
    }

    internal suspend fun rejected(context: Context, flow: String) {
        // Kept with the account by Rust, so Settings still flags it after a restart.
        orNull { withContext(Dispatchers.IO) { AppCore.await().passwordRejectedOnServer(flow) } }
        Log.info("push", "credentials rejected", flow, mapOf("notified" to "${canNotify(context)}"))
        if (canNotify(context)) offMain("push", "rejected notification", flow) { notifyRejected(context) }
    }

    private fun notifyRejected(context: Context) {
        context.getSystemService(NotificationManager::class.java)
            .createNotificationChannel(NotificationChannel(REJECTED, "Account", NotificationManager.IMPORTANCE_DEFAULT).apply { description = "When ERP rejects your saved password" })
        val open = PendingIntent.getActivity(
            context, REJECTED.hashCode(),
            Intent(context, MainActivity::class.java).putExtra(MainActivity.OPEN, SETTINGS)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val n = NotificationCompat.Builder(context, REJECTED)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle("ERP rejected your saved password")
            .setContentText("Tap to update it in Settings → Account")
            .setContentIntent(open)
            .setAutoCancel(true)
            .build()
        NotificationManagerCompat.from(context).notify(REJECTED.hashCode(), n)
    }

    internal fun send(token: String) {
        AppScope.launch {
            flow("push.token") { f ->
                val result = attempt { withContext(Dispatchers.IO) { AppCore.await().setPushToken(f, token) } }
                Log.info("push", "token", f, mapOf("sent" to "${result.isSuccess}"))
            }
        }
    }
}
