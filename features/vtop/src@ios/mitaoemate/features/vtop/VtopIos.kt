@file:OptIn(ExperimentalForeignApi::class)

package mitaoemate.features.vtop

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.viewinterop.UIKitInteropInteractionMode
import androidx.compose.ui.viewinterop.UIKitInteropProperties
import androidx.compose.ui.viewinterop.UIKitView
import kotlinx.cinterop.ExperimentalForeignApi
import platform.Foundation.NSBundle
import platform.Foundation.NSCachesDirectory
import platform.Foundation.NSDate
import platform.Foundation.NSFileManager
import platform.Foundation.NSFileSize
import platform.Foundation.NSFileType
import platform.Foundation.NSFileTypeRegular
import platform.Foundation.NSNumber
import platform.Foundation.NSSearchPathForDirectoriesInDomains
import platform.Foundation.NSUserDomainMask
import platform.Foundation.distantPast
import platform.UIKit.UIColor
import platform.WebKit.WKWebsiteDataStore
import platform.WebKit.WKWebsiteDataTypeDiskCache
import platform.WebKit.WKWebsiteDataTypeMemoryCache
import platform.darwin.DISPATCH_TIME_NOW
import platform.darwin.NSEC_PER_SEC
import platform.darwin.dispatch_semaphore_create
import platform.darwin.dispatch_semaphore_signal
import platform.darwin.dispatch_semaphore_wait
import platform.darwin.dispatch_time
import mitaoemate.platform.isMainThread
import mitaoemate.platform.postMain
import mitaoemate.ui.LocalNav

@Composable
internal actual fun rememberVtopBrowserController(
    onLoginPage: () -> Unit,
    onAuthenticated: () -> Unit,
    onLost: (flow: String) -> Unit,
): VtopBrowserController {
    val currentOnLoginPage by rememberUpdatedState(onLoginPage)
    val currentOnAuthenticated by rememberUpdatedState(onAuthenticated)
    val currentOnLost by rememberUpdatedState(onLost)
    return remember { VtopIosBrowser({ currentOnLoginPage() }, { currentOnAuthenticated() }, { currentOnLost(it) }) }
}

@Composable
internal actual fun rememberVtopAssetCache(): VtopAssetCache = WebKitCache

/** WebKit's own cache of the site files; unlike Android's, the app keeps no copy itself. */
internal object WebKitCache : VtopAssetCache {
    /** WebKit doesn't tell its cache's size, so this adds up its folder: in Caches, or the bundle id's folder there. */
    override fun bytes(): Long {
        val caches = NSSearchPathForDirectoriesInDomains(NSCachesDirectory, NSUserDomainMask, true)
            .firstOrNull() as? String ?: return 0L
        val files = NSFileManager.defaultManager
        // Regular files only: subpaths include the directories themselves,
        // whose own NSFileSize would be counted on top of their contents.
        // A missing bundle id must not invent a "null/WebKit" folder either.
        val folders = listOfNotNull(
            "$caches/WebKit",
            NSBundle.mainBundle.bundleIdentifier?.takeIf { it.isNotEmpty() }?.let { "$caches/$it/WebKit" },
        ).distinct()
        var total = 0L
        for (folder in folders) {
            for (subpath in files.subpathsAtPath(folder).orEmpty()) {
                val attributes = files.attributesOfItemAtPath("$folder/$subpath", error = null) ?: continue
                if (attributes[NSFileType] != NSFileTypeRegular) continue
                val size = (attributes[NSFileSize] as? NSNumber)?.longLongValue ?: 0L
                if (size > 0L) total = if (Long.MAX_VALUE - total < size) Long.MAX_VALUE else total + size
            }
        }
        return total
    }

    /**
     * Cookies and the site's storage stay. Off the main thread this waits for WebKit, which
     * answers on the main thread; on it, waiting would freeze the app for the whole timeout
     * (the answer can never arrive), so the clear is simply started.
     */
    override fun clear() {
        if (isMainThread()) {
            WKWebsiteDataStore.defaultDataStore().removeDataOfTypes(setOf(WKWebsiteDataTypeDiskCache, WKWebsiteDataTypeMemoryCache), NSDate.distantPast) {}
            return
        }
        val cleared = dispatch_semaphore_create(0)
        postMain {
            WKWebsiteDataStore.defaultDataStore().removeDataOfTypes(setOf(WKWebsiteDataTypeDiskCache, WKWebsiteDataTypeMemoryCache), NSDate.distantPast) {
                dispatch_semaphore_signal(cleared)
            }
        }
        dispatch_semaphore_wait(cleared, dispatch_time(DISPATCH_TIME_NOW, 5 * NSEC_PER_SEC.toLong()))
    }
}

/** iOS has no back button, so the toolbar's arrow steps back through ERP's pages, then closes the screen. */
@Composable
internal actual fun rememberVtopBackHandler(
    enabled: Boolean,
    onStepBack: (onUnhandled: () -> Unit) -> Unit,
): () -> Unit {
    val nav = LocalNav.current
    return { if (enabled) onStepBack(nav::pop) else nav.pop() }
}

@OptIn(ExperimentalComposeUiApi::class)
@Composable
internal actual fun VtopWebSurface(
    state: VtopWebState,
    controller: VtopBrowserController,
    background: Color,
    onViewAttached: (generation: Int) -> Unit,
    modifier: Modifier,
) {
    val browser = controller as VtopIosBrowser
    val currentOnViewAttached by rememberUpdatedState(onViewAttached)
    val generation = state.viewGeneration
    key(generation) {
        UIKitView(
            factory = {
                browser.create(background.toUIColor()).also { web ->
                    postMain { if (browser.view == web) currentOnViewAttached(generation) }
                }
            },
            // A theme change while the surface stays composed recolours behind the page too.
            update = { web ->
                web.backgroundColor = background.toUIColor()
                web.scrollView.backgroundColor = background.toUIColor()
            },
            modifier = modifier,
            // The page gets every touch at once, rather than after Compose has passed on it.
            properties = UIKitInteropProperties(interactionMode = UIKitInteropInteractionMode.NonCooperative, isNativeAccessibilityEnabled = true),
        )
    }
}

private fun Color.toUIColor() = UIColor(red = red.toDouble(), green = green.toDouble(), blue = blue.toDouble(), alpha = alpha.toDouble())
