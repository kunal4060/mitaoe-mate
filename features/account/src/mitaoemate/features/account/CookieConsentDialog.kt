package mitaoemate.features.account

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.platform.*
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.*
import androidx.compose.ui.text.font.FontWeight
import com.composables.icons.lucide.Cookie
import com.composables.icons.lucide.Lucide
import kotlinx.coroutines.launch
import mitaoemate.core.ConsentAnswer
import mitaoemate.core.ConsentAsk
import mitaoemate.core.CookieAnswer
import mitaoemate.core.CookieKind
import mitaoemate.core.CookiePayload
import mitaoemate.data.AppStore
import mitaoemate.data.Consent
import mitaoemate.data.coreFlow
import mitaoemate.data.orNull
import mitaoemate.ui.AppDialog
import mitaoemate.ui.AppSwitch
import mitaoemate.ui.DialogRows
import mitaoemate.ui.GroupItem
import mitaoemate.ui.ItemSwitch
import mitaoemate.ui.Space
import mitaoemate.ui.rememberHaptics

@Composable
fun CookieConsentDialog() {
    val request = AppStore.view.consent as? ConsentAsk.Cookie ?: return
    var remember by remember(request) { mutableStateOf(true) }
    val answer = { send: Boolean ->
        val mapped = ConsentAnswer.Cookie(if (send) CookieAnswer.Allow(remember) else CookieAnswer.Deny)
        Consent.answer(request.flow, request.id, mapped)
    }
    val password = when (request.payload) {
        CookiePayload.COOKIE -> ""
        CookiePayload.COOKIE_AND_PASSWORD -> ", and your password"
    }
    AppDialog(
        { answer(false) },
        "Share your ERP sign-in?",
        "Send",
        { answer(true) },
        icon = Lucide.Cookie,
        confirmTag = "consent.send",
        dismissTag = "consent.cancel",
    ) {
        // No taps through an overlay another app draws over the dialog (tapjacking).
        GuardTapjacking()
        Text(
            buildAnnotatedString {
                withStyle(SpanStyle(fontWeight = FontWeight.SemiBold)) { append(request.action) }
                append(" needs your active ERP sign-in$password to continue.")
            },
        )
        DialogRows(
            listOf(
                "Sent to" to "MITAOE Mate (${request.server}), only to connect to ERP for you",
                "Used for" to request.kind.line,
            ),
            Modifier.padding(top = Space.md),
        )
        Row(
            Modifier.fillMaxWidth().padding(top = Space.md)
                .toggleable(remember, role = Role.Switch) { remember = it }
                .testTag("consent.remember"),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text("Don't ask again for ${request.kind.label}", Modifier.weight(1f))
            AppSwitch(remember, null)
        }
    }
}

@Composable
fun CookieAskSetting(kind: CookieKind, title: String, tag: String) {
    val scope = rememberCoroutineScope()
    val haptics = rememberHaptics()
    var version by remember { mutableIntStateOf(0) }
    val askingCookie = AppStore.view.consent is ConsentAsk.Cookie
    // Read again after each dialog (a tick may have added the kind) and after a change here.
    val remembered by produceState<Boolean?>(null, version, askingCookie) {
        value = orNull { coreFlow("consent.read") { c, f -> c.cookieConsentRemembered(f) } }?.contains(kind)
    }
    val asks = remembered?.not() ?: return
    val set = { ask: Boolean ->
        haptics.toggle(ask)
        scope.launch {
            orNull {
                coreFlow(if (ask) "consent.ask" else "consent.skip") { c, f ->
                    c.setCookieConsent(f, kind, !ask)
                }
            }
            version++
        }
        Unit
    }
    GroupItem(
        title,
        tag,
        Lucide.Cookie,
        if (asks) "Confirm every time before sharing" else "Shared automatically for ${kind.label}",
        onClick = { set(!asks) },
        trailing = { ItemSwitch(asks, { set(it) }) },
        on = asks,
    )
}

private val CookieKind.label get() = when (this) {
    CookieKind.ACCOUNT -> "your MITAOE Mate account"
    CookieKind.HANDOVER -> "connected apps"
}

private val CookieKind.line get() = when (this) {
    CookieKind.ACCOUNT -> "Saves your ERP password encrypted so connected apps can sign in when your phone is offline."
    CookieKind.HANDOVER -> "Lets your browser extension or AI app sign in to ERP as you."
}
