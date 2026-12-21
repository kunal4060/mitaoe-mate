package mitaoemate.features.vtop

import mitaoemate.ui.autoMirrored
import mitaoemate.ui.rememberHaptics
import mitaoemate.ui.tagsAsResourceIds
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.ArrowLeft
import com.composables.icons.lucide.EllipsisVertical
import com.composables.icons.lucide.House
import com.composables.icons.lucide.LockKeyhole
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Search
import com.composables.icons.lucide.Trash2
import mitaoemate.ui.AppSwitch
import mitaoemate.ui.IconAction
import mitaoemate.ui.Space

internal data class VtopToggle(val tag: String, val label: String, val on: Boolean, val toggle: () -> Unit)

@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun VtopToolbar(
    title: String,
    address: VtopAddress?,
    enabled: Boolean,
    onClose: () -> Unit,
    onSearch: () -> Unit,
    onHome: () -> Unit,
    saved: String?,
    onMenu: () -> Unit,
    onClearSaved: () -> Unit,
    toggles: List<VtopToggle>,
) {
    var menu by remember { mutableStateOf(false) }
    // An open menu must not outlive the Active page: its items (clear saved
    // files, the toggles) stayed tappable through a relogin/prepare even
    // though the button that opened it was disabled by then. Closing here,
    // not just hiding, so it does not reappear when the page is ready again.
    LaunchedEffect(enabled) { if (!enabled) menu = false }
    TopAppBar(
        title = {
            Column {
                Text(title, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.testTag("vtop.title"))
                // The page actually shown, not the page this screen is for: a redirect off ERP
                // (a payment gateway, say) must not keep ERP's lock and host over it.
                Row(verticalAlignment = Alignment.CenterVertically) {
                    if (address?.secure == true) {
                        Icon(Lucide.LockKeyhole, null, Modifier.size(12.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                    Text(
                        address?.host ?: "Connecting…",
                        Modifier.padding(start = if (address?.secure == true) Space.xs else 0.dp).testTag("vtop.host"),
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        },
        navigationIcon = { IconAction(onClose, "Close", Modifier.testTag("vtop.close")) { Icon(Lucide.ArrowLeft.autoMirrored(), null) } },
        actions = {
            IconAction(if (enabled) onSearch else null, "Search ERP pages", Modifier.testTag("vtop.search.open")) { Icon(Lucide.Search, null, Modifier.size(20.dp)) }
            IconAction(if (enabled) onHome else null, "ERP Home", Modifier.testTag("vtop.home")) { Icon(Lucide.House, null, Modifier.size(20.dp)) }
            Box {
                IconAction(if (enabled) ({ menu = true; onMenu() }) else null, "More", Modifier.testTag("vtop.menu")) { Icon(Lucide.EllipsisVertical, null, Modifier.size(20.dp)) }
                // A popup window: its tags need their own resource-id switch.
                DropdownMenu(menu, { menu = false }, Modifier.tagsAsResourceIds(), shape = MaterialTheme.shapes.large) {
                    DropdownMenuItem(
                        { Text("Reload ERP from scratch") },
                        { menu = false; onClearSaved() },
                        leadingIcon = { Icon(Lucide.Trash2, null, Modifier.size(20.dp)) },
                        trailingIcon = saved?.let { { Text(it, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant) } },
                        modifier = Modifier.testTag("vtop.clear_saved"),
                    )
                    HorizontalDivider(Modifier.padding(vertical = Space.xs))
                    val haptics = rememberHaptics()
                    for (t in toggles) {
                        DropdownMenuItem(
                            { Text(t.label) },
                            { haptics.toggle(!t.on); t.toggle() },
                            trailingIcon = { AppSwitch(t.on, null, Modifier.padding(start = Space.md).semantics { contentDescription = t.label }) },
                            modifier = Modifier.testTag("vtop.menu.${t.tag}"),
                        )
                    }
                }
            }
        },
        colors = TopAppBarDefaults.topAppBarColors(containerColor = MaterialTheme.colorScheme.background),
        modifier = Modifier.testTag("vtop.toolbar"),
    )
}
