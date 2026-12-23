package mitaoemate.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.ChevronDown
import com.composables.icons.lucide.Lucide
import mitaoemate.data.AppScope
import mitaoemate.data.SemesterChoice
import mitaoemate.data.Settings
import mitaoemate.observability.logAction

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SemesterPicker(selected: String, feature: String, onSelect: (String) -> Unit) {
    if (!Settings.current.semesterPicker) return
    val semesters = SemesterChoice.semesters?.items.orEmpty()
    // Remembered before the shown check: a refresh that empties the list (or
    // drops the shown semester) under the open sheet made shown null, and
    // returning there unmounted the sheet outright — the empty-list message
    // below could never render. Keeping `open` alive lets the sheet stay up
    // and say so. A blank id never matches: selected "" means none chosen,
    // not "the blank-id row".
    var open by remember { mutableStateOf(false) }
    // One real option is fixed (the ERP has no global picker): label
    // only below, and a list shrinking to one under the open sheet
    // closes it instead of leaving a one-row picker up.
    val options = semesterOptions(semesters)
    val canChange = options.size > 1
    LaunchedEffect(options.size) { if (options.size == 1) open = false }
    val haptics = rememberHaptics()
    val shown = semesters.firstOrNull { it.id.isNotBlank() && it.id == selected }
    val picked = semesters.firstOrNull { it.id.isNotBlank() && it.id == SemesterChoice.selected }
    val strings = appStrings
    if (shown == null && !open) return
    if (shown != null) {
        val label = if (canChange) {
            listOf(shortSemesterName(shown), shown.note.trim()).filter { it.isNotBlank() }.joinToString(" ")
        } else {
            fixedSemesterLabel(shown)
        }
        // By id, not whole-row equality: a refresh that only rewords the note
        // must not paint the current semester as "another" one. No picked row
        // (none chosen, or it left the list) is not "another" either: there is
        // no current semester for this one to differ from.
        val color = if (picked == null || shown.id == picked.id) MaterialTheme.colorScheme.onSurfaceVariant else AppTheme.tones.accentTone.base
        Row(
            Modifier
                .minimumInteractiveComponentSize() // row was ~37dp tall (P1 #10)
                .padding(horizontal = Space.sm)
                .clip(MaterialTheme.shapes.small)
                // Single fixed semester: no click, no chevron, no sheet.
                .then(
                    if (canChange) {
                        Modifier.clickable(onClickLabel = strings.showAnotherSemester, role = Role.Button) { haptics.tick(); open = true }
                    } else {
                        Modifier
                    },
                )
                .padding(horizontal = Space.sm, vertical = 6.dp)
                .testTag("$feature.semester"),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(Space.xs),
        ) {
            Text(label, style = MaterialTheme.typography.titleMedium, color = color, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (canChange) Icon(Lucide.ChevronDown, null, Modifier.size(18.dp), tint = color)
        }
    }
    // Zero options keeps the sheet (its empty message); exactly one closes it above.
    if (!open || options.size == 1) return
    AppSheet({ open = false }, "$feature.semester.sheet", rememberAppSheetState(halfStop = true)) {
        Column(Modifier.padding(horizontal = 24.dp)) {
            Text(strings.showSemester, style = MaterialTheme.typography.titleLarge)
            Text(
                "Only changes this screen. Other screens stay on ${picked?.let(::shortSemesterName) ?: "your current semester"}.",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        if (semesters.none { it.id.isNotBlank() }) {
            // The list emptied under the open sheet (a refresh): say so,
            // not a header over blank space (SemesterSheet already does).
            Text(
                "No semesters available.",
                Modifier.padding(horizontal = 24.dp, vertical = 16.dp).testTag("$feature.semester.empty"),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        SemesterList(
            semesters,
            selected,
            onSelect = { id ->
                open = false
                if (id != selected) {
                    onSelect(id)
                    // AppScope: onSelect can dispose this composition before a
                    // composition-scope launch ever runs, dropping the log line.
                    AppScope.logAction("$feature.semester", "ui.$feature", "semester $id", mapOf("semester" to id))
                }
            },
            // Full height, as in SemesterSheet: a shorter list left the sheet settling and eating taps.
            Modifier.fillMaxHeight(),
            contentPadding = PaddingValues(start = 16.dp, end = 16.dp, top = 8.dp, bottom = 24.dp),
        )
    }
}
