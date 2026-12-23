package mitaoemate.features.account

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.CircleUser
import com.composables.icons.lucide.Info
import com.composables.icons.lucide.LogOut
import com.composables.icons.lucide.Lucide
import kotlinx.coroutines.launch
import mitaoemate.core.Core
import mitaoemate.core.SavedAccount
import mitaoemate.data.AppStore
import mitaoemate.data.coreFlow
import mitaoemate.data.demo
import mitaoemate.data.orNull
import mitaoemate.data.rejected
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
 * Account page: who is signed in (real ERP identity or the labelled demo),
 * which account is saved on this phone, and sign-out. Real ERP sign-in is
 * enabled, but only on the login screen (username/password, then the manual
 * captcha the student types himself) — this screen deliberately has no
 * credential field and no saved-password reveal, so switching accounts is
 * sign out here, then sign in with the other username there. No silent
 * re-login, no credential replay, no payment.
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
    // available yet / Signed in as DEMO2026" over the demo account. Any
    // real identity wins over both, as in the shell: a stale Demo standing
    // (or the other slice still naming DEMO2026) must not label a real
    // account "Demo account" or describe its sign-out as removing sample
    // data. Identities are trimmed before judging (a padded " DEMO2026 "
    // is still the demo, not a real identity that wins over Demo
    // standing); blank identities are transition noise and judge nothing.
    val trimmedAccountUser = accountUser.trim()
    val trimmedUser = user.trim()
    val identities = listOf(trimmedAccountUser, trimmedUser).filter { it.isNotEmpty() }
    val demo = identities.none { !it.equals(DEMO_USERNAME, ignoreCase = true) } &&
        (AppStore.view.account.demo ||
            identities.any { it.equals(DEMO_USERNAME, ignoreCase = true) })
    // The account slice and the phase user can disagree mid-transition; show
    // a name only when it is the one the demo/real copy below describes.
    val shownUser = when {
        demo -> identities.firstOrNull { it.equals(DEMO_USERNAME, ignoreCase = true) }.orEmpty()
        trimmedAccountUser.isNotEmpty() &&
            trimmedAccountUser.equals(trimmedUser, ignoreCase = true) -> trimmedAccountUser
        else -> ""
    }
    val rejected = !demo && AppStore.view.account.rejected
    // The account saved on this phone (username + PRN only, never a
    // password): shown so the student can see whose login/offline data a
    // sign-out removes, including when it differs from the phase user
    // mid-transition. Keyed on both identities so a switch never leaves
    // the previous account's saved identity on screen; a failed read
    // shows nothing rather than a stale name.
    var saved by remember(accountUser, user) { mutableStateOf<SavedAccount?>(null) }
    LaunchedEffect(accountUser, user) {
        saved = orNull { Result.success(coreFlow("account.saved", Core::savedAccount)) }?.getOrNull()
    }
    // The confirm is a snapshot of the account it was opened for (both
    // identities and the demo/real copy): a confirm opened for one account
    // must not survive onto another (demo-preview exit restoring the real
    // account, or sign-out/sign-in under this screen) and sign that one out
    // instead, so it only shows while the snapshot still matches — except
    // while its own sign-out is in flight, when the identity flip that
    // sign-out causes must keep the locked dialog (and its snapshot copy,
    // not the restored account's) up instead of closing it mid-flight.
    // Keying a Boolean on the identities closed it at exactly that flip.
    var confirmFor by remember { mutableStateOf<Triple<String, String, Boolean>?>(null) }
    var signingOut by remember { mutableStateOf(false) }
    LaunchedEffect(accountUser, user, demo) {
        if (!signingOut && confirmFor != Triple(accountUser, user, demo)) confirmFor = null
    }

    Page(strings.account, ACCOUNT) { padding ->
        LazyColumn(contentPadding = padding) {
            item {
                Column(
                    Modifier.padding(horizontal = 16.dp, vertical = 12.dp).testTag("account.identity"),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(
                        when {
                            demo -> "Demo account"
                            rejected -> "ERP rejected the saved password"
                            else -> "Your ERP account"
                        },
                        style = MaterialTheme.typography.titleMedium,
                    )
                    Text(
                        when {
                            demo -> "You're exploring with the demo account: everything here is " +
                                "offline sample data, not your real timetable, attendance or " +
                                "marks. Sign out below, then sign in with your MITAOE ERP " +
                                "username and the captcha on the login screen to see your " +
                                "real data."
                            rejected -> "The ERP rejected the password saved on this phone, so " +
                                "your data can't refresh. Sign out below, then sign in again " +
                                "on the login screen with your current ERP password and the " +
                                "captcha."
                            else -> "You're signed in with your MITAOE ERP account. Sign-in " +
                                "happens only on the login screen, with the captcha you type " +
                                "yourself; this page never asks for your password."
                        },
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    // One line, control/format characters stripped: a username
                    // is account-supplied text and must not be able to fake a
                    // second line of UI copy under the real one. ISO controls
                    // alone missed U+2028/U+2029 line separators and bidi
                    // format controls (U+202A–U+202E, U+2066–U+2069), which
                    // can reorder the line into saying something else.
                    val safeUser = safeUsername(shownUser)
                    if (safeUser.isNotBlank()) {
                        Text(
                            if (demo) "Demo username: $safeUser (sample data, not your ERP account)" else "Signed in as $safeUser",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    val safeSaved = safeUsername(saved?.username.orEmpty())
                    val safePrn = safeUsername(saved?.registrationNumber.orEmpty())
                    if (safeSaved.isNotBlank()) {
                        val savedDemo = safeSaved.equals(DEMO_USERNAME, ignoreCase = true)
                        Text(
                            buildString {
                                append(if (savedDemo) "Saved on this phone: demo account $safeSaved (sample data)" else "Saved on this phone: $safeSaved")
                                if (safePrn.isNotBlank() && !safePrn.equals(safeSaved, ignoreCase = true)) {
                                    append(" · PRN $safePrn")
                                }
                            },
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.testTag("account.saved"),
                        )
                    }
                }
            }
            item {
                ListGroup("ERP login") {
                    GroupItem(
                        if (demo) "Use your real ERP account" else "Switch account",
                        "account.switch",
                        Lucide.CircleUser,
                        supporting = if (demo) {
                            "Sign out of the demo below, then sign in with your ERP username and captcha"
                        } else {
                            "Sign out below, then sign in with the other ERP username and captcha"
                        },
                    )
                    if (demo) {
                        GroupItem(
                            "Demo data only",
                            "account.demo_data",
                            Lucide.Info,
                            supporting = "Nothing here is your real timetable, attendance or marks",
                        )
                    }
                }
            }
            item {
                ListGroup(strings.signOut, footer = if (demo) "Signing out removes the demo account and its offline sample data from this phone." else "Signing out removes your saved login and offline data from this phone.") {
                    GroupItem(
                        if (signingOut) "Signing out…" else "Sign out on this phone",
                        "account.sign_out",
                        Lucide.LogOut.autoMirrored(),
                        enabled = !signingOut,
                        onClick = if (signingOut) null else ({ confirmFor = Triple(accountUser, user, demo) }),
                    )
                }
            }
        }
    }

    val confirmSnapshot = confirmFor
    if (confirmSnapshot != null && (signingOut || confirmSnapshot == Triple(accountUser, user, demo))) {
        AppDialog(
            // While sign-out runs (server steps can take a while) the dialog
            // stays, locked: closing it instantly left this screen looking
            // untouched, inviting repeat taps with no sign anything happened.
            { if (!signingOut) confirmFor = null },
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
                            confirmFor = null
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
            onDismissButton = { if (!signingOut) confirmFor = null },
        ) {
            // Snapshot copy, not the live `demo`: mid-sign-out the restored
            // account flips the live value, and the dialog must keep
            // describing the account actually being signed out.
            Text(if (confirmSnapshot?.third == true) "The demo account and its offline sample data will be removed from this phone." else "Your saved login and offline data will be removed from this phone.")
        }
    }
}

/**
 * One line, control/format characters neutralised: separators become a
 * space (deleting them joined "demo\nadmin" into "demoadmin"), format
 * characters are dropped, and supplementary-plane format/tag characters
 * (U+E0001, U+E0020–U+E007F, U+1BCA0–U+1BCA3, U+1D173–U+1D17A, variation
 * selectors U+E0100–U+E01EF) — invisible, and invisible to a per-Char
 * category check, which sees only their surrogates — are dropped as pairs,
 * as are unpaired surrogates.
 */
private fun safeUsername(value: String): String {
    val out = StringBuilder(value.length)
    var i = 0
    while (i < value.length) {
        val ch = value[i]
        if (ch.isHighSurrogate() && i + 1 < value.length && value[i + 1].isLowSurrogate()) {
            val codePoint = 0x10000 + ((ch.code - 0xD800) shl 10) + (value[i + 1].code - 0xDC00)
            if (codePoint !in 0xE0001..0xE007F && codePoint !in 0x1BCA0..0x1BCA3 &&
                codePoint !in 0x1D173..0x1D17A && codePoint !in 0xE0100..0xE01EF
            ) {
                out.append(ch).append(value[i + 1])
            }
            i += 2
            continue
        }
        when {
            ch.isHighSurrogate() || ch.isLowSurrogate() -> Unit
            ch.isISOControl() || ch.category in setOf(
                CharCategory.LINE_SEPARATOR,
                CharCategory.PARAGRAPH_SEPARATOR,
            ) -> out.append(' ')
            ch.category == CharCategory.FORMAT -> Unit
            else -> out.append(ch)
        }
        i++
    }
    return out.toString().trim().replace(Regex("\\s+"), " ")
}

// The demo account's username (mmate-core/src/demo.rs), as LoginScreen and
// the shell's demo gate name it.
private const val DEMO_USERNAME = "DEMO2026"
