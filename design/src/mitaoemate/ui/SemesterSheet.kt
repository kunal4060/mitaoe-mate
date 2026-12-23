package mitaoemate.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Calendar
import com.composables.icons.lucide.Check
import com.composables.icons.lucide.Leaf
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.RefreshCw
import com.composables.icons.lucide.Snowflake
import com.composables.icons.lucide.Sun
import mitaoemate.core.Semester
import mitaoemate.data.AppStore
import mitaoemate.data.Problem
import mitaoemate.data.demo
import mitaoemate.data.username
import androidx.compose.material3.IconButton

@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun SemesterSheet(
    semesters: List<Semester>,
    selected: String?,
    loading: Boolean,
    problem: Problem?,
    onSelect: (String) -> Unit,
    onRefresh: () -> Unit,
    // The banner's Retry: a failed pick must retry the pick, not the list
    // refresh (which left the pick banner up, Retry looking dead).
    onRetryProblem: () -> Unit = onRefresh,
    onDismiss: () -> Unit,
    // The banner's X: required, so it can never be wired to a dead no-op again.
    onDismissProblem: () -> Unit,
) {
    // Demo by guarded multi-identity (the canonical AccountIdentity rule):
    // the account username and the shell's LocalUser slice both judge —
    // DEMO2026 (trimmed, any case) named in either before its standing
    // flips to Demo keeps the sample list labelled, but any real identity
    // in either slice wins, so a real account is never labelled on a stale
    // Demo standing (or DEMO2026 lingering in the other slice). Standing
    // decides only when nobody is named (null/blank in both).
    val account = AppStore.view.account
    val demo = semesterDemoAccount(account.demo, account.username, LocalUser.current)
    // A blank-id row is not pickable: selecting it stores "" — the same value
    // screens read as "no semester chosen" — so the pick silently vanished.
    // Filtered here too so an all-blank list still gets the empty message.
    val visible = semesterOptions(semesters)
    AppSheet(onDismiss, "semester.sheet", rememberAppSheetState(halfStop = true)) {
        Row(Modifier.fillMaxWidth().padding(start = 24.dp, end = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text("Semester", Modifier.semantics { heading() }, style = MaterialTheme.typography.titleLarge)
                Text("Pick which semester the app shows.", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                if (demo) {
                    StatusChip(appStrings.demoSampleLabel, AppTheme.tones.warning, Modifier.padding(top = 6.dp).testTag("semester.sheet.demo"))
                }
            }
            Box(Modifier.size(48.dp), contentAlignment = Alignment.Center) {
                if (loading) LoadingIndicator(Modifier.size(32.dp))
                else IconButton(onRefresh, Modifier.testTag("semester.refresh")) { Icon(Lucide.RefreshCw, "Refresh the list") }
            }
        }
        problem?.let { ProblemBanner(it, onDismissProblem, Modifier.padding(horizontal = 16.dp, vertical = 8.dp), onRetry = onRetryProblem) }
        if (visible.isEmpty() && loading) {
            Row(Modifier.padding(24.dp).testTag("semester.sheet.loading"), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                LoadingIndicator(Modifier.size(28.dp))
                Text("Loading semesters…", color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        } else if (visible.isEmpty()) {
            // Also under a (dismissed) problem: an empty sheet must say so, not sit blank.
            Text(
                if (demo) "No demo semesters available. Refresh to try again."
                else "No semesters available. Refresh to load them from ERP.",
                Modifier.padding(24.dp).testTag("semester.sheet.empty"),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        // Full height, so the sheet's size never changes as it reaches the top: a list just shorter than the
        // screen left Material3's drag state "settling" after an expand, and it ate every tap on the rows.
        SemesterList(visible, selected, onSelect, Modifier.fillMaxHeight(), contentPadding = PaddingValues(start = 16.dp, end = 16.dp, top = 8.dp, bottom = 24.dp))
    }
}

@Composable
fun SemesterList(
    semesters: List<Semester>,
    selected: String?,
    onSelect: (String) -> Unit,
    modifier: Modifier = Modifier,
    contentPadding: PaddingValues = PaddingValues(0.dp),
) {
    // One radio group across every year section: without selectableGroup each
    // row announced as a standalone radio with no set position.
    LazyColumn(modifier.selectableGroup(), contentPadding = contentPadding, verticalArrangement = Arrangement.spacedBy(6.dp)) {
        // ERP rows can repeat an id; LazyColumn keys must be unique or composition crashes.
        // Trimmed: a whitespace year grouped apart from its own year and
        // headed the section with a blank heading.
        semesterOptions(semesters).groupBy { it.year.trim().ifEmpty { "Other" } }.forEach { (year, items) ->
            item(key = "year.$year") {
                Text(
                    year,
                    Modifier.padding(start = 8.dp, top = 12.dp, bottom = 2.dp).semantics { heading() },
                    style = MaterialTheme.typography.labelLarge,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    // ERP-supplied text: cap it, or one huge year/name/note
                    // makes a row taller than the screen (and TalkBack reads it all).
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            items(items, key = { "semester.${it.id}" }) { semester ->
                SemesterRow(semester, semester.id == selected) { onSelect(semester.id) }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun SemesterRow(semester: Semester, selected: Boolean, onClick: () -> Unit) {
    val accent = AppTheme.tones.accentTone
    val shape = MaterialTheme.shapes.large
    // Motion-scheme effects spec, not the default tween: reduced motion applies.
    val effects = MaterialTheme.motionScheme.defaultEffectsSpec<Color>()
    val fill by animateColorAsState(if (selected) accent.subtle else MaterialTheme.colorScheme.surfaceContainerHighest, effects, label = "semester.fill")
    val edge by animateColorAsState(if (selected) accent.base else Color.Transparent, effects, label = "semester.edge")
    Row(
        Modifier
            .fillMaxWidth()
            .clip(shape)
            .background(fill)
            .border(1.5.dp, edge, shape)
            .selectable(selected, role = Role.RadioButton, onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 12.dp)
            .testTag("semester.item.${semester.id}"),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Box(
            Modifier.size(36.dp).clip(CircleShape).background(if (selected) accent.base else MaterialTheme.colorScheme.surfaceContainerLow),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                seasonIcon(semester.season),
                null,
                Modifier.size(18.dp),
                // onAccent, not onPrimary: the circle is accent.base, which a custom
                // seed / dark scheme can move away from primary (RegnoPill's pairing).
                tint = if (selected) AppTheme.tones.onAccent else MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        Column(Modifier.weight(1f)) {
            Text(
                semester.season.trim().ifBlank { semester.name.trim().ifBlank { semester.id } },
                style = MaterialTheme.typography.titleMedium,
                fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                color = if (selected) accent.onSubtle else MaterialTheme.colorScheme.onSurface,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            if (semester.note.isNotBlank()) {
                Text(
                    semester.note.trim(),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        // Null description: the selectable's selected state already announces it.
        if (selected) Icon(Lucide.Check, null, Modifier.size(20.dp), tint = accent.onSubtle)
    }
}

/** Guarded multi-identity demo judgement for [SemesterSheet]'s label; see the call site. */
internal fun semesterDemoAccount(demoStanding: Boolean, username: String?, localUser: String? = null): Boolean {
    val identities = listOf(username, localUser)
        .mapNotNull { it?.trim()?.takeIf { name -> name.isNotEmpty() } }
    return identities.none { !it.equals("DEMO2026", ignoreCase = true) } &&
        (demoStanding || identities.any { it.equals("DEMO2026", ignoreCase = true) })
}

fun seasonIcon(season: String): ImageVector = when (season.trim().lowercase()) {
    "fall" -> Lucide.Leaf
    "winter" -> Lucide.Snowflake
    "summer" -> Lucide.Sun
    else -> Lucide.Calendar
}

fun shortSemesterName(semester: Semester): String = when {
    semester.season.isBlank() -> semester.name.trim().ifBlank { semester.id }
    semester.year.isBlank() -> semester.season.trim()
    else -> "${semester.season.trim()} ${semester.year.trim()}"
}

/**
 * The real choices in [semesters]: blank ids are not pickable (selecting
 * one stores "" — "no semester chosen") and a repeated id is one choice,
 * however many rows ERP/backup data repeats it in.
 */
fun semesterOptions(semesters: List<Semester>): List<Semester> =
    semesters.filter { it.id.isNotBlank() }.distinctBy { it.id }

/**
 * Whether a semester change can be offered at all. The real ERP has no
 * global semester picker — the current semester (e.g. Semester III) is
 * fixed — so a single real option is a label, never a sheet/chevron.
 * Only a list with more than one distinct option (demo/backup data)
 * keeps the picker.
 */
fun canChangeSemester(semesters: List<Semester>): Boolean = semesterOptions(semesters).size > 1

/**
 * The label for the one fixed semester, e.g. "Semester III (DECEMBER
 * 2026)": ERP's full name as given (whitespace collapsed), falling back
 * to the split season/year with the note in parentheses.
 */
fun fixedSemesterLabel(semester: Semester): String {
    val name = semester.name.replace(Regex("\\s+"), " ").trim()
    if (name.isNotEmpty()) return name
    val base = shortSemesterName(semester).replace(Regex("\\s+"), " ").trim()
    val note = semester.note.replace(Regex("\\s+"), " ").trim()
    return when {
        note.isEmpty() || base.contains(note, ignoreCase = true) -> base
        base.isEmpty() -> note
        else -> "$base ($note)"
    }
}
