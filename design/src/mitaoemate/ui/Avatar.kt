package mitaoemate.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.size
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import mitaoemate.ui.system.BadgeRole

@Composable
fun Avatar(
    letters: String,
    size: Dp,
    modifier: Modifier = Modifier,
    shape: Shape? = null,
    style: TextStyle = MaterialTheme.typography.titleSmall,
) {
    val photo by rememberAvatarBitmap()
    // A NaN/∞ size crashes layout (Skeleton/ProgressBar guard theirs the same way).
    val safeSize = if (size.value.isFinite()) size.coerceAtLeast(0.dp) else 0.dp
    val scheme = MaterialTheme.colorScheme
    val resolvedShape = shape ?: AppTheme.design.surface.badgeShape(BadgeRole.Avatar)
    ThemeBadge(
        role = BadgeRole.Avatar,
        fill = scheme.primaryContainer,
        // An explicit shape must clip the whole badge, not just the photo: otherwise the
        // initials state keeps the theme's badge shape and the avatar changes outline
        // when a photo is set or removed.
        modifier = modifier.size(safeSize)
            .then(if (shape != null) Modifier.clip(resolvedShape) else Modifier)
            .testTag(if (photo != null) "avatar.photo" else "avatar.initial"),
    ) {
        val image = photo
        if (image != null) Image(image, null, Modifier.size(safeSize).clip(resolvedShape), contentScale = ContentScale.Crop)
        else Text(letters.ifBlank { "•" }, style = style, color = scheme.onPrimaryContainer, maxLines = 1, softWrap = false)
    }
}

/**
 * The first visible character of [name] for an initials avatar, uppercased.
 * Taking `firstOrNull()` alone splits a surrogate pair (an emoji or a
 * supplementary-plane letter renders as a broken glyph) and drops combining
 * marks (a Devanagari name loses its vowel sign), so the whole first code
 * point plus its trailing combining marks is kept. An Indic conjunct is one
 * glyph too: a virama/linker joins the next consonant (श्री, क्ष), as does a
 * ZWJ after a linker; a regional-indicator pair is one flag and an emoji
 * skin-tone modifier belongs to its base. Blank input yields "".
 */
fun avatarInitial(name: String?): String {
    // Format controls go too (bidi overrides, zero-width space, BOM), and
    // C0/C1 controls trim() leaves behind: a name starting with one rendered
    // an invisible or reordered initial.
    // Whitespace joins the strip set: a control/combining mark before a
    // space ("\u202E Kunal") otherwise left the space as the "initial".
    val trimmed = name?.trim()?.trimStart {
        it.isWhitespace() || it.category in COMBINING_CATEGORIES ||
            it.category == CharCategory.FORMAT || it.category == CharCategory.CONTROL
    }.orEmpty()
    if (trimmed.isEmpty()) return ""
    fun codePointAt(i: Int): Int =
        if (trimmed[i].isHighSurrogate() && i + 1 < trimmed.length && trimmed[i + 1].isLowSurrogate()) {
            0x10000 + ((trimmed[i].code - 0xD800) shl 10) + (trimmed[i + 1].code - 0xDC00)
        } else {
            trimmed[i].code
        }
    fun codePointLength(i: Int): Int =
        if (trimmed[i].isHighSurrogate() && i + 1 < trimmed.length && trimmed[i + 1].isLowSurrogate()) 2 else 1
    // A linker joins a following consonant, never whatever punctuation or
    // space a malformed name puts after it (`क्.` is not a conjunct with `.`).
    fun isLetterAt(i: Int): Boolean =
        codePointLength(i) == 1 && trimmed[i].category in LETTER_CATEGORIES
    var end = codePointLength(0)
    var previous = codePointAt(0)
    // A flag is two regional indicators; one alone renders as a boxed letter.
    if (previous in 0x1F1E6..0x1F1FF && end < trimmed.length && codePointAt(end) in 0x1F1E6..0x1F1FF) {
        end += codePointLength(end)
        return trimmed.substring(0, end).uppercase()
    }
    while (end < trimmed.length) {
        val cp = codePointAt(end)
        val length = codePointLength(end)
        when {
            // ZWJ joins the next consonant only after a linker (क्‍ष); an emoji
            // ZWJ sequence (a family) would overflow the badge, so it stops at
            // the first emoji instead of taking the whole sequence.
            cp == 0x200D && previous in LINKER_CODE_POINTS &&
                end + length < trimmed.length && isLetterAt(end + length) -> {
                end += length
                previous = codePointAt(end)
                end += codePointLength(end)
            }
            cp in 0x1F3FB..0x1F3FF || cp in 0xE0100..0xE01EF || cp in 0xE0020..0xE007F -> {
                previous = cp
                end += length
            }
            length == 1 && trimmed[end].category in COMBINING_CATEGORIES -> {
                previous = cp
                end += length
                // The linker pulls the following consonant into the same glyph.
                if (cp in LINKER_CODE_POINTS && end < trimmed.length && isLetterAt(end)) {
                    previous = codePointAt(end)
                    end += codePointLength(end)
                }
            }
            else -> break
        }
    }
    return trimmed.substring(0, end).uppercase()
}

private val LETTER_CATEGORIES = setOf(
    CharCategory.UPPERCASE_LETTER,
    CharCategory.LOWERCASE_LETTER,
    CharCategory.TITLECASE_LETTER,
    CharCategory.MODIFIER_LETTER,
    CharCategory.OTHER_LETTER,
)

private val COMBINING_CATEGORIES = setOf(
    CharCategory.NON_SPACING_MARK,
    CharCategory.COMBINING_SPACING_MARK,
    CharCategory.ENCLOSING_MARK,
)

// Virama/linker code points of the Indic scripts (and Myanmar/Khmer), which
// join the next consonant into one conjunct glyph.
private val LINKER_CODE_POINTS = setOf(
    0x094D, 0x09CD, 0x0A4D, 0x0ACD, 0x0B4D, 0x0BCD, 0x0C4D, 0x0CCD, 0x0D4D,
    0x0DCA, 0x1039, 0x17D2, 0xA98B, 0xA9C0, 0xAAF6,
)
