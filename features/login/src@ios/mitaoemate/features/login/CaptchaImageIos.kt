package mitaoemate.features.login

import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.toComposeImageBitmap
import org.jetbrains.skia.Image

internal actual fun decodeCaptchaImage(bytes: ByteArray): ImageBitmap? {
    if (bytes.isEmpty()) return null
    val image = runCatching { Image.makeFromEncoded(bytes) }.getOrNull() ?: return null
    // Dimension cap before the bitmap materialises: a small compressed
    // image must not expand into a huge bitmap (the byte cap lives in
    // Rust; dimensions are ours).
    if (image.width !in 1..MAX_CAPTCHA_IMAGE_WIDTH ||
        image.height !in 1..MAX_CAPTCHA_IMAGE_HEIGHT
    ) {
        image.close()
        return null
    }
    return runCatching { image.toComposeImageBitmap() }.getOrNull()
}
