package mitaoemate.features.profile

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import kotlin.coroutines.cancellation.CancellationException
import mitaoemate.core.ErpProfile
import mitaoemate.core.PageId
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.rememberPage
import mitaoemate.data.username
import mitaoemate.ui.LocalUser
import mitaoemate.ui.PageScaffold
import mitaoemate.ui.rememberApplyErpPhoto

/**
 * Profile data source, on the Fees/Notices pattern (`FeesPage.kt` /
 * `NoticesPage.kt`): the bridge record over the page watch
 * (`rememberPage<ErpProfile>` → Rust watch row → bridge cache
 * envelope), rendered through the same record the demo bundle
 * uses. Fictional demo identity appears only on the explicit demo
 * account (identity first, as the shell judges it — the account
 * can name DEMO2026 before its standing flips; any real identity
 * named anywhere wins over a stale Demo standing); a real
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
 * never a URL; the photo bytes themselves ride the separate
 * account-bound FFI fetch ([rememberErpPhoto]) into the existing
 * avatar file, and absent bytes keep the initials placeholder.
 * The demo bundle never fetches or applies a photo.
 */

/** Which bundle feeds the profile screen; see the file doc. */
internal enum class ProfileDataSource { DemoBundle, Bridge }

/**
 * Demo only for the explicit demo account: Demo standing, or the
 * DEMO2026 identity (trimmed, any case) named before the standing
 * flips. A real identity in either slice ([username] from the
 * account, [localUser] from the shell) wins over a stale Demo
 * standing, so the fictional profile is never shown to a real
 * student. Standing decides only when nobody is named (null/blank
 * is transition noise, not a real account); a signed-out account
 * is Bridge. This one judgement feeds both the data source and,
 * through the `isDemo` flag [ProfilePage] passes to
 * [ProfileScreen], the demo label — the label is never re-judged
 * from the account downstream.
 */
internal fun profileDataSource(
    demoStanding: Boolean,
    username: String?,
    localUser: String? = null,
): ProfileDataSource {
    val identities = listOf(username, localUser)
        .mapNotNull { it?.trim()?.takeIf { name -> name.isNotEmpty() } }
    val demoAccount = identities.none { !it.equals(DEMO_USERNAME, ignoreCase = true) } &&
        (demoStanding || identities.any { it.equals(DEMO_USERNAME, ignoreCase = true) })
    return if (demoAccount) ProfileDataSource.DemoBundle else ProfileDataSource.Bridge
}

private const val DEMO_USERNAME = "DEMO2026"

@Composable
fun ProfilePage() {
    val account = AppStore.view.account
    when (profileDataSource(account.demo, account.username, LocalUser.current)) {
        // Demo: labelled bundle, initials placeholder, no photo
        // fetch and no ERP photo offered in the avatar menu.
        // isDemo = true here (and false on the bridge below) is
        // what gates the demo label, so data and label share this
        // one judgement.
        ProfileDataSource.DemoBundle -> ProfileScreen(demoProfile, isDemo = true, erpPhoto = null)
        ProfileDataSource.Bridge -> {
            val page = rememberPage<ErpProfile>(PageId.PROFILE)
            // The signed-in student's own ERP photo, account-bound
            // (see ProfilePhoto.kt): shown in the avatar menu and
            // auto-applied once into an empty avatar slot, so the
            // profile shows their photo without a tap while a
            // picked photo is never overwritten. The applied
            // avatar file is the cache; sign-out deletes it.
            val erpPhoto = rememberErpPhoto(account.username, account.demo)
            val applyErpPhoto = rememberApplyErpPhoto()
            val hasAvatar = AppStore.view.settings.avatarPath != null
            // Once per account per visit: removing the photo on
            // this screen must not resurrect it behind the tap.
            var autoAppliedFor by remember { mutableStateOf<String?>(null) }
            LaunchedEffect(erpPhoto, account.username, hasAvatar) {
                val username = account.username
                if (erpPhoto != null && username != null && autoAppliedFor != username &&
                    erpPhotoAutoApplies(erpPhoto.username, username, account.demo, hasAvatar)
                ) {
                    autoAppliedFor = username
                    try {
                        applyErpPhoto(erpPhoto.base64)
                    } catch (e: CancellationException) {
                        throw e
                    } catch (_: Throwable) {
                        // Fail-soft: initials stand, menu still
                        // offers the ERP photo explicitly.
                    }
                }
            }
            PageScaffold(
                page.state,
                { page.refresh("pull") },
                // ProfileScreen owns its empty state.
                isEmpty = { false },
                empty = {},
            ) { data ->
                ProfileScreen(data.toProfileRecord(), isDemo = false, erpPhoto = erpPhoto?.base64)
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
    /** `MISSING` / `DATA_URI` / `SAME_ORIGIN_PATH` / `ABSOLUTE_URL` / …, verbatim. */
    val srcShape: String,
    val srcHasQuery: Boolean,
    val altPresent: Boolean,
    val titlePresent: Boolean,
    val width: UInt?,
    val height: UInt?,
)
