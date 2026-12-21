package mitaoemate.features.settings

import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import com.composables.icons.lucide.CalendarRange
import com.composables.icons.lucide.Lucide
import kotlinx.coroutines.launch
import mitaoemate.data.AppStore
import mitaoemate.data.Problem
import mitaoemate.data.SemesterChoice
import mitaoemate.data.Settings
import mitaoemate.data.demo
import mitaoemate.data.username
import mitaoemate.observability.flow
import mitaoemate.ui.Chevron
import mitaoemate.ui.GroupItem
import mitaoemate.ui.SemesterSheet
import mitaoemate.ui.shortSemesterName

@Composable
fun SemesterSetting() {
    // Keyed on the account: an unkeyed saveable `open` could resurrect this
    // sheet over the next account after sign-out/sign-in or process death.
    val account = AppStore.view.account.username
    var open by rememberSaveable(account) { mutableStateOf(false) }
    LaunchedEffect(account) {
        val cached = flow("semesters.open") { SemesterChoice.readCache(it) }
        if (cached == null || Settings.current.autoRefresh) SemesterChoice.refresh("settings")
    }
    val list = SemesterChoice.semesters
    val hint = when {
        list == null -> when {
            SemesterChoice.loading -> "Loading…"
            AppStore.view.account.demo -> "Demo semester (sample data)"
            else -> "Tap to load from ERP"
        }
        else -> list.items.firstOrNull { it.id == list.selected }?.let(::shortSemesterName) ?: "Not chosen"
    }
    GroupItem("Semester", "settings.semester", Lucide.CalendarRange, hint, onClick = { open = true }, trailing = { Chevron() })
    if (open) SemesterPickerSheet { open = false }
}

@Composable
fun SemesterPickerSheet(onDismiss: () -> Unit) {
    val scope = rememberCoroutineScope()
    val list = SemesterChoice.semesters
    val account = AppStore.view.account.username
    var pickProblem by remember(account) { mutableStateOf<Problem?>(null) }
    var dismissedFlow by rememberSaveable(account) { mutableStateOf<String?>(null) }
    var picking by remember(account) { mutableStateOf(false) }
    var refreshing by remember(account) { mutableStateOf(false) }
    var lastPickId by remember(account) { mutableStateOf<String?>(null) }
    fun refresh() {
        if (!refreshing) {
            refreshing = true
            scope.launch {
                try {
                    SemesterChoice.refresh("pull")
                } finally {
                    refreshing = false
                }
            }
        }
    }
    fun select(id: String) {
        // One pick at a time: the sheet stays up until it lands, so a
        // second tap on another row used to race two picks and whichever
        // finished last — not whichever was tapped last — won.
        if (!picking) {
            picking = true
            lastPickId = id
            scope.launch {
                try {
                    // Dismiss only once the pick took; a failure stays in the sheet as a
                    // banner instead of closing as if it had worked.
                    val failure = SemesterChoice.pick(id)
                    if (failure == null) onDismiss() else pickProblem = failure
                } finally {
                    picking = false
                }
            }
        }
    }
    SemesterSheet(
        semesters = list?.items.orEmpty(),
        selected = list?.selected,
        // Local `refreshing` too: until Rust's push lands, the sheet's refresh
        // icon stayed tappable-looking (guarded, so dead) with no spinner.
        loading = SemesterChoice.loading || refreshing,
        problem = pickProblem ?: SemesterChoice.problem?.takeIf { it.flow != dismissedFlow },
        onSelect = ::select,
        onRefresh = ::refresh,
        // A failed pick retries the pick; a failed list retries the list
        // (as ChooseSemester's banner already did).
        onRetryProblem = { if (pickProblem != null) lastPickId?.let(::select) ?: refresh() else refresh() },
        onDismiss = onDismiss,
        onDismissProblem = {
            if (pickProblem != null) pickProblem = null else dismissedFlow = SemesterChoice.problem?.flow
        },
    )
}
