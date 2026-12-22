package mitaoemate.ui

import android.app.WallpaperManager
import android.content.Context
import android.os.Build
import android.os.Handler
import android.os.Looper
import androidx.annotation.RequiresApi
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner

@RequiresApi(31)
private fun AppPalette.Companion.wallpaper(s: ColorScheme, dark: Boolean, context: Context): AppPalette {
    fun c(id: Int) = Color(context.getColor(id))
    val accent = if (!dark) Tone(c(android.R.color.system_accent1_600), c(android.R.color.system_accent1_50), c(android.R.color.system_accent1_800))
    else Tone(c(android.R.color.system_accent1_200), lerp(c(android.R.color.system_accent2_700), c(android.R.color.system_accent2_800), 0.5f), c(android.R.color.system_accent1_100))
    val hue = cam16Hue(s.primary.toArgb())
    return of(s, dark, accent, List(4) { turnedTone(it, hue, dark) })
}

@Composable
internal actual fun rememberDynamicWallpaperScheme(dark: Boolean, pureBlack: Boolean): Pair<ColorScheme, AppPalette>? {
    if (Build.VERSION.SDK_INT < 31) return null
    val context = LocalContext.current
    // Re-read on resume: the wallpaper (and its system colours) changes in
    // Settings/launcher while this app is backgrounded, and a plain
    // remember(dark, pureBlack, context) kept the old palette until the
    // process died or dark/pure-black toggled. The first ON_RESUME is the
    // observer syncing to an already-resumed lifecycle, not a return.
    var resumes by remember { mutableIntStateOf(0) }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    DisposableEffect(lifecycle, context) {
        // Already resumed: the sync ON_RESUME below is the duplicate to skip.
        // Not yet resumed: the first ON_RESUME is a real return and must count.
        var seenResume = !lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED)
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_RESUME) {
                if (seenResume) resumes++ else seenResume = true
            }
        }
        lifecycle.addObserver(observer)
        // Resume alone misses a wallpaper change while this app stays resumed
        // (split-screen Settings/launcher beside it, a live wallpaper cycling
        // its colours): no ON_RESUME ever re-read the palette, as with the
        // reduced-motion setting. Listen for the system wallpaper's colours.
        val wallpaper = runCatching { WallpaperManager.getInstance(context) }.getOrNull()
        val colorsListener = WallpaperManager.OnColorsChangedListener { _, which ->
            if (which and WallpaperManager.FLAG_SYSTEM != 0) resumes++
        }
        val listening = wallpaper != null && runCatching {
            wallpaper.addOnColorsChangedListener(colorsListener, Handler(Looper.getMainLooper()))
        }.isSuccess
        // Re-read once listening: the palette below was computed during
        // composition, before this effect registered the listener, so a
        // wallpaper change landing in between notified nobody and the sync
        // ON_RESUME is deliberately skipped above — the stale palette then
        // stayed until the next resume. One recompute closes the gap, as
        // iOS's reduced-motion observer re-reads after registering.
        if (listening) resumes++
        onDispose {
            lifecycle.removeObserver(observer)
            if (listening) runCatching { wallpaper?.removeOnColorsChangedListener(colorsListener) }
        }
    }
    return remember(dark, pureBlack, context, resumes) {
        val s = if (!dark) dynamicLightColorScheme(context)
        // surfaceDim is the background tone in every other dark scheme here
        // (seeded: surfaceDim = bg; tables: both the dark surface tone), so
        // leaving it dynamic-grey made pure-black surfaces disagree by role.
        else dynamicDarkColorScheme(context).let { if (pureBlack) it.copy(background = Color.Black, surface = Color.Black, surfaceDim = Color.Black, surfaceContainerLowest = Color.Black) else it }
        s to AppPalette.wallpaper(s, dark, context)
    }
}

/**
 * Google Sans Flex (variable, Latin subset with opsz 14, wdth 100 and ROND 0 pinned), one face per
 * used weight. Loaded via Android's resource Font API so AssetManager mmaps the TTF once instead
 * of copying 5 × 205 KB into Java DirectByteBuffers.
 */
@Composable
actual fun rememberFont(fontRes: Int): FontFamily = remember(fontRes) {
    // Remembered per resource, not in a process-global cache: two compositions
    // asking for different fonts (or a font change) must not overwrite each
    // other's family, and the Font descriptors themselves are cheap — the
    // resource loading/mmap is cached by the font resolver.
    if (fontRes == 0) {
        FontFamily.Default
    } else {
        FontFamily(
            Font(fontRes, FontWeight.Normal, variationSettings = FontVariation.Settings(FontVariation.weight(400))),
            Font(fontRes, FontWeight.Medium, variationSettings = FontVariation.Settings(FontVariation.weight(500))),
            Font(fontRes, FontWeight.SemiBold, variationSettings = FontVariation.Settings(FontVariation.weight(600))),
            Font(fontRes, FontWeight.Bold, variationSettings = FontVariation.Settings(FontVariation.weight(700))),
            Font(fontRes, FontWeight.ExtraBold, variationSettings = FontVariation.Settings(FontVariation.weight(800))),
        )
    }
}
