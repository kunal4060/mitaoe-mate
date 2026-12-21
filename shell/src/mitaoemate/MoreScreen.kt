package mitaoemate

import mitaoemate.core.SettingChange
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.Settings
import mitaoemate.observability.Log
import mitaoemate.platform.nowMs
import mitaoemate.ui.CONNECTED_APPS
import mitaoemate.ui.Chevron
import mitaoemate.ui.GroupItem
import mitaoemate.ui.INBOX
import mitaoemate.ui.INSPECTOR
import mitaoemate.ui.ListGroup
import mitaoemate.ui.LocalNav
import mitaoemate.ui.MORE
import mitaoemate.ui.Page
import mitaoemate.ui.Route
import mitaoemate.ui.UPDATES
import mitaoemate.ui.rememberHaptics
import mitaoemate.ui.showToast
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import com.composables.icons.lucide.CloudDownload
import androidx.compose.ui.*
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Bell
import com.composables.icons.lucide.ChevronRight
import com.composables.icons.lucide.Info
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Unplug
import com.composables.icons.lucide.Pin
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Feature
import mitaoemate.ui.Surface
import mitaoemate.ui.ThemeBadge
import mitaoemate.ui.heroCookie
import mitaoemate.ui.system.BadgeRole
import mitaoemate.ui.system.SurfaceRole
import mitaoemate.ui.appStrings
import mitaoemate.ui.tappable

private const val COLUMNS = 3

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun MoreScreen() {
    val strings = appStrings
    val nav = LocalNav.current
    val tabs = navTabs
    val demo = AppStore.view.account.demo
    val version = rememberAppVersion()
    val unseen = rememberUnseenChanges()
    val tileShape = AppTheme.design.surface.containerShape(SurfaceRole.Tile, ListItemDefaults.segmentedShapes(1, 3).shape)
    val sectionShapes = listOf(
        AppTheme.design.surface.badgeShape(BadgeRole.Icon, 0),
        AppTheme.design.surface.badgeShape(BadgeRole.Icon, 1),
        AppTheme.design.surface.badgeShape(BadgeRole.Icon, 2),
        AppTheme.design.surface.badgeShape(BadgeRole.Icon, 3),
    )
    val appItems = remember(tabs) { builtIns.filter { it.id != MORE && it.id != INSPECTOR && it.id !in tabs } }
    Page(strings.more, MORE) { padding ->
        LazyColumn(contentPadding = padding) {
            item("wrapped") { WrappedCard() }
            if (unseen > 0) item("changes.new") {
                val tones = AppTheme.tones
                Surface(
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp)
                        .tappable({ nav.push(Route.Screen(INBOX)) }, if (unseen == 1) strings.newChange else strings.format(strings.newChanges, unseen), Role.Button)
                        .testTag("more.changes_card"),
                    padding = PaddingValues(horizontal = 16.dp, vertical = 14.dp),
                    color = tones.accentTone.subtle,
                    role = SurfaceRole.Card,
                ) {
                    Row(
                        Modifier.fillMaxWidth().heroCookie(),
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        ThemeBadge(BadgeRole.Hero, tones.accent, Modifier.size(44.dp)) {
                            Icon(Lucide.Bell, null, Modifier.size(20.dp), tint = tones.onAccent)
                        }
                        Column(Modifier.weight(1f)) {
                            Text(if (unseen == 1) strings.newChange else strings.format(strings.newChanges, unseen), style = MaterialTheme.typography.titleMediumEmphasized, color = MaterialTheme.colorScheme.onSurface)
                            Text(strings.sinceLastChecked, style = MaterialTheme.typography.bodyMedium, color = tones.accentTone.onSubtle)
                        }
                        ThemeBadge(BadgeRole.Avatar, MaterialTheme.colorScheme.error, Modifier.size(24.dp)) {
                            Text(if (unseen > 9) "9+" else "$unseen", style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onError)
                        }
                        Icon(Lucide.ChevronRight, null, tint = tones.accentTone.onSubtle)
                    }
                }
            }
            featureGroups.forEachIndexed { index, (title, group) ->
                item(title) {
                    Column(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text(
                            strings.groupLabel(title),
                            Modifier.padding(start = 16.dp).semantics { heading() },
                            style = MaterialTheme.typography.titleSmall,
                            color = MaterialTheme.colorScheme.primary,
                        )
                        val shape = sectionShapes.getOrElse(index) { sectionShapes[0] }
                        val rows = remember(group, demo) { group.filter { available(it) }.chunked(COLUMNS) }
                        Column(Modifier.clip(MaterialTheme.shapes.extraLarge), verticalArrangement = Arrangement.spacedBy(ListItemDefaults.SegmentedGap)) {
                            rows.forEach { row ->
                                Row(horizontalArrangement = Arrangement.spacedBy(ListItemDefaults.SegmentedGap)) {
                                    row.forEach { f ->
                                        val pinned = f.id in tabs
                                        val onClick: () -> Unit = remember(f.id, pinned, nav) {
                                            {
                                                if (pinned) nav.goTab(f.id) else nav.push(Route.Screen(f.id))
                                            }
                                        }
                                        FeatureTile(f, pinned, shape, tileShape, onClick, Modifier.weight(1f))
                                    }
                                    repeat(COLUMNS - row.size) { Spacer(Modifier.weight(1f)) }
                                }
                            }
                        }
                    }
                }
            }
            item("app") {
                ListGroup(strings.appGroup) {
                    InboxRow(unseen)
                    GroupItem(
                        strings.refreshAll,
                        "more.fetch_all",
                        Lucide.CloudDownload,
                        FetchAll.status ?: strings.refreshAllSubtitle,
                        onClick = { FetchAll.start() },
                        trailing = { if (FetchAll.running) LoadingIndicator(Modifier.size(30.dp)) },
                        on = FetchAll.running,
                        below = { if (FetchAll.running) LinearWavyProgressIndicator(Modifier.fillMaxWidth().padding(top = 8.dp)) },
                    )
                    appItems.forEach { f ->
                        GroupItem(strings.featureLabel(f.id) ?: f.label, "more.${f.id}", f.icon, onClick = { nav.push(Route.Screen(f.id)) }, trailing = { Chevron() })
                    }
                    // The demo account reaches no server.
                    if (!demo && AppStore.view.features.serverConfigured) GroupItem(strings.connectedApps, "more.connected_apps", Lucide.Unplug, strings.connectedAppsSubtitle, onClick = { nav.push(Route.Screen(CONNECTED_APPS)) }, trailing = { Chevron() })
                    GroupItem(strings.about, "more.about", Lucide.Info, version?.let { strings.format(strings.versionWhatsNew, it) } ?: strings.whatsNewCredits, onClick = { nav.push(Route.Screen(UPDATES)) }, trailing = { Chevron() })
                }
            }
        }
    }
}

@Composable
private fun FeatureTile(feature: Feature, pinned: Boolean, shape: Shape, tileShape: Shape, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val strings = appStrings
    val label = strings.featureLabel(feature.id) ?: feature.label
    val scheme = MaterialTheme.colorScheme
    val tones = AppTheme.tones
    val design = AppTheme.design
    val resolvedIcon = design.controls.iconOverride(feature.id) ?: feature.icon
    design.surface.Container(
        role = SurfaceRole.Tile,
        modifier = modifier
            .tappable(onClick, if (pinned) "$label, ${strings.inTheBar}" else label, Role.Button)
            .testTag("more.${feature.id}"),
        shape = tileShape,
        fill = AppTheme.colors.card,
        borderColor = null,
        onClick = null,
        padding = PaddingValues(0.dp),
    ) {
        Box(Modifier.fillMaxWidth()) {
            Column(Modifier.fillMaxWidth().padding(start = 4.dp, top = 18.dp, end = 4.dp, bottom = 14.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                if (design.surface.id == mitaoemate.ui.system.EXPRESSIVE_ID) {
                    Box(Modifier.size(54.dp).background(if (pinned) scheme.primary else scheme.secondaryContainer, shape), Alignment.Center) {
                        Icon(resolvedIcon, null, Modifier.size(24.dp), tint = if (pinned) scheme.onPrimary else scheme.onSecondaryContainer)
                    }
                } else {
                    ThemeBadge(BadgeRole.Icon, if (pinned) scheme.primary else scheme.secondaryContainer, Modifier.size(54.dp)) {
                        design.controls.ThemedIcon(
                            icon = resolvedIcon,
                            contentDescription = null,
                            modifier = Modifier.size(24.dp),
                            tint = if (pinned) scheme.onPrimary else scheme.onSecondaryContainer,
                        )
                    }
                }
                Text(
                    label,
                    Modifier.fillMaxWidth().padding(top = 10.dp),
                    style = MaterialTheme.typography.labelLarge,
                    color = scheme.onSurface,
                    textAlign = TextAlign.Center,
                    maxLines = 1,
                )
            }
            if (pinned) {
                ThemeBadge(
                    BadgeRole.Avatar,
                    tones.accentTone.subtle,
                    Modifier.align(Alignment.TopEnd).padding(top = 10.dp, end = 12.dp).size(24.dp),
                ) {
                    Icon(Lucide.Pin, null, Modifier.size(14.dp), tint = tones.accentTone.onSubtle)
                }
            }
        }
    }
}

@Composable
fun sectionShape(index: Int): Shape = AppTheme.design.surface.badgeShape(BadgeRole.Icon, index)

@Composable
fun rememberAppVersion(): String? {
    val host = LocalHostAppActions.current
    val name = host.appVersionName.takeIf { it.isNotBlank() && it != "unspecified" } ?: return null
    val code = host.appVersionCode
    return if (code in 1L until Long.MAX_VALUE) "$name ($code)" else name
}

@Composable
fun rememberDeveloperTaps(): () -> Unit {
    val haptics = rememberHaptics()
    val taps = remember { longArrayOf(0, 0) } // count, last tap ms
    return {
        val now = nowMs()
        taps[0] = if (now - taps[1] > 1_500) 1 else taps[0] + 1
        taps[1] = now
        val left = 7 - taps[0]
        when {
            left == 0L -> {
                taps[0] = 0
                haptics.confirm()
                if (Settings.current.developerEnabled) {
                    showToast("Developer options are already on", "")
                } else {
                    Settings.set(SettingChange.DeveloperEnabled(true))
                    Log.info("ui.settings", "developer on")
                    showToast("Developer options enabled", "Find them under Diagnostics in Settings.")
                }
            }
            // No countdown toast: it would sit over the row being tapped.
            else -> haptics.tick()
        }
    }
}
