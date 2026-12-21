package mitaoemate.features.docs

import mitaoemate.ui.autoMirrored
import mitaoemate.ui.rememberHaptics
import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.*
import androidx.compose.animation.core.*
import androidx.compose.foundation.interaction.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Check
import com.composables.icons.lucide.ExternalLink
import com.composables.icons.lucide.File
import com.composables.icons.lucide.FileCode
import com.composables.icons.lucide.FileSpreadsheet
import com.composables.icons.lucide.FileText
import com.composables.icons.lucide.Image
import com.composables.icons.lucide.Lucide
import kotlinx.coroutines.delay
import mitaoemate.core.Doc
import mitaoemate.core.DocKind
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Button
import mitaoemate.ui.focusRing
import mitaoemate.ui.Space
import mitaoemate.ui.Tone
import mitaoemate.ui.ToneBadge
import mitaoemate.ui.agoMs
import mitaoemate.ui.neutralTone
import mitaoemate.ui.labelMediumSemiBold

@Composable
private fun visualOf(doc: Doc): Pair<Tone, ImageVector> {
    val t = AppTheme.tones
    return when (doc.kind) {
        DocKind.PDF -> t.danger to Lucide.FileText
        DocKind.IMAGE -> t.accentTone to Lucide.Image
        DocKind.SPREADSHEET -> t.success to Lucide.FileSpreadsheet
        DocKind.TEXT -> t.lab to Lucide.FileCode
        DocKind.FILE -> neutralTone to Lucide.File
    }
}

private fun kindLabel(doc: Doc) = when (doc.kind) {
    DocKind.PDF -> "PDF"
    DocKind.IMAGE -> "Image"
    DocKind.SPREADSHEET -> "Sheet"
    DocKind.TEXT -> "Text"
    DocKind.FILE -> "File"
}

@OptIn(ExperimentalFoundationApi::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun DocCard(doc: Doc, index: Int, modifier: Modifier, selected: Boolean, selecting: Boolean, onOpen: () -> Unit, onLongPress: () -> Unit) {
    val (tone, icon) = visualOf(doc)
    val haptics = rememberHaptics()
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val press by androidx.compose.animation.core.animateFloatAsState(if (pressed || selected) 0.94f else 1f, spring(Spring.DampingRatioMediumBouncy, Spring.StiffnessMedium))
    val ring by animateColorAsState(if (selected) MaterialTheme.colorScheme.primary else Color.Transparent)
    val opened = doc.lastOpenedAt?.takeIf { it > 0L }?.let { "opened ${agoMs(it)}" } ?: "never opened"
    val enter = remember { Animatable(0f) }
    LaunchedEffect(Unit) {
        delay((index.coerceAtMost(10) * 40).toLong())
        enter.animateTo(1f, spring(Spring.DampingRatioLowBouncy, Spring.StiffnessMediumLow))
    }
    Column(
        modifier.height(152.dp).fillMaxWidth()
            .graphicsLayer {
                alpha = enter.value.coerceIn(0f, 1f)
                translationY = (1 - enter.value) * 40f
                scaleX = press
                scaleY = press
            }
            .clip(AppTheme.shapes.card)
            .background(AppTheme.colors.card)
            .border(3.dp, ring, AppTheme.shapes.card)
            // indication = null below: keyboard focus needs its own ring.
            .focusRing(AppTheme.shapes.card)
            // Without a role/labels TalkBack read the card's texts as loose fragments and
            // never announced selection or that a long press selects; merge into one node.
            .combinedClickable(
                interaction,
                null,
                onClickLabel = when {
                    selected -> "Deselect ${doc.name}"
                    selecting -> "Select ${doc.name}"
                    else -> "Open ${doc.name}"
                },
                role = Role.Button,
                onLongClickLabel = if (selected) "Deselect ${doc.name}" else "Select ${doc.name}",
                onClick = onOpen,
                onLongClick = {
                    haptics.longPress()
                    onLongPress()
                },
            )
            .semantics(mergeDescendants = true) {
                contentDescription = "${doc.name}, ${kindLabel(doc)}, $opened"
                this.selected = selected
            }
            .testTag("docs.card.${doc.id}"),
    ) {
        Row(Modifier.fillMaxWidth().height(66.dp).background(tone.subtle).padding(horizontal = 14.dp), verticalAlignment = Alignment.CenterVertically) {
            val shape = when {
                doc.kind == DocKind.IMAGE -> MaterialShapes.Cookie7Sided.toShape()
                else -> CircleShape
            }
            Box(Modifier.size(42.dp).background(MaterialTheme.colorScheme.surfaceContainerLowest.copy(alpha = 0.7f), shape), Alignment.Center) {
                Icon(icon, null, Modifier.size(22.dp), tint = tone.base)
            }
            Spacer(Modifier.weight(1f))
            if (selected) {
                Box(Modifier.size(28.dp).background(MaterialTheme.colorScheme.primary, CircleShape), Alignment.Center) {
                    Icon(Lucide.Check, "Selected", Modifier.size(18.dp), tint = MaterialTheme.colorScheme.onPrimary)
                }
            } else {
                ToneBadge(kindLabel(doc), tone = Tone(tone.base, MaterialTheme.colorScheme.surfaceContainerLowest.copy(alpha = 0.7f), tone.onSubtle))
            }
        }
        Column(Modifier.weight(1f).padding(start = 14.dp, top = 10.dp, end = 14.dp, bottom = 14.dp)) {
            Text(doc.name, Modifier.weight(1f), style = MaterialTheme.typography.bodyMediumEmphasized, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Spacer(Modifier.height(Space.xs))
            Text(opened, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1)
        }
    }
}

@Composable
internal fun Recent(doc: Doc, onOpen: () -> Unit) {
    val (tone, icon) = visualOf(doc)
    val inner = MaterialTheme.shapes.extraSmall
    Column(
        Modifier.fillMaxWidth().padding(bottom = Space.xs).clip(MaterialTheme.shapes.extraLarge).testTag("docs.recent"),
        verticalArrangement = Arrangement.spacedBy(3.dp),
    ) {
        Row(Modifier.fillMaxWidth().background(tone.subtle, inner).padding(horizontal = Space.lg, vertical = Space.md), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(46.dp).background(MaterialTheme.colorScheme.surfaceContainerLowest.copy(alpha = 0.7f), RoundedCornerShape(AppTheme.shapes.cornerRadius(15.dp))), Alignment.Center) {
                Icon(icon, null, Modifier.size(22.dp), tint = tone.base)
            }
            Spacer(Modifier.width(14.dp))
            Column(Modifier.weight(1f)) {
                Text("Continue viewing", style = MaterialTheme.typography.labelMediumSemiBold, color = tone.onSubtle)
                Text(doc.name, style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.Bold, color = MaterialTheme.colorScheme.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        Column(Modifier.fillMaxWidth().background(AppTheme.colors.card, inner)) {
            Box(Modifier.fillMaxWidth().height(210.dp)) { DocContent(doc, embedded = true) }
            Button(
                onOpen,
                Modifier.fillMaxWidth().padding(start = Space.md, end = Space.md, bottom = Space.md).testTag("docs.recent.open"),
                prefix = Lucide.ExternalLink.autoMirrored(),
            ) {
                Text("Full screen")
            }
        }
    }
}
