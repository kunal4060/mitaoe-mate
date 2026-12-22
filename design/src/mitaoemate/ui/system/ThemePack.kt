package mitaoemate.ui.system

import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.RowScope
import androidx.compose.material3.ColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import mitaoemate.ui.AppPalette
import mitaoemate.ui.ButtonSize
import mitaoemate.ui.Feature

/** Semantic visual role of a container so each [SurfaceRenderer] applies the right material treatment. */
enum class SurfaceRole {
    Card,
    Panel,
    Tile,
    TilePrimary,
    Chip,
    Dialog,
    Sheet,
    Toast,
    TopBar,
    Input,
}

/** Semantic role for decorative badges, icon frames, hero emblems, and avatars. */
enum class BadgeRole {
    Hero,
    Status,
    Icon,
    Avatar,
    Watermark,
}

enum class ButtonKind { Primary, Tonal, Outline, Ghost, Danger }

enum class ActionPhase { Idle, Busy, Done }

enum class IconActionKind { Plain, Tonal, Outline, Filled }

enum class PreviewKind { Rounded, Glass, Pixel, Festive, Flat }

/** Declarative slider/knob exported by a [ThemePack] and rendered dynamically in Theme Studio. */
@Immutable
data class ThemeParam(
    val key: String,
    val label: String,
    val default: Float,
    val min: Float = 0f,
    val max: Float = 1f,
    val unit: String = "",
)

/**
 * A pack-declared param safe to render as a slider and persist, or null when its key
 * could never survive [DesignConfig.normalized] (blank/over-long/non-token chars).
 * Non-finite or inverted ranges fall back to the 0..1 token range — a NaN/inverted
 * `valueRange` crashes the Material slider — and the default clamps into range.
 */
private fun String.dropLoneHighSurrogate(): String =
    if (lastOrNull()?.isHighSurrogate() == true) dropLast(1) else this

internal fun ThemeParam.sanitizedOrNull(): ThemeParam? {
    val cleanKey = key.trim()
    if (cleanKey.isEmpty() || cleanKey.length > DesignConfig.MAX_ID_CHARS) return null
    if (!cleanKey.all { it in 'a'..'z' || it in 'A'..'Z' || it in '0'..'9' || it == '_' || it == '-' || it == '.' }) return null
    // Bounds also clamp to the persistence cap: withParam stores at most
    // ±MAX_PARAM_ABS, so a wider declared range (0..1e30) would let the slider
    // travel where the saved value can never follow, snapping back on release.
    // An inverted range (min 5, max 3) falls back to 0..1 as documented above:
    // maxOf(hi, lo) instead collapsed it to a degenerate 5..5 slider that
    // could never move and read 0% in Theme Studio. An equal range (5..5)
    // is the same degenerate slider, and clamping can manufacture one from a
    // range wholly past the cap (2000..3000 -> 1000..1000), so both fall back.
    val rawLo = if (min.isFinite()) min else 0f
    val rawHi = if (max.isFinite()) max else 1f
    var lo = (if (rawHi <= rawLo) 0f else rawLo)
        .coerceIn(-DesignConfig.MAX_PARAM_ABS, DesignConfig.MAX_PARAM_ABS)
    var hi = (if (rawHi <= rawLo) 1f else rawHi)
        .coerceIn(-DesignConfig.MAX_PARAM_ABS, DesignConfig.MAX_PARAM_ABS)
    if (hi <= lo) {
        lo = 0f
        hi = 1f
    }
    // NaN default falls to lo; ±∞ clamps to the bound, as DesignConfig.param
    // resolves the same declared default for the renderer (else the slider
    // showed lo for a +∞ default the renderer read as hi).
    val cleanDefault = if (default.isNaN()) lo else default.coerceIn(lo, hi)
    return copy(
        key = cleanKey,
        // Label/unit render in a fixed slider row; bound them like every other
        // persisted string instead of letting a pack blow the row out.
        label = label.trim().take(64).dropLoneHighSurrogate().ifBlank { cleanKey },
        default = cleanDefault,
        min = lo,
        max = hi,
        unit = unit.trim().take(16).dropLoneHighSurrogate(),
    )
}

@Immutable
interface SurfaceRenderer {
    val id: String
    val label: String
    val needsBackdrop: Boolean get() = false
    val params: List<ThemeParam> get() = emptyList()

    @Composable
    fun Container(
        role: SurfaceRole,
        modifier: Modifier,
        shape: Shape,
        fill: Color,
        borderColor: Color?,
        onClick: (() -> Unit)?,
        padding: PaddingValues,
        content: @Composable BoxScope.() -> Unit,
    )

    /** Returns the theme-fitted shape for [role], letting packs override generic rounded corners. */
    @Composable
    fun containerShape(role: SurfaceRole, fallback: Shape): Shape = fallback

    /** Returns the theme-fitted silhouette for badges, icon frames, avatars, and watermarks. */
    @Composable
    fun badgeShape(role: BadgeRole, variant: Int = 0): Shape = LocalDesign.current.shapes.pill

    /** Renders a themed emblem/badge (Attendance %, Holiday hero, icon badge, avatar) with surface chrome. */
    @Composable
    fun Badge(
        role: BadgeRole,
        fill: Color,
        modifier: Modifier,
        variant: Int = 0,
        borderColor: Color? = null,
        content: @Composable BoxScope.() -> Unit,
    ) {
        DefaultBadge(badgeShape(role, variant), fill, modifier, borderColor, content)
    }

    /** Optional decorative chrome drawn along the top bar (e.g. pixel divider, frosted rim, festive garland). */
    @Composable
    fun TopBarDecoration(modifier: Modifier) {
        // Default: clean M3 top bar with no extra decoration.
    }
}

@Immutable
interface ControlRenderer {
    val id: String
    val label: String
    val needsBackdrop: Boolean get() = false
    val params: List<ThemeParam> get() = emptyList()

    @Composable
    fun Button(
        onPress: (() -> Unit)?,
        modifier: Modifier,
        kind: ButtonKind,
        size: ButtonSize,
        prefix: ImageVector?,
        content: @Composable RowScope.() -> Unit,
    )

    @Composable
    fun ActionButton(
        phase: ActionPhase,
        onPress: (() -> Unit)?,
        modifier: Modifier,
        size: ButtonSize,
        idleLabel: String,
        busyLabel: String,
        doneLabel: String,
        icon: ImageVector?,
    )

    @Composable
    fun IconAction(
        onPress: (() -> Unit)?,
        label: String,
        modifier: Modifier,
        kind: IconActionKind,
        content: @Composable () -> Unit,
    )

    @Composable
    fun ChoiceChip(
        selected: Boolean,
        onClick: () -> Unit,
        label: String,
        modifier: Modifier,
        icon: ImageVector?,
        enabled: Boolean,
    )

    @Composable
    fun Switch(
        checked: Boolean,
        onCheckedChange: ((Boolean) -> Unit)?,
        modifier: Modifier,
        enabled: Boolean,
    )

    @Composable
    fun Slider(
        value: Float,
        onValueChange: (Float) -> Unit,
        modifier: Modifier,
        valueRange: ClosedFloatingPointRange<Float>,
        enabled: Boolean,
        onValueChangeFinished: (() -> Unit)?,
    )

    @Composable
    fun SlideToConfirm(
        label: String,
        confirmedLabel: String,
        confirmed: Boolean,
        onConfirm: () -> Unit,
        modifier: Modifier,
        enabled: Boolean,
    )

    /** Renders a themed linear progress bar (standard progress bars & attendance bars with threshold). */
    @Composable
    fun ProgressTrack(
        progress: Float,
        color: Color,
        modifier: Modifier,
        height: Dp = 8.dp,
        trackColor: Color,
        haloColor: Color,
        threshold: Float? = null,
        marker: Float? = null,
    ) {
        DefaultProgressTrack(progress, color, modifier, height, trackColor, haloColor, threshold, marker)
    }

    /** Optional themed chrome container for segmented choice bars (`ConnectedChoice`). */
    @Composable
    fun SegmentedChrome(
        modifier: Modifier,
        content: @Composable BoxScope.() -> Unit,
    ) {
        DefaultSegmentedChrome(modifier, content)
    }

    /** Optional custom icon replacement for semantic feature/nav IDs (e.g. 8-bit pixel art icons). */
    fun iconOverride(featureId: String): ImageVector? = null

    /** Draws an icon with theme-specific visual effects (e.g. pixel drop-shadow, glass specular glow, gold sheen). */
    @Composable
    fun ThemedIcon(
        icon: ImageVector,
        contentDescription: String?,
        modifier: Modifier,
        tint: Color,
    ) {
        androidx.compose.material3.Icon(icon, contentDescription, modifier, tint = tint)
    }

    /** Draws the sliding active pill inside segmented bars (`ConnectedChoice`, `WeekStrip`). */
    @Composable
    fun SegmentedPill(
        modifier: Modifier,
        fill: Color,
        borderColor: Color? = null,
    ) {
        DefaultSegmentedPill(modifier, fill, borderColor)
    }
}

@Immutable
interface NavBarRenderer {
    val id: String
    val label: String
    val needsBackdrop: Boolean get() = false
    val params: List<ThemeParam> get() = emptyList()

    @Composable
    fun Draw(
        tabs: List<Feature>,
        position: () -> Float,
        modifier: Modifier,
        trackModifier: Modifier,
        lift: () -> Float,
        dragVelocity: () -> Float,
        filledIcon: (Feature) -> ImageVector,
        itemModifier: @Composable (index: Int, feature: Feature) -> Modifier,
    )
}

@Immutable
interface AtmosphereRenderer {
    val id: String
    val label: String
    val params: List<ThemeParam> get() = emptyList()

    @Composable
    fun Overlay(modifier: Modifier, intensity: Float)
}

@Immutable
data class ThemePalette(
    val id: String,
    val label: String,
    val primarySwatch: Color,
    val accentSwatch: Color,
    val surfaceSwatch: Color,
    val resolve: (dark: Boolean, pureBlack: Boolean) -> Pair<ColorScheme, AppPalette>,
)

@Immutable
data class DesignPreset(
    val id: String,
    val label: String,
    val tagline: String,
    val badge: String? = null,
    val config: DesignConfig,
    val previewPrimary: Color,
    val previewSurface: Color,
    val previewAccent: Color,
    val previewKind: PreviewKind = PreviewKind.Rounded,
)

/**
 * Plugin contract implemented by every `themes/<name>/` module.
 * Each pack may contribute any subset of presets, surfaces, controls, nav bars, atmospheres, and palettes.
 */
interface ThemePack {
    val id: String
    val preset: DesignPreset? get() = null
    val surfaces: List<SurfaceRenderer> get() = emptyList()
    val controls: List<ControlRenderer> get() = emptyList()
    val navBars: List<NavBarRenderer> get() = emptyList()
    val atmospheres: List<AtmosphereRenderer> get() = emptyList()
    val palettes: List<ThemePalette> get() = emptyList()
}

@Immutable
class ThemeRegistry(packs: List<ThemePack>) {
    // Duplicate pack/renderer/preset IDs: first registration wins, later ones are
    // ignored (presets were the one list not deduped, so two packs sharing a
    // preset ID showed duplicate preset cards). Reserved/unreachable IDs drop:
    // an atmosphere called ATMOSPHERE_NONE can never render (resolveDesign maps
    // "none" to null) yet its params still surfaced as sliders, and a blank
    // palette ID can never be selected (normalized() maps it to null, the
    // "Follow App" chip) yet showed as a duplicate chip. The same applies to
    // every axis/palette ID normalized() would rewrite (spaces, non-token
    // chars, over-long): its chip could never show selected, and tapping it
    // stored a different ID that landed on the fallback — or on a colliding
    // renderer whose ID is the sanitized form ("a b" vs "ab").
    val packs: List<ThemePack> = packs.distinctBy { it.id }
    // Presets take the same ID filter as every axis: an ID normalized() would
    // rewrite ("a b" -> "ab", over-long) otherwise showed a card whose stored
    // presetId could never equal it, and a second pack registering the
    // sanitized form ("ab") produced two cards for one stored ID.
    val presets: List<DesignPreset> =
        this.packs.mapNotNull { it.preset }.filter { isValidDesignId(it.id) }.distinctBy { it.id }
    val surfaces: List<SurfaceRenderer> =
        this.packs.flatMap { it.surfaces }.filter { isValidDesignId(it.id) }.distinctBy { it.id }
    val controls: List<ControlRenderer> =
        this.packs.flatMap { it.controls }.filter { isValidDesignId(it.id) }.distinctBy { it.id }
    val navBars: List<NavBarRenderer> =
        this.packs.flatMap { it.navBars }.filter { isValidDesignId(it.id) }.distinctBy { it.id }
    val atmospheres: List<AtmosphereRenderer> = this.packs.flatMap { it.atmospheres }
        .filter { it.id != ATMOSPHERE_NONE && isValidDesignId(it.id) }.distinctBy { it.id }
    val palettes: List<ThemePalette> =
        this.packs.flatMap { it.palettes }.filter { isValidDesignId(it.id) }.distinctBy { it.id }

    // An axis no registered pack contributes (empty registry, atmosphere-only pack in
    // a preview/test) falls back to the built-in Expressive renderer instead of
    // throwing NoSuchElementException from first() during composition.
    fun preset(id: String): DesignPreset =
        presets.firstOrNull { it.id == id } ?: presets.firstOrNull() ?: ExpressivePack.preset!!
    fun surface(id: String): SurfaceRenderer =
        surfaces.firstOrNull { it.id == id } ?: surfaces.firstOrNull() ?: ExpressivePack.surfaces.first()
    fun controls(id: String): ControlRenderer =
        controls.firstOrNull { it.id == id } ?: controls.firstOrNull() ?: ExpressivePack.controls.first()
    fun navBar(id: String): NavBarRenderer =
        navBars.firstOrNull { it.id == id } ?: navBars.firstOrNull() ?: ExpressivePack.navBars.first()
    fun atmosphere(id: String): AtmosphereRenderer? = atmospheres.firstOrNull { it.id == id }
    fun palette(id: String?): ThemePalette? = id?.let { key -> palettes.firstOrNull { it.id == key } }

    fun activeParams(config: DesignConfig): List<ThemeParam> {
        // Resolve axes from the normalized config, as resolveDesign does: a raw
        // ID normalized() would rewrite ("a b" -> "ab") otherwise offered the
        // fallback renderer's sliders for a different active renderer.
        val clean = config.withoutSaved().normalized()
        val declared = buildList {
            addAll(surface(clean.surfaceId).params)
            addAll(controls(clean.controlsId).params)
            addAll(navBar(clean.navBarId).params)
            atmosphere(clean.atmosphereId)?.let { addAll(it.params) }
        }.mapNotNull { it.sanitizedOrNull() }
            .distinctBy { it.key }
        // Params past the persistence cap could be slid but never saved; don't
        // offer them. The cap counts what is already stored, not just this
        // list: an imported theme can fill all MAX_PARAMS slots with keys no
        // active pack declares, and withParam then refuses every new key, so
        // each offered slider would snap back dead. Keys already stored
        // always update and stay offered; new keys get only the free slots.
        val stored = clean.params
        var freeSlots = (DesignConfig.MAX_PARAMS - stored.size).coerceAtLeast(0)
        return declared.filter { param ->
            param.key in stored || freeSlots-- > 0
        }.take(DesignConfig.MAX_PARAMS)
    }

    companion object {
        val Default: ThemeRegistry by lazy { ThemeRegistry(listOf(ExpressivePack, BuiltInExtrasPack)) }
    }
}

val LocalThemeRegistry = staticCompositionLocalOf { ThemeRegistry.Default }
