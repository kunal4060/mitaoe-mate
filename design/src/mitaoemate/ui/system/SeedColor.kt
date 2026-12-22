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
    // An achromatic seed (black/white/grey hex) has no hue — toHsl reports 0, so
    // the saturation floors below turned it into a muted RED theme. Keep it
    // neutral instead: no floor on the primary, and derived secondary/tertiary
    // stay grey too (explicit secondary/tertiary seeds are still respected).
    val achromatic = hsl[1] < 0.001f
    val secHsl = secondarySeed?.let(::toHsl) ?: floatArrayOf(
        (hsl[0] + 18f) % 360f,
        if (achromatic) 0f else (hsl[1] * 0.45f).coerceIn(0.12f, 0.45f),
        0.5f,
    )
    val tertHsl = tertiarySeed?.let(::toHsl) ?: floatArrayOf(
        (hsl[0] + 60f) % 360f,
        if (achromatic) 0f else (hsl[1] * 0.65f).coerceIn(0.2f, 0.7f),
        0.5f,
    )
    val sat = if (achromatic) hsl[1] else hsl[1].coerceIn(0.28f, 0.92f)
    // A NaN tint would pass through coerceIn into every neutral tone as NaN.
    val tint = if (neutralTint.isFinite()) neutralTint else 0.04f
    val nSat = (sat * tint).coerceIn(0f, 0.14f)

    fun pTone(l: Float, s: Float = sat) = fromHsl(hsl[0], s, l)
    fun sTone(l: Float) = fromHsl(secHsl[0], secHsl[1], l)
    fun tTone(l: Float) = fromHsl(tertHsl[0], tertHsl[1], l)
    fun nTone(l: Float) = fromHsl(hsl[0], nSat, l)

    // Fixed roles are the same in light and dark by definition. They were the
    // one role family left to lightColorScheme()/darkColorScheme() defaults,
    // so any component reading primaryFixed & friends rendered Material's
    // baseline purple under an emerald/amber seed. Derive them from the seed
    // like every other role, with the same readable floor for their text.
    val primaryFixed = pTone(0.90f, (sat * 0.78f).coerceAtMost(0.85f))
    val secondaryFixed = sTone(0.90f)
    val tertiaryFixed = tTone(0.90f)
    // on*FixedVariant text pairs with the darker FixedDim tone in M3, so its
    // readable floor below is measured against dim, not Fixed: floored against
    // Fixed (L 0.90) a saturated-yellow variant read only ~4.1:1 on dim (0.80).
    val primaryFixedDim = pTone(0.80f, (sat * 0.78f).coerceAtMost(0.85f))
    val secondaryFixedDim = sTone(0.80f)
    val tertiaryFixedDim = tTone(0.80f)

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
        val onPrimaryContainer = readableTone(hsl[0], sat, 0.16f, primaryContainer, darken = true)
        val secondary = readableTone(secHsl[0], secHsl[1], 0.44f, background, darken = true)
        val secondaryContainer = sTone(0.90f)
        val tertiary = readableTone(tertHsl[0], tertHsl[1], 0.44f, background, darken = true)
        val tertiaryContainer = tTone(0.90f)
        lightColorScheme(
            primary = primary,
            onPrimary = onPrimary,
            primaryContainer = primaryContainer,
            onPrimaryContainer = onPrimaryContainer,
            // inversePrimary is text on inverseSurface (Snackbar action): the raw
            // 0.76 tone sat at ~4.5:1 worst-case here and 1.36:1 in dark (below),
            // so both go through the same readable floor as every other accent.
            inversePrimary = readableTone(hsl[0], sat, 0.76f, nTone(0.19f), darken = false),
            secondary = secondary,
            onSecondary = bestOn(secondary),
            secondaryContainer = secondaryContainer,
            onSecondaryContainer = readableTone(secHsl[0], secHsl[1], 0.16f, secondaryContainer, darken = true),
            tertiary = tertiary,
            onTertiary = bestOn(tertiary),
            tertiaryContainer = tertiaryContainer,
            onTertiaryContainer = readableTone(tertHsl[0], tertHsl[1], 0.16f, tertiaryContainer, darken = true),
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
            primaryFixed = primaryFixed,
            primaryFixedDim = primaryFixedDim,
            onPrimaryFixed = readableTone(hsl[0], sat, 0.10f, primaryFixed, darken = true),
            onPrimaryFixedVariant = readableTone(hsl[0], sat, 0.30f, primaryFixedDim, darken = true),
            secondaryFixed = secondaryFixed,
            secondaryFixedDim = secondaryFixedDim,
            onSecondaryFixed = readableTone(secHsl[0], secHsl[1], 0.10f, secondaryFixed, darken = true),
            onSecondaryFixedVariant = readableTone(secHsl[0], secHsl[1], 0.30f, secondaryFixedDim, darken = true),
            tertiaryFixed = tertiaryFixed,
            tertiaryFixedDim = tertiaryFixedDim,
            onTertiaryFixed = readableTone(tertHsl[0], tertHsl[1], 0.10f, tertiaryFixed, darken = true),
            onTertiaryFixedVariant = readableTone(tertHsl[0], tertHsl[1], 0.30f, tertiaryFixedDim, darken = true),
        )
    } else {
        // Dark accents already clear 4.5:1 for every hue (worst 6.69:1); the same floor
        // guards them so a future lightness tweak cannot silently regress it.
        val darkBackground = if (pureBlack) Color.Black else nTone(0.08f)
        val primary = readableTone(
            hsl[0],
            (sat * 0.85f).coerceIn(if (achromatic) 0f else 0.28f, 0.88f),
            0.76f,
            darkBackground,
            darken = false,
        )
        val onPrimary = pTone(0.14f)
        // Dark containers go through darkContainerTone: an explicit secondary/
        // tertiary seed keeps its full saturation, and a saturated cyan/yellow
        // container at these lightnesses is too luminous for even white text
        // (hue 180 at sat 1.0, L 0.26: white reads 4.47:1), so lightening the
        // on-container tone alone cannot reach AA — the container must give.
        val primaryContainer = darkContainerTone(hsl[0], (sat * 0.72f).coerceIn(if (achromatic) 0f else 0.22f, 0.75f), 0.28f)
        val onPrimaryContainer = readableTone(hsl[0], sat, 0.92f, primaryContainer, darken = false)
        val secondary = readableTone(secHsl[0], secHsl[1], 0.76f, darkBackground, darken = false)
        val secondaryContainer = darkContainerTone(secHsl[0], secHsl[1], 0.26f)
        val tertiary = readableTone(tertHsl[0], tertHsl[1], 0.76f, darkBackground, darken = false)
        val tertiaryContainer = darkContainerTone(tertHsl[0], tertHsl[1], 0.28f)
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
            inversePrimary = readableTone(hsl[0], sat, 0.42f, nTone(0.90f), darken = true),
            secondary = secondary,
            onSecondary = sTone(0.15f),
            secondaryContainer = secondaryContainer,
            onSecondaryContainer = readableTone(secHsl[0], secHsl[1], 0.90f, secondaryContainer, darken = false),
            tertiary = tertiary,
            onTertiary = tTone(0.15f),
            tertiaryContainer = tertiaryContainer,
            onTertiaryContainer = readableTone(tertHsl[0], tertHsl[1], 0.90f, tertiaryContainer, darken = false),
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
            primaryFixed = primaryFixed,
            primaryFixedDim = primaryFixedDim,
            onPrimaryFixed = readableTone(hsl[0], sat, 0.10f, primaryFixed, darken = true),
            onPrimaryFixedVariant = readableTone(hsl[0], sat, 0.30f, primaryFixedDim, darken = true),
            secondaryFixed = secondaryFixed,
            secondaryFixedDim = secondaryFixedDim,
            onSecondaryFixed = readableTone(secHsl[0], secHsl[1], 0.10f, secondaryFixed, darken = true),
            onSecondaryFixedVariant = readableTone(secHsl[0], secHsl[1], 0.30f, secondaryFixedDim, darken = true),
            tertiaryFixed = tertiaryFixed,
            tertiaryFixedDim = tertiaryFixedDim,
            onTertiaryFixed = readableTone(tertHsl[0], tertHsl[1], 0.10f, tertiaryFixed, darken = true),
            onTertiaryFixedVariant = readableTone(tertHsl[0], tertHsl[1], 0.30f, tertiaryFixedDim, darken = true),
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
    // A seed built from raw floats can carry NaN/∞ components; treat them as 0
    // rather than propagating NaN through the whole scheme.
    fun component(v: Float) = if (v.isFinite()) v.coerceIn(0f, 1f) else 0f
    val r = component(c.red)
    val g = component(c.green)
    val b = component(c.blue)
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

private fun fromHsl(hIn: Float, sIn: Float, lIn: Float): Color {
    val h = if (hIn.isFinite()) ((hIn % 360f) + 360f) % 360f else 0f
    val s = if (sIn.isFinite()) sIn.coerceIn(0f, 1f) else 0f
    val l = if (lIn.isFinite()) lIn.coerceIn(0f, 1f) else 0f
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
    // A NaN-component colour has NaN luminance; NaN ratio made readableTone's
    // floor check false and returned the unadjusted tone. Report no contrast
    // so the floor loop walks to its bound instead.
    if (la.isNaN() || lb.isNaN()) return 1f
    return (max(la, lb) + 0.05f) / (min(la, lb) + 0.05f)
}

/**
 * The tone at ([h], [s], [l]) moved toward black ([darken]) or white until it reads at
 * [floor]:1 against [against]. Hue and saturation are the user's seed and stay untouched;
 * only lightness gives, in 0.01 steps (at most ~40, so this is cheap and always terminates:
 * black on a near-white background and white on a near-black one both clear 4.5:1).
 */
internal fun readableTone(h: Float, s: Float, l: Float, against: Color, darken: Boolean, floor: Float = 4.5f): Color {
    // A NaN floor/lightness makes every contrast comparison false and returns the
    // unadjusted tone; fall back to the AA floor and a mid lightness instead.
    val cleanFloor = if (floor.isFinite()) floor.coerceIn(1f, 21f) else 4.5f
    var lightness = if (l.isFinite()) l.coerceIn(0f, 1f) else 0.5f
    var color = fromHsl(h, s, lightness)
    while (contrastRatio(color, against) < cleanFloor) {
        lightness += if (darken) -0.01f else 0.01f
        if (lightness <= 0f || lightness >= 1f) return fromHsl(h, s, lightness.coerceIn(0f, 1f))
        color = fromHsl(h, s, lightness)
    }
    return color
}

/**
 * A dark container tone at ([h], [s], [l]), darkened in the same 0.01 lightness
 * steps as [readableTone] until white text on it clears AA 4.5:1. That ceiling
 * is what the on-container tone lightens toward, so once white clears, the
 * readable on-tone (which ends at white at the latest) clears too. Containers
 * that already clear it — every derived-seed container, and the primary's
 * saturation-capped one — are returned unchanged; only a saturated explicit
 * secondary/tertiary seed moves, by at most a few steps. Always terminates:
 * a black container reads 21:1 under white.
 */
internal fun darkContainerTone(h: Float, s: Float, l: Float): Color {
    var lightness = if (l.isFinite()) l.coerceIn(0f, 1f) else 0.5f
    var color = fromHsl(h, s, lightness)
    while (contrastRatio(Color.White, color) < 4.5f && lightness > 0f) {
        lightness = (lightness - 0.01f).coerceAtLeast(0f)
        color = fromHsl(h, s, lightness)
    }
    return color
}

/** White or near-black, whichever actually contrasts more on [fill]. */
internal fun bestOn(fill: Color): Color =
    if (contrastRatio(Color.White, fill) >= contrastRatio(Color(0xFF141414), fill)) Color.White else Color(0xFF141414)
