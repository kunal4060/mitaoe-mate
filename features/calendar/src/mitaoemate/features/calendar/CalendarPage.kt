package mitaoemate.features.calendar

import androidx.compose.runtime.Composable
import mitaoemate.core.ErpAcademicCalendar
import mitaoemate.core.ErpCalendarEventKind
import mitaoemate.core.PageId
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.rememberPage
import mitaoemate.data.username
import mitaoemate.ui.PageScaffold

/**
 * Calendar data source, on the Fees/Notices pattern (`FeesPage.kt` /
 * `NoticesPage.kt`): the light clean academic calendar over the page
 * watch (`rememberPage<ErpAcademicCalendar>` -> Rust watch row ->
 * holidays + exam-schedule bridge envelopes merged at read),
 * rendered through the same record the demo bundle uses. Fictional
 * demo events appear only on the explicit demo account (standing or
 * identity, as the shell judges it — the account can name DEMO2026
 * before its standing flips); a real account with no cached
 * envelope yet gets the watch's honest Loading/Failed state, never
 * demo data and never the legacy page record.
 *
 * Shape notes: the record is holidays and exam sittings only. It
 * carries no months grid, no working-day count, no days-left and no
 * semester start/end — the clean ERP sources print none of those,
 * and none is invented here or in Rust.
 */

/** Which bundle feeds the calendar screen; see the file doc. */
internal enum class CalendarDataSource { DemoBundle, Bridge }

/**
 * Demo only for the explicit demo account: Demo standing, or the
 * DEMO2026 identity (trimmed, any case) named before the standing
 * flips. A real username, and a signed-out account, are Bridge.
 */
internal fun calendarDataSource(demoStanding: Boolean, username: String?): CalendarDataSource =
    if (demoStanding || username?.trim().equals("DEMO2026", ignoreCase = true)) {
        CalendarDataSource.DemoBundle
    } else {
        CalendarDataSource.Bridge
    }

@Composable
fun CalendarPage() {
    val account = AppStore.view.account
    when (calendarDataSource(account.demo, account.username)) {
        CalendarDataSource.DemoBundle -> CalendarScreen(demoCalendar, isDemo = true)
        CalendarDataSource.Bridge -> {
            val page = rememberPage<ErpAcademicCalendar>(PageId.CALENDAR)
            PageScaffold(
                page.state,
                { page.refresh("pull") },
                // CalendarScreen owns its empty state.
                isEmpty = { false },
                empty = {},
            ) { data ->
                CalendarScreen(data.toCalendarRecord(), isDemo = false)
            }
        }
    }
}

/** FFI record -> display record: a 1:1 field copy. */
internal fun ErpAcademicCalendar.toCalendarRecord(): CalendarRecord = CalendarRecord(
    events = events.map { event ->
        CalendarEventRecord(
            date = event.date,
            kind = when (event.kind) {
                ErpCalendarEventKind.HOLIDAY -> CalendarEventKindRecord.Holiday
                ErpCalendarEventKind.EXAM -> CalendarEventKindRecord.Exam
            },
            title = event.title,
            subtitle = event.subtitle,
            startMin = event.startMin,
            endMin = event.endMin,
        )
    },
    holidayCount = holidayCount,
    examCount = examCount,
    fetchedAtUnix = fetchedAtUnix,
)

/**
 * Kotlin-side mirror of the bridge record `ErpAcademicCalendar`
 * (rust/mmate-domain/src/erp_pages.rs), field for field: holidays
 * and exam sittings merged in date order by Rust, with its counts
 * rendered, never recomputed. No semester scaffolding exists in
 * the shape to render.
 */
internal data class CalendarRecord(
    val events: List<CalendarEventRecord>,
    val holidayCount: UInt,
    val examCount: UInt,
    val fetchedAtUnix: ULong,
)

/** One event of [CalendarRecord] (`ErpCalendarEvent`). */
internal data class CalendarEventRecord(
    /** ISO date when the source printed one, else its raw text. */
    val date: String,
    val kind: CalendarEventKindRecord,
    val title: String,
    /** Printed weekday (holiday) or code/slot/kind line (exam). */
    val subtitle: String?,
    /** Sitting minutes from midnight; null for a holiday. */
    val startMin: UShort?,
    val endMin: UShort?,
)

/** What one calendar event is (`ErpCalendarEventKind`). */
internal enum class CalendarEventKindRecord { Holiday, Exam }
