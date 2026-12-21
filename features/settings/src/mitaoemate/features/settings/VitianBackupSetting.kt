package mitaoemate.features.settings

import androidx.compose.runtime.Composable

/**
 * Server backup is disabled in this local-only build (RED-TEAM-2 P0-2): the row renders
 * nothing and [onClick] is never invoked, wherever a caller still places it.
 */
@Composable
fun VitianBackupSetting(onClick: () -> Unit) = Unit
