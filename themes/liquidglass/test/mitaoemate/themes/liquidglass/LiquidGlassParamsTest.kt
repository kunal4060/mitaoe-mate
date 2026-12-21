package mitaoemate.themes.liquidglass

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertTrue

class LiquidGlassParamsTest {
    @Test
    fun themeParamsHaveUniqueKeysAndDefaultsInsideTheirRange() {
        val keys = LiquidGlassThemeParams.map { it.key }
        assertEquals(keys.size, keys.toSet().size, "duplicate param keys: $keys")
        LiquidGlassThemeParams.forEach { param ->
            assertTrue(param.min < param.max, param.key)
            assertTrue(param.default in param.min..param.max, param.key)
            assertTrue(param.label.isNotBlank(), param.key)
        }
    }

    @Test
    fun presetParamsMatchTheDeclaredDefaults() {
        val preset = assertNotNull(LiquidGlassPack.preset)
        assertEquals(LiquidGlassPack.id, preset.id)
        // The preset is what a fresh install resolves: a param missing here
        // (or carrying a different value) makes first-run tuning disagree
        // with the sliders Theme Studio shows.
        assertEquals(
            LiquidGlassThemeParams.associate { it.key to it.default },
            preset.config.params,
        )
        assertEquals(preset.config.surfaceId, LiquidGlassPack.surfaces.single().id)
        assertEquals(preset.config.controlsId, LiquidGlassPack.controls.single().id)
        assertEquals(preset.config.navBarId, LiquidGlassPack.navBars.single().id)
        assertEquals(preset.config.paletteId, LiquidGlassPack.palettes.single().id)
    }
}
