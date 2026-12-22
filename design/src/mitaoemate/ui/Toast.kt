package mitaoemate.ui

import androidx.compose.animation.*
import androidx.compose.animation.core.*
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.drawscope.*
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalAccessibilityManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.*
import com.composables.icons.lucide.Check
import com.composables.icons.lucide.CircleAlert
import com.composables.icons.lucide.Info
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.TriangleAlert
import kotlin.math.abs
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.launch
import mitaoemate.data.BackgroundProblems
import mitaoemate.data.Problem
import mitaoemate.data.toasts
import mitaoemate.observability.Log
import mitaoemate.ui.system.BadgeRole
import mitaoemate.ui.system.SurfaceRole

enum class ToastTone { Neutral, Success, Warning, Error }

class ToastVisuals(
    val title: String,
    override val message: String,
    val action: Pair<String, () -> Unit>? = null,
    val tone: ToastTone = ToastTone.Neutral,
    val icon: ImageVector? = null,
) : SnackbarVisuals {
    override val actionLabel: String? = action?.first
    override val withDismissAction = false
    override val duration = if (action != null) SnackbarDuration.Long else SnackbarDuration.Short
}

private val SnackbarVisuals.lifetime get() = if (duration == SnackbarDuration.Long) 8_000 else 4_000

private val toasts = MutableSharedFlow<ToastVisuals>(extraBufferCapacity = 8, onBufferOverflow = BufferOverflow.DROP_OLDEST)

fun showToast(
    title: String,
    description: String,
    action: Pair<String, () -> Unit>? = null,
    tone: ToastTone = ToastTone.Neutral,
    icon: ImageVector? = null,
) {
    // A blank action label renders a nameless 48dp button (and buys the
    // long lifetime); a toast with no words and no usable action is just a
    // mystery icon for 4s. Drop both, as the card already guards blank
    // description/spoken text.
    val usableAction = action?.takeIf { it.first.isNotBlank() }
    if (title.isBlank() && description.isBlank() && usableAction == null) return
    // Never the title itself: callers interpolate user text into it (a saved
    // preset's name, a downloaded file's name) and the log is shareable.
    // "queued", not "shown": with no ToastHost collecting yet, or a full buffer
    // dropping the oldest, this toast may never reach the screen.
    Log.info("ui.toast", "toast queued", fields = mapOf("tone" to tone.name))
    toasts.tryEmit(ToastVisuals(title, description, usableAction, tone, icon))
}

fun showToast(problem: Problem, action: Pair<String, () -> Unit>? = null) {
    if (!problem.toasts) return
    showToast(problem.title, problem.message, action, problem.kind.toastTone(), problem.kind.icon)
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun ToastHost() {
    val host = LocalSnackbar.current
    // collect, not collectLatest: a new toast must queue behind the showing one,
    // not cancel it (and its Retry/Sign-in action) mid-read.
    LaunchedEffect(host) { toasts.collect { host.showSnackbar(it) } }
    LaunchedEffect(Unit) { BackgroundProblems.shown.collect { showToast(it) } }
    val current = host.currentSnackbarData
    DisposableEffect(current) {
        BottomDockState.toastVisible = current != null
        onDispose { BottomDockState.toastVisible = false }
    }
    // The hand-rolled timer must honour the system's accessibility timeout:
    // SnackbarHostState would, but this timer dismisses first, so a TalkBack
    // user got 4s/8s flat to hear the toast and reach its action.
    val accessibility = LocalAccessibilityManager.current
    fun lifetimeMs(data: SnackbarData): Long {
        val base = data.visuals.lifetime.toLong()
        val hasAction = (data.visuals as? ToastVisuals)?.action != null
        // Clamp into Int range: an accessibility "no timeout" answer can exceed
        // it, and the ring's lifetimeMs.toInt() then wrapped negative, which
        // tween() rejects with a crash. Never below the base lifetime either.
        return (accessibility?.calculateRecommendedTimeoutMillis(base, true, true, hasAction) ?: base)
            .coerceIn(base, Int.MAX_VALUE.toLong())
    }
    LaunchedEffect(current) {
        val data = current ?: return@LaunchedEffect
        delay(lifetimeMs(data))
        data.dismiss()
    }
    val insets = WindowInsets.safeDrawing
    val motion = MaterialTheme.motionScheme
    Box(
        Modifier.fillMaxSize().wrapContentSize(Alignment.BottomCenter)
            .windowInsetsPadding(insets.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom)).padding(bottom = Space.lg)
            .offset {
                val rest = insets.getBottom(this) + Space.lg.roundToPx()
                IntOffset(0, -(NavBarSpace.px + Space.md.roundToPx() - rest).coerceAtLeast(0))
            },
    ) {
        AnimatedContent(
            current,
            transitionSpec = {
                (slideInVertically(motion.defaultSpatialSpec()) { it } + scaleIn(motion.defaultSpatialSpec(), 0.8f) + fadeIn(motion.defaultEffectsSpec())) togetherWith
                    (scaleOut(motion.fastSpatialSpec(), 0.9f) + slideOutVertically(motion.fastSpatialSpec()) { it / 2 } + fadeOut(motion.fastEffectsSpec())) using
                    SizeTransform(clip = false)
            },
            contentAlignment = Alignment.BottomCenter,
            contentKey = { it?.visuals },
            label = "toast",
        // The exiting card stays composed through the transition: it must not
        // stay operable or announced (its action could still fire after the
        // timer dismissed it, and two live regions overlapped the next toast).
        ) { data -> if (data != null) ToastCard(data, lifetimeMs(data).toInt(), active = data === current) }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun ToastCard(data: SnackbarData, lifetimeMs: Int, active: Boolean) {
    val scheme = MaterialTheme.colorScheme
    val toast = data.visuals as? ToastVisuals
    val tones = AppTheme.tones
    val kind = toast?.tone ?: ToastTone.Neutral
    val tone = when (kind) {
        ToastTone.Neutral -> tones.accentTone
        ToastTone.Success -> tones.success
        ToastTone.Warning -> tones.warning
        ToastTone.Error -> tones.danger
    }
    val icon = toast?.icon ?: when (kind) {
        ToastTone.Neutral -> Lucide.Info
        ToastTone.Success -> Lucide.Check
        ToastTone.Warning -> Lucide.TriangleAlert
        ToastTone.Error -> Lucide.CircleAlert
    }
    // Synchronous drag state, keyed by toast so a swipe-dismissed one cannot
    // offset the next. The old Animatable + scope.launch { snapTo } per move
    // queued snaps that could land after onDragEnd had already decided from a
    // stale offset (fast flick springs back, then jumps), or cancel the settle.
    var dragX by remember(data) { mutableFloatStateOf(0f) }
    var settleJob by remember(data) { mutableStateOf<Job?>(null) }
    // A double-tap before the dismiss recomposes must not run the action twice
    // (Undo restored, then ran again against the restored state).
    var actionRan by remember(data) { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val spring = MaterialTheme.motionScheme.fastSpatialSpec<Float>()
    fun settleDrag() {
        settleJob?.cancel()
        settleJob = scope.launch { Animatable(dragX).animateTo(0f, spring) { dragX = value } }
    }
    val pop = remember(data) { Animatable(0f) }
    val left = remember(data) { Animatable(1f) }
    LaunchedEffect(data) {
        launch { pop.animateTo(1f, spring) }
        // Ring tracks the real (possibly accessibility-extended) lifetime.
        left.animateTo(0f, tween(lifetimeMs, easing = LinearEasing))
    }
    val design = AppTheme.design
    val shape = design.surface.badgeShape(
        BadgeRole.Status,
        when (kind) {
            ToastTone.Neutral -> 3
            ToastTone.Success -> 0
            ToastTone.Warning -> 1
            ToastTone.Error -> 2
        },
    )
    design.surface.Container(
        role = SurfaceRole.Toast,
        modifier = Modifier.padding(horizontal = Space.page).widthIn(max = 560.dp).testTag("toast")
            .graphicsLayer {
                translationX = dragX
                // size.width 0 would make alpha NaN (coerceIn passes NaN through).
                alpha = if (size.width > 0f) 1f - (abs(dragX) / size.width).coerceIn(0f, 1f) else 1f
            }
            .pointerInput(data, spring, active) {
                if (!active) return@pointerInput
                detectHorizontalDragGestures(
                    onDragStart = { settleJob?.cancel() },
                    onDragEnd = { if (abs(dragX) > size.width / 3f) data.dismiss() else settleDrag() },
                    onDragCancel = { settleDrag() },
                ) { _, dx -> dragX += dx }
            }
            .then(
                if (!active) Modifier.clearAndSetSemantics {}
                else Modifier.semantics {
                    // The live-region node itself must carry the words: title/message
                    // are unmerged descendants, so a bare liveRegion announced nothing.
                    val spoken = listOfNotNull(toast?.title?.takeIf { it.isNotBlank() }, data.visuals.message.takeIf { it.isNotBlank() })
                        .joinToString(". ")
                    if (spoken.isNotBlank()) contentDescription = spoken
                    liveRegion = if (kind == ToastTone.Error) LiveRegionMode.Assertive else LiveRegionMode.Polite
                    // Swipe is the only other dismiss path, and it is not available
                    // to TalkBack/switch users.
                    customActions = listOf(CustomAccessibilityAction("Dismiss") { data.dismiss(); true })
                },
            ),
        shape = design.surface.containerShape(SurfaceRole.Toast, design.shapes.extraLargeIncreased),
        fill = scheme.surfaceContainerHighest,
        borderColor = null,
        onClick = null,
        padding = PaddingValues(start = 8.dp, end = if (toast?.action != null) 10.dp else Space.lg, top = 8.dp, bottom = 8.dp),
    ) {
        Row(
            horizontalArrangement = Arrangement.spacedBy(Space.md),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(
                Modifier.size(48.dp).drawWithCache {
                    val width = 2.dp.toPx()
                    val ring = Path().apply { addOutline(shape.createOutline(Size(size.width - width, size.height - width), layoutDirection, this@drawWithCache)) }
                    val measure = PathMeasure().apply { setPath(ring, true) }
                    val length = measure.length
                    val top = (0 until 72).minBy { measure.getPosition(length * it / 72).y } * length / 72
                    val clockwise = measure.getPosition((top + length / 36) % length).x > measure.getPosition(top).x
                    val stroke = Stroke(width, cap = StrokeCap.Round)
                    val rest = Path()
                    onDrawBehind {
                        translate(width / 2, width / 2) {
                            drawPath(ring, tone.base.copy(alpha = 0.18f), style = stroke)
                            val l = length * left.value
                            val from = if (clockwise) top else (top - l + length) % length
                            rest.reset()
                            measure.getSegment(from, minOf(from + l, length), rest)
                            if (from + l > length) measure.getSegment(0f, from + l - length, rest, false)
                            drawPath(rest, tone.base, style = stroke)
                        }
                    }
                },
                Alignment.Center,
            ) {
                Box(
                    Modifier.size(40.dp)
                        .graphicsLayer {
                            scaleX = 0.3f + 0.7f * pop.value
                            scaleY = scaleX
                            rotationZ = -90f * (1f - pop.value)
                        }
                        .background(tone.base, shape),
                    Alignment.Center,
                ) { Icon(icon, null, Modifier.size(20.dp), tint = scheme.surfaceContainerHighest) }
            }
            Column(Modifier.weight(1f, fill = false), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                // Guarded like the description below: a blank title otherwise
                // still occupied a titleMedium line above the description.
                toast?.title?.takeIf { it.isNotBlank() }?.let {
                    Text(it, Modifier.testTag("toast.title"), style = MaterialTheme.typography.titleMediumEmphasized, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                if (data.visuals.message.isNotBlank()) {
                    Text(
                        data.visuals.message,
                        Modifier.testTag("toast.description"),
                        style = MaterialTheme.typography.bodyMedium,
                        color = scheme.onSurfaceVariant,
                        maxLines = 3,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            toast?.action?.let { (label, run) ->
                FilledTonalButton(
                    {
                        if (!actionRan) {
                            actionRan = true
                            data.dismiss()
                            run()
                        }
                    },
                    Modifier.heightIn(min = 48.dp).testTag("toast.action"), // was 40dp (P1 #10)
                    // Disabled while exiting, so keyboard focus cannot land on
                    // (or Enter) a toast that has already been dismissed.
                    enabled = active,
                    shape = CircleShape,
                    colors = ButtonDefaults.filledTonalButtonColors(containerColor = tone.subtle, contentColor = tone.onSubtle),
                    contentPadding = PaddingValues(horizontal = 18.dp),
                ) { Text(label, style = MaterialTheme.typography.labelLargeEmphasized) }
            }
        }
    }
}
