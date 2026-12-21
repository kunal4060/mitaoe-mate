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
                itemsIndexed(grades.courses, key = { _, c -> c.courseId.ifEmpty { c.code } }) { i, course ->
                    val key = "${grades.semesterId}/${course.courseId}"
                    val open = key in expanded
                    LaunchedEffect(open) { if (open) details.open(grades.semesterId, course.courseId) }
                    GradeCard(
                        course,
                        open,
                        details.loaded[key],
                        key in details.loading,
                        key in details.failed,
                        onToggle = { onToggle(key) },
                        onRefresh = { scope.launch { details.refresh(grades.semesterId, course.courseId) } },
                        Modifier.animateItem(),
                        shape = segment(i, grades.courses.size),
                    )
                }
                item("updated") { UpdatedFooter() }
            }
        }
    }
}
