package mitaoemate.features.profile

import androidx.compose.runtime.Composable
import mitaoemate.core.ErpProfile
import mitaoemate.core.PageId
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.rememberPage
import mitaoemate.data.username
import mitaoemate.ui.PageScaffold

/**
 * Profile data source, on the Fees/Notices pattern (`FeesPage.kt` /
 * `NoticesPage.kt`): the bridge record over the page watch
 * (`rememberPage<ErpProfile>` → Rust watch row → bridge cache
 * envelope), rendered through the same record the demo bundle
 * uses. Fictional demo identity appears only on the explicit demo
 * account (standing or identity, as the shell judges it — the
 * account can name DEMO2026 before its standing flips); a real
 * account with no cached envelope yet gets the watch's honest
 * Loading/Failed state, never demo data and never the legacy page
 * record.
 *
 * Shape note: [ProfileRecord] is the bridge's redacted subset —
 * identity and enrolment only. Email, phone and the payload's
 * generic extras are dropped in Rust and do not exist here; the
 * legacy screen's contacts / parents / hostel / mentor surfaces
 * have no bridge source (mentor is its own missing record,
 * docs/DATA-LAYER-BRIDGE.md gap 3) and are not carried over as
 * blank-but-present data. The photo pattern is metadata only,
 * never a URL; absent bytes keep the initials placeholder.
 */

/** Which bundle feeds the profile screen; see the file doc. */
internal enum class ProfileDataSource { DemoBundle, Bridge }

/**
 * Demo only for the explicit demo account: Demo standing, or the
 * DEMO2026 identity (trimmed, any case) named before the standing
 * flips. A real username, and a signed-out account, are Bridge.
 */
internal fun profileDataSource(demoStanding: Boolean, username: String?): ProfileDataSource =
    if (demoStanding || username?.trim().equals("DEMO2026", ignoreCase = true)) {
        ProfileDataSource.DemoBundle
    } else {
        ProfileDataSource.Bridge
    }

@Composable
fun ProfilePage() {
    val account = AppStore.view.account
    when (profileDataSource(account.demo, account.username)) {
        ProfileDataSource.DemoBundle -> ProfileScreen(demoProfile, isDemo = true)
        ProfileDataSource.Bridge -> {
            val page = rememberPage<ErpProfile>(PageId.PROFILE)
            PageScaffold(
                page.state,
                { page.refresh("pull") },
                // ProfileScreen owns its empty state.
                isEmpty = { false },
                empty = {},
            ) { data ->
                ProfileScreen(data.toProfileRecord(), isDemo = false)
            }
        }
    }
}

/** FFI record → display record: a 1:1 field copy. */
internal fun ErpProfile.toProfileRecord(): ProfileRecord = ProfileRecord(
    name = name,
    prn = prn,
    programme = programme,
    branch = branch,
    semester = semester,
    division = division,
    batch = batch,
    displaySubtitle = displaySubtitle,
    photoPattern = photoPattern?.let { pattern ->
        ProfilePhotoPatternRecord(
            srcShape = pattern.srcShape.name,
            srcHasQuery = pattern.srcHasQuery,
            altPresent = pattern.altPresent,
            titlePresent = pattern.titlePresent,
            width = pattern.width,
            height = pattern.height,
        )
    },
    fetchedAtUnix = fetchedAtUnix,
)

/**
 * Kotlin-side mirror of the bridge record `ErpProfile`
 * (rust/mmate-domain/src/erp_pages.rs), field for field: the
 * redacted subset only, no credential or contact field exists.
 * An absent optional stays null, never invented.
 */
internal data class ProfileRecord(
    val name: String,
    /** PRN / enrolment number as printed. */
    val prn: String?,
    val programme: String?,
    val branch: String?,
    val semester: String?,
    val division: String?,
    val batch: String?,
    /** Bridge-derived `programme · branch`; null when neither printed. */
    val displaySubtitle: String?,
    /** Photo metadata only, never a URL; null keeps the initials placeholder. */
    val photoPattern: ProfilePhotoPatternRecord?,
    val fetchedAtUnix: ULong,
)

/**
 * Mirror of `ErpPhotoPattern`: shape metadata about the profile
 * photo candidate. The src itself, and any query on it, is never
 * stored here or in the bridge record.
 */
internal data class ProfilePhotoPatternRecord(
    /** `Missing` / `DataUri` / `SameOriginPath` / `AbsoluteUrl` / …, verbatim. */
    val srcShape: String,
    val srcHasQuery: Boolean,
    val altPresent: Boolean,
    val titlePresent: Boolean,
    val width: UInt?,
    val height: UInt?,
)
