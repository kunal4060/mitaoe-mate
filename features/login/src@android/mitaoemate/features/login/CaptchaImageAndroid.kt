package mitaoemate.features.login

import android.graphics.BitmapFactory
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap

internal actual fun decodeCaptchaImage(bytes: ByteArray): ImageBitmap? {
    if (bytes.isEmpty()) return null
    // Bounds first: a small compressed image must not expand into a
    // huge bitmap (the byte cap lives in Rust; dimensions are ours).
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
    if (bounds.outWidth !in 1..MAX_CAPTCHA_IMAGE_WIDTH ||
        bounds.outHeight !in 1..MAX_CAPTCHA_IMAGE_HEIGHT
    ) {
        return null
    }
    return runCatching {
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.asImageBitmap()
    }.getOrNull()
}
