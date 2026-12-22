package mitaoemate.features.settings

import mitaoemate.ui.rememberHaptics
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.*
import com.composables.icons.lucide.Check
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.ZoomIn
import mitaoemate.core.displaySizeChoices
import mitaoemate.ui.ConnectedChoice
import com.composables.icons.lucide.Moon
import com.composables.icons.lucide.Smile
import com.composables.icons.lucide.Vibrate
import com.composables.icons.lucide.Palette as PaletteIcon
import com.composables.icons.lucide.PanelBottom
import com.composables.icons.lucide.Sparkles
import com.composables.icons.lucide.SunMoon
import com.composables.icons.lucide.Wallpaper
import com.composables.icons.lucide.WandSparkles
import mitaoemate.ui.system.DesignConfig
import mitaoemate.ui.system.DesignPreset
import mitaoemate.ui.system.LocalThemeRegistry
import mitaoemate.ui.system.PreviewKind
import mitaoemate.ui.system.SavedPreset
import mitaoemate.ui.system.ThemeEffects
import mitaoemate.ui.system.seededColorScheme
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.ui.geometry.*
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.graphics.shapes.Morph
import mitaoemate.platform.Platform
import mitaoemate.ui.AppTheme
import mitaoemate.data.AppScope
import mitaoemate.data.AppStore
import mitaoemate.data.Settings
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import mitaoemate.core.SettingChange
import mitaoemate.core.ThemeMode
import mitaoemate.observability.Log
import mitaoemate.ui.Chevron
import mitaoemate.ui.Corners
import mitaoemate.ui.GroupItem
import mitaoemate.ui.GroupSegment
import mitaoemate.ui.ItemSwitch
import mitaoemate.ui.ListGroup
import mitaoemate.ui.LocalNav
import mitaoemate.ui.Palette
import mitaoemate.ui.Route
import mitaoemate.ui.ThemeBadge
import mitaoemate.ui.ToastTone
import mitaoemate.ui.appColorScheme
import mitaoemate.ui.showToast
import mitaoemate.ui.system.BadgeRole

/**
 * A preset/saved mix is only "selected" while the whole config still equals it (saved
 * mixes aside). Matching just presetId + surface/controls/nav kept the checkmark on a
 * preset after Theme Studio tweaks to atmosphere, palette, seed, font, motion, geometry
 * or pack params — and tapping the apparently-selected card then silently reset them.
 */
internal fun DesignConfig.matchesPreset(preset: DesignPreset): Boolean =
    withoutSaved().normalized() == preset.config.withoutSaved().normalized()

internal fun DesignConfig.matchesSaved(saved: SavedPreset): Boolean =
    withoutSaved().normalized() == saved.config.copy(presetId = saved.id).withoutSaved().normalized()

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun AppearanceGroup() {
    val nav = LocalNav.current
    val env = LocalSettingsEnv.current
    val caps = Platform.actions.capabilities
    val haptics = rememberHaptics()
    val s = Settings.current
    val registry = LocalThemeRegistry.current
    // Optimistic pending values, same pattern as TabsScreen/ThemeStudioScreen:
    // Settings.set/apply land with Rust's next push, and until then a second tap
    // read the stale snapshot — double-tapping a toggle re-sent the same value
    // instead of toggling back, and every control lagged its own tap. Each pending
    // value clears only when the push that matches it lands.
    var pendingDesign by remember { mutableStateOf<DesignConfig?>(null) }
    var pendingTheme by remember { mutableStateOf<ThemeMode?>(null) }
    var pendingPureBlack by remember { mutableStateOf<Boolean?>(null) }
    var pendingHaptics by remember { mutableStateOf<Boolean?>(null) }
    var pendingDisplay by remember { mutableStateOf<Int?>(null) }
    var pendingColor by remember { mutableStateOf<String?>(null) }
    // Every pending value above must roll back if its write never lands:
    // fire-and-forget set() left it showing a value Rust never saved (store
    // load failure, or disk-full where Rust returns the old snapshot and
    // apply() still reports true), so verify against the published snapshot.
    // Rollback is generation-guarded, not value-guarded: tap A, then B, then
    // A again and the first A's failure still saw pending == A, so it dropped
    // the third tap's pending value and the control flipped to the stored
    // value until the third write landed.
    val writeGenerations = remember { mutableMapOf<String, Int>() }
    fun nextGeneration(key: String): Int {
        val generation = (writeGenerations[key] ?: 0) + 1
        writeGenerations[key] = generation
        return generation
    }
    fun isLatestWrite(key: String, generation: Int): Boolean =
        writeGenerations[key] == generation
    fun writeVerified(key: String, change: SettingChange, landed: () -> Boolean, rollback: () -> Unit) {
        val generation = nextGeneration(key)
        AppScope.launch {
            // A throwing write/verify is a failed write: uncaught, it left
            // the pending value showing a choice nothing saved, for good.
            val ok = try {
                Settings.apply(change) && landed()
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                false
            }
            if (!ok && isLatestWrite(key, generation)) rollback()
        }
    }
    suspend fun refreshWidgetsSafely() {
        try {
            env.refreshWidgets()
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            Log.warn("ui.settings", "widget refresh failed: ${e::class.simpleName}")
        }
    }
    fun setHaptics(next: Boolean) {
        pendingHaptics = next
        writeVerified(
            "haptics",
            SettingChange.Haptics(next),
            landed = { AppStore.flow.value.settings.haptics == next },
            rollback = { pendingHaptics = null },
        )
        haptics.toggle(next)
    }
    fun pickColor(choice: String) {
        pendingColor = choice
        writeVerified(
            "color",
            SettingChange.ColorChoice(choice),
            landed = { AppStore.flow.value.settings.colorChoice == choice },
            rollback = { pendingColor = null },
        )
        Log.info("ui.settings", "colors $choice")
    }
    val savedConfig = AppTheme.design.config
    LaunchedEffect(savedConfig) { if (pendingDesign == savedConfig) pendingDesign = null }
    LaunchedEffect(s.themeMode) { if (pendingTheme == s.themeMode) pendingTheme = null }
    LaunchedEffect(s.pureBlack) { if (pendingPureBlack == s.pureBlack) pendingPureBlack = null }
    LaunchedEffect(s.haptics) { if (pendingHaptics == s.haptics) pendingHaptics = null }
    LaunchedEffect(s.displaySize) { if (pendingDisplay == s.displaySize) pendingDisplay = null }
    LaunchedEffect(s.colorChoice) { if (pendingColor == s.colorChoice) pendingColor = null }
    val activeConfig = pendingDesign ?: savedConfig
    val themeMode = pendingTheme ?: s.themeMode
    val pureBlack = pendingPureBlack ?: s.pureBlack
    val hapticsOn = pendingHaptics ?: s.haptics
    val displaySize = pendingDisplay ?: s.displaySize
    val colorChoice = pendingColor ?: s.colorChoice
    // A Theme Studio palette/custom seed outranks the Colours choice below
    // (AppTheme's precedence: seed, then pack palette, then wallpaper/colour).
    // Every non-default design preset sets a palette, so without this the
    // Theme previews showed colours the app never renders and tapping a
    // swatch appeared to do nothing, with no hint why.
    val seedArgb = activeConfig.customSeedArgb
    val themePalette = registry.palette(activeConfig.paletteId)
    val colourOverride = seedArgb != null || themePalette != null
    ListGroup(null) {
        if (registry.presets.isNotEmpty()) GroupSegment(Modifier.testTag("settings.design_style.row")) {
            Label("Design style", Lucide.Sparkles)
            val styleScroll = rememberScrollState()
            val styleDensity = LocalDensity.current
            // Start scrolled to the active style: with several packs installed the
            // selected card otherwise sits off-screen with no hint it is selected.
            // Once only, so it never fights the user's own scrolling afterwards.
            LaunchedEffect(Unit) {
                val index = registry.presets.indexOfFirst { activeConfig.matchesPreset(it) }
                    .takeIf { it >= 0 }
                    ?: registry.presets.indexOfFirst { it.id == activeConfig.presetId }
                if (index > 0) styleScroll.scrollTo(with(styleDensity) { 126.dp.roundToPx() } * index)
            }
            Row(
                Modifier.fillMaxWidth().selectableGroup().horizontalScroll(styleScroll),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                registry.presets.forEach { preset ->
                    val selected = activeConfig.matchesPreset(preset)
                    StylePresetCard(
                        preset = preset,
                        selected = selected,
                        onClick = {
                            haptics.tick()
                            val next = preset.config.copy(savedPresets = activeConfig.savedPresets)
                            val encoded = if (next == DesignConfig.Default) null else next.encode()
                            // Round-tripped, as in ThemeStudio: encode() rounds
                            // floats, so this is what the push will equal.
                            val sent = DesignConfig.decode(encoded)
                            pendingDesign = sent
                            writeVerified(
                                "design",
                                SettingChange.DesignConfig(encoded),
                                landed = { DesignConfig.decode(AppStore.flow.value.settings.designConfig) == sent },
                                rollback = { pendingDesign = null },
                            )
                            ThemeEffects.triggerForConfig(next, preset.previewAccent)
                            Log.info("ui.settings", "design_style ${preset.id}")
                        },
                    )
                }
            }
        }
        // Exact match only: a tweaked preset/saved mix is a custom mix now, and
        // naming it after the preset it came from misstates what is applied.
        val activePresetLabel = registry.presets.firstOrNull { activeConfig.matchesPreset(it) }?.label
            ?: activeConfig.savedPresets.firstOrNull { activeConfig.matchesSaved(it) }?.name
            ?: "Custom"
        GroupItem(
            "Theme Studio",
            "settings.theme_studio",
            Lucide.WandSparkles,
            "$activePresetLabel · Mix surfaces, glass, pixel & atmospheres",
            onClick = { nav.push(Route.ThemeStudio) },
            trailing = { Chevron() },
        )
        GroupSegment(Modifier.testTag("settings.theme.row")) {
            Label("Theme", Lucide.SunMoon)
            val palette = Palette.entries.firstOrNull { it.name == colorChoice } ?: Palette.Default
            val wallpaper = colorChoice == Settings.WALLPAPER && caps.dynamicWallpaper && !colourOverride
            // Same precedence AppTheme renders with, so the preview is the
            // scheme each mode would actually produce right now.
            val light = when {
                seedArgb != null -> remember(seedArgb) { seededColorScheme(Color(seedArgb), false).first }
                themePalette != null -> remember(themePalette) { themePalette.resolve(false, false).first }
                else -> (if (wallpaper) rememberDynamicColorScheme(false) else null)
                    ?: remember(palette) { appColorScheme(false, palette) }
            }
            val dark = when {
                seedArgb != null -> remember(seedArgb, pureBlack) { seededColorScheme(Color(seedArgb), true, pureBlack).first }
                themePalette != null -> remember(themePalette, pureBlack) { themePalette.resolve(true, pureBlack).first }
                // Pure black blackens the wallpaper scheme's backgrounds in
                // AppTheme too; the preview must show that scheme, not the
                // un-blackened dynamic one.
                else -> (if (wallpaper) rememberDynamicColorScheme(true)?.let {
                    if (pureBlack) it.copy(
                        background = Color.Black,
                        surface = Color.Black,
                        surfaceDim = Color.Black,
                        surfaceContainerLowest = Color.Black,
                    ) else it
                } else null)
                    ?: remember(palette, pureBlack) { appColorScheme(true, palette, pureBlack) }
            }
            Row(Modifier.fillMaxWidth().selectableGroup(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                ThemeMode.entries.forEach { mode ->
                    val selected = mode == themeMode
                    val label = mode.name.lowercase().replaceFirstChar { it.uppercase() }
                    val scheme = MaterialTheme.colorScheme
                    Box(Modifier.weight(1f)) {
                        Column(
                            Modifier.fillMaxWidth().clip(Corners.inset).background(scheme.surfaceContainerHigh)
                                .border(2.dp, if (selected) scheme.primary else Color.Transparent, Corners.inset)
                                .selectable(selected, role = Role.RadioButton) {
                                    haptics.tick()
                                    pendingTheme = mode
                                    val generation = nextGeneration("theme")
                                    AppScope.launch {
                                        // A throw is a failed write (see writeVerified):
                                        // pending must roll back, not stick.
                                        val landed = try {
                                            Settings.apply(SettingChange.ThemeMode(mode)) &&
                                                AppStore.flow.value.settings.themeMode == mode
                                        } catch (e: CancellationException) {
                                            throw e
                                        } catch (_: Exception) {
                                            false
                                        }
                                        // Generation, not value (A-B-A taps), and a
                                        // superseded write does not refresh widgets
                                        // over the newer tap's refresh.
                                        if (isLatestWrite("theme", generation)) {
                                            if (!landed) pendingTheme = null
                                            refreshWidgetsSafely()
                                        }
                                    }
                                    Log.info("ui.settings", "theme ${mode.name.lowercase()}")
                                }
                                .semantics { contentDescription = if (mode == ThemeMode.SYSTEM) "Follow the system" else label }
                                .testTag("settings.theme.${mode.name.lowercase()}")
                                .padding(start = 8.dp, top = 8.dp, end = 8.dp, bottom = 9.dp),
                            horizontalAlignment = Alignment.CenterHorizontally,
                        ) {
                            ThemePreview(
                                when (mode) {
                                    ThemeMode.SYSTEM -> listOf(light, dark)
                                    ThemeMode.LIGHT -> listOf(light)
                                    ThemeMode.DARK -> listOf(dark)
                                },
                            )
                            Text(
                                label,
                                Modifier.padding(top = 7.dp).clearAndSetSemantics {},
                                style = MaterialTheme.typography.labelMedium,
                                color = if (selected) scheme.onSurface else scheme.onSurfaceVariant,
                            )
                        }
                        if (selected) Check(Modifier.align(Alignment.TopEnd).offset(5.dp, (-5).dp))
                    }
                }
            }
        }
        // The mode AppTheme actually renders (pending tap included), not a
        // luminance guess at the current scheme: a pack palette whose dark
        // scheme has a light background disabled Pure black in dark theme,
        // and right after tapping Dark the toggle stayed disabled until the
        // push landed and the scheme flipped.
        val systemDark = isSystemInDarkTheme()
        val dark = themeMode == ThemeMode.DARK || (themeMode == ThemeMode.SYSTEM && systemDark)
        val setPureBlack: (Boolean) -> Unit = { next ->
            haptics.toggle(next)
            pendingPureBlack = next
            val generation = nextGeneration("pureBlack")
            AppScope.launch {
                val landed = try {
                    Settings.apply(SettingChange.PureBlack(next)) &&
                        AppStore.flow.value.settings.pureBlack == next
                } catch (e: CancellationException) {
                    throw e
                } catch (_: Exception) {
                    false
                }
                if (isLatestWrite("pureBlack", generation)) {
                    if (!landed) pendingPureBlack = null
                    refreshWidgetsSafely()
                }
            }
        }
        GroupItem(
            "Pure black",
            "settings.pure_black",
            Lucide.Moon,
            if (dark) "Black backgrounds, for OLED screens" else "Only in dark theme",
            enabled = dark,
            onClick = { setPureBlack(!(pendingPureBlack ?: s.pureBlack)) },
            // Toggle from pending, not the switch's value: that value derives
            // from the checked prop, so a second tap before recompose re-sent
            // the same state instead of toggling back (row tap already did).
            trailing = { ItemSwitch(pureBlack, { setPureBlack(!(pendingPureBlack ?: s.pureBlack)) }, enabled = dark, label = "Pure black") },
            on = pureBlack,
        )
        GroupItem(
            "Haptics",
            "settings.haptics",
            Lucide.Vibrate,
            // Toggle from the pending delegate, not the composition snapshot:
            // a second tap before recompose must toggle back, not re-send.
            onClick = { val next = !(pendingHaptics ?: s.haptics); setHaptics(next) },
            trailing = { ItemSwitch(hapticsOn, { setHaptics(!(pendingHaptics ?: s.haptics)) }, label = "Haptics") },
            on = hapticsOn,
        )
        val displayChoices = remember { displaySizeChoices() }
        if (displayChoices.isNotEmpty()) GroupSegment(Modifier.testTag("settings.display_size.row")) {
            Label("Display size", Lucide.ZoomIn)
            val choices = displayChoices
            // Unknown stored percent renders at Rust's default (100), not at
            // choices.first() (System) — mark what is actually applied. No
            // choices at all draws no control instead of crashing on first().
            val selectedChoice = choices.firstOrNull { it.percent == displaySize }
                ?: choices.firstOrNull { it.percent == 100 }
                ?: choices.firstOrNull()
            if (selectedChoice != null) ConnectedChoice(
                choices,
                selectedChoice,
                onSelect = { choice ->
                    pendingDisplay = choice.percent
                    writeVerified(
                        "display",
                        SettingChange.DisplaySize(choice.percent),
                        landed = { AppStore.flow.value.settings.displaySize == choice.percent },
                        rollback = { pendingDisplay = null },
                    )
                    Log.info("ui.settings", "display size ${choice.percent}")
                },
                tag = "settings.display_size",
                key = { "${it.percent}" },
                label = { it.label },
            )
        }
        GroupSegment {
            Label("Colours", Lucide.PaletteIcon)
            if (colourOverride) {
                Text(
                    "Your Theme Studio ${if (seedArgb != null) "accent seed" else "palette"} is in use; this choice applies when it follows the app.",
                    Modifier.padding(bottom = 8.dp),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            val choice = colorChoice
            // Wallpaper chosen on a device that had it, opened on one that doesn't
            // (older Android, iOS): the app renders the default palette, so mark
            // that selected instead of leaving every swatch unselected.
            val wallpaper = choice == Settings.WALLPAPER && caps.dynamicWallpaper
            val selected = if (wallpaper) null else Palette.entries.firstOrNull { it.name == choice } ?: Palette.Default
            Row(
                Modifier.fillMaxWidth().selectableGroup().horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                if (caps.dynamicWallpaper) {
                    Swatch("Wallpaper", "settings.colors.wallpaper", wallpaper, { pickColor(Settings.WALLPAPER) }) {
                        Box(Modifier.size(48.dp).background(MaterialTheme.colorScheme.primaryContainer, CircleShape), Alignment.Center) {
                            Icon(Lucide.Wallpaper, null, Modifier.size(20.dp), tint = MaterialTheme.colorScheme.onPrimaryContainer)
                        }
                    }
                }
                Palette.entries.forEach { p ->
                    Swatch(p.label, "settings.colors.${p.name.lowercase()}", p == selected, { pickColor(p.name) }, ring = null) {
                        val scheme = remember(p, dark) { appColorScheme(dark, p) }
                        val cookie by animateFloatAsState(if (p == selected) 1f else 0f, MaterialTheme.motionScheme.defaultSpatialSpec())
                        PaletteDot(scheme.primary, scheme.surfaceContainerHigh, p.accent, remember(cookie) { MorphShape(cookieMorph, cookie) })
                    }
                }
            }
        }
        val iconChoices = if (caps.appIconChange) appIconChoices() else emptyList()
        if (iconChoices.isNotEmpty()) {
            GroupSegment {
                Label("App icon", Lucide.Smile)
                val loadedIcon = rememberCurrentAppIcon()
                var icon by remember { mutableStateOf<AppIcon?>(null) }
                var iconTouched by remember { mutableStateOf(false) }
                var iconJob by remember { mutableStateOf<Job?>(null) }
                // The last icon the platform confirmed (loaded, or an apply that
                // verified). A failed apply rolls back to this, not to the
                // previous tap: tap A then B, both fail, and rolling B back to
                // the optimistic A showed an icon the launcher never took.
                var confirmedIcon by remember { mutableStateOf<AppIcon?>(null) }
                var iconApplySucceeded by remember { mutableStateOf(false) }
                // Tap generation: A-B-A taps made the first A's completion see
                // icon == A again, so it toasted/rolled back for a tap that a
                // newer A tap had already superseded.
                var iconGeneration by remember { mutableStateOf(0) }
                // The current icon loads async; a tap before it lands must not be
                // overwritten when the (now stale) loaded value arrives. The
                // loaded value is still the confirmed one until an apply
                // succeeds — after that it is stale and must not replace it.
                LaunchedEffect(loadedIcon) {
                    if (!iconTouched) icon = loadedIcon
                    if (!iconApplySucceeded) confirmedIcon = loadedIcon
                }
                val applyIcon = rememberAppIconApplier(env.splashStyle)
                Row(
                    Modifier.fillMaxWidth().selectableGroup().horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    iconChoices.forEach { i ->
                        Swatch(i.name, "settings.icon.${i.name.lowercase()}", i == icon, ring = RoundedCornerShape(21.dp), onClick = {
                            if (i != icon) {
                                iconTouched = true
                                icon = i
                                haptics.tick()
                                // Serialized on AppScope: rapid taps apply in tap order
                                // (a slower earlier apply must not win last), leaving
                                // Settings does not cancel the change, and the toast
                                // waits for the platform result instead of claiming
                                // success before PackageManager has answered.
                                val priorJob = iconJob
                                val generation = ++iconGeneration
                                iconJob = AppScope.launch {
                                    priorJob?.join()
                                    // A throwing applier is a failed apply: uncaught,
                                    // the optimistic icon stuck with no toast/rollback.
                                    val applied = try {
                                        applyIcon(i)
                                    } catch (e: CancellationException) {
                                        throw e
                                    } catch (_: Exception) {
                                        false
                                    }
                                    // Record a verified apply even if a newer tap
                                    // already moved the selection: it is the
                                    // confirmed icon that tap rolls back to.
                                    if (applied) {
                                        confirmedIcon = i
                                        iconApplySucceeded = true
                                    }
                                    if (generation != iconGeneration || icon != i) return@launch
                                    if (applied) {
                                        Log.info("ui.settings", "icon ${i.name.lowercase()}")
                                        showToast("App icon changed", "Your home screen may take a moment to show it.")
                                    } else {
                                        // Back to the confirmed icon; if none is
                                        // known yet, un-touch so the loaded
                                        // value's arrival fills it in.
                                        icon = confirmedIcon
                                        if (icon == null) iconTouched = false
                                        showToast("App icon not changed", "Your launcher kept the previous icon.", tone = ToastTone.Warning)
                                    }
                                }
                            }
                        }) {
                            // The adaptive icon's layers: the foreground's middle two thirds fill the squircle.
                            val squircle = RoundedCornerShape(17.dp)
                            Box(Modifier.size(48.dp).clip(squircle).background(i.background).border(1.dp, MaterialTheme.colorScheme.outlineVariant, squircle), Alignment.Center) {
                                AppIconForeground(i.lightBadge, env.launcherForeground, env.launcherForegroundLight)
                            }
                        }
                    }
                }
            }
        }
        // No resolvable tab: no blank supporting line and no empty preview
        // pill under the row (the bar itself falls back to its defaults).
        val tabLabels = env.navTabs().mapNotNull { env.featureById(it)?.label }
        GroupItem(
            "Tabs in the bar",
            "settings.tabs",
            Lucide.PanelBottom,
            tabLabels.joinToString(", ").takeIf { it.isNotEmpty() },
            onClick = { nav.push(Route.Tabs) },
            trailing = { Chevron() },
            below = if (tabLabels.isEmpty()) null else ({ BarPreview(Modifier.padding(top = 7.dp)) }),
        )
    }
}

@Composable
private fun Label(text: String, icon: ImageVector) = Row(
    Modifier.padding(bottom = 12.dp),
    horizontalArrangement = Arrangement.spacedBy(12.dp),
    verticalAlignment = Alignment.CenterVertically,
) {
    ThemeBadge(BadgeRole.Icon, MaterialTheme.colorScheme.secondaryContainer, Modifier.size(40.dp)) {
        Icon(icon, null, Modifier.size(20.dp), tint = MaterialTheme.colorScheme.onSecondaryContainer)
    }
    Text(text, style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurface)
}

@Composable
private fun PaletteDot(primary: Color, surface: Color, accent: Color, shape: Shape) = Box(Modifier.size(48.dp).clip(shape).background(surface)) {
    Box(Modifier.fillMaxWidth().size(24.dp).background(primary))
    Box(Modifier.align(Alignment.BottomCenter).padding(bottom = 7.dp).size(10.dp).background(accent, CircleShape))
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
private val cookieMorph by lazy { Morph(MaterialShapes.Circle, MaterialShapes.Cookie12Sided) }

private class MorphShape(private val morph: Morph, private val progress: Float) : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline {
        // The spatial spring overshoots 0..1; Morph's progress is only
        // defined inside it, so clamp instead of extrapolating the shape.
        val path = morph.toComposePath(progress.coerceIn(0f, 1f))
        path.transform(Matrix().apply { scale(size.width, size.height) })
        return Outline.Generic(path)
    }
}

private fun Morph.toComposePath(progress: Float, path: Path = Path()): Path {
    path.rewind()
    var first = true
    forEachCubic(progress) { cubic ->
        if (first) {
            path.moveTo(cubic.anchor0X, cubic.anchor0Y)
            first = false
        }
        path.cubicTo(
            cubic.control0X,
            cubic.control0Y,
            cubic.control1X,
            cubic.control1Y,
            cubic.anchor1X,
            cubic.anchor1Y,
        )
    }
    if (!first) path.close()
    return path
}

@Composable
private fun ThemePreview(schemes: List<ColorScheme>) = Canvas(Modifier.fillMaxWidth().height(54.dp).clip(RoundedCornerShape(11.dp))) {
    val pad = 8.dp.toPx()
    val bar = 8.dp.toPx()
    val draw = { scheme: ColorScheme ->
        drawRect(scheme.background)
        repeat(3) { r ->
            val width = (size.width - pad * 2) * if (r == 0) 0.55f else 1f
            drawRoundRect(if (r == 0) scheme.primary else scheme.surfaceContainerHigh, Offset(pad, pad + r * (bar + 4.dp.toPx())), Size(width, bar), CornerRadius(bar / 2))
        }
    }
    schemes.forEachIndexed { i, scheme ->
        if (i == 0) draw(scheme)
        else clipPath(Path().apply { moveTo(size.width * 0.62f, 0f); lineTo(size.width, 0f); lineTo(size.width, size.height); lineTo(size.width * 0.38f, size.height); close() }) { draw(scheme) }
    }
}

@Composable
private fun Check(modifier: Modifier = Modifier) = Box(
    modifier.size(20.dp).background(MaterialTheme.colorScheme.primary, CircleShape).border(2.dp, AppTheme.colors.card, CircleShape),
    Alignment.Center,
) { Icon(Lucide.Check, null, Modifier.size(12.dp), tint = MaterialTheme.colorScheme.onPrimary) }

@Composable
private fun Swatch(label: String, tag: String, selected: Boolean, onClick: () -> Unit, ring: Shape? = CircleShape, preview: @Composable () -> Unit) {
    val scheme = MaterialTheme.colorScheme
    Column(
        Modifier.clip(MaterialTheme.shapes.medium).selectable(selected, role = Role.RadioButton, onClick = onClick).padding(4.dp).testTag(tag),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(Modifier.border(2.dp, if (selected && ring != null) scheme.primary else Color.Transparent, ring ?: CircleShape).padding(4.dp), Alignment.Center) {
            preview()
            if (selected) Check(Modifier.align(Alignment.TopEnd))
        }
        Text(label, Modifier.padding(top = 4.dp), style = MaterialTheme.typography.labelMedium, color = if (selected) scheme.onSurface else scheme.onSurfaceVariant)
    }
}

@Composable
internal fun StylePresetCard(
    preset: DesignPreset,
    selected: Boolean,
    onClick: () -> Unit,
) {
    val scheme = MaterialTheme.colorScheme
    val cardShape = AppTheme.shapes.inset
    Box {
        Column(
            Modifier
                .width(116.dp)
                .clip(cardShape)
                .background(scheme.surfaceContainerHigh)
                .border(2.dp, if (selected) scheme.primary else scheme.outlineVariant, cardShape)
                .selectable(selected, role = Role.RadioButton, onClick = onClick)
                .testTag("settings.style.${preset.id}")
                .padding(8.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Canvas(Modifier.fillMaxWidth().height(54.dp).clip(AppTheme.shapes.small)) {
                drawRect(preset.previewSurface)
                val pad = 7.dp.toPx()
                when (preset.previewKind) {
                    PreviewKind.Glass -> {
                        drawCircle(preset.previewPrimary.copy(alpha = 0.45f), size.minDimension * 0.6f, Offset(size.width * 0.25f, size.height * 0.75f))
                        drawCircle(preset.previewAccent.copy(alpha = 0.42f), size.minDimension * 0.5f, Offset(size.width * 0.82f, size.height * 0.25f))
                        val pillH = 20.dp.toPx()
                        val top = size.height - pillH - pad
                        drawRoundRect(Color.White.copy(alpha = 0.45f), Offset(pad, top), Size(size.width - pad * 2, pillH), CornerRadius(pillH / 2))
                        drawRoundRect(Color.White.copy(alpha = 0.85f), Offset(pad, top), Size(size.width - pad * 2, pillH), CornerRadius(pillH / 2), style = androidx.compose.ui.graphics.drawscope.Stroke(1.2.dp.toPx()))
                    }
                    PreviewKind.Pixel -> {
                        val s = 3.dp.toPx()
                        drawRect(Color(0xFF1B1B26), Offset(pad + s, pad + s), Size(size.width - pad * 2 - s, 18.dp.toPx()))
                        drawRect(preset.previewPrimary, Offset(pad, pad), Size(size.width - pad * 2 - s, 18.dp.toPx()))
                        drawRect(Color(0xFF1B1B26), Offset(pad + s, size.height - 15.dp.toPx() + s), Size((size.width - pad * 2) * 0.65f, 10.dp.toPx()))
                        drawRect(preset.previewAccent, Offset(pad, size.height - 15.dp.toPx()), Size((size.width - pad * 2) * 0.65f, 10.dp.toPx()))
                    }
                    PreviewKind.Festive -> {
                        drawRoundRect(preset.previewPrimary, Offset(pad, pad), Size(size.width - pad * 2, 16.dp.toPx()), CornerRadius(6.dp.toPx()))
                        drawRoundRect(preset.previewAccent, Offset(pad, size.height - 18.dp.toPx()), Size((size.width - pad * 2) * 0.7f, 11.dp.toPx()), CornerRadius(5.dp.toPx()))
                        // Snowflakes
                        listOf(0.2f to 0.22f, 0.55f to 0.35f, 0.82f to 0.18f, 0.72f to 0.72f, 0.35f to 0.68f).forEach { (fx, fy) ->
                            drawCircle(Color.White.copy(alpha = 0.9f), 2.dp.toPx(), Offset(size.width * fx, size.height * fy))
                        }
                    }
                    else -> {
                        val bar = 9.dp.toPx()
                        drawRoundRect(preset.previewPrimary, Offset(pad, pad), Size((size.width - pad * 2) * 0.6f, bar), CornerRadius(bar / 2))
                        drawRoundRect(preset.previewAccent.copy(alpha = 0.28f), Offset(pad, pad + bar + 5.dp.toPx()), Size(size.width - pad * 2, bar), CornerRadius(bar / 2))
                        drawRoundRect(preset.previewPrimary.copy(alpha = 0.18f), Offset(pad, pad + (bar + 5.dp.toPx()) * 2), Size((size.width - pad * 2) * 0.8f, bar), CornerRadius(bar / 2))
                    }
                }
            }
            Text(
                preset.label,
                Modifier.padding(top = 6.dp),
                style = MaterialTheme.typography.labelMedium,
                color = if (selected) scheme.onSurface else scheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            preset.badge?.let { badge ->
                Text(
                    badge,
                    style = MaterialTheme.typography.labelSmall,
                    color = scheme.primary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        if (selected) Check(Modifier.align(Alignment.TopEnd).offset(4.dp, (-4).dp))
    }
}
