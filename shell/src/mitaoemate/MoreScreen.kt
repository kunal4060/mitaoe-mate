package mitaoemate

import kotlinx.coroutines.launch
import mitaoemate.core.SettingChange
import mitaoemate.data.AppScope
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.username
import mitaoemate.data.Settings
import mitaoemate.observability.Log
import mitaoemate.platform.AtomicFlag
import mitaoemate.platform.nanoTime
import mitaoemate.ui.autoMirrored
import mitaoemate.ui.Chevron
import mitaoemate.ui.GroupItem
import mitaoemate.ui.INBOX
import mitaoemate.ui.ListGroup
import mitaoemate.ui.LocalNav
import mitaoemate.ui.LocalUser
import mitaoemate.ui.MORE
import mitaoemate.ui.Page
import mitaoemate.ui.Route
import mitaoemate.ui.UPDATES
import mitaoemate.ui.ToastTone
import mitaoemate.ui.isDebugBuild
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
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Bell
import com.composables.icons.lucide.ChevronRight
import com.composables.icons.lucide.Info
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Pin
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Feature
import mitaoemate.ui.ThemeBadge
import mitaoemate.ui.heroCookie
import mitaoemate.ui.system.BadgeRole
import mitaoemate.ui.system.SurfaceRole
import mitaoemate.ui.appStrings
import mitaoemate.ui.rememberNow
import mitaoemate.ui.tappable

private const val COLUMNS = 3

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun MoreScreen() {
    val strings = appStrings
    // Ticks each minute so the Fetch-all row's final status ages in place
    // ("Updated 1 page · 2 h ago") instead of reading as just-done all session.
    val now by rememberNow()
    val nav = LocalNav.current
    // rememberNavTabs, not the navTabs getter: the getter has no LocalUser
    // slice, so More's pinned state could disagree with the bar's tabs
    // during a sign-in/out transition.
    val tabs = rememberNavTabs()
    val demo = AppStore.view.account.demo
    // Identity slices too: available() judges both identities + standing,
    // so the rows below must re-judge when either username changes under
    // an unchanged standing.
    val user = AppStore.view.account.username
    val localUser = LocalUser.current
    val version = rememberAppVersion()
    val unseen = rememberUnseenChanges()
    val tileShape = AppTheme.design.surface.containerShape(SurfaceRole.Tile, ListItemDefaults.segmentedShapes(1, 3).shape)
    val sectionShapes = listOf(
        AppTheme.design.surface.badgeShape(BadgeRole.Icon, 0),
        AppTheme.design.surface.badgeShape(BadgeRole.Icon, 1),
        AppTheme.design.surface.badgeShape(BadgeRole.Icon, 2),
        AppTheme.design.surface.badgeShape(BadgeRole.Icon, 3),
    )
    // Developer built-ins are internal navigation only (see developerBuiltIns): exclude the
    // whole developer set, not just today's Inspector, so a future developer built-in can
    // never surface as a More row by being added to the registry alone.
    val appItems = remember(tabs) { builtIns.filter { it.id != MORE && it.id !in developerFeatureIds && it.id !in tabs } }
    Page(strings.more, MORE) { padding ->
        LazyColumn(contentPadding = padding) {
            item("wrapped") { WrappedCard() }
            if (unseen > 0) item("changes.new") {
                val tones = AppTheme.tones
                // Hero card (DESIGN-AUDIT §4.4): extraLarge clip, not Surface's
                // default large (16dp) card shape.
                AppTheme.design.surface.Container(
                    role = SurfaceRole.Card,
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp)
                        .tappable({ nav.push(Route.Screen(INBOX)) }, if (unseen == 1) strings.newChange else strings.format(strings.newChanges, unseen), Role.Button)
                        .testTag("more.changes_card"),
                    shape = AppTheme.design.surface.containerShape(SurfaceRole.Card, MaterialTheme.shapes.extraLarge),
                    fill = tones.accentTone.subtle,
                    borderColor = null,
                    onClick = null,
                    padding = PaddingValues(horizontal = 16.dp, vertical = 14.dp),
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
                        Icon(Lucide.ChevronRight.autoMirrored(), null, tint = tones.accentTone.onSubtle)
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
                        val rows = remember(group, demo, user, localUser) { group.filter { available(it, localUser) }.chunked(COLUMNS) }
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
                    // Fetch all needs a real ERP session: shown only when FetchAll may
                    // actually run (either identity slice naming a real student, the
                    // same judgement start() re-checks), so the row never appears in a
                    // transition state where tapping it would silently do nothing.
                    if (FetchAll.canRun(localUser)) {
                        GroupItem(
                            strings.refreshAll,
                            "more.fetch_all",
                            Lucide.CloudDownload,
                            FetchAll.statusLabel(now) ?: strings.refreshAllSubtitle,
                            onClick = { FetchAll.start(localUser) },
                            trailing = { if (FetchAll.running) LoadingIndicator(Modifier.size(30.dp)) },
                            on = FetchAll.running,
                            below = { if (FetchAll.running) LinearWavyProgressIndicator(Modifier.fillMaxWidth().padding(top = 8.dp)) },
                        )
                    }
                    appItems.forEach { f ->
                        GroupItem(strings.featureLabel(f.id) ?: f.label, "more.${f.id}", f.icon, onClick = { nav.push(Route.Screen(f.id)) }, trailing = { Chevron() })
                    }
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
                    overflow = TextOverflow.Ellipsis,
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
    return appVersionLabel(host.appVersionName, host.appVersionCode)
}

/**
 * The version label for More's About row and the About hero chip, or null when the host
 * has no usable name. The name is manifest data, but it is still display text: a padded
 * or differently-cased "unspecified" (Gradle's placeholder) slipped past the exact-match
 * check and rendered as the version, and a control/bidi character or an unbounded name
 * would garble or blow out both rows. [Long.MAX_VALUE] is the host's "no code" sentinel,
 * as are zero/negative codes; those show the name alone.
 */
internal fun appVersionLabel(rawName: String, code: Long): String? {
    // collapseDisplayText, not a local filter: the local one left LRM/RLM/ALM and the
    // zero-width marks in place (a name of only those rendered as an invisible
    // version, and "unspecified" plus a ZWSP slipped the placeholder check below),
    // left Unicode spaces uncollapsed, and kept unpaired low surrogates.
    // One combined trim, as in wrappedSemesterName: trimming spaces first, then a cut
    // surrogate pair's high half, left the space before that pair in place, so the
    // label rendered with a double space before the code.
    val name = collapseDisplayText(rawName)
        .take(32)
        .trimEnd { it.isWhitespace() || it.isHighSurrogate() }
    if (name.isEmpty() || name.equals("unspecified", ignoreCase = true)) return null
    return if (code in 1L until Long.MAX_VALUE) "$name ($code)" else name
}

/**
 * The tap count after a tap at [nowMs] (monotonic ms): a gap over 1.5s — or a clock that
 * went backwards — starts a fresh sequence at 1 instead of extending the old one.
 */
internal fun developerTapCount(count: Long, lastTapMs: Long, nowMs: Long): Long =
    // Unsigned gap: nowMs - lastTapMs overflows for extreme monotonic values (a
    // lastTapMs near Long.MIN_VALUE wraps the gap negative, so an ancient sequence
    // counted as within the window), and count + 1 overflows at Long.MAX_VALUE.
    if (count <= 0 || count == Long.MAX_VALUE || nowMs < lastTapMs ||
        (nowMs - lastTapMs).toULong() > 1_500uL
    ) {
        1
    } else {
        count + 1
    }

/** Process-wide, not remembered: leaving and re-entering About mid-write must not let a
 *  second 7-tap sequence start a duplicate enable (write + toast) behind the first. */
private val developerEnableInFlight = AtomicFlag(false)

/**
 * The 7-tap hidden entry, or null in a release build — null (not an inert lambda)
 * so the version chip is not even clickable there: no ripple or accessibility
 * action promising something that does nothing. Developer options are
 * debuggable-only (the Rust core refuses every dev_* action in release too), and
 * debuggability is fixed per install, so this branch never flips in a composition.
 */

@Composable
fun rememberDeveloperTaps(): (() -> Unit)? {
    // Hooks unconditionally, before the release branch: the slot table must not
    // depend on the debuggable flag, however fixed it is per install.
    val debug = isDebugBuild()
    val haptics = rememberHaptics()
    val taps = remember { longArrayOf(0, 0) } // count, last tap (monotonic ms)
    if (!debug) return null
    return {
        // Monotonic, not wall clock: a wall-clock step backwards between taps made the
        // gap negative, so taps minutes apart kept counting as one sequence.
        val now = nanoTime() / 1_000_000
        taps[0] = developerTapCount(taps[0], taps[1], now)
        taps[1] = now
        when {
            taps[0] >= 7L -> {
                taps[0] = 0
                haptics.confirm()
                if (Settings.current.developerEnabled) {
                    showToast("Developer options are already on", "Find them under Settings \u2192 Advanced \u2192 Developer.")
                } else if (developerEnableInFlight.compareAndSet(false, true)) {
                    // Await the write before claiming success: Settings.set is
                    // fire-and-forget, so a failed store still toasted "enabled"
                    // while no Developer entry ever appeared. AppScope, so leaving
                    // About mid-write cannot cancel it. A second sequence landing
                    // while this write is in flight (Settings still reads off)
                    // must not queue a duplicate write and toast behind it.
                    AppScope.launch {
                        try {
                            if (Settings.apply(SettingChange.DeveloperEnabled(true))) {
                                Log.info("ui.settings", "developer on")
                                showToast("Developer options enabled", "Find them under Settings \u2192 Advanced \u2192 Developer.")
                            } else {
                                showToast("Couldn't enable developer options", "Settings couldn't be saved. Try again.", tone = ToastTone.Error)
                            }
                        } finally {
                            developerEnableInFlight.set(false)
                        }
                    }
                }
            }
            // No countdown toast: it would sit over the row being tapped.
            else -> haptics.tick()
        }
    }
}
