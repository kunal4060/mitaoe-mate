package mitaoemate.features.marks

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import mitaoemate.core.ErpInternalMarks
import mitaoemate.core.PageId
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.rememberPage
import mitaoemate.data.username
import mitaoemate.ui.LocalUser
import mitaoemate.ui.PageScaffold
import mitaoemate.ui.SkeletonList
import mitaoemate.ui.Space
import mitaoemate.ui.TermLoadingLine
import mitaoemate.ui.appStrings
import mitaoemate.ui.termUnknownState

/**
 * Marks data source, on the Fees/Notices pattern (`FeesPage.kt` /
 * `NoticesPage.kt`): the bridge record over the page watch
 * (`rememberPage<ErpInternalMarks>` → Rust watch row → bridge cache
 * envelope under the stored current term), rendered through the
 * same record the demo bundle uses. Fictional demo marks appear
 * only on the explicit demo account (identity first, as the shell
 * judges it — the account can name DEMO2026 before its standing
 * flips; any real identity named anywhere wins over a stale Demo
 * standing); a real account with no cached envelope yet gets
 * the watch's honest Loading/Failed state, never demo data and
 * never the legacy page record.
 *
 * Shape notes: the real Internal Marks tab prints obtained only,
 * no maximum — [MarksCourseRecord.percentOfDeclaredMax] stays null
 * until a detail popup prints maxima, and an undeclared
 * component's obtained is null, never 0. There is no theory/lab
 * field either, and none is derived from the course code.
 */

/** Which bundle feeds the marks screen; see the file doc. */
internal enum class MarksDataSource { DemoBundle, Bridge }

/**
 * Demo only for the explicit demo account: Demo standing, or the
 * DEMO2026 identity (trimmed, any case) named before the standing
 * flips. A real identity in either slice ([username] from the
 * account, [localUser] from the shell) wins over a stale Demo
 * standing, so the fictional marks are never shown to a real
 * student. Standing decides only when nobody is named (null/blank
 * is transition noise, not a real account); a signed-out account
 * is Bridge. This one judgement feeds both the data source and,
 * through the `isDemo` flag [MarksPage] passes to [MarksScreen],
 * the demo label — the label is never re-judged from the account
 * downstream.
 */
internal fun marksDataSource(
    demoStanding: Boolean,
    username: String?,
    localUser: String? = null,
): MarksDataSource {
    val identities = listOf(username, localUser)
        .mapNotNull { it?.trim()?.takeIf { name -> name.isNotEmpty() } }
    val demoAccount = identities.none { !it.equals(DEMO_USERNAME, ignoreCase = true) } &&
        (demoStanding || identities.any { it.equals(DEMO_USERNAME, ignoreCase = true) })
    return if (demoAccount) MarksDataSource.DemoBundle else MarksDataSource.Bridge
}

private const val DEMO_USERNAME = "DEMO2026"

@Composable
fun MarksPage() {
    val account = AppStore.view.account
    when (marksDataSource(account.demo, account.username, LocalUser.current)) {
        MarksDataSource.DemoBundle -> MarksScreen(demoMarks, isDemo = true)
        MarksDataSource.Bridge -> {
            val page = rememberPage<ErpInternalMarks>(PageId.MARKS)
            PageScaffold(
                // Term undiscovered degrades in place (inline retry),
                // never a choose-a-semester gate: marks open directly
                // on the ERP's current term (design TermState.kt).
                termUnknownState(page.state, appStrings),
                { page.refresh("pull") },
                // MarksScreen owns its empty state.
                isEmpty = { false },
                empty = {},
                loading = { Column { TermLoadingLine(); SkeletonList(Modifier.padding(Space.page)) } },
            ) { data ->
                MarksScreen(data.toMarksRecord(), isDemo = false)
            }
        }
    }
}

/** FFI record → display record: a 1:1 field copy. */
internal fun ErpInternalMarks.toMarksRecord(): MarksRecord = MarksRecord(
    semester = semester,
    session = session,
    courses = courses.map { course ->
        MarksCourseRecord(
            courseCode = course.courseCode,
            courseName = course.courseName,
            obtained = course.obtained,
            components = course.components.map { component ->
                MarksComponentRecord(
                    assessmentType = component.assessmentType,
                    obtained = component.obtained,
                    max = component.max,
                    isDeclared = component.isDeclared,
                )
            },
            obtainedTotal = course.obtainedTotal,
            declaredCount = course.declaredCount,
            componentCount = course.componentCount,
            percentOfDeclaredMax = course.percentOfDeclaredMax,
        )
    },
    fetchedAtUnix = fetchedAtUnix,
)

/**
 * Kotlin-side mirror of the bridge record `ErpInternalMarks`
 * (rust/mmate-domain/src/erp_pages.rs), field for field, ERP course
 * order kept. An absent optional stays null, never 0.
 */
internal data class MarksRecord(
    val semester: String?,
    val session: String?,
    val courses: List<MarksCourseRecord>,
    val fetchedAtUnix: ULong,
)

/** One course line of [MarksRecord] (`ErpInternalMarksCourse`). */
internal data class MarksCourseRecord(
    val courseCode: String,
    val courseName: String?,
    /** The tab's own printed obtained figure; null when unprinted. */
    val obtained: Float?,
    /** Present only once the detail popup has been fetched and joined. */
    val components: List<MarksComponentRecord>,
    /** Sum over declared components only; null when nothing is declared. */
    val obtainedTotal: Float?,
    val declaredCount: UInt,
    val componentCount: UInt,
    /** Withheld (null) while any declared maximum is unprinted. */
    val percentOfDeclaredMax: Float?,
)

/** One component of a course (`ErpInternalMarkComponent`). */
internal data class MarksComponentRecord(
    val assessmentType: String,
    /** Null is "not yet declared", never 0. */
    val obtained: Float?,
    val max: Float?,
    val isDeclared: Boolean,
)
