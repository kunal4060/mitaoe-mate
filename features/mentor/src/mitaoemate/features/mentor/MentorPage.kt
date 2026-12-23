package mitaoemate.features.mentor

import androidx.compose.runtime.Composable
import mitaoemate.core.ErpMentor
import mitaoemate.core.PageId
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.rememberPage
import mitaoemate.data.username
import mitaoemate.ui.LocalUser
import mitaoemate.ui.PageScaffold

/**
 * Mentor data source, on the AdmitCard pattern (`AdmitCardPage.kt`):
 * the bridge record over the page watch (`rememberPage<ErpMentor>`
 * → Rust watch row → bridge cache envelope), rendered through the
 * same record the demo bundle uses. Fictional demo sections appear
 * only on the explicit demo account (identity first, as the shell
 * judges it — the account can name DEMO2026 before its standing
 * flips; any real identity named anywhere wins over a stale Demo
 * standing); a real account gets the watch's honest Loading/Failed
 * state until an envelope is cached, never demo data. A
 * synced-but-empty record (no mentor printed yet) reaches the
 * screen's own empty state.
 *
 * Read-only: the Mentor-Mentee tab is rendered as printed. No
 * messaging, cabin-hours or contact surface exists here, and field
 * values are never logged — the screen reports presence and counts
 * only.
 */

/** Which bundle feeds the mentor screen; see the file doc. */
internal enum class MentorDataSource { DemoBundle, Bridge }

/**
 * Demo only for the explicit demo account: Demo standing, or the
 * DEMO2026 identity (trimmed, any case) named before the standing
 * flips. A real identity in either slice ([username] from the
 * account, [localUser] from the shell) wins over a stale Demo
 * standing, so the fictional mentor is never shown to a real
 * student. A signed-out account is Bridge.
 */
internal fun mentorDataSource(
    demoStanding: Boolean,
    username: String?,
    localUser: String? = null,
): MentorDataSource {
    val identities = listOf(username, localUser)
        .mapNotNull { it?.trim()?.takeIf { name -> name.isNotEmpty() } }
    val demoAccount = identities.none { !it.equals(DEMO_USERNAME, ignoreCase = true) } &&
        (demoStanding || identities.any { it.equals(DEMO_USERNAME, ignoreCase = true) })
    return if (demoAccount) MentorDataSource.DemoBundle else MentorDataSource.Bridge
}

@Composable
fun MentorPage() {
    val account = AppStore.view.account
    when (mentorDataSource(account.demo, account.username, LocalUser.current)) {
        MentorDataSource.DemoBundle -> MentorScreen(demoMentor, isDemo = true)
        MentorDataSource.Bridge -> {
            val page = rememberPage<ErpMentor>(PageId.MENTOR)
            PageScaffold(
                page.state,
                { page.refresh("pull") },
                // MentorScreen owns its empty state (a synced record
                // with no mentor printed yet is the legitimate
                // not-assigned state, not an error).
                isEmpty = { false },
                empty = {},
            ) { data ->
                MentorScreen(data.toMentorRecord(), isDemo = false)
            }
        }
    }
}

/**
 * FFI record → display record: a 1:1 field copy. [ErpMentor.mentorName]
 * rides verbatim — lifted in Rust only when a field is plainly
 * labelled as the mentor's name, so an absent name stays null here,
 * never invented — and sections with their label/value fields ride
 * verbatim in printed order; nothing is renamed, dropped, filled in
 * or derived.
 */
internal fun ErpMentor.toMentorRecord(): MentorRecord = MentorRecord(
    mentorName = mentorName,
    sections = sections.map { section ->
        MentorSectionRecord(
            title = section.title,
            fields = section.fields.map { field ->
                MentorFieldRecord(label = field.label, value = field.value)
            },
        )
    },
    fetchedAtUnix = fetchedAtUnix,
)

/**
 * Kotlin-side mirror of the bridge record `ErpMentor`
 * (rust/mmate-domain/src/erp_pages.rs), field for field: the
 * Mentor-Mentee tab as generic sections, ready to render. The tab
 * exists (recon-verified), its columns do not, so no typed field
 * beyond [mentorName] exists to invent; an absent optional stays
 * null.
 */
internal data class MentorRecord(
    /** Lifted only when plainly labelled as the mentor's name; null otherwise. */
    val mentorName: String?,
    val sections: List<MentorSectionRecord>,
    /** 0 for the demo bundle: demo data was never fetched. */
    val fetchedAtUnix: ULong,
)

/** One titled block of label/value fields (`ErpDetailSection`), as printed. */
internal data class MentorSectionRecord(
    val title: String,
    val fields: List<MentorFieldRecord>,
)

/** One printed label/value field, verbatim (`ErpLabelValue`). */
internal data class MentorFieldRecord(
    val label: String,
    val value: String,
)

// The demo account's username, as AccountScreen and the shell's demo gate name it.
private const val DEMO_USERNAME = "DEMO2026"
