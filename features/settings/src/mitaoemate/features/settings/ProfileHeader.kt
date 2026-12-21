package mitaoemate.features.settings

import androidx.compose.foundation.background
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.rejected
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.CloudOff
import com.composables.icons.lucide.Lucide
import mitaoemate.data.Activity
import mitaoemate.data.SemesterChoice
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Avatar
import mitaoemate.ui.AvatarMenu
import mitaoemate.ui.avatarInitial
import mitaoemate.ui.CameraBadge
import mitaoemate.ui.heroCookie
import mitaoemate.ui.StatusChip
import mitaoemate.ui.shortSemesterName
import mitaoemate.ui.tappable

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun ProfileHeader(user: String?, name: String?, erpPhoto: String?, registrationNumber: String?, modifier: Modifier = Modifier) {
    // Keyed on the identity, as in the profile hero: an open menu must not
    // survive onto another account's photo.
    var menu by remember(user, name) { mutableStateOf(false) }
    val scheme = MaterialTheme.colorScheme
    val tones = AppTheme.tones
    val semester = SemesterChoice.semesters?.let { list -> list.items.firstOrNull { it.id == list.selected } }
    val offline = Activity.offline
    val demo = AppStore.view.account.demo
    val rejected = !demo && AppStore.view.account.rejected
    // A blank-but-non-null name/user (a partial profile) must fall through to
    // the next fallback, not render an empty title and a bullet avatar.
    val displayName = name?.trim()?.takeIf { it.isNotEmpty() }
    val displayUser = user?.trim()?.takeIf { it.isNotEmpty() }
    val number = registrationNumber?.takeIf { it.isNotBlank() && !it.equals(displayUser, ignoreCase = true) }
    val showOffline = displayUser != null && !rejected && offline
    val (state, tone) = when {
        demo -> "Demo account" to tones.warning
        displayUser == null -> "Not signed in" to tones.warning
        rejected -> "Needs attention" to tones.warning
        showOffline -> "Offline" to tones.warning
        else -> "Signed in" to tones.success
    }
    Box(
        modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp)
            .clip(MaterialTheme.shapes.extraLarge).background(tones.accentTone.subtle).heroCookie()
            .testTag("settings.user")
            .semantics(mergeDescendants = true) {
                contentDescription = listOfNotNull(displayName, displayUser, number, semester?.let(::shortSemesterName), state).joinToString(", ")
            },
    ) {
        Row(Modifier.fillMaxWidth().padding(18.dp), horizontalArrangement = Arrangement.spacedBy(16.dp), verticalAlignment = Alignment.CenterVertically) {
            Box {
                Avatar(
                    avatarInitial(displayName ?: displayUser),
                    78.dp,
                    Modifier.tappable({ menu = true }, "Profile photo", Role.Button).testTag("settings.avatar"),
                    shape = MaterialShapes.Cookie9Sided.toShape(),
                    style = MaterialTheme.typography.headlineMediumEmphasized,
                )
                CameraBadge(28.dp, Modifier.align(Alignment.BottomEnd).offset(4.dp, 2.dp))
                AvatarMenu(menu, { menu = false }, erpPhoto)
            }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(displayName ?: displayUser ?: "…", style = MaterialTheme.typography.titleLargeEmphasized, color = scheme.onSurface, maxLines = 2, overflow = TextOverflow.Ellipsis)
                if (displayName != null && displayUser != null) {
                    Text(displayUser, style = MaterialTheme.typography.labelLarge, color = tones.accentTone.onSubtle, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                listOfNotNull(number, semester?.let(::shortSemesterName)).takeIf { it.isNotEmpty() }?.let {
                    Text(it.joinToString(" · "), style = MaterialTheme.typography.bodyMedium, color = tones.accentTone.onSubtle, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                if (showOffline) {
                    Box(Modifier.padding(top = 6.dp).background(tone.subtle, MaterialTheme.shapes.small).padding(horizontal = 8.dp, vertical = 3.dp).testTag("settings.offline")) {
                        Icon(Lucide.CloudOff, null, Modifier.size(16.dp), tint = tone.base)
                    }
                } else {
                    StatusChip(state, tone, Modifier.padding(top = 6.dp))
                }
            }
        }
    }
}
