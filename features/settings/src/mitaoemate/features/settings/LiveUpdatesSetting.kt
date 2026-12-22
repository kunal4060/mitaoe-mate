package mitaoemate.features.settings

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.CalendarClock
import com.composables.icons.lucide.ExternalLink
import com.composables.icons.lucide.GraduationCap
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Bell
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import mitaoemate.core.CustomRow
import mitaoemate.core.LiveUpdateKind
import mitaoemate.core.SettingChange
import mitaoemate.core.SettingsPage
import mitaoemate.data.AppScope
import mitaoemate.data.Settings
import mitaoemate.observability.Log
import mitaoemate.observability.logAction
import mitaoemate.platform.Platform
import mitaoemate.ui.AppTheme
import mitaoemate.ui.GroupItem
import mitaoemate.ui.GroupSegment
import mitaoemate.ui.autoMirrored
import mitaoemate.ui.rememberHaptics
import mitaoemate.ui.rememberOnResume

@Composable
fun LiveUpdatesSetting() {
    if (!Platform.actions.capabilities.liveUpdates) return
    // Capability is per-platform (all Android); support is per-device
    // (Android 16+). Rows are gated on both upstream, but this entry point
    // is also called directly from onboarding, so gate here too rather
    // than offering kinds that can never post on this device.
    if (!LocalSettingsEnv.current.liveUpdatesSupported()) return
    SettingsRows(SettingsPage.LIVE_UPDATES) {
        when (it) {
            CustomRow.LIVE_UPDATE_KINDS -> LiveUpdateKinds()
            CustomRow.ALLOW_LIVE_UPDATES -> AllowLiveUpdates()
            else -> UnavailableSettingRow(
                "Not available",
                "settings.custom.${it.name.lowercase()}",
                Lucide.Bell,
                "This row isn't available in MITAOE Mate.",
            )
        }
    }
}

@Composable
fun AllowLiveUpdates() {
    if (!Platform.actions.capabilities.liveUpdates) return
    val env = LocalSettingsEnv.current
    if (!env.liveUpdatesSupported()) return
    val openLiveUpdates = rememberOpenLiveUpdatesSettings()
    val promotable by rememberOnResume(true) { env.liveUpdatesPromotable() }
    if (!promotable) GroupItem(
        "Allow Live updates",
        "settings.live_updates.allow",
        Lucide.ExternalLink.autoMirrored(),
        "Allow Live updates in Android settings so they appear on your lock screen and status bar",
        onClick = openLiveUpdates,
        tone = AppTheme.tones.warning,
    )
}

// Kinds with a write in flight. File-level, not remembered (SettingsGroup's
// savingKeys pattern): leaving and re-entering Settings mid-write must not
// let a second tap re-save the same captured value. Main-thread only:
// taps and AppScope both run there.
private val savingKinds = mutableSetOf<LiveUpdateKind>()

/** A small card per kind of Live update, unfolding from the Live updates switch while it is on. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun LiveUpdateKinds() {
    if (!Platform.actions.capabilities.liveUpdates) return
    val env = LocalSettingsEnv.current
    if (!env.liveUpdatesSupported()) return
    val haptics = rememberHaptics()
    val s = Settings.current
    val motion = MaterialTheme.motionScheme
    // Classes and exams only: there are no outing live updates in MITAOE Mate.
    val kinds = LiveUpdateKind.entries.filter { it != LiveUpdateKind.OUTINGS }
    if (kinds.isEmpty()) return
    AnimatedVisibility(
        s.liveUpdates,
        enter = expandVertically(motion.defaultSpatialSpec(), Alignment.Top) + fadeIn(motion.defaultEffectsSpec()),
        exit = shrinkVertically(motion.fastSpatialSpec(), Alignment.Top) + fadeOut(motion.fastEffectsSpec()),
        label = "live.kinds",
    ) {
        GroupSegment(Modifier.testTag("settings.live_updates.kinds")) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (kind in kinds) {
                    val on = s.liveUpdateEnabled(kind)
                    KindCard(kind, on, Modifier.weight(1f)) {
                        // One write per kind at a time: `on` only flips once the
                        // write lands, so a double-tap in between captured the
                        // same value twice — two toggles netted one, with two
                        // haptics and two refreshes (switch rows already guard).
                        if (kind in savingKinds) return@KindCard
                        savingKinds.add(kind)
                        haptics.toggle(!on)
                        // Await the write before refreshing (CalendarSync/ClassMode's
                        // pattern): Settings.set is fire-and-forget on a queued writer, so
                        // the refresh could redraw with the old kind set — a kind just
                        // turned off stayed posted, one just turned on never appeared. On
                        // AppScope, not the screen scope, so leaving Settings can't cancel
                        // the queued write or the refresh.
                        AppScope.launch {
                            try {
                                if (!Settings.apply(SettingChange.LiveUpdate(kind, !on))) {
                                    // The setting still holds the old value and the card shows
                                    // it: don't refresh as if the toggle landed.
                                    Log.warn("ui.settings", "live kind write failed: setting unchanged", fields = mapOf("kind" to kind.name.lowercase(), "on" to "${!on}"))
                                    return@launch
                                }
                                AppScope.logAction("settings.live_updates.kind", "ui.settings", "live ${kind.name.lowercase()} ${if (on) "off" else "on"}")
                                env.refreshLiveUpdates("live.settings")
                            } catch (e: CancellationException) {
                                throw e
                            } catch (e: Exception) {
                                // The write may have landed but the refresh
                                // threw: log it instead of an uncaught
                                // AppScope error with no kind attached.
                                Log.warn("ui.settings", "live kind toggle failed: ${e::class.simpleName}", fields = mapOf("kind" to kind.name.lowercase()))
                            } finally {
                                savingKinds.remove(kind)
                            }
                        }
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun KindCard(kind: LiveUpdateKind, on: Boolean, modifier: Modifier, onToggle: () -> Unit) {
    val scheme = MaterialTheme.colorScheme
    val accent = AppTheme.tones.accentTone
    val motion = MaterialTheme.motionScheme
    val fill by animateColorAsState(if (on) accent.subtle else scheme.surfaceContainerHighest, motion.fastEffectsSpec(), label = "live.kind.fill")
    val ink by animateColorAsState(if (on) accent.onSubtle else scheme.onSurfaceVariant, motion.fastEffectsSpec(), label = "live.kind.ink")
    val badge by animateColorAsState(if (on) accent.base else scheme.surfaceContainerLow, motion.fastEffectsSpec(), label = "live.kind.badge")
    val corner by animateDpAsState(if (on) 22.dp else 12.dp, motion.fastSpatialSpec(), label = "live.kind.corner")
    Surface(
        checked = on,
        onCheckedChange = { onToggle() },
        modifier = modifier.heightIn(min = 76.dp).testTag("settings.live_updates.${kind.name.lowercase()}"),
        shape = RoundedCornerShape(corner),
        color = fill,
        contentColor = ink,
    ) {
        Column(
            Modifier.padding(horizontal = 8.dp, vertical = 10.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterVertically),
        ) {
            Box(Modifier.size(32.dp).background(badge, CircleShape), Alignment.Center) {
                Icon(kind.icon, null, Modifier.size(16.dp), tint = if (on) scheme.onPrimary else scheme.onSurfaceVariant)
            }
            Text(kind.label(), style = MaterialTheme.typography.labelLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

private val LiveUpdateKind.icon: ImageVector
    get() = when (this) {
        LiveUpdateKind.TIMETABLE -> Lucide.CalendarClock
        LiveUpdateKind.EXAMS -> Lucide.GraduationCap
        else -> Lucide.Bell
    }
