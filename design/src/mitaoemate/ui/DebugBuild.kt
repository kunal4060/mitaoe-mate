package mitaoemate.ui

import androidx.compose.runtime.Composable

/**
 * True only in a debuggable (debug) build; false in release, including the demo build.
 * Same check the developer/settings features keep their own copy of; design needs one
 * because the problem Details button opens the developer-gated Inspector flow screen,
 * and the shell uses this copy to keep the 7-tap developer unlock inert in release.
 */
@Composable
expect fun isDebugBuild(): Boolean
