package mitaoemate.ui

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.ImageDecoder
import android.graphics.Matrix
import android.media.ExifInterface
import android.net.Uri
import android.os.Build
import android.provider.OpenableColumns
import android.util.Base64
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import java.io.ByteArrayInputStream
import java.io.File
import kotlin.math.min
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.withContext

/**
 * Bounded decode: read the header first, then decode downsampled to
 * [AvatarPhoto.MAX_DECODE_SIDE]. The saved avatar is 256px, but a replaced/corrupt
 * file must not decode full-size into the cached bitmap. Null on any failure, as on
 * iOS: callers treat null as "no image", an exception would escape into composition.
 */
internal actual fun decodeImageFile(path: String): ImageBitmap? = runCatching {
    // Encoded-size cap first, as on iOS: a replaced/corrupt oversized file
    // must not be streamed through the decoder before it is rejected.
    if (File(path).length() > AvatarPhoto.MAX_SOURCE_BYTES) return@runCatching null
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeFile(path, bounds)
    if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return@runCatching null
    val options = BitmapFactory.Options().apply {
        inSampleSize = AvatarPhoto.decodeSampleSize(bounds.outWidth, bounds.outHeight)
    }
    // BitmapFactory ignores EXIF orientation (ImageDecoder and iOS's UIImage apply
    // it), so a guide photo carrying a rotation tag would show sideways here only.
    val orientation = runCatching {
        ExifInterface(path).getAttributeInt(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL)
    }.getOrDefault(ExifInterface.ORIENTATION_NORMAL)
    BitmapFactory.decodeFile(path, options)?.oriented(orientation)?.asImageBitmap()
}.getOrNull()

private suspend fun AvatarPhoto.pick(context: Context, uri: Uri, token: Long) = saveAvatar(context, token) {
    // Encoded-size cap first, as on iOS and the ERP path: the target size bounds
    // the bitmap, but a huge picked file (a giant TIFF/RAW) was still streamed
    // through the codec before any rejection. Unknown size (no column, query
    // refused) falls through to the bounded decode below.
    val pickedBytes = runCatching {
        context.contentResolver.query(uri, arrayOf(OpenableColumns.SIZE), null, null, null)?.use { cursor ->
            if (cursor.moveToFirst() && !cursor.isNull(0)) cursor.getLong(0) else null
        }
    }.getOrNull()
    if (pickedBytes != null && pickedBytes > AvatarPhoto.MAX_SOURCE_BYTES) error("photo too large")
    // minSdk 28, so ImageDecoder always exists; its target size bounds the decode
    // itself (no full-size bitmap first), for both sides — see decodeTargetSize.
    // ImageDecoder applies EXIF orientation, unlike the BitmapFactory paths below.
    ImageDecoder.decodeBitmap(ImageDecoder.createSource(context.contentResolver, uri)) { decoder, info, _ ->
        AvatarPhoto.decodeTargetSize(info.size.width, info.size.height)?.let { (width, height) ->
            decoder.setTargetSize(width, height)
        }
        decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
    }
}

private suspend fun AvatarPhoto.use(context: Context, bytes: ByteArray, token: Long) = saveAvatar(context, token) {
    // ERP's photo is server-supplied: cap the encoded size, then bounds+sample,
    // so a small file with huge claimed dimensions can't OOM the app.
    if (bytes.size > AvatarPhoto.MAX_SOURCE_BYTES) error("photo too large")
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
    if (bounds.outWidth <= 0 || bounds.outHeight <= 0) {
        null
    } else {
        val options = BitmapFactory.Options().apply {
            inSampleSize = AvatarPhoto.decodeSampleSize(bounds.outWidth, bounds.outHeight)
        }
        val orientation = runCatching {
            ExifInterface(ByteArrayInputStream(bytes))
                .getAttributeInt(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL)
        }.getOrDefault(ExifInterface.ORIENTATION_NORMAL)
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options)?.oriented(orientation)
    }
}

/** This bitmap turned the way its EXIF [orientation] says; recycles the original when it makes a new one. */
private fun Bitmap.oriented(orientation: Int): Bitmap {
    val matrix = Matrix()
    when (orientation) {
        ExifInterface.ORIENTATION_FLIP_HORIZONTAL -> matrix.postScale(-1f, 1f)
        ExifInterface.ORIENTATION_ROTATE_180 -> matrix.postRotate(180f)
        ExifInterface.ORIENTATION_FLIP_VERTICAL -> matrix.postScale(1f, -1f)
        ExifInterface.ORIENTATION_TRANSPOSE -> { matrix.postRotate(90f); matrix.postScale(-1f, 1f) }
        ExifInterface.ORIENTATION_ROTATE_90 -> matrix.postRotate(90f)
        ExifInterface.ORIENTATION_TRANSVERSE -> { matrix.postRotate(270f); matrix.postScale(-1f, 1f) }
        ExifInterface.ORIENTATION_ROTATE_270 -> matrix.postRotate(270f)
        else -> return this
    }
    val turned = try {
        Bitmap.createBitmap(this, 0, 0, width, height, matrix, true)
    } catch (e: Exception) {
        recycle() // a failed turn must not leak the decoded source bitmap
        throw e
    }
    if (turned !== this) recycle()
    return turned
}

@Composable
internal actual fun rememberAvatarPicker(onPick: (saveAvatar: (suspend (Long) -> Unit)?) -> Unit): () -> Unit {
    val context = LocalContext.current
    // One launch until its result lands, as in the download-folder picker: a fast
    // double-tap stacked two pickers, and the second pick/cancel then landed over
    // the first one's save (superseding it, or logging a cancel after a set).
    val launched = remember { mutableStateOf(false) }
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        launched.value = false
        if (uri == null) {
            onPick(null)
        } else {
            onPick { token -> AvatarPhoto.pick(context, uri, token) }
        }
    }
    return {
        if (!launched.value) {
            launched.value = true
            try {
                picker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
            } catch (_: Exception) {
                // No picker is coming (activity finishing): report "none picked"
                // instead of crashing the tap or wedging the row.
                launched.value = false
                onPick(null)
            }
        }
    }
}

@Composable
internal actual fun rememberSaveErpAvatar(): suspend (String, Long) -> Unit {
    val context = LocalContext.current
    return { base64, token ->
        if (base64.length > AvatarPhoto.MAX_SOURCE_BASE64_CHARS) error("photo too large")
        // Decoding up to ~16MB of base64 on the caller's (main) thread froze
        // the menu tap; the bitmap decode inside use() already runs on IO.
        val bytes = withContext(Dispatchers.IO) { Base64.decode(base64, Base64.DEFAULT) }
        AvatarPhoto.use(context, bytes, token)
    }
}

private suspend fun saveAvatar(context: Context, token: Long, decode: () -> Bitmap?) {
    // NonCancellable: leaving the screen mid-decode cancelled at the IO
    // return, after the file was minted — the pick was lost and the file
    // orphaned. The decode is bounded (MAX_DECODE_SIDE), so finishing is
    // cheap; a superseded token still drops at commit.
    val name = withContext(NonCancellable + Dispatchers.IO) {
        val source = decode() ?: error("not an image")
        val side = min(source.width, source.height)
        val square = try {
            Bitmap.createBitmap(source, (source.width - side) / 2, (source.height - side) / 2, side, side)
        } catch (e: Exception) {
            source.recycle()
            throw e
        }
        if (square !== source) source.recycle()
        val scaled = try {
            Bitmap.createScaledBitmap(square, AvatarPhoto.SIZE, AvatarPhoto.SIZE, true)
        } catch (e: Exception) {
            square.recycle() // also when square === source: nothing else owns it now
            throw e
        }
        if (scaled !== square) square.recycle()
        // Claim a free name atomically: two saves in the same millisecond
        // otherwise share one file, and the stale one's commit-delete then
        // deletes the file the newer commit points at. The name shape is a
        // contract (avatar-<millis>.webp), so claim the next free millis.
        var millis = System.currentTimeMillis()
        var file = File(context.filesDir, "avatar-$millis.webp")
        // Only a file this save actually claimed may be deleted on failure:
        // when the name search exhausts its attempts, `file` still names a
        // pre-existing avatar, and deleting it would destroy that photo.
        var claimed = false
        try {
            var attempts = 0
            while (!file.createNewFile()) {
                check(++attempts <= 1_000) { "can't save the photo" }
                file = File(context.filesDir, "avatar-${++millis}.webp")
            }
            claimed = true
            @Suppress("DEPRECATION") // WEBP_LOSSY needs API 30; WEBP is the same before it.
            val format = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) Bitmap.CompressFormat.WEBP_LOSSY else Bitmap.CompressFormat.WEBP
            // compress() reports failure by returning false, not throwing: unchecked,
            // a failed write would commit a corrupt avatar and delete the good one.
            val written = file.outputStream().use { scaled.compress(format, 90, it) }
            check(written) { "couldn't save photo" }
        } catch (e: Exception) {
            if (claimed) file.delete() // no partial avatar left behind for a later commit to find
            throw e
        } finally {
            scaled.recycle()
        }
        // Store the bare name, not the absolute path: settings.json round-trips
        // through backup, and a foreign absolute path must never be followed.
        file.name
    }
    AvatarPhoto.commitPath(name, token)
}
