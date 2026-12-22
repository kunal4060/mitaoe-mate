package mitaoemate.ui.system

import androidx.compose.runtime.Immutable

const val EXPRESSIVE_ID = "expressive"
const val ATMOSPHERE_NONE = "none"
const val FONT_SANS = "sans"
const val FONT_MONO = "mono"
const val FONT_SERIF = "serif"
const val MOTION_EXPRESSIVE = "expressive"
const val MOTION_FLUID = "fluid"
const val MOTION_SNAPPY = "snappy"
const val MOTION_GENTLE = "gentle"
const val MOTION_REDUCED = "reduced"

@Immutable
data class SavedPreset(
    val id: String,
    val name: String,
    val config: DesignConfig,
)

/**
 * Full mix-and-match visual configuration persisted as versioned JSON in Rust `Settings.designConfig`.
 * Every visual axis references plugin IDs registered in [ThemeRegistry], so adding new theme
 * modules never requires schema or FFI changes.
 */
@Immutable
data class DesignConfig(
    val presetId: String = EXPRESSIVE_ID,
    val surfaceId: String = EXPRESSIVE_ID,
    val controlsId: String = EXPRESSIVE_ID,
    val navBarId: String = EXPRESSIVE_ID,
    val atmosphereId: String = ATMOSPHERE_NONE,
    val paletteId: String? = null,
    val customSeedArgb: Long? = null,
    val fontId: String = FONT_SANS,
    val motionId: String = MOTION_EXPRESSIVE,
    val cornerScale: Float = 1f,
    val borderScale: Float = 1f,
    val shadowScale: Float = 1f,
    val densityScale: Float = 1f,
    val atmosphereIntensity: Float = 0.7f,
    val params: Map<String, Float> = emptyMap(),
    val savedPresets: List<SavedPreset> = emptyList(),
) {
    fun param(key: String, default: Float, min: Float = 0f, max: Float = 1f): Float {
        // coerceIn passes NaN through (every comparison is false), so a NaN stored value,
        // pack default or bound would reach renderers as NaN. Non-finite bounds are just
        // as leaky (±∞ bound + ∓∞ value coerces to ±∞), so bounds fall back to the 0..1
        // token range; a ±∞ value/default still clamps to the finite bound, as before.
        // The bounds resolve exactly as ThemeParam.sanitizedOrNull resolves the
        // slider Theme Studio shows for the same declaration: an inverted,
        // equal, half-non-finite or wholly-past-the-persistence-cap range fell
        // back to 0..1 there but collapsed to a single bound here (min 5,
        // max 3 read back a constant 5), so the slider moved a value the
        // renderer never saw.
        val rawLo = if (min.isFinite()) min else 0f
        val rawHi = if (max.isFinite()) max else 1f
        var lo = (if (rawHi <= rawLo) 0f else rawLo).coerceIn(-MAX_PARAM_ABS, MAX_PARAM_ABS)
        var hi = (if (rawHi <= rawLo) 1f else rawHi).coerceIn(-MAX_PARAM_ABS, MAX_PARAM_ABS)
        if (hi <= lo) {
            lo = 0f
            hi = 1f
        }
        // Look up the sanitized key too: ThemeParam.sanitizedOrNull trims a
        // declared key (" blur " -> "blur") for the slider that stores it, and
        // normalized() stores imported keys sanitized, so a renderer reading
        // its declared key verbatim otherwise never saw the stored value and
        // the slider moved a value nothing rendered.
        val value = (params[key] ?: params[sanitizeId(key, "")])?.takeUnless { it.isNaN() }
            ?: default.takeUnless { it.isNaN() }
            ?: lo
        return value.coerceIn(lo, hi)
    }

    fun withParam(key: String, value: Float): DesignConfig {
        // Cap at the write, not only in normalized(): slider bursts must not grow the
        // map past what persistence keeps, and a NaN/invalid key must not evict the
        // last good value. Existing keys always update; new keys stop at the cap.
        if (!isValidParamKey(key) || value.isNaN()) return this
        if (key !in params && params.size >= MAX_PARAMS) return this
        return copy(params = params + (key to value.coerceIn(-MAX_PARAM_ABS, MAX_PARAM_ABS)))
    }

    fun withoutSaved(): DesignConfig = copy(savedPresets = emptyList())

    fun normalized(): DesignConfig = copy(
        // IDs/names/params can arrive from pasted JSON: bound every persisted string and
        // collection so an import cannot bloat Settings storage. Real pack/param IDs are
        // short (24 params exist across all packs today, all in 0..1), so these caps are
        // generous headroom, not tight fits. IDs/param keys are machine tokens, so they
        // are also charset-capped to [A-Za-z0-9_.-] (every shipped ID/key already is):
        // a 64-char control-char ID otherwise expands 6x as \uXXXX escapes on encode,
        // and a maxed config's encodeShareable() (~28.7k) exceeded MAX_SHAREABLE_CHARS,
        // so the exported theme could never be re-imported. Sanitized, the worst-case
        // shareable encode is ~5.7k, well under the cap.
        presetId = sanitizeId(presetId, EXPRESSIVE_ID),
        surfaceId = sanitizeId(surfaceId, EXPRESSIVE_ID),
        controlsId = sanitizeId(controlsId, EXPRESSIVE_ID),
        navBarId = sanitizeId(navBarId, EXPRESSIVE_ID),
        atmosphereId = sanitizeId(atmosphereId, ATMOSPHERE_NONE),
        paletteId = paletteId?.let { sanitizeId(it, "") }?.takeIf { it.isNotEmpty() },
        // ARGB is 32-bit: mask (not just force alpha) so an imported seed with bits
        // above bit 31 — or a signed Java-style ARGB int — persists as the colour the
        // renderer actually used, instead of round-tripping meaningless high bits.
        customSeedArgb = customSeedArgb?.let { (it and 0xFFFFFFFFL) or 0xFF000000L },
        fontId = sanitizeId(fontId, FONT_SANS),
        motionId = sanitizeId(motionId, MOTION_EXPRESSIVE),
        // NaN must fall back to the default, not clamp: coerceIn passes NaN through, and a
        // persisted NaN encodes as the invalid JSON token `NaN`, so the next decode would
        // discard the whole config. (±∞ still clamps to the bound.)
        cornerScale = cornerScale.orDefault(1f).coerceIn(0f, 1.5f),
        borderScale = borderScale.orDefault(1f).coerceIn(0.5f, 2f), // floor: borders never vanish (boundary contrast)
        shadowScale = shadowScale.orDefault(1f).coerceIn(0f, 2f),
        densityScale = densityScale.orDefault(1f).coerceIn(0.85f, 1.15f),
        atmosphereIntensity = atmosphereIntensity.orDefault(0.7f).coerceIn(0f, 1f),
        params = buildMap {
            for ((k, v) in params) {
                val key = k.trim()
                // Over-long keys drop (not truncate): truncation could merge two
                // distinct keys into one. Sanitizing collisions keep the last value,
                // and the cap counts unique keys: take(MAX_PARAMS) on raw entries let
                // a collision pair eat a slot and drop a later distinct param.
                if (!v.isFinite() || key.length > MAX_ID_CHARS) continue
                val clean = sanitizeId(key, "").takeIf { it.isNotEmpty() } ?: continue
                if (clean in this || size < MAX_PARAMS) {
                    put(clean, v.coerceIn(-MAX_PARAM_ABS, MAX_PARAM_ABS))
                }
            }
        },
        // Saved mixes are appended in save order, so an over-cap list keeps the newest
        // ones — take() here silently dropped the just-saved 13th mix instead.
        // Duplicate (post-sanitize) IDs keep the last entry, matching the save flow's
        // replace-by-id; duplicates would otherwise delete/apply as one in the UI.
        savedPresets = run {
            // Select survivors by sanitized ID first, so a huge crafted list does
            // not pay full config normalization for entries the cap discards.
            val ids: List<String> = savedPresets.map { sanitizeId(it.id, "") }
            // ids.indices is an IntRange, not a List, so asReversed() (List/MutableList
            // receivers only) cannot apply to it directly; materialise it first.
            val keep: List<Int> = ids.indices.toList().asReversed()
                .distinctBy<Int, String> { ids[it] }.asReversed()
                .takeLast(MAX_SAVED_PRESETS)
            keep.map { idx ->
                val preset = savedPresets[idx]
                val id = ids[idx]
                preset.copy(
                    id = id,
                    // Names are human text (unicode kept) but never control/bidi
                    // chars or lone surrogates: those spoof the preset chip or break
                    // the UTF-16 -> Rust string crossing when persisted.
                    name = sanitizeName(preset.name).ifBlank { id.ifBlank { "mix" } },
                    // Strip nested saved first so normalization recurses at most one level.
                    config = preset.config.withoutSaved().normalized(),
                )
            }
        },
    )

    fun encode(): String = encodeConfig(this.normalized(), includeSaved = true)

    fun encodeShareable(): String = encodeConfig(this.normalized(), includeSaved = false)

    companion object {
        const val SCHEMA_VERSION = 1

        // Import/persistence bounds. A real exported theme is well under 1 KB and nests
        // at most root -> params (shareable) or root -> saved[] -> cfg -> params
        // (persisted, depth 5); these caps leave large headroom while keeping a pasted
        // payload from exhausting memory/stack on the main thread or bloating storage.
        //
        // The two caps guard different things and must not be conflated:
        // MAX_SHAREABLE_CHARS bounds untrusted pasted input. MAX_PERSISTED_CHARS bounds
        // our own stored string, so it must stay ABOVE the worst-case encode() of a
        // normalized config — otherwise decode() discards a theme Theme Studio
        // just wrote (root + MAX_SAVED_PRESETS mixes, each maxed on every axis below,
        // encodes to ~73k chars now that IDs/keys are charset-capped). The per-field
        // caps in normalized() are what actually bound storage; this is only a sanity
        // ceiling against a corrupt settings file. Raising MAX_ID_CHARS / MAX_PARAMS /
        // MAX_SAVED_PRESETS requires rechecking this —
        // DesignConfigTest.maxedNormalizedConfigRoundtripsThroughPersistedDecode
        // fails if they outgrow it.
        const val MAX_SHAREABLE_CHARS = 16_384
        const val MAX_PERSISTED_CHARS = 524_288
        const val MAX_JSON_DEPTH = 16

        // Total parsed values. Length/depth caps alone still let a corrupt persisted
        // string like [0,0,0,...] allocate ~260k boxed numbers on the main thread
        // before normalized() discards them. A maxed legit config parses ~1.1k
        // values, so this is ~4x headroom while failing allocation bombs early.
        const val MAX_JSON_NODES = 4_096
        const val MAX_ID_CHARS = 64
        const val MAX_PARAMS = 64
        const val MAX_PARAM_ABS = 1_000f
        const val MAX_SAVED_PRESETS = 12

        val Default = DesignConfig()

        fun decode(raw: String?): DesignConfig {
            if (raw.isNullOrBlank() || raw.length > MAX_PERSISTED_CHARS) return Default
            return runCatching {
                val parsed = JsonParser(raw).parseDocument() as? Map<*, *> ?: return Default
                if (!hasSupportedVersion(parsed)) return Default
                decodeMap(parsed, includeSaved = true).normalized()
            }.getOrDefault(Default)
        }

        fun decodeShareable(raw: String?): DesignConfig? {
            if (raw.isNullOrBlank() || raw.length > MAX_SHAREABLE_CHARS) return null
            return runCatching {
                val parsed = JsonParser(raw).parseDocument() as? Map<*, *> ?: return null
                // A pasted object with no recognised, correctly-typed theme field
                // ({}, {"foo":1}, {"preset":123}) is not a theme: applying it would
                // silently reset every axis to defaults. Partial themes with at
                // least one real field still import, missing axes defaulting.
                if (!hasSupportedVersion(parsed) || !hasThemeField(parsed)) return null
                decodeMap(parsed, includeSaved = false).normalized()
            }.getOrNull()
        }
    }
}

/** Machine-token charset for pack/axis/palette/font/motion IDs and param keys. */
private fun isIdChar(ch: Char): Boolean =
    ch in 'a'..'z' || ch in 'A'..'Z' || ch in '0'..'9' || ch == '_' || ch == '-' || ch == '.'

private fun sanitizeId(raw: String, fallback: String): String =
    raw.trim().filter(::isIdChar).take(DesignConfig.MAX_ID_CHARS).ifEmpty { fallback }

private fun isValidParamKey(key: String): Boolean =
    key.isNotEmpty() && key.length <= DesignConfig.MAX_ID_CHARS && key.all(::isIdChar)

/**
 * True when [id] survives [DesignConfig.normalized] unchanged, so a config can
 * actually select it. Axis/palette IDs that fail this (blank, spaces, non-token
 * chars, over-long) are unreachable: normalized() rewrites the stored ID to a
 * different string, so the chip could never show selected and tapping it
 * silently landed on the fallback renderer (or a colliding sanitized ID).
 */
internal fun isValidDesignId(id: String): Boolean = isValidParamKey(id)

private val BIDI_CONTROLS: Set<Char> =
    // U+2028/U+2029 are line/paragraph separators, not CONTROL category, so
    // they survived while '\n' was dropped: an interior one breaks the preset
    // chip (and its "Delete <name>" label) across lines like a raw newline.
    setOf('\u061C', '\u200E', '\u200F', '\u2028', '\u2029', '\uFEFF') +
        ('\u202A'..'\u202E').toSet() + ('\u2066'..'\u2069').toSet()

/** Human preset name: unicode kept, control/bidi chars and lone surrogates dropped. */
private fun sanitizeName(raw: String): String = buildString {
    var i = 0
    while (i < raw.length && length < DesignConfig.MAX_ID_CHARS) {
        val ch = raw[i]
        when {
            ch.isHighSurrogate() && i + 1 < raw.length && raw[i + 1].isLowSurrogate() -> {
                if (length + 2 <= DesignConfig.MAX_ID_CHARS) append(ch).append(raw[i + 1])
                i += 2
            }
            ch.isSurrogate() -> i++
            // Control + bidi-override/isolate marks only: other FORMAT chars (ZWJ/
            // ZWNJ) are load-bearing in Devanagari names and must survive.
            ch.category == CharCategory.CONTROL || ch in BIDI_CONTROLS -> i++
            else -> {
                append(ch)
                i++
            }
        }
    }
}.trim()

/**
 * Absent `v` is accepted (legacy/hand-written partial themes); a present version must
 * be exactly [DesignConfig.SCHEMA_VERSION], so a future schema is rejected outright
 * instead of being silently misread field-by-field by this build.
 */
private fun hasSupportedVersion(map: Map<*, *>): Boolean =
    !map.containsKey("v") || (map["v"] as? Long) == DesignConfig.SCHEMA_VERSION.toLong()

private fun hasThemeField(map: Map<*, *>): Boolean {
    // A field counts only if it survives normalization: {"preset":"!!!"} or
    // {"params":{"!!!":0.5}} would otherwise apply as an all-defaults reset.
    val stringFields = listOf("preset", "surface", "controls", "navBar", "atmosphere", "palette", "font", "motion")
    if (stringFields.any { (map[it] as? String)?.let { v -> sanitizeId(v, "").isNotEmpty() } == true }) return true
    val numberFields = listOf("corner", "border", "shadow", "density", "atmoInt")
    if (numberFields.any { (map[it] as? Number)?.toDouble()?.isFinite() == true }) return true
    if (map["seed"] is Long) return true
    val params = map["params"] as? Map<*, *> ?: return false
    return params.entries.any { (k, v) ->
        val key = (k as? String)?.trim()
        key != null && key.length <= DesignConfig.MAX_ID_CHARS && sanitizeId(key, "").isNotEmpty() &&
            (v as? Number)?.toDouble()?.isFinite() == true
    }
}

private fun encodeConfig(c: DesignConfig, includeSaved: Boolean): String = buildString {
    append('{')
    append("\"v\":").append(DesignConfig.SCHEMA_VERSION)
    append(",\"preset\":").append(jsonStr(c.presetId))
    append(",\"surface\":").append(jsonStr(c.surfaceId))
    append(",\"controls\":").append(jsonStr(c.controlsId))
    append(",\"navBar\":").append(jsonStr(c.navBarId))
    append(",\"atmosphere\":").append(jsonStr(c.atmosphereId))
    c.paletteId?.let { append(",\"palette\":").append(jsonStr(it)) }
    c.customSeedArgb?.let { append(",\"seed\":").append(it) }
    append(",\"font\":").append(jsonStr(c.fontId))
    append(",\"motion\":").append(jsonStr(c.motionId))
    append(",\"corner\":").append(fmtFloat(c.cornerScale))
    append(",\"border\":").append(fmtFloat(c.borderScale))
    append(",\"shadow\":").append(fmtFloat(c.shadowScale))
    append(",\"density\":").append(fmtFloat(c.densityScale))
    append(",\"atmoInt\":").append(fmtFloat(c.atmosphereIntensity))
    if (c.params.isNotEmpty()) {
        append(",\"params\":{")
        c.params.entries.sortedBy { it.key }.forEachIndexed { idx, (k, v) ->
            if (idx > 0) append(',')
            append(jsonStr(k)).append(':').append(fmtFloat(v))
        }
        append('}')
    }
    if (includeSaved && c.savedPresets.isNotEmpty()) {
        append(",\"saved\":[")
        c.savedPresets.forEachIndexed { idx, p ->
            if (idx > 0) append(',')
            append("{\"id\":").append(jsonStr(p.id))
            append(",\"name\":").append(jsonStr(p.name))
            append(",\"cfg\":").append(encodeConfig(p.config, includeSaved = false))
            append('}')
        }
        append(']')
    }
    append('}')
}

private fun decodeMap(map: Map<*, *>, includeSaved: Boolean): DesignConfig {
    fun str(key: String, fallback: String): String = (map[key] as? String)?.takeIf { it.isNotBlank() } ?: fallback
    fun optStr(key: String): String? = (map[key] as? String)?.takeIf { it.isNotBlank() }
    fun flt(key: String, fallback: Float): Float = (map[key] as? Number)?.toClampedFloat() ?: fallback
    // Seed must be an integer token: a float seed (1e30, 123.9) used to saturate/
    // truncate via Number.toLong() into an unrelated colour instead of being dropped.
    fun optLong(key: String): Long? = map[key] as? Long

    val rawParams = map["params"] as? Map<*, *>
    val params = buildMap {
        rawParams?.forEach { (k, v) ->
            val key = k as? String ?: return@forEach
            val num = (v as? Number)?.toClampedFloat() ?: return@forEach
            put(key, num)
        }
    }
    val saved = if (!includeSaved) emptyList() else {
        (map["saved"] as? List<*>)?.mapNotNull { entry ->
            val obj = entry as? Map<*, *> ?: return@mapNotNull null
            val id = obj["id"] as? String ?: return@mapNotNull null
            val name = obj["name"] as? String ?: return@mapNotNull null
            val cfgMap = obj["cfg"] as? Map<*, *> ?: return@mapNotNull null
            // Same version gate as the root: a nested cfg stamped with a future
            // schema must not be silently misread field-by-field either.
            if (!hasSupportedVersion(cfgMap)) return@mapNotNull null
            SavedPreset(id, name, decodeMap(cfgMap, includeSaved = false))
        }.orEmpty()
    }
    return DesignConfig(
        presetId = str("preset", EXPRESSIVE_ID),
        surfaceId = str("surface", EXPRESSIVE_ID),
        controlsId = str("controls", EXPRESSIVE_ID),
        navBarId = str("navBar", EXPRESSIVE_ID),
        atmosphereId = str("atmosphere", ATMOSPHERE_NONE),
        paletteId = optStr("palette"),
        customSeedArgb = optLong("seed"),
        fontId = str("font", FONT_SANS),
        motionId = str("motion", MOTION_EXPRESSIVE),
        cornerScale = flt("corner", 1f),
        borderScale = flt("border", 1f),
        shadowScale = flt("shadow", 1f),
        densityScale = flt("density", 1f),
        atmosphereIntensity = flt("atmoInt", 0.7f),
        params = params,
        savedPresets = saved,
    )
}

private fun Float.orDefault(fallback: Float): Float = if (isNaN()) fallback else this

/**
 * A finite JSON number as a Float, clamped instead of overflowing: `1e308` is a
 * finite Double but `toFloat()` makes it Infinity, which the finite check then
 * dropped — so `{"corner":1e308}` counted as a theme field in hasThemeField yet
 * imported as the default, and a huge param vanished instead of clamping to
 * MAX_PARAM_ABS like `1e30` does. Non-finite (e.g. `1e999`) still drops.
 */
private fun Number.toClampedFloat(): Float? {
    val d = toDouble()
    return if (d.isFinite()) {
        d.coerceIn(-Float.MAX_VALUE.toDouble(), Float.MAX_VALUE.toDouble()).toFloat()
    } else {
        null
    }
}

private fun fmtFloat(v: Float): String {
    val rounded = kotlin.math.round(v * 1000.0) / 1000.0
    return if (rounded % 1.0 == 0.0) rounded.toLong().toString() else rounded.toString()
}

private fun jsonStr(s: String): String = buildString(s.length + 2) {
    append('"')
    var i = 0
    while (i < s.length) {
        val ch = s[i]
        when {
            ch == '\\' -> append("\\\\")
            ch == '"' -> append("\\\"")
            ch == '\n' -> append("\\n")
            ch == '\r' -> append("\\r")
            ch == '\t' -> append("\\t")
            ch.code < 0x20 -> append("\\u${ch.code.toString(16).padStart(4, '0')}")
            // A lone surrogate emitted raw is invalid UTF-16 for the Rust/FFI string
            // crossing; escaped, it round-trips through decode() exactly.
            ch.isHighSurrogate() && (i + 1 >= s.length || !s[i + 1].isLowSurrogate()) ->
                append("\\u${ch.code.toString(16).padStart(4, '0')}")
            ch.isLowSurrogate() && (i == 0 || !s[i - 1].isHighSurrogate()) ->
                append("\\u${ch.code.toString(16).padStart(4, '0')}")
            else -> append(ch)
        }
        i++
    }
    append('"')
}

/**
 * Minimal pure-Kotlin RFC 8259 JSON parser so `DesignConfig` unit tests run without Android stubs.
 * Callers cap input length before constructing this; nesting depth is capped here so a payload
 * like `[[[[...` fails with [IllegalStateException] instead of overflowing the stack, and
 * [parseDocument] rejects any non-whitespace trailing garbage after the top-level value.
 */
private class JsonParser(private val src: String) {
    private var i = 0
    private var nodes = 0

    fun parseDocument(): Any? {
        val value = parseValue(depth = 0)
        skipWs()
        if (i != src.length) error("trailing characters after JSON value")
        return value
    }

    private fun parseValue(depth: Int): Any? {
        if (depth > DesignConfig.MAX_JSON_DEPTH) error("JSON nested too deeply")
        if (++nodes > DesignConfig.MAX_JSON_NODES) error("JSON has too many values")
        skipWs()
        if (i >= src.length) return null
        return when (src[i]) {
            '{' -> parseObject(depth)
            '[' -> parseArray(depth)
            '"' -> parseString()
            't' -> expect("true", true)
            'f' -> expect("false", false)
            'n' -> expect("null", null)
            else -> parseNumber()
        }
    }

    private fun parseObject(depth: Int): Map<String, Any?> {
        i++
        val map = LinkedHashMap<String, Any?>()
        skipWs()
        if (i < src.length && src[i] == '}') {
            i++
            return map
        }
        while (i < src.length) {
            skipWs()
            val key = parseString()
            skipWs()
            if (i >= src.length || src[i] != ':') error("expected :")
            i++
            map[key] = parseValue(depth + 1)
            skipWs()
            when {
                i < src.length && src[i] == ',' -> i++
                i < src.length && src[i] == '}' -> {
                    i++
                    return map
                }
                else -> error("expected , or }")
            }
        }
        error("unterminated object")
    }

    private fun parseArray(depth: Int): List<Any?> {
        i++
        val list = ArrayList<Any?>()
        skipWs()
        if (i < src.length && src[i] == ']') {
            i++
            return list
        }
        while (i < src.length) {
            list.add(parseValue(depth + 1))
            skipWs()
            when {
                i < src.length && src[i] == ',' -> i++
                i < src.length && src[i] == ']' -> {
                    i++
                    return list
                }
                else -> error("expected , or ]")
            }
        }
        error("unterminated array")
    }

    private fun parseString(): String {
        if (i >= src.length || src[i] != '"') error("expected string")
        i++
        val sb = StringBuilder()
        while (i < src.length) {
            val ch = src[i++]
            when (ch) {
                '"' -> return sb.toString()
                '\\' -> {
                    if (i >= src.length) error("bad escape")
                    when (val esc = src[i++]) {
                        '"', '\\', '/' -> sb.append(esc)
                        'b' -> sb.append('\b')
                        'f' -> sb.append('\u000C')
                        'n' -> sb.append('\n')
                        'r' -> sb.append('\r')
                        't' -> sb.append('\t')
                        'u' -> {
                            if (i + 4 > src.length) error("bad unicode escape")
                            val hex = src.substring(i, i + 4)
                            i += 4
                            // toIntOrNull(16) accepts a sign, so "\u+123" and
                            // "\u-001" parsed as chars; RFC 8259 allows hex only.
                            if (hex.any { it !in '0'..'9' && it !in 'a'..'f' && it !in 'A'..'F' }) {
                                error("bad unicode escape")
                            }
                            sb.append(hex.toInt(16).toChar())
                        }
                        else -> error("bad escape $esc")
                    }
                }
                // RFC 8259: control chars must be escaped, never raw in a string.
                else -> if (ch.code < 0x20) error("raw control character in string") else sb.append(ch)
            }
        }
        error("unterminated string")
    }

    private fun parseNumber(): Number {
        // Strict RFC 8259 grammar: -?(0|[1-9]\d*)(\.\d+)?([eE][+-]?\d+)?. The old
        // scan accepted "-", "01", "1." and "1e" up to the token conversion throwing,
        // which discarded the whole config instead of just the malformed field.
        val start = i
        if (i < src.length && src[i] == '-') i++
        when {
            i < src.length && src[i] == '0' -> i++
            i < src.length && src[i] in '1'..'9' -> while (i < src.length && src[i] in '0'..'9') i++
            else -> error("bad number")
        }
        // ASCII digits only, as in the \u escape check above: Char.isDigit() also
        // accepts e.g. Arabic-Indic digits, which the scan consumed and the token
        // conversion then threw on, discarding the whole config for one field.
        var isFloat = false
        if (i < src.length && src[i] == '.') {
            isFloat = true
            i++
            if (i >= src.length || src[i] !in '0'..'9') error("bad number")
            while (i < src.length && src[i] in '0'..'9') i++
        }
        if (i < src.length && (src[i] == 'e' || src[i] == 'E')) {
            isFloat = true
            i++
            if (i < src.length && (src[i] == '+' || src[i] == '-')) i++
            if (i >= src.length || src[i] !in '0'..'9') error("bad number")
            while (i < src.length && src[i] in '0'..'9') i++
        }
        val token = src.substring(start, i)
        if (isFloat) return token.toDouble()
        // An integer past Long range degrades to Double so field-level checks drop/
        // clamp it (seed, params) instead of rejecting the entire theme.
        return token.toLongOrNull() ?: token.toDouble()
    }

    private fun <T> expect(lit: String, value: T): T {
        if (!src.startsWith(lit, i)) error("expected $lit")
        i += lit.length
        return value
    }

    private fun skipWs() {
        // RFC 8259 whitespace is exactly these four; Char.isWhitespace also
        // accepts unicode spaces (U+2000..U+200A, U+3000), VT/FF, U+2028/U+2029.
        while (i < src.length && (src[i] == ' ' || src[i] == '\t' || src[i] == '\n' || src[i] == '\r')) i++
    }
}
