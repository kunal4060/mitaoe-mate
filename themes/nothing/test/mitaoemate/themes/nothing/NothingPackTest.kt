package mitaoemate.themes.nothing

import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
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
        assertSame(NothingIcons.forId("vtop"), NothingIcons.forId("erp"))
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
}
