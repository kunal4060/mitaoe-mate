package mitaoemate.ui

import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import mitaoemate.ui.system.ATMOSPHERE_NONE
import mitaoemate.ui.system.AtmosphereRenderer
import mitaoemate.ui.system.DesignConfig
import mitaoemate.ui.system.DesignPreset
import mitaoemate.ui.system.EXPRESSIVE_ID
import mitaoemate.ui.system.FONT_MONO
import mitaoemate.ui.system.MOTION_FLUID
import mitaoemate.ui.system.SavedPreset
import mitaoemate.ui.system.StyleShapes
import mitaoemate.ui.system.SurfaceRenderer
import mitaoemate.ui.system.SurfaceRole
import mitaoemate.ui.system.ThemePack
import mitaoemate.ui.system.ThemePalette
import mitaoemate.ui.system.ThemeParam
import mitaoemate.ui.system.ThemeRegistry
import mitaoemate.ui.system.resolveDesign
import mitaoemate.ui.system.sanitizedOrNull
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

class DesignConfigTest {
    @Test
    fun roundtripPreservesAllAxesAndParamsAndSavedPresets() {
        val custom = DesignConfig(
            presetId = "liquid_glass",
            surfaceId = "retro_pixel",
            controlsId = "liquid_glass",
            navBarId = "holiday_bar",
            atmosphereId = "holiday_snow",
            paletteId = "winter_gala",
            customSeedArgb = 0xFF10B981L,
            fontId = FONT_MONO,
            motionId = MOTION_FLUID,
            cornerScale = 0.75f,
            borderScale = 1.5f,
            shadowScale = 1.25f,
            densityScale = 0.92f,
            atmosphereIntensity = 0.85f,
            params = mapOf("glass.blur" to 0.65f, "glass.refraction" to 0.8f, "holiday.wind" to 0.4f),
            savedPresets = listOf(
                SavedPreset(
                    id = "my_mix",
                    name = "Winter \"Glass\"",
                    config = DesignConfig(presetId = "holiday", navBarId = "liquid_glass"),
                ),
            ),
        )
        val encoded = custom.encode()
        val decoded = DesignConfig.decode(encoded)
        assertEquals(custom.normalized(), decoded)
    }

    @Test
    fun corruptOrBlankInputFallsBackToDefault() {
        assertEquals(DesignConfig.Default, DesignConfig.decode(null))
        assertEquals(DesignConfig.Default, DesignConfig.decode(""))
        assertEquals(DesignConfig.Default, DesignConfig.decode("{not json"))
        assertNull(DesignConfig.decodeShareable("bad"))
    }

    @Test
    fun importRejectsOversizedDeeplyNestedAndTrailingGarbage() {
        val valid = DesignConfig(presetId = "liquid_glass").encodeShareable()
        // Trailing whitespace is fine; anything else after the value is not.
        assertEquals("liquid_glass", DesignConfig.decodeShareable("$valid \n\t")?.presetId)
        assertNull(DesignConfig.decodeShareable("$valid garbage"))
        assertNull(DesignConfig.decodeShareable("$valid{}"))
        assertEquals(DesignConfig.Default, DesignConfig.decode("$valid garbage"))
        // Length cap applies even to otherwise-valid JSON padded with whitespace.
        assertNull(DesignConfig.decodeShareable(valid + " ".repeat(DesignConfig.MAX_SHAREABLE_CHARS)))
        assertEquals(
            DesignConfig.Default,
            DesignConfig.decode(valid + " ".repeat(DesignConfig.MAX_PERSISTED_CHARS)),
        )
        // Deep nesting must fail cleanly, not overflow the stack.
        val nestedArray = "{\"x\":" + "[".repeat(1_000) + "]".repeat(1_000) + "}"
        val nestedObject = "{\"x\":" + "{\"x\":".repeat(1_000) + "1" + "}".repeat(1_000) + "}"
        assertNull(DesignConfig.decodeShareable(nestedArray))
        assertNull(DesignConfig.decodeShareable(nestedObject))
        assertEquals(DesignConfig.Default, DesignConfig.decode(nestedArray))
    }

    @Test
    fun importBoundsPersistedParamsAndIds() {
        val params = (0 until 200).joinToString(",") { "\"p$it\":1e30" } +
            ",\"" + "k".repeat(500) + "\":0.5"
        val json = "{\"preset\":\"" + "a".repeat(500) + "\",\"params\":{" + params + "}}"
        val decoded = assertNotNull(DesignConfig.decodeShareable(json))
        assertEquals(DesignConfig.MAX_ID_CHARS, decoded.presetId.length)
        assertEquals(DesignConfig.MAX_PARAMS, decoded.params.size)
        assertTrue(decoded.params.keys.all { it.length <= DesignConfig.MAX_ID_CHARS })
        assertTrue(decoded.params.values.all { it.isFinite() && it in (-DesignConfig.MAX_PARAM_ABS)..DesignConfig.MAX_PARAM_ABS })
        // Re-encoding the sanitized config stays small enough to persist/share again.
        assertTrue(decoded.encodeShareable().length <= DesignConfig.MAX_SHAREABLE_CHARS)
    }

    @Test
    fun nanScalesNormalizeToDefaultsAndStayEncodable() {
        val raw = DesignConfig(
            cornerScale = Float.NaN,
            borderScale = Float.NaN,
            shadowScale = Float.NaN,
            densityScale = Float.NaN,
            atmosphereIntensity = Float.NaN,
            params = mapOf("glass.blur" to Float.NaN),
        ).normalized()
        assertEquals(1f, raw.cornerScale)
        assertEquals(1f, raw.borderScale)
        assertEquals(1f, raw.shadowScale)
        assertEquals(1f, raw.densityScale)
        assertEquals(0.7f, raw.atmosphereIntensity)
        assertTrue(raw.params.isEmpty())
        // A persisted NaN would encode as invalid JSON and lose the whole config on decode.
        assertEquals(raw, DesignConfig.decode(raw.encode()))
        // param() likewise never hands NaN to a renderer.
        assertEquals(0.55f, DesignConfig(params = mapOf("k" to Float.NaN)).param("k", 0.55f))
        assertEquals(0f, DesignConfig().param("k", Float.NaN))
    }

    @Test
    fun infiniteScalesClampAndInfiniteParamsDrop() {
        // Companion to the NaN case: +-Infinity must clamp to the bound (not fall
        // back, not persist as the invalid JSON token Infinity), and non-finite
        // params are dropped rather than handed to a renderer.
        val raw = DesignConfig(
            cornerScale = Float.POSITIVE_INFINITY,
            borderScale = Float.NEGATIVE_INFINITY,
            shadowScale = Float.POSITIVE_INFINITY,
            densityScale = Float.NEGATIVE_INFINITY,
            atmosphereIntensity = Float.POSITIVE_INFINITY,
            params = mapOf("a" to Float.POSITIVE_INFINITY, "b" to Float.NEGATIVE_INFINITY, "c" to 0.5f),
        ).normalized()
        assertEquals(1.5f, raw.cornerScale)
        assertEquals(0.5f, raw.borderScale)
        assertEquals(2f, raw.shadowScale)
        assertEquals(0.85f, raw.densityScale)
        assertEquals(1f, raw.atmosphereIntensity)
        assertEquals(mapOf("c" to 0.5f), raw.params)
        assertEquals(raw, DesignConfig.decode(raw.encode()))
    }

    @Test
    fun maxedNormalizedConfigRoundtripsThroughPersistedDecode() {
        // Regression: the per-field caps compose. Root + 12 saved mixes, each maxed
        // on every axis, encode far beyond the old 65,536-char persisted cap, so
        // decode() returned Default and the just-saved theme + mixes silently
        // vanished despite the "Saved" toast. decode(encode(normalized)) must
        // roundtrip for ANY normalized config, so the persisted cap sits above
        // this worst case (~73k chars); the 16,384 import cap is unchanged, and a
        // maxed shareable encode must stay under it so exports always re-import.
        val maxId = "a".repeat(DesignConfig.MAX_ID_CHARS)
        val maxedParams = (0 until DesignConfig.MAX_PARAMS).associate { i ->
            // Distinct 64-char token keys.
            "${'a' + i / 26}${'a' + i % 26}" + "k".repeat(DesignConfig.MAX_ID_CHARS - 2) to -999.999f
        }
        val maxed = DesignConfig(
            presetId = maxId,
            surfaceId = maxId,
            controlsId = maxId,
            navBarId = maxId,
            atmosphereId = maxId,
            paletteId = maxId,
            customSeedArgb = Long.MIN_VALUE,
            fontId = maxId,
            motionId = maxId,
            cornerScale = 1.499f,
            borderScale = 1.999f,
            shadowScale = 1.999f,
            densityScale = 1.149f,
            atmosphereIntensity = 0.999f,
            params = maxedParams,
        )
        val normalized = maxed.copy(
            // Distinct max-length IDs: identical IDs dedupe to one saved mix in
            // normalized(), which silently shrank this fixture to ~11k chars and
            // broke the >65,536 assertion below instead of proving the cap.
            savedPresets = List(DesignConfig.MAX_SAVED_PRESETS) { idx ->
                SavedPreset(
                    id = maxId.dropLast(2) + ('a' + idx / 26) + ('a' + idx % 26),
                    name = maxId,
                    config = maxed,
                )
            },
        ).normalized()
        assertEquals(DesignConfig.MAX_SAVED_PRESETS, normalized.savedPresets.size)
        val encoded = normalized.encode()
        assertTrue(encoded.length > 65_536, "maxed encode should exceed the old cap: ${encoded.length}")
        assertTrue(
            encoded.length <= DesignConfig.MAX_PERSISTED_CHARS,
            "maxed encode ${encoded.length} exceeds persisted cap ${DesignConfig.MAX_PERSISTED_CHARS}",
        )
        assertEquals(normalized, DesignConfig.decode(encoded))
        val shareable = normalized.encodeShareable()
        assertTrue(
            shareable.length <= DesignConfig.MAX_SHAREABLE_CHARS,
            "maxed shareable encode ${shareable.length} exceeds import cap",
        )
        assertEquals(normalized.withoutSaved(), DesignConfig.decodeShareable(shareable))
    }

    @Test
    fun overCapSavedPresetsKeepTheNewest() {
        val saved = (1..DesignConfig.MAX_SAVED_PRESETS + 1).map {
            SavedPreset(id = "mix_$it", name = "Mix $it", config = DesignConfig())
        }
        val normalized = DesignConfig(savedPresets = saved).normalized()
        assertEquals(DesignConfig.MAX_SAVED_PRESETS, normalized.savedPresets.size)
        assertEquals("mix_2", normalized.savedPresets.first().id)
        assertEquals("mix_${DesignConfig.MAX_SAVED_PRESETS + 1}", normalized.savedPresets.last().id)
    }

    @Test
    fun outOfRangeValuesClampOnNormalize() {
        val raw = DesignConfig(
            presetId = "",
            atmosphereId = "",
            cornerScale = 99f,
            borderScale = -5f,
            shadowScale = 50f,
            densityScale = 0.1f,
            atmosphereIntensity = 4f,
        ).normalized()
        assertEquals(EXPRESSIVE_ID, raw.presetId)
        assertEquals(ATMOSPHERE_NONE, raw.atmosphereId)
        assertEquals(1.5f, raw.cornerScale)
        assertEquals(0.5f, raw.borderScale)
        assertEquals(2f, raw.shadowScale)
        assertEquals(0.85f, raw.densityScale)
        assertEquals(1f, raw.atmosphereIntensity)
    }

    @Test
    fun importRejectsNonThemeFutureVersionAndMalformedNumbers() {
        // No recognised field: applying these would silently reset every axis.
        assertNull(DesignConfig.decodeShareable("{}"))
        assertNull(DesignConfig.decodeShareable("{\"foo\":1}"))
        assertNull(DesignConfig.decodeShareable("{\"preset\":123}"))
        assertNull(DesignConfig.decodeShareable("{\"v\":1}"))
        // Partial themes and absent version (legacy/hand-written) still import.
        assertEquals("liquid_glass", DesignConfig.decodeShareable("{\"preset\":\"liquid_glass\"}")?.presetId)
        // A present version must be exactly the supported schema.
        assertNull(DesignConfig.decodeShareable("{\"v\":2,\"preset\":\"liquid_glass\"}"))
        assertNull(DesignConfig.decodeShareable("{\"v\":1.0,\"preset\":\"liquid_glass\"}"))
        assertEquals(DesignConfig.Default, DesignConfig.decode("{\"v\":99,\"preset\":\"liquid_glass\"}"))
        // Strict JSON numbers / strings, not lenient scans.
        assertNull(DesignConfig.decodeShareable("{\"corner\":01}"))
        assertNull(DesignConfig.decodeShareable("{\"corner\":1.}"))
        assertNull(DesignConfig.decodeShareable("{\"corner\":1e}"))
        assertNull(DesignConfig.decodeShareable("{\"preset\":\"a\u0001b\"}"))
        // An integer past Long range degrades to a clamped param, not a lost theme;
        // a float seed is dropped instead of saturating into an unrelated colour.
        val huge = assertNotNull(
            DesignConfig.decodeShareable("{\"seed\":1e30,\"params\":{\"p\":99999999999999999999}}"),
        )
        assertNull(huge.customSeedArgb)
        assertEquals(DesignConfig.MAX_PARAM_ABS, huge.params["p"])
    }

    @Test
    fun importNodeCapStopsAllocationBombs() {
        val bomb = "{\"preset\":\"x\",\"junk\":[" + "0,".repeat(20_000) + "0]}"
        assertEquals(DesignConfig.Default, DesignConfig.decode(bomb))
        val shareableBomb = "{\"preset\":\"x\",\"junk\":[" + "0,".repeat(5_000) + "0]}"
        assertNull(DesignConfig.decodeShareable(shareableBomb))
    }

    @Test
    fun normalizedSanitizesIdsKeysNamesAndSeed() {
        val raw = DesignConfig(
            presetId = " liquid_glass ",
            surfaceId = "retro\u0001pixel!",
            paletteId = "!!!",
            customSeedArgb = 0x1_FF10B981L,
            params = mapOf(" glass.blur " to 0.5f, "bad key!" to 0.5f, "ok" to Float.POSITIVE_INFINITY),
            savedPresets = listOf(
                SavedPreset(id = "my mix", name = "Win\u2028ter\u202E\u0007 \u2029\uD800Glass", config = DesignConfig()),
            ),
        ).normalized()
        assertEquals("liquid_glass", raw.presetId)
        assertEquals("retropixel", raw.surfaceId)
        assertNull(raw.paletteId)
        assertEquals(0xFF10B981L, raw.customSeedArgb)
        assertEquals(mapOf("glass.blur" to 0.5f, "badkey" to 0.5f), raw.params)
        assertEquals("mymix", raw.savedPresets.single().id)
        assertEquals("Winter Glass", raw.savedPresets.single().name)
        assertEquals(raw, DesignConfig.decode(raw.encode()))
    }

    @Test
    fun paramBoundsAndWithParamAreCapped() {
        assertEquals(1f, DesignConfig(params = mapOf("k" to Float.POSITIVE_INFINITY)).param("k", 0f))
        assertEquals(
            0f,
            DesignConfig().param("k", Float.NEGATIVE_INFINITY, Float.NEGATIVE_INFINITY, Float.POSITIVE_INFINITY),
        )
        assertEquals(1f, DesignConfig().param("k", Float.POSITIVE_INFINITY, Float.NaN, Float.NaN))
        val full = DesignConfig(params = (0 until DesignConfig.MAX_PARAMS).associate { "p$it" to 0.5f })
        assertEquals(full, full.withParam("one.more", 0.5f))
        assertEquals(0.9f, full.withParam("p0", 0.9f).params["p0"])
        assertEquals(full, full.withParam("p0", Float.NaN))
        assertEquals(full, full.withParam("bad key", 0.5f))
        assertEquals(DesignConfig.MAX_PARAM_ABS, DesignConfig().withParam("k", Float.POSITIVE_INFINITY).params["k"])
    }

    @Test
    fun emptyRegistryFallsBackAndParamsSanitize() {
        val empty = ThemeRegistry(emptyList())
        assertEquals(EXPRESSIVE_ID, empty.preset("anything").id)
        assertEquals(EXPRESSIVE_ID, empty.surface("anything").id)
        assertEquals(EXPRESSIVE_ID, empty.controls("anything").id)
        assertEquals(EXPRESSIVE_ID, empty.navBar("anything").id)
        assertNull(empty.atmosphere("anything"))
        assertTrue(empty.activeParams(DesignConfig.Default).isEmpty())
        assertNull(ThemeParam("bad key", "Bad", 0.5f).sanitizedOrNull())
        val fixed = assertNotNull(
            ThemeParam("ok.key", "", Float.NaN, Float.NaN, Float.NEGATIVE_INFINITY).sanitizedOrNull(),
        )
        assertEquals(0f, fixed.min)
        assertEquals(1f, fixed.max)
        assertEquals(0f, fixed.default)
        assertEquals("ok.key", fixed.label)
        // A declared range wider than persistence stores (±MAX_PARAM_ABS via
        // withParam) clamps, so the slider cannot travel where the saved
        // value can never follow; label/unit are bounded for the slider row.
        val wide = assertNotNull(
            ThemeParam("wide", "x".repeat(200), 5e29f, -1e30f, 1e30f, "u".repeat(50)).sanitizedOrNull(),
        )
        assertEquals(-DesignConfig.MAX_PARAM_ABS, wide.min)
        assertEquals(DesignConfig.MAX_PARAM_ABS, wide.max)
        assertEquals(DesignConfig.MAX_PARAM_ABS, wide.default)
        assertEquals(64, wide.label.length)
        assertEquals(16, wide.unit.length)
    }

    @Test
    fun styleShapesScaleIsCapped() {
        assertEquals(14.dp, StyleShapes(Float.NaN).cornerRadius(14.dp))
        // ±∞ clamps to the bound like normalized() cornerScale, not to 1.
        assertEquals(21.dp, StyleShapes(Float.POSITIVE_INFINITY).cornerRadius(14.dp))
        assertEquals(0.dp, StyleShapes(Float.NEGATIVE_INFINITY).cornerRadius(14.dp))
        assertEquals(0.dp, StyleShapes(-2f).cornerRadius(14.dp))
        // A non-finite base must not pass NaN/Infinity through coerceAtLeast.
        assertEquals(0.dp, StyleShapes(1f).cornerRadius(Float.NaN.dp))
        assertEquals(0.dp, StyleShapes(1f).cornerRadius(Float.POSITIVE_INFINITY.dp))
        val resolved = resolveDesign(DesignConfig.Default, ThemeRegistry(emptyList()), FontFamily.Default)
        assertEquals(0.dp, resolved.dp(Float.NaN.dp))
        assertEquals(16.dp, resolved.dp(16.dp))
        // A manually constructed ResolvedDesign bypasses normalized(): ±∞
        // density clamps to 1.15/0.85 there too, NaN alone falls back to 1.
        assertEquals(115.dp, resolved.copy(config = DesignConfig(densityScale = Float.POSITIVE_INFINITY)).dp(100.dp))
        assertEquals(85.dp, resolved.copy(config = DesignConfig(densityScale = Float.NEGATIVE_INFINITY)).dp(100.dp))
        assertEquals(100.dp, resolved.copy(config = DesignConfig(densityScale = Float.NaN)).dp(100.dp))
    }

    @Test
    fun importHugeFiniteNumbersClampInsteadOfDropping() {
        // 1e308 is a finite Double but overflows Float: it used to drop to the
        // default/vanish, even though hasThemeField counted it as a theme field.
        val decoded = assertNotNull(
            DesignConfig.decodeShareable("{\"corner\":1e308,\"params\":{\"p\":1e308,\"q\":-1e308}}"),
        )
        assertEquals(1.5f, decoded.cornerScale)
        assertEquals(DesignConfig.MAX_PARAM_ABS, decoded.params["p"])
        assertEquals(-DesignConfig.MAX_PARAM_ABS, decoded.params["q"])
        assertNotNull(DesignConfig.decodeShareable("{\"corner\":1e308}"))
        // Past Double range is non-finite and still not a theme on its own.
        assertNull(DesignConfig.decodeShareable("{\"corner\":1e999}"))
    }

    @Test
    fun importRejectsSignedUnicodeEscapesAndNonJsonWhitespace() {
        // toIntOrNull(16) accepts a sign; RFC 8259 \u escapes are hex only.
        assertNull(DesignConfig.decodeShareable("{\"preset\":\"a\\u+123b\"}"))
        assertNull(DesignConfig.decodeShareable("{\"preset\":\"a\\u-001b\"}"))
        assertEquals("ab", DesignConfig.decodeShareable("{\"preset\":\"a\\u0062\"}")?.presetId)
        // Only space/tab/LF/CR are JSON whitespace, not unicode spaces or VT.
        assertNull(DesignConfig.decodeShareable("{\"preset\":\u2003\"x\"}"))
        assertNull(DesignConfig.decodeShareable("{\"preset\":\u000B\"x\"}"))
    }

    @Test
    fun normalizedParamCapCountsUniqueKeys() {
        // "a b" and "ab" sanitize to the same key; the collision must not eat a
        // cap slot and drop the 64th distinct param.
        val params = linkedMapOf("a b" to 0.1f, "ab" to 0.2f)
        for (i in 2..DesignConfig.MAX_PARAMS) params["p$i"] = 0.5f
        val normalized = DesignConfig(params = params).normalized()
        assertEquals(DesignConfig.MAX_PARAMS, normalized.params.size)
        assertEquals(0.2f, normalized.params["ab"])
        assertEquals(0.5f, normalized.params["p${DesignConfig.MAX_PARAMS}"])
    }

    @Test
    fun registryDedupesPresetsAndDropsReservedIds() {
        fun preset(label: String) = DesignPreset(
            id = "dup",
            label = label,
            tagline = "",
            config = DesignConfig.Default,
            previewPrimary = Color.Black,
            previewSurface = Color.White,
            previewAccent = Color.Black,
        )
        fun palette(id: String) = ThemePalette(id, id, Color.Black, Color.Black, Color.White) { _, _ ->
            error("not resolved in this test")
        }
        val noneAtmosphere = object : AtmosphereRenderer {
            override val id = ATMOSPHERE_NONE
            override val label = "None"

            @Composable
            override fun Overlay(modifier: Modifier, intensity: Float) = Unit
        }
        val registry = ThemeRegistry(
            listOf(
                object : ThemePack {
                    override val id = "pack_a"
                    override val preset = preset("First")
                    override val atmospheres = listOf(noneAtmosphere)
                    override val palettes = listOf(palette(""), palette("real"))
                },
                object : ThemePack {
                    override val id = "pack_b"
                    override val preset = preset("Second")
                },
            ),
        )
        assertEquals(listOf("First"), registry.presets.map { it.label })
        assertTrue(registry.atmospheres.isEmpty())
        assertEquals(listOf("real"), registry.palettes.map { it.id })
    }

    @Test
    fun registryDropsAxisIdsNormalizedWouldRewrite() {
        // "a b" stores as "ab", a 65-char ID truncates: neither chip could ever
        // show selected, and tapping "a b" would select the colliding "ab".
        fun palette(id: String) = ThemePalette(id, id, Color.Black, Color.Black, Color.White) { _, _ ->
            error("not resolved in this test")
        }
        fun atmosphere(id: String) = object : AtmosphereRenderer {
            override val id = id
            override val label = id

            @Composable
            override fun Overlay(modifier: Modifier, intensity: Float) = Unit
        }
        val registry = ThemeRegistry(
            listOf(
                object : ThemePack {
                    override val id = "pack_a"
                    override val atmospheres = listOf(
                        atmosphere("a b"),
                        atmosphere("ab"),
                        atmosphere("x".repeat(DesignConfig.MAX_ID_CHARS + 1)),
                    )
                    override val palettes = listOf(palette("my palette"), palette("real"))
                },
            ),
        )
        assertEquals(listOf("ab"), registry.atmospheres.map { it.id })
        assertEquals(listOf("real"), registry.palettes.map { it.id })
        assertNull(registry.palette("my palette"))
        // Presets take the same filter: "a b" and its sanitized form "ab"
        // must not both show as cards for one stored presetId.
        fun preset(id: String) = DesignPreset(
            id = id,
            label = id,
            tagline = "",
            config = DesignConfig.Default,
            previewPrimary = Color.Black,
            previewSurface = Color.White,
            previewAccent = Color.Black,
        )
        val presetRegistry = ThemeRegistry(
            listOf(
                object : ThemePack {
                    override val id = "pack_b"
                    override val preset = preset("a b")
                },
                object : ThemePack {
                    override val id = "pack_c"
                    override val preset = preset("ab")
                },
            ),
        )
        assertEquals(listOf("ab"), presetRegistry.presets.map { it.id })
    }

    @Test
    fun invertedParamRangeFallsBackToTokenRange() {
        // Documented fallback, previously collapsed to a degenerate 5..5 slider.
        val inverted = assertNotNull(ThemeParam("k", "K", 0.5f, min = 5f, max = 3f).sanitizedOrNull())
        assertEquals(0f, inverted.min)
        assertEquals(1f, inverted.max)
        assertEquals(0.5f, inverted.default)
        val halfFinite = assertNotNull(ThemeParam("k", "K", 0.5f, min = 2f, max = Float.NaN).sanitizedOrNull())
        assertEquals(0f, halfFinite.min)
        assertEquals(1f, halfFinite.max)
        // Equal ranges are the same degenerate slider as inverted ones, and
        // clamping a range wholly past ±MAX_PARAM_ABS manufactures one.
        val equal = assertNotNull(ThemeParam("k", "K", 5f, min = 5f, max = 5f).sanitizedOrNull())
        assertEquals(0f, equal.min)
        assertEquals(1f, equal.max)
        assertEquals(1f, equal.default)
        val pastCap = assertNotNull(ThemeParam("k", "K", 2500f, min = 2000f, max = 3000f).sanitizedOrNull())
        assertEquals(0f, pastCap.min)
        assertEquals(1f, pastCap.max)
        // The default clamps into the fallback range too, not just the bounds:
        // an unclamped 2500 default would sit outside its own 0..1 slider.
        assertEquals(1f, pastCap.default)
        val belowCap = assertNotNull(ThemeParam("k", "K", -2500f, min = -3000f, max = -2000f).sanitizedOrNull())
        assertEquals(0f, belowCap.min)
        assertEquals(1f, belowCap.max)
        assertEquals(0f, belowCap.default)
        // The renderer-side read resolves the same declaration the same way:
        // param() used to collapse these to a constant bound (5, 2, 2000),
        // so the studio slider moved a value the renderer never saw.
        val stored = DesignConfig(params = mapOf("k" to 0.25f))
        assertEquals(0.25f, stored.param("k", 0.5f, min = 5f, max = 3f))
        assertEquals(0.25f, stored.param("k", 0.5f, min = 2f, max = Float.NaN))
        assertEquals(0.25f, stored.param("k", 0.5f, min = 2000f, max = 3000f))
        assertEquals(1f, DesignConfig().param("k", 5f, min = 5f, max = 5f))
    }

    @Test
    fun activeParamsRespectStoredParamCap() {
        // An imported theme can fill every param slot with keys no active pack
        // declares; withParam then refuses new keys, so offering those sliders
        // would show controls that snap back dead. Stored keys stay offered,
        // new keys get only the free slots.
        val surface = object : SurfaceRenderer {
            override val id = "fake_surface"
            override val label = "Fake"
            override val params = listOf(
                ThemeParam("new.a", "A", 0.5f),
                ThemeParam("new.b", "B", 0.5f),
                ThemeParam("kept", "Kept", 0.5f),
            )

            @Composable
            override fun Container(
                role: SurfaceRole,
                modifier: Modifier,
                shape: Shape,
                fill: Color,
                borderColor: Color?,
                onClick: (() -> Unit)?,
                padding: PaddingValues,
                content: @Composable BoxScope.() -> Unit,
            ) = Unit
        }
        val registry = ThemeRegistry(
            listOf(
                object : ThemePack {
                    override val id = "fake_pack"
                    override val surfaces = listOf(surface)
                },
            ),
        )
        val junk = (0 until DesignConfig.MAX_PARAMS - 1).associate { "junk$it" to 0.5f }
        val full = DesignConfig(surfaceId = "fake_surface", params = junk + ("kept" to 0.5f))
        assertEquals(listOf("kept"), registry.activeParams(full).map { it.key })
        val oneFree = DesignConfig(surfaceId = "fake_surface", params = junk)
        assertEquals(listOf("new.a"), registry.activeParams(oneFree).map { it.key })
        val empty = DesignConfig(surfaceId = "fake_surface")
        assertEquals(listOf("new.a", "new.b", "kept"), registry.activeParams(empty).map { it.key })
    }
}
