package mitaoemate.features.calendar

import mitaoemate.core.PageId
import mitaoemate.ui.UpdatedFooter
import androidx.compose.animation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.CalendarX
import com.composables.icons.lucide.Lucide
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.launch
import mitaoemate.core.AcademicCalendar
import mitaoemate.core.CalendarDay
import mitaoemate.data.AppStore
import mitaoemate.data.Settings
import mitaoemate.data.rememberPage
import mitaoemate.data.username
import mitaoemate.observability.Log
import mitaoemate.observability.StateRegistry
import mitaoemate.observability.flow
import mitaoemate.ui.EmptyView
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.PageScaffold
import mitaoemate.ui.Radii
import mitaoemate.ui.ScrollToTopOnReselect
import mitaoemate.ui.SectionHeader
import mitaoemate.ui.Skeleton
import mitaoemate.ui.Space
import mitaoemate.ui.formatDay
import mitaoemate.data.SemesterChoice
import mitaoemate.ui.SemesterPicker

@Composable
fun CalendarScreen() {
    // Saveable like Grades/Marks, so rotation or process death keeps the
    // semester being viewed, and keyed on the account: the saveable-state
    // holder outlives sign-out, so unkeyed state would restore under the
    // next account signed in on this device. Keyed on the global selection
    // too, so a change there still resets to the default.
    val account = AppStore.view.account.username
    var viewed by rememberSaveable(account, SemesterChoice.selected) { mutableStateOf("") }
    // A restored pick can name a semester the current list no longer has
    // (account switch, ERP drift): SemesterPicker hides itself for an
    // unknown id and the page would fetch the stale semester with no way
    // back, so fall back to the selected semester once the list is known.
    // While the list is still loading the pick is kept, so it applies
    // when the list lands.
    val semesters = SemesterChoice.semesters?.items.orEmpty()
    val activeViewed = viewed.takeIf { it.isNotEmpty() && (semesters.isEmpty() || semesters.any { s -> s.id == it }) }.orEmpty()
    val page = rememberPage<AcademicCalendar>(PageId.Calendar, item = activeViewed)
    Column(Modifier.fillMaxSize()) {
        DemoDataLabel(Modifier.padding(start = Space.sm, end = Space.sm, top = Space.xs, bottom = Space.xs))
        SemesterPicker(activeViewed.ifEmpty { SemesterChoice.selected.orEmpty() }, "calendar") { id ->
            viewed = id.takeIf { it != SemesterChoice.selected }.orEmpty()
        }
        PageScaffold(
            page.state,
            { page.refresh("pull") },
            isEmpty = { cal -> cal.months.all { it.days.isEmpty() } },
            empty = {
                EmptyView(
                    Lucide.CalendarX,
                    "No calendar yet",
                    Modifier.testTag("calendar.empty"),
                    message = "ERP hasn't published this semester's calendar. Pull down to check again.",
                )
            },
            loading = { CalendarSkeleton() },
            modifier = Modifier.weight(1f),
        ) {
            // Its own state per account and semester: the shown month and day are saved (and
            // reused when the content outlives a switch), so another semester — or the next
            // account signed in on this device — would open on this one's page.
            key(account, it.semesterId) { CalendarContent(it) }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun CalendarContent(cal: AcademicCalendar) {
    // A month with no days (partial ERP parse) would crash every days.first() below;
    // drop it, and if nothing usable remains show the honest empty state instead.
    // Sorted by first day: the pager must run in calendar order even if a
    // partial parse hands the months over shuffled.
    val months = remember(cal) {
        cal.months.filter { it.days.isNotEmpty() }.sortedBy { m -> m.days.minOf { it.day } }
    }
    if (months.isEmpty()) {
        EmptyView(
            Lucide.CalendarX,
            "No calendar yet",
            Modifier.testTag("calendar.empty"),
            message = "ERP hasn't published this semester's calendar. Pull down to check again.",
        )
        return
    }
    val initial = remember(cal, months) {
        // Today in a gap between months opens on the next month to come,
        // not the last one.
        initialMonthIndex(
            // Whole calendar months, not the listed span: a partial parse
            // truncated at the head or tail must not make today in the
            // missing part look like a gap and open the next month.
            months.map { m -> fullMonthRange(m.days.minOf { it.day }).first..fullMonthRange(m.days.maxOf { it.day }).last },
            cal.today,
        )
    }
    val pager = rememberPagerState(initial) { months.size }
    // Account-keyed like the viewed semester above: saveable state
    // outlives sign-out in the activity registry.
    val account = AppStore.view.account.username
    var selected by rememberSaveable(account) { mutableStateOf<Int?>(null) }
    var how by remember { mutableStateOf("swipe") }
    val scope = rememberCoroutineScope()
    val month = months[pager.currentPage.coerceIn(months.indices)]
    // Remember the shown month itself, not only its pager index: a
    // refresh that inserts or drops a month before the one being
    // browsed (a partial parse completing) must not shift the pager
    // onto a neighbouring month.
    var shownKey by rememberSaveable(account) { mutableStateOf<String?>(null) }
    LaunchedEffect(months) {
        // A selected day a refresh removed must not linger invisibly
        // (still reported, and reappearing selected if it returns).
        if (selected != null && months.none { m -> m.days.any { it.day == selected } }) selected = null
        val shown = shownKey ?: run {
            // First composition: anchor on the month the pager opened
            // on, so a later insert before it is corrected too.
            shownKey = "${month.month}:${month.days.minOf { it.day }}"
            return@LaunchedEffect
        }
        var idx = months.indexOfFirst { "${it.month}:${it.days.minOf { d -> d.day }}" == shown }
        if (idx < 0) {
            // The shown month's earliest day moved (a partial parse
            // completing backwards) at the same refresh that inserted
            // a month before it: the exact key misses, and re-anchoring
            // on the current index would silently stay on the
            // neighbouring month. The month name alone still identifies
            // it when it is unique.
            val name = shown.substringBefore(':')
            if (months.count { it.month == name } == 1) idx = months.indexOfFirst { it.month == name }
        }
        if (idx >= 0) {
            if (idx != pager.currentPage) {
                how = "refresh"
                pager.scrollToPage(idx)
            }
        } else {
            shownKey = "${month.month}:${month.days.minOf { it.day }}"
        }
    }

    LaunchedEffect(pager, months) {
        snapshotFlow { pager.settledPage }.drop(1).collect { i ->
            val m = months.getOrNull(i) ?: return@collect
            shownKey = "${m.month}:${m.days.minOf { it.day }}"
            flow("calendar.month") { id ->
                Log.info("ui.calendar", "month ${m.month}", id, mapOf("month" to m.month, "how" to how, "events" to "${m.events.size}"))
            }
            how = "swipe"
        }
    }
    // daysLeft keyed too: a refresh that only moves it (same month rows)
    // left the registry reporting the stale count.
    LaunchedEffect(month, selected, cal.daysLeft) {
        StateRegistry.report(
            "calendar",
            mapOf(
                "semester" to cal.semesterId,
                "month" to month.month,
                "months" to months.size,
                "events" to month.events.size,
                "daysLeft" to cal.daysLeft,
                "selectedDay" to selected?.let { formatDay(it, "yyyy-MM-dd") },
            ),
        )
    }
    DisposableEffect(Unit) { onDispose { StateRegistry.remove("calendar") } }

    fun step(delta: Int) {
        // From the target page, not the current one: a quick second tap
        // while the first animation is still short of halfway must step
        // another month, not re-aim at the month already heading to.
        val target = (pager.targetPage + delta).coerceIn(months.indices)
        if (target == pager.targetPage) return
        how = "tap"
        scope.launch { pager.animateScrollToPage(target) }
    }
    fun tapDay(d: CalendarDay) {
        selected = if (selected == d.day) null else d.day
        // Captured now: reading `selected` inside the launch logged the
        // next tap's state when taps landed faster than the coroutine.
        val nowSelected = selected != null
        scope.launch {
            flow("calendar.day") { id ->
                Log.info("ui.calendar", "day ${d.date}", id, mapOf("date" to d.date, "mark" to (d.mark?.name ?: "none"), "selected" to "$nowSelected"))
            }
        }
    }

    val list = rememberLazyListState()
    val insights = Settings.current.calculatedInsights
    ScrollToTopOnReselect(list)
    LazyColumn(
        Modifier.fillMaxSize().testTag("calendar.list"),
        list,
        contentPadding = PaddingValues(
            start = Space.sm,
            top = Space.xs,
            end = Space.sm,
            bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg,
        ),
    ) {
        if (insights) item("outlook") { Outlook(cal, Modifier.padding(horizontal = Space.xs, vertical = Space.sm)) }
        item("month") { MonthCard(months, pager, cal.today, selected, ::tapDay, ::step) }
        item("events") {
            val effects = MaterialTheme.motionScheme.defaultEffectsSpec<Float>()
            // Earliest day, not first row: days need not arrive sorted, and
            // the header must name the same month MonthCard titles.
            AnimatedContent(month, Modifier.fillMaxWidth(), transitionSpec = { fadeIn(effects) togetherWith fadeOut(effects) }, contentKey = { it.days.minOf { d -> d.day } }) { m ->
                Column {
                    SectionHeader(formatDay(m.days.minOf { it.day }, "MMMM"))
                    MonthEvents(m, cal.today, Modifier.testTag("calendar.events"))
                }
            }
        }
        item("updated") { UpdatedFooter() }
    }
}

@Composable
private fun CalendarSkeleton() {
    Column(Modifier.fillMaxSize().padding(Space.sm), verticalArrangement = Arrangement.spacedBy(Space.md)) {
        Skeleton(Modifier.fillMaxWidth(), height = 96.dp, radius = Radii.xl)
        Skeleton(Modifier.fillMaxWidth(), height = 360.dp, radius = Radii.lg)
        repeat(4) { Skeleton(Modifier.fillMaxWidth(), height = 76.dp) }
    }
}
