package mitaoemate.features.coursepage

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.BookX
import com.composables.icons.lucide.Lucide
import kotlinx.coroutines.launch
import mitaoemate.core.CoursePage
import mitaoemate.core.PageId
import mitaoemate.data.AppStore
import mitaoemate.data.demo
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
import mitaoemate.ui.showToast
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
        // Empty replaces the content (and its demo label), so the empty state
        // carries the label itself: on the demo account "no courses" is not
        // an ERP fact (as in AttendanceScreen's empty state).
        empty = {
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                DemoDataLabel(Modifier.padding(start = Space.sm, end = Space.sm, top = Space.xs, bottom = Space.xs))
                EmptyView(Lucide.BookX, "No courses this semester", Modifier.testTag("coursepage.empty"))
            }
        },
        loading = { SkeletonList(Modifier.padding(Space.sm), count = 6, height = 116.dp) },
    ) { data ->
        // Once per data, not inside the LazyColumn DSL below (that block
        // re-runs on every recomposition of the list).
        val groupKeys = remember(data.groups) { occurrenceKeys(data.groups.map { it.code }) }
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
            // Only for the demo account: an always-present item that renders nothing
            // still takes its spacedBy gap, leaving a blank slot for real accounts.
            if (AppStore.view.account.demo) item("demo_label") { DemoDataLabel() }
            // Not keyed by code alone: blank-coded courses are each their own
            // group, so several groups can share the empty code and a duplicate
            // LazyColumn key crashes composition.
            itemsIndexed(data.groups, key = { i, _ -> groupKeys[i] }) { _, group ->
                CourseCard(
                    group,
                    onOpen = { part ->
                        // DetailOpener refuses a blank item id, so a drifted
                        // row with no id was a dead tap with no word why.
                        if (part.id.isBlank()) {
                            showToast("Couldn't open this course", "ERP didn't give it an id to open.")
                        } else {
                            scope.launch {
                                flow("coursepage.course") { id ->
                                    Log.info("ui.coursepage", "open ${part.code} ${part.label}", id, mapOf("course" to part.code, "part" to part.label))
                                }
                            }
                            opener.open(part.id, part.title.ifBlank { part.code })
                        }
                    },
                    Modifier.animateItem().testTag("coursepage.course.${group.code}"),
                )
            }
            item("updated") { UpdatedFooter() }
        }
    }
}
