package mitaoemate.features.timetable

import androidx.compose.runtime.Composable
import mitaoemate.data.AppStore
import mitaoemate.data.PageState
import mitaoemate.data.Problem
import mitaoemate.data.ProblemKind
import mitaoemate.data.demo
import mitaoemate.data.username
import mitaoemate.ui.PageScaffold

/**
 * Timetable data source, prepared for the bridge switch on the
 * Fees/Notices pattern (`FeesPage.kt` / `NoticesPage.kt`): fictional
 * demo classes only on the explicit demo account (standing or
 * identity, as the shell judges it — the account can name DEMO2026
 * before its standing flips); a real account gets bridge data in
 * Loading/Failed/Ready states, never the demo bundle and never the
 * legacy page record.
 *
 * Exact FFI gap (22 Dec 2026): the bridge record exists in Rust —
 * `ErpTimetable` / `ErpTimetableSlot` in
 * `rust/mmate-core/src/erp_bridge.rs` — but unlike `ErpFees` /
 * `ErpNotices` it has not moved to
 * `rust/mmate-domain/src/erp_pages.rs`, has no
 * `#[cfg_attr(feature = "ffi", boltffi::data)]`, no `PageId` /
 * `PageContent` variant of its own (the existing
 * `PageId.Timetable` still carries the legacy
 * `mitaoemate.core.Timetable`), no watch row reading bridge cache
 * envelopes, and therefore no generated Kotlin type to feed
 * `rememberPage<ErpTimetable>(...)`.
 *
 * Shape note for the switch: the ERP timetable is slot + course
 * code only — the bridge record has no faculty/room fields to
 * invent, and [TimetableSlotRecord.courseName] stays null until
 * the Course Registered join fills it. The legacy screen's room /
 * faculty surfaces have no bridge source and must not be carried
 * over as blank-but-present data.
 *
 * So the seam is: [TimetableRecord] mirrors the bridge record
 * field for field, and until the FFI increment lands a real
 * account gets the honest Failed state below instead of demo or
 * legacy data. When it lands, only this file's real branch
 * changes: `rememberPage<ErpTimetable>(PageId.Timetable)` +
 * `PageScaffold` Loading/Failed/Ready + a 1:1 field copy into
 * [TimetableRecord], exactly as `FeesPage` does.
 */

/** Which bundle feeds the timetable screen; see the file doc. */
internal enum class TimetableDataSource { DemoBundle, Bridge }

/**
 * Demo only for the explicit demo account: Demo standing, or the
 * DEMO2026 identity (trimmed, any case) named before the standing
 * flips. A real username, and a signed-out account, are Bridge.
 */
internal fun timetableDataSource(demoStanding: Boolean, username: String?): TimetableDataSource =
    if (demoStanding || username?.trim().equals("DEMO2026", ignoreCase = true)) {
        TimetableDataSource.DemoBundle
    } else {
        TimetableDataSource.Bridge
    }

/**
 * The real-account state until the FFI record lands: not wired,
 * not retryable (a retry cannot conjure the record), and never
 * demo classes in its place.
 */
internal fun timetableBridgeProblem(): Problem = Problem(
    ProblemKind.UNEXPECTED,
    "Timetable isn't wired yet",
    "Your ERP timetable can't be shown in the app yet. Nothing here is demo data — check the ERP for now.",
    "timetable.bridge",
    retryable = false,
    userInitiated = false,
    scope = null,
)

@Composable
fun TimetablePage() {
    val account = AppStore.view.account
    when (timetableDataSource(account.demo, account.username)) {
        // The demo bundle is legacy-shaped, so the demo account
        // keeps the existing screen (labelled demo data on it).
        TimetableDataSource.DemoBundle -> TimetableScreen()
        TimetableDataSource.Bridge -> PageScaffold<TimetableRecord>(
            PageState.Failed(timetableBridgeProblem()),
            onRefresh = {},
            isEmpty = { false },
            empty = {},
        ) {}
    }
}

/**
 * Kotlin-side mirror of the bridge record `ErpTimetable`
 * (rust/mmate-core/src/erp_bridge.rs), field for field: slots
 * ordered Mon→Sun then start time by the bridge. Empty [slots] is
 * legitimate ERP data, not an error.
 */
internal data class TimetableRecord(
    val semester: String?,
    val session: String?,
    val slots: List<TimetableSlotRecord>,
    val fetchedAtUnix: ULong,
)

/** One weekly slot of [TimetableRecord] (`ErpTimetableSlot`). */
internal data class TimetableSlotRecord(
    /** `Mon` … `Sun`, as the bridge labels it. */
    val weekday: String,
    val slotLabel: String,
    /** Minutes from midnight; null when the slot label carries no time. */
    val startMin: UShort?,
    val endMin: UShort?,
    val courseCode: String,
    /** Null until the Course Registered join fills it; never guessed. */
    val courseName: String?,
)
