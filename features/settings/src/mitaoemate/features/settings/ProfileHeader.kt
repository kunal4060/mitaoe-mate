package mitaoemate.features.settings

import androidx.compose.foundation.background
import mitaoemate.data.AppStore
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
import mitaoemate.data.username
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Avatar
import mitaoemate.ui.AvatarMenu
import mitaoemate.ui.avatarInitial
import mitaoemate.ui.CameraBadge
import mitaoemate.ui.heroCookie
import mitaoemate.ui.LocalUser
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
    // A blank-but-non-null name/user (a partial profile) must fall through to
    // the next fallback, not render an empty title and a bullet avatar. The
    // signed-in account is the last fallback: the caller can pass a stale
    // null user mid-sign-in while the account already names the student, and
    // the header then claimed "Not signed in" over a live session.
    val accountUser = cleanProfileText(AppStore.view.account.username)
    val displayName = cleanProfileText(name)
    val displayUser = cleanProfileText(user) ?: accountUser
    // Demo by identity as well as standing (as ChooseSemester/AccountScreen
    // judge it): during sign-in the account can name DEMO2026 before its
    // standing flips to Demo, and standing alone labelled the sample
    // account "Signed in". A real identity alongside a stale demo one is
    // not demo.
    // Shared judgement (AccountIdentity.kt): a real identity wins over a
    // stale Demo standing too — standing alone here labelled a real
    // account "Demo account" while AccountScreen called it signed in.
    // LocalUser.current judges too, as on every other Settings surface
    // (account row, sign-out, host rows, sync/semester hints): omitting
    // the live shell identity left this chip saying "Demo account" over
    // a real signed-in student while the rest of Settings judged live.
    // It judges only — displayUser/accountUser (and the PRN paired with
    // them below) stay the saved/displayed identity, never swapped for
    // the shell's mid-transition name. The shared judgement guards the
    // multi-identity set: blank/padded identities judge nothing and any
    // real identity wins over a stale demo one.
    val demo = isDemoAccount(displayUser, accountUser, LocalUser.current)
    val rejected = !demo && AppStore.view.account.rejected
    val number = cleanProfileText(registrationNumber)
        ?.takeIf { !it.equals(displayUser, ignoreCase = true) }
    // A blank season/name/id shortens to "", which rendered a dangling
    // " · " (or an empty line) under the name.
    val semesterLabel = semester?.let(::shortSemesterName)?.let(::cleanProfileText)
    // Demo keeps its chip offline too: the offline icon replaced the
    // "Demo account" label, so sample data lost its only visual marker.
    val showOffline = !demo && displayUser != null && !rejected && offline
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
                contentDescription = listOfNotNull(displayName, displayUser, number, semesterLabel, state).joinToString(", ")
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
                listOfNotNull(number, semesterLabel).takeIf { it.isNotEmpty() }?.let {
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

/**
 * ERP-supplied identity text for display and semantics: whitespace/control
 * runs collapse to one space (a newline in a name otherwise fakes a second
 * header line) and bidi/format marks drop (they reorder the name around
 * the state chip's text). ZWJ/ZWNJ survive for Indic names.
 */
private fun cleanProfileText(raw: String?): String? {
    if (raw == null) return null
    val cleaned = buildString {
        var pendingSpace = false
        for (ch in raw) {
            when {
                ch.isWhitespace() || ch.category == CharCategory.CONTROL ||
                    ch == '\u2028' || ch == '\u2029' -> if (isNotEmpty()) pendingSpace = true
                ch.category == CharCategory.FORMAT && ch != '\u200C' && ch != '\u200D' -> Unit
                else -> {
                    if (pendingSpace) {
                        append(' ')
                        pendingSpace = false
                    }
                    append(ch)
                }
            }
        }
    }
    return cleaned.takeIf { it.isNotEmpty() }
}
