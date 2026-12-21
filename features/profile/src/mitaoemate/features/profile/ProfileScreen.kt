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
import mitaoemate.core.PageId
import mitaoemate.core.Profile
import mitaoemate.data.rememberPage
import mitaoemate.observability.Log
import mitaoemate.observability.StateRegistry
import mitaoemate.observability.flow
import mitaoemate.observability.logAction
import mitaoemate.ui.ConnectedChoice
import mitaoemate.ui.EmptyView
import mitaoemate.ui.PageScaffold
import mitaoemate.ui.Space
import mitaoemate.ui.rememberSyncedPager

private enum class Tab { Profile, Mentor }

@Composable
fun ProfileScreen() {
    val page = rememberPage<Profile>(PageId.Profile)
    val scope = rememberCoroutineScope()
    var tab by rememberSaveable { mutableStateOf(Tab.Profile) }
    PageScaffold(
        page.state,
        { page.refresh("pull") },
        isEmpty = { it.name.isBlank() && it.registrationNumber.isBlank() },
        empty = { EmptyView(Lucide.CircleUser, "No profile yet", Modifier.testTag("profile.empty")) },
    ) { profile ->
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
                badge = { if (it == Tab.Mentor) profile.mentor?.messages?.size ?: 0 else 0 },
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
