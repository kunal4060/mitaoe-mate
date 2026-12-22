package mitaoemate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.material3.IconButton as M3IconButton
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.ChevronRight
import com.composables.icons.lucide.CircleCheck
import com.composables.icons.lucide.CirclePause
import com.composables.icons.lucide.Clock
import com.composables.icons.lucide.Download
import com.composables.icons.lucide.ExternalLink
import com.composables.icons.lucide.Info
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.RefreshCw
import com.composables.icons.lucide.TriangleAlert
import com.composables.icons.lucide.Wrench
import com.composables.icons.lucide.X
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import mitaoemate.core.ClientConfigView
import mitaoemate.core.ClientNotice
import mitaoemate.core.NoticeSeverity
import mitaoemate.core.PausedScope
import mitaoemate.core.StatusFixAction
import mitaoemate.data.AppScope
import mitaoemate.data.AppStore
import mitaoemate.data.attempt
import mitaoemate.data.coreFlow
import mitaoemate.data.orNull
import mitaoemate.platform.isTrustedRemoteConfigUrl
import mitaoemate.platform.isTrustedUpdateUrl
import mitaoemate.ui.system.BadgeRole
import mitaoemate.ui.system.SurfaceRole

/** Opens a notice's sheet; provided by the shell. */
val LocalOpenNotice = staticCompositionLocalOf<((ClientNotice) -> Unit)?> { null }

/** Opens an update link (Play listing or APK page); provided by the shell. */
val LocalOpenUpdateUrl = staticCompositionLocalOf<((String) -> Unit)?> { null }

/** Opens a paused scope's status sheet; provided by the shell. */
val LocalOpenPaused = staticCompositionLocalOf<((PausedScope) -> Unit)?> { null }

// All pause rules, route scopes, labels and fix actions are pre-evaluated in Rust (`vmate-domain`).
fun ClientConfigView.pausedFor(scope: String): PausedScope? = when (scope) {
    "vtop_login" -> loginPaused
    "vtop_writes" -> writesPaused
    else -> pausedScopes.firstOrNull { it.scope == scope }
        ?: if (scope.startsWith("page:") || scope == "background_sync") {
            pausedScopes.firstOrNull { it.scope == "vtop_all" }
        } else {
            null
        }
}

fun ClientConfigView.pausedForRoute(routeId: String): PausedScope? =
    pagePauses.firstOrNull { it.routeId == routeId }?.paused

fun ClientConfigView.noticeById(id: String): ClientNotice? =
    allMatchingNotices.firstOrNull { it.id == id } ?: notices.firstOrNull { it.id == id }

/**
 * The scope a notice sheet's "Check again" may watch: the linked pause, else an
 * affected scope that is actually paused now. Affected scopes are named whether or
 * not a kill switch pauses them (a heads-up about attendance), and checking one
 * that was never paused read as "cleared" on the first refresh, closing the sheet
 * under the student with no explanation.
 */
internal fun noticeCheckScope(
    linkedScope: String?,
    affectedScopes: List<String>,
    isPaused: (String) -> Boolean,
): String? = linkedScope ?: affectedScopes.firstOrNull(isPaused)

// One dismissal per notice revision at a time, shared by every shell surface
// (banner X on any tab, the sheet's Dismiss): the banner stays up until Rust's
// push lands, so a double-tap — or the sheet's dismissal racing the banner's —
// launched duplicate dismissNotice calls for the same id/revision. The login
// screen guards its own copy the same way; the shell surfaces had none. Keyed by
// id+revision, so a revision bump landing mid-dismissal is a new notice to
// dismiss, not a duplicate of the old one. Main thread only (tap handlers and
// AppScope's main dispatcher).
private val dismissingNotices = mutableSetOf<String>()

fun dismissNoticeOnce(notice: ClientNotice) {
    // Length-prefixed, not separator-joined: an id containing the separator
    // must not forge another notice's key.
    val key = "${notice.id.length}:${notice.id}:${notice.revision}"
    if (!dismissingNotices.add(key)) return
    AppScope.launch {
        try {
            attempt { coreFlow("notice.dismiss") { c, f -> c.dismissNotice(f, notice.id, notice.revision) } }
        } finally {
            // A failed dismissal clears its guard, so the notice that shows
            // again can be dismissed again.
            dismissingNotices -= key
        }
    }
}

enum class ConfigCheckState { Idle, Checking, StillPaused, Cleared }

class ConfigCheckHandle(val state: ConfigCheckState, val check: () -> Unit)

/** How long "checked just now" stays true before the line goes quiet again. */
private const val CHECKED_FRESH_MS = 60_000L

/**
 * "Check again" for a paused [scope]: refreshes the server config and says whether the pause is
 * still on. [onCleared] runs once the pause lifts, also when the new config lands a moment later.
 */
@Composable
fun rememberConfigCheck(scope: String?, onCleared: (() -> Unit)? = null): ConfigCheckHandle {
    val coroutines = rememberCoroutineScope()
    var state by remember(scope) { mutableStateOf(ConfigCheckState.Idle) }
    val cleared by rememberUpdatedState(onCleared)
    // Identity per scope visit, not the scope string: A -> B -> A while a
    // refresh is in flight made the first A's result pass a string compare
    // and land on the second A (state, and possibly onCleared, twice over).
    val scopeToken = remember(scope) { Any() }
    val currentToken by rememberUpdatedState(scopeToken)
    LaunchedEffect(state, scope) {
        if (state != ConfigCheckState.StillPaused) return@LaunchedEffect
        if (scope == null) {
            // Nothing to watch lift, but "checked just now" still gets its minute:
            // falling straight through to Idle made the feedback flash and vanish.
            delay(CHECKED_FRESH_MS)
            state = ConfigCheckState.Idle
            return@LaunchedEffect
        }
        // The config push can trail the refresh call by a frame or two; catch it if it lifts.
        val lifted = withTimeoutOrNull(CHECKED_FRESH_MS) {
            snapshotFlow { AppStore.view.clientConfig.pausedFor(scope) == null }.first { it }
        } == true
        if (lifted) {
            state = ConfigCheckState.Cleared
            cleared?.invoke()
        } else {
            state = ConfigCheckState.Idle
        }
    }
    return ConfigCheckHandle(state) {
        if (state != ConfigCheckState.Checking) {
            // Set Checking synchronously, before launching: the coroutine body runs a
            // frame later, so a double-tap in between launched two refreshes (and could
            // invoke onCleared twice).
            val checkScope = scope
            val checkToken = scopeToken
            // Suppress a repeat onCleared only when nothing re-paused since:
            // Cleared, pause back on, re-check clears it again is a new lift.
            val alreadyClear = state == ConfigCheckState.Cleared &&
                (checkScope == null || AppStore.view.clientConfig.pausedFor(checkScope) == null)
            state = ConfigCheckState.Checking
            coroutines.launch {
                // Offline or server down: the pause stays, and the line says so.
                orNull { coreFlow("config.refresh") { c, f -> c.refreshClientConfig(f) } }
                // The scope moved on while refreshing; this result is not its answer.
                if (currentToken !== checkToken) return@launch
                if (checkScope != null && AppStore.view.clientConfig.pausedFor(checkScope) == null) {
                    state = ConfigCheckState.Cleared
                    if (!alreadyClear) cleared?.invoke()
                } else {
                    state = ConfigCheckState.StillPaused
                }
            }
        }
    }
}

private const val STILL_PAUSED = "Still paused · checked just now"

/** A status's colours: the strip [fill], the [badge] tone and shape [variant], and text colours. */
private class StatusLook(
    val fill: Color,
    val badge: Tone,
    val variant: Int,
    val icon: ImageVector,
    val title: Color,
    val subtitle: Color,
)

// Badge variants (BadgeRole.Status): 0 Cookie9 (update, info), 1 Sunny (maintenance), 2 Burst (danger).
@Composable
private fun ClientNotice.look(): StatusLook {
    val t = AppTheme.tones
    val scheme = MaterialTheme.colorScheme
    return when {
        fixAction is StatusFixAction.Update -> t.accentTone.let { StatusLook(it.subtle, it, 0, Lucide.Download, it.onSubtle, it.onSubtle) }
        severity == NoticeSeverity.DANGER -> t.danger.let { StatusLook(it.subtle, it, 2, Lucide.TriangleAlert, it.onSubtle, it.onSubtle) }
        severity == NoticeSeverity.WARNING -> t.warning.let { StatusLook(it.subtle, it, 1, Lucide.TriangleAlert, it.onSubtle, it.onSubtle) }
        else -> StatusLook(AppTheme.colors.card, t.accentTone, 0, Lucide.Info, scheme.onSurface, scheme.onSurfaceVariant)
    }
}

@Composable
private fun PausedScope.look(): StatusLook {
    val tone = statusTone(fixAction)
    return if (fixAction is StatusFixAction.Update) StatusLook(tone.subtle, tone, 0, Lucide.Download, tone.onSubtle, tone.onSubtle)
    else StatusLook(tone.subtle, tone, 1, Lucide.Wrench, tone.onSubtle, tone.onSubtle)
}

/** An update is good news (accent); anything that only waits on the server is maintenance (warning). */
@Composable
internal fun statusTone(fix: StatusFixAction?): Tone =
    if (fix is StatusFixAction.Update) AppTheme.tones.accentTone else AppTheme.tones.warning

private val NoticeSeverity.label get() = when (this) {
    NoticeSeverity.DANGER -> "Important"
    NoticeSeverity.WARNING -> "Heads up"
    NoticeSeverity.INFO -> "Notice"
}

private val StatusIcon = 20.dp
private val StatusBadge = 40.dp

/** A one-row status card: badge, title, one line of detail, and trailing controls. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun StatusStrip(
    tag: String,
    look: StatusLook,
    title: String,
    subtitle: String,
    onClick: (() -> Unit)?,
    modifier: Modifier,
    trailingIsIcon: Boolean = false,
    trailing: @Composable () -> Unit,
) {
    val design = AppTheme.design
    design.surface.Container(
        role = SurfaceRole.Card,
        modifier = modifier.fillMaxWidth().testTag("$tag.banner"),
        shape = design.surface.containerShape(SurfaceRole.Card, design.shapes.extraLargeIncreased),
        fill = look.fill,
        borderColor = null,
        onClick = onClick,
        padding = PaddingValues(start = Space.sm, end = if (trailingIsIcon) 0.dp else Space.md, top = Space.sm, bottom = Space.sm),
    ) {
        Row(Modifier.heightIn(min = StatusBadge), verticalAlignment = Alignment.CenterVertically) {
            design.surface.Badge(BadgeRole.Status, look.badge.base, Modifier.size(StatusBadge), variant = look.variant) {
                Icon(look.icon, null, Modifier.size(StatusIcon), tint = look.fill)
            }
            Spacer(Modifier.width(Space.md))
            Column(Modifier.weight(1f)) {
                // A blank server title left an empty headline line over the
                // subtitle; promote the subtitle instead of showing a gap.
                Text(title.ifBlank { subtitle }, style = MaterialTheme.typography.titleSmallEmphasized, color = look.title, maxLines = 1, overflow = TextOverflow.Ellipsis)
                if (title.isNotBlank() && subtitle.isNotBlank()) {
                    Text(subtitle, style = MaterialTheme.typography.bodySmall, color = look.subtitle, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
            Spacer(Modifier.width(Space.sm))
            trailing()
        }
    }
}

@Composable
private fun StripChevron(color: Color) = Icon(Lucide.ChevronRight.autoMirrored(), null, Modifier.size(20.dp), tint = color)

@Composable
fun ClientNoticeBanner(
    notice: ClientNotice,
    onDetails: () -> Unit,
    onDismiss: (() -> Unit)?,
    modifier: Modifier = Modifier,
    onUpdate: (() -> Unit)? = null,
    queuedCount: Int = 0,
) {
    val look = notice.look()
    // A caller may offer Update for any update-fix notice; only keep it when this
    // channel can actually update from that URL, else the button is dead.
    val update = onUpdate.takeIf {
        (notice.fixAction as? StatusFixAction.Update)
            ?.let { fix -> isTrustedUpdateUrl(fix.url, AppStore.view.clientConfig.installChannel) } == true
    }
    TrackScreenUpdateOffer("notice.${notice.id}", update != null)
    val queued = if (queuedCount > 0) "+$queuedCount notice${if (queuedCount > 1) "s" else ""}" else null
    // A title-only notice (blank short/body) must not render a leading " · ".
    // A blank (non-null) etaShort is no eta: it must fall through to the short
    // message, not swallow it.
    val subtitle = listOfNotNull(
        notice.etaShort?.takeIf { it.isNotBlank() } ?: notice.shortMessage.takeIf { it.isNotBlank() },
        queued,
    ).joinToString(" · ")
    // Update and dismiss are independent: a dismissible update notice keeps both, the X last
    // (so the strip's end padding drops, as for a dismiss-only notice).
    StatusStrip("notice", look, notice.title, subtitle, onDetails, modifier, trailingIsIcon = onDismiss != null) {
        if (update == null && onDismiss == null) {
            StripChevron(look.subtitle)
        } else {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.xs)) {
                if (update != null) {
                    Button(update, Modifier.testTag("notice.update"), size = ButtonSize.Sm) { Text("Update", maxLines = 1) }
                }
                if (onDismiss != null) {
                    M3IconButton(onDismiss, Modifier.size(48.dp).testTag("notice.dismiss")) {
                        Icon(Lucide.X, "Dismiss", Modifier.size(18.dp), tint = look.subtitle)
                    }
                }
            }
        }
    }
}

@Composable
fun PausedScopeBanner(
    paused: PausedScope,
    onUpdate: (() -> Unit)?,
    onDetails: (() -> Unit)?,
    onCheckAgain: (() -> Unit)?,
    modifier: Modifier = Modifier,
    savedAt: Long? = null,
    checkedJustNow: Boolean = false,
) {
    val look = paused.look()
    val update = onUpdate.takeIf {
        (paused.fixAction as? StatusFixAction.Update)
            ?.let { fix -> isTrustedUpdateUrl(fix.url, AppStore.view.clientConfig.installChannel) } == true
    }
    TrackScreenUpdateOffer("paused.${paused.scope}", update != null)
    val openPaused = LocalOpenPaused.current
    val tapOpensDetails = onDetails != null || openPaused != null
    val tap = onDetails ?: openPaused?.let { open -> { open(paused) } } ?: onCheckAgain
    val subtitle = listOfNotNull(
        // A blank etaShort joined as a leading " · Saved …" (or, alone, hid
        // the message fallback behind a whitespace subtitle).
        if (checkedJustNow) "Checked just now" else paused.etaShort?.takeIf { it.isNotBlank() },
        savedAt?.takeIf { it > 0 }?.let { "Saved ${ago(it)}" },
    ).joinToString(" · ").ifBlank { paused.message }
    StatusStrip("paused", look, paused.title, subtitle, tap, modifier) {
        if (update != null) Button(update, Modifier.testTag("paused.update"), size = ButtonSize.Sm) { Text("Update", maxLines = 1) }
        // No tap target, no chevron promising one; a check-only tap gets a
        // refresh glyph, not a chevron promising a details sheet.
        else if (tapOpensDetails) StripChevron(look.subtitle)
        else if (tap != null) Icon(Lucide.RefreshCw, null, Modifier.size(20.dp), tint = look.subtitle)
    }
}

/** The login screen's card when signing in is paused on this version. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun LoginPausedCard(
    paused: PausedScope,
    config: ClientConfigView,
    onUpdate: () -> Unit,
    onReadNote: (() -> Unit)?,
    onCheckAgain: () -> Unit,
    modifier: Modifier = Modifier,
    checking: Boolean = false,
    checkResult: String? = null,
) {
    // An update fix whose URL this channel cannot update from would be refused by the
    // opener: offer Check again instead of a dead Update button. The chip/icon still
    // name the fix honestly; only the button needs a real destination.
    val isUpdateFix = paused.fixAction is StatusFixAction.Update
    val isUpdate = (paused.fixAction as? StatusFixAction.Update)
        ?.let { isTrustedUpdateUrl(it.url, config.installChannel) } == true
    val tone = statusTone(paused.fixAction)
    val design = AppTheme.design
    TrackScreenUpdateOffer("login.paused.${paused.scope}", isUpdate)
    design.surface.Container(
        role = SurfaceRole.Card,
        modifier = modifier.fillMaxWidth().testTag("login.paused"),
        shape = design.surface.containerShape(SurfaceRole.Card, design.shapes.extraLargeIncreased),
        fill = tone.subtle,
        borderColor = null,
        onClick = null,
        padding = PaddingValues(Space.lg),
    ) {
        Column {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.md)) {
                design.surface.Badge(BadgeRole.Status, tone.base, Modifier.size(StatusBadge), variant = if (isUpdateFix) 0 else 1) {
                    Icon(if (isUpdateFix) Lucide.Download else Lucide.Wrench, null, Modifier.size(StatusIcon), tint = tone.subtle)
                }
                StatusChip(if (isUpdateFix) "Update needed" else "Maintenance", tone)
            }
            Spacer(Modifier.height(Space.md))
            Text(paused.title, style = MaterialTheme.typography.titleLargeEmphasized, color = tone.onSubtle)
            Spacer(Modifier.height(Space.xs))
            Text(paused.message, style = MaterialTheme.typography.bodyMedium, color = tone.onSubtle)
            // A blank etaDetail rendered an empty pill with just a clock.
            paused.etaDetail?.takeIf { it.isNotBlank() }?.let {
                Spacer(Modifier.height(Space.md))
                EtaPill(it, tone)
            }
            Spacer(Modifier.height(Space.lg))
            if (isUpdate) {
                Button(
                    onUpdate,
                    Modifier.fillMaxWidth().heightIn(min = ButtonDefaults.MediumContainerHeight).testTag("login.paused.update"),
                    prefix = Lucide.Download,
                ) { Text(config.updateButtonLabel.ifBlank { "Update" }, style = MaterialTheme.typography.titleSmall) }
            } else {
                Button(
                    onCheckAgain.takeIf { !checking },
                    Modifier.fillMaxWidth().heightIn(min = ButtonDefaults.MediumContainerHeight).testTag("login.paused.check"),
                    prefix = Lucide.RefreshCw.takeIf { !checking },
                ) {
                    if (checking) LoadingIndicator(Modifier.size(ButtonDefaults.IconSize))
                    Text(if (checking) "Checking…" else "Check again", style = MaterialTheme.typography.titleSmall)
                }
            }
            checkResult?.takeIf { it.isNotBlank() }?.let {
                Text(
                    it,
                    Modifier.fillMaxWidth().padding(top = Space.sm).testTag("login.paused.result"),
                    style = MaterialTheme.typography.labelMedium,
                    color = tone.onSubtle,
                    textAlign = TextAlign.Center,
                )
            }
            onReadNote?.let {
                Button(
                    it,
                    Modifier.align(Alignment.CenterHorizontally).padding(top = Space.xs).testTag("login.paused.note"),
                    variant = ButtonVariant.Ghost,
                    size = ButtonSize.Sm,
                ) { Text("Read note") }
            }
        }
    }
}

/** A clean inset row with a clock and when the pause is expected to lift. */
@Composable
private fun EtaPill(text: String, tone: Tone, modifier: Modifier = Modifier) {
    Row(
        modifier
            .background(MaterialTheme.colorScheme.surfaceContainerLowest, AppTheme.shapes.pill)
            .padding(horizontal = Space.md, vertical = Space.sm),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Space.sm),
    ) {
        Icon(Lucide.Clock, null, Modifier.size(16.dp), tint = tone.base)
        Text(text, style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurface)
    }
}

@Composable
fun ClientNoticeSheet(
    notice: ClientNotice,
    config: ClientConfigView,
    onDismiss: () -> Unit,
    onUpdate: (String) -> Unit,
    onOpenVtop: (() -> Unit)? = null,
    // Permanently dismisses the notice (and closes the sheet); distinct from [onDismiss],
    // which only closes the sheet. Pass only when the notice is dismissible.
    onDismissNotice: (() -> Unit)? = null,
) {
    val look = notice.look()
    val linked = config.pausedScopes.firstOrNull { it.noticeId == notice.id }
    val checkScope = noticeCheckScope(linked?.scope, notice.affectedScopes) { config.pausedFor(it) != null }
    // affectedScopeLabels names every affected scope, paused or not (a
    // below-build update note about Marks, a heads-up about attendance):
    // passing it as the sheet's "Paused" list claimed a kill switch that
    // may not exist. Only scopes actually paused now belong there — the
    // linked pauses, plus any affected scope a pause currently covers
    // (its own label, so a vtop_all pause reads as the broad pause it is).
    val pausedLabels = (
        config.pausedScopes.filter { it.noticeId == notice.id }.map { it.label } +
            notice.affectedScopes.mapNotNull { config.pausedFor(it)?.label }
        ).distinct()
    val isUpdate = notice.fixAction is StatusFixAction.Update
    StatusSheet(
        tag = "notice.sheet",
        chip = if (isUpdate) "Update needed" else notice.severity.label,
        tone = look.badge,
        chipIcon = look.icon,
        updatedAt = notice.updatedAt,
        title = notice.title,
        body = notice.body.ifBlank { notice.shortMessage },
        etaDetail = notice.etaDetail,
        paused = pausedLabels,
        fixAction = notice.fixAction,
        checkScope = checkScope,
        // An info notice with nothing paused has nothing to check.
        canCheck = checkScope != null,
        fixBuild = linked?.fixBuild ?: notice.belowBuild,
        config = config,
        onUpdate = onUpdate,
        onOpenErp = onOpenVtop.takeIf { notice.isVtopScope },
        onCleared = onDismiss,
        onDismissNotice = onDismissNotice,
    )
}

@Composable
fun PausedStatusSheet(
    paused: PausedScope,
    config: ClientConfigView,
    onDismiss: () -> Unit,
    onUpdate: (String) -> Unit,
    onOpenVtop: (() -> Unit)? = null,
    onCleared: (() -> Unit)? = null,
) {
    val look = paused.look()
    val note = paused.noticeId?.let(config::noticeById)
    StatusSheet(
        tag = "paused.sheet",
        chip = if (paused.fixAction is StatusFixAction.Update) "Update needed" else "Maintenance",
        tone = look.badge,
        chipIcon = look.icon,
        updatedAt = note?.updatedAt ?: 0u,
        title = paused.title,
        // As in ClientNoticeSheet: a blank body falls back to the note's
        // short message before the generic paused message.
        body = note?.body?.takeIf { it.isNotBlank() }
            ?: note?.shortMessage?.takeIf { it.isNotBlank() }
            ?: paused.message,
        etaDetail = paused.etaDetail,
        paused = listOf(paused.label),
        fixAction = paused.fixAction,
        checkScope = paused.scope,
        canCheck = true,
        fixBuild = paused.fixBuild,
        config = config,
        onUpdate = onUpdate,
        onOpenErp = onOpenVtop.takeIf { paused.isVtopScope },
        onCleared = {
            onCleared?.invoke()
            onDismiss()
        },
        onDismiss = onDismiss,
    )
}

@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun StatusSheet(
    tag: String,
    chip: String,
    tone: Tone,
    chipIcon: ImageVector,
    updatedAt: ULong,
    title: String,
    body: String,
    etaDetail: String?,
    paused: List<String>,
    fixAction: StatusFixAction,
    checkScope: String?,
    canCheck: Boolean,
    fixBuild: ULong?,
    config: ClientConfigView,
    onUpdate: (String) -> Unit,
    onOpenErp: (() -> Unit)?,
    onCleared: () -> Unit,
    onDismiss: () -> Unit = onCleared,
    onDismissNotice: (() -> Unit)? = null,
) {
    val scheme = MaterialTheme.colorScheme
    val tones = AppTheme.tones
    val check = rememberConfigCheck(checkScope, onCleared)
    val working = listOf("Saved data")
    // Only an update button actually shown suppresses the dock pill: an untrusted
    // or wrong-kind URL falls through to Check again (or nothing) below.
    TrackScreenUpdateOffer(
        "sheet.update",
        (fixAction as? StatusFixAction.Update)?.let { isTrustedUpdateUrl(it.url, config.installChannel) } == true,
    )
    AppSheet(onDismiss, tag) {
        Column(
            Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = Space.xl).padding(bottom = Space.xl),
            verticalArrangement = Arrangement.spacedBy(Space.md),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.sm)) {
                StatusChip(chip, tone, icon = chipIcon)
                if (updatedAt > 0u) {
                    // Coerce before narrowing: a server-supplied ULong past
                    // Long.MAX_VALUE wrapped negative in toLong() and ago()
                    // rendered it as an absurd "…d ago" instead of "just now".
                    Text(ago(updatedAt.coerceAtMost(Long.MAX_VALUE.toULong()).toLong()), style = MaterialTheme.typography.labelMedium, color = scheme.onSurfaceVariant)
                }
            }
            Text(title, Modifier.semantics { heading() }, style = MaterialTheme.typography.headlineSmallEmphasized)
            // A notice with no body/short/message left a blank line of
            // bodyLarge (plus its spacing) under the title.
            if (body.isNotBlank()) Text(body, style = MaterialTheme.typography.bodyLarge, color = scheme.onSurfaceVariant)
            StatusRow(fixAction, etaDetail, check.state, tone)
            if (paused.any { it.isNotBlank() }) {
                CapabilityCard(
                    listOf(
                        Triple(Lucide.CirclePause, tones.warning.base, "Paused" to paused),
                        Triple(Lucide.CircleCheck, tones.success.base, "Still working" to working),
                    ),
                )
            }
            Spacer(Modifier.height(Space.xs))
            val big = Modifier.fillMaxWidth().heightIn(min = ButtonDefaults.MediumContainerHeight)
            val checkAgainButton: @Composable () -> Unit = {
                if (canCheck) {
                    val checking = check.state == ConfigCheckState.Checking
                    Button(
                        check.check.takeIf { !checking },
                        big.testTag("notice.sheet.check"),
                        prefix = Lucide.RefreshCw.takeIf { !checking },
                    ) {
                        if (checking) LoadingIndicator(Modifier.size(ButtonDefaults.IconSize))
                        Text(if (checking) "Checking…" else "Check again", style = MaterialTheme.typography.titleSmall)
                    }
                }
            }
            when (fixAction) {
                // No button the opener would refuse: an untrusted/wrong-kind URL falls
                // through to Check again (when there is anything to check) instead.
                is StatusFixAction.Update -> if (isTrustedUpdateUrl(fixAction.url, config.installChannel)) Button(
                    { onUpdate(fixAction.url) },
                    big.testTag("notice.sheet.update"),
                    prefix = Lucide.Download,
                ) { Text(fixAction.label.ifBlank { config.updateButtonLabel.ifBlank { "Update" } }, style = MaterialTheme.typography.titleSmall) } else checkAgainButton()
                // Same fall-through as Update: an untrusted link used to leave the
                // sheet with no primary action at all, even when a pause could be
                // re-checked.
                is StatusFixAction.Link -> if (isTrustedRemoteConfigUrl(fixAction.url, config.installChannel)) Button(
                    { onUpdate(fixAction.url) },
                    big.testTag("notice.sheet.action"),
                    prefix = Lucide.ExternalLink.autoMirrored(),
                ) { Text(fixAction.label.ifBlank { "Open link" }, style = MaterialTheme.typography.titleSmall) } else checkAgainButton()
                StatusFixAction.Wait -> checkAgainButton()
            }
            onOpenErp?.let {
                Button(it, Modifier.fillMaxWidth().testTag("notice.sheet.erp"), variant = ButtonVariant.Outline, prefix = Lucide.ExternalLink.autoMirrored()) {
                    Text("Open ERP in browser")
                }
            }
            // A dismissible notice stays dismissible from its sheet too, even when the
            // primary action above is Update; swipe/back only closes the sheet.
            onDismissNotice?.let {
                Button(it, Modifier.fillMaxWidth().testTag("notice.sheet.dismiss"), variant = ButtonVariant.Ghost) {
                    Text("Dismiss notice")
                }
            }
            // Fix build stands alone when the version string is blank;
            // nesting it under the version hid it entirely.
            val versionLine = listOfNotNull(
                config.appVersion.takeIf { it.isNotBlank() }?.let { "MITAOE Mate $it" },
                fixBuild?.let { "Fix in build $it" },
            ).joinToString(" · ")
            if (versionLine.isNotEmpty()) {
                Text(
                    versionLine,
                    Modifier.fillMaxWidth(),
                    style = MaterialTheme.typography.labelSmall,
                    color = scheme.onSurfaceVariant,
                    textAlign = TextAlign.Center,
                )
            }
        }
    }
}

/** When it ends, or that an update fixes it; "Check again" feedback lands here too. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun StatusRow(fix: StatusFixAction, etaDetail: String?, check: ConfigCheckState, tone: Tone) {
    // A blank etaDetail is no eta: it showed an empty headline row and hid
    // the update headline (and picked the clock icon over the download one).
    val eta = etaDetail?.takeIf { it.isNotBlank() }
    val headline = eta ?: if (fix is StatusFixAction.Update) "Fixed in the latest version" else null
    val feedback = when (check) {
        ConfigCheckState.Checking -> "Checking…"
        ConfigCheckState.StillPaused -> STILL_PAUSED
        ConfigCheckState.Idle, ConfigCheckState.Cleared -> null
    }
    if (headline == null && feedback == null) return
    val design = AppTheme.design
    val scheme = MaterialTheme.colorScheme
    design.surface.Container(
        role = SurfaceRole.Tile,
        modifier = Modifier.fillMaxWidth().testTag("status.row"),
        shape = design.shapes.largeIncreased,
        fill = AppTheme.colors.card,
        borderColor = null,
        onClick = null,
        padding = PaddingValues(Space.md),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.md)) {
            Box(Modifier.size(StatusBadge).background(tone.subtle, CircleShape), Alignment.Center) {
                if (check == ConfigCheckState.Checking) LoadingIndicator(Modifier.size(24.dp), color = tone.base)
                else Icon(if (fix is StatusFixAction.Update && eta == null) Lucide.Download else Lucide.Clock, null, Modifier.size(StatusIcon), tint = tone.base)
            }
            Column(Modifier.weight(1f)) {
                headline?.let { Text(it, style = MaterialTheme.typography.titleSmallEmphasized) }
                feedback?.let {
                    Text(
                        it,
                        Modifier.testTag("status.feedback"),
                        style = if (headline == null) MaterialTheme.typography.titleSmallEmphasized else MaterialTheme.typography.bodySmall,
                        color = if (headline == null) scheme.onSurface else scheme.onSurfaceVariant,
                    )
                }
            }
        }
    }
}

/** "Paused" and "Still working" as two grouped rows, so the student sees the blast radius at a glance. */
@Composable
private fun CapabilityCard(rows: List<Triple<ImageVector, Color, Pair<String, List<String>>>>) {
    val shapes = AppTheme.shapes
    val scheme = MaterialTheme.colorScheme
    // Blank server labels joined as ", , " and a row of only blanks still
    // rendered; drop both (the corner maths below uses the filtered list).
    val visible = rows.mapNotNull { (icon, tint, row) ->
        val items = row.second.filter { it.isNotBlank() }.distinct()
        if (items.isEmpty()) null else Triple(icon, tint, row.first to items)
    }
    Column(
        Modifier.fillMaxWidth().testTag("status.capabilities"),
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        visible.forEachIndexed { i, (icon, tint, row) ->
            val (label, items) = row
            val big = shapes.cornerRadius(20.dp)
            val small = shapes.cornerRadius(4.dp)
            val shape = RoundedCornerShape(
                topStart = if (i == 0) big else small,
                topEnd = if (i == 0) big else small,
                bottomStart = if (i == visible.lastIndex) big else small,
                bottomEnd = if (i == visible.lastIndex) big else small,
            )
            Row(
                Modifier.fillMaxWidth().background(AppTheme.colors.card, shape).padding(horizontal = Space.lg, vertical = Space.md),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(Space.md),
            ) {
                Icon(icon, null, Modifier.size(18.dp), tint = tint)
                Text(label, style = MaterialTheme.typography.labelLarge, color = scheme.onSurfaceVariant)
                Text(
                    items.joinToString(", "),
                    Modifier.weight(1f),
                    style = MaterialTheme.typography.bodyMedium,
                    color = scheme.onSurface,
                    textAlign = TextAlign.End,
                )
            }
        }
    }
}
