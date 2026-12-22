package mitaoemate.features.settings

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.drawOutline
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.layout.positionInParent
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.*
import androidx.compose.ui.zIndex
import com.composables.icons.lucide.ArrowLeft
import com.composables.icons.lucide.ArrowRight
import com.composables.icons.lucide.CircleMinus
import com.composables.icons.lucide.GripVertical
import com.composables.icons.lucide.Info
import com.composables.icons.lucide.Lock
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Plus
import com.composables.icons.lucide.RotateCcw
import com.composables.icons.lucide.Trash2
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import mitaoemate.core.SettingChange
import mitaoemate.core.defaultSettings
import mitaoemate.core.navTabsAdd
import mitaoemate.core.navTabsMax
import mitaoemate.core.navTabsMove
import mitaoemate.core.navTabsNormalize
import mitaoemate.core.navTabsRemove
import mitaoemate.data.AppScope
import mitaoemate.data.AppStore
import mitaoemate.data.Settings
import mitaoemate.observability.Log
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Button
import mitaoemate.ui.ButtonSize
import mitaoemate.ui.ButtonVariant
import mitaoemate.ui.Feature
import mitaoemate.ui.IconAction
import mitaoemate.ui.MORE
import mitaoemate.ui.Page
import mitaoemate.ui.Pips
import mitaoemate.ui.ToastTone
import mitaoemate.ui.autoMirrored
import mitaoemate.ui.nums
import mitaoemate.ui.rememberHaptics
import mitaoemate.ui.showToast
import mitaoemate.ui.system.IconActionKind
import mitaoemate.ui.tappable

private const val COLUMNS = 3

/** The LazyColumn index of the "Add to the bar" header, which an empty slot scrolls to. */
private const val ADD_HEADER_INDEX = 3

private fun ordinal(i: Int) = listOf("1st", "2nd", "3rd").getOrElse(i) { "${i + 1}th" }

/**
 * [nextVisible] as edited in this screen, merged back into the saved [raw] list.
 *
 * The editor only shows tabs that are currently available tab choices; [raw] can also hold
 * tabs it cannot show (unavailable right now, not a tab choice, or unknown to this build).
 * Saving the filtered visible list as-is would permanently delete those hidden tabs, so
 * they keep their slots here. A removed tab's slot drops out (refilling every visible
 * slot in edited order instead pulled later tabs ahead of hidden ones: removing the
 * first of [a, b, hidden, more] saved [b, more, hidden], stranding hidden after More
 * for when it becomes available again); the remaining visible slots refill in edited
 * order, and an added tab inserts where the edited order puts it — before the next
 * remaining tab, or before a hidden More so More stays last.
 */
private fun mergeVisibleTabs(raw: List<String>, nextVisible: List<String>, visibleIds: Set<String>): List<String> {
    // Distinct first: a duplicated id in nextVisible (navTabsAdd's normalize can
    // append a hidden More the raw list already holds) otherwise inserted a
    // second copy, and Rust's dedupe then made the landed check report a
    // successful write as "Tabs not saved". An id already in raw — hidden
    // included — is never an addition; its slot is already kept below.
    val next = nextVisible.distinct()
    val rawVisible = raw.filter { it in visibleIds }
    val remaining = next.filter { it in rawVisible }
    val added = next.filter { it !in raw }
    val refill = remaining.iterator()
    var result = raw.mapNotNull { id ->
        when {
            id !in visibleIds -> id
            // hasNext guard: a duplicated visible id in raw has more slots
            // than remaining has refills; the extra slot drops instead of
            // throwing NoSuchElementException mid-save.
            id in next -> if (refill.hasNext()) refill.next() else null
            else -> null
        }
    }
    for (id in added) {
        val following = next.drop(next.indexOf(id) + 1).firstOrNull { it in rawVisible }
        val at = when {
            following != null -> result.indexOf(following)
            MORE !in visibleIds && MORE in result -> result.indexOf(MORE)
            else -> result.size
        }
        result = result.toMutableList().apply { add(at, id) }
    }
    return result
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun TabsScreen() {
    val env = LocalSettingsEnv.current
    // The saved list, unfiltered. env.navTabs() is the display list (available tab choices
    // only, defaults when empty); editing and saving that would delete every saved tab the
    // editor cannot show. So the editor edits the visible subset of the raw list and merges
    // each edit back into it (see mergeVisibleTabs).
    val rawSaved = Settings.current.navTabs
    fun visibleTabIds() = env.tabChoices.filter { env.featureAvailable(it) }.mapTo(HashSet()) { it.id }
    val visibleIds = visibleTabIds()
    val max = remember { navTabsMax().toInt() }
    val haptics = rememberHaptics()
    val scope = rememberCoroutineScope()
    val listState = rememberLazyListState()
    val gapPx = with(LocalDensity.current) { ListItemDefaults.SegmentedGap.toPx() }

    // Settings.set lands with Rust's next push; until then the screen shows its own edit.
    // Pending is the raw list as sent, hidden tabs included.
    var pending by remember { mutableStateOf<List<String>?>(null) }
    // Only the push that matches the pending edit clears it: an earlier edit landing must
    // not drop a newer pending edit that later saves merge into.
    LaunchedEffect(rawSaved) { if (pending == rawSaved) pending = null }
    // The visible order while a row is held, saved once on release.
    var dragOrder by remember { mutableStateOf<List<String>?>(null) }
    var dragFrom by remember { mutableStateOf<List<String>>(emptyList()) }
    var lifted by remember { mutableStateOf<String?>(null) }
    var dragOffset by remember { mutableFloatStateOf(0f) }
    var settle by remember { mutableStateOf<Job?>(null) }
    val heights = remember { mutableMapOf<String, Int>() }

    // Normalized for display and merging: a stored list Rust never cleaned
    // (legacy/tampered file: no "more", duplicates, over the cap) otherwise
    // showed no locked More row, and a merge that appended More past the cap
    // was truncated by Rust's write normalize — silently dropping the fifth
    // tab while the landed check reported "Tabs not saved".
    val rawTabs = pending ?: navTabsNormalize(rawSaved)
    // Distinct: a duplicated visible id in the stored raw list (mergeVisibleTabs
    // already anticipates one) would otherwise render two rows with the same
    // key(id), share one heights/drag identity, and remove as a pair. The
    // extra raw slot still counts against the cap until the next save's merge
    // drops it.
    val tabs = dragOrder ?: rawTabs.filter { it in visibleIds }.distinct()
    val latestTabs by rememberUpdatedState(tabs)
    // The drag callbacks are captured by pointerInput, so saves merge into the latest raw
    // list, not the one from the composition that created the gesture.
    val latestRawTabs by rememberUpdatedState(rawTabs)
    // Hidden tabs still occupy slots in the saved list, so they count against the cap:
    // adding past it would let Rust's normalize truncate the merged list and drop a tab.
    val full = rawTabs.size >= max
    val inBar = tabs.mapNotNull { env.featureById(it) }
    var activeId by remember { mutableStateOf(tabs.firstOrNull() ?: MORE) }
    // Undo/reset/external pushes can leave activeId naming a tab no longer in the
    // bar; fall back to the first tab so the preview pill and the rows' "current"
    // highlight agree instead of the preview showing tab 0 with no row current.
    val effectiveActiveId = activeId.takeIf { it in tabs } ?: tabs.firstOrNull() ?: MORE
    val active = inBar.indexOfFirst { it.id == effectiveActiveId }.coerceAtLeast(0)
    // Bumped by every save from this screen, so a queued Undo toast can tell whether
    // the list it would restore is still the latest edit (see undoable).
    var editSeq by remember { mutableIntStateOf(0) }
    var selected by remember { mutableStateOf<String?>(null) }

    fun saveRaw(nextRawIn: List<String>) {
        // Write exactly what Rust's normalize will store, or the landed
        // check below compares against a list that can never come back
        // (Undo restoring a pre-normalize stored list always "failed").
        val nextRaw = navTabsNormalize(nextRawIn)
        editSeq++
        pending = nextRaw
        // Await and verify, not fire-and-forget: a failed write (store never
        // loaded, disk full — Rust then returns the old list) otherwise left
        // pending showing tabs that never saved, and every later edit merged
        // into that phantom list. Only the latest edit rolls back; an older
        // write landing/failing must not drop a newer pending edit.
        AppScope.launch {
            val landed = Settings.apply(SettingChange.NavTabs(nextRaw)) &&
                AppStore.flow.value.settings.navTabs == nextRaw
            if (!landed && pending == nextRaw) {
                pending = null
                // The edit (and any "Removed …" toast) just rolled back; say
                // so instead of leaving that toast as the last word.
                showToast("Tabs not saved", "The tab bar could not be written", tone = ToastTone.Warning)
            }
        }
        // Count only: the raw list can carry hidden IDs from a stored file,
        // and raw stored strings do not belong in the log line.
        Log.info("ui.settings", "tabs ${nextRaw.size}")
    }

    // Relative edits (add/remove/move) must read the latest list at tap time,
    // not this composition's snapshot: two taps before a recompose would both
    // transform the same list, and the second save's merge would resurrect a
    // tab the first tap removed (or drop one it added). Pending is written
    // synchronously by saveRaw, so it is already current for the second tap.
    fun currentRaw(): List<String> = pending ?: latestRawTabs
    fun currentTabs(): List<String> = dragOrder ?: currentRaw().filter { it in visibleTabIds() }.distinct()

    /** Saves an edit to the visible tabs, preserving the hidden ones in the raw list. */
    fun save(nextVisible: List<String>) {
        saveRaw(mergeVisibleTabs(currentRaw(), nextVisible, visibleTabIds()))
    }

    /** [nextRaw] is a raw list; Undo restores the exact raw list from before, hidden tabs included. */
    fun undoable(nextRawIn: List<String>, title: String, description: String, icon: ImageVector?) {
        val beforeRaw = navTabsNormalize(currentRaw())
        val nextRaw = navTabsNormalize(nextRawIn)
        saveRaw(nextRaw)
        val seq = editSeq
        // Toasts queue: remove A, remove B, then tap Undo on A's toast would restore
        // the list from before A and silently undo B's removal too. Only the latest
        // edit is undoable; an older toast's Undo expires instead.
        showToast(title, description, "Undo" to {
            // editSeq only counts this screen's saves: an external push (or a
            // rolled-back write) since then also expires the Undo, or it
            // would restore beforeRaw over a list it never saw.
            if (editSeq == seq && currentRaw() == nextRaw) saveRaw(beforeRaw)
            else showToast("Undo expired", "Tabs changed since then", tone = ToastTone.Warning)
        }, icon = icon)
    }

    // Delta, not an absolute index: the row's index is a composition snapshot,
    // so two Left taps before a recompose both targeted the same slot and the
    // second was a no-op. The current position is read at tap time instead.
    fun move(id: String, delta: Int) {
        val current = currentTabs()
        val from = current.indexOf(id)
        if (from < 0) return
        val next = navTabsMove(current, id, from + delta)
        if (next == current) return
        haptics.tick()
        save(next)
    }

    fun remove(id: String) {
        val current = currentTabs()
        val next = navTabsRemove(current, id)
        if (next == current) return
        val f = env.featureById(id)
        haptics.tick()
        if (selected == id) selected = null
        if (activeId == id) activeId = if (next.isEmpty()) MORE else next[current.indexOf(id).coerceIn(0, next.lastIndex)]
        undoable(mergeVisibleTabs(currentRaw(), next, visibleTabIds()), "Removed ${f?.label ?: id}", "", f?.icon)
    }

    fun add(id: String) {
        // The cap applies to the raw list: a hidden tab's slot is not free to take.
        // Read at tap time (see currentTabs): the composition's `full` is stale
        // for a second add tapped before the first one's recompose.
        if (currentRaw().size >= max) {
            haptics.reject()
            return
        }
        val current = currentTabs()
        val next = navTabsAdd(current, id)
        if (next == current) {
            haptics.reject()
            return
        }
        haptics.confirm()
        activeId = id
        save(next)
    }

    fun reset() {
        // Reset is the one edit that replaces the raw list outright, hidden tabs included;
        // its Undo (in undoable) still restores the exact list from before.
        val next = defaultSettings().navTabs
        if (next == currentRaw()) {
            haptics.reject()
            return
        }
        haptics.confirm()
        selected = null
        if (activeId !in next) activeId = next.firstOrNull() ?: MORE
        undoable(next, "Tabs reset", next.mapNotNull { env.featureById(it)?.label }.joinToString(", "), Lucide.RotateCcw)
    }

    fun settleDrag(id: String) {
        settle = scope.launch {
            animate(dragOffset, 0f, animationSpec = tween(180, easing = FastOutSlowInEasing)) { v, _ -> dragOffset = v }
            if (lifted == id) lifted = null
        }
    }

    fun endDrag(id: String) {
        val order = dragOrder ?: return
        if (order != dragFrom) save(order)
        dragOrder = null
        settleDrag(id)
    }

    /** A cancelled gesture (system interruption, parent intercept) reverts: it is not a drop. */
    fun cancelDrag(id: String) {
        if (dragOrder == null) return
        dragOrder = null
        settleDrag(id)
    }

    // Swaps the held row past a neighbour once it is dragged over half of it, keeping it under the finger.
    fun dragBy(id: String, dy: Float) {
        var order = dragOrder ?: return
        dragOffset += dy
        // Loop, not one swap per event: a fast drag delivers one large dy, and
        // swapping once left the row rendered several slots from its saved
        // order — releasing then saved a one-step move and settled the rest
        // as a long slide back. An unmeasured neighbour (height 0) must not
        // swap at all: its threshold is 0, so any dy would cascade past it.
        while (true) {
            val i = order.indexOf(id)
            if (i < 0) break
            val above = order.getOrNull(i - 1)
            val below = order.getOrNull(i + 1)
            val belowH = below?.let { heights[it] } ?: 0
            val aboveH = above?.let { heights[it] } ?: 0
            // Threshold is half the slot pitch (height + gap), not half the
            // height: subtracting the full pitch after a swap at height/2
            // left the offset past the reverse threshold by up to the gap,
            // so the loop would swap back and forth forever.
            // A move Rust refuses (order unchanged) must break, not subtract
            // the pitch and re-test: that looped ticking haptics and walked
            // the offset a full pitch past the row it never swapped with.
            val moved = when {
                below != null && belowH > 0 && dragOffset > (belowH + gapPx) / 2f -> {
                    val next = navTabsMove(order, id, i + 1)
                    if (next == order) break
                    order = next
                    dragOrder = order
                    dragOffset -= belowH + gapPx
                    true
                }
                above != null && aboveH > 0 && dragOffset < -(aboveH + gapPx) / 2f -> {
                    val next = navTabsMove(order, id, i - 1)
                    if (next == order) break
                    order = next
                    dragOrder = order
                    dragOffset += aboveH + gapPx
                    true
                }
                else -> break
            }
            if (moved) haptics.tick()
        }
        // Clamp at the ends after swapping, in the same event: clamping only
        // when the row started the event at an end let a swap into the end
        // leave a large beyond-end offset that the next event snapped to 0.
        val i = order.indexOf(id)
        if (i == 0) dragOffset = dragOffset.coerceAtLeast(0f)
        if (i == order.lastIndex) dragOffset = dragOffset.coerceAtMost(0f)
    }

    Page("Tabs in the bar", "settings.tabs", actions = {
        Button({ reset() }, Modifier.testTag("settings.tabs.reset"), variant = ButtonVariant.Ghost, size = ButtonSize.Sm, prefix = Lucide.RotateCcw) {
            Text("Reset")
        }
    }) { padding ->
        val available = env.tabChoices.filter { it.id !in tabs && env.featureAvailable(it) }
        val tiles = available
        LazyColumn(state = listState, contentPadding = padding) {
            item("preview") {
                BarStage(inBar, active) { i ->
                    haptics.tick()
                    activeId = inBar[i].id
                }
            }
            item("bar.header") {
                Row(Modifier.fillMaxWidth().padding(start = 32.dp, end = 32.dp, top = 16.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text("In the bar", Modifier.weight(1f).semantics { heading() }, style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.primary)
                    // Counted on the raw list, so a hidden tab's slot never looks free.
                    Pips(rawTabs.size, max, Modifier.width((max * 10).dp))
                    Spacer(Modifier.width(8.dp))
                    Text("${rawTabs.size} of $max", style = MaterialTheme.typography.labelMedium.nums(), color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
            }
            item("bar.rows") {
                val slots = (max - rawTabs.size).coerceAtLeast(0)
                val count = tabs.size + slots
                Column(Modifier.padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(ListItemDefaults.SegmentedGap)) {
                    tabs.forEachIndexed { i, id ->
                        val f = env.featureById(id) ?: return@forEachIndexed
                        key(id) {
                            TabRow(
                                feature = f,
                                index = i,
                                last = tabs.lastIndex,
                                shape = ListItemDefaults.segmentedShapes(i, count).shape,
                                current = id == effectiveActiveId,
                                open = selected == id,
                                lifted = lifted == id,
                                offset = { if (lifted == id) dragOffset else 0f },
                                onToggle = {
                                    haptics.tick()
                                    selected = if (selected == id) null else id
                                    activeId = id
                                },
                                onMove = { delta -> move(id, delta) },
                                onRemove = { remove(id) },
                                onHeight = { heights[id] = it },
                                grip = Modifier.pointerInput(id) {
                                    detectDragGestures(
                                        onDragStart = {
                                            settle?.cancel()
                                            dragFrom = latestTabs
                                            dragOrder = latestTabs
                                            lifted = id
                                            dragOffset = 0f
                                            haptics.threshold()
                                        },
                                        onDragEnd = { endDrag(id) },
                                        onDragCancel = { cancelDrag(id) },
                                    ) { change, amount ->
                                        change.consume()
                                        dragBy(id, amount.y)
                                    }
                                },
                            )
                        }
                    }
                    repeat(slots) { s ->
                        EmptySlot(s, ListItemDefaults.segmentedShapes(tabs.size + s, count).shape) {
                            scope.launch { listState.animateScrollToItem(ADD_HEADER_INDEX) }
                        }
                    }
                }
                Text(
                    "More always stays: it holds everything else. Long-press the bar anywhere to come back here.",
                    Modifier.padding(start = 32.dp, top = 8.dp, end = 32.dp),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            item("add.header") {
                Row(Modifier.fillMaxWidth().padding(start = 32.dp, end = 32.dp, top = 24.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text("Add to the bar", Modifier.weight(1f).semantics { heading() }, style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.primary)
                    Text(if (available.isEmpty()) "All in the bar" else "${available.size} available", style = MaterialTheme.typography.labelMedium.nums(), color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
            }
            if (full && available.isNotEmpty()) item("add.full") { FullBanner(Modifier.animateItem()) }
            if (tiles.isNotEmpty()) {
                item("add.tiles") {
                    Column(
                        Modifier.animateItem().padding(horizontal = 16.dp, vertical = 8.dp).clip(MaterialTheme.shapes.extraLarge),
                        verticalArrangement = Arrangement.spacedBy(ListItemDefaults.SegmentedGap),
                    ) {
                        tiles.chunked(COLUMNS).forEach { row ->
                            Row(horizontalArrangement = Arrangement.spacedBy(ListItemDefaults.SegmentedGap)) {
                                row.forEach { f -> AddTile(f, !full, Modifier.weight(1f)) { add(f.id) } }
                                repeat(COLUMNS - row.size) { Spacer(Modifier.weight(1f)) }
                            }
                        }
                    }
                }
            }
            item("end") { Spacer(Modifier.height(16.dp)) }
        }
    }
}

/**
 * One tab in the bar: a grip to drag, a tap for Left / Right / Remove, and the same three as
 * TalkBack actions so nothing needs the gesture.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun TabRow(
    feature: Feature,
    index: Int,
    last: Int,
    shape: Shape,
    current: Boolean,
    open: Boolean,
    lifted: Boolean,
    offset: () -> Float,
    onToggle: () -> Unit,
    onMove: (Int) -> Unit,
    onRemove: () -> Unit,
    onHeight: (Int) -> Unit,
    grip: Modifier,
) {
    val scheme = MaterialTheme.colorScheme
    val tones = AppTheme.tones
    val id = feature.id
    val locked = id == MORE
    // The bar lays out right-to-left in RTL, so moving to index-1 moves the
    // tab physically right; the arrows already mirror, the words must too.
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
    val prevLabel = if (rtl) "Right" else "Left"
    val nextLabel = if (rtl) "Left" else "Right"
    val lift by animateFloatAsState(if (lifted) 1f else 0f, MaterialTheme.motionScheme.fastSpatialSpec<Float>(), label = "tabs.row.lift")
    val liftShape = AppTheme.shapes.largeIncreased
    Column(
        Modifier.fillMaxWidth()
            .zIndex(if (lifted) 1f else 0f)
            .slideOnReorder(index, enabled = !lifted)
            .graphicsLayer {
                translationY = offset()
                shadowElevation = 10.dp.toPx() * lift
                this.shape = if (lifted) liftShape else shape
                clip = true
            }
            .background(if (lifted) scheme.surfaceContainerHigh else if (open) scheme.surfaceContainer else AppTheme.colors.card)
            .onSizeChanged { onHeight(it.height) }
            .semantics {
                customActions = listOfNotNull(
                    if (index > 0) CustomAccessibilityAction("Move ${feature.label} ${prevLabel.lowercase()}") { onMove(-1); true } else null,
                    if (index < last) CustomAccessibilityAction("Move ${feature.label} ${nextLabel.lowercase()}") { onMove(1); true } else null,
                    if (!locked) CustomAccessibilityAction("Remove ${feature.label}") { onRemove(); true } else null,
                )
            }
            .testTag("settings.tab.$id"),
    ) {
        Row(
            Modifier.fillMaxWidth().heightIn(min = 64.dp).clickable(onClickLabel = if (open) "Hide moves" else "Show moves", role = Role.Button, onClick = onToggle)
                .padding(start = 2.dp, end = 4.dp, top = 6.dp, bottom = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(
                grip.size(48.dp).semantics { contentDescription = "Reorder ${feature.label}. Drag, or tap the row for $prevLabel and $nextLabel" }
                    .testTag("settings.tab.$id.grip"),
                Alignment.Center,
            ) { Icon(Lucide.GripVertical, null, Modifier.size(18.dp), tint = if (lifted) scheme.onSurface else scheme.onSurfaceVariant) }
            Box(
                Modifier.size(40.dp).background(if (current) tones.accentTone.subtle else scheme.secondaryContainer, AppTheme.shapes.tile),
                Alignment.Center,
            ) { Icon(feature.icon, null, Modifier.size(20.dp), tint = if (current) tones.accentTone.onSubtle else scheme.onSecondaryContainer) }
            Column(Modifier.weight(1f).padding(start = 12.dp)) {
                Text(feature.label, style = MaterialTheme.typography.bodyLarge, color = scheme.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(
                    if (locked) "${ordinal(index)} · always stays" else "${ordinal(index)} in the bar",
                    style = MaterialTheme.typography.bodySmall,
                    color = scheme.onSurfaceVariant,
                )
            }
            if (locked) {
                IconAction(null, "More can't be removed", Modifier.testTag("settings.tab.$id.locked"), kind = IconActionKind.Plain) {
                    Icon(Lucide.Lock, null, Modifier.size(20.dp))
                }
            } else {
                IconAction(onRemove, "Remove ${feature.label}", Modifier.testTag("settings.tab.$id.remove"), kind = IconActionKind.Plain) {
                    Icon(Lucide.CircleMinus, null, tint = tones.danger.base)
                }
            }
        }
        AnimatedVisibility(open && !lifted, enter = expandVertically() + fadeIn(), exit = shrinkVertically() + fadeOut()) {
            Row(Modifier.fillMaxWidth().padding(start = 12.dp, end = 12.dp, bottom = 12.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Button(
                    if (index > 0) { { onMove(-1) } } else null,
                    Modifier.weight(1f).testTag("settings.tab.$id.up"),
                    variant = ButtonVariant.Tonal,
                    size = ButtonSize.Sm,
                    prefix = Lucide.ArrowLeft.autoMirrored(),
                ) {
                    Text(prevLabel, maxLines = 1)
                }
                Button(
                    if (index < last) { { onMove(1) } } else null,
                    Modifier.weight(1f).testTag("settings.tab.$id.down"),
                    variant = ButtonVariant.Tonal,
                    size = ButtonSize.Sm,
                ) {
                    Text(nextLabel, maxLines = 1)
                    Icon(Lucide.ArrowRight.autoMirrored(), null, Modifier.size(16.dp))
                }
                if (!locked) {
                    Button(
                        onRemove,
                        Modifier.weight(1f).testTag("settings.tab.$id.remove.inline"),
                        variant = ButtonVariant.Danger,
                        size = ButtonSize.Sm,
                        prefix = Lucide.Trash2,
                    ) {
                        Text("Remove", maxLines = 1)
                    }
                }
            }
        }
    }
}

/** Slides a row from where it was when its [index] changes, so neighbours glide instead of jumping. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Modifier.slideOnReorder(index: Int, enabled: Boolean): Modifier {
    val scope = rememberCoroutineScope()
    val shift = remember { Animatable(0f) }
    val spec = MaterialTheme.motionScheme.defaultSpatialSpec<Float>()
    // [y, index] at the last placement; plain floats, as a placement must not recompose.
    val last = remember { floatArrayOf(Float.NaN, -1f) }
    return onPlaced { coords ->
        val y = coords.positionInParent().y
        val from = last[0]
        val moved = !from.isNaN() && last[1].toInt() != index && y != from
        last[0] = y
        last[1] = index.toFloat()
        if (moved && enabled) {
            scope.launch {
                shift.snapTo(shift.value + from - y)
                shift.animateTo(0f, spec)
            }
        }
    }.graphicsLayer { translationY = shift.value }
}

@Composable
private fun EmptySlot(slot: Int, shape: Shape, onClick: () -> Unit) {
    val scheme = MaterialTheme.colorScheme
    val dash = scheme.outlineVariant
    Row(
        Modifier.fillMaxWidth().heightIn(min = 56.dp)
            .drawBehind {
                val width = 1.5.dp.toPx()
                drawOutline(
                    shape.createOutline(size, layoutDirection, this),
                    dash,
                    style = Stroke(width, pathEffect = PathEffect.dashPathEffect(floatArrayOf(6.dp.toPx(), 4.dp.toPx()))),
                )
            }
            .clip(shape).clickable(onClickLabel = "Go to tabs to add", role = Role.Button, onClick = onClick)
            .padding(start = 54.dp, end = 16.dp)
            .testTag("settings.tabs.empty.$slot"),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Lucide.Plus, null, Modifier.size(16.dp), tint = scheme.onSurfaceVariant)
        Text("Empty slot · add a tab below", style = MaterialTheme.typography.bodyMedium, color = scheme.onSurfaceVariant)
    }
}

@Composable
private fun FullBanner(modifier: Modifier = Modifier) {
    val tone = AppTheme.tones.warning
    Row(
        modifier.padding(horizontal = 16.dp, vertical = 4.dp).fillMaxWidth().background(tone.subtle, AppTheme.shapes.large)
            .padding(horizontal = 12.dp, vertical = 10.dp).testTag("settings.tabs.full"),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Lucide.Info, null, Modifier.size(16.dp), tint = tone.onSubtle)
        Text("The bar is full. Remove a tab to add another.", style = MaterialTheme.typography.bodySmall, color = tone.onSubtle)
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun AddTile(feature: Feature, enabled: Boolean, modifier: Modifier = Modifier, onAdd: () -> Unit) {
    val scheme = MaterialTheme.colorScheme
    val tones = AppTheme.tones
    val cookie = MaterialShapes.Cookie7Sided.toShape()
    Box(modifier.testTag("settings.add.${feature.id}")) {
        Box(
            Modifier.fillMaxWidth().graphicsLayer { alpha = if (enabled) 1f else 0.4f }
                .clip(ListItemDefaults.segmentedShapes(1, 3).shape).background(AppTheme.colors.card)
                .tappable(if (enabled) onAdd else null, "Add ${feature.label}", Role.Button)
                .then(
                    if (enabled) Modifier else Modifier.semantics {
                        contentDescription = "Add ${feature.label}, unavailable, the bar is full"
                        disabled()
                    },
                )
                .testTag("settings.add.${feature.id}.add"),
        ) {
            Column(Modifier.fillMaxWidth().padding(start = 4.dp, top = 16.dp, end = 4.dp, bottom = 12.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                Box(Modifier.size(46.dp).background(scheme.secondaryContainer, cookie), Alignment.Center) {
                    Icon(feature.icon, null, Modifier.size(22.dp), tint = scheme.onSecondaryContainer)
                }
                Text(
                    feature.label,
                    Modifier.fillMaxWidth().padding(top = 8.dp),
                    style = MaterialTheme.typography.labelLarge,
                    color = scheme.onSurface,
                    textAlign = TextAlign.Center,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            Box(
                Modifier.align(Alignment.TopEnd).padding(top = 8.dp, end = 8.dp).size(20.dp).background(tones.accentTone.subtle, AppTheme.shapes.pill),
                Alignment.Center,
            ) { Icon(Lucide.Plus, null, Modifier.size(12.dp), tint = tones.accentTone.onSubtle) }
        }
    }
}

@Composable
fun BarPreview(modifier: Modifier = Modifier, iconSize: Dp = 15.dp, gap: Dp = 12.dp) {
    val env = LocalSettingsEnv.current
    Row(
        modifier.background(MaterialTheme.colorScheme.surfaceContainerHigh, RoundedCornerShape(AppTheme.shapes.cornerRadius(iconSize - 1.dp))).padding(horizontal = iconSize * 2 / 3, vertical = iconSize / 3),
        horizontalArrangement = Arrangement.spacedBy(gap),
    ) {
        env.navTabs().forEach { id -> env.featureById(id)?.let { Icon(it.icon, null, Modifier.size(iconSize), tint = MaterialTheme.colorScheme.onSurface) } }
    }
}
