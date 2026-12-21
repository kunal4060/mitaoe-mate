package mitaoemate

import mitaoemate.themes.cyberpunk.CyberpunkPack
import mitaoemate.themes.holiday.HolidayPack
import mitaoemate.themes.liquidglass.LiquidGlassPack
import mitaoemate.themes.notebook.NotebookPack
import mitaoemate.themes.nothing.NothingPack
import mitaoemate.themes.retropixel.RetroPixelPack
import mitaoemate.ui.system.BuiltInExtrasPack
import mitaoemate.ui.system.ExpressivePack
import mitaoemate.ui.system.ThemePack
import mitaoemate.ui.system.ThemeRegistry

/**
 * Every installed design pack, in the order Appearance and Theme Studio list them.
 * Mirrors [features] in `Features.kt`: adding a new `themes/<name>/` module only requires
 * registering its [ThemePack] here.
 */
val themePacks: List<ThemePack> = listOf(
    ExpressivePack,
    LiquidGlassPack,
    RetroPixelPack,
    HolidayPack,
    NotebookPack,
    NothingPack,
    CyberpunkPack,
    BuiltInExtrasPack,
)

val appThemeRegistry: ThemeRegistry = ThemeRegistry(themePacks)
