package mitaoemate.features.wrapped

import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.*
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.*
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import mitaoemate.data.Docs
import kotlin.random.Random
import mitaoemate.data.attempt

private const val WIDTH = 1080
private const val HEIGHT = 1920

internal class Capture(val slide: Slide, val context: SlideContext) {
    val image = CompletableDeferred<ImageBitmap>()
}

internal fun shareFrame(wallpaper: Boolean) = Frame(DESIGN_WIDTH, if (wallpaper) CONTENT_HEIGHT + FOOTER_HEIGHT else CONTENT_HEIGHT)

/**
 * Draws [capture]'s slide off screen into a graphics layer at 1080 × 1920 (a 360 × 564 frame and
 * the footer at density 3, or a 360 × 640 frame for a wallpaper), without the progress bar or
 * buttons, with the first name unless hidden. It takes no space and never shows: the layer is
 * recorded, not drawn.
 */
@Composable
internal fun CaptureBox(capture: Capture) {
    val layer = rememberGraphicsLayer()
    val recorded = remember(capture) { CompletableDeferred<Unit>() }
    Box(
        Modifier
            // Off-screen and never drawn: keep the duplicate slide out of
            // the semantics tree (tags, texts, controls).
            .clearAndSetSemantics { }
            .layout { measurable, _ ->
                val placeable = measurable.measure(Constraints.fixed(WIDTH, HEIGHT))
                layout(0, 0) { placeable.place(0, 0) }
            }
            .drawWithContent {
                // A draw failure in the off-screen copy must fail the capture
                // (the share's toast), not crash the story or hang the await:
                // only the bitmap conversion below was guarded before.
                try {
                    layer.record { this@drawWithContent.drawContent() }
                    recorded.complete(Unit)
                } catch (e: Throwable) {
                    recorded.completeExceptionally(e)
                }
            },
    ) {
        CompositionLocalProvider(LocalDensity provides Density(WIDTH / DESIGN_WIDTH, 1f), LocalFrame provides shareFrame(capture.context.wallpaper)) {
            SlideCanvas(capture.slide, capture.context)
        }
    }
    LaunchedEffect(capture) {
        // A failed capture reaches the share's toast instead of crashing.
        attempt { recorded.await(); layer.toImageBitmap() }
            .onSuccess { capture.image.complete(it) }.onFailure { capture.image.completeExceptionally(it) }
    }
}

/**
 * The staged share file for one export. Story and wallpaper are different
 * images, so they must not share a name: saving/sharing the wallpaper used
 * to overwrite the story card (in Docs, the second save replaced the first).
 */
internal fun wrappedImageName(semester: String, slide: String, wallpaper: Boolean): String {
    // Both parts are sanitized: the name becomes a path under cache/share, so a
    // slide containing "/" must not be able to write outside that root.
    val safeSemester = semester.replace(Regex("[^A-Za-z0-9_-]"), "_")
    val safeSlide = slide.replace(Regex("[^A-Za-z0-9_-]"), "_")
    val full = "wrapped-$safeSemester-$safeSlide${if (wallpaper) "-wallpaper" else ""}.png"
    // A long opaque semester id must not push the staged file past the
    // filesystem's name limit; the hash keeps long names distinct.
    if (full.length <= 120) return full
    val hash = (semester.hashCode().toUInt().toString(16).padStart(8, '0') +
        slide.hashCode().toUInt().toString(16).padStart(8, '0') + if (wallpaper) "w" else "s")
    return full.removeSuffix(".png").take(100) + "-" + hash + ".png"
}

/**
 * The staged file for one share, unique per share. Reusing [wrappedImageName]
 * meant a second share of the same slide overwrote the file a previous
 * receiver still held a read grant for (Android URI grants outlive the
 * chooser), so that receiver could read the new image — e.g. one shared
 * after toggling hide-name/hide-grades — instead of the one it was sent.
 * Saving to Docs keeps the deterministic name, where replacing is intended.
 */
internal fun wrappedShareName(semester: String, slide: String, wallpaper: Boolean): String =
    wrappedImageName(semester, slide, wallpaper).removeSuffix(".png") +
        "-" + Random.nextLong().toULong().toString(16).padStart(16, '0') + ".png"

internal suspend fun saveImage(image: ImageBitmap, semester: String, semesterName: String, slide: String, wallpaper: Boolean, flow: String) {
    val bytes = withContext(Dispatchers.Default) { encodeImagePng(image) }
    check(bytes.isNotEmpty()) { "couldn't encode PNG" }
    val id = wrappedImageName(semester, slide, wallpaper).removeSuffix(".png")
    val label = if (wallpaper) "$slide wallpaper" else slide
    // The Docs display name is shown as-is: control/bidi characters in an ERP
    // semester name could spoof another file's name there (the staged file
    // name above is already sanitized; this one was not).
    val shownSemester = semesterName.ifBlank { semester }
        .filter { it.code >= 0x20 && it.code !in 0x7f..0x9f && it.code != 0x061c && it.code !in 0x200e..0x200f && it.code !in 0x202a..0x202e && it.code !in 0x2066..0x2069 }
        .replace(Regex("\\s+"), " ").trim().ifBlank { "semester" }
    Docs.save("Wrapped $shownSemester $label.png", "image/png", bytes, source = "wrapped", id = id, flow = flow)
}

@Composable
internal fun rememberShareWrappedCard(): suspend (ImageBitmap, String, String, Boolean) -> Unit =
    rememberShareWrappedCardPlatform()

internal expect fun encodeImagePng(image: ImageBitmap): ByteArray

@Composable
internal expect fun rememberShareWrappedCardPlatform(): suspend (ImageBitmap, String, String, Boolean) -> Unit
