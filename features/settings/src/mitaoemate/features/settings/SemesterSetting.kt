package mitaoemate.features.settings

import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import com.composables.icons.lucide.CalendarRange
import com.composables.icons.lucide.Lucide
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import mitaoemate.data.AppStore
import mitaoemate.data.Problem
import mitaoemate.data.SemesterChoice
import mitaoemate.data.Settings
import mitaoemate.data.username
import mitaoemate.observability.Log
import mitaoemate.observability.flow
import mitaoemate.ui.Chevron
import mitaoemate.ui.GroupItem
import mitaoemate.ui.LocalUser
import mitaoemate.ui.SemesterSheet
import mitaoemate.ui.fixedSemesterLabel
import mitaoemate.ui.semesterOptions
import mitaoemate.ui.shortSemesterName

@Composable
fun SemesterSetting() {
    // Keyed on the account: an unkeyed saveable `open` could resurrect this
    // sheet over the next account after sign-out/sign-in or process death.
    val account = AppStore.view.account.username
    var open by rememberSaveable(account) { mutableStateOf(false) }
    LaunchedEffect(account) {
        // A throwing cache read/refresh must not crash Settings entry:
        // the row's hint and the sheet's refresh stay as the retry path.
        val cached = try {
            flow("semesters.open") { SemesterChoice.readCache(it) }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            Log.warn("ui.settings", "semester cache read failed: ${e::class.simpleName}")
            null
        }
        if (cached == null || Settings.current.autoRefresh) {
            try {
                SemesterChoice.refresh("settings")
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                Log.warn("ui.settings", "semester refresh failed: ${e::class.simpleName}")
            }
        }
    }
    val list = SemesterChoice.semesters
    // Shared demo judgement (AccountIdentity.kt). LocalUser is the extra
    // identity: the saved account username is already judged inside, so
    // passing `account` again only duplicated it and missed the shell
    // naming DEMO2026 (or the real student) first; any real identity wins.
    val demo = isDemoAccount(LocalUser.current)
    // The real ERP has no global semester picker: with one real option
    // the current semester is fixed, so the row is a label only — no
    // click, no chevron, no sheet. More than one distinct option
    // (demo/backup data) keeps the change sheet; none yet keeps the
    // tap-to-load/retry sheet, which offers no change either.
    val options = semesterOptions(list?.items.orEmpty())
    val fixed = options.singleOrNull()
    val interactive = fixed == null
    val hint = when {
        fixed != null -> fixedSemesterLabel(fixed)
        list == null -> when {
            SemesterChoice.loading -> "Loading…"
            demo -> "Demo semester (sample data)"
            else -> "Tap to load from ERP"
        }
        // An empty/all-blank list is not "Not chosen": nothing was offered.
        options.isEmpty() ->
            if (demo) "No demo semesters available" else "No semesters available"
        else -> list.items.firstOrNull { it.id == list.selected }?.let(::shortSemesterName)
            // A stored pick the list no longer contains is stale, not unchosen.
            ?: if (list.selected.isNullOrBlank()) "Not chosen" else "Chosen semester unavailable"
    }
    GroupItem(
        "Semester", "settings.semester", Lucide.CalendarRange, hint,
        onClick = if (interactive) ({ open = true }) else null,
        trailing = if (interactive) ({ Chevron() }) else null,
    )
    if (open && interactive) SemesterPickerSheet { open = false }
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
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    Log.warn("ui.settings", "semester refresh failed: ${e::class.simpleName}")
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
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    // pick() itself reports failures as Problem; anything
                    // escaping here must not crash the sheet mid-pick.
                    Log.warn("ui.settings", "semester pick failed: ${e::class.simpleName}")
                } finally {
                    picking = false
                }
            }
        }
    }
    // One real option is fixed, not a choice: if the list shrank to a
    // single semester under the open sheet (or a caller opened it
    // anyway), close instead of offering a one-row picker. Not
    // mid-pick: unmounting would cancel the pick on this scope; the
    // sheet closes itself once that pick lands. Zero options stays:
    // the sheet is the refresh/retry path there.
    if (!picking && semesterOptions(list?.items.orEmpty()).size == 1) {
        LaunchedEffect(account) { onDismiss() }
        return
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
        // No dismiss mid-pick: the pick runs on this sheet's scope, so a
        // swipe/back here cancelled it — the semester may or may not have
        // changed in Rust, and a failure banner could never show. The
        // sheet closes itself once the pick lands (see select()).
        onDismiss = { if (!picking) onDismiss() },
        onDismissProblem = {
            if (pickProblem != null) pickProblem = null else dismissedFlow = SemesterChoice.problem?.flow
        },
    )
}
