package mitaoemate.features.calendar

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
import mitaoemate.ui.AppTheme
import mitaoemate.ui.EmptyView
import mitaoemate.ui.GroupItem
import mitaoemate.ui.ListGroup
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.Space
import mitaoemate.ui.StatusChip

/**
 * Academic calendar, the light clean record rendered as merged
 * (`ErpAcademicCalendar` via [CalendarRecord]): holidays and exam
 * sittings in the bridge's date order, grouped by their printed
 * date, counts rendered from the record, never recomputed. There
 * is no month grid, working-day count, days-left or semester
 * start/end to show — the record carries none, because the clean
 * ERP sources print none and none is invented here. [data] comes
 * from CalendarPage: the bridge record over the page watch for a
 * real account, the labelled demo bundle only on the explicit demo
 * account.
 */
@Composable
internal fun CalendarScreen(data: CalendarRecord, isDemo: Boolean) {
    Column(Modifier.fillMaxSize()) {
        if (isDemo) {
            DemoDataLabel(
                Modifier.padding(start = Space.sm, end = Space.sm, top = Space.xs, bottom = Space.xs),
            )
        }
        if (data.events.isEmpty()) {
            EmptyView(
                Lucide.CalendarX,
                "No calendar yet",
                Modifier.testTag("calendar.empty"),
                message = "Holidays and exam sittings will appear here once ERP publishes them.",
            )
            return@Column
        }
        val byDate = data.events.groupBy { it.date }
        LazyColumn(
            Modifier.fillMaxSize().testTag("calendar.list"),
            contentPadding = PaddingValues(
                bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg,
            ),
        ) {
            item("calendar.summary") {
                val parts = buildList {
                    add("${data.holidayCount} ${if (data.holidayCount == 1u) "holiday" else "holidays"}")
                    add("${data.examCount} ${if (data.examCount == 1u) "exam" else "exams"}")
                }
                ListGroup(title = null) {
                    GroupItem(
                        title = "Academic calendar",
                        tag = "calendar.summary",
                        supporting = parts.joinToString(" · "),
                    )
                }
            }
            items(byDate.entries.toList(), key = { it.key }) { (date, events) ->
                ListGroup(title = date) {
                    events.forEachIndexed { index, event ->
                        GroupItem(
                            title = event.title.ifBlank {
                                when (event.kind) {
                                    CalendarEventKindRecord.Holiday -> "Holiday"
                                    CalendarEventKindRecord.Exam -> "Exam"
                                }
                            },
                            tag = "calendar.event.$date.$index",
                            supporting = event.subtitle,
                            trailing = {
                                StatusChip(
                                    label = when (event.kind) {
                                        CalendarEventKindRecord.Holiday -> "Holiday"
                                        CalendarEventKindRecord.Exam -> "Exam"
                                    },
                                    tone = when (event.kind) {
                                        CalendarEventKindRecord.Holiday -> AppTheme.tones.success
                                        CalendarEventKindRecord.Exam -> AppTheme.tones.accentTone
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
