package mitaoemate.features.profile

import com.composables.icons.lucide.Users
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import com.composables.icons.lucide.CircleUser
import com.composables.icons.lucide.Lucide
import kotlinx.coroutines.launch
import mitaoemate.core.PageActivity
import mitaoemate.core.PageId
import mitaoemate.core.Profile
import mitaoemate.data.AppStore
import mitaoemate.data.PageState
import mitaoemate.data.username
import mitaoemate.data.rememberPage
import mitaoemate.observability.Log
import mitaoemate.observability.StateRegistry
import mitaoemate.observability.flow
import mitaoemate.observability.logAction
import mitaoemate.ui.ConnectedChoice
import mitaoemate.ui.EmptyView
import mitaoemate.ui.PageScaffold
import mitaoemate.ui.Space
import mitaoemate.ui.rememberApplyErpPhoto
import mitaoemate.ui.rememberSyncedPager

private enum class Tab { Profile, Mentor }

@Composable
fun ProfileScreen() {
    val page = rememberPage<Profile>(PageId.Profile)
    // Auto-apply runs only on a landed sync (Ready + Idle), not on a cached
    // page still refreshing or a stale one whose refresh failed.
    val synced = (page.state as? PageState.Ready)?.activity == PageActivity.Idle
    val scope = rememberCoroutineScope()
    // Keyed on the account: a Mentor tab left open for one student must
    // not greet the next account signed in under this composition.
    var tab by rememberSaveable(AppStore.view.account.username) { mutableStateOf(Tab.Profile) }
    PageScaffold(
        page.state,
        { page.refresh("pull") },
        // Only a profile with nothing at all is empty: a partial ERP response
        // (contacts/details/mentor present, name and registration blank) must
        // still show what arrived instead of hiding it behind "No profile yet".
        isEmpty = {
            // Judged on what ProfileTab/MentorTab would actually draw, not
            // raw list presence: a shell of blank contacts, a hollow parent
            // or an empty mentor record used to suppress this state and
            // show a blank hero with two empty tabs instead.
            it.name.isBlank() && it.registrationNumber.isBlank() && it.program.isBlank() &&
                it.school.isBlank() &&
                it.hostel?.let { h -> h.title.isNotBlank() || !h.line.isNullOrBlank() } != true &&
                it.contacts.none { c -> c.value.isNotBlank() } &&
                it.addresses.none { a -> a.text.isNotBlank() } &&
                it.parents.none { p ->
                    !p.name.isNullOrBlank() || !p.occupation.isNullOrBlank() ||
                        p.contacts.any { c -> c.value.isNotBlank() } ||
                        p.more.any { fld -> fld.value.isNotBlank() || fld.raw.isNotBlank() }
                } &&
                it.details.none { s -> s.groups.any { g -> g.fields.any { fld -> fld.value.isNotBlank() || fld.raw.isNotBlank() } } } &&
                it.mentor?.let { m ->
                    !m.name.isNullOrBlank() || m.messages.any { msg -> msg.body.isNotBlank() } ||
                        m.contacts.any { c -> c.value.isNotBlank() } || !m.cabin.isNullOrBlank() ||
                        m.lines.any { l -> l.isNotBlank() } ||
                        m.more.any { fld -> fld.value.isNotBlank() || fld.raw.isNotBlank() }
                } != true &&
                it.photo.isNullOrBlank()
        },
        empty = {
            Column {
                // Demo mode is labelled on every screen, empty state included.
                DemoDataLabel(Modifier.padding(start = Space.sm, end = Space.sm, top = Space.xs, bottom = Space.xs))
                EmptyView(Lucide.CircleUser, "No profile yet", Modifier.testTag("profile.empty"))
            }
        },
    ) { profile ->
        // The ERP photo sync delivered, applied through the avatar seam;
        // absent bytes/demo/signed-out keep the initials placeholder.
        ErpPhotoAutoApply(profile, synced, rememberApplyErpPhoto())
        val pager = rememberSyncedPager(Tab.entries, tab) { landed ->
            tab = landed
            flow("profile.tab") { id -> Log.info("ui.profile", "tab ${landed.name.lowercase()} (swipe)", id, mapOf("tab" to landed.name.lowercase(), "by" to "swipe")) }
        }
        LaunchedEffect(profile, tab) {
            StateRegistry.report(
                "ui.profile",
                mapOf(
                    "tab" to tab.name.lowercase(),
                    "sections" to profile.details.size,
                    "contacts" to profile.contacts.size,
                    "parents" to profile.parents.size,
                    "hostel" to (profile.hostel != null),
                    "mentor" to (profile.mentor?.name != null),
                    "messages" to (profile.mentor?.messages?.size ?: 0),
                ),
            )
        }
        Column(Modifier.fillMaxSize()) {
            DemoDataLabel(Modifier.padding(start = Space.sm, end = Space.sm, top = Space.xs, bottom = Space.xs))
            ConnectedChoice(
                Tab.entries,
                Tab.entries[pager.targetPage],
                onSelect = { t ->
                    tab = t
                    scope.launch { pager.animateScrollToPage(t.ordinal) }
                    scope.logAction("profile.tab", "ui.profile", "tab ${t.name.lowercase()}", mapOf("tab" to t.name.lowercase(), "by" to "tap"))
                },
                tag = "profile.tab",
                position = { pager.currentPage + pager.currentPageOffsetFraction },
                key = { it.name.lowercase() },
                label = { it.name },
                icon = { if (it == Tab.Profile) Lucide.CircleUser else Lucide.Users },
                labelOnSelected = true,
                // Same count MentorTab draws: blank-body rows are not messages.
                badge = { if (it == Tab.Mentor) profile.mentor?.messages?.count { m -> m.body.isNotBlank() } ?: 0 else 0 },
                modifier = Modifier.padding(start = Space.sm, top = Space.xs, end = Space.sm, bottom = Space.sm),
            )
            HorizontalPager(pager, Modifier.weight(1f).testTag("profile.pager"), key = { Tab.entries[it].name }) { i ->
                when (Tab.entries[i]) {
                    Tab.Profile -> ProfileTab(profile)
                    Tab.Mentor -> MentorTab(profile.mentor)
                }
            }
        }
    }
}
