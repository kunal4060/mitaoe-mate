package mitaoemate.features.marks

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import com.composables.icons.lucide.ClipboardList
import com.composables.icons.lucide.Lucide
import kotlinx.coroutines.launch
import mitaoemate.data.AppStore
import mitaoemate.data.Settings
import mitaoemate.data.username
import mitaoemate.observability.Log
import mitaoemate.observability.StateRegistry
import mitaoemate.observability.flow
import mitaoemate.ui.EmptyView
import mitaoemate.ui.InsightsHint
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.ScrollToTopOnReselect
import mitaoemate.ui.Space
import mitaoemate.ui.UpdatedFooter

/**
 * Internal Marks, the bridge record rendered as printed
 * (`ErpInternalMarks` via [MarksRecord]): courses in ERP order,
 * obtained totals and percents rendered from the record, never
 * recomputed. The tab prints obtained only, so a percent appears
 * only once a detail popup has printed maxima. [data] comes from
 * MarksPage: the bridge record over the page watch for a real
 * account, the labelled demo bundle only on the explicit demo
 * account.
 */
@Composable
internal fun MarksScreen(data: MarksRecord, isDemo: Boolean) {
    // Expansion is keyed to the account (the saveable-state holder
    // outlives sign-out, so unkeyed state would restore the previous
    // account's expanded course codes under the next sign-in).
    val account = AppStore.view.account.username
    var expanded by rememberSaveable(account) { mutableStateOf(listOf<String>()) }
    val scope = rememberCoroutineScope()
    Column(Modifier.fillMaxSize()) {
        if (isDemo) {
            DemoDataLabel(
                Modifier.padding(start = Space.sm, end = Space.sm, top = Space.xs, bottom = Space.xs),
            )
        }
        if (data.courses.isEmpty()) {
            EmptyView(
                Lucide.ClipboardList,
                "No marks yet",
                Modifier.testTag("marks.empty"),
                message = "Your internal marks will appear here once ERP publishes them.",
            )
            return@Column
        }
        val listState = rememberLazyListState()
        ScrollToTopOnReselect(listState)
        LaunchedEffect(data, expanded) {
            StateRegistry.report(
                "ui.marks",
                mapOf(
                    "courses" to data.courses.size,
                    "components" to data.courses.sumOf { it.components.size },
                    "declared" to data.courses.count { it.declaredCount > 0u },
                    "expanded" to expanded,
                ),
            )
        }
        LazyColumn(
            Modifier.fillMaxSize().testTag("marks.list"),
            listState,
            contentPadding = PaddingValues(
                start = Space.sm,
                top = Space.xs,
                end = Space.sm,
                bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg,
            ),
            verticalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(Space.md),
        ) {
            // Occurrence-suffixed keys: the ERP can list one course
            // code twice (theory + practical), and duplicate
            // LazyColumn keys crash the list outright. Unique keys
            // keep their identity; repeats are told apart by
            // listing order.
            val seen = mutableMapOf<String, Int>()
            val keys = data.courses.map { course ->
                val occurrence = seen[course.courseCode] ?: 0
                seen[course.courseCode] = occurrence + 1
                if (occurrence == 0) course.courseCode else "${course.courseCode}#$occurrence"
            }
            itemsIndexed(data.courses, key = { i, _ -> keys[i] }) { _, course ->
                MarksCard(
                    course,
                    course.courseCode in expanded,
                    onToggle = {
                        val open = course.courseCode !in expanded
                        expanded =
                            if (open) expanded + course.courseCode else expanded - course.courseCode
                        scope.launch {
                            flow("marks.${if (open) "expand" else "collapse"}") { id ->
                                Log.info(
                                    "ui.marks",
                                    "${if (open) "expand" else "collapse"} ${course.courseCode}",
                                    id,
                                    mapOf(
                                        "course" to course.courseCode,
                                        "components" to "${course.components.size}",
                                        "band" to course.displayBand.name,
                                    ),
                                )
                            }
                        }
                    },
                    Modifier.animateItem(),
                )
            }
            if (!Settings.current.calculatedInsights) {
                item("insights.hint") { InsightsHint(Modifier.animateItem()) }
            }
            item("updated") { UpdatedFooter() }
        }
    }
}
