package mitaoemate.ui

import androidx.compose.ui.graphics.Color
import mitaoemate.ui.system.contrastRatio
import mitaoemate.ui.system.seededColorScheme
import kotlin.test.Test
import kotlin.test.assertTrue

/**
 * DESIGN-REVIEW P1 #9: a custom seed must never produce text below WCAG AA 4.5:1.
 * Before the floor, a saturated yellow seed gave primary-on-background 1.64:1 and
 * white-on-primary 1.98:1; the sweep below covers every hue at several saturations.
 */
class SeedColorContrastTest {
    @Test
    fun customSeedClearsAaForEveryHue() {
        for (hue in 0 until 360 step 5) {
            for (sat in listOf(0.3f, 0.6f, 0.92f)) {
                val seed = Color.hsv(hue.toFloat(), sat, 0.85f)
                val (light, _) = seededColorScheme(seed, dark = false)
                val pairs = listOf(
                    "primary/background" to (light.primary to light.background),
                    "onPrimary/primary" to (light.onPrimary to light.primary),
                    "secondary/background" to (light.secondary to light.background),
                    "onSecondary/secondary" to (light.onSecondary to light.secondary),
                    "tertiary/background" to (light.tertiary to light.background),
                    "onTertiary/tertiary" to (light.onTertiary to light.tertiary),
                )
                for ((name, pair) in pairs) {
                    val ratio = contrastRatio(pair.first, pair.second)
                    assertTrue(ratio >= 4.5f, "$name at hue=$hue sat=$sat was $ratio:1")
                }
                val (dark, _) = seededColorScheme(seed, dark = true)
                assertTrue(contrastRatio(dark.primary, dark.background) >= 4.5f, "dark primary hue=$hue sat=$sat")
                assertTrue(contrastRatio(dark.onPrimary, dark.primary) >= 4.5f, "dark onPrimary hue=$hue sat=$sat")
            }
        }
    }
}
