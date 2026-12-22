package mitaoemate.features.developer

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import com.composables.icons.lucide.Bug
import com.composables.icons.lucide.Lucide
import mitaoemate.core.SettingChange
import mitaoemate.core.SwitchKey
import mitaoemate.data.Settings
import mitaoemate.ui.EmptyView
import mitaoemate.ui.Page

@Composable
internal expect fun rememberStateDumpAction(): () -> Unit

internal expect fun clearWebViewCookies()

/** True only in a debuggable (debug) build; false in release, including the demo build. */
@Composable
internal expect fun isDebugBuild(): Boolean

/**
 * Developer tools (this screen, Inspector, flow logs, share-logs, copy-cookies) are
 * debug-only: docs/ARCHITECTURE.md keeps this module absent from release because the
 * inspector/logs are an exfiltration surface. The shell routes to these screens
 * unconditionally (the 7-tap unlock and the Settings link are now debuggable-only,
 * but a persisted flag or a direct route can still land here), so the screens gate
 * themselves here until the shell stops registering them in release.
 * This module cannot simply be dropped from release yet: it also houses the
 * user-facing Activity/Sync-history screens the shell imports unconditionally.
 * Defence in depth: the Rust core independently refuses every `dev_*` action
 * (cookie export, set-credentials, clears, forwarding-server override) and
 * `saved_password` in a non-debuggable build, so this UI gate is not the only
 * thing between a release caller and the credentials.
 * The blocked branch also clears the persisted unlock and Inspect traffic here,
 * for every gated screen: only DeveloperScreen used to, so a restored stack
 * landing on Inspector/Flow in release kept both flags, and a later debug
 * build's re-unlock silently re-armed the proxy/user-CA route.
 */
@Composable
internal fun DeveloperGate(
    title: String,
    id: String,
    content: @Composable () -> Unit,
) {
    if (isDebugBuild()) {
        content()
    } else {
        // Read in composition, not inside the effect: a restored stack can land
        // here while settings are still the boot defaults (developerEnabled
        // false), and an effect keyed on Unit never re-ran once the persisted
        // unlock loaded — the flag survived the release visit it was meant to
        // be cleared by. Keying on the value clears it whenever it lands true.
        val developerEnabled = Settings.current.developerEnabled
        LaunchedEffect(developerEnabled) {
            Settings.set(SettingChange.Switch(SwitchKey.INSPECT_TRAFFIC, false))
            if (developerEnabled) Settings.set(SettingChange.DeveloperEnabled(false))
        }
        Page(title, id) {
            Box(Modifier.fillMaxSize(), Alignment.Center) {
                EmptyView(
                    Lucide.Bug,
                    "Not available in this build",
                    Modifier.testTag("dev.blocked"),
                    message = "Developer tools are debug-only.",
                )
            }
        }
    }
}
