package mitaoemate.features.settings

import androidx.compose.ui.graphics.Color
import mitaoemate.ui.system.DesignConfig
import mitaoemate.ui.system.DesignPreset
import mitaoemate.ui.system.SavedPreset
import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class PresetMatchTest {
    private fun preset(config: DesignConfig) = DesignPreset(
        id = config.presetId,
        label = "Preset",
        tagline = "Tagline",
        config = config,
        previewPrimary = Color.Black,
        previewSurface = Color.White,
        previewAccent = Color.Gray,
    )

    @Test
    fun presetStaysSelectedOnlyWhileWholeConfigEqualsIt() {
        val base = DesignConfig(presetId = "holiday", cornerScale = 1.2f)
        assertTrue(base.matchesPreset(preset(base)))
        // A Theme Studio tweak after selecting must drop the checkmark, or
        // tapping the apparently-selected card would silently reset the tweak.
        assertFalse(base.copy(cornerScale = 1.3f).matchesPreset(preset(base)))
        assertFalse(base.copy(atmosphereIntensity = 0.1f).matchesPreset(preset(base)))
        assertFalse(base.copy(fontId = "mono").matchesPreset(preset(base)))
    }

    @Test
    fun savedPresetsListDoesNotAffectPresetMatch() {
        val base = DesignConfig(presetId = "holiday")
        val withSaved = base.copy(
            savedPresets = listOf(SavedPreset(id = "my_mix", name = "My mix", config = base)),
        )
        assertTrue(withSaved.matchesPreset(preset(base)))
    }

    @Test
    fun savedMatchRewritesPresetIdToTheSavedId() {
        val saved = SavedPreset(
            id = "my_mix",
            name = "My mix",
            config = DesignConfig(presetId = "holiday", cornerScale = 1.2f),
        )
        assertTrue(DesignConfig(presetId = "my_mix", cornerScale = 1.2f).matchesSaved(saved))
        assertFalse(DesignConfig(presetId = "holiday", cornerScale = 1.2f).matchesSaved(saved))
        assertFalse(DesignConfig(presetId = "my_mix", cornerScale = 1.3f).matchesSaved(saved))
    }
}
