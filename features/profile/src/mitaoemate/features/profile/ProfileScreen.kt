package mitaoemate.features.profile

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialShapes
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.toShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.CircleUser
import com.composables.icons.lucide.Lucide
import mitaoemate.observability.StateRegistry
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Avatar
import mitaoemate.ui.AvatarMenu
import mitaoemate.ui.CameraBadge
import mitaoemate.ui.EmptyView
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.RegnoPill
import mitaoemate.ui.Space
import mitaoemate.ui.UpdatedFooter
import mitaoemate.ui.avatarInitial
import mitaoemate.ui.heroCookie
import mitaoemate.ui.tappable

/**
 * Profile, the bridge record rendered as printed (`ErpProfile` via
 * [ProfileRecord]): identity and enrolment only — the redacted
 * subset carries no contact, parent, hostel or mentor surface, and
 * none is invented here. [data] comes from ProfilePage: the bridge
 * record over the page watch for a real account, the labelled demo
 * bundle only on the explicit demo account. Absent optionals stay
 * absent: a field the ERP did not print draws no row.
 */
@Composable
internal fun ProfileScreen(data: ProfileRecord, isDemo: Boolean, erpPhoto: String? = null) {
    // Presence counts only: never a name, PRN or enrolment value.
    LaunchedEffect(data, erpPhoto != null) {
        StateRegistry.report(
            "ui.profile",
            mapOf(
                "prn" to !data.prn.isNullOrBlank(),
                "programme" to !data.programme.isNullOrBlank(),
                "branch" to !data.branch.isNullOrBlank(),
                "semester" to !data.semester.isNullOrBlank(),
                "photo_pattern" to (data.photoPattern != null),
                "erp_photo" to (erpPhoto != null),
            ),
        )
    }
    Column(Modifier.fillMaxSize()) {
        if (isDemo) {
            DemoDataLabel(
                Modifier.padding(start = Space.sm, end = Space.sm, top = Space.xs, bottom = Space.xs),
            )
        }
        val enrolment = listOfNotNull(
            data.programme?.takeIf { it.isNotBlank() }?.let { "Programme" to it },
            data.branch?.takeIf { it.isNotBlank() }?.let { "Branch" to it },
            data.semester?.takeIf { it.isNotBlank() }?.let { "Semester" to it },
            data.division?.takeIf { it.isNotBlank() }?.let { "Division" to it },
            data.batch?.takeIf { it.isNotBlank() }?.let { "Batch" to it },
        )
        if (data.name.isBlank() && data.prn.isNullOrBlank() && enrolment.isEmpty()) {
            EmptyView(
                Lucide.CircleUser,
                "No profile yet",
                Modifier.testTag("profile.empty"),
                message = "Your ERP profile will appear here once it syncs.",
            )
            return@Column
        }
        LazyColumn(
            Modifier.fillMaxSize().testTag("profile.info"),
            contentPadding = PaddingValues(
                start = Space.sm,
                end = Space.sm,
                top = Space.xs,
                bottom = LocalContentPadding.current.calculateBottomPadding() + Space.xl,
            ),
        ) {
            item("hero") {
                Segmented {
                    Hero(data, erpPhoto)
                }
            }
            if (enrolment.isNotEmpty()) {
                item("enrolment") {
                    SectionTitle("Enrolment")
                    Segmented(Modifier.testTag("profile.enrolment")) {
                        enrolment.forEach { (label, value) ->
                            Segment {
                                Text(
                                    label,
                                    style = MaterialTheme.typography.labelMedium,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                                Text(value, style = MaterialTheme.typography.bodyMedium)
                            }
                        }
                    }
                }
            }
            item("updated") { UpdatedFooter() }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Hero(data: ProfileRecord, erpPhoto: String?) {
    // Keyed on the profile: a menu opened for one student must not
    // stay open over the next one's photo after an account switch.
    var menu by remember(data.prn, data.name) { mutableStateOf(false) }
    val scheme = MaterialTheme.colorScheme
    val tones = AppTheme.tones
    Box(
        Modifier.fillMaxWidth().clip(MaterialTheme.shapes.extraLarge).background(tones.accentTone.subtle)
            .heroCookie().testTag("profile.hero"),
    ) {
        Column(Modifier.padding(start = 20.dp, top = 20.dp, end = 20.dp, bottom = 22.dp)) {
            Row(verticalAlignment = Alignment.Top) {
                Box {
                    Avatar(
                        avatarInitial(data.name),
                        104.dp,
                        Modifier.tappable({ menu = true }, "Profile photo", Role.Button)
                            .testTag("profile.avatar"),
                        shape = MaterialShapes.Cookie9Sided.toShape(),
                        style = MaterialTheme.typography.displaySmallEmphasized,
                    )
                    CameraBadge(32.dp, Modifier.align(Alignment.BottomEnd).offset(x = 2.dp))
                    // The avatar itself renders the account-owned
                    // avatar file (ERP photo once applied, or a
                    // picked photo; initials until then). The ERP
                    // photo bytes ride the account-bound fetch in
                    // ProfilePhoto.kt, never the clean record (its
                    // pattern is metadata only); null on demo /
                    // absent, so no ERP item is offered there.
                    AvatarMenu(menu, { menu = false }, erpPhoto)
                }
                Spacer(Modifier.weight(1f))
                data.prn?.takeIf { it.isNotBlank() }?.let { RegnoPill(it) }
            }
            if (data.name.isNotBlank()) {
                Text(
                    data.name,
                    Modifier.padding(top = 18.dp, bottom = Space.md),
                    style = MaterialTheme.typography.headlineLargeEmphasized,
                    color = scheme.onSurface,
                )
            }
            data.displaySubtitle?.takeIf { it.isNotBlank() }?.let { subtitle ->
                Text(
                    subtitle,
                    style = MaterialTheme.typography.bodyMedium,
                    color = tones.accentTone.onSubtle,
                )
            }
        }
    }
}
