package mitaoemate.features.profile

import androidx.compose.runtime.Composable
import mitaoemate.data.AppStore
import mitaoemate.data.PageState
import mitaoemate.data.Problem
import mitaoemate.data.ProblemKind
import mitaoemate.data.demo
import mitaoemate.data.username
import mitaoemate.ui.PageScaffold

/**
 * Profile data source, prepared for the bridge switch on the
 * Fees/Notices pattern (`FeesPage.kt` / `NoticesPage.kt`): fictional
 * demo profile only on the explicit demo account (standing or
 * identity, as the shell judges it — the account can name DEMO2026
 * before its standing flips); a real account gets bridge data in
 * Loading/Failed/Ready states, never the demo bundle and never the
 * legacy page record.
 *
 * Exact FFI gap (22 Dec 2026): the bridge record exists in Rust —
 * `ErpProfile` in `rust/mmate-core/src/erp_bridge.rs` — but unlike
 * `ErpFees` / `ErpNotices` it has not moved to
 * `rust/mmate-domain/src/erp_pages.rs`, has no
 * `#[cfg_attr(feature = "ffi", boltffi::data)]`, no `PageId` /
 * `PageContent` variant of its own (the existing `PageId.Profile`
 * still carries the legacy `mitaoemate.core.Profile`), no watch
 * row reading bridge cache envelopes, and therefore no generated
 * Kotlin type to feed `rememberPage<ErpProfile>(...)`. Its
 * `photo_pattern` field is one step further back: the nested
 * `PhotoPattern` / `PhotoSrcShape` types live in `erp-proto`, so
 * the FFI move must carry or drop them explicitly — the mirror
 * below keeps them as plain metadata, never a URL.
 *
 * Shape note for the switch: [ProfileRecord] is the bridge's
 * redacted subset — identity and enrolment only. Email, phone and
 * the payload's generic extras are dropped in Rust and do not
 * exist here; the legacy screen's contacts / parents / hostel /
 * mentor surfaces have no bridge source (mentor is its own
 * missing record, docs/DATA-LAYER-BRIDGE.md gap 3) and must not
 * be carried over as blank-but-present data.
 *
 * So the seam is: [ProfileRecord] mirrors the bridge record field
 * for field, and until the FFI increment lands a real account
 * gets the honest Failed state below instead of demo or legacy
 * data. When it lands, only this file's real branch changes:
 * `rememberPage<ErpProfile>(PageId.Profile)` + `PageScaffold`
 * Loading/Failed/Ready + a 1:1 field copy into [ProfileRecord],
 * exactly as `FeesPage` does.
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

/**
 * The real-account state until the FFI record lands: not wired,
 * not retryable (a retry cannot conjure the record), and never
 * a demo profile in its place.
 */
internal fun profileBridgeProblem(): Problem = Problem(
    ProblemKind.UNEXPECTED,
    "Profile isn't wired yet",
    "Your ERP profile can't be shown in the app yet. Nothing here is demo data — check the ERP for now.",
    "profile.bridge",
    retryable = false,
    userInitiated = false,
    scope = null,
)

@Composable
fun ProfilePage() {
    val account = AppStore.view.account
    when (profileDataSource(account.demo, account.username)) {
        // The demo bundle is legacy-shaped, so the demo account
        // keeps the existing screen (labelled demo data on it).
        ProfileDataSource.DemoBundle -> ProfileScreen()
        ProfileDataSource.Bridge -> PageScaffold<ProfileRecord>(
            PageState.Failed(profileBridgeProblem()),
            onRefresh = {},
            isEmpty = { false },
            empty = {},
        ) {}
    }
}

/**
 * Kotlin-side mirror of the bridge record `ErpProfile`
 * (rust/mmate-core/src/erp_bridge.rs), field for field: the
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
 * Mirror of `erp_proto::types::PhotoPattern`: shape metadata about
 * the profile photo candidate. The src itself, and any query on
 * it, is never stored here or in the bridge record.
 */
internal data class ProfilePhotoPatternRecord(
    /** `Missing` / `DataUri` / `SameOriginPath` / `AbsoluteUrl`, verbatim. */
    val srcShape: String,
    val srcHasQuery: Boolean,
    val altPresent: Boolean,
    val titlePresent: Boolean,
    val width: UInt?,
    val height: UInt?,
)
