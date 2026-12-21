package mitaoemate.themes.liquidglass

import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

// shortcut: no live backdrop on iOS, so glass is the tinted fill of Android 11 and older; Skiko runs the same shader (RuntimeEffect) when it's wanted.
internal actual val liveGlassPlatformCapable: Boolean = false

@Composable
internal actual fun supportsLiveGlassBackdrop(): Boolean = false

@Composable
internal actual fun rememberPlatformGlassEffect(
    enabled: Boolean,
    width: Float,
    height: Float,
    cornerRadiusPx: Float,
    blurRadiusPx: Float,
    refraction: Float,
    dispersion: Float,
    lensBoost: Float,
    rimStrength: Float,
    tintColor: Color,
    tintAlpha: Float,
    dark: Boolean,
): PlatformGlassEffect = PlatformGlassEffect(renderEffect = null, ownsBaseFillAndRim = false)
