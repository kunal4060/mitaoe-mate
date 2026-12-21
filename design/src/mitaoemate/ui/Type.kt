package mitaoemate.ui

import androidx.compose.material3.Typography
import androidx.compose.runtime.*
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.*
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.unit.*
import kotlin.math.exp

/**
 * The app font at [size] sp with Inter's "dynamic metrics" tracking, so headings sit tight and
 * captions keep a little air; [height] is a multiple of the size, centred.
 * shortcut: the tracking curve is Inter's, not retuned for Google Sans Flex; retune if small labels look cramped.
 */
private fun tracked(
    size: Float,
    height: Float,
    family: FontFamily,
    weight: FontWeight? = null,
    complexScript: Boolean = false,
): TextStyle {
    // Devanagari (hi/mr): negative tracking breaks the shirorekha join and the Latin line
    // heights clip matras above/below the baseline, so tracking goes to zero and small
    // styles get extra leading. Latin keeps Inter's dynamic tracking unchanged.
    val em = if (complexScript) 0f else -0.0223f + 0.185f * exp(-0.1745f * size)
    val leading = if (complexScript && size <= 20f) height * 1.18f else height
    return TextStyle(
        fontFamily = family,
        fontSize = size.sp,
        fontWeight = weight,
        lineHeight = leading.em,
        letterSpacing = (em * size).sp,
        lineHeightStyle = LineHeightStyle(LineHeightStyle.Alignment.Center, LineHeightStyle.Trim.None),
    )
}

internal fun appTypography(f: FontFamily, complexScript: Boolean = false): Typography {
    fun t(size: Float, height: Float, weight: Int) = tracked(size, height, f, FontWeight(weight), complexScript)
    return Typography(
        displayLarge = t(48f, 1.15f, 600), displayMedium = t(36f, 1.2f, 600), displaySmall = t(30f, 1.2f, 600),
        headlineLarge = t(30f, 1.25f, 600), headlineMedium = t(26f, 1.25f, 600), headlineSmall = t(22f, 1.3f, 600),
        titleLarge = t(20f, 1.35f, 600), titleMedium = t(18f, 1.4f, 500), titleSmall = t(16f, 1.4f, 500),
        bodyLarge = t(16f, 1.5f, 400), bodyMedium = t(14f, 1.45f, 400), bodySmall = t(12f, 1.35f, 400),
        labelLarge = t(14f, 1.4f, 500), labelMedium = t(12f, 1.35f, 500), labelSmall = t(11f, 1.3f, 500),
        displayLargeEmphasized = t(48f, 1.15f, 800), displayMediumEmphasized = t(36f, 1.2f, 800),
        displaySmallEmphasized = t(30f, 1.2f, 800), headlineLargeEmphasized = t(30f, 1.25f, 700),
        headlineMediumEmphasized = t(26f, 1.25f, 700), headlineSmallEmphasized = t(22f, 1.3f, 700),
        titleLargeEmphasized = t(20f, 1.35f, 700), titleMediumEmphasized = t(18f, 1.4f, 700),
        titleSmallEmphasized = t(16f, 1.4f, 600), bodyLargeEmphasized = t(16f, 1.5f, 600),
        bodyMediumEmphasized = t(14f, 1.45f, 600), bodySmallEmphasized = t(12f, 1.35f, 600),
        labelLargeEmphasized = t(14f, 1.4f, 700), labelMediumEmphasized = t(12f, 1.35f, 700),
        labelSmallEmphasized = t(11f, 1.3f, 700),
    )
}

@Immutable
class AppType(private val family: FontFamily = FontFamily.Default, complexScript: Boolean = false) {
    val xs: TextStyle = tracked(14f, 1.25f, family, complexScript = complexScript)
    val sm: TextStyle = tracked(16f, 1.5f, family, complexScript = complexScript)
    val md: TextStyle = tracked(18f, 1.75f, family, complexScript = complexScript)
    val lg: TextStyle = tracked(20f, 1.75f, family, complexScript = complexScript)
    val xl: TextStyle = tracked(22f, 2f, family, complexScript = complexScript)
}

val Typography.labelMediumSemiBold: TextStyle get() = labelMedium.copy(fontWeight = FontWeight.SemiBold)

val Typography.labelSmallSemiBold: TextStyle get() = labelSmall.copy(fontWeight = FontWeight.SemiBold)
