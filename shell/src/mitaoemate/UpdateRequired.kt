package mitaoemate

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.*
import com.composables.icons.lucide.ArrowUp
import com.composables.icons.lucide.Download
import com.composables.icons.lucide.Lucide
import kotlinx.coroutines.launch
import mitaoemate.core.ClientConfigView
import mitaoemate.core.ClientNotice
import mitaoemate.core.ClientUpdateInfo
import mitaoemate.core.InstallChannel
import mitaoemate.data.AppStore
import mitaoemate.data.attempt
import mitaoemate.platform.isTrustedUpdateUrl
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Button
import mitaoemate.ui.ButtonVariant
import mitaoemate.ui.Space
import mitaoemate.ui.nums
import mitaoemate.ui.system.SurfaceRole

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun UpdateRequired(
    remoteUpdate: ClientUpdateInfo? = null,
    config: ClientConfigView = AppStore.view.clientConfig,
    canBrowseOffline: Boolean = false,
    onBrowseOffline: (() -> Unit)? = null,
    onReadNote: (() -> Unit)? = null,
    linkedNotice: ClientNotice? = null,
) {
    val scheme = MaterialTheme.colorScheme
    val design = AppTheme.design
    val host = LocalHostAppActions.current
    val scope = rememberCoroutineScope()
    val versionPill = versionPill(
        currentVersion = config.appVersion,
        currentBuild = config.appBuild.takeIf { it > 0uL },
        targetVersion = remoteUpdate?.latestVersion,
        // The build that ships with latestVersion; minBuild only when the server names no latest.
        targetBuild = (remoteUpdate?.latestBuild
            ?: remoteUpdate?.takeIf { it.latestVersion.isNullOrBlank() }?.minBuild)?.takeIf { it > 0uL },
    )
    val isSideload = remoteUpdate != null &&
        (config.installChannel == InstallChannel.SIDELOAD || config.installChannel == InstallChannel.DEBUG)
    // A remote forced update on a build with no update destination (iOS
    // until distribution is decided) has nowhere for an Update button to
    // go. The gate still applies, but it must explain that honestly
    // instead of showing a dead "Update on Google Play"/APK button. A
    // host-store block (remoteUpdate == null, Android Play) always has one.
    // Not merely non-blank: a wrong-kind/untrusted URL (a repo issue, the ERP, a Play link
    // on a sideload build) would be refused by the opener or install nothing, leaving a
    // dead button as the only way out of this gate. It reads as no destination instead.
    val hasUpdateDestination = remoteUpdate == null ||
        isTrustedUpdateUrl(remoteUpdate.updateUrl, config.installChannel)
    val primaryLabel = if (isSideload) {
        val ver = normalizedVersion(remoteUpdate.latestVersion)
        if (ver != null) "Download v$ver APK" else "Download APK"
    } else {
        "Update"
    }
    // The config label names a destination ("Update unavailable" on a build with none);
    // never render that verdict as the button's own label when a destination exists.
    val updateLabel = cleanDisplayText(config.updateButtonLabel, 48)?.takeIf { it != "Update unavailable" } ?: primaryLabel
    val note = remoteUpdate?.note?.takeIf { it.isNotBlank() }
    // The update/offline actions are the only way out of this gate, so they stay pinned
    // below a scrollable content column: landscape, a short or split display, a large
    // font scale or a long remote note must never push them off-screen.
    BoxWithConstraints(
        Modifier.fillMaxSize().background(scheme.background).safeDrawingPadding().testTag("update.required"),
        Alignment.TopCenter,
    ) {
        val compact = maxHeight < 640.dp || LocalDensity.current.fontScale >= 1.3f
        Column(
            Modifier.widthIn(max = 560.dp).fillMaxSize()
                .padding(start = 24.dp, end = 24.dp, top = if (compact) 16.dp else 28.dp, bottom = if (compact) 16.dp else 24.dp),
        ) {
            Column(Modifier.weight(1f).verticalScroll(rememberScrollState())) {
                Box(
                    Modifier.padding(top = if (compact) 4.dp else 22.dp, bottom = if (compact) 16.dp else 24.dp)
                        .size(if (compact) 84.dp else 132.dp)
                        .background(scheme.primary, MaterialShapes.Cookie9Sided.toShape()),
                    Alignment.Center,
                ) {
                    Icon(Lucide.ArrowUp, null, Modifier.size(if (compact) 38.dp else 58.dp), tint = scheme.onPrimary)
                }
                Text(
                    "Update to keep using MITAOE Mate",
                    style = (if (compact) MaterialTheme.typography.headlineLargeEmphasized else MaterialTheme.typography.displaySmallEmphasized)
                        .copy(lineHeight = 1.04.em),
                )
                Text(
                    if (hasUpdateDestination) {
                        "This version is no longer supported. Updating takes about a minute and keeps everything you have saved."
                    } else {
                        "This version is no longer supported, and this build has no in-app update " +
                            "destination yet. Install the latest version from wherever you got " +
                            "MITAOE Mate, then reopen the app — everything you have saved is kept."
                    },
                    Modifier.padding(top = if (compact) 8.dp else 12.dp),
                    style = MaterialTheme.typography.bodyLarge,
                    color = scheme.onSurfaceVariant,
                )
                if (versionPill != null) {
                    Surface(
                        Modifier.padding(top = if (compact) 12.dp else 16.dp).testTag("update.required.version"),
                        shape = CircleShape,
                        color = scheme.surfaceContainerHigh,
                    ) {
                        Text(
                            versionPill,
                            Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
                            style = MaterialTheme.typography.labelMedium.nums(),
                            color = scheme.onSurfaceVariant,
                        )
                    }
                }
                val preview = linkedNotice?.shortMessage?.takeIf { it.isNotBlank() } ?: note
                // A linked notice with no title/message and no full note to
                // read would render an empty "What changed" card.
                if (preview != null || linkedNotice?.title?.isNotBlank() == true || onReadNote != null) {
                    design.surface.Container(
                        role = SurfaceRole.Card,
                        modifier = Modifier.padding(top = if (compact) 16.dp else 20.dp).fillMaxWidth(),
                        shape = design.shapes.extraLargeIncreased,
                        fill = AppTheme.colors.card,
                        borderColor = null,
                        onClick = null,
                        padding = PaddingValues(start = Space.lg, end = Space.lg, top = Space.lg, bottom = if (onReadNote != null) Space.sm else Space.lg),
                    ) {
                        Column {
                            Text("What changed", style = MaterialTheme.typography.labelMedium, color = scheme.onSurfaceVariant)
                            linkedNotice?.title?.takeIf { it.isNotBlank() }?.let {
                                Text(it, Modifier.padding(top = Space.xs), style = MaterialTheme.typography.titleMediumEmphasized)
                            }
                            preview?.let {
                                // Truncating only makes sense with a full note to
                                // open; without one the ellipsis hid the rest of
                                // the only explanation with no way to read it.
                                Text(it, Modifier.padding(top = Space.xs), style = MaterialTheme.typography.bodyMedium, color = scheme.onSurfaceVariant, maxLines = if (onReadNote != null) 4 else Int.MAX_VALUE, overflow = TextOverflow.Ellipsis)
                            }
                            if (onReadNote != null) {
                                // Text buttons pad 12 dp at the start; pull toward the start so the
                                // label lines up with the card text. Modifier.offset is layout-direction
                                // aware, so a negative x pulls toward the start in both LTR and RTL.
                                TextButton(
                                    onClick = onReadNote,
                                    modifier = Modifier.padding(top = Space.xs).offset(x = (-12).dp).testTag("update.required.note"),
                                ) {
                                    Text("Read full note", style = MaterialTheme.typography.labelLargeEmphasized)
                                }
                            }
                        }
                    }
                }
            }
            // Asking the store for the update can take seconds before its screen shows.
            var starting by remember { mutableStateOf(false) }
            val start: () -> Unit = {
                if (starting) {
                    // A second tap while the store/browser is opening must not launch it twice.
                } else if (remoteUpdate != null) {
                    starting = true
                    // This button is the gate's only way out: an opener that throws
                    // (a host without a browser, an OEM activity refusal) must not
                    // leave it spinning forever or take the gate down with it.
                    attempt { host.openUpdateUrl(remoteUpdate.updateUrl) }
                    // Re-enable once the opener has had its moment: returning from the
                    // store/browser without updating must find a live button, not a spinner.
                    scope.launch {
                        kotlinx.coroutines.delay(1_000)
                        starting = false
                    }
                } else {
                    starting = true
                    scope.launch {
                        try {
                            // Same rule as above: a store flow that throws is a
                            // failed tap to retry, not an uncaught crash at the gate.
                            attempt { host.openStoreForUpdate() }
                        } finally {
                            starting = false
                        }
                    }
                }
            }
            if (hasUpdateDestination) {
                Button(
                    onPress = start.takeUnless { starting },
                    modifier = Modifier.fillMaxWidth().padding(top = 16.dp).heightIn(min = 56.dp).testTag("update.required.start"),
                    prefix = Lucide.Download.takeUnless { starting },
                ) {
                    if (starting) LoadingIndicator(Modifier.size(24.dp)) else Text(updateLabel, style = MaterialTheme.typography.titleMediumEmphasized)
                }
            }
            // The store's name is already on the button when the label names it.
            if (hasUpdateDestination && host.updateStoreName.isNotBlank() && !updateLabel.contains(host.updateStoreName, ignoreCase = true)) {
                Text(
                    "Opens ${host.updateStoreName}",
                    Modifier.fillMaxWidth().padding(top = 12.dp),
                    style = MaterialTheme.typography.labelMedium,
                    color = scheme.onSurfaceVariant,
                    textAlign = TextAlign.Center,
                )
            }
            if (canBrowseOffline && onBrowseOffline != null) {
                Button(
                    onPress = onBrowseOffline,
                    modifier = Modifier.fillMaxWidth().padding(top = 12.dp).heightIn(min = 48.dp).testTag("update.required.offline"),
                    variant = ButtonVariant.Tonal,
                ) {
                    Text("Browse saved offline data", style = MaterialTheme.typography.labelLargeEmphasized)
                }
            }
        }
    }
}

/** A version without its v prefix or padding (" v1.2 " -> "1.2"), or null when blank.
 *  Only a v directly before a digit is a prefix, matching remoteVersionTitle. */
internal fun normalizedVersion(version: String?): String? {
    val v = cleanDisplayText(version, 32) ?: return null
    // A lone v is a prefix with no version after it, not a version named v:
    // keeping it rendered "Download vv APK" and a "vv" version pill.
    if (v == "v" || v == "V") return null
    return if (v.length > 1 && (v[0] == 'v' || v[0] == 'V') && v[1].isDigit()) v.substring(1) else v
}

/**
 * Remote-config/manifest display text (a version, the update button's label),
 * cleaned like the Wrapped semester name and the About version: control and
 * bidi-override characters stripped, Unicode spaces (which `\s` misses, so an
 * NBSP-only label or "Update\u00A0unavailable" slipped past the blank/verdict
 * checks) collapsed, and the length capped so a huge value cannot blow out
 * the gate's only button or the pill's title. Null when nothing printable is left.
 */
internal fun cleanDisplayText(raw: String?, maxLength: Int): String? =
    raw?.let { collapseDisplayText(it) }
        ?.take(maxLength)
        // One combined trim: trimming spaces first, then a cut surrogate
        // pair's high half, left the space before that pair in place.
        ?.trimEnd { it.isWhitespace() || it.isHighSurrogate() }
        ?.takeIf { it.isNotEmpty() }

/** "v3.2.7 → v3.2.8"; builds only when the versions alone can't tell the two apart. */
internal fun versionPill(currentVersion: String, currentBuild: ULong?, targetVersion: String?, targetBuild: ULong?): String? {
    val current = normalizedVersion(currentVersion)
    val target = normalizedVersion(targetVersion)
    if (current != null && target != null && current != target) return "v$current → v$target"
    fun part(version: String?, build: ULong?) = listOfNotNull(version?.let { "v$it" }, build?.takeIf { it > 0uL }?.let { "($it)" }).joinToString(" ")
    val from = part(current, currentBuild)
    val to = part(target, targetBuild)
    return when {
        to.isEmpty() || from == to -> null
        from.isEmpty() -> to
        else -> "$from → $to"
    }
}
