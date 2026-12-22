package mitaoemate.features.wrapped

import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asSkiaBitmap
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.withContext
import org.jetbrains.skia.EncodedImageFormat
import org.jetbrains.skia.Image
import platform.Foundation.NSCachesDirectory
import platform.Foundation.NSDate
import platform.Foundation.NSFileManager
import platform.Foundation.NSFileModificationDate
import platform.Foundation.NSFileType
import platform.Foundation.NSFileTypeRegular
import platform.Foundation.NSSearchPathForDirectoriesInDomains
import platform.Foundation.NSUserDomainMask
import platform.Foundation.timeIntervalSince1970
import mitaoemate.platform.Platform
import mitaoemate.platform.writeFileBytes

internal actual fun encodeImagePng(image: ImageBitmap): ByteArray {
    // Skia Image/Data hold native memory until closed; leaking both on every
    // share/save grew native heap for the process life.
    val skia = Image.makeFromBitmap(image.asSkiaBitmap())
    try {
        val data = skia.encodeToData(EncodedImageFormat.PNG) ?: error("couldn't encode PNG")
        try {
            return data.bytes.also { check(it.isNotEmpty()) { "couldn't encode PNG" } }
        } finally {
            data.close()
        }
    } finally {
        skia.close()
    }
}

@Composable
internal actual fun rememberShareWrappedCardPlatform(): suspend (ImageBitmap, String, String, Boolean) -> Unit = remember {
    { image, semester, slide, wallpaper ->
        val caches = NSSearchPathForDirectoriesInDomains(NSCachesDirectory, NSUserDomainMask, true).firstOrNull() as? String
            ?: error("no caches directory")
        val dir = "$caches/share"
        val path = "$dir/${wrappedShareName(semester, slide, wallpaper)}"
        withContext(Dispatchers.IO) {
            // Unique staging names (see wrappedShareName) accumulate; prune
            // day-old wrapped shares as Android does, or Caches/share grows
            // by a full-size PNG on every share until the OS purges it.
            // Recent files stay: a receiver may still be reading them.
            val cutoff = NSDate().timeIntervalSince1970 - 24 * 60 * 60
            val files = NSFileManager.defaultManager
            files.contentsOfDirectoryAtPath(dir, error = null).orEmpty()
                .filterIsInstance<String>()
                .filter { it.startsWith("wrapped-") && it.endsWith(".png") }
                .forEach { name ->
                    val about = files.attributesOfItemAtPath("$dir/$name", error = null)
                    val modified = (about?.get(NSFileModificationDate) as? NSDate)?.timeIntervalSince1970
                    // Regular files only: removeItemAtPath on a directory deletes it recursively.
                    if (about?.get(NSFileType) == NSFileTypeRegular && modified != null && modified < cutoff) {
                        files.removeItemAtPath("$dir/$name", error = null)
                    }
                }
            writeFileBytes(path, encodeImagePng(image))
        }
        // shareFile reports refusal by returning false; unchecked, a refused
        // share logged as shared and showed no sheet and no error.
        check(Platform.actions.shareFile(path, "image/png", "MITAOE Wrapped")) { "share refused" }
    }
}
