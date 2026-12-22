package mitaoemate

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.border
import androidx.compose.foundation.focusable
import androidx.compose.ui.focus.focusProperties
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.changedToUpIgnoreConsumed
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.testTag
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.onLongClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.Velocity
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import mitaoemate.ui.Feature
import mitaoemate.ui.FloatingNavBar
import mitaoemate.ui.FloatingNavBarPad
import mitaoemate.ui.appStrings
import mitaoemate.ui.rememberHaptics

@Stable
class NavBarScrollState(private val scope: CoroutineScope) {
    var offset by mutableFloatStateOf(0f)
        private set

    private var snapJob: Job? = null

    private var limitState by mutableFloatStateOf(0f)

    var limit: Float
        get() = limitState
        set(value) {
            // A smaller bar (rotation, font scale, re-measure after dispose) must not
            // leave offset past the new limit: the bar would sit further than hidden
            // and onPostFling's offset>=limit guard would never snap it back. A snap
            // aimed at the old limit is cancelled for the same reason.
            val next = if (value.isFinite()) value.coerceAtLeast(0f) else 0f
            // Only a changed limit interrupts a snap: re-setting the same limit
            // (a re-measure during the animation) used to re-aim it at the nearer
            // edge, reversing a fling-decided snap back the way it came.
            val changed = next != limitState
            val wasSnapping = changed && snapJob?.isActive == true
            if (changed) snapJob?.cancel()
            limitState = next
            if (offset > next) offset = next
            // Cancelling the snap alone left the bar stuck half-hidden until the
            // next scroll/fling: settle to the nearer edge under the new limit.
            if (wasSnapping && next > 0f && offset > 0f && offset < next) {
                snapTo(navBarSnapTarget(offset, next, 0f))
            }
        }

    private fun snapTo(target: Float) {
        snapJob?.cancel()
        snapJob = scope.launch {
            val anim = Animatable(offset)
            anim.animateTo(target, spring(dampingRatio = 0.9f, stiffness = 1400f)) { offset = value }
        }
    }

    fun show() {
        snapJob?.cancel()
        offset = 0f
    }

    val connection: NestedScrollConnection = object : NestedScrollConnection {
        override fun onPreScroll(available: Offset, source: NestedScrollSource): Offset {
            // A zero-y delta (horizontal pager, sideways list) is not the finger taking
            // over the bar: cancelling the snap for it left the bar stuck half-hidden.
            if (limit <= 0f || available.y == 0f || !available.y.isFinite()) return Offset.Zero
            snapJob?.cancel()
            offset = (offset - available.y).coerceIn(0f, limit)
            return Offset.Zero
        }

        override suspend fun onPostFling(consumed: Velocity, available: Velocity): Velocity {
            if (limit <= 0f || offset <= 0f || offset >= limit) return Velocity.Zero
            snapTo(navBarSnapTarget(offset, limit, available.y))
            return Velocity.Zero
        }
    }
}

/** Where a partly-hidden bar settles after a fling: a decisive fling wins over position
 *  (positive y = finger moving down = bring the bar back), else the nearer edge. */
internal fun navBarSnapTarget(offset: Float, limit: Float, velocityY: Float): Float = when {
    // A non-finite limit/offset must settle shown, never propagate NaN into the
    // bar's translation (a NaN offset renders nowhere and never snaps back).
    !limit.isFinite() || limit <= 0f || !offset.isFinite() -> 0f
    velocityY > 400f -> 0f
    velocityY < -400f -> limit
    offset > limit * 0.5f -> limit
    else -> 0f
}

@Composable
fun rememberNavBarScrollState(): NavBarScrollState {
    val scope = rememberCoroutineScope()
    return remember(scope) { NavBarScrollState(scope) }
}

@Composable
fun NavBar(
    tabs: List<Feature>,
    selectedIndex: Int,
    position: () -> Float,
    scroll: NavBarScrollState,
    onSelect: (Int) -> Unit,
    onScrubStart: () -> Unit,
    onScrub: (Float) -> Unit,
    onScrubEnd: (Int) -> Unit,
    onEdit: () -> Unit,
    modifier: Modifier = Modifier,
) {
    if (tabs.isEmpty()) return
    val strings = appStrings
    // Feature labels are defined in their own modules (English); the shell shows the
    // localised nav label for known ids, so hi/mr reaches every theme's nav renderer.
    val localizedTabs = remember(tabs, strings) {
        tabs.map { f -> strings.featureLabel(f.id)?.let { f.copy(label = it) } ?: f }
    }
    val haptics = rememberHaptics()
    val scope = rememberCoroutineScope()

    val latestTabs by rememberUpdatedState(tabs)
    val latestSelected by rememberUpdatedState(selectedIndex)
    val latestPosition by rememberUpdatedState(position)
    val latestSelect by rememberUpdatedState(onSelect)
    val latestScrubStart by rememberUpdatedState(onScrubStart)
    val latestScrub by rememberUpdatedState(onScrub)
    val latestScrubEnd by rememberUpdatedState(onScrubEnd)
    val latestEdit by rememberUpdatedState(onEdit)

    // Row/pager lay tabs out right-to-left in RTL, but pointer x is physical: mirror it
    // before mapping to a tab index, else taps and scrubs land on the mirrored tab.
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
    // Fully scrolled away the bar is invisible; keep it out of the semantics tree too,
    // else TalkBack can focus and activate tabs that are not on screen.
    val hidden by remember(scroll) { derivedStateOf { scroll.limit > 0f && scroll.offset >= scroll.limit - 1f } }
    var trackWidthPx by remember { mutableIntStateOf(0) }
    var dragging by remember { mutableStateOf(false) }
    var dragVelocity by remember { mutableFloatStateOf(0f) }

    val dragLift = animateFloatAsState(
        if (dragging) 1f else 0f,
        spring(dampingRatio = 0.85f, stiffness = 1600f),
        label = "nav.dragLift",
    )

    FloatingNavBar(
        tabs = localizedTabs,
        position = position,
        modifier = modifier
            .graphicsLayer { translationY = scroll.offset }
            .then(if (hidden) Modifier.clearAndSetSemantics {} else Modifier)
            // Semantics alone left the scrolled-away bar keyboard-focusable:
            // Tab landed on invisible tabs and Enter switched screens.
            .focusProperties { canFocus = !hidden }
            .testTag("nav.bar"),
        trackModifier = Modifier
            .selectableGroup()
            .onSizeChanged { trackWidthPx = it.width }
            .pointerInput(tabs.size, rtl, hidden) {
                // Translated off-screen is not untouchable: the strip still
                // sat in the parent's bounds and ate taps meant for content.
                if (hidden) return@pointerInput
                val count = tabs.size
                val last = count - 1
                val slop = viewConfiguration.touchSlop * 0.65f
                val longPressMs = viewConfiguration.longPressTimeoutMillis

                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false)
                    val padPx = FloatingNavBarPad.toPx()
                    val trackW = (trackWidthPx - padPx * 2f).coerceAtLeast(1f)
                    val slotWidth = trackW / count
                    fun mx(x: Float): Float = if (rtl) trackWidthPx - x else x
                    fun xToPos(x: Float): Float = if (x.isFinite()) ((mx(x) - padPx - slotWidth * 0.5f) / slotWidth).coerceIn(0f, last.toFloat()) else latestSelected.coerceIn(0, last).toFloat()
                    val downIndex = ((mx(down.position.x) - padPx) / slotWidth).toInt().coerceIn(0, last)

                    var isDragging = false
                    var longPressed = false
                    var cancelled = false
                    var anchorOffset = 0f
                    // coerceIn passes NaN through, and roundToInt(NaN) throws mid-gesture.
                    fun safePosition(): Float = latestPosition().takeIf { it.isFinite() }?.coerceIn(0f, last.toFloat()) ?: latestSelected.coerceIn(0, last).toFloat()
                    var currentDragPos = safePosition()
                    var lastTickIndex = currentDragPos.roundToInt()
                    val tracker = VelocityTracker().apply { addPosition(down.uptimeMillis, down.position) }

                    val longPressJob = scope.launch {
                        delay(longPressMs)
                        if (!isDragging) {
                            longPressed = true
                            haptics.longPress()
                            latestEdit()
                        }
                    }

                    var finished = false
                    try {
                        while (true) {
                            val event = awaitPointerEvent(PointerEventPass.Main)
                            val change = event.changes.firstOrNull { it.id == down.id } ?: break
                            if (change.changedToUpIgnoreConsumed()) {
                                tracker.addPosition(change.uptimeMillis, change.position)
                                if (isDragging || longPressed) change.consume()
                                finished = true
                                break
                            }
                            if (longPressed) continue

                            val dx = change.position.x - down.position.x
                            val dy = change.position.y - down.position.y
                            if (!isDragging) {
                                if (abs(dx) > slop && abs(dx) >= abs(dy)) {
                                    longPressJob.cancel()
                                    isDragging = true
                                    dragging = true
                                    val startPos = safePosition()
                                    // Grab smoothly without a harsh snap if touched slightly off-center.
                                    anchorOffset = (startPos - xToPos(down.position.x)).coerceIn(-0.45f, 0.45f)
                                    currentDragPos = (xToPos(change.position.x) + anchorOffset).coerceIn(0f, last.toFloat())
                                    lastTickIndex = currentDragPos.roundToInt()
                                    latestScrubStart()
                                    latestScrub(currentDragPos)
                                    change.consume()
                                } else if (abs(dy) > slop && abs(dy) > abs(dx)) {
                                    longPressJob.cancel()
                                    cancelled = true
                                    break
                                }
                            } else {
                                tracker.addPosition(change.uptimeMillis, change.position)
                                val nextPos = (xToPos(change.position.x) + anchorOffset).coerceIn(0f, last.toFloat())
                                dragVelocity = nextPos - currentDragPos
                                currentDragPos = nextPos
                                val slot = nextPos.roundToInt()
                                if (slot != lastTickIndex) {
                                    lastTickIndex = slot
                                    haptics.tick()
                                }
                                latestScrub(nextPos)
                                change.consume()
                            }
                        }
                        // finished stays false when the loop breaks without an up
                        // (pointer vanished, vertical cancel): that is not a tap, and
                        // a scrub ending that way returns to the open tab, not the
                        // projected one.
                    } finally {
                        longPressJob.cancel()
                        dragging = false
                        dragVelocity = 0f
                        // Ends the scrub even when the bar leaves mid-drag (a screen pushed, the tabs
                        // edited), else the shell keeps scrubbing; then it glides back to the open tab.
                        if (isDragging) {
                            // A degenerate tracker (identical timestamps) can report
                            // NaN/Infinity, and roundToInt of either throws here.
                            val rawVx = if (rtl) -tracker.calculateVelocity().x else tracker.calculateVelocity().x
                            val vxSlots = (rawVx / slotWidth).takeIf { it.isFinite() } ?: 0f
                            val projected = (currentDragPos + vxSlots * 0.14f).roundToInt().coerceIn(0, last)
                            if (finished && projected != lastTickIndex) haptics.tick()
                            latestScrubEnd(if (finished) projected else latestSelected)
                        }
                    }

                    if (finished && !isDragging && !longPressed && !cancelled) {
                        haptics.tick()
                        if (downIndex in latestTabs.indices) latestSelect(downIndex)
                    }
                }
            },
        lift = { dragLift.value },
        dragVelocity = { dragVelocity },
        filledIcon = { navFilledIcon(it.id, it.icon) },
        itemModifier = { index, feature ->
            // Keyboard/D-pad: semantics onClick alone is not focusable, so tabs were
            // unreachable without touch/TalkBack. Focusable + Enter/Space to select,
            // Menu for the long-press edit, ring while focused.
            val interaction = remember(index, feature.id) { androidx.compose.foundation.interaction.MutableInteractionSource() }
            val focused by interaction.collectIsFocusedAsState()
            // Auto-repeat guard: holding Enter/Space/Menu re-fired select/edit on
            // every repeat KeyDown (haptics buzzing, the tabs editor re-pushed).
            // One fire per physical press; the KeyUp (or losing focus mid-hold,
            // after which no KeyUp reaches this tab) re-arms it.
            var heldKey by remember(index, feature.id) { mutableStateOf<Key?>(null) }
            LaunchedEffect(focused) { if (!focused) heldKey = null }
            Modifier
                .testTag("tab.${feature.id}")
                .onPreviewKeyEvent { event ->
                    when (event.key) {
                        Key.Enter, Key.NumPadEnter, Key.Spacebar, Key.DirectionCenter, Key.Menu -> {
                            if (event.type == KeyEventType.KeyUp) {
                                if (heldKey == event.key) heldKey = null
                            } else if (event.type == KeyEventType.KeyDown && heldKey != event.key) {
                                heldKey = event.key
                                if (event.key == Key.Menu) {
                                    haptics.longPress(); latestEdit()
                                } else {
                                    haptics.tick(); latestSelect(index)
                                }
                            }
                            true
                        }
                        else -> false
                    }
                }
                .focusable(interactionSource = interaction)
                .then(if (focused) Modifier.border(2.dp, MaterialTheme.colorScheme.primary, CircleShape) else Modifier)
                .semantics(mergeDescendants = true) {
                    role = Role.Tab
                    selected = index == latestSelected
                    contentDescription = feature.label
                    onClick(label = null) {
                        haptics.tick()
                        latestSelect(index)
                        true
                    }
                    onLongClick(label = strings.editTabs) {
                        haptics.longPress()
                        latestEdit()
                        true
                    }
                }
        },
    )
}
