package mitaoemate.features.profile

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.BedDouble
import com.composables.icons.lucide.House
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.MapPin
import mitaoemate.core.Parent
import mitaoemate.core.Profile
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Avatar
import mitaoemate.ui.AvatarMenu
import mitaoemate.ui.CameraBadge
import mitaoemate.ui.heroCookie
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.RegnoPill
import mitaoemate.ui.Space
import mitaoemate.ui.UpdatedFooter
import mitaoemate.ui.tappable

@Composable
internal fun ProfileTab(profile: Profile) {
    LazyColumn(
        Modifier.fillMaxSize().testTag("profile.info"),
        contentPadding = PaddingValues(start = Space.sm, end = Space.sm, top = Space.xs, bottom = LocalContentPadding.current.calculateBottomPadding() + Space.xl),
    ) {
        item("hero") {
            Segmented {
                Hero(profile)
                profile.hostel?.takeIf { it.title.isNotBlank() || !it.line.isNullOrBlank() }?.let { hostel ->
                    Segment(Modifier.testTag("profile.hostel")) {
                        Headline(AppTheme.tones.lab, hostel.title.ifBlank { "Hostel" }, listOfNotNull(hostel.line?.takeIf { it.isNotBlank() }), icon = Lucide.BedDouble)
                    }
                }
            }
        }
        // Blank values render as empty tappable rows; drop them (and the
        // section with them) rather than showing hollow cards.
        val contacts = profile.contacts.filter { it.value.isNotBlank() }
        if (contacts.isNotEmpty()) {
            item("contacts") {
                SectionTitle("Contact")
                Segmented(Modifier.testTag("profile.contacts")) { contacts.forEach { ContactRow(it) } }
            }
        }
        val addresses = profile.addresses.filter { it.text.isNotBlank() }
        if (addresses.isNotEmpty()) {
            item("addresses") {
                SectionTitle("Addresses")
                Segmented(Modifier.testTag("profile.addresses")) {
                    addresses.forEachIndexed { i, address ->
                        InfoRow(if (i == 0) Lucide.MapPin else Lucide.House, AppTheme.tones.accentTone, address.text, copyLabel = "Copy address") {
                            Text(address.title.ifBlank { "Address" }, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                            Text(address.text, style = MaterialTheme.typography.bodyMedium)
                        }
                    }
                }
            }
        }
        // A parent/section whose every value is blank is a hollow card.
        val parents = profile.parents.filter { parent ->
            // Relation alone does not count: it defaults to "Parent" even
            // for an empty group, so it kept hollow cards alive. Occupation
            // does count — it is drawn in the headline.
            !parent.name.isNullOrBlank() || !parent.occupation.isNullOrBlank() ||
                parent.contacts.any { it.value.isNotBlank() } ||
                parent.more.any { it.value.isNotBlank() || it.raw.isNotBlank() }
        }
        if (parents.isNotEmpty()) {
            item("parents") {
                SectionTitle("Parents")
                Column(verticalArrangement = Arrangement.spacedBy(Space.md)) {
                    parents.forEachIndexed { i, parent -> ParentCard(parent, i) }
                }
            }
        }
        val details = profile.details.filter { section ->
            section.groups.any { group ->
                group.fields.any { it.value.isNotBlank() || it.raw.isNotBlank() }
            }
        }
        if (details.isNotEmpty()) {
            item("details") {
                SectionTitle("More details")
                Segmented {
                    details.forEachIndexed { i, section ->
                        Expandable(section.title.ifBlank { "Details" }, "profile.details.$i", section.groups.sumOf { g -> g.fields.count { fld -> fld.value.isNotBlank() || fld.raw.isNotBlank() } }) { Fields(section.groups) }
                    }
                }
            }
        }
        item("updated") { UpdatedFooter() }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Hero(profile: Profile) {
    // Keyed on the profile: a menu opened for one student must not stay
    // open over the next one's photo after an account switch.
    var menu by remember(profile.registrationNumber, profile.name) { mutableStateOf(false) }
    val scheme = MaterialTheme.colorScheme
    val tones = AppTheme.tones
    Box(Modifier.fillMaxWidth().clip(SegmentShape).background(tones.accentTone.subtle).heroCookie().testTag("profile.hero")) {
        Column(Modifier.padding(start = 20.dp, top = 20.dp, end = 20.dp, bottom = 22.dp)) {
            Row(verticalAlignment = Alignment.Top) {
                Box {
                    Avatar(
                        profile.initials,
                        104.dp,
                        Modifier.tappable({ menu = true }, "Profile photo", Role.Button).testTag("profile.avatar"),
                        shape = MaterialShapes.Cookie9Sided.toShape(),
                        style = MaterialTheme.typography.displaySmallEmphasized,
                    )
                    CameraBadge(32.dp, Modifier.align(Alignment.BottomEnd).offset(x = 2.dp))
                    AvatarMenu(menu, { menu = false }, profile.photo)
                }
                Spacer(Modifier.weight(1f))
                if (profile.registrationNumber.isNotBlank()) RegnoPill(profile.registrationNumber)
            }
            if (profile.name.isNotBlank()) {
                Text(profile.name, Modifier.padding(top = 18.dp, bottom = Space.md), style = MaterialTheme.typography.headlineLargeEmphasized, color = scheme.onSurface)
            }
            if (profile.program.isNotBlank()) Text(profile.program, style = MaterialTheme.typography.bodyMedium, color = scheme.onSurface)
            if (profile.school.isNotBlank()) Text(profile.school, Modifier.padding(top = 2.dp), style = MaterialTheme.typography.bodySmall, color = tones.accentTone.onSubtle)
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun ParentCard(parent: Parent, index: Int) {
    val title = parent.name?.takeIf { it.isNotBlank() } ?: parent.relation.takeIf { it.isNotBlank() } ?: "Parent"
    Segmented(Modifier.testTag("profile.parent.$index")) {
        Segment {
            Headline(
                AppTheme.tones.warning,
                title,
                listOfNotNull(
                    // Relation is the title when the name is missing; repeating
                    // it as the line under itself read "Father / Father".
                    listOfNotNull(parent.relation.takeIf { it.isNotBlank() && it != title }, parent.occupation?.takeIf { it.isNotBlank() })
                        .joinToString(" · ").takeIf { it.isNotBlank() },
                ),
                initials = parent.initials,
                size = 48.dp,
                shape = MaterialShapes.Clover4Leaf.toShape(),
            )
        }
        parent.contacts.filter { it.value.isNotBlank() }.forEach { ContactRow(it) }
        val more = parent.more.filter { it.value.isNotBlank() || it.raw.isNotBlank() }
        if (more.isNotEmpty()) {
            Expandable("More", "profile.parent.$index.more", header = false) { more.forEach { FieldRow(it) } }
        }
    }
}
