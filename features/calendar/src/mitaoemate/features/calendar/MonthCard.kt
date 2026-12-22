package mitaoemate.features.calendar

import androidx.compose.animation.*
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.pager.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.*
import com.composables.icons.lucide.ChevronLeft
import com.composables.icons.lucide.ChevronRight
import com.composables.icons.lucide.Lucide
import mitaoemate.core.CalendarDay
import mitaoemate.core.CalendarMonth
import mitaoemate.ui.IconAction
import mitaoemate.ui.Space
import mitaoemate.ui.Surface
import mitaoemate.ui.autoMirrored
import mitaoemate.ui.formatDay
import mitaoemate.ui.nums
import mitaoemate.ui.system.IconActionKind

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun MonthCard(
    months: List<CalendarMonth>,
    pager: PagerState,
    today: Int,
    selected: Int?,
    onDay: (CalendarDay) -> Unit,
    onStep: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    // Caller drops empty months, but months[page] below must not crash
    // if a future caller (or a shrink mid-refresh) hands over none.
    if (months.isEmpty()) return
    val motion = MaterialTheme.motionScheme
    val scheme = MaterialTheme.colorScheme
    val page = pager.currentPage.coerceIn(months.indices)
    val month = months[page]
    Surface(modifier.fillMaxWidth(), padding = PaddingValues(start = Space.sm, top = Space.sm, end = Space.sm, bottom = Space.md)) {
        Column {
            Row(Modifier.padding(start = Space.xs), verticalAlignment = Alignment.CenterVertically) {
                AnimatedContent(
                    page,
                    Modifier.weight(1f),
                    transitionSpec = {
                        val dir = if (targetState > initialState) 1 else -1
                        val slide = motion.fastSpatialSpec<IntOffset>()
                        (slideInHorizontally(slide) { it / 4 * dir } + fadeIn(motion.fastEffectsSpec())) togetherWith
                            (slideOutHorizontally(slide) { -it / 4 * dir } + fadeOut(motion.fastEffectsSpec()))
                    },
                    label = "month-title",
                ) { i ->
                    // The exiting title keeps its old page; if a refresh
                    // shrank the months under it, fall back instead of crashing.
                    val shownMonth = months.getOrNull(i) ?: month
                    // minOfOrNull: an empty-days month (the guard above
                    // only covers an empty list) crashed the title.
                    val first = shownMonth.days.minOfOrNull { it.day }
                    Text(
                        buildAnnotatedString {
                            if (first == null) {
                                append(shownMonth.month)
                            } else {
                                append(formatDay(first, "MMMM"))
                                withStyle(SpanStyle(color = scheme.onSurfaceVariant, fontWeight = FontWeight.Medium)) { append(" ${formatDay(first, "yyyy")}") }
                            }
                        },
                        Modifier.fillMaxWidth(),
                        style = MaterialTheme.typography.headlineSmallEmphasized.nums(),
                        color = scheme.onSurface,
                    )
                }
                // Enabled from the target page, matching step(): from
                // currentPage, Next stayed enabled while already
                // animating onto the last month (a no-op tap) and
                // Previous stayed disabled while leaving the first.
                val target = pager.targetPage.coerceIn(months.indices)
                Row(horizontalArrangement = Arrangement.spacedBy(3.dp)) {
                    IconAction(
                        onPress = if (target > 0) ({ onStep(-1) }) else null,
                        label = "Previous month",
                        modifier = Modifier.testTag("calendar.prev"),
                        kind = IconActionKind.Tonal,
                    ) { Icon(Lucide.ChevronLeft.autoMirrored(), null, Modifier.size(20.dp)) }
                    IconAction(
                        onPress = if (target < months.lastIndex) ({ onStep(1) }) else null,
                        label = "Next month",
                        modifier = Modifier.testTag("calendar.next"),
                        kind = IconActionKind.Tonal,
                    ) { Icon(Lucide.ChevronRight.autoMirrored(), null, Modifier.size(20.dp)) }
                }
            }
            Spacer(Modifier.height(Space.md))
            WeekdayHeader()
            val height by animateDpAsState(CELL_HEIGHT * weeksIn(month), motion.defaultSpatialSpec(), label = "grid-height")
            HorizontalPager(
                pager,
                Modifier.fillMaxWidth().height(height).clipToBounds(),
                verticalAlignment = Alignment.Top,
                flingBehavior = PagerDefaults.flingBehavior(pager, snapAnimationSpec = motion.defaultSpatialSpec()),
                // Index included: a duplicated month string from a bad parse must not
                // crash the pager with duplicate keys. getOrNull: a refresh
                // that shrank the months must not crash on a stale page
                // index either (the title above already guards this).
                key = { "$it.${months.getOrNull(it)?.month}" },
            ) { i ->
                months.getOrNull(i)?.let { m ->
                    MonthGrid(m, today, selected, onDay, Modifier.testTag("calendar.month.${m.month}"))
                }
            }
            // Last duplicate wins, matching MonthGrid's associateBy: with a
            // duplicated day in a partial parse, firstOrNull showed the
            // earlier row's label/mark under the cell that rendered (and
            // was tapped as) the later one.
            val day = month.days.lastOrNull { it.day == selected }
            AnimatedVisibility(day != null, enter = expandVertically(motion.defaultSpatialSpec()) + fadeIn(), exit = shrinkVertically(motion.fastSpatialSpec()) + fadeOut()) {
                day?.let { DayLine(it, today, Modifier.padding(top = Space.sm)) }
            }
            Spacer(Modifier.height(Space.md))
            Legend()
        }
    }
}
