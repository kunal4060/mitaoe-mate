package mitaoemate.features.exams

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.CalendarX
import com.composables.icons.lucide.Lucide
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.username
import mitaoemate.ui.AppTheme
import mitaoemate.ui.EmptyView
import mitaoemate.ui.GroupItem
import mitaoemate.ui.ListGroup
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.Space
import mitaoemate.ui.StatusChip

/**
 * Exam Time Table, the bridge record rendered as printed
 * (`ErpExamSchedule` via [ExamsRecord]): sittings in the bridge's
 * date→start order, grouped by their printed date, regular/backlog
 * counts rendered from the record, never recomputed. No venue or
 * seat is shown — the record carries none (seats live on the Admit
 * Card page) and none is invented here. [data] comes from
 * ExamsPage: the bridge record over the page watch for a real
 * account, the labelled demo bundle only on the explicit demo
 * account. The improvement-exam entry stays disabled: demo
 * unconditionally, and no FFI gateway is wired yet
 * (ImprovementExamSeam.kt).
 */
@Composable
internal fun ExamsScreen(data: ExamsRecord, isDemo: Boolean) {
    val account = AppStore.view.account
    Column(Modifier.fillMaxSize()) {
        if (isDemo) {
            DemoDataLabel(
                Modifier.padding(start = Space.sm, end = Space.sm, top = Space.xs, bottom = Space.xs),
            )
        }
        // Identity as well as standing, as DemoDataLabel judges it:
        // during sign-in the account can name the demo user before
        // its standing flips to Demo.
        ImprovementExamEntry(
            demo = account.demo || account.username.equals("DEMO2026", ignoreCase = true),
            gateway = null,
            onOpen = {},
        )
        if (data.exams.isEmpty()) {
            EmptyView(
                Lucide.CalendarX,
                "No exam schedule yet",
                Modifier.testTag("exams.empty"),
                message = "Your exam time table will appear here once ERP publishes it.",
            )
            return@Column
        }
        val byDate = data.exams.groupBy { it.date }
        LazyColumn(
            Modifier.fillMaxSize().testTag("exams.list"),
            contentPadding = PaddingValues(
                bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg,
            ),
        ) {
            item("exams.summary") {
                val parts = buildList {
                    data.semester?.takeIf { it.isNotBlank() }?.let(::add)
                    add("${data.regularCount} regular")
                    if (data.backlogCount > 0u) add("${data.backlogCount} backlog")
                }
                ListGroup(title = null) {
                    GroupItem(
                        title = "Exam time table",
                        tag = "exams.summary",
                        supporting = parts.joinToString(" · "),
                    )
                }
            }
            items(byDate.entries.toList(), key = { it.key }) { (date, sittings) ->
                ListGroup(title = date) {
                    sittings.forEachIndexed { index, exam ->
                        GroupItem(
                            title = exam.courseName?.takeIf { it.isNotBlank() } ?: exam.courseCode,
                            tag = "exams.paper.$date.$index.${exam.courseCode}",
                            supporting = listOf(exam.courseCode, exam.slotLabel)
                                .filter { it.isNotBlank() }
                                .joinToString(" · "),
                            trailing = {
                                StatusChip(
                                    label = exam.registrationKind,
                                    tone = if (exam.isBacklog) {
                                        AppTheme.tones.warning
                                    } else {
                                        AppTheme.tones.accentTone
                                    },
                                    modifier = Modifier.padding(start = 8.dp),
                                )
                            },
                        )
                    }
                }
            }
        }
    }
}
