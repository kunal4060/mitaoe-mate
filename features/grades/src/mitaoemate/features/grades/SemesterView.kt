package mitaoemate.features.grades

import mitaoemate.core.PageId
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.School
import kotlinx.coroutines.launch
import mitaoemate.core.GradeHistory
import mitaoemate.core.Grades
import mitaoemate.core.semesterSummary
import mitaoemate.data.PageState
import mitaoemate.data.Settings
import mitaoemate.data.rememberPage
import mitaoemate.ui.EmptyView
import mitaoemate.ui.InsightsHint
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.PageScaffold
import mitaoemate.ui.Space
import mitaoemate.ui.UpdatedFooter

@Composable
internal fun SemesterView(
    viewed: String,
    history: GradeHistory?,
    details: Details,
    expanded: List<String>,
    onToggle: (String) -> Unit,
    list: LazyListState,
    shown: (Grades?) -> Unit,
) {
    val semester = viewed
    val page = rememberPage<Grades>(PageId.Grades, item = semester)
    val scope = rememberCoroutineScope()
    val data = (page.state as? PageState.Ready)?.data
    LaunchedEffect(data) { shown(data) }
    Column(Modifier.fillMaxSize()) {
        PageScaffold(
            page.state,
            { page.refresh("pull") },
            isEmpty = { it.courses.isEmpty() },
            empty = { EmptyView(Lucide.School, "No grades for this semester", Modifier.testTag("grades.empty")) },
            modifier = Modifier.weight(1f),
        ) { grades ->
            val insights = Settings.current.calculatedInsights
            val summary = if (insights) remember(grades, history) { semesterSummary(grades.courses, history) } else null
            // Row identity with an occurrence count: ERP drift can repeat a
            // course id (or leave it blank, falling back to a repeated code),
            // and a duplicate LazyColumn key crashes composition, while a
            // shared expanded key would expand every such row at once.
            val rowKeys = remember(grades.semesterId, grades.courses) {
                val seen = mutableMapOf<String, Int>()
                grades.courses.map { course ->
                    val base = detailsKey(grades.semesterId, course.courseId.ifBlank { course.code }.ifBlank { "course" })
                    val occurrence = seen.getOrElse(base) { 0 }
                    seen[base] = occurrence + 1
                    // Occurrence + length prefix, always: a bare
                    // "$base#$occurrence" suffix collides with a real
                    // course id that itself ends in "#1".
                    "$occurrence:${base.length}:$base"
                }
            }
            LazyColumn(
                Modifier.fillMaxSize().testTag("grades.list.semester"),
                list,
                contentPadding = PaddingValues(
                    start = Space.sm,
                    top = Space.xs,
                    end = Space.sm,
                    bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg,
                ),
                verticalArrangement = Arrangement.spacedBy(3.dp),
            ) {
                if (!insights) item("insights.hint") { InsightsHint(Modifier.animateItem().padding(bottom = Space.sm)) }
                if (summary != null) {
                    item("summary") {
                        SemesterSummaryCard(grades.courses, summary, onCourse = { i -> scope.launch { list.animateScrollToItem(i + 1) } }, Modifier.animateItem().padding(bottom = Space.sm))
                    }
                }
                itemsIndexed(grades.courses, key = { i, _ -> rowKeys[i] }) { i, course ->
                    val key = rowKeys[i]
                    // Details are keyed by the real course id inside Details;
                    // the row key above only has to be unique on screen.
                    val dKey = detailsKey(grades.semesterId, course.courseId)
                    val open = key in expanded
                    // Keyed on the details store and course too, not just
                    // `open`: on an account switch the store is recreated
                    // while a restored expanded row keeps open=true, and an
                    // open-only effect never refires — the panel would sit
                    // on its skeleton (not loading, not failed) forever.
                    LaunchedEffect(open, details, grades.semesterId, course.courseId) { if (open && course.courseId.isNotBlank()) details.open(grades.semesterId, course.courseId) }
                    GradeCard(
                        course,
                        open,
                        details.loaded[dKey],
                        dKey in details.loading,
                        dKey in details.failed,
                        onToggle = { onToggle(key) },
                        onRefresh = { if (course.courseId.isNotBlank()) scope.launch { details.refresh(grades.semesterId, course.courseId) } },
                        Modifier.animateItem(),
                        shape = segment(i, grades.courses.size),
                        unavailable = course.courseId.isBlank(),
                    )
                }
                item("updated") { UpdatedFooter() }
            }
        }
    }
}
