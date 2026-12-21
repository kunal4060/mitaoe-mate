package mitaoemate.features.coursepage

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.BookX
import com.composables.icons.lucide.Lucide
import kotlinx.coroutines.launch
import mitaoemate.core.CoursePage
import mitaoemate.core.PageId
import mitaoemate.data.rememberPage
import mitaoemate.observability.Log
import mitaoemate.observability.StateRegistry
import mitaoemate.observability.flow
import mitaoemate.ui.EmptyView
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.LocalOpenDetail
import mitaoemate.ui.PageScaffold
import mitaoemate.ui.ScrollToTopOnReselect
import mitaoemate.ui.SkeletonList
import mitaoemate.ui.Space
import mitaoemate.ui.UpdatedFooter

@Composable
fun CoursePageScreen() {
    val page = rememberPage<CoursePage>(PageId.CoursePage)
    val opener = LocalOpenDetail.current
    val scope = rememberCoroutineScope()
    val list = rememberLazyListState()
    ScrollToTopOnReselect(list)
    PageScaffold(
        page.state,
        { page.refresh("pull") },
        isEmpty = { it.groups.isEmpty() },
        empty = { EmptyView(Lucide.BookX, "No courses this semester", Modifier.testTag("coursepage.empty")) },
        loading = { SkeletonList(Modifier.padding(Space.sm), count = 6, height = 116.dp) },
    ) { data ->
        LaunchedEffect(data) {
            StateRegistry.report(
                "ui.coursepage",
                mapOf("courses" to data.groups.size, "parts" to data.groups.sumOf { it.parts.size }, "semester" to data.semesterId),
            )
        }
        LazyColumn(
            Modifier.fillMaxSize().testTag("coursepage.list"),
            list,
            contentPadding = PaddingValues(
                start = Space.sm,
                top = Space.xs,
                end = Space.sm,
                bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg,
            ),
            verticalArrangement = Arrangement.spacedBy(Space.sm),
        ) {
            item("demo_label") { DemoDataLabel() }
            // Not keyed by code alone: blank-coded courses are each their own
            // group, so several groups can share the empty code and a duplicate
            // LazyColumn key crashes composition.
            val groupKeys = occurrenceKeys(data.groups.map { it.code })
            itemsIndexed(data.groups, key = { i, _ -> groupKeys[i] }) { _, group ->
                CourseCard(
                    group,
                    onOpen = { part ->
                        scope.launch {
                            flow("coursepage.course") { id ->
                                Log.info("ui.coursepage", "open ${part.code} ${part.label}", id, mapOf("course" to part.code, "part" to part.label))
                            }
                        }
                        opener.open(part.id, part.title.ifBlank { part.code })
                    },
                    Modifier.animateItem().testTag("coursepage.course.${group.code}"),
                )
            }
            item("updated") { UpdatedFooter() }
        }
    }
}
