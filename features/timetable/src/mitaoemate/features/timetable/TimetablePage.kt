package mitaoemate.features.timetable

import androidx.compose.foundation.layout.Column
import androidx.compose.runtime.Composable
import mitaoemate.core.ErpTimetable
import mitaoemate.core.PageId
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.rememberPage
import mitaoemate.data.username
import mitaoemate.ui.LocalUser
import mitaoemate.ui.PageScaffold
import mitaoemate.ui.TermLoadingLine
import mitaoemate.ui.appStrings
import mitaoemate.ui.termUnknownState

/**
 * Timetable data source: the bridge record over the page watch
 * (`rememberPage<ErpTimetable>` → Rust watch row → bridge cache
 * envelope under the stored current term), rendered through the
 * 1:1 adapter below — the Fees/Notices pattern. The explicit demo
 * account (identity first, as the shell judges it — the account
 * can name DEMO2026 before its standing flips, and any real
 * identity named anywhere wins over a stale Demo standing) reads its
 * seeded demo-namespace envelope through the same watch, labelled
 * demo data on screen; a real account with no cached envelope yet
 * gets the watch's honest Loading/Failed state, never demo classes
 * and never the legacy page record.
 *
 * Shape note: the ERP timetable is slot + course code only — the
 * bridge record has no faculty/room fields to invent, and
 * [TimetableSlotRecord.courseName] stays null until the Course
 * Registered join fills it. The agenda surfaces render with those
 * fields blank/absent, never filled in.
 */
@Composable
fun TimetablePage() {
    val account = AppStore.view.account
    val demoAccount = timetableDataSource(account.demo, account.username, LocalUser.current) ==
        TimetableDataSource.DemoBundle
    val page = rememberPage<ErpTimetable>(PageId.TIMETABLE)
    PageScaffold(
        // Term undiscovered degrades in place (inline retry), never a
        // choose-a-semester gate: the ERP prints the current term and
        // this fetch reads it (design TermState.kt).
        termUnknownState(page.state, appStrings),
        { page.refresh("pull") },
        // TimetableScreen owns its empty state (empty slots are
        // legitimate ERP data, and the demo label rides along).
        isEmpty = { false },
        empty = {},
        // Timetable-geometry skeleton, not the generic 16dp list:
        // WeekStrip, DayHeading/DayBar and the 28dp-radius hero.
        loading = { Column { TermLoadingLine(); TimetableSkeleton() } },
    ) { data ->
        TimetableScreen(data.toTimetableRecord(), demo = demoAccount)
    }
}

/** Which bundle feeds the timetable screen; see the file doc. */
internal enum class TimetableDataSource { DemoBundle, Bridge }

/**
 * Demo only for the explicit demo account: Demo standing, or the
 * DEMO2026 identity (trimmed, any case) named before the standing
 * flips. A real identity in either slice ([username] from the
 * account, [localUser] from the shell) wins over a stale Demo
 * standing, so fictional classes are never labelled (or shown) as
 * a real student's. Standing decides only when nobody is named
 * (null/blank is transition noise, not a real account); a
 * signed-out account is Bridge. Both read the watch; this one
 * judgement is what drives the demo label on screen, in the class
 * sheet, and in the PDF export.
 */
internal fun timetableDataSource(
    demoStanding: Boolean,
    username: String?,
    localUser: String? = null,
): TimetableDataSource {
    val identities = listOf(username, localUser)
        .mapNotNull { it?.trim()?.takeIf { name -> name.isNotEmpty() } }
    val demoAccount = identities.none { !it.equals(DEMO_USERNAME, ignoreCase = true) } &&
        (demoStanding || identities.any { it.equals(DEMO_USERNAME, ignoreCase = true) })
    return if (demoAccount) TimetableDataSource.DemoBundle else TimetableDataSource.Bridge
}

private const val DEMO_USERNAME = "DEMO2026"

/** FFI record → display record: a 1:1 field copy, absent stays absent. */
internal fun ErpTimetable.toTimetableRecord(): TimetableRecord = TimetableRecord(
    semester = semester,
    session = session,
    slots = slots.map { slot ->
        TimetableSlotRecord(
            weekday = slot.weekday,
            slotLabel = slot.slotLabel,
            startMin = slot.startMin,
            endMin = slot.endMin,
            courseCode = slot.courseCode,
            courseName = slot.courseName,
        )
    },
    fetchedAtUnix = fetchedAtUnix,
)

/**
 * Kotlin-side mirror of the bridge record `ErpTimetable`
 * (rust/mmate-domain/src/erp_pages.rs), field for field: slots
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
