package mitaoemate.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import mitaoemate.platform.Platform

@Composable
internal actual fun rememberPlatformHaptics(): Haptics = remember { Haptics { kind -> Platform.actions.haptic(kind) } }
