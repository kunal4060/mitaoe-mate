package mitaoemate.themes.liquidglass

import androidx.compose.ui.graphics.luminance
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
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
        // Self-contained: the preset's atmosphere is the pack's own, not a borrowed one.
        assertEquals(preset.config.atmosphereId, LiquidGlassPack.atmospheres.single().id)
        assertNotNull(LiquidGlassPack.controls.single().iconOverride("dashboard"))
    }

    @Test
    fun newFeatureIdsHaveThemedIconsAndDeadCoursepageIsGone() {
        listOf("assignments", "course-registered", "exam-registration", "placement", "write", "mentor", "grievance", "feedback", "student-detail", "dashboard", "admit-card").forEach { id ->
            assertNotNull(liquidGlassIcon(id), id)
        }
        assertNull(liquidGlassIcon("coursepage"))
    }

    @Test
    fun fixedRolesAreIdenticalAcrossModesAndReadable() {
        val resolve = LiquidGlassPack.palettes.single().resolve
        val light = resolve(false, false).first
        val dark = resolve(true, false).first
        val pureBlack = resolve(true, true).first
        // Fixed roles do not change with dark/pure-black (M3 definition); before
        // they were omitted and fell back to Material's baseline purple.
        assertEquals(
            listOf(light.primaryFixed, light.primaryFixedDim, light.onPrimaryFixed, light.onPrimaryFixedVariant, light.secondaryFixed, light.secondaryFixedDim, light.onSecondaryFixed, light.onSecondaryFixedVariant, light.tertiaryFixed, light.tertiaryFixedDim, light.onTertiaryFixed, light.onTertiaryFixedVariant),
            listOf(dark.primaryFixed, dark.primaryFixedDim, dark.onPrimaryFixed, dark.onPrimaryFixedVariant, dark.secondaryFixed, dark.secondaryFixedDim, dark.onSecondaryFixed, dark.onSecondaryFixedVariant, dark.tertiaryFixed, dark.tertiaryFixedDim, dark.onTertiaryFixed, dark.onTertiaryFixedVariant),
        )
        assertEquals(
            listOf(light.primaryFixed, light.primaryFixedDim, light.onPrimaryFixed, light.onPrimaryFixedVariant, light.secondaryFixed, light.secondaryFixedDim, light.onSecondaryFixed, light.onSecondaryFixedVariant, light.tertiaryFixed, light.tertiaryFixedDim, light.onTertiaryFixed, light.onTertiaryFixedVariant),
            listOf(pureBlack.primaryFixed, pureBlack.primaryFixedDim, pureBlack.onPrimaryFixed, pureBlack.onPrimaryFixedVariant, pureBlack.secondaryFixed, pureBlack.secondaryFixedDim, pureBlack.onSecondaryFixed, pureBlack.onSecondaryFixedVariant, pureBlack.tertiaryFixed, pureBlack.tertiaryFixedDim, pureBlack.onTertiaryFixed, pureBlack.onTertiaryFixedVariant),
        )
        listOf(
            light.onPrimaryFixed to light.primaryFixed,
            light.onPrimaryFixed to light.primaryFixedDim,
            light.onPrimaryFixedVariant to light.primaryFixed,
            light.onPrimaryFixedVariant to light.primaryFixedDim,
            light.onSecondaryFixed to light.secondaryFixed,
            light.onSecondaryFixed to light.secondaryFixedDim,
            light.onSecondaryFixedVariant to light.secondaryFixed,
            light.onSecondaryFixedVariant to light.secondaryFixedDim,
            light.onTertiaryFixed to light.tertiaryFixed,
            light.onTertiaryFixed to light.tertiaryFixedDim,
            light.onTertiaryFixedVariant to light.tertiaryFixed,
            light.onTertiaryFixedVariant to light.tertiaryFixedDim,
        ).forEach { (fg, bg) ->
            assertTrue(contrastRatio(fg, bg) >= 4.5f, "$fg on $bg")
        }
    }

}

private fun contrastRatio(a: androidx.compose.ui.graphics.Color, b: androidx.compose.ui.graphics.Color): Float {
    val la = a.luminance()
    val lb = b.luminance()
    return (maxOf(la, lb) + 0.05f) / (minOf(la, lb) + 0.05f)
}
