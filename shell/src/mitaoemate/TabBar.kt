package mitaoemate

import androidx.compose.ui.graphics.Color
import androidx.compose.animation.*
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.*
import androidx.compose.ui.semantics.*
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.CloudOff
import com.composables.icons.lucide.Lucide
import mitaoemate.core.ActivityEntry
import mitaoemate.core.ActivityRun
import mitaoemate.core.Problem
import mitaoemate.core.ProblemKind
import mitaoemate.data.Activity
import mitaoemate.data.SemesterChoice
import mitaoemate.data.epochDayOf
import mitaoemate.data.isRunning
import mitaoemate.data.problem
import mitaoemate.features.developer.ActivitySheet
import mitaoemate.features.settings.SemesterPickerSheet
import mitaoemate.ui.AppTheme
import mitaoemate.ui.appStrings
import mitaoemate.ui.Avatar
import mitaoemate.ui.avatarInitial as designAvatarInitial
import mitaoemate.ui.Feature
import mitaoemate.ui.LocalUser
import mitaoemate.ui.PdfMenu
import mitaoemate.ui.formatDay
import mitaoemate.ui.neutralTone
import mitaoemate.ui.rememberHaptics
import mitaoemate.ui.rememberNow
import mitaoemate.ui.seasonIcon
import mitaoemate.ui.semesterOptions
import mitaoemate.ui.shortSemesterName

/** "Refreshing attendance…" as "Attendance": the spinner next to it already says it is loading, and the bar is short. */
internal fun thing(label: String): String {
    val cleaned = label.trim().trimEnd('…', '.').trim()
    // Prefix-only "Refreshing " must fall back, not show the bare verb:
    // trimming first eats the trailing space removePrefix("Refreshing ")
    // needs, so the bare verb is checked for explicitly. Bare "Loading"
    // stays: it is already generic, as with "Loading…".
    if (cleaned == "Refreshing") return "Syncing"
    return cleaned.removePrefix("Refreshing ").removePrefix("Loading ").trim()
        .replaceFirstChar { it.uppercase() }
        // A blank/prefix-only label must not blank the bar next to the spinner.
        .ifBlank { "Syncing" }
}

/**
 * First letter for the avatar: the design module's one implementation, so the
 * tab bar and the profile/settings headers cannot drift (this copy dropped
 * combining marks, so किरण read क here and कि there).
 */
internal fun avatarInitial(name: String?): String = designAvatarInitial(name)

/** The work an activity label names, verb stripped: "Syncing semesters",
 *  "Updating semesters" and "Refreshing semesters…" are the same page. */
private fun activityWork(label: String): String =
    label.trim().trimEnd('…', '.').trim().lowercase()
        .removePrefix("refreshing ").removePrefix("loading ")
        .removePrefix("syncing ").removePrefix("updating ").trim()

/**
 * The newest finished failure that no later success of the same work has
 * resolved, or null. Judging by the single latest finished entry alone let
 * any unrelated success finishing after a background sync failure clear the
 * warning dot / offline icon — the failure read as recovered when nothing
 * had retried it. A cancellation neither raises nor clears: the work still
 * has not succeeded. [entries] is running (oldest first) then finished
 * (newest first), as Rust pushes it.
 */
internal fun unresolvedProblem(entries: List<ActivityEntry>): Problem? {
    val resolved = mutableSetOf<String>()
    for (entry in entries) {
        when (entry.run) {
            is ActivityRun.Done -> resolved += activityWork(entry.label)
            is ActivityRun.Failed ->
                if (activityWork(entry.label) !in resolved) return entry.problem
            else -> Unit // Running / Cancelled: no verdict yet, or none taken.
        }
    }
    return null
}

/**
 * Root header lead, Vitap-exact: the small TopAppBar (Page.kt) with
 * the date at titleMedium — 18sp in Type.kt — not a MediumFlexible
 * bar. Activity replaces the date while work runs.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun TabBarLead() {
    val strings = appStrings
    var activity by rememberSaveable { mutableStateOf(false) }
    val now by rememberNow()
    val entries = Activity.entries
    val running = entries.lastOrNull { it.isRunning }
    val runningCount = entries.count { it.isRunning }
    val label = running?.let { thing(it.label) + (runningCount - 1).let { more -> if (more > 0) " +$more" else "" } }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(
            Modifier.minimumInteractiveComponentSize().clip(MaterialTheme.shapes.large).clickable(onClickLabel = strings.showActivity, role = Role.Button) { activity = true }.padding(horizontal = 8.dp, vertical = 6.dp).testTag("bar.activity"),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            AnimatedContent(
                label,
                transitionSpec = { (slideInVertically { it / 2 } + fadeIn()) togetherWith (slideOutVertically { -it / 2 } + fadeOut()) },
                label = "bar-lead",
            ) { text ->
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (text != null) LoadingIndicator(Modifier.size(20.dp))
                    val today = epochDayOf(now)
                    Text(
                        text ?: remember(today) { formatDay(today, "EEE, d MMM") },
                        style = MaterialTheme.typography.titleMedium,
                        color = if (text != null) MaterialTheme.colorScheme.onSurfaceVariant else MaterialTheme.colorScheme.onSurface,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }
        // Unresolved, not just latest: an unrelated success after an offline
        // sync failure must not clear the icon as if connectivity returned.
        AnimatedVisibility(unresolvedProblem(entries)?.kind == ProblemKind.OFFLINE && running == null, enter = scaleIn() + fadeIn(), exit = scaleOut() + fadeOut()) {
            IconButton({ activity = true }, Modifier.testTag("bar.offline")) {
                Icon(Lucide.CloudOff, strings.offline, Modifier.size(20.dp), tint = neutralTone.base)
            }
        }
    }
    if (activity) ActivitySheet { activity = false }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun ActivityTitle(title: String) {
    val strings = appStrings
    var activity by rememberSaveable { mutableStateOf(false) }
    val entries = Activity.entries
    val runningCount = entries.count { it.isRunning }
    val running = entries.lastOrNull { it.isRunning }?.label?.let(::thing)
        ?.let { it + if (runningCount > 1) " +${runningCount - 1}" else "" }
    Box(Modifier.minimumInteractiveComponentSize().clip(MaterialTheme.shapes.large).clickable(onClickLabel = strings.showActivity, role = Role.Button) { activity = true }.testTag("bar.activity")) {
        AnimatedContent(
            running,
            transitionSpec = { (slideInVertically { it / 2 } + fadeIn()) togetherWith (slideOutVertically { -it / 2 } + fadeOut()) },
            label = "bar-title",
        ) { label ->
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                if (label != null) LoadingIndicator(Modifier.size(24.dp))
                Text(
                    label ?: title,
                    color = if (label != null) MaterialTheme.colorScheme.onSurfaceVariant else Color.Unspecified,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
    if (activity) ActivitySheet { activity = false }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
fun AccountButton(feature: Feature?, onClick: () -> Unit) {
    val strings = appStrings
    val tones = AppTheme.tones
    val scheme = MaterialTheme.colorScheme
    val haptics = rememberHaptics()
    // Keyed by feature: an open menu must not carry over to another
    // feature's PDF if this button is reused for a different screen.
    var menu by remember(feature?.id) { mutableStateOf(false) }
    val pdf = feature?.pdf
    // Unresolved, not just latest: a background failure stays flagged until
    // that same work succeeds, however much unrelated work finishes after it.
    val dot = if (unresolvedProblem(Activity.entries) != null) tones.warning.base else null
    Box {
        Box(
            Modifier.size(48.dp).clip(CircleShape)
                .combinedClickable(
                    onClickLabel = strings.settings,
                    role = Role.Button,
                    onLongClickLabel = if (pdf != null) strings.shareOrPrintPdf else null,
                    onLongClick = pdf?.let { { haptics.tick(); menu = true } },
                    onClick = onClick,
                )
                .semantics { if (dot != null) stateDescription = "Recent activity needs attention" }
                .testTag("header.account"),
            Alignment.Center,
        ) {
            Box {
                // Vitap root header: 32dp avatar inside the 48dp touch target.
                Avatar(avatarInitial(LocalUser.current), 32.dp)
                if (dot != null) {
                    Box(Modifier.align(Alignment.TopEnd).size(10.dp).border(2.dp, scheme.background, CircleShape).padding(2.dp).background(dot, CircleShape))
                }
            }
        }
        if (pdf != null) PdfMenu(feature.id, menu, { menu = false }, pdf)
    }
}

@Composable
fun SemesterButton() {
    // Keyed on the account, like ChooseSemester's choice: saveable state
    // outlives this button (sign-out leaves the shell, the registry keeps
    // the value), so an unkeyed `open` restored the previous student's
    // picker sheet over the next account's first screen, and an unkeyed
    // `lastShown` could flash their semester name in the exit animation.
    val user = LocalUser.current
    var open by rememberSaveable(user) { mutableStateOf(false) }
    val list = SemesterChoice.semesters
    // The real ERP has no global semester picker: a single real option
    // is fixed, so no pill and no sheet — Settings shows it as a label.
    // Only more than one distinct option (demo/backup) can be "another"
    // semester worth switching to from here.
    val options = semesterOptions(list?.items.orEmpty())
    val other = list?.takeIf { options.size > 1 && it.selected != null && options.firstOrNull()?.id != it.selected }
        ?.let { options.firstOrNull { semester -> semester.id == it.selected } }
    // Keep the last shown semester for the exit animation: reading `other`
    // alone emptied the content the moment it flipped null, so the pill
    // vanished instead of scaling/fading out.
    var lastShown by remember(user) { mutableStateOf(other) }
    SideEffect { if (other != null) lastShown = other }
    AnimatedVisibility(other != null, enter = scaleIn() + fadeIn(), exit = scaleOut() + fadeOut()) {
        val shown = other ?: lastShown ?: return@AnimatedVisibility
        val warning = AppTheme.tones.warning
        Row(
            Modifier.minimumInteractiveComponentSize().testTag("bar.semester")
                .semantics(mergeDescendants = true) { contentDescription = "Showing ${shortSemesterName(shown)}; a newer semester is out" }
                .clip(CircleShape).background(warning.subtle).clickable(onClickLabel = "choose semester", role = Role.Button) { open = true }
                .padding(start = 8.dp, end = 12.dp, top = 6.dp, bottom = 6.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(seasonIcon(shown.season), null, Modifier.size(18.dp), tint = warning.onSubtle)
            Text(
                shortSemesterName(shown),
                Modifier.widthIn(max = 140.dp),
                style = MaterialTheme.typography.labelLarge,
                color = warning.onSubtle,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
    if (open && options.size != 1) SemesterPickerSheet { open = false }
}
