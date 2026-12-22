package mitaoemate

import androidx.compose.animation.*
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.*
import com.composables.icons.lucide.Check
import com.composables.icons.lucide.Download
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.TriangleAlert
import com.composables.icons.lucide.X
import mitaoemate.ui.AppTheme
import mitaoemate.ui.BottomDockState
import mitaoemate.ui.Button
import mitaoemate.ui.ButtonSize
import mitaoemate.ui.NavBarSpace
import mitaoemate.ui.ProgressBar
import mitaoemate.ui.Space
import mitaoemate.ui.neutralTone
import mitaoemate.ui.nums
import mitaoemate.ui.system.SurfaceRole

/** Download fraction from the host, clamped for display: NaN/out-of-range never renders as-is. */
internal fun updateFraction(fraction: Float): Float = if (fraction.isNaN()) 0f else fraction.coerceIn(0f, 1f)

internal fun updatePercent(fraction: Float): Int = (updateFraction(fraction) * 100).toInt()

/** "v1.2 available" whether or not the remote version already carries the v. */
internal fun remoteVersionTitle(version: String?): String {
    val v = cleanDisplayText(version, 32)?.takeUnless { it == "v" || it == "V" }
        ?: return "Update available"
    // Only a v directly before a digit is a version prefix; "version2" is a name,
    // and stripping/keeping its v as a prefix would misstate it either way.
    val prefixed = v.length > 1 && (v[0] == 'v' || v[0] == 'V') && v[1].isDigit()
    return if (prefixed) "$v available" else "v$v available"
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun UpdatePillHost(
    overridePill: UpdatePill? = null,
    onOverrideStart: (() -> Unit)? = null,
    onOverrideClick: (() -> Unit)? = null,
    overrideDismissible: Boolean = true,
    isForcedOffline: Boolean = false,
) {
    val host = LocalHostAppActions.current
    val activePill = overridePill ?: host.updatePill
    val bar by remember { derivedStateOf { NavBarSpace.px > 0 } }
    // An override pill is not the host's pill: dismissing it hides it here instead of
    // calling host.dismissUpdate (which would dismiss a different, unseen pill).
    var overrideDismissed by remember(overridePill) { mutableStateOf(false) }
    // One thing in the dock at a time: toasts win, and a screen already showing
    // its own update button keeps the pill away (except offline-forced, the only way back).
    val canShow = activePill != null && bar && !overrideDismissed && !BottomDockState.toastVisible &&
        (isForcedOffline || !BottomDockState.screenOffersUpdate)
    val insets = WindowInsets.navigationBars
    val motion = MaterialTheme.motionScheme
    AnimatedContent(
        activePill.takeIf { canShow },
        Modifier.fillMaxSize().wrapContentSize(Alignment.BottomCenter).navigationBarsPadding().padding(bottom = Space.lg).offset {
            val rest = insets.getBottom(this) + Space.lg.roundToPx()
            IntOffset(0, -(NavBarSpace.px + Space.md.roundToPx() - rest).coerceAtLeast(0))
        },
        transitionSpec = { (scaleIn(motion.fastSpatialSpec(), 0.9f) + fadeIn()) togetherWith (scaleOut(targetScale = 0.9f) + fadeOut()) using SizeTransform(clip = false) },
        contentAlignment = Alignment.BottomCenter,
        contentKey = { it?.let { p -> p::class to isForcedOffline } },
        label = "update",
    ) { p ->
        if (p != null) {
            Pill(
                p = p,
                // An override pill is not the host's pill (see dismiss above):
                // with no override start action it must do nothing, never
                // start the host's different, unseen update.
                onStart = if (overridePill != null) onOverrideStart ?: {} else host::startUpdate,
                onPillClick = if (overridePill != null) onOverrideClick else null,
                dismissible = if (overridePill != null) overrideDismissible else p !is UpdatePill.Downloading,
                forced = isForcedOffline,
                onDismiss = if (overridePill != null) ({ overrideDismissed = true }) else host::dismissUpdate,
                onRestart = if (overridePill != null) onOverrideStart ?: {} else host::completeUpdate,
            )
        }
    }
}

@Composable
private fun Pill(
    p: UpdatePill,
    onStart: () -> Unit,
    onPillClick: (() -> Unit)?,
    dismissible: Boolean,
    forced: Boolean,
    onDismiss: () -> Unit,
    onRestart: () -> Unit,
) {
    val scheme = MaterialTheme.colorScheme
    val tones = AppTheme.tones
    val design = AppTheme.design
    // Offline-forced reads as a neutral outlined state, never as a soft "new version" nudge.
    val tone = when {
        forced -> neutralTone
        p == UpdatePill.Ready -> tones.success
        else -> tones.accentTone
    }
    design.surface.Container(
        role = SurfaceRole.Toast,
        modifier = Modifier.padding(horizontal = Space.page).widthIn(max = 560.dp).fillMaxWidth().testTag("update.pill"),
        shape = design.surface.containerShape(SurfaceRole.Toast, design.shapes.pill),
        fill = if (forced) scheme.surface else scheme.surfaceContainerHigh,
        borderColor = if (forced) scheme.outlineVariant else null,
        onClick = if (forced) onPillClick ?: onStart else onPillClick,
        padding = PaddingValues(start = 8.dp, end = if (dismissible) 4.dp else 8.dp, top = 4.dp, bottom = 4.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(36.dp).background(tone.subtle, CircleShape), Alignment.Center) {
                val icon = when {
                    forced -> Lucide.TriangleAlert
                    p == UpdatePill.Ready -> Lucide.Check
                    else -> Lucide.Download
                }
                Icon(icon, null, Modifier.size(17.dp), tint = tone.onSubtle)
            }
            Column(Modifier.weight(1f).padding(horizontal = 10.dp)) {
                val title = when {
                    forced -> "Update required"
                    p == UpdatePill.Available -> "Update available"
                    p is UpdatePill.Downloading -> "Downloading update"
                    p == UpdatePill.Ready -> "Update ready"
                    p is UpdatePill.RemoteAvailable -> remoteVersionTitle(p.version)
                    else -> "Update available"
                }
                Text(title, style = MaterialTheme.typography.labelLargeEmphasized, maxLines = 1, overflow = TextOverflow.Ellipsis)
                when {
                    forced -> Subtitle("Offline mode · tap to update")
                    p is UpdatePill.Downloading -> ProgressBar(updateFraction(p.fraction), tones.accent, Modifier.padding(top = 5.dp), height = 4.dp)
                    p == UpdatePill.Ready -> Subtitle("Restart to use the new version.")
                    p is UpdatePill.RemoteAvailable -> p.note?.takeIf { it.isNotBlank() }?.let { Subtitle(it) }
                }
            }
            val action = Modifier.minimumInteractiveComponentSize()
            when (p) {
                is UpdatePill.Downloading -> Text(
                    "${updatePercent(p.fraction)}%",
                    Modifier.padding(horizontal = 12.dp).testTag("update.progress"),
                    style = MaterialTheme.typography.labelMedium.nums(),
                    color = scheme.onSurfaceVariant,
                )
                UpdatePill.Available -> Button(onStart, action.testTag("update.start"), size = ButtonSize.Sm) { Text("Update") }
                UpdatePill.Ready -> Button(onRestart, action.testTag("update.restart"), size = ButtonSize.Sm) { Text("Restart") }
                is UpdatePill.RemoteAvailable -> Button(onStart, action.testTag("update.start"), size = ButtonSize.Sm) {
                    Text(if (p.isSideload) "Get APK" else "Update", maxLines = 1)
                }
            }
            if (dismissible) {
                IconButton(onDismiss, Modifier.size(48.dp).testTag("update.close")) {
                    Icon(Lucide.X, "Close", Modifier.size(16.dp), tint = scheme.onSurfaceVariant)
                }
            }
        }
    }
}

@Composable
private fun Subtitle(text: String) {
    Text(text, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
}
