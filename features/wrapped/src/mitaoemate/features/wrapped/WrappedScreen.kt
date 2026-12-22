package mitaoemate.features.wrapped

import mitaoemate.data.attempt
import androidx.compose.animation.*
import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.*
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.ui.draw.*
import androidx.compose.ui.graphics.*
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.*
import com.composables.icons.lucide.Check
import com.composables.icons.lucide.Download
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.*
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Share
import com.composables.icons.lucide.Sparkles
import kotlin.coroutines.cancellation.CancellationException
import kotlin.math.min
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.IO
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import mitaoemate.core.Core
import mitaoemate.core.SettingChange
import mitaoemate.core.WrappedReport
import mitaoemate.data.AppCore
import mitaoemate.data.AppStore
import mitaoemate.data.Problem
import mitaoemate.data.ProblemKind
import mitaoemate.data.SemesterChoice
import mitaoemate.data.Settings
import mitaoemate.data.problemOf
import mitaoemate.data.username
import mitaoemate.observability.Log
import mitaoemate.observability.StateRegistry
import mitaoemate.observability.flow
import mitaoemate.observability.logAction
import mitaoemate.ui.AppSheet
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Button
import mitaoemate.ui.ButtonVariant
import mitaoemate.ui.focusRing
import mitaoemate.ui.ChoiceChip
import mitaoemate.ui.EmptyView
import mitaoemate.ui.ProblemView
import mitaoemate.ui.ToastTone
import mitaoemate.ui.rememberAppSheetState
import mitaoemate.ui.rememberHaptics
import mitaoemate.ui.showToast

internal const val DESIGN_WIDTH = 360f

private const val MIN_SCALE = 0.94f
private const val MAX_SCALE = 1.2f

private const val MAX_FRAME_WIDTH = 420f

private class Loaded(val report: WrappedReport?, val name: String?)

private sealed interface Phase {
    data object Loading : Phase

    data object Done : Phase

    class Failed(val problem: Problem) : Phase
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun WrappedScreen() {
    val semester = SemesterChoice.selected
    // Keyed on the account too, as the More card pairs its report with
    // account+semester: an account switch that keeps the same semester id
    // otherwise left the previous student's report (and name) on screen,
    // shareable, because neither the load nor the effect ever reran.
    val account = AppStore.view.account.username
    var retry by remember { mutableIntStateOf(0) }
    var loaded by remember(account, semester) { mutableStateOf<Loaded?>(null) }
    // Settings.set lands async: opening two semesters in quick succession must
    // build on the seen set just queued, not the stale snapshot, or the second
    // write drops the first semester back to unseen.
    var seenQueued by remember(account) { mutableStateOf<Set<String>?>(null) }
    var phase by remember(account, semester, retry) { mutableStateOf<Phase>(Phase.Loading) }
    LaunchedEffect(account, semester, retry) {
        if (semester == null) {
            phase = Phase.Done
            return@LaunchedEffect
        }
        flow("wrapped.open") { f ->
            var problem: Problem? = null
            suspend fun reread(): Boolean = try {
                loaded = read(f)
                true
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                Log.warn("ui.wrapped", "read failed", f, mapOf("error" to (e::class.simpleName ?: "Throwable"), "kept" to "${loaded?.report != null}"))
                if (loaded?.report == null) problem = problemOf(e, f)
                false
            }
            if (reread()) {
                problem = attempt { fetchMissing(f, semester) }.getOrElse { problemOf(it, f) }
                reread()
                // Seen only once a story exists: opening a running semester (or a
                // failed read) must not turn the More card into the seen row.
                val seen = seenQueued ?: Settings.current.wrappedSeen.toSet()
                if (loaded?.report != null && semester !in seen) {
                    val next = seen + semester
                    seenQueued = next
                    Settings.set(SettingChange.WrappedSeen(next.sorted()))
                }
                Log.info("ui.wrapped", "open", f, mapOf("report" to "${loaded?.report != null}", "problem" to "${problem?.kind}"))
            }
            phase = problem?.let(Phase::Failed) ?: Phase.Done
        }
    }
    val report = loaded?.report
    when {
        semester != null && report != null -> {
            Story(report, semester, loaded?.name, account)
        }
        phase == Phase.Loading -> Box(Modifier.fillMaxSize().background(Ink.Accent.tone().subtle), Alignment.Center) {
            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(16.dp)) {
                LoadingIndicator(Modifier.size(64.dp))
                Text("Putting your semester together…", style = MaterialTheme.typography.titleMediumEmphasized, color = Ink.Accent.tone().onSubtle)
                DemoDataBadge()
            }
        }
        else -> Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.surface).windowInsetsPadding(WindowInsets.systemBars), Alignment.Center) {
            val p = phase
            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(16.dp)) {
                DemoDataBadge()
                if (p is Phase.Failed) ProblemView(p.problem, { retry++ })
                else EmptyView(
                    Lucide.Sparkles,
                    "Nothing to wrap yet",
                    Modifier.testTag("wrapped.empty"),
                    message = "Wrapped opens once this semester's classes wrap up.",
                )
            }
        }
    }
}

private suspend fun read(f: String): Loaded = withContext(Dispatchers.IO) {
    val core = AppCore.await()
    Loaded(core.cachedWrapped(f), core.cachedProfile(f)?.name?.let(::firstName))
}

/**
 * The first token of the ERP name, as printed: MITAOE name order is not assumed
 * to be VIT's surname-first, so "KUNAL UGALE" greets "Kunal", never the second
 * token. A lone word is itself; never the registration number.
 */
private fun firstName(name: String) = name.trim().split(Regex("\\s+")).firstOrNull { it.isNotBlank() }?.let(::titled)

private suspend fun fetchMissing(f: String, semester: String): Problem? {
    val core = AppCore.await()
    var first: Problem? = null
    suspend fun step(page: String, block: suspend (Core) -> Unit): Boolean = try {
        withContext(Dispatchers.IO) { block(core) }
        true
    } catch (e: CancellationException) {
        throw e
    } catch (e: Throwable) {
        val p = problemOf(e, f)
        Log.warn("ui.wrapped", "fetch failed, left out", f, mapOf("page" to page, "error" to (e::class.simpleName ?: "Throwable"), "kind" to p.kind.name))
        if (first == null) first = p
        p.kind == ProblemKind.UNEXPECTED
    }
    suspend fun <T> cached(read: (Core) -> T): T = withContext(Dispatchers.IO) { read(core) }
    if (cached { it.cachedAttendance(f) } == null && !step("attendance") { it.fetchAttendance(f) }) return first
    val histories = cached { c -> c.cachedAttendance(f)?.courses?.map { it.key }.orEmpty().filter { c.cachedAttendanceDetail(f, it) == null } + c.mismatchedAttendanceDetails(f) }.distinct()
    for (key in histories) if (!step("history") { it.fetchAttendanceDetail(f, key) }) return first
    val stale = cached { it.wrappedStale(f, semester) }
    val pages = listOf<Triple<String, (Core) -> Boolean, suspend (Core) -> Unit>>(
        Triple("timetable", { it.cachedTimetable(f) == null }, { it.fetchTimetable(f) }),
        Triple("calendar", { it.cachedCalendar(f, "") == null }, { it.fetchCalendar(f, "") }),
        Triple("marks", { it.cachedMarks(f, "") == null }, { it.fetchMarks(f, "") }),
        Triple("grades", { stale.grades }, { it.fetchGrades(f, semester) }),
        Triple("grade_history", { stale.gradeHistory }, { it.fetchGradeHistory(f) }),
        Triple("exams", { it.cachedExams(f, "") == null }, { it.fetchExams(f, "") }),
        Triple("previous", { true }, { it.fetchWrappedPrevious(f) }),
    )
    for ((page, needed, fetch) in pages) if (cached(needed) && !step(page, fetch)) return first
    return first
}

@Composable
private fun Story(report: WrappedReport, semester: String, name: String?, account: String?) {
    val shareWrappedCard = rememberShareWrappedCard()
    val close = rememberCloseWrapped()
    val scope = rememberCoroutineScope()
    val haptics = rememberHaptics()
    val slides = remember(report) { slides(report) }
    var index by rememberSaveable(account, semester) { mutableIntStateOf(0) }
    val state = remember(account, semester) { StoryState() }
    val at = index.coerceIn(0, slides.lastIndex)
    val slide = slides[at]
    // Same async-write hazard as seenQueued, for the hide-grades set: hiding
    // grades on one semester then switching and hiding on another before the
    // first write lands must not drop the first semester (silently un-hiding
    // its grades on the next open).
    var hideGradesQueued by remember(account) { mutableStateOf<Set<String>?>(null) }
    var privacy by remember(account, semester) {
        val s = Settings.current
        mutableStateOf(Privacy(semester in (hideGradesQueued ?: s.wrappedHideGrades.toSet()), s.wrappedHideName))
    }
    // Keyed by semester: a switch with the sheet open must not share the old
    // semester's slide under the new semester's name and report.
    var sharing by remember(account, semester) { mutableStateOf<Slide?>(null) }
    var capture by remember { mutableStateOf<Capture?>(null) }
    // Keyed on everything reported: privacy toggles and a same-named slide at
    // a new index otherwise left the registry showing the stale values.
    LaunchedEffect(slide.name, at, slides.size, privacy) {
        StateRegistry.report("ui.wrapped", mapOf("slide" to slide.name, "index" to at, "slides" to slides.size, "hide_grades" to privacy.grades, "hide_name" to privacy.name))
    }
    fun go(to: Int) {
        if (to !in slides.indices || to == at) return
        index = to
        haptics.tick()
    }
    fun keep(p: Privacy) {
        val before = privacy
        privacy = p
        // Only the field that changed is written. Settings.set lands async, so
        // rewriting hide-grades from Settings.current on a hide-name toggle
        // could clobber a just-queued hide-grades write with the stale set,
        // silently un-hiding grades on the next open.
        if (p.grades != before.grades) {
            val current = hideGradesQueued ?: Settings.current.wrappedHideGrades.toSet()
            val next = if (p.grades) current + semester else current - semester
            hideGradesQueued = next
            Settings.set(SettingChange.WrappedHideGrades(next.sorted()))
        }
        if (p.name != before.name) Settings.set(SettingChange.WrappedHideName(p.name))
    }
    fun export(target: Slide, wallpaper: Boolean, action: String, use: suspend (ImageBitmap, String) -> Unit) {
        if (capture != null) {
            // The outro's save hub stays tappable while a capture runs; say so
            // instead of swallowing the tap.
            haptics.reject()
            showToast("Still making the last image", "Give it a moment, then try again.")
            return
        }
        val shot = Capture(target, SlideContext(report, name, share = true, privacy = privacy, state = state.snapshot(), wallpaper = wallpaper))
        capture = shot
        scope.launch {
            try {
                flow("wrapped.$action") { f ->
                    val image = withTimeoutOrNull(5_000) { shot.image.await() }
                    if (image == null) {
                        Log.warn("ui.wrapped", "share image not drawn in time", f, mapOf("slide" to target.name))
                        haptics.reject()
                        showToast("Couldn't make the image", "It wasn't ready. Try again.", tone = ToastTone.Error)
                        return@flow
                    }
                    use(image, f)
                    Log.info(
                        "ui.wrapped", action, f,
                        mapOf("slide" to target.name, "wallpaper" to "$wallpaper", "hide_grades" to "${shot.context.privacy.grades}", "hide_name" to "${shot.context.privacy.name}", "named" to "${name != null}"),
                    )
                }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Throwable) {
                haptics.reject()
                showToast("Couldn't make the image", "Something went wrong. Try again.", tone = ToastTone.Error)
            } finally {
                capture = null
            }
        }
    }
    val share = { target: Slide, wallpaper: Boolean ->
        export(target, wallpaper, "share") { image, _ -> shareWrappedCard(image, semester, target.name, wallpaper) }
    }
    val save = { target: Slide, wallpaper: Boolean ->
        export(target, wallpaper, "save") { image, f ->
            saveImage(image, semester, report.semesterName, target.name, wallpaper, f)
            haptics.confirm()
            showToast("Saved to Docs", "Find it in Docs any time.")
        }
    }
    val summary = slides.first { it.name == "summary" }
    val outro = Outro(
        share = { sharing = summary },
        save = { save(summary, false) },
        replay = {
            state.reset()
            index = 0
            haptics.tick()
        },
        semesters = SemesterChoice.semesters?.items.orEmpty().filter { it.id != semester }.map { it.id to it.name },
        pick = { id ->
            haptics.tick()
            scope.logAction("wrapped.semester", "ui.wrapped", "switch semester")
            scope.launch {
                // A failed switch says so; it used to vanish and leave the old semester up.
                SemesterChoice.pick(id)?.let { showToast(it.title, it.message, tone = ToastTone.Error) }
            }
        },
    )
    val ink = inks(slide.ink)
    val bg by animateColorAsState(ink.bg, MaterialTheme.motionScheme.defaultEffectsSpec())
    val foot by animateColorAsState(inks(slide.foot ?: slide.ink).bg, MaterialTheme.motionScheme.defaultEffectsSpec())
    // Accumulated synchronously in snapshot state: queued Animatable.snapTo
    // launches can run after onDragEnd, so the close decision read a stale
    // offset and a late snap could cancel the settle, leaving the story
    // stuck translated/scaled (the pattern ExpressivePack already avoids).
    val drag = remember(account, semester) { mutableFloatStateOf(0f) }
    val settle = remember(account, semester) { mutableStateOf<Job?>(null) }
    fun settleBack() {
        settle.value?.cancel()
        settle.value = scope.launch {
            Animatable(drag.floatValue).animateTo(0f) { drag.floatValue = value }
        }
    }
    val dragShape = AppTheme.shapes.extraLargeIncreased
    Box(
        Modifier.fillMaxSize()
            .graphicsLayer {
                translationY = drag.floatValue
                val s = 1f - (drag.floatValue / size.height).coerceIn(0f, 1f) * 0.12f
                scaleX = s
                scaleY = s
                shape = if (drag.floatValue > 0f) dragShape else RectangleShape
                clip = true
            }
            .background(bg)
            .pointerInput(drag, settle, close) {
                val limit = 140.dp.toPx()
                detectVerticalDragGestures(
                    onDragStart = { settle.value?.cancel() },
                    // Settle either way: close() can be a no-op (no hosting
                    // activity) or be intercepted, and the story otherwise
                    // stayed translated/scaled at the drag offset.
                    onDragEnd = { if (drag.floatValue > limit) close()
                        settleBack() },
                    onDragCancel = { settleBack() },
                ) { change, dy ->
                    change.consume()
                    drag.floatValue = (drag.floatValue + dy).coerceAtLeast(0f)
                }
            }
            .testTag("wrapped.story"),
    ) {
        capture?.let { CaptureBox(it) }
        // Rings unconditionally: focusRing holds remember state, and the
        // enabled branches below toggling at the story ends must not change
        // the slot table.
        val backRing = Modifier.focusRing(RectangleShape)
        val nextRing = Modifier.focusRing(RectangleShape)
        Row(Modifier.fillMaxSize()) {
            // Absent at the ends, not merely disabled: a disabled clickable
            // still took a TalkBack/keyboard stop and announced a dead
            // Previous/Next. traversalIndex puts both zones after the slide
            // content (composed below, so otherwise read first): the story is
            // heard before the way onward.
            Box(
                Modifier.weight(1f).fillMaxHeight().testTag("wrapped.back").then(
                    if (at > 0) backRing
                        .semantics { contentDescription = "Previous slide"; traversalIndex = 1f }
                        .clickable(interactionSource = null, indication = null, role = Role.Button) { go(at - 1) }
                    else Modifier,
                ),
            )
            Box(
                Modifier.weight(2f).fillMaxHeight().testTag("wrapped.next").then(
                    if (at < slides.lastIndex) nextRing
                        .semantics { contentDescription = "Next slide"; traversalIndex = 1f }
                        .clickable(interactionSource = null, indication = null, role = Role.Button) { go(at + 1) }
                    else Modifier,
                ),
            )
        }
        val spatial = MaterialTheme.motionScheme.defaultSpatialSpec<Float>()
        val effects = MaterialTheme.motionScheme.defaultEffectsSpec<Float>()
        Column(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.systemBars.only(WindowInsetsSides.Top + WindowInsetsSides.Horizontal))) {
            Fit(Modifier.fillMaxWidth().weight(1f)) {
                AnimatedContent(
                    at,
                    transitionSpec = {
                        val forward = targetState > initialState
                        (fadeIn(effects) + scaleIn(spatial, initialScale = if (forward) 0.92f else 1.06f)) togetherWith
                            (fadeOut(effects) + scaleOut(spatial, targetScale = if (forward) 1.06f else 0.92f))
                    },
                    label = "slide",
                ) { i ->
                    // A re-read can shrink the story while AnimatedContent still
                    // holds the old index for its exit slide; clamp, never crash.
                    SlideCanvas(slides[i.coerceIn(0, slides.lastIndex)], SlideContext(report, name, share = false, privacy = Privacy(), state = state, outro = outro))
                }
            }
            Box(Modifier.fillMaxWidth().background(foot).windowInsetsPadding(WindowInsets.navigationBars.only(WindowInsetsSides.Bottom))) {
                if (!slide.outro) Footer(slide, state, ink, busy = capture != null) {
                    haptics.open()
                    sharing = slide
                }
            }
        }
        Bars(slides.size, at, ink, Modifier.windowInsetsPadding(WindowInsets.systemBars).padding(start = 16.dp, top = 14.dp, end = 16.dp))
    }
    sharing?.let { target ->
        ShareSheet(
            target,
            { p, wallpaper -> SlideContext(report, name, share = true, privacy = p, state = state, wallpaper = wallpaper) },
            privacy,
            { p ->
                haptics.tick()
                keep(p)
            },
            busy = capture != null,
            onShare = { wallpaper ->
                sharing = null
                share(target, wallpaper)
            },
            onSave = { wallpaper ->
                sharing = null
                save(target, wallpaper)
            },
            onDismiss = { sharing = null },
        )
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Footer(slide: Slide, state: StoryState, ink: Inks, busy: Boolean, onShare: () -> Unit) {
    val haptics = rememberHaptics()
    Row(
        Modifier.fillMaxWidth().padding(start = 24.dp, top = 6.dp, end = 20.dp, bottom = 16.dp).height(56.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        val pending = slide.pending?.takeIf { it.waiting(state) }
        if (pending != null) {
            Spacer(Modifier.weight(1f))
            Button(
                {
                    haptics.tick()
                    pending.skip(state)
                },
                Modifier.height(48.dp).testTag("wrapped.skip"),
                variant = ButtonVariant.Ghost,
            ) { Text(pending.label, color = ink.text, style = type(15f, 700, -0.01f, 1f)) }
            return@Row
        }
        if (slide.name == "summary") {
            SingleChoiceSegmentedButtonRow(Modifier.weight(1f).padding(end = 10.dp)) {
                listOf(false to "Grid", true to "Receipt").forEachIndexed { i, (receipt, label) ->
                    SegmentedButton(
                        state.receipt == receipt,
                        {
                            haptics.tick()
                            state.receipt = receipt
                        },
                        SegmentedButtonDefaults.itemShape(i, 2),
                        Modifier.testTag("wrapped.view.${label.lowercase()}"),
                        icon = {},
                    ) { Text(label, style = type(14f, 700, -0.01f, 1f), maxLines = 1) }
                }
            }
        } else Spacer(Modifier.weight(1f))
        if (slide.canShare(Privacy())) Button(
            if (busy) null else onShare,
            Modifier.height(56.dp).testTag("wrapped.share").semantics { contentDescription = "Share this slide as an image" },
            prefix = Lucide.Share,
        ) {
            Text("Share", style = type(16f, 700, -0.01f, 1f), maxLines = 1)
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
private fun ShareSheet(
    slide: Slide,
    contextOf: (Privacy, Boolean) -> SlideContext,
    privacy: Privacy,
    onPrivacy: (Privacy) -> Unit,
    busy: Boolean,
    onShare: (Boolean) -> Unit,
    onSave: (Boolean) -> Unit,
    onDismiss: () -> Unit,
) {
    var wallpaper by rememberSaveable { mutableStateOf(false) }
    val colors = MaterialTheme.colorScheme
    AppSheet(onDismiss, "wrapped.sheet", rememberAppSheetState(halfStop = true), haptic = false) {
        // Scrollable: on a short screen (landscape, large font) the preview
        // plus options push Save/Share past the sheet's expanded height.
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(start = 20.dp, end = 20.dp, bottom = 20.dp)) {
            Text("Share as", style = MaterialTheme.typography.titleLarge)
            if (demoDataActive()) Text(
                "Demo data — fictional, not your ERP data. The card carries a demo label.",
                Modifier.padding(top = 6.dp), color = colors.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium,
            )
            Row(Modifier.fillMaxWidth().padding(top = 14.dp), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                if (slide.canShare(privacy)) Preview(slide, contextOf(privacy, wallpaper), wallpaper, 116.dp)
                else Box(
                    Modifier.size(116.dp, 116.dp * (CONTENT_HEIGHT + FOOTER_HEIGHT) / DESIGN_WIDTH)
                        .clip(AppTheme.shapes.tile).background(colors.surfaceContainerHighest, AppTheme.shapes.tile)
                        .testTag("wrapped.sheet.preview_hidden"),
                    Alignment.Center,
                ) {
                    Text("Hidden", color = colors.onSurfaceVariant, style = MaterialTheme.typography.labelLarge)
                }
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    listOf(false to ("Story" to "With the MITAOE Mate footer"), true to ("Wallpaper" to "Just the slide")).forEach { (wall, text) ->
                        val on = wallpaper == wall
                        // A border and a check as well as the colour: dynamic colours can make the
                        // two containers look alike.
                        val shape = AppTheme.shapes.inset
                        Row(
                            Modifier.fillMaxWidth()
                                .background(if (on) colors.secondaryContainer else colors.surfaceContainerHighest, shape)
                                .border(2.dp, if (on) colors.primary else Color.Transparent, shape)
                                .selectable(on, role = Role.RadioButton) { wallpaper = wall }
                                .testTag("wrapped.sheet.${text.first.lowercase()}")
                                .padding(horizontal = 14.dp, vertical = 12.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Column(Modifier.weight(1f)) {
                                Text(text.first, color = if (on) colors.onSecondaryContainer else colors.onSurface, style = MaterialTheme.typography.titleMedium)
                                Text(text.second, color = if (on) colors.onSecondaryContainer else colors.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                            }
                            if (on) Icon(Lucide.Check, null, Modifier.size(18.dp), tint = colors.primary)
                        }
                    }
                }
            }
            Text("Privacy", Modifier.padding(top = 18.dp), color = colors.onSurfaceVariant, style = MaterialTheme.typography.labelLarge)
            FlowRow(Modifier.fillMaxWidth().padding(top = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                listOf(
                    Triple("Hide grades", privacy.grades, privacy.copy(grades = !privacy.grades)),
                    Triple("Hide name", privacy.name, privacy.copy(name = !privacy.name)),
                ).forEach { (label, on, next) ->
                    ChoiceChip(
                        selected = on,
                        onClick = { onPrivacy(next) },
                        label = label,
                        modifier = Modifier.testTag("wrapped.sheet.${label.substringAfter(' ').substringBefore(' ').lowercase()}"),
                        icon = if (on) Lucide.Check else null,
                    )
                }
            }
            val ok = slide.canShare(privacy)
            if (!ok) Text(
                "Nothing on this slide is left to show with what you're hiding.",
                Modifier.padding(top = 6.dp), color = colors.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium,
            )
            Row(Modifier.fillMaxWidth().padding(top = 16.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Button(
                    if (ok && !busy) { { onSave(wallpaper) } } else null,
                    Modifier.weight(1f).height(52.dp).testTag("wrapped.sheet.save"),
                    variant = ButtonVariant.Tonal,
                    prefix = Lucide.Download,
                ) {
                    Text("Save to Docs", maxLines = 1)
                }
                Button(
                    if (ok && !busy) { { onShare(wallpaper) } } else null,
                    Modifier.weight(1f).height(52.dp).testTag("wrapped.sheet.share"),
                    prefix = Lucide.Share,
                ) {
                    Text("Share", maxLines = 1)
                }
            }
        }
    }
}

@Composable
private fun Preview(slide: Slide, context: SlideContext, wallpaper: Boolean, width: Dp) {
    val base = LocalDensity.current.density
    val shape = AppTheme.shapes.tile
    // A picture of the slide, not a second copy of it: keep its texts, tags
    // and controls out of the semantics tree.
    Box(Modifier.size(width, width * (CONTENT_HEIGHT + FOOTER_HEIGHT) / DESIGN_WIDTH).clip(shape).border(2.dp, MaterialTheme.colorScheme.primary, shape).clearAndSetSemantics { }) {
        CompositionLocalProvider(LocalDensity provides Density(base * width.value / DESIGN_WIDTH, 1f), LocalFrame provides shareFrame(wallpaper)) {
            SlideCanvas(slide, context)
        }
    }
}

@Composable
private fun Bars(count: Int, at: Int, ink: Inks, modifier: Modifier) {
    val fill = remember { Animatable(0f) }
    val spec = MaterialTheme.motionScheme.slowEffectsSpec<Float>()
    LaunchedEffect(at) {
        fill.snapTo(0f)
        fill.animateTo(1f, spec)
    }
    Row(
        modifier.fillMaxWidth().height(3.dp).semantics { contentDescription = "Slide ${at + 1} of $count" },
        horizontalArrangement = Arrangement.spacedBy(3.dp),
    ) {
        repeat(count) { i ->
            Box(Modifier.weight(1f).fillMaxHeight().background(ink.text.copy(alpha = 0.28f), AppTheme.shapes.bar)) {
                val part = when {
                    i < at -> 1f
                    i == at -> fill.value
                    else -> 0f
                }
                if (part > 0f) Box(Modifier.fillMaxWidth(part).fillMaxHeight().background(ink.text, AppTheme.shapes.bar))
            }
        }
    }
}

@Composable
private fun Fit(modifier: Modifier, content: @Composable () -> Unit) {
    BoxWithConstraints(modifier, Alignment.TopCenter) {
        val scale = (maxWidth.value / DESIGN_WIDTH).coerceIn(MIN_SCALE, MAX_SCALE)
        val frame = Frame(min(maxWidth.value / scale, MAX_FRAME_WIDTH), maxHeight.value / scale)
        CompositionLocalProvider(
            LocalDensity provides Density(LocalDensity.current.density * scale, 1f),
            LocalFrame provides frame,
            content = content,
        )
    }
}

@Composable
internal fun SlideCanvas(slide: Slide, context: SlideContext) {
    val ink = inks(slide.ink)
    val frame = LocalFrame.current
    CompositionLocalProvider(LocalInks provides ink) {
        val footer = context.share && !context.wallpaper
        val tall = frame.height + if (footer) FOOTER_HEIGHT else 0f
        // On screen, shapes run on past the sides into a wide screen's margins, as they would off a phone's edges.
        val clip = if (context.share) Modifier.clipToBounds() else Modifier.drawWithContent {
            clipRect(-size.width, 0f, size.width * 2, size.height) { this@drawWithContent.drawContent() }
        }
        Box(Modifier.size(frame.width.dp, tall.dp).background(ink.bg).then(clip).testTag("wrapped.slide.${slide.name}")) {
            val semester = @Composable {
                if (slide.semesterLine) {
                    val line = context.shownName?.takeIf { context.share }?.let { "$it's ${context.report.semesterName}" } ?: context.report.semesterName
                    Text(
                        line,
                        Modifier.padding(start = 24.dp, end = if (demoDataActive()) 156.dp else 24.dp, top = if (context.share) 24.dp else 28.dp),
                        color = ink.text.copy(alpha = 0.85f), style = type(13f, 600, -0.01f, 1.2f), maxLines = 1, overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            if (slide.fixed) {
                Box(Modifier.size(frame.width.dp, frame.height.dp).fixedFrame(frame)) {
                    semester()
                    slide.content(this, context)
                }
            } else {
                Box(Modifier.size(frame.width.dp, frame.height.dp)) {
                    semester()
                    slide.content(this, context)
                }
            }
            // Demo badge last, over the slide: on screen, in the preview and burned into
            // every shared/saved image (wallpaper too), never cropped out by the footer.
            DemoDataBadge(Modifier.align(Alignment.TopEnd).padding(end = 16.dp, top = if (context.share) 16.dp else 24.dp))
            // Brand only: no store link until a listing is actually published
            // (docs/RED-TEAM-2.md, docs/LIFECYCLE.md D2 undecided).
            if (footer) Column(Modifier.align(Alignment.BottomStart).padding(start = 24.dp, bottom = 22.dp)) {
                Text("mitaoemate", color = ink.text, style = type(17f, 800, -0.03f, 1.1f))
            }
        }
    }
}

private fun Modifier.fixedFrame(frame: Frame) = layout { measurable, constraints ->
    val s = minOf(1f, frame.width / DESIGN_WIDTH, frame.height / CONTENT_HEIGHT)
    val w = DESIGN_WIDTH.dp.roundToPx()
    val h = CONTENT_HEIGHT.dp.roundToPx()
    val p = measurable.measure(Constraints.fixed(w, h))
    layout(constraints.maxWidth, constraints.maxHeight) {
        val x = ((constraints.maxWidth - w * s) / 2).roundToInt()
        val y = ((constraints.maxHeight - h * s) * 0.4f).roundToInt().coerceAtLeast(0)
        p.placeWithLayer(x, y) {
            scaleX = s
            scaleY = s
            transformOrigin = TransformOrigin(0f, 0f)
        }
    }
}
