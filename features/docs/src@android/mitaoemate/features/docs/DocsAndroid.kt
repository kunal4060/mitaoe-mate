package mitaoemate.features.docs

import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.media.ExifInterface
import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.FileProvider
import java.io.ByteArrayInputStream
import java.io.File
import java.util.UUID
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import mitaoemate.core.Doc
import mitaoemate.data.DocImportTooLargeException
import mitaoemate.data.Docs
import mitaoemate.data.attempt
import mitaoemate.data.readSpreadsheet
import mitaoemate.observability.Log
import mitaoemate.observability.flow
import mitaoemate.ui.ToastTone
import mitaoemate.ui.showToast
import mitaoemate.ui.startSafely

private val pickable = arrayOf(
    "application/pdf", "image/*", "text/*", "application/json", "application/xml",
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", "application/vnd.ms-excel.sheet.macroEnabled.12",
    "application/vnd.ms-excel", "application/vnd.oasis.opendocument.spreadsheet",
)

@Composable
internal actual fun DocsBackHandler(enabled: Boolean, onBack: () -> Unit) {
    BackHandler(enabled, onBack)
}

@Composable
internal actual fun rememberDocImportPicker(onImported: (Doc) -> Unit): () -> Unit {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val currentOnImported by rememberUpdatedState(onImported)
    // A double tap on Add/Import launched the picker twice and could import the same
    // file as two documents; one launch until its result lands.
    val picking = remember { mutableStateOf(false) }
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri: Uri? ->
        // picking stays claimed until the import itself lands: clearing it
        // when the result arrived let a second tap reopen the picker and
        // import the same file again while the first copy was still running.
        scope.launch {
            try {
                attempt {
                    flow("docs.import") { f ->
                        if (uri == null) return@flow Log.info(SRC, "import cancelled", f)
                        // Picked by the student, and the picker also offers text/JSON/XML, which the
                        // manifest share filter does not: only shared/opened files are type-restricted.
                        val doc = Docs.import(context, uri, f, restrictToSharedTypes = false)
                        Log.info(SRC, "imported", f, mapOf("kind" to doc.kind.name, "bytes" to "${doc.size}", "count" to "${Docs.docs.size}"))
                        currentOnImported(doc)
                    }
                }.onFailure { e ->
                    Log.warn(SRC, "import failed: ${e::class.simpleName}")
                    if (e is DocImportTooLargeException) {
                        showToast("File too large", "Files up to 50 MB can be added to Docs.", tone = ToastTone.Error)
                    } else {
                        showToast("Couldn't add that file", "Please try another file.")
                    }
                }
            } finally {
                picking.value = false
            }
        }
    }
    return remember(picker) {
        {
            if (picking.value) {
                showToast("Still adding a document", "Please wait for it to finish.")
            } else {
                picking.value = true
                try {
                    picker.launch(pickable)
                } catch (e: Throwable) {
                    // No DocumentsUI / a guarded picker activity: rethrowing
                    // crashed the tap instead of saying the picker can't open
                    // (as iOS already toasts with no presenter).
                    picking.value = false
                    Log.warn(SRC, "import picker failed: ${e::class.simpleName}")
                    showToast("Couldn't open the file picker", "Please try again.", tone = ToastTone.Error)
                }
            }
        }
    }
}

@Composable
internal actual fun rememberDocExternalOpener(): suspend (Doc) -> Boolean {
    val context = LocalContext.current
    return remember(context) { { doc -> openDocExternallyAndroid(context, doc) } }
}

@Composable
internal actual fun rememberSingleDocSharer(): suspend (Doc) -> Boolean {
    val context = LocalContext.current
    return remember(context) { { doc -> shareSingleDocAndroid(context, doc) } }
}

@Composable
internal actual fun rememberMultiDocSharer(): suspend (List<Doc>) -> Boolean {
    val context = LocalContext.current
    return remember(context) { { docs -> shareMultipleDocsAndroid(context, docs) } }
}

internal actual fun canOpenDoc(doc: Doc): Boolean = Docs.exists(doc)

internal actual fun loadDocImage(doc: Doc): ImageBitmap {
    val bytes = Docs.readBytes(doc)
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
    if (bounds.outWidth <= 0 || bounds.outHeight <= 0) error("not an image")
    var sample = 1
    // Ceiling division: plain division stopped at 8193/2 = 4096 and decoded 4097 px,
    // one past the texture cap this loop exists to respect. In Long: a crafted
    // header claiming near-Int.MAX sides overflowed the Int sum negative, the
    // loop stopped at sample 2, and the decode then tried the huge bitmap.
    while ((maxOf(bounds.outWidth, bounds.outHeight).toLong() + sample - 1) / sample > 4096) sample *= 2
    val bitmap = BitmapFactory.decodeByteArray(bytes, 0, bytes.size, BitmapFactory.Options().apply { inSampleSize = sample })
        ?: error("not an image")
    // BitmapFactory ignores EXIF orientation, so an imported camera photo showed sideways.
    val orientation = runCatching {
        ExifInterface(ByteArrayInputStream(bytes)).getAttributeInt(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL)
    }.getOrDefault(ExifInterface.ORIENTATION_NORMAL)
    return bitmap.oriented(orientation).asImageBitmap()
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
    val turned = Bitmap.createBitmap(this, 0, 0, width, height, matrix, true)
    if (turned !== this) recycle()
    return turned
}

internal actual fun loadDocText(doc: Doc): String = decodeDocText(Docs.readBytes(doc))

internal actual fun loadDocSpreadsheet(doc: Doc): Map<String, List<List<String>>> = Docs.withFile(doc, ::readSpreadsheet)

/**
 * [Docs.shareableUriOf], except a plain file the FileProvider has no root for: on API 28 a doc
 * saved to the public Downloads (or the app's external Downloads) is outside every configured
 * path, so `getUriForFile` throws [IllegalArgumentException] — opening/sharing it crashed. Stage
 * a copy under `cache/share` (a configured root) and share that instead. Null, with a toast,
 * while the doc is still moving to the download folder or its file is gone.
 */
private suspend fun shareableUriOf(context: Context, doc: Doc): Uri? {
    val uri = try {
        Docs.shareableUriOf(context, doc)
    } catch (_: IllegalArgumentException) {
        return attempt { stageCopy(context, doc) }
            .onFailure { e ->
                Log.warn(SRC, "stage copy failed: ${e::class.simpleName}", fields = mapOf("kind" to doc.kind.name))
                showToast("File missing", "It's no longer in your download folder.")
            }
            .getOrNull()
    }
    if (uri == null) showToast("Not ready yet", "This document is still moving to your download folder.")
    return uri
}

private suspend fun stageCopy(context: Context, doc: Doc): Uri {
    val source = Docs.uriOf(doc) ?: error("not saved")
    // Only a managed download-folder file may be copied out. Docs.exists goes through
    // the core fileOf/isManagedUri guard; without it a corrupt index entry naming a
    // file:// path in the app's private stores reached here (FileProvider has no root
    // for it, so shareableUriOf threw) and its bytes were staged and shared.
    if (!withContext(Dispatchers.IO) { Docs.exists(doc) }) error("not a managed document")
    val staged = withContext(Dispatchers.IO) {
        val raw = doc.file.substringAfterLast('/').substringAfterLast('\\')
            .map { if (it.code < 32 || it.code == 127) '_' else it }.joinToString("")
            .takeIf { it.isNotBlank() && it != "." && it != ".." } ?: "document"
        // A folder file name can exceed the filesystem's 255-byte limit once staged;
        // keep the extension (receivers pick an app by it) and cap the rest. The cap
        // is in bytes, not chars: 120 chars of Devanagari/emoji is up to 480 UTF-8
        // bytes, so the char cap still handed File a name it refused to create and
        // the share failed as "File missing".
        val ext = raw.substringAfterLast('.', "").takeIf { it.isNotEmpty() && it.length <= 10 }
        val suffix = ext?.let { ".$it" } ?: ""
        var stem = (if (ext == null) raw else raw.dropLast(suffix.length)).take(120 - suffix.length)
            // The char cap can cut a surrogate pair in half; a lone high
            // surrogate staged as a replacement char in the shared name.
            .let { if (it.isNotEmpty() && it.last().isHighSurrogate()) it.dropLast(1) else it }
        while (stem.isNotEmpty() && (stem + suffix).toByteArray(Charsets.UTF_8).size > 200) {
            // Drop a whole code point, never half a surrogate pair.
            stem = stem.dropLast(if (stem.length >= 2 && stem[stem.lastIndex - 1].isHighSurrogate()) 2 else 1)
        }
        val name = stem.ifEmpty { "document" } + suffix
        val shareRoot = File(context.cacheDir, "share").apply { mkdirs() }
        // Staged copies are the student's documents sitting in cache: prune ours after
        // a day (a share/open target reads at once) instead of keeping them — including
        // copies of since-deleted docs — until the system clears the cache.
        val dayAgo = System.currentTimeMillis() - 24 * 60 * 60 * 1000L
        shareRoot.listFiles()?.filter { it.isDirectory && it.name.startsWith("docs-") && it.lastModified() < dayAgo }
            ?.forEach { it.deleteRecursively() }
        // Unique per staging: a dir named by doc.id's 32-bit hash collided across docs
        // (and overwrote a copy an earlier share's receiver might still be reading).
        val dir = File(shareRoot, "docs-${UUID.randomUUID()}").apply { mkdirs() }
        File(dir, name).also { copy ->
            try {
                (context.contentResolver.openInputStream(source) ?: error("can't open the file")).use { input ->
                    copy.outputStream().use(input::copyTo)
                }
            } catch (e: Throwable) {
                copy.delete()
                throw e
            }
        }
    }
    return FileProvider.getUriForFile(context, "${context.packageName}.logs", staged)
}

private suspend fun shareMultipleDocsAndroid(context: Context, docs: List<Doc>): Boolean {
    if (docs.isEmpty()) return false
    if (docs.size == 1) return shareSingleDocAndroid(context, docs.single())
    val uris = docs.map { shareableUriOf(context, it) ?: return false }
    val types = docs.map { Docs.mimeOf(it.file) }.distinct()
    val send = Intent(Intent.ACTION_SEND_MULTIPLE)
        .setType(types.singleOrNull() ?: types.map { it.substringBefore('/') }.distinct().singleOrNull()?.let { "$it/*" } ?: "*/*")
        .putParcelableArrayListExtra(Intent.EXTRA_STREAM, ArrayList(uris))
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    send.clipData = ClipData.newRawUri(docs.first().name, uris.first()).apply { uris.drop(1).forEach { addItem(ClipData.Item(it)) } }
    return context.startSafely(Intent.createChooser(send, "${docs.size} documents"), SRC)
}

private suspend fun shareSingleDocAndroid(context: Context, doc: Doc): Boolean {
    val uri = shareableUriOf(context, doc) ?: return false
    val send = Intent(Intent.ACTION_SEND)
        .setType(Docs.mimeOf(doc.file))
        .putExtra(Intent.EXTRA_STREAM, uri)
        .putExtra(Intent.EXTRA_SUBJECT, doc.name)
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    send.clipData = ClipData.newRawUri(doc.name, uri)
    return context.startSafely(Intent.createChooser(send, doc.name), SRC)
}

private suspend fun openDocExternallyAndroid(context: Context, doc: Doc): Boolean {
    val view = Intent(Intent.ACTION_VIEW)
        .setDataAndType(shareableUriOf(context, doc) ?: return false, Docs.mimeOf(doc.file))
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    return try {
        context.startActivity(Intent.createChooser(view, doc.name))
        true
    } catch (_: ActivityNotFoundException) {
        showToast("No app can open this", "Install one that reads this kind of file.")
        false
    }
}
