package mitaoemate.features.wrapped

import android.content.Context
import android.graphics.Bitmap
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.platform.LocalContext
import java.io.ByteArrayOutputStream
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import mitaoemate.platform.Platform

internal actual fun encodeImagePng(image: ImageBitmap): ByteArray = ByteArrayOutputStream().use { out ->
    // compress reports failure by returning false, not throwing: an unchecked
    // failure saved/shared an empty or truncated PNG as if it had worked.
    check(image.asAndroidBitmap().compress(Bitmap.CompressFormat.PNG, 100, out)) { "couldn't encode PNG" }
    out.toByteArray().also { check(it.isNotEmpty()) { "couldn't encode PNG" } }
}

@Composable
internal actual fun rememberShareWrappedCardPlatform(): suspend (ImageBitmap, String, String, Boolean) -> Unit {
    val context = LocalContext.current
    return remember(context) {
        { image, semester, slide, wallpaper -> shareImageAndroid(context, image, semester, slide, wallpaper) }
    }
}

private suspend fun shareImageAndroid(context: Context, image: ImageBitmap, semester: String, slide: String, wallpaper: Boolean) {
    val file = withContext(Dispatchers.IO) {
        val dir = File(context.cacheDir, "share")
        // mkdirs reports failure by returning false: unchecked, the write
        // below failed later with a bare file-not-found instead.
        check(dir.isDirectory || dir.mkdirs()) { "couldn't stage share" }
        // Unique staging names (see wrappedShareName) accumulate; prune day-old
        // wrapped shares so the cache does not grow with every share. Recent
        // files stay: a receiver may still hold a grant for them.
        val cutoff = System.currentTimeMillis() - 24 * 60 * 60 * 1000L
        dir.listFiles()?.forEach {
            // Regular files only, as iOS: delete() on a directory removes it
            // (when empty), and a staged share is never a directory.
            if (it.isFile && it.name.startsWith("wrapped-") && it.name.endsWith(".png") && it.lastModified() < cutoff) it.delete()
        }
        dir.resolve(wrappedShareName(semester, slide, wallpaper))
            .also { it.writeBytes(encodeImagePng(image)) }
    }
    // Through Platform.actions, not a hand-built chooser: it grants read on
    // exactly this staged file (FileProvider + clip), falls back to a
    // NEW_TASK start when no activity is hosting, and reports failure —
    // a refused/failed share must reach the toast, not log as shared.
    check(Platform.actions.shareFile(file.path, "image/png", "Share")) { "share refused" }
}
