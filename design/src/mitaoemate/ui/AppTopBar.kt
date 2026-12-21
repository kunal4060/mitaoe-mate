package mitaoemate.ui

import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import mitaoemate.ui.system.ThemeEffects

@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun AppTopBar(
    title: String,
    modifier: Modifier = Modifier,
    subtitle: String? = null,
    large: Boolean = false,
    scrollBehavior: TopAppBarScrollBehavior? = null,
    navigationIcon: @Composable () -> Unit = {},
    actions: @Composable RowScope.() -> Unit = {},
    titleContent: (@Composable () -> Unit)? = null,
) {
    val colors = TopAppBarDefaults.topAppBarColors(
        containerColor = MaterialTheme.colorScheme.background,
        scrolledContainerColor = MaterialTheme.colorScheme.background,
    )
    val titleText = titleContent ?: @Composable { Text(title, Modifier.semantics { heading() }, maxLines = 1, overflow = TextOverflow.Ellipsis) }
    val subtitleText = subtitle?.let { @Composable { Text(it, maxLines = 1, overflow = TextOverflow.Ellipsis) } }
    val design = AppTheme.design
    val haptics = rememberHaptics()
    Column(modifier.fillMaxWidth()) {
        if (large) {
            LargeFlexibleTopAppBar(
                titleText, Modifier.testTag("topbar"), subtitleText, navigationIcon = navigationIcon, actions = actions,
                colors = colors, scrollBehavior = scrollBehavior,
            )
        } else {
            MediumFlexibleTopAppBar(
                titleText, Modifier.testTag("topbar"), subtitleText, navigationIcon = navigationIcon, actions = actions,
                colors = colors, scrollBehavior = scrollBehavior,
            )
        }
        Box(
            // Easter-egg tap on the decoration strip: pointerInput, not clickable, so it
            // never appears in the semantics tree as an unlabeled button.
            Modifier
                .fillMaxWidth()
                .pointerInput(design.config) {
                    detectTapGestures {
                        haptics.tick()
                        ThemeEffects.triggerForConfig(design.config)
                    }
                },
        ) {
            design.surface.TopBarDecoration(Modifier.fillMaxWidth())
        }
    }
}
