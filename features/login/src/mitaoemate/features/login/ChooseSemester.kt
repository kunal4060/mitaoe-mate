package mitaoemate.features.login

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.*
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.CalendarRange
import com.composables.icons.lucide.Lucide
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import mitaoemate.data.AppStore
import mitaoemate.data.Problem
import mitaoemate.data.SemesterChoice
import mitaoemate.data.demo
import mitaoemate.data.signOut
import mitaoemate.data.username
import mitaoemate.observability.Log
import mitaoemate.observability.flow
import mitaoemate.platform.Platform
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Button
import mitaoemate.ui.EmptyState
import mitaoemate.ui.LocalUser
import mitaoemate.ui.ProblemBanner
import mitaoemate.ui.SemesterList
import mitaoemate.ui.Space
import mitaoemate.ui.StatusChip
import mitaoemate.ui.ToastTone
import mitaoemate.ui.appStrings
import mitaoemate.ui.showToast

private const val MITAOE_ERP_URL = "https://mitaoe.mastersofterp.in"

// The demo account's username (mmate-core/src/demo.rs), as LoginScreen names it.
private const val DEMO_USERNAME = "DEMO2026"

/**
 * Demo by guarded multi-identity, standing only when nobody is named:
 * during sign-in the account can name DEMO2026 before its standing flips
 * to Demo, and standing alone showed the sample semesters unlabelled,
 * with an Open-ERP escape the demo account should not offer — while a
 * real identity on a stale Demo standing must never be labelled demo.
 * Both slices judge — the account [username] and the shell's [localUser]
 * — trimmed and in any case, and any real identity in either wins over
 * DEMO2026 in the other; a blank or missing identity names nobody, so
 * the standing decides instead of a flat false.
 */
internal fun isDemoAccount(username: String?, standingDemo: Boolean, localUser: String? = null): Boolean {
    val identities = listOf(username, localUser)
        .mapNotNull { it?.trim()?.takeIf { name -> name.isNotEmpty() } }
    return identities.none { !it.equals(DEMO_USERNAME, ignoreCase = true) } &&
        (standingDemo || identities.any { it.equals(DEMO_USERNAME, ignoreCase = true) })
}

/**
 * The pick gate for a list with an actual choice — demo/backup multi-option
 * semesters only. A real MITAOE account never lands here: MasterSoft fixes
 * the current term, entry is direct (Onboarding/Ready) and Rust discovers
 * and picks the term in the background; if discovery fails the shell stays
 * up degraded instead of trapping here. Every state has an exit (RED-TEAM-2 P0-5): an empty or
 * failed list shows why with Refresh / Open ERP / Sign out instead of an endless spinner
 * or a banner over a disabled Continue, the banner's dismiss really dismisses, and a
 * failed pick is shown here rather than swallowed. The demo account is labelled, so its
 * sample semesters are never mistaken for the student's own.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun ChooseSemester() {
    val strings = appStrings
    val loginCopy = loginStrings(strings.appLanguage)
    val scheme = MaterialTheme.colorScheme
    val scope = rememberCoroutineScope()
    // Keyed on the account: saveable state outlives this screen (rotation,
    // process death, the saved-state registry), so an unkeyed choice/dismissal
    // from the previous account would preselect a semester — or hide a
    // problem — for the next one, and a stale refreshDone would flash
    // "no semesters" before the new account's first refresh lands.
    val account = AppStore.view.account.username
    var chosen by rememberSaveable(account) { mutableStateOf<String?>(null) }
    var pickProblem by remember(account) { mutableStateOf<Problem?>(null) }
    var dismissedFlow by rememberSaveable(account) { mutableStateOf<String?>(null) }
    var picking by remember(account) { mutableStateOf(false) }
    var signingOut by remember(account) { mutableStateOf(false) }
    var refreshing by remember(account) { mutableStateOf(false) }
    // The first refresh has landed (or failed trying): before that, an empty list is
    // still loading; after it, empty means unavailable, not "wait forever".
    // Not saveable, unlike `chosen` above: saveable state survives process
    // death, but Rust's semester state does not, so a restored `true` flashed
    // "no semesters" over an empty list before the new process's first
    // refresh had even started.
    var refreshDone by remember(account) { mutableStateOf(false) }
    // Blank ids are not pickable rows (SemesterList filters them out, and
    // SemesterPicker never matches one): counting them here showed an
    // empty list box with a dead Continue instead of the empty state,
    // and a blank restored pick could be "chosen" and sent to Rust.
    // Deduped by id too: a repeated semester row (ERP drift) is one
    // pickable semester, and duplicate row keys crash a lazy list.
    val items = SemesterChoice.semesters?.items.orEmpty().filter { it.id.isNotBlank() }.distinctBy { it.id }
    val problem = SemesterChoice.problem
    val demo = isDemoAccount(account, AppStore.view.account.demo, LocalUser.current)
    val shownProblem = pickProblem ?: problem?.takeIf { it.flow != dismissedFlow }

    fun refresh(trigger: String) {
        // One at a time from this screen: retry taps used to stack concurrent
        // Rust refreshes that could finish out of order over each other.
        if (refreshing) return
        refreshing = true
        scope.launch {
            try {
                SemesterChoice.refresh(trigger)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                // A throw past SemesterChoice (its flow/log layer) must
                // not crash the gate or wedge it on the spinner: the
                // empty state below offers Refresh / Open ERP / Sign out.
                runCatching { Log.warn("ui.semesters", "refresh failed: ${e::class.simpleName}") }
            } finally {
                // Landed or failed trying — either way the first refresh
                // is over, so an empty list is the empty state, not
                // "wait forever".
                refreshDone = true
                refreshing = false
            }
        }
    }

    fun pick() {
        // A refresh can drop the chosen semester under a failed pick; the
        // banner's Retry then returned silently over a dead Continue. Clear
        // the stale choice/problem so the retry tap at least dismisses it.
        val id = chosen?.takeIf { candidate -> items.any { it.id == candidate } } ?: run {
            chosen = SemesterChoice.selected?.takeIf { sel -> items.any { it.id == sel } }
            pickProblem = null
            return
        }
        if (picking || signingOut) return
        picking = true
        scope.launch {
            flow("semesters.choose") { f -> Log.info("ui.semesters", "choose pick", f, mapOf("semester" to id)) }
            // Null: the pick took and Rust moves the app on. A problem stays on screen
            // (Continue retries) instead of leaving a dead-looking button.
            try {
                pickProblem = SemesterChoice.pick(id)
            } finally {
                picking = false
            }
        }
    }

    LaunchedEffect(account) {
        try {
            flow("semesters.choose") { f ->
                val cached = SemesterChoice.readCache(f)
                Log.info("ui.semesters", "choose open", f, mapOf("cached" to "${cached?.items?.size ?: 0}"))
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            // The cache read is best-effort; its failure must neither
            // crash the gate nor skip the refresh below.
            runCatching { Log.warn("ui.semesters", "cache read failed: ${e::class.simpleName}") }
        }
        refresh("choose")
    }
    // A pick Rust already holds (restored, or made on another screen while
    // this gate was up) is the choice until the student taps another row:
    // without this the list showed nothing selected and Continue stayed
    // disabled over a semester that was, in fact, already chosen.
    val selected = SemesterChoice.selected
    val itemIds = items.map { it.id }
    // Keyed on the list too, not only the pick: a refresh that first drops
    // the held pick from the list and a later one that brings it back leaves
    // `selected` unchanged throughout, so an effect keyed on the pick alone
    // never re-ran and the restored pick stayed unselected, Continue disabled.
    LaunchedEffect(account, itemIds, selected) {
        if (chosen == null && selected != null && selected in itemIds) chosen = selected
    }
    // The list moved under the choice (refresh dropped that semester): forget
    // it rather than leaving Continue disabled over a row that is gone. An
    // empty list mid-refresh keeps the choice — it may come back unchanged.
    LaunchedEffect(account, itemIds, selected) {
        if (chosen != null && itemIds.isNotEmpty() && chosen !in itemIds) {
            // Fall back to Rust's pick when it is still listed, so clearing a
            // stale choice does not leave a valid pick unselected.
            chosen = selected?.takeIf { it in itemIds }
            pickProblem = null
        }
    }

    Box(Modifier.fillMaxSize().background(scheme.background).systemBarsPadding().testTag("semester.choose.screen"), Alignment.TopCenter) {
        Column(Modifier.widthIn(max = 480.dp).fillMaxSize().padding(horizontal = Space.xl), horizontalAlignment = Alignment.CenterHorizontally) {
            Spacer(Modifier.height(Space.xxl))
            Box(Modifier.size(72.dp).background(scheme.primaryContainer, MaterialShapes.Cookie9Sided.toShape()), Alignment.Center) {
                Icon(Lucide.CalendarRange, null, Modifier.size(32.dp), tint = scheme.onPrimaryContainer)
            }
            Spacer(Modifier.height(Space.lg))
            Text(strings.chooseSemester, Modifier.semantics { heading() }, style = MaterialTheme.typography.headlineMediumEmphasized, textAlign = TextAlign.Center)
            if (demo) {
                Spacer(Modifier.height(Space.sm))
                StatusChip(strings.demoSampleLabel, AppTheme.tones.warning, Modifier.testTag("semester.choose.demo"))
            }
            Spacer(Modifier.height(Space.sm))
            Text(
                strings.chooseSemesterBody,
                style = MaterialTheme.typography.bodyLarge,
                color = scheme.onSurfaceVariant,
                textAlign = TextAlign.Center,
            )
            Spacer(Modifier.height(Space.lg))
            AnimatedVisibility(shownProblem != null) {
                shownProblem?.let { shown ->
                    ProblemBanner(
                        shown,
                        onDismiss = {
                            if (pickProblem != null) pickProblem = null else dismissedFlow = shown.flow
                        },
                        Modifier.padding(bottom = Space.sm).testTag("semester.choose.problem"),
                        // A failed pick retries the pick; a failed list retries the list.
                        onRetry = { if (pickProblem != null) pick() else refresh("retry") },
                        // The Account page isn't reachable from this phase; the escape
                        // row below (Open ERP / Sign out) is the way out instead.
                        onSignIn = null,
                    )
                }
            }
            Box(Modifier.weight(1f).fillMaxWidth(), Alignment.Center) {
                when {
                    items.isNotEmpty() -> SemesterList(
                        items,
                        chosen,
                        {
                            chosen = it
                            pickProblem = null
                        },
                        Modifier.fillMaxSize().testTag("semester.choose.list"),
                        PaddingValues(bottom = Space.lg),
                    )
                    // Local `refreshing` too: until Rust's push lands, a retry
                    // (or a restored refreshDone) showed "no semesters" over a
                    // refresh already running, its button looking dead.
                    SemesterChoice.loading || refreshing || !refreshDone ->
                        LoadingIndicator(Modifier.size(48.dp).testTag("semester.choose.loading"))
                    else -> EmptyState(
                        Lucide.CalendarRange,
                        strings.noSemesters,
                        Modifier.testTag("semester.choose.empty"),
                        message = if (demo) strings.demoUnavailableBody else strings.noSemestersBody,
                        action = {
                            Button(
                                if (refreshing) null else ({ refresh("retry") }),
                                Modifier.testTag("semester.choose.refresh"),
                            ) { Text(strings.refresh, style = MaterialTheme.typography.titleSmall) }
                        },
                    )
                }
            }
            val canContinue = !picking && !signingOut && chosen != null && items.any { it.id == chosen }
            Button(
                if (canContinue) ({ pick() }) else null,
                Modifier.fillMaxWidth().heightIn(min = ButtonDefaults.MediumContainerHeight).testTag("semester.choose.continue"),
            ) {
                if (picking) LoadingIndicator(Modifier.size(24.dp).testTag("semester.choose.picking"))
                Text(strings.continueLabel, style = MaterialTheme.typography.titleSmall)
            }
            // Escape hatch: never trap a signed-in student here (unprovisioned,
            // between sessions, wrong account). Demo has no ERP to open.
            Row(
                Modifier.fillMaxWidth().padding(top = Space.sm),
                horizontalArrangement = Arrangement.Center,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                if (!demo) {
                    TextButton(
                        {
                            // A refused hand-off (no browser/app for it) must say
                            // so: ignoring the result left the escape tap dead.
                            if (!Platform.actions.openUrl(MITAOE_ERP_URL)) {
                                showToast(loginCopy.couldntOpenLink, loginCopy.noAppCanOpenLink, tone = ToastTone.Error)
                            }
                        },
                        Modifier.testTag("semester.choose.openErp"),
                        enabled = !signingOut,
                    ) { Text(strings.openErp) }
                }
                TextButton(
                    {
                        // Guard in the handler, not only `enabled`: a second tap
                        // before recomposition queued a second sign-out, which
                        // after a demo-preview exit would sign out the restored
                        // account the first one brought back.
                        if (signingOut || picking) return@TextButton
                        signingOut = true
                        // If sign-out fails and this screen stays, re-enable the escape.
                        scope.launch {
                            try {
                                signOut().join()
                            } finally {
                                signingOut = false
                            }
                        }
                    },
                    Modifier.testTag("semester.choose.signOut"),
                    enabled = !signingOut && !picking,
                ) { Text(strings.signOut) }
            }
            Spacer(Modifier.height(Space.lg))
        }
    }
}
