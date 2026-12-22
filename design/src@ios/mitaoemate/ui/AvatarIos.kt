@file:OptIn(ExperimentalForeignApi::class, BetaInteropApi::class, ExperimentalEncodingApi::class)

package mitaoemate.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.toComposeImageBitmap
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlin.io.encoding.Base64
import kotlin.io.encoding.ExperimentalEncodingApi
import kotlin.math.roundToInt
import kotlinx.cinterop.BetaInteropApi
import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.cinterop.addressOf
import kotlinx.cinterop.readBytes
import kotlinx.cinterop.useContents
import kotlinx.cinterop.usePinned
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import mitaoemate.platform.PlatformLock
import mitaoemate.platform.withPlatformLock
import platform.CoreGraphics.CGRectMake
import platform.CoreGraphics.CGSizeMake
import platform.Foundation.NSData
import platform.Foundation.NSFileHandle
import platform.Foundation.NSFileManager
import platform.Foundation.NSFileType
import platform.Foundation.NSFileTypeRegular
import platform.Foundation.NSItemProvider
import platform.Foundation.dataWithBytes
import platform.PhotosUI.PHPickerConfiguration
import platform.PhotosUI.PHPickerFilter
import platform.PhotosUI.PHPickerResult
import platform.PhotosUI.PHPickerViewController
import platform.PhotosUI.PHPickerViewControllerDelegateProtocol
import platform.UIKit.UIGraphicsImageRenderer
import platform.UIKit.UIGraphicsImageRendererFormat
import platform.UIKit.UIImage
import platform.darwin.NSObject
import mitaoemate.platform.fileExists
import mitaoemate.platform.filesDirPath
import mitaoemate.platform.nowMs
import mitaoemate.platform.topViewController
import mitaoemate.platform.writeFileBytes

/**
 * Bounded decode: cap the encoded size, check the header dimensions, then draw
 * downscaled to [AvatarPhoto.MAX_DECODE_SIDE] a side — the same bound Android's
 * sampled decode gives. Rejecting anything larger (the old behaviour) also blanked
 * guide images, which are legitimately wider than the 256px saved avatar; drawing
 * through UIImage additionally reads HEIC and applies EXIF orientation, as the
 * picker/ERP paths below already did.
 */
internal actual fun decodeImageFile(path: String): ImageBitmap? {
    // Resolve a relative name under Documents once: the raw path is relative
    // to the process cwd, so a relative name failed even though the file
    // sits in Documents where the saver minted it.
    val resolved = if (path.startsWith("/")) path else filesDirPath()?.let { "$it/$path" } ?: return null
    return readCappedFileBytes(resolved)?.let { bytes ->
        runCatching { boundedBitmap(bytes.toData()) }.getOrNull()
    }
}

/**
 * At most [AvatarPhoto.MAX_SOURCE_BYTES] from [path], or null if it holds more.
 * The old size-check-then-readFileBytes still allocated the whole file when it
 * grew or was swapped between the check and the read, before the post-read cap
 * could reject it; reading cap+1 through a handle bounds the allocation itself.
 * Regular files only: a directory/FIFO at the path must fail, not throw or block.
 */
private fun readCappedFileBytes(path: String): ByteArray? {
    val type = NSFileManager.defaultManager.attributesOfItemAtPath(path, error = null)?.get(NSFileType)
    if (type != NSFileTypeRegular) return null
    val handle = NSFileHandle.fileHandleForReadingAtPath(path) ?: return null
    try {
        // Loop to cap+1 or EOF: readDataOfLength may return fewer bytes than
        // asked for without being at EOF, and a single short read silently
        // truncated the image into a decode failure (or a wrong "not an
        // image") for a file that was fine.
        val limit = AvatarPhoto.MAX_SOURCE_BYTES + 1
        val chunks = mutableListOf<ByteArray>()
        var total = 0
        while (total < limit) {
            val data = handle.readDataOfLength((limit - total).toULong())
            if (data.length == 0uL) break
            val chunk = data.bytes?.readBytes(data.length.toInt()) ?: return null
            chunks += chunk
            total += chunk.size
        }
        if (total > AvatarPhoto.MAX_SOURCE_BYTES) return null
        return when (chunks.size) {
            0 -> ByteArray(0)
            1 -> chunks[0]
            else -> ByteArray(total).also { out ->
                var at = 0
                for (chunk in chunks) {
                    chunk.copyInto(out, at)
                    at += chunk.size
                }
            }
        }
    } finally {
        runCatching { handle.closeFile() }
    }
}

private fun boundedBitmap(photo: NSData): ImageBitmap? {
    val image = UIImage.imageWithData(photo) ?: return null
    // UIImage decodes lazily, so size comes from the header; check it before drawing.
    val (width, height) = image.size.useContents { width * image.scale to height * image.scale }
    if (!(width > 0.0 && height > 0.0) || width * height > MAX_SOURCE_PIXELS) return null
    val factor = minOf(1.0, AvatarPhoto.MAX_DECODE_SIDE / maxOf(width, height))
    val targetWidth = maxOf(1, (width * factor).roundToInt())
    val targetHeight = maxOf(1, (height * factor).roundToInt())
    val png = renderPng(targetWidth.toDouble(), targetHeight.toDouble()) {
        image.drawInRect(CGRectMake(0.0, 0.0, targetWidth.toDouble(), targetHeight.toDouble()))
    } ?: return null
    return org.jetbrains.skia.Image.makeFromEncoded(png).toComposeImageBitmap()
}

/** The system's picker shows the library from its own process, so it needs no photo permission. */
@Composable
internal actual fun rememberAvatarPicker(onPick: (saveAvatar: (suspend (Long) -> Unit)?) -> Unit): () -> Unit {
    val latest = rememberUpdatedState(onPick)
    // One presentation until it finishes, as on Android: a fast double-tap
    // presented a second picker over the first (topViewController follows the
    // presented chain), and its pick/cancel then landed over the first save.
    val presented = remember { mutableStateOf(false) }
    // Remembered, since the picker holds its delegate weakly.
    val delegate = remember {
        PickerDelegate(
            onPicked = { provider ->
                latest.value(provider?.let { { token -> saveAvatar(imageData(it), token) } })
            },
            // Only once dismissal finishes: clearing on pick let a fast retap
            // present a second picker from a controller still dismissing the
            // first, which UIKit drops or stacks over the first save.
            onDismissed = { presented.value = false },
        )
    }
    return {
        val top = topViewController()
        // A picker torn down without its delegate firing (the presenting
        // controller dismissed under it, e.g. sign-out) never cleared
        // presented, and every later tap was silently swallowed until this
        // composition left. If no picker is actually up, the flag is stale.
        // Mid-presentation/dismissal the picker is in the presenting chain
        // (possibly under another modal), so a live picker still blocks a
        // second one; only a chain with no picker in it proves it stale.
        var chain = top
        var pickerUp = false
        while (chain != null && !pickerUp) {
            pickerUp = chain is PHPickerViewController
            chain = chain.presentingViewController
        }
        if (presented.value && !pickerUp) presented.value = false
        if (!presented.value) {
            if (top == null || top.isBeingDismissed || top.isBeingPresented || top.presentedViewController != null) {
                // Nothing stable to present from: report "none picked" rather
                // than silently swallowing the tap (or wedging presented=true
                // on a presentation UIKit never made, with no delegate call
                // ever coming to clear it), so the caller logs the cancellation.
                latest.value(null)
            } else {
                presented.value = true
                val picker = PHPickerViewController(PHPickerConfiguration().apply { filter = PHPickerFilter.imagesFilter })
                picker.delegate = delegate
                top.presentViewController(picker, animated = true, completion = null)
            }
        }
    }
}

@Composable
internal actual fun rememberSaveErpAvatar(): suspend (String, Long) -> Unit = { base64, token ->
    // ERP's photo is server-supplied: cap it before and after base64 decoding.
    if (base64.length > AvatarPhoto.MAX_SOURCE_BASE64_CHARS) error("photo too large")
    // ERP's base64 may be wrapped in lines, which Mime skips. Decoded off the
    // caller's (main) thread, as on Android: ~16MB of base64 froze the tap.
    val bytes = withContext(Dispatchers.IO) {
        Base64.Mime.withPadding(Base64.PaddingOption.PRESENT_OPTIONAL).decode(base64)
    }
    if (bytes.size > AvatarPhoto.MAX_SOURCE_BYTES) error("photo too large")
    saveAvatar(bytes.toData(), token)
}

private val avatarSaveLock = PlatformLock()

private class PickerDelegate(
    private val onPicked: (NSItemProvider?) -> Unit,
    private val onDismissed: () -> Unit,
) : NSObject(), PHPickerViewControllerDelegateProtocol {
    override fun picker(picker: PHPickerViewController, didFinishPicking: List<*>) {
        picker.dismissViewControllerAnimated(true) { onDismissed() }
        onPicked((didFinishPicking.firstOrNull() as? PHPickerResult)?.itemProvider)
    }
}

private suspend fun imageData(provider: NSItemProvider): NSData = suspendCancellableCoroutine { waiting ->
    // File representation, not data: loadDataRepresentation handed the whole
    // picked file to this process as one NSData before saveAvatar's size cap
    // could reject it, so a huge TIFF/RAW pick could OOM the app on the way to
    // a "couldn't use that photo" toast. The temporary file is only readable
    // inside this callback, so size-check and read it here.
    val progress = provider.loadFileRepresentationForTypeIdentifier("public.image") { url, _ ->
        // The provider may still call back after cancellation (or twice); resuming
        // a settled continuation throws inside its callback.
        if (waiting.isActive) {
            // Capped read, not size-check-then-read: the allocation itself is
            // bounded even if the temporary file grows between check and read.
            val bytes = url?.path?.let { readCappedFileBytes(it) }
            if (bytes != null) waiting.resume(bytes.toData())
            else waiting.resumeWithException(IllegalStateException("not an image"))
        }
    }
    waiting.invokeOnCancellation { progress.cancel() }
}

/** Crops the photo to a square PNG in Documents and saves its name: the folder's own path changes with app updates. */
internal suspend fun saveAvatar(photo: NSData, token: Long) {
    // The picked photo arrives as one NSData (unlike Android's streamed
    // decode): cap it before squarePng makes further copies of it.
    if (photo.length > AvatarPhoto.MAX_SOURCE_BYTES.toULong()) error("photo too large")
    // NonCancellable, as on Android: leaving mid-save lost the pick and orphaned the minted file.
    val name = withContext(NonCancellable + Dispatchers.IO) {
        // Two saves in the same millisecond must not overwrite each other.
        // The name shape is a contract (`avatar-<millis>.png`, mirrored in
        // Rust's is_avatar_name), so claim the next free millis instead of
        // adding a UUID the sweep would no longer recognise.
        // Claim and write under one lock: the exists-check alone raced —
        // two saves on the IO pool could both see the same millis free and
        // write the same file, and the stale one's commit-delete then
        // deletes the file the newer commit points at.
        withPlatformLock(avatarSaveLock) {
            var millis = nowMs()
            var attempts = 0
            while (fileExists("avatar-$millis.png")) {
                check(++attempts <= 1_000) { "can't save the photo" }
                millis++
            }
            "avatar-$millis.png".also { writeFileBytes(it, squarePng(photo)) }
        }
    }
    AvatarPhoto.commitPath(name, token)
}

/**
 * Pixel ceiling for a source photo: covers 48MP phone photos, but drawing a larger
 * claimed image into a small renderer can allocate width*height*4 bytes, so a
 * decompression bomb (tiny file, huge dimensions) is rejected before the draw.
 */
private const val MAX_SOURCE_PIXELS = 64_000_000.0

/** UIImage, not Skia, since it also reads HEIC and turns photos the right way up. */
internal fun squarePng(photo: NSData): ByteArray {
    // UIImage decodes lazily, so size comes from the header; check it before drawing.
    val image = UIImage.imageWithData(photo) ?: error("not an image")
    val (width, height) = image.size.useContents { width to height }
    // A zero/NaN size would make the fill factor infinite and silently save a
    // blank avatar instead of failing as "not an image".
    if (!(width > 0.0 && height > 0.0)) error("not an image")
    val pixels = width * height * image.scale * image.scale
    if (pixels > MAX_SOURCE_PIXELS) error("photo too large")
    val side = AvatarPhoto.SIZE.toDouble()
    return renderPng(side, side) {
        val fill = side / minOf(width, height)
        val (w, h) = width * fill to height * fill
        image.drawInRect(CGRectMake((side - w) / 2, (side - h) / 2, w, h))
    } ?: error("not an image")
}

/** [draw] rendered at exactly [width]x[height] pixels (scale 1) as PNG bytes, or null if the render produced none. */
private fun renderPng(width: Double, height: Double, draw: () -> Unit): ByteArray? {
    val format = UIGraphicsImageRendererFormat().apply { scale = 1.0 }
    val png = UIGraphicsImageRenderer(CGSizeMake(width, height), format).PNGDataWithActions { draw() }
    val bytes = png.bytes ?: return null
    return bytes.readBytes(png.length.toInt())
}

internal fun ByteArray.toData(): NSData = if (isEmpty()) NSData() else usePinned { NSData.dataWithBytes(it.addressOf(0), size.toULong()) }
