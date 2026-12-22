package mitaoemate.features.timetable

import androidx.compose.animation.Crossfade
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import com.composables.icons.lucide.CalendarX
import com.composables.icons.lucide.Lucide
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import mitaoemate.core.ClassDay
import mitaoemate.core.DayClass
import mitaoemate.core.PageId
import mitaoemate.core.Timetable
import mitaoemate.core.TimetableDay
import mitaoemate.data.Histories
import mitaoemate.data.AppCore
import mitaoemate.data.SemesterChoice
import mitaoemate.data.Settings
import mitaoemate.data.TimetableExtraData
import mitaoemate.data.TimetablePrefetch
import mitaoemate.core.TimetableViewMode
import mitaoemate.data.clockMs
import mitaoemate.data.clockShiftMin
import mitaoemate.data.istDay
import mitaoemate.data.rememberPage
import mitaoemate.data.zoneNote
import mitaoemate.observability.Log
import mitaoemate.observability.StateRegistry
import mitaoemate.observability.flow
import mitaoemate.observability.logAction
import mitaoemate.ui.EmptyView
import mitaoemate.ui.LocalOpenDetail
import mitaoemate.ui.PageScaffold
import mitaoemate.ui.Space
import mitaoemate.ui.is24Hour
import mitaoemate.ui.isoWeekday
import mitaoemate.ui.mondayOf
import mitaoemate.ui.rememberNow
import mitaoemate.data.attempt
import mitaoemate.data.orNull

@Composable
fun TimetableScreen() {
    val page = rememberPage<Timetable>(PageId.Timetable)
    PageScaffold(
        page.state,
        onRefresh = { page.refresh("user") },
        isEmpty = { it.slots.isEmpty() },
        empty = {
            // Empty replaces the content (and its demo label), so the empty
            // state carries the label itself, as FeesScreen's empty state
            // does: on the demo account this is not an ERP fact.
            Column {
                DemoDataLabel(Modifier.padding(start = Space.sm, end = Space.sm, top = Space.xs, bottom = Space.xs))
                Box(Modifier.testTag("timetable.empty")) {
                    EmptyView(
                        Lucide.CalendarX,
                        "No timetable yet",
                        // Empty slots do not prove the student is unregistered or ERP
                        // has no classes (ERP's Today's table can be empty while its
                        // Class table is filled), so say only what came back.
                        message = "No classes came back from ERP for this semester yet. Pull down to check again.",
                    )
                }
            }
        },
        modifier = Modifier.testTag("screen.timetable"),
        loading = { TimetableSkeleton() },
    ) { TimetableContent(it) }
}

@Composable
private fun TimetableContent(tt: Timetable) {
    var nowRefresh by remember { mutableIntStateOf(0) }
    val now = rememberNow(refreshKey = nowRefresh)
    val today by remember { derivedStateOf { istDay(now.value) } }
    val semester = SemesterChoice.selected
    val insights = Settings.current.calculatedInsights
    var calendars by remember { mutableIntStateOf(0) }
    var freshnessChecked by remember(tt.semesterId, today, insights) { mutableStateOf(!insights) }
    LaunchedEffect(tt.semesterId, today, insights) {
        if (!insights) {
            freshnessChecked = true
            return@LaunchedEffect
        }
        // No finally: a cancelled check (semester/day changed mid-flight) must not mark
        // the new key's freshness as checked before its own check has run.
        val core = orNull { AppCore.await() }
        if (core != null) {
            val beforeCal = withContext(Dispatchers.IO) { orNull { core.cachedCalendar("", tt.semesterId) } }?.months
            val cal = orNull { core.timetableCalendarIfOld(tt.semesterId) } == true
            val calChanged = cal && withContext(Dispatchers.IO) { orNull { core.cachedCalendar("", tt.semesterId) } }?.months != beforeCal
            val beforeExams = withContext(Dispatchers.IO) { orNull { core.cachedExams("", tt.semesterId) } }?.groups
            val exams = orNull { core.timetableExamsIfExamToday(tt.semesterId) } == true
            val examsChanged = exams && withContext(Dispatchers.IO) { orNull { core.cachedExams("", tt.semesterId) } }?.groups != beforeExams
            if (calChanged || examsChanged) calendars++
        }
        freshnessChecked = true
    }
    var histories by remember { mutableIntStateOf(0) }
    LaunchedEffect(tt.semesterId, tt.slots, semester, today, calendars, insights, freshnessChecked) {
        if (!freshnessChecked) return@LaunchedEffect
        if (insights && Settings.current.autoRefresh && Histories.sync("timetable", tt.semesterId) { c, id -> c.staleAttendanceDetails(id, mondayOf(today), TimetablePrefetch.WINDOW) } > 0) histories++
    }
    // The prefetch is keyed only by week: if the semester was picked, or the timetable
    // refreshed, after it ran, its days belong to the old slots and must not be shown
    // (or skip the first load) under the new timetable.
    val initialExtra = remember {
        if (insights) TimetablePrefetch.takeIfReady(mondayOf(today))?.takeIf { it.matches(tt, today) }
        else {
            TimetablePrefetch.clear()
            null
        }
    }
    val firstSemester = remember { tt.semesterId }
    // Keyed on the semester so a switch shows the skeleton, not the old semester's days,
    // until the new load lands; the prefetched extra only ever seeds the first semester.
    // The seed is one-shot: remember(tt.semesterId) re-runs its initializer when the student
    // switches away and back to the first semester, and re-seeding (plus re-skipping the load)
    // would resurrect the mount-time days and never refresh them.
    var initialExtraConsumed by remember { mutableStateOf(false) }
    var extra by remember(tt.semesterId) { mutableStateOf(if (tt.semesterId == firstSemester && !initialExtraConsumed) initialExtra else null) }
    var skipFirstExtraLoad by remember(tt.semesterId) { mutableStateOf(tt.semesterId == firstSemester && initialExtra != null && !initialExtraConsumed) }
    LaunchedEffect(Unit) {
        Log.info("ui.timetable", "mount", fields = mapOf("skeleton_bypassed" to "${initialExtra != null}"))
    }
    LaunchedEffect(tt.semesterId, tt.slots, today, semester, calendars, histories, insights) {
        if (skipFirstExtraLoad) {
            skipFirstExtraLoad = false
            initialExtraConsumed = true
            TimetablePrefetch.clear()
            return@LaunchedEffect
        }
        val prefetched = if (insights) TimetablePrefetch.consume(mondayOf(today))?.takeIf { it.matches(tt, today) } else null
        extra = prefetched ?: flow("timetable.days") { id -> withContext(Dispatchers.IO) { loadExtra(id, tt, today, insights) } }
    }
    val h24 = is24Hour()
    val mode = timetableViewMode()
    // One state for the screen's life (not keyed on the semester: a recreated state leaves
    // callbacks held by the pager writing to the old one); a semester switch goes back to today.
    // The selection is an absolute date, not a week/weekday pair: a pair restored after
    // process death, or held over Sunday midnight, silently re-points at a date a week
    // later instead of the day the student was looking at.
    var selectedDate by rememberSaveable { mutableIntStateOf(today) }
    var daySemester by rememberSaveable { mutableStateOf(semester) }
    LaunchedEffect(semester) {
        // A null pick is "semesters not loaded yet", not a switch: treating it as one reset a
        // restored selection to today before the real pick even arrived.
        if (semester != null && semester != daySemester) {
            if (daySemester != null) selectedDate = today
            daySemester = semester
        }
    }
    // A restored/held-over date before this week's window is no longer reachable; land on today.
    LaunchedEffect(today) {
        if (selectedDate < mondayOf(today)) selectedDate = today
    }
    val shownDate = if (selectedDate < mondayOf(today)) today else selectedDate
    // Keyed on the semester: an open sheet must not keep showing the old semester's class
    // (with the new semester's attendance matched onto it) after a switch.
    var sheet by remember(tt.semesterId) { mutableStateOf<DayClass?>(null) }
    val scope = rememberCoroutineScope()
    val ext = extra ?: return TimetableSkeleton()
    // Clamp the selection into the loaded window: a date restored after
    // process death (or held over a clock move) can sit past the window,
    // and AgendaView coercing only the week left the weekday pointing at
    // a different date than the week actually shown.
    val windowDays = ((ext.days.size / 7) * 7).coerceAtLeast(1)
    val clampedDate = shownDate.coerceIn(
        mondayOf(today),
        (mondayOf(today).toLong() + windowDays - 1).coerceAtMost(Int.MAX_VALUE.toLong()).toInt(),
    )
    val selectedWeek = (clampedDate - mondayOf(today)) / 7
    val selectedDay = isoWeekday(clampedDate)

    // sheet/semester/slots are read below, so they are keys too: opening a class
    // otherwise left the registry reporting no sheet until the day or view changed.
    LaunchedEffect(mode, selectedDay, selectedWeek, ext, sheet, tt.semesterId, tt.slots.size) {
        StateRegistry.report(
            "timetable",
            mapOf(
                "view" to mode.name.lowercase(),
                "selectedDay" to selectedDay,
                "selectedWeek" to selectedWeek,
                "semester" to tt.semesterId,
                "slots" to tt.slots.size,
                "attendanceCourses" to ext.attendance.size,
                "zoneNote" to (zoneNote(now.value) != null),
                "sheet" to sheet?.let { classTag(it.slot) },
            ),
        )
    }
    DisposableEffect(Unit) { onDispose { StateRegistry.remove("timetable") } }

    fun select(week: Int, day: Int, how: String) {
        selectedDate = (mondayOf(today).toLong() + week * 7L + day - 1)
            .coerceIn(Int.MIN_VALUE.toLong(), Int.MAX_VALUE.toLong()).toInt()
        scope.logAction("timetable.day", "ui.timetable", "week $week day $day", mapOf("week" to "$week", "day" to "$day", "how" to how))
    }
    fun open(c: DayClass, from: String) {
        sheet = c
        scope.launch {
            flow("timetable.class") { id ->
                Log.info("ui.timetable", "open class", id, mapOf("code" to c.slot.code, "tag" to classTag(c.slot), "from" to from, "attendance" to "${ext.attendance.forSlot(c.slot) != null}"))
            }
        }
    }

    Column(Modifier.fillMaxSize()) {
        DemoDataLabel(Modifier.padding(start = Space.sm, end = Space.sm, top = Space.xs, bottom = Space.xs))
        Crossfade(mode, Modifier.weight(1f), label = "timetable-view") { m ->
            if (m == TimetableViewMode.AGENDA) {
                AgendaView(
                    ext.days,
                    ext.attendance,
                    selectedWeek,
                    selectedDay,
                    ::select,
                    ::open,
                    now,
                    h24,
                    Modifier.testTag("timetable.agenda"),
                    onBoundary = { nowRefresh++ },
                )
            } else {
                val classDays = remember(tt.slots) { tt.slots.map { it.day + 1 }.distinct().sorted() }
                WeeklyGrid(
                    classDays,
                    tt.slots,
                    window = ext.days,
                    now = now,
                    h24 = h24,
                    // The grid hands over the class as it falls on the displayed date; looking
                    // it up by weekday here would find the first week's, not the shown one.
                    onOpen = { c -> open(c, "weekly") },
                    modifier = Modifier.testTag("timetable.weekly"),
                )
            }
        }
    }
    val openDetail = LocalOpenDetail.current
    sheet?.let { c ->
        val labFat = c.state == ClassDay.LAB_FAT
        ClassSheet(
            c.slot,
            if (!insights || labFat) null else ext.attendance.forSlot(c.slot),
            labFat,
            h24,
            showAttendance = insights,
            onDismiss = { sheet = null },
            onOpenAttendance = { record ->
                sheet = null
                scope.logAction("timetable.attendance", "ui.timetable", "open attendance ${record.key}", mapOf("course" to record.key))
                openDetail.open("attendance", record.key, record.name.ifBlank { record.code })
            },
        )
    }
}

/**
 * Whether prefetched days still belong to [tt]: same window, and every class in them is
 * one of its slots (a shifted day's classes are another weekday's template slots, so they
 * are in the set too). A mismatch only costs the prefetch — the caller loads fresh.
 */
private fun TimetableExtraData.matches(tt: Timetable, today: Int): Boolean {
    if (!days.isWindow(mondayOf(today))) return false
    // All-empty days match any timetable vacuously, which would seed the
    // screen with another semester's attendance and skip the fresh load;
    // rejecting them only costs the prefetch.
    if (days.none { it.classes.isNotEmpty() }) return false
    val slots = tt.slots.toSet()
    return days.all { day -> day.classes.all { it.slot in slots } }
}

/**
 * Whether [this] is the window the agenda contracts for: at least
 * [TimetablePrefetch.MIN_DAYS] consecutive days starting at [from].
 * AgendaView indexes days by offset from the first day while the screen
 * converts selections from this week's Monday, so a shifted or gapped
 * window silently pointed taps and swipes at the wrong dates.
 */
private fun List<TimetableDay>.isWindow(from: Int): Boolean =
    size >= TimetablePrefetch.MIN_DAYS &&
        withIndex().all { (i, day) -> day.day.toLong() == from.toLong() + i }

private suspend fun loadExtra(flow: String, tt: Timetable, today: Int, insights: Boolean): TimetableExtraData {
    val from = mondayOf(today)
    fun bareDays() = (0 until TimetablePrefetch.WINDOW).map { i ->
        val d = from + i
        TimetableDay(d, tt.slots.filter { it.day + 1 == isoWeekday(d) }.sortedWith(compareBy({ it.start }, { it.end })).map { DayClass(it, ClassDay.HELD, false, null) }, null, null, false, false, true, false, emptyList(), 0, null)
    }
    if (!insights) return TimetableExtraData(bareDays(), emptyList())
    val core = orNull { AppCore.await() } ?: return TimetableExtraData(bareDays(), emptyList())
    val days = try {
        attempt {
            core.timetableDays(flow, from, TimetablePrefetch.WINDOW).takeIf { it.isWindow(from) } ?: error("only some days")
        }.getOrElse { e ->
            Log.warn("ui.timetable", "agenda days unavailable, timetable only: ${e::class.simpleName}", flow)
            bareDays()
        }
    } catch (e: CancellationException) {
        throw e
    } catch (e: Throwable) {
        // attempt() catches only Exception: a native Error from the core
        // escaped and killed the screen instead of falling back to the
        // bare timetable, as the prefetch's outer catch already allows.
        Log.warn("ui.timetable", "agenda days unavailable, timetable only: ${e::class.simpleName}", flow)
        bareDays()
    }
    val attendance = try {
        core.cachedAttendance(flow)?.courses.orEmpty()
    } catch (e: CancellationException) {
        throw e
    } catch (e: Throwable) {
        // Throwable, not Exception: a native Error reading the optional
        // attendance must not discard the days already loaded.
        Log.warn("ui.timetable", "attendance cache unreadable: ${e::class.simpleName}", flow)
        emptyList()
    }
    Log.info(
        "ui.timetable",
        "days",
        flow,
        mapOf(
            "from" to "$from",
            "days" to "${days.size}",
            "today_classes" to "${days.getOrNull(today - from)?.let(::meeting)?.size ?: 0}",
            "attendance" to "${attendance.size}",
            "zone_note" to "${zoneNote(clockMs()) != null}",
            "clock_shift_min" to "$clockShiftMin",
        ),
    )
    return TimetableExtraData(days, attendance)
}
