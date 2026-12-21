package mitaoemate.ui.system

import androidx.compose.material3.ColorScheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import mitaoemate.ui.AppPalette
import mitaoemate.ui.Tone
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

/**
 * Lightweight runtime seed-to-Material3 scheme generator so users and theme packs can supply any
 * custom accent hex (or curated seed colors) without bundling `material-kolor` in the release APK.
 */
fun seededColorScheme(
    seed: Color,
    dark: Boolean,
    pureBlack: Boolean = false,
    secondarySeed: Color? = null,
    tertiarySeed: Color? = null,
    neutralTint: Float = 0.04f,
): Pair<ColorScheme, AppPalette> {
    val hsl = toHsl(seed)
    val secHsl = secondarySeed?.let(::toHsl) ?: floatArrayOf((hsl[0] + 18f) % 360f, (hsl[1] * 0.45f).coerceIn(0.12f, 0.45f), 0.5f)
    val tertHsl = tertiarySeed?.let(::toHsl) ?: floatArrayOf((hsl[0] + 60f) % 360f, (hsl[1] * 0.65f).coerceIn(0.2f, 0.7f), 0.5f)
    val sat = hsl[1].coerceIn(0.28f, 0.92f)
    val nSat = (sat * neutralTint).coerceIn(0f, 0.14f)

    fun pTone(l: Float, s: Float = sat) = fromHsl(hsl[0], s, l)
    fun sTone(l: Float) = fromHsl(secHsl[0], secHsl[1], l)
    fun tTone(l: Float) = fromHsl(tertHsl[0], tertHsl[1], l)
    fun nTone(l: Float) = fromHsl(hsl[0], nSat, l)

    val scheme = if (!dark) {
        // Contrast floor (DESIGN-REVIEW P1 #9): a fixed HSL lightness is not a fixed luminance —
        // a saturated yellow/cyan seed at L=0.42 sat at 1.64:1 as text on the background and
        // 1.98:1 under white onPrimary. Darken each accent until it clears WCAG AA 4.5:1
        // against the background; white on it then clears 4.5:1 too (background is near-white),
        // and onPrimary is still picked by measured contrast, not a luminance guess.
        val background = nTone(0.985f)
        val primary = readableTone(hsl[0], sat, 0.42f, background, darken = true)
        val onPrimary = bestOn(primary)
        val primaryContainer = pTone(0.90f, (sat * 0.78f).coerceAtMost(0.85f))
        val onPrimaryContainer = pTone(0.16f)
        val secondary = readableTone(secHsl[0], secHsl[1], 0.44f, background, darken = true)
        val secondaryContainer = sTone(0.90f)
        val tertiary = readableTone(tertHsl[0], tertHsl[1], 0.44f, background, darken = true)
        val tertiaryContainer = tTone(0.90f)
        lightColorScheme(
            primary = primary,
            onPrimary = onPrimary,
            primaryContainer = primaryContainer,
            onPrimaryContainer = onPrimaryContainer,
            inversePrimary = pTone(0.76f),
            secondary = secondary,
            onSecondary = bestOn(secondary),
            secondaryContainer = secondaryContainer,
            onSecondaryContainer = sTone(0.16f),
            tertiary = tertiary,
            onTertiary = bestOn(tertiary),
            tertiaryContainer = tertiaryContainer,
            onTertiaryContainer = tTone(0.16f),
            background = background,
            onBackground = nTone(0.11f),
            surface = background,
            onSurface = nTone(0.11f),
            surfaceVariant = nTone(0.90f),
            onSurfaceVariant = nTone(0.32f),
            surfaceTint = primary,
            inverseSurface = nTone(0.19f),
            inverseOnSurface = nTone(0.95f),
            error = Color(0xFFBF0715),
            onError = Color.White,
            errorContainer = Color(0xFFFFDAD6),
            onErrorContainer = Color(0xFF410002),
            outline = nTone(0.48f),
            outlineVariant = nTone(0.79f),
            scrim = Color.Black,
            surfaceBright = nTone(0.99f),
            surfaceDim = nTone(0.87f),
            surfaceContainerLowest = Color.White,
            surfaceContainerLow = nTone(0.96f),
            surfaceContainer = nTone(0.94f),
            surfaceContainerHigh = nTone(0.915f),
            surfaceContainerHighest = nTone(0.89f),
        )
    } else {
        // Dark accents already clear 4.5:1 for every hue (worst 6.69:1); the same floor
        // guards them so a future lightness tweak cannot silently regress it.
        val darkBackground = if (pureBlack) Color.Black else nTone(0.08f)
        val primary = readableTone(hsl[0], (sat * 0.85f).coerceIn(0.28f, 0.88f), 0.76f, darkBackground, darken = false)
        val onPrimary = pTone(0.14f)
        val primaryContainer = pTone(0.28f, (sat * 0.72f).coerceIn(0.22f, 0.75f))
        val onPrimaryContainer = pTone(0.92f)
        val secondary = readableTone(secHsl[0], secHsl[1], 0.76f, darkBackground, darken = false)
        val secondaryContainer = sTone(0.26f)
        val tertiary = readableTone(tertHsl[0], tertHsl[1], 0.76f, darkBackground, darken = false)
        val tertiaryContainer = tTone(0.28f)
        val bg = if (pureBlack) Color.Black else nTone(0.08f)
        val lowest = if (pureBlack) Color.Black else nTone(0.055f)
        val low = if (pureBlack) nTone(0.07f) else nTone(0.115f)
        val mid = if (pureBlack) nTone(0.10f) else nTone(0.14f)
        val high = if (pureBlack) nTone(0.14f) else nTone(0.175f)
        val highest = if (pureBlack) nTone(0.19f) else nTone(0.22f)
        darkColorScheme(
            primary = primary,
            onPrimary = onPrimary,
            primaryContainer = primaryContainer,
            onPrimaryContainer = onPrimaryContainer,
            inversePrimary = pTone(0.42f),
            secondary = secondary,
            onSecondary = sTone(0.15f),
            secondaryContainer = secondaryContainer,
            onSecondaryContainer = sTone(0.90f),
            tertiary = tertiary,
            onTertiary = tTone(0.15f),
            tertiaryContainer = tertiaryContainer,
            onTertiaryContainer = tTone(0.90f),
            background = bg,
            onBackground = nTone(0.91f),
            surface = bg,
            onSurface = nTone(0.91f),
            surfaceVariant = nTone(0.28f),
            onSurfaceVariant = nTone(0.75f),
            surfaceTint = primary,
            inverseSurface = nTone(0.90f),
            inverseOnSurface = nTone(0.19f),
            error = Color(0xFFFFB4AB),
            onError = Color(0xFF690005),
            errorContainer = Color(0xFF93000A),
            onErrorContainer = Color(0xFFFFDAD6),
            outline = nTone(0.56f),
            outlineVariant = nTone(0.29f),
            scrim = Color.Black,
            surfaceBright = nTone(0.24f),
            surfaceDim = bg,
            surfaceContainerLowest = lowest,
            surfaceContainerLow = low,
            surfaceContainer = mid,
            surfaceContainerHigh = high,
            surfaceContainerHighest = highest,
        )
    }

    val accentTone = if (!dark) {
        Tone(
            base = scheme.primary,
            subtle = lerp(scheme.primaryContainer, Color.White, 0.35f),
            onSubtle = scheme.onPrimaryContainer,
        )
    } else {
        Tone(
            base = scheme.primary,
            subtle = lerp(scheme.primaryContainer, scheme.surface, 0.3f),
            onSubtle = scheme.onPrimaryContainer,
        )
    }
    return scheme to AppPalette.fromSeed(scheme, dark, accentTone, seed)
}

private fun toHsl(c: Color): FloatArray {
    val r = c.red
    val g = c.green
    val b = c.blue
    val hi = max(r, max(g, b))
    val lo = min(r, min(g, b))
    val d = hi - lo
    val l = (hi + lo) * 0.5f
    val s = if (d < 1e-5f) 0f else d / (1f - abs(2f * l - 1f))
    val h = when {
        d < 1e-5f -> 0f
        hi == r -> 60f * (((g - b) / d) % 6f)
        hi == g -> 60f * (((b - r) / d) + 2f)
        else -> 60f * (((r - g) / d) + 4f)
    }
    return floatArrayOf((h + 360f) % 360f, s.coerceIn(0f, 1f), l.coerceIn(0f, 1f))
}

private fun fromHsl(h: Float, s: Float, l: Float): Color {
    val c = (1f - abs(2f * l - 1f)) * s
    val x = c * (1f - abs(((h / 60f) % 2f) - 1f))
    val m = l - c * 0.5f
    val (r, g, b) = when {
        h < 60f -> Triple(c, x, 0f)
        h < 120f -> Triple(x, c, 0f)
        h < 180f -> Triple(0f, c, x)
        h < 240f -> Triple(0f, x, c)
        h < 300f -> Triple(x, 0f, c)
        else -> Triple(c, 0f, x)
    }
    return Color((r + m).coerceIn(0f, 1f), (g + m).coerceIn(0f, 1f), (b + m).coerceIn(0f, 1f), 1f)
}

/** WCAG contrast ratio between two opaque colours, 1.0 (same) to 21.0 (black on white). */
internal fun contrastRatio(a: Color, b: Color): Float {
    val la = a.luminance()
    val lb = b.luminance()
    return (max(la, lb) + 0.05f) / (min(la, lb) + 0.05f)
}

/**
 * The tone at ([h], [s], [l]) moved toward black ([darken]) or white until it reads at
 * [floor]:1 against [against]. Hue and saturation are the user's seed and stay untouched;
 * only lightness gives, in 0.01 steps (at most ~40, so this is cheap and always terminates:
 * black on a near-white background and white on a near-black one both clear 4.5:1).
 */
internal fun readableTone(h: Float, s: Float, l: Float, against: Color, darken: Boolean, floor: Float = 4.5f): Color {
    var lightness = l
    var color = fromHsl(h, s, lightness)
    while (contrastRatio(color, against) < floor) {
        lightness += if (darken) -0.01f else 0.01f
        if (lightness <= 0f || lightness >= 1f) return fromHsl(h, s, lightness.coerceIn(0f, 1f))
        color = fromHsl(h, s, lightness)
    }
    return color
}

/** White or near-black, whichever actually contrasts more on [fill]. */
internal fun bestOn(fill: Color): Color =
    if (contrastRatio(Color.White, fill) >= contrastRatio(Color(0xFF141414), fill)) Color.White else Color(0xFF141414)
