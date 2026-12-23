package mitaoemate.features.settings

import androidx.compose.runtime.Composable
import com.composables.icons.lucide.CalendarRange
import com.composables.icons.lucide.Lucide
import mitaoemate.core.Semester
import mitaoemate.data.SemesterChoice
import mitaoemate.ui.GroupItem
import mitaoemate.ui.fixedSemesterLabel
import mitaoemate.ui.semesterOptions

/**
 * The Settings semester row: a label only. The ERP fixes a real
 * account's semester, so there is nothing to pick here — no tap, no
 * chevron, no pick sheet, and entering Settings triggers no
 * semester refresh. The row reads whatever label is already known
 * and hides entirely when none is.
 */
@Composable
fun SemesterSetting() {
    val list = SemesterChoice.semesters
    val label = semesterSettingLabel(list?.items.orEmpty(), list?.selected) ?: return
    GroupItem("Semester", "settings.semester", Lucide.CalendarRange, label)
}

/**
 * The label to show for [items] with [selected] held, or null to
 * hide the row: the held semester's label where the list contains
 * it, else the one option's label where there is exactly one (the
 * fixed real term, held pick not yet landed). Several options with
 * none held, an empty/all-blank list, and a stale held pick the
 * list no longer contains all have no honest label, so the row
 * hides instead of guessing.
 */
internal fun semesterSettingLabel(items: List<Semester>, selected: String?): String? {
    val options = semesterOptions(items)
    val shown = options.firstOrNull { it.id == selected }
        ?: options.singleOrNull()?.takeIf { selected.isNullOrBlank() }
        ?: return null
    return fixedSemesterLabel(shown).takeIf { it.isNotBlank() }
}
