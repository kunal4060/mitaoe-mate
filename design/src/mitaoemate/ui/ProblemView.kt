package mitaoemate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import mitaoemate.data.AppStore
import mitaoemate.data.rejected
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.graphics.vector.ImageVector
import com.composables.icons.lucide.Clock
import com.composables.icons.lucide.Download
import com.composables.icons.lucide.LogIn
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.RotateCw
import com.composables.icons.lucide.Wrench
import mitaoemate.core.StatusFixAction
import mitaoemate.data.LocalInspector
import mitaoemate.data.Problem
import mitaoemate.data.ProblemKind
import mitaoemate.platform.isTrustedUpdateUrl
import mitaoemate.ui.system.BadgeRole

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun ProblemView(
    problem: Problem,
    onRetry: (() -> Unit)?,
    modifier: Modifier = Modifier,
    onSignIn: (() -> Unit)? = LocalSignIn.current,
    busy: Boolean = false,
) {
    if (problem.kind == ProblemKind.FEATURE_PAUSED) {
        PausedView(problem, onRetry, modifier, busy)
        return
    }
    val (icon, tone) = problem.kind.look()
    val inspector = LocalInspector.current
    val signIn = problem.kind == ProblemKind.SIGN_IN_NEEDED && onSignIn != null
    ProblemFrame(2, icon, tone, problem.title, problem.message, modifier) {
        Spacer(Modifier.height(Space.xl))
        val action = if (signIn) onSignIn else onRetry?.takeIf { problem.retryable }
        if (action != null) {
            Button(
                action.takeIf { !busy },
                Modifier.testTag("problem.action"),
                prefix = (if (signIn) Lucide.LogIn.autoMirrored() else Lucide.RotateCw).takeIf { !busy },
            ) {
                if (busy) LoadingIndicator(Modifier.size(ButtonDefaults.IconSize))
                Text(if (!signIn) "Try again" else if (AppStore.view.account.rejected) "Update password" else "Sign in again")
            }
        }
        // Debug-only: Details opens the Inspector flow screen, which DeveloperGate
        // blocks in release — showing it (and the raw flow id) there is a dead end.
        // A blank flow names no flow log either (Nav refuses the push), so it is the
        // same dead end in debug — ProblemBanner already gates on both.
        if (isDebugBuild() && problem.flow.isNotBlank()) {
            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(0.dp)) {
                TextButton({ inspector.open(problem.flow) }, Modifier.padding(top = Space.sm).testTag("problem.details")) { Text("Details") }
                Text(
                    problem.flow,
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun ProblemFrame(
    badgeVariant: Int,
    icon: ImageVector,
    tone: Tone,
    title: String,
    message: String,
    modifier: Modifier,
    below: @Composable ColumnScope.() -> Unit,
) {
    // Scrollable when the caller bounds the height: several callers centre this
    // in a plain fillMaxSize Box, where a long message (or a large font scale
    // in landscape) overflowed both ends and the action button was clipped
    // unreachable. Under an already-scrolling caller the height is unbounded —
    // a nested verticalScroll there crashes on infinite constraints — so the
    // parent scrolls and this stays a plain column.
    val scroll = rememberScrollState()
    BoxWithConstraints(modifier, contentAlignment = Alignment.TopCenter) {
    Column(
        Modifier.then(if (constraints.hasBoundedHeight) Modifier.verticalScroll(scroll) else Modifier)
            .padding(horizontal = Space.xl, vertical = Space.xxl).widthIn(max = 420.dp).testTag("problem.view"),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        // Theme hero badge (variant 2 = Cookie9, 0 = Sunny in the expressive pack),
        // not a hardcoded Material shape other theme packs would ignore.
        ThemeBadge(BadgeRole.Hero, tone.subtle, Modifier.size(88.dp), variant = badgeVariant) {
            Icon(icon, null, Modifier.size(36.dp), tint = tone.base)
        }
        // Blank is absent, not an empty heading TalkBack stops on / blank line.
        if (title.isNotBlank()) {
            Spacer(Modifier.height(Space.xl))
            Text(title, Modifier.semantics { heading() }, style = MaterialTheme.typography.headlineSmallEmphasized, textAlign = TextAlign.Center)
        }
        if (message.isNotBlank()) {
            Spacer(Modifier.height(if (title.isNotBlank()) Space.sm else Space.xl))
            Text(
                message,
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = TextAlign.Center,
            )
        }
        below()
    }
    }
}

/**
 * A page or action the server paused on this version: one way forward (Update, else Check again),
 * the note when there is one, and no debug ids; this is expected, not a failure.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun PausedView(problem: Problem, onRetry: (() -> Unit)?, modifier: Modifier, busy: Boolean) {
    val config = AppStore.view.clientConfig
    val routeId = (LocalRoute.current as? Route.Screen)?.id
    val paused = problem.scope?.let(config::pausedFor) ?: routeId?.let(config::pausedForRoute)
    val fix = paused?.fixAction
    val tone = statusTone(fix)
    val notice = paused?.noticeId?.let(config::noticeById)
    val openUpdate = LocalOpenUpdateUrl.current
    val openNotice = LocalOpenNotice.current
    val check = rememberConfigCheck(paused?.scope ?: problem.scope, onCleared = onRetry)
    // Only offer Update when this channel can update from that URL; otherwise the
    // button would be refused by the opener and Check again is the honest action.
    val updateFix = (fix as? StatusFixAction.Update)
        ?.takeIf { openUpdate != null && isTrustedUpdateUrl(it.url, config.installChannel) }
    val canUpdate = updateFix != null
    TrackScreenUpdateOffer("problem.paused", canUpdate)
    ProblemFrame(
        if (canUpdate) 2 else 0,
        if (canUpdate) Lucide.Download else Lucide.Wrench,
        tone,
        paused?.title ?: problem.title,
        paused?.message ?: problem.message,
        modifier,
    ) {
        // Blank is no eta (ClientNotices guards the same field): it rendered
        // an empty pill with just a clock.
        paused?.etaDetail?.takeIf { it.isNotBlank() }?.let {
            Spacer(Modifier.height(Space.lg))
            Row(
                Modifier.background(tone.subtle, AppTheme.shapes.pill).padding(horizontal = Space.md, vertical = Space.sm),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(Space.sm),
            ) {
                Icon(Lucide.Clock, null, Modifier.size(16.dp), tint = tone.base)
                Text(it, style = MaterialTheme.typography.labelLarge, color = tone.onSubtle)
            }
        }
        Spacer(Modifier.height(Space.xl))
        if (updateFix != null && openUpdate != null) {
            Button({ openUpdate(updateFix.url) }, Modifier.testTag("problem.update"), prefix = Lucide.Download) {
                Text(updateFix.label.ifBlank { config.updateButtonLabel.ifBlank { "Update" } })
            }
        } else if (paused == null && problem.scope == null && onRetry != null) {
            // No pause the config knows and no scope to watch: rememberConfigCheck
            // with a null scope can never clear, so "Check again" always landed
            // on "Still paused" and onRetry never fired — a dead end claiming a
            // pause nothing confirms. Reloading is the honest action; a real
            // pause re-raises from the server.
            Button(
                onRetry.takeIf { !busy },
                Modifier.testTag("problem.check"),
                prefix = Lucide.RotateCw.takeIf { !busy },
            ) {
                if (busy) LoadingIndicator(Modifier.size(ButtonDefaults.IconSize))
                Text("Try again")
            }
        } else {
            val checking = check.state == ConfigCheckState.Checking || busy
            Button(
                check.check.takeIf { !checking },
                Modifier.testTag("problem.check"),
                prefix = Lucide.RotateCw.takeIf { !checking },
            ) {
                if (checking) LoadingIndicator(Modifier.size(ButtonDefaults.IconSize))
                Text(if (checking) "Checking…" else "Check again")
            }
            if (check.state == ConfigCheckState.StillPaused) {
                Text(
                    // Same unknown-pause case with no retry to offer: the check
                    // ran, but nothing confirms a pause, so don't claim one.
                    if (paused == null && problem.scope == null) "Checked just now" else "Still paused · checked just now",
                    Modifier.padding(top = Space.sm).testTag("problem.check.result"),
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        if (notice != null && openNotice != null) {
            Button({ openNotice(notice) }, Modifier.padding(top = Space.xs).testTag("problem.note"), variant = ButtonVariant.Ghost, size = ButtonSize.Sm) {
                Text("Read note")
            }
        }
    }
}

