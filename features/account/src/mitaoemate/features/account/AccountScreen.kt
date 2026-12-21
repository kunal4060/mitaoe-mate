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
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Info
import com.composables.icons.lucide.Lock
import com.composables.icons.lucide.LogOut
import com.composables.icons.lucide.Lucide
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.signOut
import mitaoemate.ui.ACCOUNT
import mitaoemate.ui.AppDialog
import mitaoemate.ui.GroupItem
import mitaoemate.ui.ListGroup
import mitaoemate.ui.LocalUser
import mitaoemate.ui.Page

/**
 * Account page while ERP login is hard-disabled (docs/RED-TEAM-2.md P0-1): this screen
 * deliberately has no username/password field, no saved-password reveal and no sign-in
 * call, so a real MITAOE ERP password cannot be entered or submitted from here. It only
 * explains the demo-only state and offers sign-out. Restore credential editing only
 * together with the clean MasterSoft erp-client (manual captcha, no silent re-login).
 */
@Composable
fun AccountScreen() {
    val user = LocalUser.current.orEmpty()
    val demo = AppStore.view.account.demo
    var signingOut by remember { mutableStateOf(false) }

    Page("Account", ACCOUNT) { padding ->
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
                    if (user.isNotBlank()) {
                        Text(
                            "Signed in as $user",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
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
                ListGroup("Sign out", footer = "Signing out removes the demo account and its offline sample data from this phone.") {
                    GroupItem("Sign out on this phone", "account.sign_out", Lucide.LogOut, onClick = { signingOut = true })
                }
            }
        }
    }

    if (signingOut) {
        AppDialog(
            { signingOut = false },
            "Sign out?",
            "Sign out",
            {
                signingOut = false
                signOut(false)
            },
            icon = Lucide.LogOut,
            danger = true,
            confirmTag = "account.sign_out.confirm",
        ) {
            Text("The demo account and its offline sample data will be removed from this phone.")
        }
    }
}
