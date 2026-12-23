package mitaoemate.themes.nothing

import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertSame
import kotlin.test.assertTrue

class NothingPackTest {
    @Test
    fun themeParamsHaveUniqueKeysAndDefaultsInsideTheirRange() {
        val keys = NothingParams.map { it.key }
        assertEquals(keys.size, keys.toSet().size, "duplicate param keys: $keys")
        assertEquals(listOf(PARAM_DOTS, PARAM_RED, PARAM_GLYPH), keys)
        NothingParams.forEach { param ->
            assertTrue(param.min < param.max, param.key)
            assertTrue(param.default in param.min..param.max, param.key)
            assertTrue(param.label.isNotBlank(), param.key)
        }
    }

    @Test
    fun presetParamsMatchTheDeclaredDefaults() {
        val preset = assertNotNull(NothingPack.preset)
        assertEquals(NothingPack.id, preset.id)
        // The preset is what a fresh install resolves: a param missing here
        // (or carrying a different value) makes first-run tuning disagree
        // with the sliders Theme Studio shows.
        assertEquals(
            NothingParams.associate { it.key to it.default },
            preset.config.params,
        )
        assertEquals(1, NothingPack.surfaces.size)
        assertEquals(1, NothingPack.controls.size)
        assertEquals(1, NothingPack.navBars.size)
        assertEquals(1, NothingPack.atmospheres.size)
        assertEquals(1, NothingPack.palettes.size)
    }

    @Test
    fun navAndHubAliasesResolveToTheSameGlyph() {
        assertSame(NothingIcons.forId("timetable"), NothingIcons.forId("p_tt"))
        assertSame(NothingIcons.forId("attendance"), NothingIcons.forId("p_att"))
        assertSame(NothingIcons.forId("more"), NothingIcons.forId("p_more"))
        assertSame(NothingIcons.forId("erp"), NothingIcons.forId("erp"))
        listOf("settings", "exams", "marks", "grades", "calendar", "fees").forEach { id ->
            assertNotNull(NothingIcons.forId(id), id)
        }
        assertNull(NothingIcons.forId("no-such-feature"))
        assertNull(NothingIcons.forId(""))
    }

    @Test
    fun matrixPointsRejectsUnboundedSizeAndBadPitch() {
        // fillMaxSize under infinite constraints must not loop forever
        // building the atmosphere grid; a zero pitch never advances.
        assertTrue(matrixPoints(Size(Float.POSITIVE_INFINITY, 100f), 14f).isEmpty())
        assertTrue(matrixPoints(Size(100f, Float.POSITIVE_INFINITY), 14f).isEmpty())
        assertTrue(matrixPoints(Size(100f, 100f), 0f).isEmpty())
        assertTrue(matrixPoints(Size(100f, 100f), Float.NaN).isEmpty())
        assertEquals(49, matrixPoints(Size(100f, 100f), 14f).size)
        // Huge-but-finite size must not build a billion-point list either.
        assertTrue(matrixPoints(Size(1e9f, 1e9f), 14f).isEmpty())
        assertTrue(matrixPoints(Size(100f, 100f), -14f).isEmpty())
    }

    @Test
    fun darkDetectionFollowsSurfaceLuminance() {
        assertFalse(lightColorScheme(surface = Color.White).isNothingDark())
        assertTrue(darkColorScheme(surface = Color.Black).isNothingDark())
        assertTrue(lightColorScheme(surface = NothingRed).isNothingDark())
    }

    @Test
    fun newFeatureIdsHaveThemedIconsAndDeadCoursepageIsGone() {
        listOf("assignments", "course-registered", "exam-registration", "placement", "write", "mentor", "grievance", "feedback", "student-detail", "dashboard", "admit-card").forEach { id ->
            assertNotNull(NothingIcons.forId(id), id)
        }
        assertNull(NothingIcons.forId("coursepage"))
    }

    @Test
    fun fixedRolesAreIdenticalAcrossModesAndReadable() {
        val resolve = NothingPack.palettes.single().resolve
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
