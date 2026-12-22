package mitaoemate.ui

import androidx.compose.material3.ColorScheme
import androidx.compose.ui.graphics.Color
import mitaoemate.ui.system.contrastRatio
import mitaoemate.ui.system.seededColorScheme
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

/**
 * DESIGN-REVIEW P1 #9: a custom seed must never produce text below WCAG AA 4.5:1.
 * Before the floor, a saturated yellow seed gave primary-on-background 1.64:1 and
 * white-on-primary 1.98:1; the sweep below covers every hue at several saturations,
 * every text-bearing role pair (not just primary), explicit secondary/tertiary seeds
 * (a saturated yellow tertiary seed gave onTertiaryContainer 3.36:1 in dark mode),
 * and pure-black surfaces.
 */
class SeedColorContrastTest {
    private fun assertAa(scheme: ColorScheme, palette: AppPalette, where: String) {
        val pairs = listOf(
            "primary/background" to (scheme.primary to scheme.background),
            "onPrimary/primary" to (scheme.onPrimary to scheme.primary),
            "onPrimaryContainer/primaryContainer" to (scheme.onPrimaryContainer to scheme.primaryContainer),
            "secondary/background" to (scheme.secondary to scheme.background),
            "onSecondary/secondary" to (scheme.onSecondary to scheme.secondary),
            "onSecondaryContainer/secondaryContainer" to (scheme.onSecondaryContainer to scheme.secondaryContainer),
            "tertiary/background" to (scheme.tertiary to scheme.background),
            "onTertiary/tertiary" to (scheme.onTertiary to scheme.tertiary),
            "onTertiaryContainer/tertiaryContainer" to (scheme.onTertiaryContainer to scheme.tertiaryContainer),
            "onBackground/background" to (scheme.onBackground to scheme.background),
            "onSurface/surface" to (scheme.onSurface to scheme.surface),
            "onSurfaceVariant/surface" to (scheme.onSurfaceVariant to scheme.surface),
            "onSurfaceVariant/surfaceContainerHighest" to (scheme.onSurfaceVariant to scheme.surfaceContainerHighest),
            "onSurfaceVariant/surfaceVariant" to (scheme.onSurfaceVariant to scheme.surfaceVariant),
            "inverseOnSurface/inverseSurface" to (scheme.inverseOnSurface to scheme.inverseSurface),
            // Snackbar action text: raw dark inversePrimary was 1.36:1 (yellow seed).
            "inversePrimary/inverseSurface" to (scheme.inversePrimary to scheme.inverseSurface),
            "onError/error" to (scheme.onError to scheme.error),
            "onErrorContainer/errorContainer" to (scheme.onErrorContainer to scheme.errorContainer),
            "accentTone.onSubtle/subtle" to (palette.accentTone.onSubtle to palette.accentTone.subtle),
            "onAccent/accent" to (palette.onAccent to palette.accent),
            // Fixed roles were left to the M3 baseline defaults (purple under
            // any seed); they now derive from the seed with the same floor.
            "onPrimaryFixed/primaryFixed" to (scheme.onPrimaryFixed to scheme.primaryFixed),
            "onPrimaryFixedVariant/primaryFixed" to (scheme.onPrimaryFixedVariant to scheme.primaryFixed),
            "onSecondaryFixed/secondaryFixed" to (scheme.onSecondaryFixed to scheme.secondaryFixed),
            "onSecondaryFixedVariant/secondaryFixed" to (scheme.onSecondaryFixedVariant to scheme.secondaryFixed),
            "onTertiaryFixed/tertiaryFixed" to (scheme.onTertiaryFixed to scheme.tertiaryFixed),
            "onTertiaryFixedVariant/tertiaryFixed" to (scheme.onTertiaryFixedVariant to scheme.tertiaryFixed),
        )
        for ((name, pair) in pairs) {
            val ratio = contrastRatio(pair.first, pair.second)
            assertTrue(ratio >= 4.5f, "$name $where was $ratio:1")
        }
        // Non-text UI boundary floor (WCAG 1.4.11); outlineVariant is decorative hairline only.
        val outline = contrastRatio(scheme.outline, scheme.surface)
        assertTrue(outline >= 3f, "outline/surface $where was $outline:1")
    }

    @Test
    fun customSeedClearsAaForEveryHue() {
        for (hue in 0 until 360 step 5) {
            for (sat in listOf(0.3f, 0.6f, 0.92f)) {
                val seed = Color.hsv(hue.toFloat(), sat, 0.85f)
                val (light, lightPalette) = seededColorScheme(seed, dark = false)
                assertAa(light, lightPalette, "light hue=$hue sat=$sat")
                val (dark, darkPalette) = seededColorScheme(seed, dark = true)
                assertAa(dark, darkPalette, "dark hue=$hue sat=$sat")
                val (black, blackPalette) = seededColorScheme(seed, dark = true, pureBlack = true)
                assertAa(black, blackPalette, "pureBlack hue=$hue sat=$sat")
            }
        }
    }

    @Test
    fun explicitSecondaryAndTertiarySeedsClearAa() {
        for (hue in 0 until 360 step 15) {
            val seed = Color.hsv(hue.toFloat(), 0.92f, 0.85f)
            val secondary = Color.hsv(((hue + 120) % 360).toFloat(), 1f, 0.9f)
            val tertiary = Color.hsv(((hue + 240) % 360).toFloat(), 1f, 0.9f)
            val (light, lightPalette) = seededColorScheme(seed, dark = false, secondarySeed = secondary, tertiarySeed = tertiary)
            assertAa(light, lightPalette, "light explicit hue=$hue")
            val (dark, darkPalette) = seededColorScheme(seed, dark = true, secondarySeed = secondary, tertiarySeed = tertiary)
            assertAa(dark, darkPalette, "dark explicit hue=$hue")
        }
    }

    @Test
    fun nonFiniteSeedAndTintStillClearAa() {
        // NaN used to pass through coerceIn into every neutral tone.
        val nanSeed = Color(Float.NaN, Float.POSITIVE_INFINITY, Float.NaN)
        val (light, lightPalette) = seededColorScheme(nanSeed, dark = false, neutralTint = Float.NaN)
        assertAa(light, lightPalette, "light nan seed/tint")
        val (dark, darkPalette) = seededColorScheme(nanSeed, dark = true, neutralTint = Float.POSITIVE_INFINITY)
        assertAa(dark, darkPalette, "dark nan seed/tint")
    }

    @Test
    fun achromaticSeedStaysNeutral() {
        // Black/white/grey hex has no hue (toHsl reports 0): the saturation
        // floors used to turn it into a muted red theme (primary ~#894D4D).
        for (seed in listOf(Color.Black, Color.White, Color(0xFF808080))) {
            for (dark in listOf(false, true)) {
                val (scheme, palette) = seededColorScheme(seed, dark = dark)
                assertAa(scheme, palette, "achromatic $seed dark=$dark")
                for (accent in listOf(scheme.primary, scheme.secondary, scheme.tertiary, scheme.primaryContainer)) {
                    assertTrue(
                        accent.red == accent.green && accent.green == accent.blue,
                        "achromatic seed produced tinted accent $accent dark=$dark",
                    )
                }
            }
        }
    }

    @Test
    fun turnedToneSurvivesNonFiniteHueAndSeed() {
        // roundToInt() throws on NaN: a non-finite accent hue must mean "no
        // turn" (the seed's own hue), and an out-of-range seed index clamps
        // instead of crashing the palette build.
        assertEquals(turnedTone(0, SEED_HUES[0], dark = false), turnedTone(0, Double.NaN, dark = false))
        assertEquals(turnedTone(0, SEED_HUES[0], dark = true), turnedTone(0, Double.POSITIVE_INFINITY, dark = true))
        assertEquals(turnedTone(3, 200.0, dark = false), turnedTone(99, 200.0, dark = false))
        // The low clamp too: a negative index must not index the tone table raw.
        assertEquals(turnedTone(0, 200.0, dark = false), turnedTone(-1, 200.0, dark = false))
        // Finite hues wrap: 720+10 harmonizes exactly like 10, as does -350.
        assertEquals(turnedTone(1, 10.0, dark = false), turnedTone(1, 730.0, dark = false))
        assertEquals(turnedTone(1, 10.0, dark = false), turnedTone(1, -350.0, dark = false))
    }
}
