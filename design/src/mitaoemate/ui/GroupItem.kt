package mitaoemate.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.*
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.ChevronRight
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.system.BadgeRole
import mitaoemate.ui.system.EXPRESSIVE_ID
import mitaoemate.ui.system.SurfaceRole

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun GroupItem(
    title: String,
    tag: String,
    icon: ImageVector? = null,
    supporting: String? = null,
    enabled: Boolean = true,
    onClick: (() -> Unit)? = null,
    trailing: @Composable (() -> Unit)? = null,
    tone: Tone? = null,
    on: Boolean = false,
    below: (@Composable () -> Unit)? = null,
    highlight: Boolean = false,
    iconShape: Shape? = null,
    lead: (@Composable () -> Unit)? = null,
) {
    val scheme = MaterialTheme.colorScheme
    val motion = MaterialTheme.motionScheme
    val inGroup = LocalInGroup.current
    val tones = AppTheme.tones
    val container = if (highlight) tones.accentTone.subtle else if (inGroup) AppTheme.colors.card else Color.Transparent
    // SegmentedListItem's disabled colours cannot dim these explicit text/icon colours,
    // so dim the pieces themselves (the custom rows below rely on this too, not a row alpha).
    val dim = if (enabled) 1f else 0.65f
    // enabled=false disables the row's own click, but an interactive trailing /
    // below / lead (a switch the caller forgot to disable) stayed tappable and
    // TalkBack-actionable inside the dimmed row. Make those slots inert too:
    // consume the down in the Initial pass, before a child's tap detector (a
    // consumed down starts no tap, long-press or drag in the child), and clear
    // their semantics — the row itself already announces disabled, so a bare
    // disabled node here was an extra empty TalkBack stop. Focus goes too:
    // pointer/semantics inertness left the slot keyboard/D-pad focusable, so
    // Enter/Space could still toggle a switch in a disabled row. Moves and the up
    // stay unconsumed: consuming them made the slot a scroll dead zone, a
    // swipe starting on a disabled switch never scrolled the list.
    val inert = if (enabled) Modifier else Modifier
        .focusProperties { canFocus = false }
        .clearAndSetSemantics { }
        .pointerInput(Unit) {
            awaitPointerEventScope {
                while (true) awaitPointerEvent(PointerEventPass.Initial).changes.forEach {
                    if (it.pressed && !it.previousPressed) it.consume()
                }
            }
        }
    // A blank supporting string is no supporting text: it still forced the
    // taller 72dp row and an empty second line.
    val supportingText = supporting?.takeIf { it.isNotBlank() }
    val headline = @Composable {
        // Highlight wins the container/leading/support colours, so it wins the
        // headline too — tone text on the accent fill was an untested pairing.
        // A blank title is no headline: its empty line still took bodyLarge
        // height above the supporting text (as EmptyView's blank title did).
        if (title.isNotBlank()) Text(title, Modifier.alpha(dim), style = MaterialTheme.typography.bodyLarge, color = if (highlight) tones.accentTone.onSubtle else tone?.onSubtle ?: scheme.onSurface, maxLines = 2, overflow = TextOverflow.Ellipsis)
    }
    val support: (@Composable () -> Unit)? = if (supportingText == null && below == null) null else {
        {
            Column(Modifier.alpha(dim)) {
                if (supportingText != null) Text(supportingText, style = MaterialTheme.typography.bodyMedium, color = if (highlight) tones.accentTone.onSubtle else scheme.onSurfaceVariant, maxLines = 2, overflow = TextOverflow.Ellipsis)
                below?.let { Box(inert) { it() } }
            }
        }
    }
    // Trailing dims with the rest of a disabled row (a StatusChip/Chevron stayed
    // at full strength next to dimmed text). A disabled switch dims a little
    // further under this, which reads as more disabled, not broken.
    val trailingDimmed: (@Composable () -> Unit)? = trailing?.let { content -> { Box(Modifier.alpha(dim).then(inert)) { content() } } }
    val leadingContent: (@Composable () -> Unit)? = lead ?: icon?.let {
        {
            val lit = on && tone == null
            val design = AppTheme.design
            val fill by animateColorAsState(if (lit) scheme.primary else if (highlight) tones.accent else tone?.subtle ?: scheme.secondaryContainer, motion.defaultEffectsSpec())
            val tint by animateColorAsState(if (lit) scheme.onPrimary else if (highlight) tones.onAccent else tone?.base ?: scheme.onSecondaryContainer, motion.defaultEffectsSpec())
            if (design.surface.id == EXPRESSIVE_ID) {
                val corner by animateDpAsState(if (lit) 14.dp else 20.dp, motion.defaultSpatialSpec())
                val iconCorner = design.shapes.cornerRadius(corner)
                Box(Modifier.size(40.dp).background(fill, if (iconShape != null && !lit) iconShape else RoundedCornerShape(iconCorner)), Alignment.Center) {
                    Icon(it, null, Modifier.size(20.dp), tint = tint)
                }
            } else {
                ThemeBadge(BadgeRole.Icon, fill, Modifier.size(40.dp)) {
                    Icon(it, null, Modifier.size(20.dp), tint = tint)
                }
            }
        }
    }
    val leading: (@Composable () -> Unit)? = leadingContent?.let { content -> { Box(Modifier.alpha(dim).then(inert)) { content() } } }
    val design = AppTheme.design
    if (design.surface.id != EXPRESSIVE_ID && inGroup) {
        val rowShape = design.surface.containerShape(SurfaceRole.Panel, design.shapes.medium)
        design.surface.Container(
            role = SurfaceRole.Panel,
            modifier = Modifier.fillMaxWidth().heightIn(min = if (supportingText == null && below == null) 56.dp else 72.dp).semantics { if (!enabled) disabled() }.testTag(tag),
            shape = rowShape,
            fill = container,
            borderColor = null,
            onClick = if (enabled) onClick else null,
            padding = ListItemDefaults.ContentPadding,
        ) {
            Row(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Row(Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                    leading?.invoke()
                    Column(Modifier.weight(1f)) {
                        headline()
                        support?.invoke()
                    }
                }
                trailingDimmed?.invoke()
            }
        }
        return
    }
    val shapes = ListItemDefaults.segmentedShapes(1, 3)
    if (onClick != null) {
        SegmentedListItem(
            // enabled=false only disables the item; a semantics click on the
            // disabled node would still fire onClick (the themed branch above
            // already nulls it). Hand it a no-op instead.
            onClick = if (enabled) onClick else ({}),
            shapes = shapes,
            modifier = Modifier.testTag(tag),
            enabled = enabled,
            leadingContent = leading,
            trailingContent = trailingDimmed,
            supportingContent = support,
            colors = ListItemDefaults.segmentedColors(containerColor = container),
            contentPadding = if (inGroup) ListItemDefaults.ContentPadding else PaddingValues(vertical = 8.dp),
            content = headline,
        )
    } else {
        Row(
            Modifier.fillMaxWidth().heightIn(min = if (supportingText == null && below == null) 56.dp else 72.dp).clip(shapes.shape).background(container).semantics { if (!enabled) disabled() }.testTag(tag)
                .padding(if (inGroup) ListItemDefaults.ContentPadding else PaddingValues(vertical = 8.dp)),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Row(Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                leading?.invoke()
                Column(Modifier.weight(1f)) {
                    headline()
                    support?.invoke()
                }
            }
            trailingDimmed?.invoke()
        }
    }
}

@Composable
fun ItemSwitch(checked: Boolean, onCheckedChange: ((Boolean) -> Unit)?, enabled: Boolean = true, label: String? = null) =
    AppSwitch(
        checked = checked,
        // Disabled means no toggle at all, not just a dimmed one a semantics
        // click can still flip; null keeps the state announced, actionless.
        onCheckedChange = if (enabled) onCheckedChange else null,
        modifier = label?.takeIf { it.isNotBlank() }?.let { Modifier.semantics { contentDescription = it } } ?: Modifier,
        enabled = enabled,
    )

@Composable
fun Chevron() = Icon(Lucide.ChevronRight.autoMirrored(), null, tint = MaterialTheme.colorScheme.onSurfaceVariant)

@Composable
// One line, ellipsised: an unbounded value measured first in the row and
// could squeeze the title column to nothing.
fun TrailingValue(text: String) = Text(text, Modifier.widthIn(max = 160.dp), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
