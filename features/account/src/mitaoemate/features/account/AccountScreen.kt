package mitaoemate.features.account

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Info
import com.composables.icons.lucide.Lock
import com.composables.icons.lucide.LogOut
import com.composables.icons.lucide.Lucide
import kotlinx.coroutines.launch
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.signOut
import mitaoemate.data.username
import mitaoemate.ui.ACCOUNT
import mitaoemate.ui.AppDialog
import mitaoemate.ui.GroupItem
import mitaoemate.ui.ListGroup
import mitaoemate.ui.LocalUser
import mitaoemate.ui.Page
import mitaoemate.ui.appStrings
import mitaoemate.ui.autoMirrored

/**
 * Account page while ERP login is hard-disabled (docs/RED-TEAM-2.md P0-1): this screen
 * deliberately has no username/password field, no saved-password reveal and no sign-in
 * call, so a real MITAOE ERP password cannot be entered or submitted from here. It only
 * explains the demo-only state and offers sign-out. Restore credential editing only
 * together with the clean MasterSoft erp-client (manual captcha, no silent re-login).
 */
@Composable
fun AccountScreen() {
    val strings = appStrings
    val scope = rememberCoroutineScope()
    val user = LocalUser.current.orEmpty()
    val accountUser = AppStore.view.account.username.orEmpty()
    // Demo by identity as well as standing (as the shell's gate judges it):
    // during sign-in/out the account can name the demo user before its
    // standing flips to Demo, and standing alone flashed "ERP login isn't
    // available yet / Signed in as DEMO2026" over the demo account.
    val demo = AppStore.view.account.demo ||
        accountUser.equals(DEMO_USERNAME, ignoreCase = true) ||
        user.equals(DEMO_USERNAME, ignoreCase = true)
    // The account slice and the phase user can disagree mid-transition; show
    // a name only when it is the one the demo/real copy below describes.
    val shownUser = when {
        demo -> listOf(accountUser, user).firstOrNull { it.equals(DEMO_USERNAME, ignoreCase = true) }.orEmpty()
        accountUser.isNotBlank() && accountUser.equals(user, ignoreCase = true) -> accountUser
        else -> ""
    }
    // Keyed on the account identity: a confirm opened for one account must not
    // survive onto another (demo-preview exit restoring the real account, or
    // sign-out/sign-in under this screen) and sign that one out instead.
    // `signingOut` stays unkeyed so an in-flight sign-out keeps the row locked
    // through the identity flip it causes.
    var confirmSignOut by remember(accountUser, user) { mutableStateOf(false) }
    var signingOut by remember { mutableStateOf(false) }

    Page(strings.account, ACCOUNT) { padding ->
        LazyColumn(contentPadding = padding) {
            item {
                Column(
                    Modifier.padding(horizontal = 16.dp, vertical = 12.dp).testTag("account.demo_only"),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(
                        if (demo) "Demo account" else "ERP login isn't available yet",
                        style = MaterialTheme.typography.titleMedium,
                    )
                    Text(
                        "This build is demo-only: it never asks for your MITAOE ERP username " +
                            "or password, creates no ERP session, and shows sample data only. " +
                            "Please don't enter your ERP password anywhere in this app; use " +
                            "the MITAOE ERP website for your real data.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    // One line, control/format characters stripped: a username
                    // is account-supplied text and must not be able to fake a
                    // second line of UI copy under the real one. ISO controls
                    // alone missed U+2028/U+2029 line separators and bidi
                    // format controls (U+202A–U+202E, U+2066–U+2069), which
                    // can reorder the line into saying something else.
                    val safeUser = shownUser.filter {
                        !it.isISOControl() && it.category !in setOf(
                            CharCategory.FORMAT,
                            CharCategory.LINE_SEPARATOR,
                            CharCategory.PARAGRAPH_SEPARATOR,
                        )
                    }.trim()
                    if (safeUser.isNotBlank()) {
                        Text(
                            if (demo) "Demo username: $safeUser (sample data, not your ERP account)" else "Signed in as $safeUser",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
            item {
                ListGroup("ERP login") {
                    GroupItem(
                        "Coming soon",
                        "account.login_disabled",
                        Lucide.Lock,
                        supporting = "Real ERP sign-in is disabled in this build",
                    )
                    GroupItem(
                        "Demo data only",
                        "account.demo_data",
                        Lucide.Info,
                        supporting = "Nothing here is your real timetable, attendance or marks",
                    )
                }
            }
            item {
                ListGroup(strings.signOut, footer = if (demo) "Signing out removes the demo account and its offline sample data from this phone." else "Signing out removes your saved login and offline data from this phone.") {
                    GroupItem(
                        if (signingOut) "Signing out…" else "Sign out on this phone",
                        "account.sign_out",
                        Lucide.LogOut.autoMirrored(),
                        enabled = !signingOut,
                        onClick = if (signingOut) null else ({ confirmSignOut = true }),
                    )
                }
            }
        }
    }

    if (confirmSignOut) {
        AppDialog(
            // While sign-out runs (server steps can take a while) the dialog
            // stays, locked: closing it instantly left this screen looking
            // untouched, inviting repeat taps with no sign anything happened.
            { if (!signingOut) confirmSignOut = false },
            "Sign out?",
            if (signingOut) "Signing out…" else strings.signOut,
            {
                if (!signingOut) {
                    signingOut = true
                    scope.launch {
                        try {
                            signOut(false).join()
                        } finally {
                            // Still here (sign-out ended in demo-preview exit,
                            // or this screen outlived it): unlock for a retry.
                            // On success the shell has already moved on.
                            signingOut = false
                            confirmSignOut = false
                        }
                    }
                }
            },
            icon = Lucide.LogOut.autoMirrored(),
            danger = true,
            confirmEnabled = !signingOut,
            dismissEnabled = !signingOut,
            confirmTag = "account.sign_out.confirm",
            dismiss = strings.cancel,
            onDismissButton = { if (!signingOut) confirmSignOut = false },
        ) {
            Text(if (demo) "The demo account and its offline sample data will be removed from this phone." else "Your saved login and offline data will be removed from this phone.")
        }
    }
}

// The demo account's username (vmate-core/src/demo.rs), as LoginScreen and
// the shell's demo gate name it.
private const val DEMO_USERNAME = "DEMO2026"
