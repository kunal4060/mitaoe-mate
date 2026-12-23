package mitaoemate.features.settings

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.BookmarkPlus
import com.composables.icons.lucide.Calendar
import com.composables.icons.lucide.Check
import com.composables.icons.lucide.Copy
import com.composables.icons.lucide.Download
import com.composables.icons.lucide.GraduationCap
import com.composables.icons.lucide.LayoutGrid
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.RotateCcw
import com.composables.icons.lucide.Sparkles
import com.composables.icons.lucide.Trash2
import com.composables.icons.lucide.WandSparkles
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import mitaoemate.core.SettingChange
import mitaoemate.data.AppScope
import mitaoemate.data.AppStore
import mitaoemate.data.Settings
import mitaoemate.observability.Log
import mitaoemate.platform.Platform
import mitaoemate.ui.ActionButton
import mitaoemate.ui.AppDialog
import mitaoemate.ui.AppSlider
import mitaoemate.ui.AppSwitch
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Button
import mitaoemate.ui.ButtonSize
import mitaoemate.ui.ButtonVariant
import mitaoemate.ui.ChoiceChip
import mitaoemate.ui.Feature
import mitaoemate.ui.FloatingNavBar
import mitaoemate.ui.GroupSegment
import mitaoemate.ui.IconAction
import mitaoemate.ui.ListGroup
import mitaoemate.ui.Page
import mitaoemate.ui.ProgressBar
import mitaoemate.ui.SectionCard
import mitaoemate.ui.SlideToConfirm
import mitaoemate.ui.Space
import mitaoemate.ui.StatTile
import mitaoemate.ui.StatusChip
import mitaoemate.ui.ToastTone
import mitaoemate.ui.ToneBadge
import mitaoemate.ui.focusRing
import mitaoemate.ui.rememberHaptics
import mitaoemate.ui.showToast
import mitaoemate.ui.tappable
import mitaoemate.ui.system.ATMOSPHERE_NONE
import mitaoemate.ui.system.ActionPhase
import mitaoemate.ui.system.BackdropHost
import mitaoemate.ui.system.DesignConfig
import mitaoemate.ui.system.FONT_MONO
import mitaoemate.ui.system.FONT_SANS
import mitaoemate.ui.system.FONT_SERIF
import mitaoemate.ui.system.IconActionKind
import mitaoemate.ui.system.LocalThemeRegistry
import mitaoemate.ui.system.MOTION_EXPRESSIVE
import mitaoemate.ui.system.MOTION_FLUID
import mitaoemate.ui.system.MOTION_GENTLE
import mitaoemate.ui.system.MOTION_REDUCED
import mitaoemate.ui.system.MOTION_SNAPPY
import mitaoemate.ui.system.SavedPreset
import mitaoemate.ui.system.SurfaceRole
import mitaoemate.ui.system.ThemeEffects
import mitaoemate.ui.system.ThemeParam
import kotlin.math.round
import kotlin.math.roundToInt

private val seedSwatches = listOf(
    0xFF4F46E5L to "Indigo",
    0xFF0EA5E9L to "Sky",
    0xFF10B981L to "Emerald",
    0xFF165B33L to "Pine",
    0xFFF59E0BL to "Amber",
    0xFFEF4444L to "Crimson",
    0xFFEC4899L to "Pink",
    0xFF8B5CF6L to "Violet",
    0xFF14B8A6L to "Teal",
    0xFF52525BL to "Slate",
)

private val fontChoices = listOf(
    FONT_SANS to "App Sans",
    FONT_MONO to "Monospace",
    FONT_SERIF to "Serif",
)

private val motionChoices = listOf(
    MOTION_EXPRESSIVE to "Expressive",
    MOTION_FLUID to "Fluid",
    MOTION_SNAPPY to "Snappy",
    MOTION_GENTLE to "Gentle",
    MOTION_REDUCED to "Reduced",
)

private fun hexRgb(argb: Long): String = (argb and 0xFFFFFFL).toString(16).uppercase().padStart(6, '0')

/**
 * ID for a saved mix named [name]. The plain slug is kept while it is free or already
 * belongs to that exact name (re-saving replaces, as before); a different name that
 * slugs the same — "Winter Glass" vs "Winter-Glass", or any two non-Latin names, which
 * both slug to "mix" — gets a hash suffix instead of silently overwriting that mix.
 */
private fun savedPresetId(name: String, existing: List<SavedPreset>): String {
    val slug = name.lowercase().replace(Regex("[^a-z0-9]+"), "_").trim('_').ifBlank { "mix" }
    val base = "custom_$slug"
    fun freeOrSame(id: String) = existing.none { it.id == id && it.name != name }
    if (freeOrSame(base)) return base
    val hashed = base + "_" + name.hashCode().toUInt().toString(16)
    if (freeOrSame(hashed)) return hashed
    var n = 2
    while (!freeOrSame("${hashed}_$n")) n++
    return "${hashed}_$n"
}

/**
 * Unit-less params are normalized 0..1 knobs, shown as a percentage of their range. A param
 * with a unit is shown in that unit at its actual value — suffixing the percentage instead
 * read 10 of a 0..20dp range as "50dp".
 */
private fun paramValueText(param: ThemeParam, current: Float): String {
    // Pack-declared params are data, not trusted constants: a NaN current
    // crashed roundToInt, an inverted min/max read as a negative span, and a
    // value outside the range printed a percentage the coerced slider thumb
    // was not showing. Clamp into the (sorted) range first.
    val rawLo = minOf(param.min, param.max)
    val rawHi = maxOf(param.min, param.max)
    val lo = if (rawLo.isFinite()) rawLo else 0f
    val hi = if (rawHi.isFinite() && rawHi >= lo) rawHi else lo + 1f
    val value = if (current.isFinite()) current.coerceIn(lo, hi) else lo
    if (param.unit.isEmpty()) {
        val pct = (((value - lo) / (hi - lo).coerceAtLeast(0.001f)) * 100f).roundToInt().coerceIn(0, 100)
        return "$pct%"
    }
    val span = hi - lo
    val factor = when {
        !span.isFinite() || span >= 100f -> 1f
        span >= 10f -> 10f
        span >= 0.1f -> 100f
        else -> 1_000f
    }
    val rounded = round(value * factor) / factor
    val text = if (rounded % 1f == 0f) rounded.toLong().toString()
        else rounded.toString().trimEnd('0').trimEnd('.')
    return "$text${param.unit}"
}

/**
 * Encodes a whole-config write and returns the config as it will come back from
 * the push, with the encoded form to write. encode() rounds floats to 3
 * decimals, so the round-tripped value — not [config] — is what a pending edit
 * must hold to ever equal the pushed config.
 */
private fun encodeDesignConfig(config: DesignConfig): Pair<DesignConfig, String?> {
    val clean = config.normalized()
    val encoded = if (clean == DesignConfig.Default) null else clean.encode()
    // No log here: encode runs on every slider tick, and most of those configs
    // are coalesced away before writing (see save). The write loop logs the
    // configs that actually reach disk.
    return DesignConfig.decode(encoded) to encoded
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun ThemeStudioScreen() {
    val registry = LocalThemeRegistry.current
    val savedConfig = AppTheme.design.config
    val haptics = rememberHaptics()

    // Settings.set is fire-and-forget on a serial queue and lands with the next push;
    // until then the screen shows its own edit (same pattern as TabsScreen's pending
    // raw list). Every write is a whole config, so transforming the composition
    // snapshot instead would let a second edit made before the queue drains land
    // last and revert the first edit's field — savedPresets included.
    var pending by remember { mutableStateOf<DesignConfig?>(null) }
    // Only the push that matches the pending edit clears it: an earlier edit landing
    // must not drop a newer pending edit that later saves transform.
    LaunchedEffect(savedConfig) { if (pending == savedConfig) pending = null }
    val config = pending ?: savedConfig
    // Callbacks captured by an earlier composition (slider bursts before recompose)
    // must still transform the latest edit, not that composition's snapshot.
    val latestSaved by rememberUpdatedState(savedConfig)
    fun latestConfig(): DesignConfig = pending ?: latestSaved

    var showSaveDialog by remember { mutableStateOf(false) }
    var showImportDialog by remember { mutableStateOf(false) }
    var showHexDialog by remember { mutableStateOf(false) }

    // One write in flight, latest queued config behind it. A slider drag fires
    // save() per tick and every write is the whole config, so queueing them all
    // meant dozens of full settings-file writes (and log lines) trailing the
    // finger, with the final value last in line if the process died mid-queue.
    // A queued config supersedes the one before it; its onLanded callbacks ride
    // along, because the superseding config still contains that edit.
    var writing by remember { mutableStateOf(false) }
    var queued by remember { mutableStateOf<Pair<DesignConfig, String?>?>(null) }
    var queuedCallbacks by remember { mutableStateOf<List<() -> Unit>>(emptyList()) }

    fun save(next: DesignConfig, onLanded: (() -> Unit)? = null) {
        val sent = encodeDesignConfig(next)
        pending = sent.first
        if (writing) {
            queued = sent
            if (onLanded != null) queuedCallbacks += onLanded
            return
        }
        writing = true
        // Await and verify, not fire-and-forget: a failed write (store never
        // loaded, disk full — Rust then returns the old config) otherwise left
        // pending showing a mix that never saved, and every later edit
        // transformed that phantom config. Only the latest edit rolls back, and
        // success toasts wait for the landed write instead of claiming a save
        // that may still vanish. All state touched here is main-thread only:
        // save() runs from UI callbacks and AppScope resumes on Main.
        AppScope.launch {
            var current = sent
            var callbacks = listOfNotNull(onLanded)
            // Finally, not just the break paths: an unexpected throw (a toast
            // callback, a publish error) must not leave writing stuck true,
            // queueing every later edit behind a write that already ended.
            try {
                while (true) {
                    val clean = current.first
                    Log.info("ui.design", "update preset=${clean.presetId} surface=${clean.surfaceId} controls=${clean.controlsId} nav=${clean.navBarId} atmo=${clean.atmosphereId}")
                    val landed = Settings.apply(SettingChange.DesignConfig(current.second)) &&
                        DesignConfig.decode(AppStore.flow.value.settings.designConfig) == current.first
                    val nextQueued = queued
                    val nextCallbacks = queuedCallbacks
                    queued = null
                    queuedCallbacks = emptyList()
                    if (landed) {
                        callbacks.forEach { it() }
                        if (nextQueued == null || nextQueued == current) {
                            nextCallbacks.forEach { it() }
                            break
                        }
                    } else if (nextQueued == null) {
                        if (pending == current.first) pending = null
                        if (callbacks.isNotEmpty() || nextCallbacks.isNotEmpty()) {
                            showToast("Theme not saved", "The theme could not be written", tone = ToastTone.Warning)
                        }
                        break
                    }
                    // A queued config follows (or retries the same one after a
                    // failed write). After a landed write only the queued
                    // callbacks remain — the fired ones must not fire again on
                    // the next write; after a failed one they carry over, as the
                    // queued config still contains their edit.
                    callbacks = if (landed) nextCallbacks else callbacks + nextCallbacks
                    current = nextQueued
                }
            } finally {
                writing = false
                // Drain a config queued after the loop read `queued` — a
                // save() from an onLanded callback (writing was still true,
                // so it queued) or one queued before an unexpected throw.
                // Without this it sat in `queued` forever: pending showed a
                // mix that was never written and no later save flushed it
                // (the next save overwrote the queue slot instead).
                val orphaned = queued
                if (orphaned != null) {
                    val orphanedCallbacks = queuedCallbacks
                    queued = null
                    queuedCallbacks = emptyList()
                    save(orphaned.first) { orphanedCallbacks.forEach { it() } }
                }
            }
        }
    }

    fun update(transform: (DesignConfig) -> DesignConfig) {
        save(transform(latestConfig()))
    }

    Page(
        title = "Theme Studio",
        tag = "settings.theme_studio",
        actions = {
            IconAction(
                icon = Lucide.RotateCcw,
                onPress = {
                    haptics.tick()
                    save(DesignConfig.Default.copy(savedPresets = latestConfig().savedPresets)) {
                        showToast("Theme reset", "Restored Material 3 Expressive defaults")
                    }
                },
                label = "Reset theme",
                kind = IconActionKind.Plain,
            )
        },
    ) { padding ->
        LazyColumn(
            Modifier.fillMaxSize().testTag("theme_studio.list"),
            contentPadding = PaddingValues(
                top = padding.calculateTopPadding() + 4.dp,
                bottom = padding.calculateBottomPadding() + 32.dp,
            ),
        ) {
            item("live_preview") {
                LiveThemePreviewCard(Modifier.padding(horizontal = 16.dp, vertical = 8.dp))
            }

            item("presets") {
                ListGroup("Presets") {
                    GroupSegment {
                        val presetScroll = rememberScrollState()
                        val presetDensity = LocalDensity.current
                        // Start scrolled to the active preset (see Appearance's
                        // design-style row); once only, never fights user scrolling.
                        LaunchedEffect(Unit) {
                            val index = registry.presets.indexOfFirst { config.matchesPreset(it) }
                                .takeIf { it >= 0 }
                                ?: registry.presets.indexOfFirst { it.id == config.presetId }
                            if (index > 0) presetScroll.scrollTo(with(presetDensity) { 126.dp.roundToPx() } * index)
                        }
                        Row(
                            Modifier.fillMaxWidth().selectableGroup().horizontalScroll(presetScroll),
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            registry.presets.forEach { preset ->
                                val active = config.matchesPreset(preset)
                                StylePresetCard(
                                    preset = preset,
                                    selected = active,
                                    onClick = {
                                        haptics.tick()
                                        val next = preset.config.copy(savedPresets = latestConfig().savedPresets)
                                        save(next)
                                        ThemeEffects.triggerForConfig(next, preset.previewAccent)
                                    },
                                )
                            }
                        }
                        if (config.savedPresets.isNotEmpty()) {
                            Spacer(Modifier.height(12.dp))
                            Text("Saved mixes", style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                            Spacer(Modifier.height(6.dp))
                            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                                config.savedPresets.forEach { saved ->
                                    // Keyed by id: deleting a mix otherwise shifts the
                                    // following rows' remembered chip/icon state onto
                                    // their neighbour.
                                    key(saved.id) {
                                    Row(verticalAlignment = Alignment.CenterVertically) {
                                        ChoiceChip(
                                            selected = config.matchesSaved(saved),
                                            onClick = {
                                                haptics.tick()
                                                save(saved.config.copy(presetId = saved.id, savedPresets = latestConfig().savedPresets))
                                            },
                                            label = saved.name,
                                            icon = Lucide.Sparkles,
                                        )
                                        IconAction(
                                            icon = Lucide.Trash2,
                                            onPress = {
                                                haptics.tick()
                                                update { it.copy(savedPresets = it.savedPresets.filterNot { p -> p.id == saved.id }) }
                                            },
                                            label = "Delete ${saved.name}",
                                            kind = IconActionKind.Plain,
                                        )
                                    }
                                    }
                                }
                            }
                        }
                        Spacer(Modifier.height(12.dp))
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Button(
                                onPress = { showSaveDialog = true },
                                modifier = Modifier.weight(1f).testTag("theme_studio.save"),
                                variant = ButtonVariant.Tonal,
                                size = ButtonSize.Sm,
                                prefix = Lucide.BookmarkPlus,
                            ) { Text("Save mix", maxLines = 1) }
                            Button(
                                onPress = {
                                    // Latest edit, not this composition's snapshot: a chip/slider
                                    // edit tapped just before Copy must be in the exported JSON.
                                    if (Platform.actions.copyText("MITAOE Mate Theme", latestConfig().encodeShareable())) {
                                        haptics.confirm()
                                        showToast("Theme copied", "Share this JSON or import it anytime", tone = ToastTone.Success)
                                    } else {
                                        haptics.reject()
                                        showToast("Theme not copied", "The clipboard refused the theme JSON", tone = ToastTone.Warning)
                                    }
                                },
                                modifier = Modifier.testTag("theme_studio.export"),
                                variant = ButtonVariant.Outline,
                                size = ButtonSize.Sm,
                                prefix = Lucide.Copy,
                            ) { Text("Copy", maxLines = 1) }
                            Button(
                                onPress = { showImportDialog = true },
                                modifier = Modifier.testTag("theme_studio.import"),
                                variant = ButtonVariant.Outline,
                                size = ButtonSize.Sm,
                                prefix = Lucide.Download,
                            ) { Text("Import", maxLines = 1) }
                        }
                    }
                }
            }

            item("engines") {
                ListGroup("Mix & match layers", footer = "Combine surfaces, controls, navigation bar and atmosphere from any installed theme pack.") {
                    GroupSegment {
                        // Selected = the renderer that actually resolves, not the
                        // stored ID: an imported/legacy ID no pack registers falls
                        // back in resolveDesign, and showing no chip selected
                        // misstated what is on screen (same for font/motion/palette).
                        AxisChipRow(
                            title = "Surface",
                            options = registry.surfaces.map { it.id to it.label },
                            selectedId = registry.surface(config.surfaceId).id,
                            onSelect = { id -> haptics.tick(); update { it.copy(surfaceId = id) } },
                        )
                        Spacer(Modifier.height(14.dp))
                        AxisChipRow(
                            title = "Controls",
                            options = registry.controls.map { it.id to it.label },
                            selectedId = registry.controls(config.controlsId).id,
                            onSelect = { id -> haptics.tick(); update { it.copy(controlsId = id) } },
                        )
                        Spacer(Modifier.height(14.dp))
                        AxisChipRow(
                            title = "Navigation bar",
                            options = registry.navBars.map { it.id to it.label },
                            selectedId = registry.navBar(config.navBarId).id,
                            onSelect = { id -> haptics.tick(); update { it.copy(navBarId = id) } },
                        )
                        Spacer(Modifier.height(14.dp))
                        AxisChipRow(
                            title = "Atmosphere",
                            options = listOf(ATMOSPHERE_NONE to "None") + registry.atmospheres.map { it.id to it.label },
                            selectedId = registry.atmosphere(config.atmosphereId)?.id ?: ATMOSPHERE_NONE,
                            onSelect = { id -> haptics.tick(); update { it.copy(atmosphereId = id) } },
                        )
                        // Only a registered atmosphere renders an overlay; an
                        // unknown ID's intensity slider would move nothing.
                        if (registry.atmosphere(config.atmosphereId) != null) {
                            Spacer(Modifier.height(10.dp))
                            ParamSliderRow(
                                label = "Atmosphere intensity",
                                value = config.atmosphereIntensity,
                                range = 0f..1f,
                                valueText = "${(config.atmosphereIntensity * 100).roundToInt()}%",
                                onChange = { v -> update { it.copy(atmosphereIntensity = v) } },
                            )
                        }
                    }
                }
            }

            val activeParams = registry.activeParams(config)
            if (activeParams.isNotEmpty()) {
                item("pack_params") {
                    ListGroup("Active theme controls", footer = "Parameters declared dynamically by the currently selected theme modules.") {
                        GroupSegment {
                            activeParams.forEachIndexed { idx, param ->
                                if (idx > 0) Spacer(Modifier.height(10.dp))
                                val current = config.param(param.key, param.default, param.min, param.max)
                                // Keyed by param key (activeParams dedupes them):
                                // switching a layer swaps this list, and an
                                // unkeyed slider's internal state would carry
                                // onto whichever param landed in its slot.
                                key(param.key) {
                                    ParamSliderRow(
                                        label = param.label,
                                        value = current,
                                        range = param.min..param.max,
                                        valueText = paramValueText(param, current),
                                        onChange = { v -> update { it.withParam(param.key, v) } },
                                    )
                                }
                            }
                        }
                    }
                }
            }

            item("geometry") {
                ListGroup("Geometry & typography") {
                    GroupSegment {
                        ParamSliderRow(
                            label = "Corner roundness",
                            value = config.cornerScale,
                            range = 0f..1.5f,
                            valueText = if (config.cornerScale <= 0.02f) "Sharp" else "${(config.cornerScale * 100).roundToInt()}%",
                            onChange = { v -> update { it.copy(cornerScale = v) } },
                        )
                        Spacer(Modifier.height(10.dp))
                        ParamSliderRow(
                            label = "Border weight",
                            value = config.borderScale,
                            range = 0.5f..2f,
                            valueText = "${(config.borderScale * 100).roundToInt()}%",
                            onChange = { v -> update { it.copy(borderScale = v) } },
                        )
                        Spacer(Modifier.height(10.dp))
                        ParamSliderRow(
                            label = "Shadow depth",
                            value = config.shadowScale,
                            range = 0f..2f,
                            valueText = "${(config.shadowScale * 100).roundToInt()}%",
                            onChange = { v -> update { it.copy(shadowScale = v) } },
                        )
                        Spacer(Modifier.height(10.dp))
                        ParamSliderRow(
                            label = "Spacing density",
                            value = config.densityScale,
                            range = 0.85f..1.15f,
                            valueText = when {
                                config.densityScale < 0.94f -> "Compact"
                                config.densityScale > 1.06f -> "Cozy"
                                else -> "Normal"
                            },
                            onChange = { v -> update { it.copy(densityScale = v) } },
                        )
                        Spacer(Modifier.height(14.dp))
                        AxisChipRow(
                            title = "Typography",
                            options = fontChoices,
                            selectedId = config.fontId.takeIf { id -> fontChoices.any { it.first == id } } ?: FONT_SANS,
                            onSelect = { id -> haptics.tick(); update { it.copy(fontId = id) } },
                        )
                        Spacer(Modifier.height(14.dp))
                        AxisChipRow(
                            title = "Motion feel",
                            options = motionChoices,
                            selectedId = config.motionId.takeIf { id -> motionChoices.any { it.first == id } } ?: MOTION_EXPRESSIVE,
                            onSelect = { id -> haptics.tick(); update { it.copy(motionId = id) } },
                        )
                    }
                }
            }

            item("colors") {
                ListGroup("Theme colour & custom seed", footer = "Pick a pack palette, a custom accent colour, or follow your Appearance colour setting.") {
                    GroupSegment {
                        AxisChipRow(
                            title = "Theme palette",
                            options = listOf("" to "Follow App") + registry.palettes.map { it.id to it.label },
                            // Null while a custom seed wins: a "__seed__" sentinel
                            // would also select a pack palette actually named that.
                            selectedId = if (config.customSeedArgb != null) null else (registry.palette(config.paletteId)?.id ?: ""),
                            onSelect = { id ->
                                haptics.tick()
                                update { it.copy(paletteId = id.ifBlank { null }, customSeedArgb = null) }
                            },
                        )
                        Spacer(Modifier.height(14.dp))
                        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                            Text("Custom accent seed", Modifier.weight(1f), style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurface)
                            Button(
                                onPress = { showHexDialog = true },
                                variant = ButtonVariant.Ghost,
                                size = ButtonSize.Sm,
                                prefix = Lucide.WandSparkles,
                            ) {
                                val hex = config.customSeedArgb?.let { "#${hexRgb(it)}" } ?: "Hex…"
                                Text(hex)
                            }
                        }
                        Spacer(Modifier.height(8.dp))
                        Row(
                            Modifier.fillMaxWidth().selectableGroup().horizontalScroll(rememberScrollState()),
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            seedSwatches.forEach { (argb, label) ->
                                val selected = config.customSeedArgb == argb
                                // 48dp touch target around the 38dp swatch (was 38dp total).
                                Box(
                                    Modifier
                                        .size(48.dp)
                                        .clickable(role = Role.RadioButton) {
                                            haptics.tick()
                                            update { it.copy(customSeedArgb = if (it.customSeedArgb == argb) null else argb, paletteId = null) }
                                        }
                                        .semantics {
                                            contentDescription = "$label accent seed"
                                            this.selected = selected
                                        }
                                        .testTag("theme_studio.seed.${label.lowercase()}"),
                                    contentAlignment = Alignment.Center,
                                ) {
                                    Box(
                                        Modifier
                                            .size(38.dp)
                                            .clip(CircleShape)
                                            .background(Color(argb))
                                            .border(
                                                width = if (selected) 3.dp else 1.dp,
                                                color = if (selected) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.outlineVariant,
                                                shape = CircleShape,
                                            ),
                                        contentAlignment = Alignment.Center,
                                    ) {
                                        // White sat at 2.15:1 on the amber swatch (2.5-2.8:1 on
                                        // sky/emerald/teal); pick the check tint by luminance —
                                        // 0.179 is where black and white contrast cross.
                                        if (selected) Icon(
                                            Lucide.Check,
                                            null,
                                            Modifier.size(16.dp),
                                            tint = if (Color(argb).luminance() > 0.179f) Color.Black else Color.White,
                                        )
                                    }
                                }
                            }
                        }
                    }
                }
            }

            item("design_lab") {
                DesignLabSection()
            }
        }
    }

    if (showSaveDialog) {
        var name by remember { mutableStateOf("") }
        AppDialog(
            onDismiss = { showSaveDialog = false },
            title = "Save custom mix",
            confirm = "Save",
            confirmEnabled = name.isNotBlank(),
            onConfirm = {
                val base = latestConfig()
                val trimmed = name.trim()
                val id = savedPresetId(trimmed, base.savedPresets)
                // At the cap a new mix would be truncated away by normalization, so refuse
                // up front instead of toasting "Saved" for a mix that vanishes. Re-saving
                // an existing name (same id) replaces it and stays allowed.
                if (base.savedPresets.none { it.id == id } &&
                    base.savedPresets.size >= DesignConfig.MAX_SAVED_PRESETS
                ) {
                    showSaveDialog = false
                    showToast(
                        "Saved mixes full",
                        "Delete a saved mix first — ${DesignConfig.MAX_SAVED_PRESETS} max",
                        tone = ToastTone.Warning,
                    )
                } else {
                    val entry = SavedPreset(id, trimmed, base.withoutSaved().copy(presetId = id))
                    val updated = base.savedPresets.filterNot { it.id == id } + entry
                    save(base.copy(presetId = id, savedPresets = updated)) {
                        showToast("Saved \"$trimmed\"", "Available in Presets", tone = ToastTone.Success)
                    }
                    showSaveDialog = false
                }
            },
        ) {
            ThemeStudioTextField(
                value = name,
                // Cap without splitting a surrogate pair: a lone half-emoji in the
                // name would persist as a broken character in the saved mix.
                onValueChange = { name = it.take(24).let { t -> if (t.lastOrNull()?.isHighSurrogate() == true) t.dropLast(1) else t } },
                modifier = Modifier.fillMaxWidth(),
                singleLine = true,
                label = { Text("Theme name") },
                placeholder = { Text("Winter Glass") },
            )
        }
    }

    if (showImportDialog) {
        var raw by remember { mutableStateOf("") }
        val parsed = remember(raw) { DesignConfig.decodeShareable(raw) }
        AppDialog(
            onDismiss = { showImportDialog = false },
            title = "Import theme JSON",
            confirm = "Apply",
            confirmEnabled = parsed != null,
            onConfirm = {
                parsed?.let {
                    save(it.copy(savedPresets = latestConfig().savedPresets)) {
                        showToast("Theme applied", "Imported custom configuration", tone = ToastTone.Success)
                    }
                    showImportDialog = false
                }
            },
        ) {
            ThemeStudioTextField(
                value = raw,
                // Bound pasted input before it reaches state/parser. Keep one
                // char past the cap as an over-cap marker: truncating exactly
                // at the cap turned a paste decodeShareable rejects for length
                // (valid theme + trailing garbage past 16,384 chars) into a
                // valid theme that Apply would happily install.
                onValueChange = { raw = it.take(DesignConfig.MAX_SHAREABLE_CHARS + 1) },
                modifier = Modifier.fillMaxWidth(),
                minLines = 3,
                maxLines = 6,
                label = { Text("Paste exported JSON") },
                supportingText = {
                    if (raw.isNotBlank() && parsed == null) Text("Invalid theme JSON")
                },
            )
        }
    }

    if (showHexDialog) {
        var hex by remember { mutableStateOf(config.customSeedArgb?.let(::hexRgb) ?: "4F46E5") }
        val validArgb = remember(hex) {
            val clean = hex.trim().removePrefix("#")
            if (clean.length == 6 && clean.all { it in '0'..'9' || it in 'a'..'f' || it in 'A'..'F' }) {
                0xFF000000L or clean.toLong(16)
            } else null
        }
        AppDialog(
            onDismiss = { showHexDialog = false },
            title = "Custom accent colour",
            confirm = "Use colour",
            confirmEnabled = validArgb != null,
            onConfirm = {
                validArgb?.let { argb ->
                    update { it.copy(customSeedArgb = argb, paletteId = null) }
                    showHexDialog = false
                }
            },
        ) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Box(
                    Modifier
                        .size(44.dp)
                        .clip(CircleShape)
                        .background(validArgb?.let(::Color) ?: MaterialTheme.colorScheme.surfaceContainerHighest)
                        .border(1.dp, MaterialTheme.colorScheme.outlineVariant, CircleShape),
                )
                ThemeStudioTextField(
                    value = hex,
                    // 12, not 7: validArgb trims, so a pasted " #4F46E5 " must
                    // survive the cap whole instead of truncating a digit off.
                    onValueChange = { hex = it.take(12) },
                    modifier = Modifier.weight(1f),
                    singleLine = true,
                    prefix = { Text("#") },
                    label = { Text("Hex RGB") },
                )
            }
        }
    }
}

/**
 * The Theme Studio dialogs' text field, themed by the active pack instead of
 * raw Material defaults. The design system has no text-field control of its
 * own — [mitaoemate.ui.system.ControlRenderer] covers Button, ChoiceChip,
 * Switch, Slider and friends, and `TextDialog` is a whole single-line dialog
 * (no placeholder/prefix/multiline/supporting text), not a field — so, as in
 * the OD form's wrapper, this is where the pack is honoured: the outline
 * shape is the pack's [SurfaceRole.Input] shape (the role packs already
 * style for inputs), colours come from [AppTheme.colors]/[AppTheme.tones],
 * the type from the themed [MaterialTheme.typography], and keyboard focus
 * gets the same [focusRing] every design-system control wrapper adds.
 *
 * Behaviour is the underlying field's, unchanged: value/onValueChange (and
 * with them the call sites' length caps), [singleLine]/[minLines]/[maxLines],
 * label, placeholder, prefix and supporting text pass straight through.
 */
@Composable
private fun ThemeStudioTextField(
    value: String,
    onValueChange: (String) -> Unit,
    modifier: Modifier = Modifier,
    singleLine: Boolean = false,
    minLines: Int = 1,
    maxLines: Int = if (singleLine) 1 else Int.MAX_VALUE,
    label: @Composable () -> Unit,
    placeholder: (@Composable () -> Unit)? = null,
    prefix: (@Composable () -> Unit)? = null,
    supportingText: (@Composable () -> Unit)? = null,
) {
    val colors = AppTheme.colors
    val tones = AppTheme.tones
    val shape = AppTheme.design.surface.containerShape(SurfaceRole.Input, AppTheme.shapes.medium)
    OutlinedTextField(
        value = value,
        onValueChange = onValueChange,
        modifier = modifier.focusRing(shape),
        textStyle = MaterialTheme.typography.bodyLarge,
        label = label,
        placeholder = placeholder,
        prefix = prefix,
        supportingText = supportingText,
        singleLine = singleLine,
        minLines = minLines,
        maxLines = maxLines,
        shape = shape,
        colors = OutlinedTextFieldDefaults.colors(
            focusedTextColor = colors.foreground,
            unfocusedTextColor = colors.foreground,
            disabledTextColor = colors.mutedForeground,
            focusedContainerColor = colors.card,
            unfocusedContainerColor = colors.card,
            disabledContainerColor = colors.muted,
            cursorColor = tones.accent,
            focusedBorderColor = tones.accent,
            unfocusedBorderColor = colors.border,
            disabledBorderColor = colors.border,
            focusedLabelColor = tones.accent,
            unfocusedLabelColor = colors.mutedForeground,
            disabledLabelColor = colors.mutedForeground,
            focusedPlaceholderColor = colors.mutedForeground,
            unfocusedPlaceholderColor = colors.mutedForeground,
            disabledPlaceholderColor = colors.mutedForeground,
        ),
    )
}

@Composable
private fun LiveThemePreviewCard(modifier: Modifier = Modifier) {
    val scheme = MaterialTheme.colorScheme
    val tones = AppTheme.tones
    val design = AppTheme.design
    var previewTab by remember { mutableIntStateOf(0) }
    val previewFeatures = remember {
        listOf(
            Feature("p_tt", "Timetable", Lucide.Calendar) {},
            Feature("p_att", "Attendance", Lucide.GraduationCap) {},
            Feature("p_more", "More", Lucide.LayoutGrid) {},
        )
    }
    Box(
        modifier
            .fillMaxWidth()
            .height(228.dp)
            .clip(design.shapes.extraLarge)
            .border(1.dp, scheme.outlineVariant, design.shapes.extraLarge),
    ) {
        BackdropHost(
            enabled = design.needsBackdrop,
            modifier = Modifier.fillMaxSize(),
            content = {
                // Rich layered backdrop so refracting glass lenses have vivid geometry to bend.
                Canvas(Modifier.fillMaxSize()) {
                    drawRect(
                        Brush.linearGradient(
                            colors = listOf(
                                scheme.background,
                                scheme.primaryContainer.copy(alpha = 0.55f),
                                scheme.tertiaryContainer.copy(alpha = 0.45f),
                            ),
                            start = Offset.Zero,
                            end = Offset(size.width, size.height),
                        ),
                    )
                    drawCircle(scheme.primary.copy(alpha = 0.28f), size.minDimension * 0.45f, Offset(size.width * 0.22f, size.height * 0.72f))
                    drawCircle(tones.success.base.copy(alpha = 0.22f), size.minDimension * 0.38f, Offset(size.width * 0.82f, size.height * 0.26f))
                }
                Column(Modifier.fillMaxSize().padding(14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    SectionCard(title = "CSE3002 · Artificial Intelligence", subtitle = "AB1-304 · Next in 12 min") {
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                            StatusChip("86.4%", tones.success, solid = true)
                            ToneBadge("Safe · +3", tone = tones.accentTone)
                            Spacer(Modifier.weight(1f))
                            Text("Slot A1", style = MaterialTheme.typography.labelMedium, color = scheme.onSurfaceVariant)
                        }
                    }
                }
            },
            overlay = {
                FloatingNavBar(
                    tabs = previewFeatures,
                    position = { previewTab.toFloat() },
                    modifier = Modifier.align(Alignment.BottomCenter).padding(bottom = 10.dp),
                    itemModifier = { idx, feature ->
                        Modifier
                            .tappable({ previewTab = idx }, feature.label, Role.Tab)
                            .semantics { selected = idx == previewTab }
                    },
                )
            },
        )
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun DesignLabSection() {
    val tones = AppTheme.tones
    val activeConfig = AppTheme.design.config
    val scope = rememberCoroutineScope()
    var actionPhase by remember { mutableStateOf(ActionPhase.Idle) }
    var switchOn by remember { mutableStateOf(true) }
    var sliderVal by remember { mutableFloatStateOf(0.62f) }
    var confirmed by remember { mutableStateOf(false) }
    var chipIdx by remember { mutableIntStateOf(0) }

    LaunchedEffect(actionPhase) {
        if (actionPhase == ActionPhase.Busy) {
            delay(1100)
            actionPhase = ActionPhase.Done
        } else if (actionPhase == ActionPhase.Done) {
            delay(1600)
            actionPhase = ActionPhase.Idle
        }
    }

    ListGroup("Interactive Design Lab", footer = "Test every semantic control under your active style.") {
        GroupSegment {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(onPress = { showToast("Primary pressed", "Toast rendered with active theme") }, variant = ButtonVariant.Primary, size = ButtonSize.Sm) {
                    Text("Primary")
                }
                Button(
                    onPress = {
                        ThemeEffects.triggerForConfig(activeConfig)
                        showToast("Theme effect!", "Tip: tap the top bar accent anytime for a surprise")
                    },
                    variant = ButtonVariant.Tonal,
                    size = ButtonSize.Sm,
                    prefix = Lucide.Sparkles,
                ) { Text("Spark") }
                Button(onPress = {}, variant = ButtonVariant.Outline, size = ButtonSize.Sm) { Text("Outline") }
                Button(onPress = {}, variant = ButtonVariant.Danger, size = ButtonSize.Sm) { Text("Danger") }
            }
            Spacer(Modifier.height(12.dp))
            ActionButton(
                phase = actionPhase,
                onPress = { scope.launch { actionPhase = ActionPhase.Busy } },
                idleLabel = "Sync ERP",
                busyLabel = "Syncing…",
                doneLabel = "Synced",
                icon = Lucide.Sparkles,
            )
            Spacer(Modifier.height(12.dp))
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                listOf("Theory", "Lab", "All").forEachIndexed { idx, label ->
                    ChoiceChip(selected = chipIdx == idx, onClick = { chipIdx = idx }, label = label)
                }
                Spacer(Modifier.weight(1f))
                AppSwitch(checked = switchOn, onCheckedChange = { switchOn = it }, modifier = Modifier.semantics { contentDescription = "Preview switch" })
            }
            Spacer(Modifier.height(10.dp))
            AppSlider(value = sliderVal, onValueChange = { sliderVal = it })
            Spacer(Modifier.height(8.dp))
            ProgressBar(sliderVal, tones.accent)
            Spacer(Modifier.height(12.dp))
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(Space.sm)) {
                StatTile("89.2%", "Attendance", Modifier.weight(1f), tone = tones.success)
                StatTile("9.14", "CGPA", Modifier.weight(1f), tone = tones.accentTone)
            }
            Spacer(Modifier.height(12.dp))
            SlideToConfirm(
                label = "Slide to confirm",
                confirmedLabel = "Confirmed! Tap to reset",
                confirmed = confirmed,
                onConfirm = { confirmed = true },
                modifier = if (confirmed) Modifier.clickable(onClickLabel = "Reset", role = Role.Button) { confirmed = false } else Modifier,
            )
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun AxisChipRow(
    title: String,
    options: List<Pair<String, String>>,
    // Null selects nothing (e.g. a custom seed overriding the palette row).
    selectedId: String?,
    onSelect: (String) -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(title, style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurface)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            options.forEach { (id, label) ->
                ChoiceChip(
                    selected = id == selectedId,
                    onClick = { onSelect(id) },
                    label = label,
                    modifier = Modifier.testTag("theme_studio.opt.${title.lowercase().replace(' ', '_')}.$id"),
                )
            }
        }
    }
}

@Composable
private fun ParamSliderRow(
    label: String,
    value: Float,
    range: ClosedFloatingPointRange<Float>,
    valueText: String,
    onChange: (Float) -> Unit,
) {
    Column {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(label, Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Spacer(Modifier.width(8.dp))
            Text(valueText, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        // coerceIn throws on an inverted range and passes NaN through to the
        // slider; pack params can declare either. Normalize both ends.
        val rawLo = minOf(range.start, range.endInclusive)
        val rawHi = maxOf(range.start, range.endInclusive)
        val lo = if (rawLo.isFinite()) rawLo else 0f
        val hi = if (rawHi.isFinite() && rawHi >= lo) rawHi else lo + 1f
        AppSlider(
            value = if (value.isFinite()) value.coerceIn(lo, hi) else lo,
            onValueChange = onChange,
            modifier = Modifier.semantics { contentDescription = label },
            valueRange = lo..hi,
        )
    }
}
