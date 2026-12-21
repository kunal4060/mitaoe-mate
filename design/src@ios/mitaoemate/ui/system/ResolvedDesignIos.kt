package mitaoemate.ui.system

import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import platform.Foundation.NSNotificationCenter
import platform.Foundation.NSOperationQueue
import platform.UIKit.UIAccessibilityIsReduceMotionEnabled
import platform.UIKit.UIAccessibilityReduceMotionStatusDidChangeNotification

@Composable
internal actual fun rememberSystemReducedMotion(): Boolean {
    var reduced by remember { mutableStateOf(UIAccessibilityIsReduceMotionEnabled()) }
    // Observe the system toggle: a plain remember kept the launch-time value
    // until the process died, so turning Reduce Motion on in Settings appeared
    // to do nothing in the app.
    DisposableEffect(Unit) {
        val observer = NSNotificationCenter.defaultCenter.addObserverForName(
            UIAccessibilityReduceMotionStatusDidChangeNotification,
            null,
            NSOperationQueue.mainQueue,
        ) { reduced = UIAccessibilityIsReduceMotionEnabled() }
        // Re-read after registering: a toggle between the initial remember
        // read and this effect posted its notification to nobody, and unlike
        // Android's lifecycle sync nothing replays it.
        reduced = UIAccessibilityIsReduceMotionEnabled()
        onDispose { NSNotificationCenter.defaultCenter.removeObserver(observer) }
    }
    return reduced
}
