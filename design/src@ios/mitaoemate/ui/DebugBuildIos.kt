@file:OptIn(kotlin.experimental.ExperimentalNativeApi::class)

package mitaoemate.ui

import androidx.compose.runtime.Composable

@Composable
actual fun isDebugBuild(): Boolean = kotlin.native.Platform.isDebugBinary
