package mitaoemate.ui

import androidx.compose.foundation.layout.*
import mitaoemate.data.AppStore
import mitaoemate.data.rejected
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.X
import mitaoemate.data.LocalInspector
import mitaoemate.data.Problem
import mitaoemate.data.ProblemKind
import mitaoemate.ui.system.BadgeRole
import mitaoemate.ui.system.SurfaceRole
import androidx.compose.material3.IconButton as M3IconButton

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun ProblemBanner(
    problem: Problem,
    onDismiss: () -> Unit,
    modifier: Modifier = Modifier,
    onRetry: (() -> Unit)? = null,
    onSignIn: (() -> Unit)? = LocalSignIn.current,
) {
    val (icon, tone) = problem.kind.look()
    val inspector = LocalInspector.current
    // Debug-only: Details opens the Inspector flow screen, which DeveloperGate
    // blocks in release — showing it there is a dead end. A blank flow names
    // no flow log either, so it is the same dead end in debug.
    val debug = isDebugBuild() && problem.flow.isNotBlank()
    val signIn = onSignIn.takeIf { problem.kind == ProblemKind.SIGN_IN_NEEDED }
    val action = signIn ?: onRetry?.takeIf { problem.retryable }
    val design = AppTheme.design
    // Align title/message to the layout start, not the paragraph start: problem strings
    // are English (LTR) even under an RTL locale, so the default paragraph-start
    // alignment would hug the dismiss (end) side while the badge and the action row
    // sit at the start, leaving a wrapped message ragged on the badge side. Physical
    // Left/Right keeps glyph order and punctuation untouched; in LTR this is exactly
    // the alignment the banner already had.
    val textAlign = if (LocalLayoutDirection.current == LayoutDirection.Rtl) TextAlign.Right else TextAlign.Left
    // Same frame as the notice and paused strips: 28 dp card, 40 dp status badge.
    design.surface.Container(
        role = SurfaceRole.Card,
        modifier = modifier.fillMaxWidth().testTag("problem.banner")
            // The live-region node itself must carry the words (as Toast learned):
            // title/message are unmerged descendants, so a bare liveRegion
            // announced nothing when the banner appeared.
            .semantics {
                val spoken = listOf(problem.title, problem.message)
                    .filter { it.isNotBlank() }.joinToString(". ")
                if (spoken.isNotBlank()) contentDescription = spoken
                liveRegion = LiveRegionMode.Polite
            },
        shape = design.surface.containerShape(SurfaceRole.Card, design.shapes.extraLargeIncreased),
        fill = tone.subtle,
        borderColor = null,
        onClick = null,
        // Bottom matches the notice/paused strips: without it a banner with no action
        // row (release, non-retryable) sits flush against the card's bottom edge.
        // End stays 0: the dismiss button's own touch target insets the X.
        padding = PaddingValues(start = Space.sm, top = Space.sm, bottom = Space.sm),
    ) {
        Row(verticalAlignment = Alignment.Top) {
            design.surface.Badge(BadgeRole.Status, tone.base, Modifier.size(40.dp), variant = problem.kind.badgeVariant) {
                Icon(icon, null, Modifier.size(20.dp), tint = tone.subtle)
            }
            Spacer(Modifier.width(Space.md))
            Column(Modifier.weight(1f).padding(top = 2.dp)) {
                // Blank is absent, not an empty line pushing the action row down
                // (the spoken description above already filters blanks).
                // Title capped like the message below: a long server title wrapped
                // without bound and pushed the action row off the banner.
                if (problem.title.isNotBlank()) Text(problem.title, style = MaterialTheme.typography.titleSmallEmphasized, color = tone.onSubtle, maxLines = 2, overflow = TextOverflow.Ellipsis, textAlign = textAlign)
                if (problem.message.isNotBlank()) Text(problem.message, style = MaterialTheme.typography.bodyMedium, color = tone.onSubtle, maxLines = 3, overflow = TextOverflow.Ellipsis, textAlign = textAlign)
                if (action != null || debug) {
                    // Text buttons pad 12 dp at the start; pull them toward the start so their
                    // labels line up with the message. Modifier.offset(x) is layout-direction
                    // aware (unlike absoluteOffset), so -12 dp pulls toward the start in both
                    // LTR and RTL — do not flip its sign manually.
                    FlowRow(Modifier.offset(x = (-12).dp).padding(vertical = Space.xs)) {
                        val pad = ButtonDefaults.TextButtonContentPadding
                        action?.let {
                            TextButton(it, Modifier.testTag("problem.action"), contentPadding = pad) {
                                Text(if (signIn == null) "Try again" else if (AppStore.view.account.rejected) "Update password" else "Sign in again", color = tone.onSubtle)
                            }
                        }
                        if (debug) {
                            TextButton({ inspector.open(problem.flow) }, Modifier.testTag("problem.details"), contentPadding = pad) {
                                Text("Details", color = tone.onSubtle)
                            }
                        }
                    }
                }
            }
            M3IconButton(onDismiss, Modifier.testTag("problem.dismiss")) { Icon(Lucide.X, "Dismiss", Modifier.size(18.dp), tint = tone.onSubtle) }
        }
    }
}
