package mitaoemate.features.calendar

import androidx.compose.runtime.Composable
import mitaoemate.data.AppStore
import mitaoemate.data.PageState
import mitaoemate.data.Problem
import mitaoemate.data.ProblemKind
import mitaoemate.data.demo
import mitaoemate.data.username
import mitaoemate.ui.PageScaffold

/**
 * Calendar data source, prepared for the bridge switch on the
 * Fees/Notices pattern (`FeesPage.kt` / `NoticesPage.kt`): fictional
 * demo calendar only on the explicit demo account (standing or
 * identity, as the shell judges it — the account can name DEMO2026
 * before its standing flips); a real account gets bridge data in
 * Loading/Failed/Ready states, never the demo bundle and never the
 * legacy page record.
 *
 * Exact gap (22 Dec 2026), one step further back than the other
 * screens: there is no bridge academic-calendar record at all.
 * The closest bridge record is `ErpHolidays` / `ErpHoliday` in
 * `rust/mmate-core/src/erp_bridge.rs` (holiday title/date/day
 * only), and even it has not moved to
 * `rust/mmate-domain/src/erp_pages.rs`, has no
 * `#[cfg_attr(feature = "ffi", boltffi::data)]`, no `PageId` /
 * `PageContent` variant of its own (the existing `PageId.Calendar`
 * still carries the legacy `mitaoemate.core.AcademicCalendar`),
 * no watch row reading bridge cache envelopes, and therefore no
 * generated Kotlin type. Holidays alone cannot feed this screen:
 * the month grid, working days and events the legacy record
 * carries have no bridge source yet, and deriving them from the
 * holiday list would be invented data.
 *
 * So the seam is: [CalendarRecord] mirrors `ErpHolidays` field
 * for field — the one bridge shape that exists — and until an
 * academic-calendar bridge record plus its FFI increment land, a
 * real account gets the honest Failed state below instead of
 * demo or legacy data. When they land, only this file's real
 * branch changes: `rememberPage<...>(PageId.Calendar)` +
 * `PageScaffold` Loading/Failed/Ready + a 1:1 field copy,
 * exactly as `FeesPage` does.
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

/**
 * The real-account state until a bridge calendar record lands:
 * not wired, not retryable (a retry cannot conjure the record),
 * and never a demo calendar in its place.
 */
internal fun calendarBridgeProblem(): Problem = Problem(
    ProblemKind.UNEXPECTED,
    "Calendar isn't wired yet",
    "Your ERP calendar can't be shown in the app yet. Nothing here is demo data — check the ERP for now.",
    "calendar.bridge",
    retryable = false,
    userInitiated = false,
    scope = null,
)

@Composable
fun CalendarPage() {
    val account = AppStore.view.account
    when (calendarDataSource(account.demo, account.username)) {
        // The demo bundle is legacy-shaped, so the demo account
        // keeps the existing screen (labelled demo data on it).
        CalendarDataSource.DemoBundle -> CalendarScreen()
        CalendarDataSource.Bridge -> PageScaffold<CalendarRecord>(
            PageState.Failed(calendarBridgeProblem()),
            onRefresh = {},
            isEmpty = { false },
            empty = {},
        ) {}
    }
}

/**
 * Kotlin-side mirror of the bridge record `ErpHolidays`
 * (rust/mmate-core/src/erp_bridge.rs), field for field: holidays
 * in date order. This is not an academic calendar — see the file
 * doc for what is still missing.
 */
internal data class CalendarRecord(
    val holidays: List<CalendarHolidayRecord>,
    val fetchedAtUnix: ULong,
)

/** One holiday of [CalendarRecord] (`ErpHoliday`). */
internal data class CalendarHolidayRecord(
    val title: String,
    val date: String,
    /** Weekday only as ERP printed it; null when unprinted. */
    val day: String?,
)
