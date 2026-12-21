package mitaoemate.features.vtop

import android.net.Uri
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import androidx.activity.OnBackPressedCallback
import androidx.activity.compose.LocalOnBackPressedDispatcherOwner
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.viewinterop.AndroidView
import mitaoemate.ui.ToastTone
import mitaoemate.ui.showToast

@Composable
internal actual fun rememberVtopBrowserController(
    onLoginPage: () -> Unit,
    onAuthenticated: () -> Unit,
    onLost: (flow: String) -> Unit,
): VtopBrowserController {
    val currentOnLoginPage by rememberUpdatedState(onLoginPage)
    val currentOnAuthenticated by rememberUpdatedState(onAuthenticated)
    val currentOnLost by rememberUpdatedState(onLost)
    var fileCallback by remember { mutableStateOf<ValueCallback<Array<Uri>>?>(null) }
    val files = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
        // Clear first, and never let a malformed picker result (or a callback
        // into a WebView that has since been destroyed) throw here: either
        // would leave the callback stored and the file input wedged.
        val callback = fileCallback
        fileCallback = null
        val value = runCatching {
            WebChromeClient.FileChooserParams.parseResult(result.resultCode, result.data)
        }.getOrNull()
        callback?.let { runCatching { it.onReceiveValue(value) } }
    }
    // Leaving the screen with the picker open must still answer the WebView,
    // or its file input stays wedged for the next visit.
    DisposableEffect(Unit) {
        onDispose {
            val callback = fileCallback
            fileCallback = null
            callback?.let { runCatching { it.onReceiveValue(null) } }
        }
    }
    return remember {
        lateinit var browser: VtopBrowser
        browser = VtopBrowser(
            onLoginPage = { currentOnLoginPage() },
            onAuthenticated = { currentOnAuthenticated() },
            onLost = { currentOnLost(browser.flow.orEmpty()) },
            onChooseFile = { callback, params ->
                fileCallback?.let { runCatching { it.onReceiveValue(null) } }
                fileCallback = callback
                runCatching { files.launch(params.createIntent()) }
                    .onFailure {
                        if (fileCallback === callback) fileCallback = null
                        runCatching { callback.onReceiveValue(null) }
                        // Answered, but not silently: without this the upload
                        // tap simply does nothing and the student retries it.
                        showToast(
                            "Couldn't open the file picker",
                            "Please try choosing the file again.",
                            tone = ToastTone.Error,
                        )
                    }
                // Handled either way: the callback has been answered above
                // on failure, so returning false would let the WebView
                // cancel a chooser that is already answered.
                true
            },
        )
        browser
    }
}

@Composable
internal actual fun rememberVtopAssetCache(): VtopAssetCache {
    val context = LocalContext.current
    return remember(context) {
        val assets = VtopAssets(context.cacheDir)
        object : VtopAssetCache {
            override fun bytes(): Long = assets.bytes()
            override fun clear() = assets.clear()
        }
    }
}

@Composable
internal actual fun rememberVtopBackHandler(
    enabled: Boolean,
    onStepBack: (onUnhandled: () -> Unit) -> Unit,
): () -> Unit {
    val dispatcher = LocalOnBackPressedDispatcherOwner.current?.onBackPressedDispatcher
    val currentOnStepBack by rememberUpdatedState(onStepBack)
    val currentEnabled by rememberUpdatedState(enabled)
    val callback = remember(dispatcher) {
        object : OnBackPressedCallback(false) {
            override fun handleOnBackPressed() = currentOnStepBack { close() }

            fun close() {
                isEnabled = false
                dispatcher?.onBackPressed()
                // If another callback consumed that press and this screen is
                // still here, restore the enabled state instead of staying
                // disabled until some unrelated recomposition.
                isEnabled = currentEnabled
            }
        }
    }
    SideEffect { callback.isEnabled = enabled }
    DisposableEffect(dispatcher, callback) {
        dispatcher?.addCallback(callback)
        onDispose { callback.remove() }
    }
    return remember(callback) { callback::close }
}

@Composable
internal actual fun VtopWebSurface(
    state: VtopWebState,
    controller: VtopBrowserController,
    background: Color,
    onViewAttached: (generation: Int) -> Unit,
    modifier: Modifier,
) {
    val browser = controller as VtopBrowser
    val currentOnViewAttached by rememberUpdatedState(onViewAttached)
    val generation = state.viewGeneration
    key(generation) {
        AndroidView(
            factory = { ctx ->
                browser.create(ctx, background.toArgb()).also { webView ->
                    webView.post {
                        if (browser.view === webView) currentOnViewAttached(generation)
                    }
                }
            },
            update = { it.setBackgroundColor(background.toArgb()) },
            modifier = modifier,
        )
    }
}
