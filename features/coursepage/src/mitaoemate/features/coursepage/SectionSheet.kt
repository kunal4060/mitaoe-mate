package mitaoemate.features.coursepage

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.*
import mitaoemate.core.CourseSection
import mitaoemate.ui.AppSheet
import mitaoemate.ui.Space

@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class, ExperimentalComposeUiApi::class)
@Composable
internal fun SectionSheet(sections: List<CourseSection>, selected: String?, onPick: (String) -> Unit, onDismiss: () -> Unit) {
    val rowKeys = remember(sections) { sectionRowKeys(sections) }
    // Once, not per row inside itemsIndexed (that was O(n^2) on every recomposition).
    val selectedIndex = remember(sections, selected) { sections.indexOfFirst { it.classId == selected } }
    AppSheet(onDismiss, "coursepage.sheet", containerColor = MaterialTheme.colorScheme.surface) {
        // Full height, so the sheet never resizes as it reaches the top (that left it "settling" and eating taps; see SemesterSheet).
        LazyColumn(
            Modifier.fillMaxWidth().fillMaxHeight(),
            contentPadding = PaddingValues(start = Space.lg, end = Space.lg, bottom = Space.lg),
            verticalArrangement = Arrangement.spacedBy(Space.sm),
        ) {
            item("title") { Text("Sections", style = MaterialTheme.typography.headlineSmallEmphasized) }
            if (sections.isEmpty()) {
                item("empty") { Text("No sections listed for this course.", style = MaterialTheme.typography.bodyMedium) }
            }
            itemsIndexed(sections, key = { i, _ -> rowKeys[i] }) { i, section ->
                // Only the first row carrying the selected id is the shown section
                // (ClassHeader resolves it the same way); a drifted duplicate row
                // with the same class id must not also render as selected.
                SectionRow(section, i == selectedIndex, { onPick(section.classId) })
            }
        }
    }
}

/**
 * Row identity with an occurrence count: the ERP tables are parsed as-is, so
 * drift can repeat an id (or leave it blank — blank-coded courses are each
 * their own group, so several groups share the empty code), and a duplicate
 * LazyColumn key crashes composition. The occurrence leads, so the key
 * parses back to exactly one (occurrence, id) pair — an id that itself ends
 * in "#1" cannot collide with a repeated plain id.
 */
internal fun occurrenceKeys(ids: List<String>): List<String> {
    val seen = mutableMapOf<String, Int>()
    return ids.map { id ->
        val occurrence = seen.getOrElse(id) { 0 }
        seen[id] = occurrence + 1
        "$occurrence#$id"
    }
}

internal fun sectionRowKeys(sections: List<CourseSection>): List<String> =
    occurrenceKeys(sections.map { it.classId })
