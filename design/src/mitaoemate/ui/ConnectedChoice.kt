package mitaoemate.ui

import androidx.compose.runtime.*
import androidx.compose.foundation.layout.*
import androidx.compose.animation.*
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.ui.unit.dp
import androidx.compose.foundation.background
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.*
import androidx.compose.ui.AbsoluteAlignment
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.*
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawOutline
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.layout.boundsInParent
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.*
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.*
import androidx.compose.ui.unit.IntOffset
import kotlin.math.roundToInt
import mitaoemate.ui.system.EXPRESSIVE_ID

private val TightPadding = 6.dp

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun <T> ConnectedChoice(
    options: List<T>,
    selected: T,
    onSelect: (T) -> Unit,
    tag: String,
    key: (T) -> String,
    label: (T) -> String,
    modifier: Modifier = Modifier,
    icon: ((T) -> ImageVector)? = null,
    iconOnly: Boolean = false,
    labelOnSelected: Boolean = false,
    badge: ((T) -> Int)? = null,
    position: (() -> Float)? = null,
) {
    // No options: slot divides by the count and the themed branch reads bounds[0].
    if (options.isEmpty()) return
    // Duplicate keys crash the keyed row (and duplicate test tags/bounds);
    // options sharing a key are indistinguishable here, so keep the first.
    val options = options.distinctBy(key)
    // Icon-only with no icon provider would squeeze the label into a fixed 56dp slot.
    val iconOnlyEffective = iconOnly && icon != null
    val style = MaterialTheme.typography.labelLarge
    val measurer = rememberTextMeasurer()
    val density = LocalDensity.current
    val direction = LocalLayoutDirection.current
    val gap = ButtonGroupDefaults.ConnectedSpaceBetween
    BoxWithConstraints(if (iconOnlyEffective) modifier else modifier.fillMaxWidth()) {
        // Label plus its badge pill (spacing + 18dp floor / 5dp sides): leaving the badge
        // out let a badged label (notices' unread count) overflow its slot and clip.
        val badgeStyle = MaterialTheme.typography.labelSmallEmphasized.nums()
        // Icon-only still measures the badge: its fixed slot below grows with a
        // wide count instead of clipping it.
        val texts = options.map { option ->
            with(density) {
                val labelWidth = if (iconOnlyEffective) 0.dp else
                    (measurer.measure(label(option), style, maxLines = 1, softWrap = false).size.width + 1).toDp()
                val count = badge?.invoke(option)?.takeIf { it > 0 }
                val badgeWidth = if (count == null) 0.dp else ToggleButtonDefaults.IconSpacing +
                    maxOf(18.dp, (measurer.measure("$count", badgeStyle, maxLines = 1, softWrap = false).size.width + 1).toDp() + 10.dp)
                labelWidth + badgeWidth
            }
        }
        // The themed SegmentedChrome pads the row inside this box (cyberpunk 3dp,
        // liquid glass 4dp a side), so maxWidth overstates each slot and the
        // fits/even decision let a boundary label clip. Once the row is measured,
        // decide from its real width; the row fills the chrome either way, so the
        // corrected decision cannot resize it back and oscillate.
        var rowWidthDp by remember { mutableStateOf<Float?>(null) }
        // min with maxWidth: on a shrink (rotation) the measured row width is
        // last frame's wider row, and deciding from it clipped labels for a
        // frame; on a grow the stale narrower width only stays conservative.
        val slot = ((minOf(rowWidthDp?.dp ?: maxWidth, maxWidth)) - gap * (options.size - 1)) / options.size
        val iconSpace = ToggleButtonDefaults.IconSize + ToggleButtonDefaults.IconSpacing
        val roomy = ButtonDefaults.SmallContentPadding
        val sides = roomy.calculateLeftPadding(direction) + roomy.calculateRightPadding(direction)
        val icons = icon != null && texts.all { it + sides + iconSpace <= slot }
        val fits = iconOnlyEffective || texts.all { it + sides + (if (icons) iconSpace else 0.dp) <= slot }
        val even = fits || texts.all { it + TightPadding * 2 <= slot }
        val haptics = rememberHaptics()
        val tones = AppTheme.tones
        val count = @Composable { option: T ->
            badge?.invoke(option)?.takeIf { it > 0 }?.let {
                Text(
                    "$it",
                    Modifier.padding(start = ToggleButtonDefaults.IconSpacing).background(tones.accent, CircleShape).widthIn(min = 18.dp).padding(horizontal = 5.dp),
                    style = MaterialTheme.typography.labelSmallEmphasized.nums(),
                    color = tones.onAccent,
                    textAlign = TextAlign.Center,
                    maxLines = 1,
                )
            }
        }
        // Labels on every button whenever they fit; icon-only buttons are hard to tell apart.
        // Selected absent from options: no button is "on", so growing hid every
        // label and left an icon-only row with no selection to explain it.
        val growing = labelOnSelected && icon != null && !even && selected in options
        val colors = ToggleButtonDefaults.colors()
        val clear = ToggleButtonDefaults.colors(containerColor = Color.Transparent, checkedContainerColor = Color.Transparent)
        val shapes = options.indices.map { i ->
            when {
                // A lone option is both ends at once: the leading shapes left its
                // trailing side near-square under the fully round pill.
                options.size == 1 -> ToggleButtonShapes(CircleShape, CircleShape, CircleShape)
                i == 0 -> ButtonGroupDefaults.connectedLeadingButtonShapes()
                i == options.lastIndex -> ButtonGroupDefaults.connectedTrailingButtonShapes()
                else -> ButtonGroupDefaults.connectedMiddleButtonShapes()
            }
        }
        val pill = rememberPillEdges(position ?: { options.indexOf(selected).toFloat() })
        // Keyed by the option keys, not just the count: a same-size swap kept the
        // old options' bounds and drew the pill over the wrong slot for a frame.
        val bounds = remember(options.map(key)) { List(options.size) { Rect.Zero }.toMutableStateList() }
        val design = AppTheme.design
        val cornerScale = design.config.cornerScale
        val isExpressive = design.controls.id == EXPRESSIVE_ID
        fun atBound(x: Float, side: (Rect) -> Float): Float {
            if (bounds.isEmpty()) return 0f
            if (bounds.size == 1) return side(bounds[0])
            val c = x.coerceIn(0f, bounds.lastIndex.toFloat())
            val i = c.toInt().coerceAtMost(bounds.lastIndex - 1)
            return side(bounds[i]) + (side(bounds[i + 1]) - side(bounds[i])) * (c - i)
        }
        val rowContent: @Composable () -> Unit = {
            Row(
                // Radio semantics need the group node, else TalkBack treats each
                // option as a standalone radio with no set position.
                (if (iconOnlyEffective) Modifier else Modifier.fillMaxWidth()).selectableGroup().then(
                    if (!isExpressive) Modifier else Modifier.drawBehind {
                        if (bounds.any { it.width <= 0f }) return@drawBehind
                        // shortcut: the visible button is ToggleButtonDefaults.MinHeight inside its 48dp touch target; a label taller than that at a large font scale draws a slightly short pill.
                        val h = minOf(bounds[0].height, ToggleButtonDefaults.MinHeight.toPx())
                        val top = bounds[0].center.y - h / 2
                        bounds.forEachIndexed { i, b ->
                            val outline = shapes[i].shape.createOutline(Size(b.width, h), layoutDirection, this)
                            translate(b.left, top) { drawOutline(outline, colors.containerColor, alpha = 1f - pill.covered(i)) }
                        }
                        val l = atBound(pill.left.value) { it.left }
                        val r = atBound(pill.right.value - 1f) { it.right }
                        // Selected absent from options parks the pill at -1; atBound would
                        // clamp it onto the first option and fake a selection. Only draw
                        // while the pill actually overlaps the option range (RTL included:
                        // l/r are physical, the overlap test is in index space).
                        if (r > l && pill.right.value > 0f && pill.left.value < options.size.toFloat()) {
                            val cr = (h / 2f) * (if (cornerScale.isFinite()) cornerScale.coerceIn(0f, 1f) else 1f)
                            drawRoundRect(colors.checkedContainerColor, Offset(l, top), Size(r - l, h), CornerRadius(cr, cr))
                        }
                    },
                ).onSizeChanged { rowWidthDp = with(density) { it.width.toDp().value } },
                horizontalArrangement = Arrangement.spacedBy(if (isExpressive) gap else 2.dp),
            ) {
                options.forEachIndexed { i, option ->
                    // Keyed by option, not position: options joining/leaving/reordering
                    // must not hand one option's weight animation (or button state) to
                    // its neighbour. Fully qualified — the key parameter shadows it.
                    androidx.compose.runtime.key(key(option)) {
                    val on = option == selected
                    val weight by animateFloatAsState(if (growing && on) 2.6f else 1f, MaterialTheme.motionScheme.fastSpatialSpec(), label = "choice.weight")
                    ToggleButton(
                        checked = on,
                        // Radio semantics: re-tapping the selected option must not
                        // re-fire onSelect (pager re-animations, filter resets).
                        onCheckedChange = { if (!on) { haptics.tick(); onSelect(option) } },
                        modifier = when {
                            growing -> Modifier.weight(weight)
                            // A badged icon needs room for its count pill too: 76dp covers a
                            // short count, a wide one (texts[i] is its measured pill) grows
                            // the slot instead of clipping inside a fixed width.
                            iconOnlyEffective -> Modifier.size(width = if ((badge?.invoke(option) ?: 0) > 0) maxOf(76.dp, 50.dp + texts[i]) else 56.dp, height = 48.dp) // was 40dp tall (P1 #10)
                            even -> Modifier.weight(1f)
                            else -> Modifier.weight((texts[i] + TightPadding * 2).value)
                        }
                            .onPlaced { bounds[i] = it.boundsInParent() }
                            // Role.RadioButton alone announces no state; selected carries it.
                            // this.: the `selected: T` parameter shadows the receiver's
                            // Boolean property, so unqualified it assigns to the val.
                            .semantics { role = Role.RadioButton; this.selected = on }
                            .testTag("$tag.${key(option)}"),
                        shapes = shapes[i],
                        colors = clear,
                        contentPadding = if (fits && !growing && !iconOnlyEffective) roomy else PaddingValues(horizontal = TightPadding),
                    ) {
                        CompositionLocalProvider(LocalContentColor provides lerp(colors.contentColor, colors.checkedContentColor, pill.covered(i))) {
                            when {
                                iconOnlyEffective && icon != null -> {
                                    Icon(icon(option), label(option), Modifier.size(ToggleButtonDefaults.IconSize))
                                    count(option) // was silently dropped in icon-only mode
                                }
                                growing -> {
                                    Icon(icon(option), if (on) null else label(option), Modifier.size(ToggleButtonDefaults.IconSize))
                                    // Expand from the start edge (next to the icon, mirrored in RTL),
                                    // on the motion scheme so reduced motion collapses it; the
                                    // defaults expanded from End on a fixed 300ms tween.
                                    AnimatedVisibility(
                                        on,
                                        enter = expandHorizontally(MaterialTheme.motionScheme.fastSpatialSpec(), Alignment.Start) + fadeIn(MaterialTheme.motionScheme.fastEffectsSpec()),
                                        exit = shrinkHorizontally(MaterialTheme.motionScheme.fastSpatialSpec(), Alignment.Start) + fadeOut(MaterialTheme.motionScheme.fastEffectsSpec()),
                                    ) {
                                        Text(label(option), Modifier.padding(start = ToggleButtonDefaults.IconSpacing), maxLines = 1, softWrap = false, overflow = TextOverflow.Ellipsis, style = style)
                                    }
                                    count(option)
                                }
                                else -> {
                                    if (icons) {
                                        Icon(icon(option), null, Modifier.size(ToggleButtonDefaults.IconSize))
                                        Spacer(Modifier.size(ToggleButtonDefaults.IconSpacing))
                                    }
                                    // Ellipsis, not Visible: when the proportional slots
                                    // still cannot hold the label, Visible drew it past
                                    // the button and the surface clipped it mid-glyph.
                                    Text(label(option), maxLines = 1, softWrap = false, overflow = TextOverflow.Ellipsis, style = style)
                                    count(option)
                                }
                            }
                        }
                    }
                    }
                }
            }
        }
        if (isExpressive) {
            rowContent()
        } else {
            design.controls.SegmentedChrome(if (iconOnlyEffective) Modifier else Modifier.fillMaxWidth()) {
                val ready = bounds.all { it.width > 0f } && pill.right.value > 0f && pill.left.value < options.size.toFloat()
                if (ready) {
                    val hPx = minOf(bounds[0].height, with(density) { ToggleButtonDefaults.MinHeight.toPx() })
                    val topPx = bounds[0].center.y - hPx / 2f
                    val lPx = atBound(pill.left.value) { it.left }
                    val rPx = atBound(pill.right.value - 1f) { it.right }
                    val wPx = (rPx - lPx).coerceAtLeast(1f)
                    design.controls.SegmentedPill(
                        modifier = Modifier
                            // boundsInParent + offset are physical lefts: TopStart would re-base
                            // the pill at the right edge in RTL and push it off the bar.
                            .align(AbsoluteAlignment.TopLeft)
                            .offset { IntOffset(lPx.roundToInt(), topPx.roundToInt()) }
                            .size(with(density) { wPx.toDp() }, with(density) { hPx.toDp() }),
                        fill = colors.checkedContainerColor,
                    )
                }
                rowContent()
            }
        }
    }
}
